//! The work queue's `fundo` class through `argosd vaga`, against a real argosd: one background job
//! at a time, a repeat joins the one waiting, a slot whose process died comes back, the list says
//! who holds and who waits, and with no argosd the command runs anyway.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use argos_core::proto::{Message, Request};
use support::{Opts, TestDaemon, cli, comes_true_within, reply_error};

fn home(d: &TestDaemon) -> PathBuf {
    d.socket().parent().unwrap().to_path_buf()
}

/// `argosd vaga <args>` in the background, against the argosd of `home`.
fn vaga(home: &Path, args: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_argosd"))
        .arg("vaga")
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("ARGOS_HOME", home)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the argosd binary runs")
}

fn finish(child: Child) -> (Option<i32>, String) {
    let out = child.wait_with_output().unwrap();
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code(), text)
}

/// A job that marks its start and its end in `log`, holding its slot `secs` in between.
fn job(log: &Path, name: &str, secs: &str) -> String {
    let log = log.display();
    format!("echo start-{name} >> {log}; sleep {secs}; echo end-{name} >> {log}")
}

fn lines(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn one_background_job_at_a_time() {
    let d = TestDaemon::start(Opts::default());
    let home = home(&d);
    let log = d.work().join("ordem.log");
    let a = vaga(
        &home,
        &[
            "fundo",
            "--chave",
            "a",
            "--",
            "/bin/sh",
            "-c",
            &job(&log, "a", "1"),
        ],
    );
    assert!(comes_true_within(Duration::from_secs(10), || !lines(&log).is_empty()));
    let b = vaga(
        &home,
        &[
            "fundo",
            "--chave",
            "b",
            "--",
            "/bin/sh",
            "-c",
            &job(&log, "b", "0"),
        ],
    );
    let (code_a, _) = finish(a);
    let (code_b, said_b) = finish(b);
    assert_eq!((code_a, code_b), (Some(0), Some(0)), "{said_b}");
    // b started only after a gave its slot back.
    assert_eq!(lines(&log), ["start-a", "end-a", "start-b", "end-b"]);
    assert!(said_b.contains("na fila, 0 na frente"), "{said_b}");
}

#[test]
fn a_repeat_joins_the_same_job_waiting() {
    let d = TestDaemon::start(Opts::default());
    let home = home(&d);
    let log = d.work().join("ordem.log");
    let holder = vaga(
        &home,
        &[
            "fundo",
            "--chave",
            "x",
            "--",
            "/bin/sh",
            "-c",
            &job(&log, "x", "2"),
        ],
    );
    assert!(comes_true_within(Duration::from_secs(10), || !lines(&log).is_empty()));
    let first = vaga(
        &home,
        &[
            "fundo",
            "--chave",
            "k",
            "--",
            "/bin/sh",
            "-c",
            &job(&log, "k1", "0"),
        ],
    );
    assert!(comes_true_within(Duration::from_secs(10), || {
        cli(&home, &["fila"]).1.contains("na fila: k")
    }));
    let (code, said) = cli(
        &home,
        &[
            "vaga",
            "fundo",
            "--chave",
            "k",
            "--",
            "/bin/sh",
            "-c",
            &job(&log, "k2", "0"),
        ],
    );
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("já na fila (k)"), "{said}");
    finish(holder);
    finish(first);
    assert_eq!(lines(&log), ["start-x", "end-x", "start-k1", "end-k1"]);
}

#[test]
fn a_slot_whose_process_died_comes_back() {
    let d = TestDaemon::start(Opts::default());
    let home = home(&d);
    let pid_file = d.work().join("job.pid");
    let log = d.work().join("ordem.log");
    let script = format!("echo $$ > {}; exec sleep 60", pid_file.display());
    let mut holder = vaga(&home, &["fundo", "--", "/bin/sh", "-c", &script]);
    assert!(comes_true_within(Duration::from_secs(10), || pid_file.exists()));
    // The wrapper dies, and the job goes on: the slot is still the job's.
    holder.kill().unwrap();
    holder.wait().unwrap();
    let next = vaga(
        &home,
        &["fundo", "--", "/bin/sh", "-c", &job(&log, "next", "0")],
    );
    std::thread::sleep(Duration::from_millis(1_500));
    assert!(
        lines(&log).is_empty(),
        "the job of the dead wrapper still runs"
    );
    // The job dies: its slot is back within five seconds.
    let pid = fs::read_to_string(&pid_file).unwrap().trim().to_string();
    Command::new("/bin/kill")
        .args(["-9", &pid])
        .status()
        .unwrap();
    assert!(comes_true_within(Duration::from_secs(5), || {
        lines(&log).contains(&"end-next".to_string())
    }));
    assert_eq!(finish(next).0, Some(0));
}

#[test]
fn the_list_says_who_holds_and_who_waits() {
    let d = TestDaemon::start(Opts::default());
    let home = home(&d);
    let log = d.work().join("ordem.log");
    let holder = vaga(
        &home,
        &[
            "fundo",
            "--chave",
            "derivar.w",
            "--",
            "/bin/sh",
            "-c",
            &job(&log, "a", "2"),
        ],
    );
    assert!(comes_true_within(Duration::from_secs(10), || !lines(&log).is_empty()));
    let waiting = vaga(
        &home,
        &["fundo", "--chave", "brain", "--ele", "--", "/bin/true"],
    );
    assert!(comes_true_within(Duration::from_secs(10), || {
        cli(&home, &["fila"]).1.contains("na fila: brain (dele)")
    }));
    let (code, list) = cli(&home, &["fila"]);
    assert_eq!(code, Some(0));
    assert!(list.contains("sessao: 0 de 3 vagas"), "{list}");
    assert!(
        list.contains("fundo: 1 de 1 vaga, a fila espera: vagas cheias"),
        "{list}"
    );
    assert!(list.contains("  derivar.w, pid "), "{list}");
    finish(holder);
    finish(waiting);
}

#[test]
fn the_command_says_its_own_exit_and_a_refused_class() {
    let d = TestDaemon::start(Opts::default());
    let home = home(&d);
    let (code, said) = cli(&home, &["vaga", "fundo", "--", "/bin/sh", "-c", "exit 7"]);
    assert_eq!(code, Some(7), "{said}");
    let (code, said) = cli(
        &home,
        &["vaga", "fundo", "--", "/bin/sh", "-c", "kill -9 $$"],
    );
    assert_eq!(code, Some(128 + 9), "{said}");
    let (code, said) = cli(&home, &["vaga", "local", "--", "/bin/true"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("Classe desconhecida: local."), "{said}");
    let (code, said) = cli(&home, &["vaga", "fundo"]);
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("argosd vaga <classe>"), "{said}");
    // The slot of each came back: the queue is empty.
    let (_, list) = cli(&home, &["fila"]);
    assert!(list.contains("fundo: 0 de 1 vaga\n"), "{list}");
}

#[test]
fn with_no_argosd_the_command_runs_anyway() {
    let empty = tempfile_dir();
    let (code, said) = cli(&empty, &["vaga", "fundo", "--", "/bin/sh", "-c", "exit 5"]);
    assert_eq!(code, Some(5), "{said}");
    assert!(said.contains("argosd sem fila"), "{said}");
    assert!(said.contains("rodo sem vaga"), "{said}");
    let _ = fs::remove_dir_all(&empty);
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("argos-vaga-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The ticket of a granted `vaga` asked by a test client.
fn granted(reply: &Message) -> u64 {
    match reply {
        Message::Reply {
            error: None,
            key: Some(ticket),
            ..
        } => ticket.parse().unwrap(),
        other => panic!("not granted: {other:?}"),
    }
}

#[test]
fn only_the_owner_gives_a_slot_back() {
    let d = TestDaemon::start(Opts::default());
    let mut owner = d.client();
    let mut other = d.client();
    let ticket = granted(&owner.request(Request::Vaga {
        class: "fundo".into(),
        key: Some("dono".into()),
        his: false,
    }));
    let job = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    // Another connection can neither say the job's pid nor give the slot back.
    let started = Request::VagaStarted {
        ticket,
        pid: job.id(),
    };
    assert_eq!(
        reply_error(&other.request(started.clone())).as_deref(),
        Some("Essa vaga não é sua.")
    );
    assert_eq!(reply_error(&owner.request(started)), None);
    let done = Request::VagaDone { ticket };
    assert_eq!(
        reply_error(&other.request(done.clone())).as_deref(),
        Some("Essa vaga não é sua.")
    );
    assert!(cli(&home(&d), &["fila"]).1.contains("dono, pid "));
    // The owner leaves with its job running: the slot stays the job's.
    drop(owner);
    std::thread::sleep(Duration::from_millis(500));
    assert!(cli(&home(&d), &["fila"]).1.contains("fundo: 1 de 1 vaga"));
    let mut job = job;
    job.kill().unwrap();
    job.wait().unwrap();
    assert!(comes_true_within(Duration::from_secs(5), || {
        cli(&home(&d), &["fila"]).1.contains("fundo: 0 de 1 vaga")
    }));
    let _ = other.request(done);
}

#[test]
fn the_central_never_waits_for_a_slot() {
    let d = TestDaemon::start(Opts {
        central: true,
        table: Some("padrao\tworkspace\n".into()),
        ..Opts::default()
    });
    let home = home(&d);
    let mut c = d.client();
    let rail = c.next_sessions(|s| s.iter().any(|v| v.central && v.open && v.pid.is_some()));
    let central = rail.iter().find(|v| v.central).unwrap().key.clone();
    c.attach(&central, 80, 24);
    let log = d.work().join("ordem.log");
    // The slot is held, and a job waits before the central asks.
    let holder = vaga(
        &home,
        &[
            "fundo",
            "--chave",
            "x",
            "--",
            "/bin/sh",
            "-c",
            &job(&log, "x", "10"),
        ],
    );
    assert!(comes_true_within(Duration::from_secs(10), || !lines(&log).is_empty()));
    let waiting = vaga(
        &home,
        &[
            "fundo",
            "--chave",
            "w",
            "--",
            "/bin/sh",
            "-c",
            &job(&log, "w", "0"),
        ],
    );
    assert!(comes_true_within(Duration::from_secs(10), || {
        cli(&home, &["fila"]).1.contains("na fila: w")
    }));
    c.input(
        &central,
        &format!(
            "vaga {} {} central {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            home.display(),
            log.display()
        ),
    );
    c.wait_text(&central, "vaga-sent:central");
    assert!(comes_true_within(Duration::from_secs(5), || {
        lines(&log).contains(&"start-central".to_string())
    }));
    // It went while x held the slot, and before w.
    let now = lines(&log);
    assert!(!now.contains(&"end-x".to_string()), "{now:?}");
    assert!(!now.contains(&"start-w".to_string()), "{now:?}");
    finish(holder);
    finish(waiting);
}
