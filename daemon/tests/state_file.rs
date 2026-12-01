//! `argosd state <call>`: a session's record from Claude Code's hook events, without Janus, in
//! `~/.argos/state/` (spec 2026-11-17-argos-app-com-plugins §4.1, item 2).

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// Runs `argosd state <call>` as a hook does: the payload on stdin, the session in `ARGOS_SESSION`.
fn state(home: &Path, call: &str, payload: &Value) -> i32 {
    let mut child = Command::new(env!("CARGO_BIN_EXE_argosd"))
        .args(["state", call])
        .env_clear()
        .env("HOME", home)
        .env("ARGOS_HOME", home)
        .env("ARGOS_SESSION", "k-inventada")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the argosd binary runs");
    // argosd may exit without reading stdin (a call it does not know): a closed pipe is its answer,
    // not the test's failure, as for Claude Code's hook runner.
    let written = child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes());
    if let Err(e) = written {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    child.wait().unwrap().code().unwrap_or(-1)
}

fn hook(event: &str) -> Value {
    json!({"session_id": "s-inventada", "hook_event_name": event, "cwd": "/tmp/lugar-inventado"})
}

fn record(home: &Path) -> Option<Value> {
    let text = fs::read_to_string(home.join("state/claude-code-s-inventada.json")).ok()?;
    serde_json::from_str(&text).ok()
}

#[test]
fn a_prompt_writes_a_working_record() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(state(home.path(), "working", &hook("UserPromptSubmit")), 0);
    let rec = record(home.path()).expect("a record");
    assert_eq!(rec["state"], "working");
    assert_eq!(rec["harness"], "claude-code");
    // The hook's parent is this test program, which is no shell: it stands for Claude Code.
    assert_eq!(rec["pid"], std::process::id());
    assert_eq!(rec["host"]["session"], "argos:k-inventada");
    let file = home.path().join("state/claude-code-s-inventada.json");
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(home.path().join("state"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
}

#[test]
fn a_stop_after_work_writes_finished() {
    let home = tempfile::tempdir().unwrap();
    state(home.path(), "working", &hook("UserPromptSubmit"));
    assert_eq!(state(home.path(), "finished", &hook("Stop")), 0);
    let rec = record(home.path()).unwrap();
    assert_eq!(rec["state"], "waiting");
    assert_eq!(rec["reason"], "finished");
}

#[test]
fn an_end_removes_the_record() {
    let home = tempfile::tempdir().unwrap();
    state(home.path(), "working", &hook("UserPromptSubmit"));
    assert_eq!(state(home.path(), "ended", &hook("SessionEnd")), 0);
    assert!(record(home.path()).is_none());
}

#[test]
fn a_payload_without_a_session_writes_nothing_and_says_nothing() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(state(home.path(), "working", &json!({"cwd": "/tmp"})), 0);
    assert_eq!(state(home.path(), "palavra-inventada", &hook("Stop")), 0);
    assert!(!home.path().join("state").exists() || record(home.path()).is_none());
}

#[test]
fn an_unknown_call_leaves_a_large_payload_unread_and_exits_zero() {
    // argosd exits before reading stdin on a call it does not know, so a payload larger than the
    // pipe's buffer always meets a closed pipe: the hook's side must not take that as a failure.
    let home = tempfile::tempdir().unwrap();
    let mut payload = hook("Stop");
    payload["texto"] = json!("x".repeat(1 << 20));
    assert_eq!(state(home.path(), "palavra-inventada", &payload), 0);
}

#[test]
fn a_session_id_with_slashes_stays_in_the_folder() {
    let home = tempfile::tempdir().unwrap();
    let mut payload = hook("UserPromptSubmit");
    payload["session_id"] = json!("../fora");
    state(home.path(), "working", &payload);
    assert!(home.path().join("state/claude-code-.._fora.json").exists());
    assert!(!home.path().join("fora.json").exists());
}

#[test]
fn a_state_folder_already_there_becomes_private() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("state");
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    state(home.path(), "working", &hook("UserPromptSubmit"));
    assert_eq!(
        fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
}

#[test]
fn runs_that_overlap_never_leave_a_broken_record() {
    let home = tempfile::tempdir().unwrap();
    // A long record (a stop with work in flight) and a short one, many at once, as the plugin's
    // hooks fire without waiting for each other.
    let mut long = hook("Stop");
    long["background_tasks"] = json!((0..2000)
        .map(|i| json!({"status": "running", "type": if i % 2 == 0 { "bash" } else { "subagent" }}))
        .collect::<Vec<_>>());
    long["cwd"] = json!(format!("/tmp/{}", "x".repeat(4000)));
    let runs: Vec<_> = (0..24)
        .map(|i| {
            let home = home.path().to_path_buf();
            let payload = if i % 2 == 0 {
                long.clone()
            } else {
                hook("PermissionRequest")
            };
            let call = if i % 2 == 0 { "finished" } else { "permission" };
            std::thread::spawn(move || state(&home, call, &payload))
        })
        .collect();
    for run in runs {
        assert_eq!(run.join().unwrap(), 0);
    }
    let text = fs::read_to_string(home.path().join("state/claude-code-s-inventada.json")).unwrap();
    assert!(
        serde_json::from_str::<Value>(&text).is_ok(),
        "not JSON: {}",
        &text[text.len().saturating_sub(80)..]
    );
    let left: Vec<_> = fs::read_dir(home.path().join("state"))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(left.is_empty(), "temp files left: {left:?}");
}

#[test]
fn a_record_with_pid_zero_is_not_kept() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("state");
    fs::create_dir(&dir).unwrap();
    // pid 0 would ask the whole process group with kill(0, 0), and read as alive.
    fs::write(
        dir.join("claude-code-s-inventada.json"),
        r#"{"v":1,"harness":"claude-code","session_id":"s-inventada","state":"waiting","reason":"finished","pid":0,"host":null}"#,
    )
    .unwrap();
    state(home.path(), "working", &hook("UserPromptSubmit"));
    let rec = record(home.path()).unwrap();
    assert_eq!(rec["pid"], std::process::id());
}

#[test]
fn a_pid_another_process_took_after_the_record_is_not_kept() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("state");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("claude-code-s-inventada.json");
    let mut other = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let prev = json!({"v":1,"harness":"claude-code","session_id":"s-inventada","state":"waiting",
        "reason":"finished","pid":other.id(),"host":{"app":"argos","session":"argos:k-antiga"},
        "since":"2026-10-29T12:00:00Z","updated_at":"2026-10-29T12:00:00Z"});
    // Alive, and written while it was: its pid and host stay.
    fs::write(&file, prev.to_string()).unwrap();
    state(home.path(), "working", &hook("UserPromptSubmit"));
    let rec = record(home.path()).unwrap();
    assert_eq!(
        (&rec["pid"], &rec["host"]["session"]),
        (&json!(other.id()), &json!("argos:k-antiga"))
    );
    // The same record written on 29/10, before that process started: its pid went to another
    // process, and the hook's own takes its place.
    fs::write(&file, prev.to_string()).unwrap();
    fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_793_275_200))
        .unwrap();
    state(home.path(), "working", &hook("UserPromptSubmit"));
    let rec = record(home.path()).unwrap();
    assert_eq!(rec["pid"], std::process::id());
    assert_eq!(rec["host"]["session"], "argos:k-inventada");
    other.kill().unwrap();
    other.wait().unwrap();
}
