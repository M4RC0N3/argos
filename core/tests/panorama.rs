//! The Panorama lens: one card for each front stopped on him, the one that waits longest first,
//! with his asks of that front; then what moves without him; then the asks no session waits on
//! now. Every name is invented.

use argos_core::panorama::{
    Panorama, READ_WITHIN_SECS, Rail, RailRow, Read, argos_only, build, path, short_line,
};
use serde_json::{Value, json};

/// 25/11/2026 09:48 in a zone 3 h behind UTC.
const NOW: i64 = 1_795_610_880;
const OFFSET: i64 = -3 * 3600;
const DOWN: &str = "o duck-os não respondeu";

/// An instant `ago` seconds before now, as the duck-os writes it.
fn at(ago: i64) -> String {
    let t = NOW - ago;
    let (d, s) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // 2026-11-25 is day 20_782 since 1970
    let day = 25 - (20_782 - d);
    format!(
        "2026-11-{day:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}

fn jobs(list: Value) -> String {
    json!({ "here": [], "elsewhere": list, "done": [], "cleared": [] }).to_string()
}

fn ask(id: &str, conversation: &str, name: &str, title: &str, ago: i64) -> Value {
    json!({
        "id": id, "sessionId": conversation, "sessionName": name, "kind": "decision", "state": "open",
        "title": title, "commands": [], "askedAt": at(ago), "repeats": [],
        "recommendationHtml": "<p>Recomendo que <b>sim</b>.</p>"
    })
}

fn task(id: &str, conversation: &str, name: &str, title: &str, ago: i64, command: &str) -> Value {
    let mut v = ask(id, conversation, name, title, ago);
    v["kind"] = json!("task");
    v["recommendationHtml"] = Value::Null;
    v["commands"] = json!([command]);
    v
}

/// A row of the rail, open, with its conversation and its last Estado line.
fn row(
    name: &str,
    conversation: &str,
    word: &str,
    front: &str,
    wait: Option<&str>,
    ago: i64,
) -> RailRow {
    RailRow {
        name: name.into(),
        conversation: Some(conversation.into()),
        open: true,
        word: Some(word.into()),
        front: Some(front.into()),
        next: Some(format!("o passo de {name}")),
        wait: wait.map(str::to_string),
        line_at: Some(NOW - ago),
        line_conversation: Some(conversation.into()),
        ..Default::default()
    }
}

fn rail(rows: Vec<RailRow>) -> Rail {
    Rail {
        rows,
        lines_known: true,
        ..Default::default()
    }
}

/// Three fronts stopped on him, one moving, one done.
fn day_rail() -> Rail {
    rail(vec![
        row(
            "loja-chefe",
            "c-loja",
            "esperando",
            "a vitrine nova na loja",
            Some("ele"),
            40 * 60,
        ),
        row(
            "blog",
            "c-blog",
            "esperando",
            "o texto de domingo",
            Some(" ele "),
            2 * 3600,
        ),
        row(
            "balcao",
            "c-balcao",
            "esperando",
            "o endereço do revisor",
            Some("ele"),
            60,
        ),
        row(
            "vitrine",
            "c-vitrine",
            "andando",
            "as fotos novas",
            None,
            5 * 60,
        ),
        row(
            "pela-central",
            "c-central",
            "esperando",
            "o merge",
            Some("central"),
            60,
        ),
        row("acabou", "c-acabou", "feito", "a nota", None, 60),
    ])
}

fn run(jobs_body: &str, rail: &Rail) -> Panorama {
    build(NOW, OFFSET, Ok(jobs_body), rail)
}

/// The rail of the day with more rows: each a row whose last line is `state`, `ago` seconds old.
fn with_lines(lines: &[(&str, &str, i64)]) -> Rail {
    let mut r = day_rail();
    for (conversation, state, ago) in lines {
        r.rows
            .push(row(conversation, conversation, state, "", None, *ago));
    }
    r
}

#[test]
fn panorama_reads_only_the_asks() {
    // Plan 2026-11-26, step 6b: one read of the duck-os, only what waits; never its table.
    assert_eq!(
        path(Some("oficina")),
        "/api/terminal/jobs?pending=1&profile=oficina"
    );
    // anything not of the perfis table's shape is left out
    assert_eq!(path(Some("a b")), "/api/terminal/jobs?pending=1");
    assert_eq!(path(None), "/api/terminal/jobs?pending=1");
}

#[test]
fn one_card_for_each_front_stopped_on_him_the_one_that_waits_longest_first() {
    let p = run(&jobs(json!([])), &day_rail());
    let cards: Vec<_> = p
        .fronts
        .iter()
        .map(|f| (f.front.as_str(), f.waited.as_str(), f.unit.as_str()))
        .collect();
    // Mutation: by newest first -> the front stopped for 2 h sinks under the one of a minute.
    assert_eq!(
        cards,
        [
            ("o texto de domingo", "2", "h"),
            ("a vitrine nova na loja", "40", "min"),
            ("o endereço do revisor", "1", "min"),
        ]
    );
    // not the one that moves, nor the one whose step the central carries, nor the done one
    assert_eq!(
        p.title,
        "3 frentes estão paradas em você. Uma anda sozinha."
    );
    // the session's name is only for the detail, never the card's title
    assert_eq!(p.fronts[0].session, "blog");
}

#[test]
fn a_card_with_no_ask_open_says_the_next_step_of_its_line() {
    let p = run(&jobs(json!([])), &day_rail());
    assert!(p.fronts[0].asks.is_empty());
    assert_eq!(p.fronts[0].next.as_deref(), Some("o passo de blog"));
}

#[test]
fn an_ask_goes_to_the_card_of_the_conversation_that_asked_it_never_by_the_name() {
    let j = jobs(json!([
        ask(
            "a1",
            "c-loja",
            "loja-chefe",
            "Abrir o posto de código da loja?",
            30 * 60
        ),
        // the same row's name, in a conversation it left: the card is not its
        ask(
            "a2",
            "c-loja-antes",
            "loja-chefe",
            "Trocar a foto da vitrine?",
            3 * 86_400
        ),
        task(
            "a3",
            "c-blog",
            "blog",
            "Ler o texto e dizer sim",
            3600,
            "open ~/textos/domingo.md"
        ),
    ]));
    let p = run(&j, &day_rail());
    let loja = p.fronts.iter().find(|f| f.session == "loja-chefe").unwrap();
    // Mutation: by the name -> the ask of three days ago rides on today's card.
    assert_eq!(
        loja.asks.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["a1"]
    );
    assert!(loja.asks[0].decision);
    assert_eq!(
        loja.asks[0].recommendation.as_deref(),
        Some("Recomendo que sim.")
    );
    let blog = &p.fronts[0];
    assert!(!blog.asks[0].decision);
    assert_eq!(
        blog.asks[0].command.as_deref(),
        Some("open ~/textos/domingo.md")
    );
    // a card with an ask does not say the next step under it
    assert_eq!(blog.next, None);
    // the one no session waits on goes below, with its age
    assert_eq!(
        p.others
            .iter()
            .map(|a| (a.id.as_str(), a.asked.as_str()))
            .collect::<Vec<_>>(),
        [("a2", "há 3 dias")]
    );
}

#[test]
fn panorama_hides_an_ask_by_the_rails_done_line() {
    let mut checked = ask("a3", "c-velha", "velha", "Ligar o setor?", 5 * 3600);
    checked["state"] = json!("checked");
    let j = jobs(json!([
        ask("a1", "c-fim", "fim", "O título 1 ou o 2?", 3 * 3600),
        ask("a2", "c-anda", "anda", "Abrir a vitrine?", 3 * 3600),
        checked,
        ask("a4", "c-depois", "depois", "Mandar o texto?", 3600),
    ]));
    let mut r = with_lines(&[
        // a newer line says done: the ask was answered
        ("c-fim", "feito", 3600),
        // a newer line that goes on is no proof: its ask may still be his
        ("c-anda", "esperando", 3600),
        // a done line older than the ask says nothing of it
        ("c-depois", "feito", 2 * 3600),
    ]);
    // a row closed since still says what its line said
    r.rows.iter_mut().find(|x| x.name == "c-fim").unwrap().open = false;
    let p = run(&j, &r);
    // Mutation: any newer line hides -> a2, still his, would vanish; checked kept -> a3 stays.
    assert_eq!(
        p.others.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["a2", "a4"]
    );
}

#[test]
fn the_same_ask_twice_is_one_line_that_says_how_many() {
    let j = jobs(json!([
        ask(
            "a1",
            "c-loja",
            "loja-chefe",
            "Abrir agora o posto loja-codigo, para cuidar dos seis PRs?",
            50 * 60
        ),
        ask(
            "a2",
            "c-loja",
            "loja-chefe",
            "Abrir agora o posto loja-codigo, para cuidar dos sete PRs? (pedido 5a6b7c8d)",
            20 * 60
        ),
    ]));
    let p = run(&j, &day_rail());
    let loja = p.fronts.iter().find(|f| f.session == "loja-chefe").unwrap();
    assert_eq!(loja.asks.len(), 1);
    assert_eq!(loja.asks[0].short, "Abrir agora o posto loja-codigo");
    assert_eq!(loja.asks[0].times, 2);
    // the detail keeps the first words in full
    assert_eq!(loja.asks[0].id, "a1");
}

#[test]
fn the_short_line_is_the_first_clause_or_a_cut_at_a_word() {
    // the first clause, out of parentheses, with five words or more
    assert_eq!(
        short_line("Abrir agora o posto loja-codigo, para cuidar dos seis PRs sem dono?"),
        "Abrir agora o posto loja-codigo"
    );
    // a comma inside parentheses is no clause
    assert_eq!(
        short_line("Os três passos (mostrado, aceito, dispensado) vão ao painel?"),
        "Os três passos (mostrado, aceito, dispensado) vão ao painel"
    );
    // a first clause of four words is too short: the cut at a word, with "…"
    assert_eq!(
        short_line("Pelo app da loja, logado como a conta nova, mandar as três mensagens diretas"),
        "Pelo app da loja, logado como a conta nova, mandar as três…"
    );
    // the duck-os's "(pedido <id>)" and the question mark go
    assert_eq!(
        short_line("Juntar o argos #93? (pedido 5a6b7c8d)"),
        "Juntar o argos #93"
    );
    assert_eq!(
        short_line("  Pôr o acesso na produção  "),
        "Pôr o acesso na produção"
    );
}

#[test]
fn the_asks_no_session_waits_on_go_below_the_oldest_first() {
    let j = jobs(json!([
        ask("a1", "c-x", "x", "Trocar a chave?", 3600),
        ask("a2", "c-y", "y", "Guardar os códigos", 4 * 86_400),
        ask("a3", "c-loja", "loja-chefe", "Abrir o posto?", 60),
    ]));
    let p = run(&j, &day_rail());
    assert_eq!(
        p.others.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["a2", "a1"]
    );
}

#[test]
fn what_moves_without_him_comes_after_the_cards_newest_first() {
    let mut r = day_rail();
    r.rows.push(row(
        "loja",
        "c-l",
        "esperando",
        "o frete",
        Some("fora: o correio"),
        10,
    ));
    let p = run(&jobs(json!([])), &r);
    let names: Vec<_> = p.moving.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["loja", "vitrine"]);
    assert_eq!(p.moving[0].wait.as_deref(), Some("espera fora: o correio"));
    assert_eq!(
        p.title,
        "3 frentes estão paradas em você. 2 andam sozinhas."
    );
}

#[test]
fn the_title_counts_in_words() {
    let one = rail(vec![row(
        "um",
        "c1",
        "esperando",
        "a vitrine",
        Some("ele"),
        60,
    )]);
    assert_eq!(
        run(&jobs(json!([])), &one).title,
        "Uma frente está parada em você. Nenhuma anda sozinha."
    );
    let none = rail(vec![]);
    assert_eq!(
        run(&jobs(json!([])), &none).title,
        "Nenhuma frente está parada em você. Nenhuma anda sozinha."
    );
}

#[test]
fn with_the_lines_not_read_the_lens_never_says_nothing_is_stopped() {
    // Review of #137: before the company message, a nothing it never read.
    let mut r = day_rail();
    r.lines_known = false;
    let p = run(
        &jobs(json!([ask("a1", "c-loja", "loja-chefe", "Abrir?", 60)])),
        &r,
    );
    assert_eq!(p.title, "Ainda não li as linhas de Estado das sessões.");
    assert!(p.fronts.is_empty() && p.moving.is_empty());
    // the asks are still his: below, none hidden by a line it did not read
    assert_eq!(p.others.len(), 1);
    r.lines_refused = Some("A empresa não lê: expected value".into());
    assert_eq!(
        run(&jobs(json!([])), &r).title,
        "Não li as linhas de Estado das sessões: A empresa não lê: expected value."
    );
}

#[test]
fn a_read_that_failed_is_said_never_an_empty_part() {
    let read = |j: Read| build(NOW, OFFSET, j, &day_rail());
    // read, and none open: nothing is said, and the cards keep their next step
    let p = read(Ok(&jobs(json!([]))));
    assert!(p.unread.is_empty(), "{:?}", p.unread);
    let p = read(Err(DOWN.into()));
    assert_eq!(
        p.unread,
        ["Não li os seus pedidos agora: o duck-os não respondeu."]
    );
    // the cards stay, with their next step
    assert_eq!(p.fronts.len(), 3);
    assert_eq!(p.fronts[0].next.as_deref(), Some("o passo de blog"));
    let p = read(Ok("<html>"));
    assert_eq!(
        p.unread,
        ["Não li os seus pedidos agora: a resposta do duck-os não se lê."]
    );
}

#[test]
fn with_the_duck_os_down_the_cards_come_from_the_argos_alone() {
    let p = argos_only(NOW, OFFSET, &day_rail());
    assert_eq!(p.fronts.len(), 3);
    assert_eq!(
        p.unread,
        ["Os pedidos vêm do duck-os, que está fora do ar."]
    );
    assert_eq!(
        p.title,
        "3 frentes estão paradas em você. Uma anda sozinha."
    );
    assert!(p.others.is_empty());
}

#[test]
fn a_closed_row_is_no_card_and_does_not_move() {
    let mut r = day_rail();
    for x in &mut r.rows {
        x.open = false;
    }
    let p = run(&jobs(json!([])), &r);
    assert!(p.fronts.is_empty() && p.moving.is_empty());
}

#[test]
fn no_title_ever_says_a_session_name() {
    // Review of #141: a row with no front was titled "<name>, sem frente na linha".
    let mut r = day_rail();
    r.rows[0].front = None;
    r.rows[0].folder = Some("/casa/obras/site-novo".into());
    r.rows[3].front = None;
    r.rows[3].folder = Some("/casa/obras/fotos-app/".into());
    let mut bare = row("solta", "c-solta", "esperando", "x", Some("ele"), 3 * 3600);
    bare.front = None;
    r.rows.push(bare);
    let p = run(&jobs(json!([])), &r);
    let titles: Vec<_> = p.fronts.iter().map(|f| f.front.as_str()).collect();
    // the project of its folder, in words, else no name at all
    assert_eq!(
        titles,
        [
            "Uma sessão sem frente escrita",
            "o texto de domingo",
            "site-novo, sem frente escrita",
            "o endereço do revisor",
        ]
    );
    let moving: Vec<_> = p.moving.iter().map(|m| m.title.as_str()).collect();
    assert_eq!(moving, ["fotos-app, sem frente escrita"]);
    // Mutation: the name as a title -> "loja-chefe" or "vitrine" shows on the screen.
    for name in ["loja-chefe", "solta", "vitrine"] {
        assert!(
            titles.iter().chain(&moving).all(|t| !t.contains(name)),
            "{name}"
        );
    }
}

#[test]
fn a_newer_done_line_hides_an_ask_only_of_the_same_front() {
    // Review of #141: a session asks on front A, takes front B and ends it with "feito".
    let mut a = ask("a1", "c-x", "x", "Abrir a vitrine?", 3 * 3600);
    a["front"] = json!("a vitrine nova");
    let mut b = ask("a2", "c-y", "y", "Mandar o texto?", 3 * 3600);
    b["front"] = json!("O texto de domingo");
    let mut r = day_rail();
    r.rows
        .push(row("x", "c-x", "feito", "as fotos", None, 3600));
    r.rows
        .push(row("y", "c-y", "feito", "o texto de  domingo.", None, 3600));
    let p = run(&jobs(json!([a, b])), &r);
    // Mutation: the front not compared -> the ask of the vitrine vanishes with the photos done.
    assert_eq!(
        p.others.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(),
        ["a1"]
    );
}

#[test]
fn an_ask_with_no_front_is_hidden_by_any_newer_done_line_a_known_limit() {
    // Until the duck-os keeps each ask's front, a done line of front B hides the ask of front A
    // (plan, "limite conhecido"); the rule tightens by itself once the field comes.
    let mut r = day_rail();
    r.rows
        .push(row("x", "c-x", "feito", "as fotos", None, 3600));
    let j = jobs(json!([ask("a1", "c-x", "x", "Abrir a vitrine?", 3 * 3600)]));
    assert!(run(&j, &r).others.is_empty());
}

#[test]
fn an_ask_of_a_conversation_off_the_rail_is_never_hidden_a_known_limit() {
    // Step 6b: the done lines are the rail's, never the duck-os's table. The ask of a conversation
    // no row holds now (the row left the rail, or a /clear gave it another conversation) stays below
    // until he takes it off (AGENTS.md, the Panorama's paragraph).
    let mut r = with_lines(&[("c-depois-do-clear", "feito", 60)]);
    let j = jobs(json!([ask(
        "a1",
        "c-antes-do-clear",
        "x",
        "Abrir a vitrine?",
        3 * 3600
    )]));
    assert_eq!(run(&j, &r).others.len(), 1);
    // and a done line of a rail it did not read hides nothing
    r = with_lines(&[("c-x", "feito", 60)]);
    r.lines_known = false;
    let j = jobs(json!([ask("a1", "c-x", "x", "Abrir a vitrine?", 3 * 3600)]));
    assert_eq!(run(&j, &r).others.len(), 1);
}

#[test]
fn the_read_waits_for_a_duckos_of_before() {
    // Review of #156: a duck-os from before #239 answers the whole page (1.28 MB), and 4 of 13 reads
    // took more than 2 s; a read past the limit is the duck-os down, and the lens would say so with
    // it up. The limit stays 4 s whatever the order of the merges.
    const { assert!(READ_WITHIN_SECS >= 4) };
}

#[test]
fn the_turn_that_asks_never_hides_its_own_ask() {
    // Review of #156: the line's hour is the argosd's and the ask's is the duck-os's sync; a turn
    // that ends with feito and asks him something has both a second or two apart. An answer of his
    // never comes in under 5 s.
    let j = jobs(json!([ask("a1", "c-x", "x", "Abrir a vitrine?", 3600)]));
    let mut r = day_rail();
    r.rows.push(row("x", "c-x", "feito", "", None, 3600 - 2));
    assert_eq!(run(&j, &r).others.len(), 1, "the same turn");
    r.rows.last_mut().unwrap().line_at = Some(NOW - 3600 + 30);
    assert!(run(&j, &r).others.is_empty(), "a later turn");
}

#[test]
fn a_done_line_hides_only_the_asks_of_the_conversation_it_was_said_in() {
    // Review of #156: after a /resume of an old conversation, the row's conversation now is not the
    // one its done line was said in. Hiding the asks of the conversation now would hide too much.
    let j = jobs(json!([
        ask("a1", "c-velha", "x", "Abrir a vitrine?", 3 * 3600),
        ask("a2", "c-nova", "x", "Mandar o texto?", 3 * 3600),
    ]));
    let mut r = day_rail();
    let mut x = row("x", "c-nova", "feito", "", None, 3600);
    x.line_conversation = Some("c-velha".into());
    r.rows.push(x);
    assert_eq!(
        run(&j, &r)
            .others
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>(),
        ["a2"]
    );
    // a line with no conversation (an argosd from before) hides nothing
    r.rows.last_mut().unwrap().line_conversation = None;
    assert_eq!(run(&j, &r).others.len(), 2);
}

#[test]
fn a_refused_rail_hides_nothing_even_with_the_lines_known() {
    // Review of #156: a rule that looked at lines_known alone would pass the other tests.
    let mut r = with_lines(&[("c-x", "feito", 60)]);
    r.lines_refused = Some("A empresa não lê: x".into());
    assert!(r.lines_known);
    let j = jobs(json!([ask("a1", "c-x", "x", "Abrir a vitrine?", 3 * 3600)]));
    assert_eq!(run(&j, &r).others.len(), 1);
}

/// The window marks his items on the board against every open ask it read, before any is hidden
/// or merged: an ask a done line answers, or one drawn on the same line as another, is still open
/// in the duck-os, and argosd must not say it left the list (review of #231).
#[test]
fn the_open_ids_are_every_open_ask_read_before_hiding_or_merging() {
    let mut checked = ask("a3", "c-velha", "velha", "Ligar o setor?", 5 * 3600);
    checked["state"] = json!("checked");
    let mut list = json!({ "here": [ask("h1", "c-aqui", "aqui", "Trocar a chave?", 600)], "elsewhere": [
        ask("a1", "c-fim", "fim", "O título 1 ou o 2?", 3 * 3600),
        ask("a2", "c-anda", "anda", "Abrir a vitrine?", 3 * 3600),
        checked,
        ask("b1", "c-loja", "loja-chefe", "Abrir agora o posto loja-codigo, para cuidar dos seis PRs?", 50 * 60),
        ask("b2", "c-loja", "loja-chefe", "Abrir agora o posto loja-codigo, para cuidar dos sete PRs?", 20 * 60),
    ], "done": [], "cleared": [] });
    list["elsewhere"][0]["front"] = Value::Null;
    let r = with_lines(&[("c-fim", "feito", 3600)]);
    let p = run(&list.to_string(), &r);
    // a1 is hidden by its done line and b2 merged into b1's line: both still open
    let shown: Vec<&str> = p
        .fronts
        .iter()
        .flat_map(|f| f.asks.iter())
        .chain(p.others.iter())
        .map(|a| a.id.as_str())
        .collect();
    assert!(
        !shown.contains(&"a1") && !shown.contains(&"b2"),
        "{shown:?}"
    );
    let mut ids = p.open_ids.clone().expect("read");
    ids.sort();
    assert_eq!(ids, ["a1", "a2", "b1", "b2", "h1"]);
}

/// With no read of the duck-os there is no open list to vouch for: the window sends none, and
/// argosd says nothing is gone. A read with none open is an empty list.
#[test]
fn with_no_read_there_are_no_open_ids() {
    let read = |j: Read| build(NOW, OFFSET, j, &day_rail()).open_ids;
    assert_eq!(read(Ok(&jobs(json!([])))), Some(vec![]));
    assert_eq!(read(Err(DOWN.into())), None);
    assert_eq!(read(Ok("<html>")), None);
    assert_eq!(argos_only(NOW, OFFSET, &day_rail()).open_ids, None);
}
