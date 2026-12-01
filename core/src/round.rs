//! The central's round (`argos_round`): the sessions of its profile grouped by their last Estado
//! line, his open requests under the session that asked them, and what changed since the central's
//! last read. It stands for the duck-os's table of the fronts (`duck_fronts`), read from what the
//! argosd already keeps: no server, no snapshot.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::board::BoardView;

/// A row of the profile's rail, with its last Estado line as the company message carries it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub name: String,
    /// The last part of its folder, for a row with no front.
    pub project: String,
    pub open: bool,
    /// The central's own row is never a front of the round.
    pub central: bool,
    /// The company map calls it stuck.
    pub stuck: bool,
    /// The word of its last Estado line: andando, esperando, feito or livre; none with no line.
    pub word: Option<String>,
    pub front: Option<String>,
    pub next: Option<String>,
    /// Whom the line waits on: `ele`, `central`, a session, `fora: …`.
    pub wait: Option<String>,
    /// When the turn that carried the line arrived, in Unix seconds.
    pub line_at: Option<i64>,
}

/// One of his open requests in the profile's list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ask {
    pub id: String,
    /// The rail row that asked it.
    pub key: String,
    pub title: String,
    /// A Decisão sua; else a Para você.
    pub decision: bool,
    /// The name its row had when it asked, for a row no longer open.
    pub from: Option<String>,
    /// Its commands: a request whose command changes under the same id is news.
    pub commands: Vec<String>,
}

/// What the central saw at its last read: when, each open row's fingerprint by its key, and each
/// request apart from the fronts by `ask:<id>`. Kept on disk by the argosd, one per profile: a
/// fingerprint is a hash, so the file holds no line of Estado and no command.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub at: i64,
    pub seen: BTreeMap<String, String>,
}

/// The groups of the round, in the order the central reads them.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Him,
    Central,
    Stuck,
    Moving,
    NoLine,
    Done,
}

const HEADS: [(Group, &str); 6] = [
    (Group::Him, "Esperando ele"),
    (Group::Central, "Na mão da central"),
    (Group::Stuck, "Presas"),
    (Group::Moving, "Andando"),
    (Group::NoLine, "Sem linha"),
    (Group::Done, "Feitas"),
];

/// A row's group: stuck first (the company map says so whatever its line), then by its line.
fn group_of(r: &Row) -> Group {
    let wait = r.wait.as_deref().map(str::trim);
    match r.word.as_deref() {
        _ if r.stuck => Group::Stuck,
        None => Group::NoLine,
        Some("esperando") if wait == Some("ele") => Group::Him,
        Some("esperando") if wait == Some("central") => Group::Central,
        Some("andando" | "esperando") => Group::Moving,
        Some(_) => Group::Done,
    }
}

/// A row's front in words: its line's, else the project of its folder.
fn front_of(r: &Row) -> &str {
    r.front.as_deref().unwrap_or(&r.project)
}

/// What a read compares, hashed: the row's line, whether it is stuck and its open requests.
fn fingerprint(r: &Row, asks: &[&Ask]) -> String {
    let mut ids: Vec<String> = asks.iter().map(|a| ask_whole(a)).collect();
    ids.sort_unstable();
    crate::pending::fnv(&format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{}|{}",
        r.word,
        r.front,
        r.next,
        r.wait,
        r.line_at,
        r.stuck,
        ids.join(",")
    ))
}

/// A request as a read compares it: its id and its commands.
fn ask_whole(a: &Ask) -> String {
    format!("{}={}", a.id, a.commands.join("\u{1f}"))
}

/// A request apart from the fronts as the mark keeps it, hashed.
fn ask_print(a: &Ask) -> String {
    crate::pending::fnv(&ask_whole(a))
}

/// The board of the fronts the chiefs wrote, one line per front: its title and its next step.
fn board_lines(board: &BoardView) -> Vec<String> {
    let mut out = Vec::new();
    for s in &board.sectors {
        out.push(format!("- {} · {} · {}", s.label, s.by, s.age));
        for f in &s.fronts {
            let next = f.next.trim();
            out.push(if next.is_empty() {
                format!("  {}", f.title.trim())
            } else {
                format!("  {} → {next}", f.title.trim())
            });
        }
    }
    out
}

/// A row's line in its group, with " · mudou" when it changed since the last read.
fn row_line(r: &Row, g: Group, changed: bool, now: i64) -> String {
    let front = front_of(r);
    let mut parts = vec![format!("- {}", r.name)];
    match g {
        Group::NoLine => parts.push(r.project.clone()),
        Group::Central => {
            parts.push(front.to_string());
            if let Some(next) = &r.next {
                parts.push(format!("o passo: {next}"));
            }
        }
        Group::Him | Group::Moving => {
            parts.push(match &r.next {
                Some(next) => format!("{front} → {next}"),
                None => front.to_string(),
            });
            if g == Group::Moving
                && r.word.as_deref() == Some("esperando")
                && let Some(w) = r.wait.as_deref().map(str::trim).filter(|w| !w.is_empty())
            {
                parts.push(format!("espera {w}"));
            }
        }
        Group::Stuck | Group::Done => parts.push(front.to_string()),
    }
    if let Some(at) = r.line_at {
        parts.push(crate::list::ago(now - at));
    }
    if changed {
        parts.push("mudou".into());
    }
    parts.join(" · ")
}

fn ask_line(a: &Ask) -> String {
    let word = if a.decision { "decisão" } else { "pedido" };
    format!("  {word} {} · {}", a.id, a.title.trim())
}

/// The order inside a group: what waits on him, on the central or is stuck, the oldest line
/// first; what moves or is done, the newest first; the rows with no line by name.
fn order(g: Group, rows: &mut [&Row]) {
    match g {
        Group::Him | Group::Central | Group::Stuck => rows.sort_by_key(|r| r.line_at),
        Group::Moving | Group::Done => rows.sort_by_key(|r| std::cmp::Reverse(r.line_at)),
        Group::NoLine => rows.sort_by(|a, b| a.name.cmp(&b.name)),
    }
}

/// "1 espera ele, 2 andando": the counts of the groups that have rows.
fn counts(by: &[(Group, Vec<&Row>)]) -> String {
    let words = |g: Group, n: usize| match g {
        Group::Him => format!("{n} {} ele", if n == 1 { "espera" } else { "esperam" }),
        Group::Central => format!("{n} na mão da central"),
        Group::Stuck => format!("{n} {}", if n == 1 { "presa" } else { "presas" }),
        Group::Moving => format!("{n} andando"),
        Group::NoLine => format!("{n} sem linha"),
        Group::Done => format!("{n} {}", if n == 1 { "feita" } else { "feitas" }),
    };
    by.iter()
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(g, rows)| words(*g, rows.len()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The round in words, and the mark of this read. The rows are the open ones of the profile but
/// the central's; each request goes under the row that asked it, and those of a row that is not
/// one of them (closed, gone, the central's own) go apart, with the name it had.
pub fn text(
    rows: &[Row],
    asks: &[Ask],
    board: &BoardView,
    last: Option<&Mark>,
    now: i64,
) -> (String, Mark) {
    let shown: Vec<&Row> = rows.iter().filter(|r| r.open && !r.central).collect();
    let asks_of = |key: &str| -> Vec<&Ask> { asks.iter().filter(|a| a.key == key).collect() };
    let mut mark = Mark {
        at: now,
        seen: BTreeMap::new(),
    };
    let mut changed = BTreeMap::new();
    for r in &shown {
        let fp = fingerprint(r, &asks_of(&r.key));
        changed.insert(
            r.key.as_str(),
            last.is_some_and(|m| m.seen.get(&r.key) != Some(&fp)),
        );
        mark.seen.insert(r.key.clone(), fp);
    }

    let by: Vec<(Group, Vec<&Row>)> = HEADS
        .iter()
        .map(|(g, _)| {
            let mut mine: Vec<&Row> = shown
                .iter()
                .copied()
                .filter(|r| group_of(r) == *g)
                .collect();
            order(*g, &mut mine);
            (*g, mine)
        })
        .collect();
    let rows_of = |g: Group| by.iter().find(|(h, _)| *h == g).map_or(&[][..], |(_, r)| r);

    let n = shown.len();
    let mut out = vec![format!(
        "# Ronda — {n} {} aberta{}: {}",
        if n == 1 { "sessão" } else { "sessões" },
        if n == 1 { "" } else { "s" },
        counts(&by)
    )];
    let calls: Vec<String> = rows_of(Group::Him)
        .iter()
        .map(|r| format!("{} ({})", front_of(r), r.name))
        .chain(
            rows_of(Group::Stuck)
                .iter()
                .map(|r| format!("presa: {} ({})", front_of(r), r.name)),
        )
        .collect();
    out.push(if calls.is_empty() {
        "Chamando agora: nada.".into()
    } else {
        format!("Chamando agora: {}.", calls.join("; "))
    });

    let board = board_lines(board);
    if !board.is_empty() {
        out.push(String::new());
        out.push("## Quadro das frentes".into());
        out.extend(board);
    }

    for (g, head) in HEADS {
        let mine = rows_of(g);
        if mine.is_empty() {
            continue;
        }
        out.push(String::new());
        out.push(format!("## {head}"));
        for r in mine {
            out.push(row_line(r, g, changed[r.key.as_str()], now));
            out.extend(asks_of(&r.key).into_iter().map(ask_line));
        }
    }

    let apart: Vec<&Ask> = asks
        .iter()
        .filter(|a| !shown.iter().any(|r| r.key == a.key))
        .collect();
    if !apart.is_empty() {
        out.push(String::new());
        out.push(format!("## Pedidos fora das frentes ({})", apart.len()));
        for a in apart {
            let key = format!("ask:{}", a.id);
            let print = ask_print(a);
            let news = last.is_some_and(|m| m.seen.get(&key) != Some(&print));
            mark.seen.insert(key, print);
            let from = rows
                .iter()
                .find(|r| r.key == a.key)
                .map(|r| r.name.as_str())
                .or(a.from.as_deref())
                .unwrap_or("uma sessão que saiu do trilho");
            let news = if news { " · mudou" } else { "" };
            out.push(format!("{} · de {from}{news}", ask_line(a)));
        }
    }

    out.push(String::new());
    out.push(match last {
        None => "Primeira leitura: nada marcado como mudado.".into(),
        Some(m) => {
            let same = changed.values().filter(|c| !**c).count();
            format!(
                "{same} sem novidade desde a sua última leitura, {}.",
                crate::list::ago(now - m.at)
            )
        }
    });
    (out.join("\n"), mark)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{FrontView, SectorView};

    const NOW: i64 = 1_800_000_000;

    fn row(key: &str, word: &str, wait: Option<&str>, min_ago: i64) -> Row {
        Row {
            key: key.into(),
            name: format!("sessao-{key}"),
            project: "projeto".into(),
            open: true,
            word: Some(word.into()),
            front: Some(format!("frente {key}")),
            next: Some(format!("passo {key}")),
            wait: wait.map(str::to_string),
            line_at: Some(NOW - min_ago * 60),
            ..Row::default()
        }
    }

    fn ask(id: &str, key: &str, title: &str) -> Ask {
        Ask {
            id: id.into(),
            key: key.into(),
            title: title.into(),
            ..Ask::default()
        }
    }

    fn group<'a>(text: &'a str, head: &str) -> Vec<&'a str> {
        let mut lines = text.lines().skip_while(|l| *l != format!("## {head}"));
        lines.next();
        lines
            .take_while(|l| !l.starts_with("## ") && !l.is_empty())
            .collect()
    }

    #[test]
    fn round_groups_each_open_session_by_its_line() {
        let rows = [
            row("a", "esperando", Some("ele"), 40),
            row("b", "esperando", Some("central"), 5),
            row("c", "andando", None, 3),
            row("d", "esperando", Some("sessao-c"), 9),
            Row {
                stuck: true,
                ..row("e", "andando", None, 300)
            },
            Row {
                word: None,
                front: None,
                next: None,
                line_at: None,
                ..row("f", "andando", None, 0)
            },
            row("g", "feito", None, 60),
            Row {
                open: false,
                ..row("h", "esperando", Some("ele"), 10)
            },
            Row {
                central: true,
                name: "central".into(),
                ..row("i", "andando", None, 1)
            },
        ];
        let (t, _) = text(&rows, &[], &BoardView::default(), None, NOW);
        assert!(t.starts_with("# Ronda — 7 sessões abertas"), "{t}");
        assert_eq!(
            group(&t, "Esperando ele"),
            ["- sessao-a · frente a → passo a · há 40 min"]
        );
        assert_eq!(
            group(&t, "Na mão da central"),
            ["- sessao-b · frente b · o passo: passo b · há 5 min"]
        );
        assert_eq!(group(&t, "Presas"), ["- sessao-e · frente e · há 5 h"]);
        assert_eq!(
            group(&t, "Andando"),
            [
                "- sessao-c · frente c → passo c · há 3 min",
                "- sessao-d · frente d → passo d · espera sessao-c · há 9 min",
            ]
        );
        assert_eq!(group(&t, "Sem linha"), ["- sessao-f · projeto"]);
        assert_eq!(group(&t, "Feitas"), ["- sessao-g · frente g · há 1 h"]);
        assert!(!t.contains("sessao-h") && !t.contains("sessao-i"), "{t}");
    }

    #[test]
    fn round_calls_first_what_waits_on_him_and_what_is_stuck() {
        let rows = [
            row("a", "esperando", Some("ele"), 10),
            row("b", "esperando", Some("ele"), 90),
            Row {
                stuck: true,
                ..row("e", "andando", None, 300)
            },
            row("c", "andando", None, 3),
        ];
        let (t, _) = text(&rows, &[], &BoardView::default(), None, NOW);
        assert_eq!(
            t.lines().nth(1),
            Some(
                "Chamando agora: frente b (sessao-b); frente a (sessao-a); presa: frente e (sessao-e)."
            )
        );
        let (calm, _) = text(
            &[row("c", "andando", None, 3)],
            &[],
            &BoardView::default(),
            None,
            NOW,
        );
        assert_eq!(calm.lines().nth(1), Some("Chamando agora: nada."));
    }

    #[test]
    fn round_puts_his_requests_under_the_session_that_asked() {
        let rows = [row("a", "esperando", Some("ele"), 40)];
        let asks = [
            ask("1111222233334444", "a", "Rodar a linha do merge."),
            Ask {
                decision: true,
                ..ask("5555666677778888", "a", "Trocar agora ou no fim do mês?")
            },
            Ask {
                from: Some("velha".into()),
                ..ask("9999aaaabbbbcccc", "z", "Aplicar o perfil.")
            },
        ];
        let (t, _) = text(&rows, &asks, &BoardView::default(), None, NOW);
        assert_eq!(
            group(&t, "Esperando ele"),
            [
                "- sessao-a · frente a → passo a · há 40 min",
                "  pedido 1111222233334444 · Rodar a linha do merge.",
                "  decisão 5555666677778888 · Trocar agora ou no fim do mês?",
            ]
        );
        assert_eq!(
            group(&t, "Pedidos fora das frentes (1)"),
            ["  pedido 9999aaaabbbbcccc · Aplicar o perfil. · de velha"]
        );
    }

    #[test]
    fn round_says_only_what_changed_since_the_last_read() {
        let first = [
            row("a", "esperando", Some("ele"), 40),
            row("b", "andando", None, 3),
        ];
        let (t, mark) = text(&first, &[], &BoardView::default(), None, NOW);
        assert!(!t.contains("· mudou"), "{t}");
        assert!(
            t.ends_with("Primeira leitura: nada marcado como mudado."),
            "{t}"
        );

        let later = NOW + 12 * 60;
        let second = [
            row("a", "esperando", Some("ele"), 40),
            Row {
                next: Some("outro passo".into()),
                line_at: Some(later - 60),
                ..row("b", "andando", None, 0)
            },
            Row {
                line_at: Some(later - 60),
                ..row("c", "andando", None, 0)
            },
        ];
        let (t, _) = text(&second, &[], &BoardView::default(), Some(&mark), later);
        assert_eq!(
            group(&t, "Esperando ele"),
            ["- sessao-a · frente a → passo a · há 52 min"]
        );
        assert_eq!(
            group(&t, "Andando"),
            [
                "- sessao-b · frente b → outro passo · há 1 min · mudou",
                "- sessao-c · frente c → passo c · há 1 min · mudou",
            ]
        );
        assert!(
            t.ends_with("1 sem novidade desde a sua última leitura, há 12 min."),
            "{t}"
        );
    }

    #[test]
    fn the_mark_keeps_a_hash_of_each_print_never_the_line_or_the_command() {
        let rows = [Row {
            front: Some("frente-que-nao-vai-ao-disco".into()),
            next: Some("passo-que-nao-vai-ao-disco".into()),
            ..row("a", "esperando", Some("ele"), 40)
        }];
        let asks = [
            Ask {
                commands: vec!["comando-da-linha-a".into()],
                ..ask("1111222233334444", "a", "Rodar a linha.")
            },
            Ask {
                commands: vec!["comando-de-fora".into()],
                ..ask("5555666677778888", "fechada", "Rodar a outra.")
            },
        ];
        let (_, mark) = text(&rows, &asks, &BoardView::default(), None, NOW);
        let kept = serde_json::to_string(&mark).unwrap();
        for words in [
            "frente-que-nao-vai-ao-disco",
            "passo-que-nao-vai-ao-disco",
            "esperando",
            "comando-da-linha-a",
            "comando-de-fora",
        ] {
            assert!(!kept.contains(words), "{words} na marca: {kept}");
        }
        assert_eq!(
            mark.seen.keys().collect::<Vec<_>>(),
            ["a", "ask:5555666677778888"]
        );
        for print in mark.seen.values() {
            assert!(
                print.len() == 16 && print.bytes().all(|b| b.is_ascii_hexdigit()),
                "{print}"
            );
        }
    }

    #[test]
    fn a_new_request_on_a_session_is_news() {
        let rows = [row("a", "esperando", Some("ele"), 40)];
        let (_, mark) = text(&rows, &[], &BoardView::default(), None, NOW);
        let asks = [ask("1111222233334444", "a", "Rodar a linha.")];
        let (t, _) = text(&rows, &asks, &BoardView::default(), Some(&mark), NOW + 60);
        assert_eq!(
            group(&t, "Esperando ele").first().copied(),
            Some("- sessao-a · frente a → passo a · há 41 min · mudou")
        );
    }

    #[test]
    fn round_heads_come_in_their_order_and_stuck_wins_over_no_line() {
        let rows = [
            row("f", "feito", None, 5),
            Row {
                word: None,
                line_at: None,
                ..row("s", "andando", None, 0)
            },
            Row {
                stuck: true,
                word: None,
                line_at: None,
                ..row("p", "andando", None, 0)
            },
            row("m", "andando", None, 2),
            row("c", "esperando", Some("central"), 7),
            row("e", "esperando", Some("ele"), 9),
        ];
        let (t, _) = text(&rows, &[], &BoardView::default(), None, NOW);
        let at = |head: &str| {
            t.find(&format!("## {head}"))
                .unwrap_or_else(|| panic!("{head}: {t}"))
        };
        let heads = [
            "Esperando ele",
            "Na mão da central",
            "Presas",
            "Andando",
            "Sem linha",
            "Feitas",
        ];
        assert!(heads.windows(2).all(|w| at(w[0]) < at(w[1])), "{t}");
        assert_eq!(group(&t, "Presas"), ["- sessao-p · frente p"]);
        assert_eq!(group(&t, "Sem linha"), ["- sessao-s · projeto"]);
    }

    #[test]
    fn each_request_goes_under_its_own_row_and_a_closed_row_s_goes_apart() {
        let rows = [
            row("a", "esperando", Some("ele"), 40),
            row("b", "esperando", Some("ele"), 20),
            Row {
                open: false,
                ..row("z", "andando", None, 90)
            },
        ];
        let asks = [
            ask("bbbb", "b", "Do b."),
            ask("aaaa", "a", "Do a."),
            ask("zzzz", "z", "Da fechada."),
        ];
        let (t, _) = text(&rows, &asks, &BoardView::default(), None, NOW);
        assert_eq!(
            group(&t, "Esperando ele"),
            [
                "- sessao-a · frente a → passo a · há 40 min",
                "  pedido aaaa · Do a.",
                "- sessao-b · frente b → passo b · há 20 min",
                "  pedido bbbb · Do b.",
            ]
        );
        assert_eq!(
            group(&t, "Pedidos fora das frentes (1)"),
            ["  pedido zzzz · Da fechada. · de sessao-z"]
        );
    }

    #[test]
    fn each_field_of_a_row_alone_is_news() {
        let base = row("a", "andando", None, 10);
        let (_, mark) = text(
            std::slice::from_ref(&base),
            &[],
            &BoardView::default(),
            None,
            NOW,
        );
        let changes = [
            Row {
                stuck: true,
                ..base.clone()
            },
            Row {
                wait: Some("sessao-x".into()),
                ..base.clone()
            },
            Row {
                word: Some("esperando".into()),
                ..base.clone()
            },
            Row {
                front: Some("outra frente".into()),
                ..base.clone()
            },
            Row {
                next: Some("outro passo".into()),
                ..base.clone()
            },
        ];
        for changed in changes {
            let (t, _) = text(
                std::slice::from_ref(&changed),
                &[],
                &BoardView::default(),
                Some(&mark),
                NOW + 60,
            );
            assert!(t.contains("· mudou"), "{changed:?}: {t}");
        }
        let (same, _) = text(&[base], &[], &BoardView::default(), Some(&mark), NOW + 60);
        assert!(!same.contains("· mudou"), "{same}");
    }

    #[test]
    fn a_request_whose_command_changes_is_news_on_a_row_and_apart() {
        let rows = [row("a", "esperando", Some("ele"), 40)];
        let asks = [
            Ask {
                commands: vec!["bash linha.sh".into()],
                ..ask("aaaa", "a", "Rodar.")
            },
            Ask {
                commands: vec!["bash outra.sh".into()],
                ..ask("zzzz", "z", "Rodar a outra.")
            },
        ];
        let (_, mark) = text(&rows, &asks, &BoardView::default(), None, NOW);
        let (same, _) = text(&rows, &asks, &BoardView::default(), Some(&mark), NOW + 60);
        assert!(!same.contains("· mudou"), "{same}");
        let moved = [
            Ask {
                commands: vec!["bash linha-2.sh".into()],
                ..asks[0].clone()
            },
            Ask {
                commands: vec!["bash outra-2.sh".into()],
                ..asks[1].clone()
            },
        ];
        let (t, _) = text(&rows, &moved, &BoardView::default(), Some(&mark), NOW + 60);
        assert!(group(&t, "Esperando ele")[0].ends_with("· mudou"), "{t}");
        assert!(
            group(&t, "Pedidos fora das frentes (1)")[0].ends_with("· mudou"),
            "{t}"
        );
    }

    #[test]
    fn the_board_of_the_fronts_comes_right_under_the_two_top_lines() {
        let board = BoardView {
            sectors: vec![SectorView {
                id: "plataforma".into(),
                label: "Plataforma".into(),
                by: "plataforma-chefe".into(),
                age: "há 2 h".into(),
                fronts: vec![FrontView {
                    id: "f1".into(),
                    title: "Argos sem o duck-os".into(),
                    at: String::new(),
                    moved: vec![],
                    next: "a ronda".into(),
                    his: vec![],
                    sessions: vec![],
                    numbers: vec![],
                }],
            }],
        };
        let (t, _) = text(&[row("a", "andando", None, 3)], &[], &board, None, NOW);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(
            &lines[2..6],
            [
                "",
                "## Quadro das frentes",
                "- Plataforma · plataforma-chefe · há 2 h",
                "  Argos sem o duck-os → a ronda",
            ]
        );
    }
}
