//! A session's process tree stopped and continued by signals, as a pause would do it: the zsh that
//! hosts the session first, then its program, then the program's children; continued in the
//! reverse order. The shell must not report the stop nor take the terminal back, and a tree left
//! stopped when argosd goes away must die once it is continued (its SIGHUP was only pending).

mod support;

use std::collections::HashSet;
use std::process::Command;
use std::time::Duration;

use argos_core::pause::{self, Frozen, Paused};

use support::{Opts, TIMEOUT, TestClient, TestDaemon, alive, comes_true_within};

/// The pid that `ps` cannot be asked about for any other test: one of this test's own children.
fn sleeper() -> std::process::Child {
    Command::new("/bin/sleep").arg("30").spawn().unwrap()
}

fn zsh() -> Opts {
    Opts {
        zsh: true,
        ..Opts::default()
    }
}

/// A daemon whose sessions' zsh stays above the program, as on his Mac: there `claude` is the
/// perfis shell function, so zsh does not `exec` it, and runs it as a job in a group of its own.
fn daemon() -> TestDaemon {
    let d = TestDaemon::start(zsh());
    let rc = d.paths.user_home.join(".zshrc");
    let mut text = std::fs::read_to_string(&rc).unwrap();
    // The fake is called by its whole path, so the function takes that name.
    let fake = d.paths.claude.clone();
    text.push_str(&format!("function {fake} {{ command {fake} \"$@\"; }}\n"));
    std::fs::write(&rc, text).unwrap();
    d
}

/// Each pid with what `ps` says of it (state and command), or `gone`, for a failure to show.
fn states(pids: &[u32]) -> String {
    pids.iter()
        .map(|&p| {
            let out = Command::new("ps")
                .args(["-o", "stat=,pgid=,comm=", "-p", &p.to_string()])
                .output()
                .expect("ps runs");
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            format!("{p}: {}", if s.is_empty() { "gone".into() } else { s })
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Every process, as `ps` gives it, in the shape of `pause::Table`.
fn table() -> pause::Table {
    let out = Command::new("ps")
        .args(["-axo", "pid=,ppid=,comm="])
        .output()
        .expect("ps runs");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let pid: u32 = it.next()?.parse().ok()?;
            let parent: u32 = it.next()?.parse().ok()?;
            Some((pid, (parent, it.collect::<Vec<_>>().join(" "))))
        })
        .collect()
}

/// `root` and everything below it, in the order a pause stops them (`pause::freeze_order`).
fn tree(root: u32) -> Vec<u32> {
    pause::freeze_order(root, &table(), &HashSet::new())
}

/// The process group of `pid`.
fn pgid(pid: u32) -> u32 {
    // SAFETY: getpgid(2) only reads.
    unsafe { libc::getpgid(pid as libc::pid_t) as u32 }
}

/// Whether `ps` says the process is stopped (`T`).
fn stopped(pid: u32) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps runs");
    String::from_utf8_lossy(&out.stdout)
        .trim_start()
        .starts_with('T')
}

fn signal(pids: impl IntoIterator<Item = u32>, sig: libc::c_int) {
    for pid in pids {
        // SAFETY: a plain kill(2) on a pid this test started.
        unsafe { libc::kill(pid as libc::pid_t, sig) };
    }
}

fn inner_pid(c: &mut TestClient, key: &str) -> u32 {
    c.input(key, "inner\r");
    c.wait_text(key, "inner:");
    let screen = String::from_utf8_lossy(&c.attach(key, 0, 0)).into_owned();
    screen
        .split("inner:")
        .nth(1)
        .and_then(|rest| rest.split(|ch: char| !ch.is_ascii_digit()).next())
        .and_then(|n| n.parse().ok())
        .expect("the inner pid")
}

#[test]
fn the_shell_does_not_report_a_stop_sent_top_down() {
    let d = daemon();
    let mut c = d.client();
    let (key, shell) = c.start_session("teste-pausa", &d.work_str());
    let inner = inner_pid(&mut c, &key);
    let frozen = tree(shell);
    assert!(
        frozen.len() >= 3,
        "zsh, the program and its child: {}",
        states(&frozen)
    );
    assert!(frozen.contains(&inner));
    // The shape of a session on his Mac: zsh leads, and the program is a job in a group of its own.
    let (pg_shell, pg_program) = (pgid(frozen[0]), pgid(frozen[1]));
    assert!(
        states(&frozen[..1]).ends_with("zsh") && pg_shell != pg_program,
        "{}",
        states(&frozen)
    );

    signal(frozen.iter().copied(), libc::SIGSTOP);
    assert!(comes_true_within(TIMEOUT, || frozen
        .iter()
        .all(|&p| stopped(p))));
    std::thread::sleep(Duration::from_secs(2));
    signal(pause::thaw_order(&frozen), libc::SIGCONT);
    assert!(comes_true_within(TIMEOUT, || frozen
        .iter()
        .all(|&p| !stopped(p))));

    // The program reads its terminal again, and the shell said nothing of the stop.
    c.input(&key, "depois\r");
    c.wait_text(&key, "eco:depois");
    let screen = String::from_utf8_lossy(&c.attach(&key, 0, 0)).into_owned();
    assert!(!screen.contains("suspended"), "{screen}");
    assert!(frozen.iter().all(|&p| alive(p)), "{}", states(&frozen));
    let v = TestClient::current(&d.socket());
    assert!(v.iter().any(|s| s.key == key && s.open));
}

#[test]
fn a_stopped_tree_dies_when_continued_after_argosd_went_away() {
    let mut d = daemon();
    let mut c = d.client();
    let (key, shell) = c.start_session("teste-queda", &d.work_str());
    inner_pid(&mut c, &key);
    let frozen = tree(shell);
    signal(frozen.iter().copied(), libc::SIGSTOP);
    assert!(comes_true_within(TIMEOUT, || frozen
        .iter()
        .all(|&p| stopped(p))));

    d.shut_down();
    std::thread::sleep(Duration::from_secs(1));
    // The hang-up is only pending: nothing of the tree went away.
    assert!(
        frozen.iter().all(|&p| alive(p) && stopped(p)),
        "{}",
        states(&frozen)
    );

    signal(pause::thaw_order(&frozen), libc::SIGCONT);
    // The `sleep 30` the program started is its own: the shell and the program are what must go.
    let hosted = &frozen[..2];
    assert!(
        comes_true_within(Duration::from_secs(3), || hosted.iter().all(|&p| !alive(p))),
        "still alive after SIGCONT: {}",
        states(hosted)
    );
    signal(frozen.iter().copied(), libc::SIGKILL);
}

#[test]
fn at_start_only_a_process_whose_start_is_the_one_kept_is_continued() {
    let (mut same, mut other) = (sleeper(), sleeper());
    let (a, b) = (same.id(), other.id());
    signal([a, b], libc::SIGSTOP);
    assert!(comes_true_within(TIMEOUT, || stopped(a) && stopped(b)));
    let start = |pid| argosd::process_started(pid).expect("a start");
    // `b` stands for a pid another process took after a fall: its start is not the one kept.
    let file = Paused {
        v: pause::VERSION,
        at: 5,
        frozen: vec![Frozen {
            key: "k".into(),
            note: false,
            procs: vec![(a, start(a)), (b, start(b) - 3600)],
        }],
        closed: vec![],
    };
    let d = TestDaemon::start(Opts {
        paused_json: Some(file.to_json()),
        ..Opts::default()
    });
    assert!(
        comes_true_within(TIMEOUT, || !stopped(a)),
        "{}",
        states(&[a])
    );
    std::thread::sleep(Duration::from_millis(500));
    assert!(stopped(b), "a pid of another start was continued");
    drop(d);
    for child in [&mut same, &mut other] {
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
