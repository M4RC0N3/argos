//! A session's record from Claude Code's hook events, without Janus: what `argosd state <call>`
//! writes to `~/.argos/state/claude-code-<session>.json`, in the Janus record's format so the
//! rest of argos reads both the same (`janus.rs`). The rules are the Janus emitter's
//! (`apps/janus/emit/janus_emit.py`, `emit`), without the island's badge and title.

use serde_json::{Value, json};

/// What a hook line says happened, as Janus names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Working,
    Question,
    Permission,
    Finished,
    Ended,
}

impl Call {
    pub fn parse(word: &str) -> Option<Call> {
        Some(match word {
            "working" => Call::Working,
            "question" => Call::Question,
            "permission" => Call::Permission,
            "finished" => Call::Finished,
            "ended" => Call::Ended,
            _ => return None,
        })
    }
}

/// What to do with the record on file.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// Write this record.
    Write(Value),
    /// Leave it as it is, and mark it as just written (its wait keeps the moment it began).
    Touch,
    /// The session ended: no record.
    Remove,
    /// Nothing changes.
    Nothing,
}

/// The process that runs the session and where it lives, found by the caller: the previous
/// record's when that process still lives, else the first process above the hook that is not a
/// shell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Who {
    pub pid: Option<u32>,
    pub host: Option<Value>,
}

/// The tool Claude Code asks a question with.
pub const QUESTION_TOOL: &str = "AskUserQuestion";
/// The event Claude Code fires in place of `Stop` when an API error ended the turn.
pub const FAILURE_EVENT: &str = "StopFailure";
/// The event of a session that opens, and the ways it opens that leave it at rest.
pub const START_EVENT: &str = "SessionStart";
pub const OPENINGS: [&str; 3] = ["startup", "resume", "clear"];
const IN_FLIGHT: [&str; 2] = ["running", "pending"];
const AGENTS: [&str; 2] = ["subagent", "workflow"];
const ASKER_MAX: usize = 120;

/// `secs` after the epoch as `YYYY-MM-DDTHH:MM:SSZ`, the form a record's `since` takes.
pub fn utc_text(secs: i64) -> String {
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The file name of a session's record: `claude-code-<session>.json`, the session's characters
/// outside `[A-Za-z0-9._-]` as `_`, at most 120 (Janus's `safe`), so no name leaves the folder.
pub fn file_name(session: &str) -> String {
    let safe: String = session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    format!("claude-code-{safe}.json")
}

/// The session a payload is about, when it names one.
pub fn session_of(payload: &Value) -> Option<&str> {
    payload
        .get("session_id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
}

fn text<'a>(payload: &'a Value, field: &str) -> Option<&'a str> {
    payload.get(field).and_then(Value::as_str)
}

/// The subagent a hook call comes from; `None` is the session's main thread.
fn asker_of(payload: &Value) -> Option<String> {
    text(payload, "agent_id")
        .filter(|a| !a.trim().is_empty())
        .map(|a| a.chars().take(ASKER_MAX).collect())
}

/// Whether a `working` call ends the wait on file: a new prompt from him, or whoever asked
/// going back to work.
fn ends_wait(prev: &Value, payload: &Value) -> bool {
    let event = text(payload, "hook_event_name");
    if event == Some("UserPromptSubmit") && text(payload, "source").unwrap_or("user") == "user" {
        return true;
    }
    let asker = asker_of(payload);
    if event == Some("SubagentStop") && asker.is_none() {
        return false;
    }
    let before = prev
        .get("asker")
        .and_then(Value::as_str)
        .map(str::to_string);
    before == asker
}

/// The session's own work still in flight when the turn ended, by kind; `None` for none.
fn background_of(payload: &Value) -> Option<Value> {
    let listed = payload.get("background_tasks")?.as_array()?;
    let (mut agents, mut tasks) = (0u32, 0u32);
    for item in listed {
        let Some(status) = item.get("status").and_then(Value::as_str) else {
            continue;
        };
        if !IN_FLIGHT.contains(&status) {
            continue;
        }
        match item.get("type").and_then(Value::as_str) {
            Some(kind) if AGENTS.contains(&kind) => agents += 1,
            _ => tasks += 1,
        }
    }
    (agents > 0 || tasks > 0).then(|| json!({"agents": agents, "tasks": tasks}))
}

fn field<'a>(prev: Option<&'a Value>, name: &str) -> Option<&'a str> {
    prev.and_then(|p| p.get(name)).and_then(Value::as_str)
}

/// What the hook `call`, with its `payload`, does to the record `prev` at `now`
/// (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn next_record(
    call: Call,
    payload: &Value,
    prev: Option<&Value>,
    now: &str,
    who: &Who,
) -> Next {
    let Some(session) = session_of(payload) else {
        return Next::Nothing;
    };
    if call == Call::Ended {
        return Next::Remove;
    }
    let event = text(payload, "hook_event_name");
    let mut call = call;
    if call == Call::Permission && text(payload, "tool_name") == Some(QUESTION_TOOL) {
        call = Call::Question;
    }
    let mut failed = false;
    if call == Call::Finished && event == Some(FAILURE_EVENT) {
        failed = true;
    }
    let mut opened = None;
    if call == Call::Finished && event == Some(START_EVENT) {
        match text(payload, "source").filter(|s| OPENINGS.contains(s)) {
            Some(source) => opened = Some(source),
            None => return Next::Nothing,
        }
    }
    let (state, reason) = match call {
        Call::Working => ("working", None),
        Call::Question => ("waiting", Some("question")),
        Call::Permission => ("waiting", Some("permission")),
        Call::Finished if failed => ("waiting", Some("failed")),
        Call::Finished => ("waiting", Some("finished")),
        Call::Ended => unreachable!(),
    };
    if let Some(prev) = prev
        && state == "working"
    {
        let before = prev.get("state").and_then(Value::as_str);
        let held = before == Some("waiting") && !ends_wait(prev, payload);
        if held || before == Some("working") {
            return Next::Touch;
        }
    }
    let asker = asker_of(payload);
    if let Some(prev) = prev
        && call == Call::Question
        && field(Some(prev), "state") == Some(state)
        && field(Some(prev), "reason") == reason
        && prev.get("asker").and_then(Value::as_str) == asker.as_deref()
    {
        return Next::Touch;
    }
    let cwd = field(prev, "cwd")
        .or_else(|| text(payload, "cwd"))
        .map(str::to_string);
    let mut rec = json!({"v": 1, "harness": "claude-code", "session_id": session, "state": state});
    if state == "waiting" {
        rec["reason"] = json!(reason);
        rec["asker"] = json!(asker);
    }
    if reason == Some("finished") {
        if let Some(background) = background_of(payload) {
            rec["background"] = background;
        }
        if let Some(opened) = opened {
            rec["opened"] = json!(opened);
        }
    }
    rec["cwd"] = json!(cwd);
    rec["last_line"] = Value::Null;
    rec["pid"] = json!(who.pid);
    rec["host"] = who.host.clone().unwrap_or(Value::Null);
    rec["since"] = json!(now);
    rec["updated_at"] = json!(now);
    Next::Write(rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-11-17T23:00:00Z";

    fn who() -> Who {
        Who {
            pid: Some(4242),
            host: Some(json!({"app": "argos", "session": "argos:k-inventada"})),
        }
    }

    fn written(next: Next) -> Value {
        match next {
            Next::Write(rec) => rec,
            other => panic!("a record, not {other:?}"),
        }
    }

    fn hook(event: &str) -> Value {
        json!({"session_id": "s-inventada", "hook_event_name": event, "cwd": "/tmp/lugar-inventado"})
    }

    #[test]
    fn a_prompt_writes_working() {
        let rec = written(next_record(
            Call::Working,
            &hook("UserPromptSubmit"),
            None,
            NOW,
            &who(),
        ));
        assert_eq!(rec["state"], "working");
        assert_eq!(rec["session_id"], "s-inventada");
        assert_eq!(rec["pid"], 4242);
        assert_eq!(rec["host"]["session"], "argos:k-inventada");
        assert_eq!(rec["cwd"], "/tmp/lugar-inventado");
        assert_eq!(rec["since"], NOW);
        assert!(rec.get("reason").is_none());
    }

    #[test]
    fn a_stop_writes_waiting_finished_with_what_runs() {
        let mut payload = hook("Stop");
        payload["background_tasks"] = json!([
            {"status": "running", "type": "subagent"},
            {"status": "running", "type": "bash"},
            {"status": "completed", "type": "bash"}
        ]);
        let rec = written(next_record(Call::Finished, &payload, None, NOW, &who()));
        assert_eq!(rec["state"], "waiting");
        assert_eq!(rec["reason"], "finished");
        assert_eq!(rec["background"], json!({"agents": 1, "tasks": 1}));
    }

    #[test]
    fn a_permission_for_the_question_tool_is_a_question() {
        let mut payload = hook("PermissionRequest");
        payload["tool_name"] = json!(QUESTION_TOOL);
        let rec = written(next_record(Call::Permission, &payload, None, NOW, &who()));
        assert_eq!(rec["reason"], "question");
    }

    #[test]
    fn the_same_question_again_keeps_its_moment() {
        let first = written(next_record(
            Call::Question,
            &hook("PreToolUse"),
            None,
            NOW,
            &who(),
        ));
        let mut payload = hook("PermissionRequest");
        payload["tool_name"] = json!(QUESTION_TOOL);
        assert_eq!(
            next_record(Call::Permission, &payload, Some(&first), NOW, &who()),
            Next::Touch
        );
    }

    #[test]
    fn a_failure_is_failed() {
        let rec = written(next_record(
            Call::Finished,
            &hook(FAILURE_EVENT),
            None,
            NOW,
            &who(),
        ));
        assert_eq!(rec["reason"], "failed");
    }

    #[test]
    fn an_opening_is_written_and_a_compact_is_not() {
        let mut payload = hook(START_EVENT);
        payload["source"] = json!("startup");
        let rec = written(next_record(Call::Finished, &payload, None, NOW, &who()));
        assert_eq!(rec["opened"], "startup");
        payload["source"] = json!("compact");
        assert_eq!(
            next_record(Call::Finished, &payload, None, NOW, &who()),
            Next::Nothing
        );
    }

    #[test]
    fn working_over_working_is_a_touch() {
        let prev = written(next_record(
            Call::Working,
            &hook("UserPromptSubmit"),
            None,
            NOW,
            &who(),
        ));
        assert_eq!(
            next_record(
                Call::Working,
                &hook("PostToolUse"),
                Some(&prev),
                NOW,
                &who()
            ),
            Next::Touch
        );
    }

    #[test]
    fn a_subagents_tool_does_not_end_the_main_wait() {
        let prev = written(next_record(
            Call::Permission,
            &hook("PermissionRequest"),
            None,
            NOW,
            &who(),
        ));
        let mut payload = hook("PostToolUse");
        payload["agent_id"] = json!("a-inventado");
        assert_eq!(
            next_record(Call::Working, &payload, Some(&prev), NOW, &who()),
            Next::Touch
        );
        // The main thread going back to work ends it.
        let rec = written(next_record(
            Call::Working,
            &hook("PostToolUse"),
            Some(&prev),
            NOW,
            &who(),
        ));
        assert_eq!(rec["state"], "working");
    }

    #[test]
    fn his_prompt_ends_any_wait() {
        let mut payload = hook("PermissionRequest");
        payload["agent_id"] = json!("a-inventado");
        let prev = written(next_record(Call::Permission, &payload, None, NOW, &who()));
        let rec = written(next_record(
            Call::Working,
            &hook("UserPromptSubmit"),
            Some(&prev),
            NOW,
            &who(),
        ));
        assert_eq!(rec["state"], "working");
    }

    #[test]
    fn the_cwd_stays_the_first_one() {
        let prev = written(next_record(
            Call::Finished,
            &hook("Stop"),
            None,
            NOW,
            &who(),
        ));
        let mut payload = hook("UserPromptSubmit");
        payload["cwd"] = json!("/tmp/outro-lugar");
        let rec = written(next_record(
            Call::Working,
            &payload,
            Some(&prev),
            NOW,
            &who(),
        ));
        assert_eq!(rec["cwd"], "/tmp/lugar-inventado");
    }

    #[test]
    fn an_end_removes_and_no_session_is_nothing() {
        assert_eq!(
            next_record(Call::Ended, &hook("SessionEnd"), None, NOW, &who()),
            Next::Remove
        );
        assert_eq!(
            next_record(Call::Working, &json!({}), None, NOW, &who()),
            Next::Nothing
        );
    }

    #[test]
    fn the_time_reads_as_a_record_writes_it() {
        assert_eq!(utc_text(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_text(1_794_956_400), "2026-11-17T23:00:00Z");
        assert_eq!(utc_text(1_709_210_096), "2024-02-29T12:34:56Z");
    }

    #[test]
    fn a_file_name_never_leaves_the_folder() {
        assert_eq!(file_name("s-inventada"), "claude-code-s-inventada.json");
        assert_eq!(file_name("../fora"), "claude-code-.._fora.json");
        assert!(!file_name("a/b").contains('/'));
    }

    #[test]
    fn the_words_parse() {
        for word in ["working", "question", "permission", "finished", "ended"] {
            assert!(Call::parse(word).is_some(), "{word}");
        }
        assert_eq!(Call::parse("failed"), None);
    }
}
