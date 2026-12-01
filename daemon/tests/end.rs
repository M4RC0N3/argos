//! `argosd end <name|key> [--force]`: one call that closes a finished session and takes it off the
//! rail, so a restart of argosd never brings it back.

mod support;

use std::fs;

use argos_core::janus::Activity;
use argos_core::registry::Registry;
use argos_core::terminal::RUNNING;
use support::{
    Opts, PROMPT_READY, TIMEOUT, TestClient, TestDaemon, alive, cli, comes_true_within, view,
    write_janus, write_janus_with,
};

const ID: &str = "f2a9c4e7-1b3d-4f6e-9a8c-2d4b6f8e0a17";

fn registry_on_disk(d: &TestDaemon) -> Registry {
    Registry::from_json(&fs::read_to_string(d.paths.home.join("sessions.json")).unwrap()).unwrap()
}

fn wait_activity(c: &mut TestClient, key: &str, activity: Activity) {
    c.next_sessions(|s| {
        s.iter()
            .any(|v| v.key == key && v.activity == Some(activity))
    });
}

/// A session linked to `ID` and at rest (Janus: waiting, finished).
fn idle_session(d: &TestDaemon, c: &mut TestClient, name: &str) -> (String, u32) {
    let (key, pid) = c.start_session(name, &d.work_str());
    write_janus(&d.paths.janus_dir, ID, "waiting", Some("finished"), pid);
    wait_activity(c, &key, Activity::Idle);
    (key, pid)
}

fn gone(d: &TestDaemon, key: &str) -> bool {
    !TestClient::current(&d.socket())
        .iter()
        .any(|v| v.key == key)
        && registry_on_disk(d).get(key).is_none()
}

#[test]
fn end_closes_a_session_at_rest_and_takes_it_off_the_rail() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = idle_session(&d, &mut c, "teste-um");
    let number = view(&TestClient::current(&d.socket()), &key).number;
    let (code, out) = cli(&d.paths.home, &["end", "teste-um"]);
    assert_eq!(code, Some(0), "{out}");
    assert_eq!(
        out.trim(),
        format!(
            "Encerrada: teste-um (sessão {number}). Para retomar: cd '{}' && claude --resume {ID}",
            d.work_str()
        )
    );
    // The session was asked to close: the terminal echoed `/exit`.
    c.wait_text(&key, "/exit");
    assert!(gone(&d, &key));
}

#[test]
fn end_takes_the_key_too() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = idle_session(&d, &mut c, "teste-um");
    let (code, out) = cli(&d.paths.home, &["end", &key]);
    assert_eq!(code, Some(0), "{out}");
    assert!(gone(&d, &key));
}

#[test]
fn end_refuses_a_session_at_work_until_forced() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, pid) = c.start_session("teste-um", &d.work_str());
    write_janus(&d.paths.janus_dir, ID, "working", None, pid);
    wait_activity(&mut c, &key, Activity::Working);
    let (code, out) = cli(&d.paths.home, &["end", "teste-um"]);
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(
        out.trim(),
        "teste-um está no meio de um turno. Com --force ela encerra assim mesmo."
    );
    assert!(view(&TestClient::current(&d.socket()), &key).open);
    let (code, out) = cli(&d.paths.home, &["end", "teste-um", "--force"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(gone(&d, &key));
}

#[test]
fn end_forced_closes_a_session_that_left_a_command_running() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, pid) = idle_session(&d, &mut c, "teste-um");
    write_janus_with(
        &d.paths.janus_dir,
        ID,
        "waiting",
        Some("finished"),
        pid,
        serde_json::json!({"agents": 0, "tasks": 1}),
        "2026-10-28T21:00:01Z",
    );
    wait_activity(&mut c, &key, Activity::Background);
    let (code, out) = cli(&d.paths.home, &["end", "teste-um"]);
    assert_eq!(code, Some(1), "{out}");
    assert!(out.contains("segundo plano"), "{out}");
    let (code, out) = cli(&d.paths.home, &["end", "--force", "teste-um"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(gone(&d, &key));
}

#[test]
fn end_of_a_closed_session_takes_it_off_the_rail() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = idle_session(&d, &mut c, "teste-um");
    c.input(&key, "/exit\r");
    c.next_sessions(|s| s.iter().any(|v| v.key == key && !v.open));
    let (code, out) = cli(&d.paths.home, &["end", "teste-um"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("claude --resume"), "{out}");
    assert!(gone(&d, &key));
}

#[test]
fn end_refuses_a_row_whose_terminal_runs_a_command_until_forced() {
    let d = TestDaemon::start(Opts {
        zsh: true,
        ..Opts::default()
    });
    let mut c = d.client();
    let (key, _) = idle_session(&d, &mut c, "teste-um");
    c.terminal_open(&key, 120, 30);
    c.wait_shell(&key, PROMPT_READY);
    let shell = c.shell_pid(&key);
    c.terminal_input(&key, "sleep 30\r");
    assert!(
        comes_true_within(TIMEOUT, || d.terminal_runs(&key)),
        "sleep never led the terminal"
    );
    let (code, out) = cli(&d.paths.home, &["end", "teste-um"]);
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(out.trim(), RUNNING);
    // Refused before anything was asked of it: the session is open, and the shell runs on.
    assert!(view(&TestClient::current(&d.socket()), &key).open);
    assert!(d.terminal_runs(&key));
    assert!(alive(shell));
    let (code, out) = cli(&d.paths.home, &["end", "teste-um", "--force"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(gone(&d, &key));
    assert!(
        comes_true_within(TIMEOUT, || !alive(shell)),
        "the shell outlived its row"
    );
}

/// A process held still (SIGSTOP) until this is dropped, however the test ends.
struct HeldStill(u32);

impl HeldStill {
    fn new(pid: u32) -> HeldStill {
        // SAFETY: a signal to a process of this test's own argosd, alive at this point.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGSTOP) };
        HeldStill(pid)
    }
}

impl Drop for HeldStill {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe { libc::kill(self.0 as libc::pid_t, libc::SIGCONT) };
    }
}

#[test]
fn end_says_the_session_ended_when_its_terminal_starts_a_command_before_the_row_leaves() {
    let d = TestDaemon::start(Opts {
        zsh: true,
        ..Opts::default()
    });
    let mut c = d.client();
    let (key, pid) = idle_session(&d, &mut c, "teste-um");
    let number = view(&TestClient::current(&d.socket()), &key).number;
    c.terminal_open(&key, 120, 30);
    c.wait_shell(&key, PROMPT_READY);
    let shell = c.shell_pid(&key);
    // The session's process holds still, so it closes only when the test lets it go on.
    let held = HeldStill::new(pid);
    let home = d.paths.home.clone();
    let end = std::thread::spawn(move || cli(&home, &["end", "teste-um"]));
    // `end` read a rail where the terminal rests, and asked the session to close.
    c.wait_text(&key, "/exit");
    // A command starts in the terminal before the session closes.
    c.terminal_input(&key, "sleep 30\r");
    assert!(
        comes_true_within(TIMEOUT, || d.terminal_runs(&key)),
        "sleep never led the terminal"
    );
    drop(held);
    let (code, out) = end.join().unwrap();
    assert_eq!(code, Some(1), "{out}");
    // It says what it did: the session ended, with how to resume it, and the row stayed.
    assert_eq!(
        out.trim().lines().collect::<Vec<_>>(),
        [
            format!(
                "Encerrada: teste-um (sessão {number}). Para retomar: cd '{}' && claude --resume {ID}",
                d.work_str()
            )
            .as_str(),
            RUNNING,
        ]
    );
    assert!(!view(&TestClient::current(&d.socket()), &key).open);
    assert!(d.terminal_runs(&key));
    assert!(alive(shell));
}

#[test]
fn end_takes_a_resting_terminal_with_its_row() {
    let d = TestDaemon::start(Opts {
        zsh: true,
        ..Opts::default()
    });
    let mut c = d.client();
    let (key, _) = idle_session(&d, &mut c, "teste-um");
    c.terminal_open(&key, 120, 30);
    c.wait_shell(&key, PROMPT_READY);
    let shell = c.shell_pid(&key);
    let (code, out) = cli(&d.paths.home, &["end", "teste-um"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(gone(&d, &key));
    assert!(
        comes_true_within(TIMEOUT, || !alive(shell)),
        "the shell outlived its row"
    );
}

#[test]
fn end_refuses_the_central_and_an_unknown_name() {
    let d = TestDaemon::start(Opts {
        central: true,
        table: Some("padrao\tworkspace\n".into()),
        ..Opts::default()
    });
    let mut c = d.client();
    let sessions = c.next_sessions(|s| s.iter().any(|v| v.central && v.open));
    let central = sessions.iter().find(|v| v.central).unwrap().key.clone();
    let (code, out) = cli(&d.paths.home, &["end", "central", "--force"]);
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(out.trim(), "A central não se encerra por aqui.");
    assert!(view(&TestClient::current(&d.socket()), &central).open);
    let (code, out) = cli(&d.paths.home, &["end", "nenhuma"]);
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(
        out.trim(),
        "Nenhuma sessão no trilho com esse nome ou chave: nenhuma"
    );
    let (code, _) = cli(&d.paths.home, &["end"]);
    assert_eq!(code, Some(2));
}
