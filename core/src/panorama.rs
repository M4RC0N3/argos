//! The native Panorama lens. Pure: the shell reads his asks that wait
//! (`/api/terminal/jobs?pending=1`), the one read of the duck-os; the window sends the rail with
//! each row's last Estado line from the Argos, which also says which asks are answered; and the
//! window only draws what comes out.
//!
//! - One card for each front stopped on him: an open row whose line says `esperando` with
//!   `espera: ele`, the one that waits longest first, titled by the front in words, with how long
//!   it waits. On it, his open asks of that row's conversation now, never by the row's name (a row
//!   goes on in other conversations). A card with no ask says its line's next step.
//! - Then what moves without him: the open rows not stuck going on, or waiting on another session
//!   or on the outside (`espera: central` carries his step: neither).
//! - Last, the asks no session waits on now, the oldest first.
//! - An ask he answered goes away: a checked one, and one whose conversation has a line newer than
//!   it that says `feito` or `livre`. A newer line that goes on proves nothing of its ask.
//! - The same ask twice (its short line in plain words) is one line that says how many.
//! - Nothing it did not read is said as nothing (review of #137): with no lines the title says so,
//!   and a read that failed is a sentence in `unread`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of his open asks.
#[derive(Debug, Clone, Serialize)]
pub struct Ask {
    pub id: String,
    /// The line the list shows (`short_line`).
    pub short: String,
    /// Its words in full, for the detail.
    pub title: String,
    /// A decision (a question to answer) or a task (something to do).
    pub decision: bool,
    /// What the session recommends, in plain words.
    pub recommendation: Option<String>,
    /// Its first command, for the detail.
    pub command: Option<String>,
    /// How many open asks this line stands for.
    pub times: usize,
    /// The name of the session that asked it, or "uma sessão sem nome".
    pub from: String,
    /// "há 3 h".
    pub asked: String,
    #[serde(skip)]
    asked_at: i64,
    #[serde(skip)]
    conversation: Option<String>,
}

/// A front stopped on him.
#[derive(Debug, Clone, Serialize)]
pub struct Front {
    /// The front of its line, in words.
    pub front: String,
    /// How long it waits: the number and its unit, drawn apart ("40", "min").
    pub waited: String,
    pub unit: String,
    /// The session's name, for the detail only.
    pub session: String,
    /// Its line's next step, when no ask of his is open on it.
    pub next: Option<String>,
    pub asks: Vec<Ask>,
}

/// A session that moves without him: going on, or waiting on another session or on the outside.
#[derive(Debug, Clone, Serialize)]
pub struct Going {
    pub name: String,
    /// What the line shows: its front in words, else the project of its folder (`titled`); never
    /// the session's name (review of #141).
    pub title: String,
    pub front: Option<String>,
    pub next: Option<String>,
    /// "espera <whom>", when it waits.
    pub wait: Option<String>,
    /// The age of its line: "há 7 min".
    pub age: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Panorama {
    /// "HH:MM" of the read.
    pub read_at: String,
    pub title: String,
    /// What was not read, and why, one sentence each.
    pub unread: Vec<String>,
    pub fronts: Vec<Front>,
    pub moving: Vec<Going>,
    /// The asks no session waits on now, the oldest first.
    pub others: Vec<Ask>,
    /// Every open ask the read brought, before any is hidden by a done line or merged into
    /// another's line: what the window may vouch for as still open. None with no read.
    pub open_ids: Option<Vec<String>>,
}

/// The rail as the window sends it: its rows, open and closed, with what the company message says
/// of each.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Rail {
    #[serde(default)]
    pub rows: Vec<RailRow>,
    /// The company message of the profile came, with each row's last Estado line: without it, no
    /// line is known, and the lens never says that nothing is stopped (review of #137).
    #[serde(default)]
    pub lines_known: bool,
    /// Why the company message did not come: an `empresa.json` that does not read, the argosd
    /// silent. It wins over lines read before.
    #[serde(default)]
    pub lines_refused: Option<String>,
}

/// A row of the rail: its name, its conversation now and its last Estado line.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct RailRow {
    pub name: String,
    #[serde(default)]
    pub conversation: Option<String>,
    /// The front of its last Estado line.
    #[serde(default)]
    pub front: Option<String>,
    /// Its folder: the project, in words, of a row with no front.
    #[serde(default)]
    pub folder: Option<String>,
    /// The word of its last Estado line: andando, esperando, feito or livre.
    #[serde(default)]
    pub word: Option<String>,
    #[serde(default)]
    pub next: Option<String>,
    /// Whom its last Estado line says it waits on: `ele`, `central`, a session, `fora: …`.
    #[serde(default)]
    pub wait: Option<String>,
    /// When the turn that carried that line arrived, in Unix seconds.
    #[serde(default)]
    pub line_at: Option<i64>,
    /// The conversation of the turn that carried that line (`company::Line::conversation`), which
    /// a /resume since makes another than `conversation`. None from an argosd from before.
    #[serde(default)]
    pub line_conversation: Option<String>,
    #[serde(default)]
    pub open: bool,
    /// The company message calls it stuck.
    #[serde(default)]
    pub stuck: bool,
}

impl Rail {
    /// The rows carry the lines of the company message: it came, and nothing refused it since.
    fn read(&self) -> bool {
        self.lines_known && self.lines_refused.is_none()
    }
}

/// The lens's sentence when the shell has no Panorama to give.
pub const DOWN: &str = "O duck-os está fora do ar; o Panorama volta quando ele subir.";

/// How long the shell's read of his asks may take, in seconds. A duck-os from before #239 answers
/// the whole page (1.28 MB), and more than 2 s is common there; a read past this is the duck-os
/// down, and the lens would say so with it up (review of #156).
pub const READ_WITHIN_SECS: u64 = 4;

/// How long after an ask a done line must come to answer it, in seconds: the line's hour is the
/// argosd's and the ask's is the duck-os's sync, and the turn that asks and ends with feito has
/// both a second or two apart. An answer of his never comes in under this (review of #156).
const ANSWER_AFTER: i64 = 5;

/// The sentence for the asks with the duck-os down: the cards come from the Argos alone.
pub const ARGOS_ONLY: &str = "Os pedidos vêm do duck-os, que está fora do ar.";

/// The duck-os path the shell reads, his asks that wait and only those (`?pending=1`, duck-os
/// #239; one from before answers its whole page, whose `here` and `elsewhere` are the same), for the
/// profile: an id of the perfis table's shape is sent, anything else is left out. Never the
/// duck-os's table: the lines that answer an ask are the rail's (plan 2026-11-26, step 6b).
pub fn path(profile: Option<&str>) -> String {
    let id = profile.filter(|p| {
        !p.is_empty()
            && p.len() <= 64
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    });
    let q = id.map(|p| format!("&profile={p}")).unwrap_or_default();
    format!("/api/terminal/jobs?pending=1{q}")
}

const DAY: i64 = 86_400;
/// A line that says the work is over.
const HIDDEN: [&str; 2] = ["feito", "livre"];

/// Days from 1970-01-01 to a date of the proleptic Gregorian calendar.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `2026-11-25T14:00:00-03:00`, with fractions of a second or `Z`, in Unix seconds. One with no
/// zone is his wall clock (`offset`).
pub(crate) fn parse_at(text: &str, offset: i64) -> Option<i64> {
    let b = text.as_bytes();
    let num = |r: std::ops::Range<usize>| text.get(r)?.parse::<i64>().ok();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') {
        return None;
    }
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, s) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let mut rest = text.get(19..)?;
    if let Some(frac) = rest.strip_prefix('.') {
        rest = frac.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let zone = match rest {
        "" => offset,
        "Z" | "z" => 0,
        z if z.len() == 6 && (z.starts_with('+') || z.starts_with('-')) && &z[3..4] == ":" => {
            let v = z[1..3].parse::<i64>().ok()? * 3600 + z[4..6].parse::<i64>().ok()? * 60;
            if z.starts_with('-') { -v } else { v }
        }
        _ => return None,
    };
    Some(days_from_civil(y, mo, d) * DAY + h * 3600 + mi * 60 + s - zone)
}

fn clock(at: i64, offset: i64) -> String {
    let s = (at + offset).rem_euclid(DAY);
    format!("{:02}:{:02}", s / 3600, s % 3600 / 60)
}

/// How long ago, in the words of the company map: "agora", "há 7 min", "há 3 h", "há 2 dias".
fn ago(at: i64, now: i64) -> String {
    match (now - at).max(0) {
        s if s < 60 => "agora".into(),
        s if s < 3600 => format!("há {} min", s / 60),
        s if s < DAY => format!("há {} h", s / 3600),
        s if s < 2 * DAY => "há 1 dia".into(),
        s => format!("há {} dias", s / DAY),
    }
}

/// How long a card waits, the number apart from its unit: ("40", "min"), ("2", "h"), ("3", "dias").
fn waited(at: i64, now: i64) -> (String, String) {
    match (now - at).max(0) {
        s if s < 3600 => ((s / 60).max(1).to_string(), "min".into()),
        s if s < DAY => ((s / 3600).to_string(), "h".into()),
        s if s < 2 * DAY => ("1".into(), "dia".into()),
        s => ((s / DAY).to_string(), "dias".into()),
    }
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Longest a recommendation is shown, in characters.
const SAID_MAX: usize = 240;

/// A text cut to `max` characters at a word, with "…" when cut.
fn cut(t: &str, max: usize) -> String {
    match t.char_indices().nth(max) {
        None => t.to_string(),
        Some((at, _)) => {
            let head = &t[..at];
            let head = head.rsplit_once(' ').map_or(head, |(h, _)| h);
            format!("{}…", head.trim_end_matches([',', ';', ':', ' ']))
        }
    }
}

/// The plain words of the duck-os's HTML: no tags, the common entities read, the spaces one.
fn unhtml(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                out.push(' ');
            }
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&");
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // a tag between a word and its punctuation leaves a space before it
    [",", ".", ";", ":", "!", "?", ")"]
        .iter()
        .fold(out, |t, p| t.replace(&format!(" {p}"), p))
}

/// Words compared without case, accents or punctuation.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_alphanumeric() {
            out.push(c);
        } else if c.is_whitespace() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim().to_string()
}

/// Longest short line, in characters, before the cut at a word.
const SHORT_MAX: usize = 62;

/// The line the list shows for an ask (sample C, approved with direction 2): without the duck-os's
/// "(pedido <id>)" and the question mark; its first clause (up to the first comma outside
/// parentheses and brackets) when it has five words or more; else its words cut at a word within
/// `SHORT_MAX` characters, with "…". A title the session writes short is for later: it changes the
/// sessions' vocabulary.
pub fn short_line(title: &str) -> String {
    let mut t = title.trim().to_string();
    if let Some(at) = t.rfind("(pedido ")
        && t[at..].trim_end().ends_with(')')
    {
        t.truncate(at);
    }
    let t = t.trim().trim_end_matches('?').trim();
    let mut depth = 0i32;
    let mut first = t;
    for (i, c) in t.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth <= 0 && t[i..].starts_with(", ") => {
                first = &t[..i];
                break;
            }
            _ => {}
        }
    }
    let t = if first.len() < t.len() && first.split_whitespace().count() >= 5 {
        first
    } else {
        t
    };
    cut(t, SHORT_MAX)
}

/// His open asks, the oldest first, without what he already answered: the checked ones, and those
/// of a conversation in which a rail row's last Estado line, said more than `ANSWER_AFTER` after
/// the ask, says the work is over (`HIDDEN`), of the ask's front when the ask carries one. The
/// conversation is the one of the turn that said the line, never the row's now (a /resume). A
/// rail it did not read hides nothing, nor a line from an argosd that keeps no conversation, and
/// the ask of a conversation no row's line was said in (the row left the rail, or has said no line
/// since the argosd started) stays: a known limit (plan 2026-11-26, step 6b).
fn asks(jobs: &Value, rail: &Rail, now: i64, offset: i64) -> Vec<Ask> {
    let over: Vec<(String, i64, Option<String>)> = if rail.read() {
        rail.rows
            .iter()
            .filter(|r| {
                r.word
                    .as_deref()
                    .is_some_and(|w| HIDDEN.contains(&w.trim()))
            })
            .filter_map(|r| {
                Some((
                    r.line_conversation.clone()?,
                    r.line_at?,
                    r.front.as_deref().map(plain).filter(|f| !f.is_empty()),
                ))
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    for key in ["here", "elsewhere"] {
        for j in jobs
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if text(j, "state").as_deref() != Some("open") {
                continue;
            }
            let conversation = text(j, "sessionId");
            let asked_at = text(j, "askedAt")
                .and_then(|t| parse_at(&t, offset))
                .unwrap_or(now);
            // With the ask's front (the duck-os keeps it from the turn that asked), only a done
            // line of that front answers it; with none, any newer done line does: a known limit
            // (plan), which a done line of another front crosses (review of #141).
            let front = text(j, "front").map(|f| plain(&f));
            if over.iter().any(|(c, at, line_front)| {
                Some(c) == conversation.as_ref()
                    && *at > asked_at + ANSWER_AFTER
                    && front
                        .as_ref()
                        .is_none_or(|f| line_front.as_ref() == Some(f))
            }) {
                continue;
            }
            let title = text(j, "title").unwrap_or_default();
            out.push(Ask {
                id: text(j, "id").unwrap_or_default(),
                short: short_line(&title),
                title,
                decision: text(j, "kind").as_deref() == Some("decision"),
                recommendation: text(j, "recommendationHtml")
                    .map(|h| cut(&unhtml(&h), SAID_MAX))
                    .filter(|r| !r.is_empty()),
                command: j
                    .get("commands")
                    .and_then(Value::as_array)
                    .and_then(|c| {
                        c.iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .find(|c| !c.is_empty())
                    })
                    .map(str::to_string),
                times: 1,
                from: text(j, "sessionName").unwrap_or_else(|| "uma sessão sem nome".into()),
                asked: ago(asked_at, now),
                asked_at,
                conversation,
            });
        }
    }
    out.sort_by_key(|a| a.asked_at);
    out
}

/// The same ask twice (its short line in plain words) is one line that says how many; the first
/// stays, with its words.
fn merged(asks: Vec<Ask>) -> Vec<Ask> {
    let mut out: Vec<Ask> = Vec::new();
    for a in asks {
        match out.iter_mut().find(|o| plain(&o.short) == plain(&a.short)) {
            Some(o) => o.times += 1,
            None => out.push(a),
        }
    }
    out
}

/// A row's title on the screen: the front of its line; with none, the project of its folder (its
/// last part, as "argos" or "monca-app") with "sem frente escrita"; with neither, "Uma sessão sem
/// frente escrita". Never the session's name (review of #141).
fn titled(r: &RailRow) -> String {
    if let Some(front) = r.front.as_deref().map(str::trim).filter(|f| !f.is_empty()) {
        return front.to_string();
    }
    match r
        .folder
        .as_deref()
        .map(|f| f.trim_end_matches('/'))
        .and_then(|f| f.rsplit('/').next())
        .filter(|p| !p.is_empty())
    {
        Some(project) => format!("{project}, sem frente escrita"),
        None => "Uma sessão sem frente escrita".into(),
    }
}

/// The rows stopped on him: open, `esperando` with `espera: ele`, the oldest line first.
fn stopped_on_him(rail: &Rail) -> Vec<&RailRow> {
    if !rail.read() {
        return Vec::new();
    }
    let mut rows: Vec<&RailRow> = rail
        .rows
        .iter()
        .filter(|r| {
            r.open
                && r.line_at.is_some()
                && r.word.as_deref() == Some("esperando")
                && r.wait.as_deref().map(str::trim) == Some("ele")
        })
        .collect();
    rows.sort_by_key(|r| r.line_at);
    rows
}

/// What moves without him: the open rows not stuck whose line says `andando`, or `esperando` on
/// someone who is not him nor the central that carries his step; the newest line first.
fn moving(rail: &Rail, now: i64) -> Vec<Going> {
    if !rail.read() {
        return Vec::new();
    }
    let mut out: Vec<(i64, Going)> = rail
        .rows
        .iter()
        .filter(|r| r.open && !r.stuck)
        .filter_map(|r| {
            let wait = r.wait.as_deref().map(str::trim).filter(|w| !w.is_empty());
            let goes = match r.word.as_deref() {
                Some("andando") => true,
                Some("esperando") => wait.is_some_and(|w| w != "ele" && w != "central"),
                _ => false,
            };
            let at = r.line_at?;
            goes.then(|| {
                (
                    at,
                    Going {
                        name: r.name.clone(),
                        title: titled(r),
                        front: r.front.clone(),
                        next: r.next.clone(),
                        wait: wait
                            .filter(|_| r.word.as_deref() == Some("esperando"))
                            .map(|w| format!("espera {w}")),
                        age: ago(at, now),
                    },
                )
            })
        })
        .collect();
    out.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    out.into_iter().map(|(_, g)| g).collect()
}

/// The top sentence: the fronts stopped on him and those that move alone, only from lines it read.
fn title(rail: &Rail, stopped: usize, going: usize) -> String {
    if let Some(why) = &rail.lines_refused {
        let why = why.trim();
        let stop = if why.ends_with(['.', '!', '?']) {
            ""
        } else {
            "."
        };
        return format!("Não li as linhas de Estado das sessões: {why}{stop}");
    }
    if !rail.lines_known {
        return "Ainda não li as linhas de Estado das sessões.".into();
    }
    let stopped = match stopped {
        0 => "Nenhuma frente está parada em você.".to_string(),
        1 => "Uma frente está parada em você.".to_string(),
        n => format!("{n} frentes estão paradas em você."),
    };
    let going = match going {
        0 => "Nenhuma anda sozinha.".to_string(),
        1 => "Uma anda sozinha.".to_string(),
        n => format!("{n} andam sozinhas."),
    };
    format!("{stopped} {going}")
}

/// The cards, each with his asks of its conversation now; the asks left over.
fn cards(rail: &Rail, mut open: Vec<Ask>, now: i64) -> (Vec<Front>, Vec<Ask>) {
    let mut out = Vec::new();
    for r in stopped_on_him(rail) {
        let (mine, rest): (Vec<Ask>, Vec<Ask>) = open
            .into_iter()
            .partition(|a| r.conversation.is_some() && a.conversation == r.conversation);
        open = rest;
        let asks = merged(mine);
        let (number, unit) = waited(r.line_at.unwrap_or(now), now);
        out.push(Front {
            front: titled(r),
            waited: number,
            unit,
            session: r.name.clone(),
            next: if asks.is_empty() {
                r.next.clone()
            } else {
                None
            },
            asks,
        });
    }
    (out, merged(open))
}

/// A Unix second as the duck-os writes `askedAt`: `2026-11-25T10:00:00Z`.
fn iso(at: i64) -> String {
    let days = at.div_euclid(DAY);
    let s = at.rem_euclid(DAY);
    // the inverse of `days_from_civil`
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}

/// The words of a recommendation as the duck-os's HTML of them, for `unhtml` to read back.
fn html_of(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A profile's open requests of the Argos (`pending_list`, its row's and the other rows'), as the
/// duck-os's read of his asks, for `build` (the profile whose Pendências are the Argos's). A
/// request an agent checked is the duck-os's `checked`, one he took off or that left by a proof is
/// none. An Argos request has no `front`: any newer done line of its conversation answers it, the
/// limit `asks` already names.
pub fn from_argos(items: &[crate::pending::Item]) -> String {
    use crate::pending::{Kind, State};
    let here: Vec<Value> = items
        .iter()
        .filter(|i| i.state == State::Open)
        .map(|i| {
            let mut j = serde_json::json!({
                "id": i.id,
                "state": if i.note.is_some() { "checked" } else { "open" },
                "askedAt": iso(i.seen_at),
                "kind": if i.kind == Kind::Decision { "decision" } else { "task" },
                "title": i.title,
                "commands": i.commands,
            });
            if let Some(c) = &i.conversation {
                j["sessionId"] = c.clone().into();
            }
            if let Some(n) = &i.session_name {
                j["sessionName"] = n.clone().into();
            }
            if let Some(r) = &i.recommendation {
                j["recommendationHtml"] = html_of(r).into();
            }
            j
        })
        .collect();
    serde_json::json!({ "here": here, "elsewhere": [] }).to_string()
}

/// The duck-os's read: its body, or why there is none, in words ("o duck-os não respondeu").
pub type Read<'a> = Result<&'a str, String>;

/// Why a body that came is no part: it is no JSON object.
const NOT_READ: &str = "a resposta do duck-os não se lê";

fn parse(body: Read) -> Result<Value, String> {
    body.and_then(|b| {
        serde_json::from_str::<Value>(b)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| NOT_READ.to_string())
    })
}

/// The lens, from the hour (`now`, Unix seconds), his zone (`offset`, seconds east of UTC), the
/// duck-os's read of his asks and the rail. A read that failed is said, with why, and never shown
/// as an empty part; one that came with none open says nothing.
pub fn build(now: i64, offset: i64, jobs: Read, rail: &Rail) -> Panorama {
    let mut unread = Vec::new();
    let mut open_ids = None;
    let open = match parse(jobs) {
        Ok(j) => {
            open_ids = Some(read_ids(&j));
            asks(&j, rail, now, offset)
        }
        Err(why) => {
            unread.push(format!("Não li os seus pedidos agora: {why}."));
            Vec::new()
        }
    };
    let (fronts, others) = cards(rail, open, now);
    let moving = moving(rail, now);
    Panorama {
        read_at: clock(now, offset),
        title: title(rail, fronts.len(), moving.len()),
        unread,
        fronts,
        moving,
        others,
        open_ids,
    }
}

/// The id of every open ask of the read, as the duck-os sent them.
fn read_ids(jobs: &Value) -> Vec<String> {
    ["here", "elsewhere"]
        .iter()
        .flat_map(|key| {
            jobs.get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .filter(|j| text(j, "state").as_deref() == Some("open"))
        .filter_map(|j| text(j, "id"))
        .collect()
}

/// The lens with the duck-os down: the cards and what moves, from the Argos alone.
pub fn argos_only(now: i64, offset: i64, rail: &Rail) -> Panorama {
    let (fronts, _) = cards(rail, Vec::new(), now);
    let moving = moving(rail, now);
    Panorama {
        read_at: clock(now, offset),
        title: title(rail, fronts.len(), moving.len()),
        unread: vec![ARGOS_ONLY.into()],
        fronts,
        moving,
        others: Vec::new(),
        open_ids: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instant_reads_with_its_zone_or_as_his_wall_clock() {
        assert_eq!(
            parse_at("2026-11-25T12:48:00+00:00", 0),
            Some(1_795_610_880)
        );
        assert_eq!(
            parse_at("2026-11-25T09:48:00-03:00", 0),
            Some(1_795_610_880)
        );
        assert_eq!(
            parse_at("2026-11-25T12:48:00.512345Z", 0),
            Some(1_795_610_880)
        );
        assert_eq!(
            parse_at("2026-11-25T09:48:00", -3 * 3600),
            Some(1_795_610_880)
        );
        assert_eq!(parse_at("2026-11-25", 0), None);
        assert_eq!(parse_at("2026-13-25T09:48:00Z", 0), None);
        assert_eq!(parse_at("ontem", 0), None);
    }

    #[test]
    fn a_wait_reads_as_a_number_and_its_unit() {
        let now = 1_000_000;
        assert_eq!(waited(now - 20, now), ("1".into(), "min".into()));
        assert_eq!(waited(now - 40 * 60, now), ("40".into(), "min".into()));
        assert_eq!(waited(now - 2 * 3600, now), ("2".into(), "h".into()));
        assert_eq!(waited(now - DAY - 5, now), ("1".into(), "dia".into()));
        assert_eq!(waited(now - 3 * DAY, now), ("3".into(), "dias".into()));
    }
}
