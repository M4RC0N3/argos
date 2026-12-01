//! The state of a session, read from the file the Janus emitter writes for it, and the process
//! that owns a pid.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::proto::OutsideView;
use crate::reading::Reading;

/// The harness whose records argos reads: `~/.janus/sessions/claude-code-<session_id>.json`.
const HARNESS: &str = "claude-code";
/// How far up the parent chain an owner is looked for.
const MAX_HOPS: usize = 64;
/// The longest title an outside session shows.
const TITLE_MAX: usize = 200;

/// The fields of a Janus state file that argos reads; the others are ignored.
#[derive(Deserialize, Clone, Debug)]
pub struct JanusRecord {
    pub harness: String,
    pub session_id: String,
    pub state: String,
    pub reason: Option<String>,
    pub pid: Option<u32>,
    pub background: Option<serde_json::Value>,
    pub updated_at: Option<String>,
    /// When the session entered its state, `YYYY-MM-DDTHH:MM:SSZ`; any other value reads as none
    /// and leaves the rest of the record as it was.
    pub since: Option<serde_json::Value>,
    pub cwd: Option<String>,
    pub title: Option<String>,
    /// The last line the session said, as the emitter trims it.
    pub last_line: Option<String>,
    pub host: Option<JanusHost>,
    /// How the session opened (`startup`, `resume`, `clear`, `compact`), only on the record its
    /// start wrote: a record without it came after the start hooks.
    #[serde(default)]
    pub opened: Option<String>,
}

/// The application a session runs in, as Janus found it up the process chain, and the terminal's
/// own id for it (iTerm's session id; `argos:<key>` for a session of argos).
#[derive(Deserialize, Clone, Debug)]
pub struct JanusHost {
    pub app: Option<String>,
    pub session: Option<String>,
}

/// Where a session outside argos lives.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Host {
    Iterm,
    ClaudeApp,
    Other,
}

/// The host of a record, by the application's bundle name.
pub fn host_of(rec: &JanusRecord) -> Host {
    let app = rec
        .host
        .as_ref()
        .and_then(|h| h.app.as_deref())
        .unwrap_or("");
    match app.trim_end_matches('/').rsplit('/').next().unwrap_or("") {
        "iTerm.app" => Host::Iterm,
        "claude.app" | "Claude.app" => Host::ClaudeApp,
        _ => Host::Other,
    }
}

/// Whether a record is of a Claude Code that argos started as session `key` (Janus reads the
/// session's `ARGOS_SESSION` into `argos:<key>`). Seen outside argos, it outlived the process argos
/// gave it: one of an earlier life of argosd still shutting down, or one that moved into Claude
/// Code's own background process (its remote control), which an argosd restart does not end.
pub fn left_by(rec: &JanusRecord, key: &str) -> bool {
    rec.host
        .as_ref()
        .and_then(|h| h.session.as_deref())
        .and_then(|s| s.strip_prefix("argos:"))
        == Some(key)
}

/// Whose a Janus pid is: a session's own Claude Code, another Claude Code started inside a
/// session, or a session outside argos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Own(String),
    Inside(String),
    Outside,
}

/// The row of a session outside argos: none without a folder, and at most 200 characters of its
/// title.
pub fn outside_view(rec: &JanusRecord, reading: Reading, profile: &str) -> Option<OutsideView> {
    let cwd = rec.cwd.clone()?;
    let (activity, reason) = activity_of(Some(rec));
    let title = rec
        .title
        .as_ref()
        .map(|t| t.chars().take(TITLE_MAX).collect());
    Some(OutsideView {
        claude_session_id: rec.session_id.clone(),
        cwd,
        title,
        activity,
        reason,
        host: host_of(rec),
        reading,
        profile: profile.to_string(),
    })
}

/// What a session is doing, as facts from its Janus file.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Starting,
    Working,
    Waiting,
    /// A finished turn that left a command running: neither at work, as a dev server never ends,
    /// nor stopped, as something of his still runs.
    Background,
    Idle,
    /// No record says what the session does: no Janus on this Mac, or none of its own came in its
    /// first `OPENING_SECS`. argos types nothing into it (an Enter could answer a permission
    /// nobody sees).
    Unknown,
}

/// How long, in seconds, a session with no record of its own counts as opening after its process
/// starts (born or resumed): the emitter writes a record as a session starts (`SessionStart`),
/// and a central may first wait up to a minute for the MCP hub. One with no record after that
/// gets none from this Mac's hooks (the island made the folder, the hooks write elsewhere, a
/// profile without the emitter), and nothing says what it does.
pub const OPENING_SECS: i64 = 120;

/// A session with no record of its own, whose process started `age` seconds ago (None: not
/// known): opening for its first `opening` seconds while this Mac has the Janus folder, of
/// unknown state after that, and at once on a Mac with no Janus. Per session, so neither an empty
/// folder nor a record of some other conversation (stale or alive) decides it.
pub fn without_record(janus: bool, age: Option<i64>, opening: i64) -> Activity {
    match age {
        Some(age) if janus && age < opening => Activity::Starting,
        _ => Activity::Unknown,
    }
}

/// A Claude Code record, or nothing (invalid JSON, another harness).
pub fn parse_janus(json: &str) -> Option<JanusRecord> {
    serde_json::from_str::<JanusRecord>(json)
        .ok()
        .filter(|r| r.harness == HARNESS)
}

impl JanusRecord {
    /// When the session entered its state, in Unix seconds: every turn, wherever it came from,
    /// ends in a new one.
    pub fn since_secs(&self) -> Option<i64> {
        utc_seconds(self.since.as_ref()?.as_str()?)
    }

    /// The record's own times, `updated_at` and `since`, in Unix seconds, each None when it does
    /// not read: what `pid::reused` holds a record's process against.
    pub fn written_secs(&self) -> [Option<i64>; 2] {
        [
            self.updated_at.as_deref().and_then(utc_seconds),
            self.since_secs(),
        ]
    }
}

/// Unix seconds of a UTC time as Janus writes it, `YYYY-MM-DDTHH:MM:SSZ`, and None for anything
/// else: the rule of Janus's own reader (`core/src/time.rs` in the janus repository).
pub fn utc_seconds(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    let shaped = b.len() == 20
        && b.iter().enumerate().all(|(i, &c)| match i {
            4 | 7 => c == b'-',
            10 => c == b'T',
            13 | 16 => c == b':',
            19 => c == b'Z',
            _ => c.is_ascii_digit(),
        });
    if !shaped {
        return None;
    }
    let n = |from: usize, to: usize| text[from..to].parse::<i64>().ok();
    let (year, month, day) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (hour, minute, second) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let month_days = match month {
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 31,
    };
    if !(1..=12).contains(&month)
        || !(1..=month_days).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    // Days from 1970-01-01. The year starts in March, so the leap day falls at its end.
    let y = if month <= 2 { year - 1 } else { year };
    let (era, of_era) = (y.div_euclid(400), y.rem_euclid(400));
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// What a session said last, for the line of its card; none in a record with no line.
pub fn line_of(json: &str) -> Option<String> {
    let line = parse_janus(json)?.last_line?;
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// Whether `background` counts any of `what`. A malformed count is none.
fn running(rec: &JanusRecord, what: &str) -> bool {
    rec.background
        .as_ref()
        .and_then(|b| b.get(what))
        .and_then(serde_json::Value::as_u64)
        .is_some_and(|n| n > 0)
}

/// The activity and, while it waits for the person, why: `question`, `permission` or `failed`.
pub fn activity_of(rec: Option<&JanusRecord>) -> (Activity, Option<String>) {
    let Some(rec) = rec else {
        return (Activity::Starting, None);
    };
    match (rec.state.as_str(), rec.reason.as_deref()) {
        ("working", _) => (Activity::Working, None),
        // An agent left running (subagent, workflow) was delegated to and goes on by itself; a
        // command alone is his to look at or to stop.
        ("waiting", Some("finished")) if running(rec, "agents") => (Activity::Working, None),
        ("waiting", Some("finished")) if running(rec, "tasks") => (Activity::Background, None),
        ("waiting", Some("finished")) => (Activity::Idle, None),
        ("waiting", Some(why @ ("question" | "permission" | "failed"))) => {
            (Activity::Waiting, Some(why.to_string()))
        }
        _ => (Activity::Starting, None),
    }
}

/// The activity of a session whose record says `activity`, given whether its screen shows Claude
/// Code at work with its input box (`input_box::working`), asked only of a permission. No hook
/// fires between a permission granted, by him or by auto mode, and the end of the command it
/// allowed, so the record says "permission" for as long as the command runs (defect of 16/11).
/// Claude Code draws the question in place of the box: the box back, with the spinner over it,
/// says the permission was granted, and the session works.
pub fn answered(
    activity: (Activity, Option<String>),
    working: impl FnOnce() -> bool,
) -> (Activity, Option<String>) {
    match activity {
        (Activity::Waiting, Some(why)) if why == "permission" && working() => {
            (Activity::Working, None)
        }
        other => other,
    }
}

/// `pid ppid` lines, as `ps -axo pid=,ppid=` prints them, into pid → parent.
pub fn parse_ps(out: &str) -> HashMap<u32, u32> {
    out.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let pid = fields.next()?.parse().ok()?;
            let ppid = fields.next()?.parse().ok()?;
            Some((pid, ppid))
        })
        .collect()
}

/// Whose `pid` is: up the parent chain from `pid` itself until a pid of `children` (the child of
/// a session's PTY, mapped to its key). Another live Janus pid met on the way first makes `pid`
/// a Claude Code started inside that session, not the session's own. Stops at 1, at an unknown
/// pid, or after 64 hops.
pub fn owner(
    pid: u32,
    parents: &HashMap<u32, u32>,
    children: &HashMap<u32, String>,
    janus_pids: &HashSet<u32>,
) -> Owner {
    let mut inside = false;
    let mut cur = pid;
    for _ in 0..MAX_HOPS {
        if let Some(key) = children.get(&cur) {
            return if inside {
                Owner::Inside(key.clone())
            } else {
                Owner::Own(key.clone())
            };
        }
        if cur <= 1 {
            return Owner::Outside;
        }
        let Some(&parent) = parents.get(&cur) else {
            return Owner::Outside;
        };
        inside |= janus_pids.contains(&parent);
        cur = parent;
    }
    Owner::Outside
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reading::Reading;
    use std::collections::HashSet;

    #[test]
    fn a_permission_with_the_input_box_back_was_answered() {
        let asks = |why: &str| (Activity::Waiting, Some(why.to_string()));
        assert_eq!(
            answered(asks("permission"), || true),
            (Activity::Working, None)
        );
        assert_eq!(answered(asks("permission"), || false), asks("permission"));
        // A question or a failed turn waits on him with the box on the screen too, and the screen
        // is read for none of them.
        let unread = || -> bool { panic!("the screen is read only for a permission") };
        assert_eq!(answered(asks("question"), unread), asks("question"));
        assert_eq!(answered(asks("failed"), unread), asks("failed"));
        for other in [
            (Activity::Idle, None),
            (Activity::Working, None),
            (Activity::Starting, None),
        ] {
            assert_eq!(answered(other.clone(), unread), other);
        }
    }

    const ID: &str = "f2a9c4e7-1b3d-4f6e-9a8c-2d4b6f8e0a17";

    #[test]
    fn a_start_record_carries_opened() {
        let start = r#"{"harness":"claude-code","session_id":"s","state":"waiting","reason":"finished","opened":"resume"}"#;
        assert_eq!(
            parse_janus(start).unwrap().opened.as_deref(),
            Some("resume")
        );
        let after =
            r#"{"harness":"claude-code","session_id":"s","state":"waiting","reason":"finished"}"#;
        assert_eq!(parse_janus(after).unwrap().opened, None);
    }

    #[test]
    fn a_record_gives_its_last_line() {
        let json = r#"{"harness":"claude-code","session_id":"s","state":"working","last_line":"  Auditoria dos oráculos  "}"#;
        assert_eq!(line_of(json).as_deref(), Some("Auditoria dos oráculos"));
    }

    #[test]
    fn a_record_with_no_line_gives_none() {
        for last in ["null", "\"\"", "\"   \""] {
            let json = format!(
                r#"{{"harness":"claude-code","session_id":"s","state":"working","last_line":{last}}}"#
            );
            assert_eq!(line_of(&json), None, "{json}");
        }
        let without = r#"{"harness":"claude-code","session_id":"s","state":"working"}"#;
        assert_eq!(line_of(without), None);
    }

    #[test]
    fn neither_broken_json_nor_another_harness_gives_a_line() {
        assert_eq!(line_of("{ not json"), None);
        let other = r#"{"harness":"codex","session_id":"s","state":"working","last_line":"x"}"#;
        assert_eq!(line_of(other), None);
    }

    #[test]
    fn a_session_with_no_record_is_opening_unless_this_mac_has_no_janus() {
        // Mutation: Starting either way -> on a Mac with no Janus every session says "abrindo"
        // for good, and a rename is refused for good.
        assert_eq!(without_record(true, Some(0), 120), Activity::Starting);
        assert_eq!(without_record(false, Some(0), 120), Activity::Unknown);
        assert_eq!(
            serde_json::to_string(&Activity::Unknown).unwrap(),
            "\"unknown\""
        );
    }

    #[test]
    fn a_session_with_no_record_of_its_own_opens_only_for_a_while() {
        // Mutation: opening for good -> on a Mac whose Janus folder exists and whose hooks write
        // no record there (the island makes the folder; the hooks write elsewhere), every session
        // says "abrindo" for good and a rename is refused for good. Unknown from birth -> right
        // after a restart of a healthy Mac, the folder empty, a rename only changes the rail and
        // the name Claude Code shows is another.
        assert_eq!(without_record(true, Some(0), 120), Activity::Starting);
        assert_eq!(without_record(true, Some(119), 120), Activity::Starting);
        assert_eq!(without_record(true, Some(120), 120), Activity::Unknown);
        assert_eq!(without_record(true, Some(3600), 120), Activity::Unknown);
        // A process whose start is not known says nothing of opening.
        assert_eq!(without_record(true, None, 120), Activity::Unknown);
        // The window is the caller's.
        assert_eq!(without_record(true, Some(5), 1), Activity::Unknown);
    }

    fn rec(state: &str, reason: Option<&str>, background: bool) -> JanusRecord {
        parse_janus(
            &serde_json::json!({"v":1,"harness":"claude-code","session_id":ID,"state":state,"reason":reason,
            "pid":49072,"background": if background { serde_json::json!({"agents":1}) } else { serde_json::Value::Null }})
            .to_string(),
        )
        .unwrap()
    }

    #[test]
    fn activity_follows_the_janus_record() {
        assert_eq!(activity_of(None), (Activity::Starting, None));
        assert_eq!(
            activity_of(Some(&rec("working", None, false))).0,
            Activity::Working
        );
        assert_eq!(
            activity_of(Some(&rec("waiting", Some("finished"), false))).0,
            Activity::Idle
        );
        assert_eq!(
            activity_of(Some(&rec("waiting", Some("finished"), true))).0,
            Activity::Working
        );
        for why in ["question", "permission", "failed"] {
            assert_eq!(
                activity_of(Some(&rec("waiting", Some(why), false))),
                (Activity::Waiting, Some(why.into()))
            );
        }
    }

    #[test]
    fn only_claude_code_records_are_read() {
        assert!(parse_janus(r#"{"harness":"codex","session_id":"x","state":"working"}"#).is_none());
        assert!(parse_janus("not json").is_none());
    }

    #[test]
    fn owner_is_found_up_the_parent_chain() {
        let parents = parse_ps("  100     1\n  200   100\n  300   200\n  400     1\n");
        let children: HashMap<u32, String> = [(200, "k".to_string())].into();
        let janus: HashSet<u32> = [300, 400].into();
        assert_eq!(
            owner(300, &parents, &children, &janus),
            Owner::Own("k".into())
        );
        assert_eq!(
            owner(200, &parents, &children, &janus),
            Owner::Own("k".into())
        );
        assert_eq!(owner(400, &parents, &children, &janus), Owner::Outside);
        assert_eq!(owner(999, &parents, &children, &janus), Owner::Outside);
    }

    #[test]
    fn a_second_claude_inside_a_session_is_not_its_own() {
        let parents: HashMap<u32, u32> = [(11, 10), (12, 11), (13, 12), (50, 1)].into();
        let children: HashMap<u32, String> = [(10, "k".to_string())].into();
        let janus: HashSet<u32> = [11, 13, 50].into();
        assert_eq!(
            owner(11, &parents, &children, &janus),
            Owner::Own("k".into())
        );
        assert_eq!(
            owner(13, &parents, &children, &janus),
            Owner::Inside("k".into())
        );
        assert_eq!(owner(50, &parents, &children, &janus), Owner::Outside);
    }

    #[test]
    fn a_wrapper_between_the_shell_and_claude_still_owns() {
        let parents: HashMap<u32, u32> = [(11, 10), (12, 11)].into();
        let children: HashMap<u32, String> = [(10, "k".to_string())].into();
        let janus: HashSet<u32> = [12].into();
        assert_eq!(
            owner(12, &parents, &children, &janus),
            Owner::Own("k".into())
        );
    }

    fn with_host(app: Option<&str>) -> JanusRecord {
        let host = match app {
            Some(app) => serde_json::json!({"app": app, "session": null}),
            None => serde_json::Value::Null,
        };
        parse_janus(
            &serde_json::json!({"harness":"claude-code","session_id":ID,"state":"working",
            "pid":1,"cwd":"/Users/v/workspace","title":"Diário","host":host})
            .to_string(),
        )
        .unwrap()
    }

    #[test]
    fn the_host_says_where_a_session_lives() {
        assert_eq!(
            host_of(&with_host(Some("/Applications/iTerm.app"))),
            Host::Iterm
        );
        assert_eq!(
            host_of(&with_host(Some(
                "/Users/v/Library/Application Support/Claude/claude-code/2.1.309/x/claude.app"
            ))),
            Host::ClaudeApp
        );
        assert_eq!(
            host_of(&with_host(Some("/Applications/Claude.app"))),
            Host::ClaudeApp
        );
        assert_eq!(host_of(&with_host(None)), Host::Other);
        assert_eq!(
            host_of(&with_host(Some("/Applications/Ghostty.app"))),
            Host::Other
        );
    }

    #[test]
    fn a_record_left_by_a_session_of_argos_names_its_key() {
        let rec = |session: serde_json::Value| {
            parse_janus(
                &serde_json::json!({"harness":"claude-code","session_id":ID,"state":"waiting",
                    "pid":1,"host":{"app":"/Applications/Argos.app","session":session}})
                .to_string(),
            )
            .unwrap()
        };
        assert!(left_by(&rec(serde_json::json!("argos:k1")), "k1"));
        assert!(!left_by(&rec(serde_json::json!("argos:k2")), "k1"));
        assert!(!left_by(&rec(serde_json::json!("argos:k1x")), "k1"));
        // an iTerm session id is never a key of argos
        assert!(!left_by(&rec(serde_json::json!("ABC-1")), "ABC-1"));
        assert!(!left_by(&rec(serde_json::Value::Null), "k1"));
        assert!(!left_by(&with_host(None), "k1"));
    }

    #[test]
    fn a_session_outside_shows_its_title() {
        let rec = with_host(Some("/Applications/iTerm.app"));
        let shown = outside_view(&rec, Reading::Duckos, "workspace").unwrap();
        assert_eq!(shown.title.as_deref(), Some("Diário"));
        assert_eq!(shown.claude_session_id, ID);
        assert_eq!(shown.host, Host::Iterm);
        assert_eq!(shown.activity, Activity::Working);
        let unknown = outside_view(&rec, Reading::Unknown, "workspace").unwrap();
        assert_eq!(unknown.title.as_deref(), Some("Diário"));
        let mut no_cwd = rec.clone();
        no_cwd.cwd = None;
        assert!(outside_view(&no_cwd, Reading::Duckos, "workspace").is_none());
        let mut long = rec.clone();
        long.title = Some("x".repeat(300));
        assert_eq!(
            outside_view(&long, Reading::Duckos, "workspace")
                .unwrap()
                .title
                .unwrap()
                .chars()
                .count(),
            200
        );
    }

    #[test]
    fn the_janus_fields_argos_reads_now() {
        let real = r#"{"v":1,"harness":"claude-code","session_id":"97c1d4a8-8a4f-4b6d-b1e0-7f2a9c5d8e43",
            "state":"working","badge":1,"project":"workspace","title":null,"cwd":"/Users/v/workspace",
            "last_line":null,"pid":25141,"host":{"app":"/Applications/iTerm.app","session":"ABC-1"},
            "since":"2026-10-29T11:28:42Z","updated_at":"2026-10-29T11:28:42Z"}"#;
        let rec = parse_janus(real).unwrap();
        assert_eq!(rec.cwd.as_deref(), Some("/Users/v/workspace"));
        assert_eq!(rec.title, None);
        let host = rec.host.unwrap();
        assert_eq!(host.app.as_deref(), Some("/Applications/iTerm.app"));
        assert_eq!(host.session.as_deref(), Some("ABC-1"));
    }

    #[test]
    fn a_record_says_when_its_state_began() {
        let rec = |since: serde_json::Value| {
            parse_janus(
                &serde_json::json!({"harness":"claude-code","session_id":ID,"state":"waiting",
                    "reason":"finished","since":since})
                .to_string(),
            )
            .unwrap()
        };
        let at = |text: &str| rec(serde_json::json!(text)).since_secs();
        assert_eq!(at("2026-10-29T11:28:42Z"), Some(1_793_273_322));
        assert_eq!(at("2024-02-29T00:00:00Z"), Some(1_709_164_800));
        assert_eq!(at("1970-01-01T00:00:00Z"), Some(0));
        for bad in [
            "",
            "2026-10-29 11:28:42Z",
            "2026-10-29T11:28:42",
            "2026-10-29T11:28:42.5Z",
            "2026-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-10-00T00:00:00Z",
            "2026-10-29T24:00:00Z",
            "2026-10-29T11:60:00Z",
        ] {
            assert_eq!(at(bad), None, "{bad:?}");
        }
        // A missing or odd value is no time, and the record still reads.
        assert_eq!(rec(serde_json::Value::Null).since_secs(), None);
        let mut both = rec(serde_json::json!("2026-10-29T11:28:42Z"));
        assert_eq!(both.written_secs(), [None, Some(1_793_273_322)]);
        both.updated_at = Some("2026-10-29T11:28:43Z".into());
        assert_eq!(
            both.written_secs(),
            [Some(1_793_273_323), Some(1_793_273_322)]
        );
        both.updated_at = Some("ontem".into());
        assert_eq!(both.written_secs(), [None, Some(1_793_273_322)]);
        let odd = rec(serde_json::json!(5));
        assert_eq!((odd.since_secs(), odd.state.as_str()), (None, "waiting"));
    }

    fn turn(reason: &str, background: serde_json::Value) -> JanusRecord {
        parse_janus(
            &serde_json::json!({"harness":"claude-code","session_id":ID,"state":"waiting",
                "reason":reason,"background":background})
            .to_string(),
        )
        .unwrap()
    }

    #[test]
    fn a_background_command_is_a_state_of_its_own() {
        // Neither working, or a dev server would read as eternally working, nor stopped.
        let tasks_only = turn("finished", serde_json::json!({"agents":0,"tasks":1}));
        assert_eq!(activity_of(Some(&tasks_only)), (Activity::Background, None));
        let no_agents_key = turn("finished", serde_json::json!({"tasks":2}));
        assert_eq!(activity_of(Some(&no_agents_key)).0, Activity::Background);
    }

    #[test]
    fn an_agent_beside_a_command_still_works_by_itself() {
        let both = turn("finished", serde_json::json!({"agents":1,"tasks":1}));
        assert_eq!(activity_of(Some(&both)).0, Activity::Working);
    }

    #[test]
    fn what_asks_for_him_wins_over_what_runs_behind() {
        for why in ["question", "permission", "failed"] {
            let asking = turn(why, serde_json::json!({"agents":1,"tasks":1}));
            assert_eq!(
                activity_of(Some(&asking)),
                (Activity::Waiting, Some(why.to_string()))
            );
        }
    }

    #[test]
    fn a_count_of_zero_or_a_malformed_one_is_at_rest() {
        for background in [
            serde_json::json!({"agents":0,"tasks":0}),
            serde_json::json!({"agents":"two"}),
            serde_json::json!({"tasks":"two"}),
            serde_json::json!({"tasks":-1}),
            serde_json::json!("tasks"),
            serde_json::Value::Null,
        ] {
            let record = turn("finished", background.clone());
            assert_eq!(activity_of(Some(&record)).0, Activity::Idle, "{background}");
        }
    }

    #[test]
    fn the_state_goes_over_the_socket_by_its_name() {
        assert_eq!(
            serde_json::to_string(&Activity::Background).unwrap(),
            r#""background""#
        );
    }
}
