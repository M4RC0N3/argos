//! Who owns a front (plan 2026-11-21, slice 3.4): a front is what a session's state line says in
//! `frente:`, the first session to say it owns it, and a second one is told who does, once. The
//! owner lets go when its line says `feito` or `livre`, when it says another front, or when the
//! session closes. Two fronts are one when their text without accents, case and spaces is the same
//! inside one product (the session's profile and folder, until the chiefs of slice 3.5).

use serde::{Deserialize, Serialize};

/// A session's last state line, as far as fronts go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateLine {
    /// The first word: andando, esperando, feito, livre or igual.
    pub word: String,
    /// What `frente:` says, as written; none when the line has no front.
    pub front: Option<String>,
}

/// The last `> **Estado:**` line of an answer outside a code block.
pub fn state_line(text: &str) -> Option<StateLine> {
    let rest = last_state(text)?;
    let mut parts = rest.split('·').map(str::trim);
    let word = parts.next().unwrap_or("").to_string();
    let front = parts
        .filter_map(|p| p.strip_prefix("frente:"))
        .map(|f| f.trim().to_string())
        .find(|f| !f.is_empty());
    Some(StateLine { word, front })
}

/// What follows `> **Estado:**` on the last such line of an answer, outside code blocks.
pub fn last_state(text: &str) -> Option<&str> {
    let mut fenced = false;
    let mut last = None;
    for raw in text.lines() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(rest) = raw.strip_prefix("> **Estado:**") {
            last = Some(rest.trim());
        }
    }
    last
}

/// The key two fronts are compared by: letters and digits only, with no accents and no case.
pub fn same(front: &str) -> String {
    front
        .chars()
        .flat_map(char::to_lowercase)
        .map(plain)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// A Latin letter without its accent; any other character as it is.
fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

/// One owned front.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub product: String,
    /// `same` of the front.
    pub same: String,
    /// The front as the owner wrote it.
    pub front: String,
    pub session: String,
    /// When it took the front, Unix seconds.
    pub since: i64,
}

/// A session already told who owns a front: it is not told again while that owner holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Told {
    pub session: String,
    pub product: String,
    pub same: String,
    pub owner: String,
}

/// What a session that came second is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub front: String,
    pub owner: String,
    pub since: i64,
}

/// What a turn changed, for the log (which never says the front).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub took: bool,
    pub released: bool,
    pub notice: Option<Notice>,
}

/// The owned fronts, as `~/.argos/fronts.json` keeps them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fronts {
    #[serde(default)]
    pub owners: Vec<Owner>,
    #[serde(default)]
    pub told: Vec<Told>,
}

impl Fronts {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    pub fn from_json(text: &str) -> Result<Fronts, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    /// A turn of `session` in `product` whose answer had `line`.
    pub fn turn(
        &mut self,
        session: &str,
        product: &str,
        line: Option<&StateLine>,
        now: i64,
    ) -> Outcome {
        let mut out = Outcome::default();
        let Some(line) = line else {
            return out;
        };
        match line.word.as_str() {
            "igual" => return out,
            "feito" | "livre" => {
                out.released = self.let_go(session, None);
                self.told.retain(|t| t.session != session);
                return out;
            }
            _ => {}
        }
        let Some(front) = line.front.as_deref() else {
            return out;
        };
        let key = same(front);
        if key.is_empty() {
            return out;
        }
        if self
            .owners
            .iter()
            .any(|o| o.session == session && o.product == product && o.same == key)
        {
            return out;
        }
        out.released = self.let_go(session, Some((product, &key)));
        if let Some(owner) = self
            .owners
            .iter()
            .find(|o| o.product == product && o.same == key)
        {
            let told = Told {
                session: session.into(),
                product: product.into(),
                same: key.clone(),
                owner: owner.session.clone(),
            };
            if !self.told.contains(&told) {
                out.notice = Some(Notice {
                    front: owner.front.clone(),
                    owner: owner.session.clone(),
                    since: owner.since,
                });
                self.told.push(told);
            }
            return out;
        }
        self.told
            .retain(|t| !(t.session == session && t.product == product && t.same == key));
        self.owners.push(Owner {
            product: product.into(),
            same: key,
            front: front.into(),
            session: session.into(),
            since: now,
        });
        out.took = true;
        out
    }

    /// Drops what `session` owns, but `keep`; whether it owned anything.
    fn let_go(&mut self, session: &str, keep: Option<(&str, &str)>) -> bool {
        let before = self.owners.len();
        self.owners.retain(|o| {
            o.session != session || keep.is_some_and(|(p, k)| o.product == p && o.same == k)
        });
        let gone = self.owners.len() != before;
        if gone {
            // Who was told about a front that is no longer owned may take it now.
            let owners = &self.owners;
            self.told.retain(|t| {
                owners
                    .iter()
                    .any(|o| o.session == t.owner && o.product == t.product && o.same == t.same)
            });
        }
        gone
    }

    /// `session` closed or left the rail: it owns nothing and was told nothing.
    pub fn closed(&mut self, session: &str) -> bool {
        let owned = self.let_go(session, None);
        let before = self.told.len();
        self.told.retain(|t| t.session != session);
        owned || self.told.len() != before
    }
}

/// `dd/mm hh:mm` of `at` (Unix seconds) at `offset` seconds from UTC.
pub fn stamp(at: i64, offset: i64) -> String {
    let local = at + offset;
    let (days, secs) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    format!(
        "{day:02}/{month:02} {:02}:{:02}",
        secs / 3600,
        secs % 3600 / 60
    )
}

/// The notice, as the session reads it in its next turn.
/// The most of the owner's front a notice carries, in characters: the text goes into another
/// session's context, and a state line has no limit of its own.
pub const FRONT_SHOWN: usize = 80;

pub fn notice_text(notice: &Notice, owner_name: &str, since: &str) -> String {
    let mut front: String = notice.front.chars().take(FRONT_SHOWN).collect();
    if notice.front.chars().count() > FRONT_SHOWN {
        front.push('…');
    }
    format!(
        "Aviso do Argos: a frente \"{front}\" já é da sessão {owner_name}, desde {since}. Antes de seguir, combine com a central se as duas sessões juntam, separam ou se uma delas fecha."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(word: &str, front: Option<&str>) -> StateLine {
        StateLine {
            word: word.into(),
            front: front.map(Into::into),
        }
    }

    #[test]
    fn the_last_state_line_outside_code_is_read() {
        let text = "Feito.\n\n> **Estado:** esperando · frente: velha · espera: ele\n\nMais texto.\n\n```\n> **Estado:** andando · frente: no código\n```\n\n> **Estado:** andando · frente: memória da janela · próximo: medir · prova: rodei\n";
        assert_eq!(
            state_line(text),
            Some(line("andando", Some("memória da janela")))
        );
    }

    #[test]
    fn a_line_without_a_front_declares_none_and_no_line_is_none() {
        assert_eq!(state_line("> **Estado:** livre"), Some(line("livre", None)));
        assert_eq!(
            state_line("> **Estado:** feito · frente: x · prova: vi"),
            Some(line("feito", Some("x")))
        );
        assert_eq!(state_line("Nada aqui."), None);
    }

    #[test]
    fn fronts_compare_without_accents_case_and_spaces() {
        assert_eq!(same("Memória da janela"), same("memoria da  janela"));
        assert_eq!(same("MEMÓRIA DA JANELA"), same("memória da janela"));
        assert_ne!(same("memória da janela"), same("memória do Mac"));
        assert_eq!(same("Ação Ç ü"), "acaocu");
    }

    #[test]
    fn punctuation_does_not_part_two_fronts() {
        assert_eq!(same("dono-de-frente"), same("Dono de frente."));
        assert_eq!(same("fatia 3.4"), same("fatia 34"));
        assert_ne!(same("fatia 3.4"), same("fatia 3.5"));
    }

    #[test]
    fn a_front_of_punctuation_alone_declares_nothing() {
        let mut f = Fronts::default();
        let dash = line("andando", Some("—"));
        assert_eq!(f.turn("a", "p", Some(&dash), 1), Outcome::default());
        assert!(f.owners.is_empty());
    }

    #[test]
    fn the_first_owns_and_the_second_is_told_once() {
        let mut f = Fronts::default();
        let mem = line("andando", Some("Memória da janela"));
        let took = f.turn("a", "p", Some(&mem), 100);
        assert!(took.took && took.notice.is_none());
        let other = line("esperando", Some("memoria da janela"));
        let told = f.turn("b", "p", Some(&other), 200);
        assert_eq!(
            told.notice,
            Some(Notice {
                front: "Memória da janela".into(),
                owner: "a".into(),
                since: 100
            })
        );
        assert!(!told.took);
        // The same turn again, or the next one, tells nothing more.
        assert_eq!(f.turn("b", "p", Some(&other), 300), Outcome::default());
        // The owner's own turns change nothing.
        assert_eq!(f.turn("a", "p", Some(&mem), 400), Outcome::default());
    }

    #[test]
    fn done_free_and_another_front_let_go_and_igual_keeps() {
        for word in ["feito", "livre"] {
            let mut f = Fronts::default();
            f.turn("a", "p", Some(&line("andando", Some("x"))), 1);
            assert_eq!(
                f.turn("a", "p", Some(&line("igual", None)), 2),
                Outcome::default()
            );
            assert_eq!(f.owners.len(), 1);
            let out = f.turn("a", "p", Some(&line(word, Some("x"))), 3);
            assert!(out.released, "{word}");
            assert!(f.owners.is_empty(), "{word}");
        }
        let mut f = Fronts::default();
        f.turn("a", "p", Some(&line("andando", Some("x"))), 1);
        let out = f.turn("a", "p", Some(&line("andando", Some("y"))), 2);
        assert!(out.released && out.took);
        assert_eq!(
            f.owners
                .iter()
                .map(|o| o.front.as_str())
                .collect::<Vec<_>>(),
            ["y"]
        );
    }

    #[test]
    fn a_closed_session_owns_nothing_and_the_next_one_takes_without_a_notice() {
        let mut f = Fronts::default();
        f.turn("a", "p", Some(&line("andando", Some("x"))), 1);
        f.turn("b", "p", Some(&line("andando", Some("x"))), 2);
        assert!(f.closed("a"));
        assert!(!f.closed("a"));
        let out = f.turn("b", "p", Some(&line("andando", Some("x"))), 3);
        assert!(out.took && out.notice.is_none());
        assert!(f.told.is_empty());
    }

    #[test]
    fn another_product_has_its_own_owner_and_no_line_changes_nothing() {
        let mut f = Fronts::default();
        f.turn("a", "p", Some(&line("andando", Some("x"))), 1);
        let out = f.turn("b", "q", Some(&line("andando", Some("x"))), 2);
        assert!(out.took && out.notice.is_none());
        assert_eq!(f.turn("a", "p", None, 3), Outcome::default());
        assert_eq!(f.owners.len(), 2);
    }

    #[test]
    fn the_stamp_and_the_notice() {
        // 2026-11-21 22:50:00 UTC, at -03:00.
        assert_eq!(stamp(1_795_301_400, -3 * 3600), "21/11 19:50");
        let n = Notice {
            front: "memória da janela".into(),
            owner: "k".into(),
            since: 0,
        };
        assert_eq!(
            notice_text(&n, "argos-plugins", "21/11 19:50"),
            "Aviso do Argos: a frente \"memória da janela\" já é da sessão argos-plugins, desde 21/11 19:50. Antes de seguir, combine com a central se as duas sessões juntam, separam ou se uma delas fecha."
        );
    }

    #[test]
    fn the_notice_carries_at_most_80_characters_of_the_front() {
        let n = Notice {
            front: "é".repeat(200),
            owner: "k".into(),
            since: 0,
        };
        let text = notice_text(&n, "outra", "21/11 19:50");
        let quoted = format!("\"{}…\"", "é".repeat(FRONT_SHOWN));
        assert!(text.contains(&quoted), "{text}");
        assert_eq!(FRONT_SHOWN, 80);
    }
}
