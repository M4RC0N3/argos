//! The messages for a sleeping session, on the argosd binary's code. A row sleeps after one second;
//! the fake Claude Code echoes each line it reads (`eco:`), so the screen shows what was typed into
//! it, and in what order.

mod support;

use std::fs;
use std::time::Duration;

use argos_core::janus::Activity;
use argos_core::mail::{AWAKE, CLOSED, Mailbox, NOT_INSIDE};
use argos_core::proto::Request;
use support::{
    Opts, TIMEOUT, TestClient, TestDaemon, comes_true_within, mcp_inside, mcp_result, reply_error,
    view, write_janus, write_janus_with,
};

const ID: &str = "f2a9c4e7-1b3d-4f6e-9a8c-2d4b6f8e0a17";

fn start() -> TestDaemon {
    start_with(Opts::default())
}

fn start_with(opts: Opts) -> TestDaemon {
    TestDaemon::start(Opts {
        sleep_after_secs: Some(1),
        waves_settle_ms: opts.waves_settle_ms.or(Some(200)),
        ..opts
    })
}

fn wait_activity(c: &mut TestClient, key: &str, activity: Activity) {
    c.next_sessions(|s| {
        s.iter()
            .any(|v| v.key == key && v.activity == Some(activity))
    });
}

/// A session at rest in `folder`, asleep after its second.
fn asleep_in(d: &TestDaemon, c: &mut TestClient, folder: &str) -> String {
    let (key, pid) = c.start_session("dorme", folder);
    write_janus(&d.paths.janus_dir, ID, "waiting", Some("finished"), pid);
    wait_activity(c, &key, Activity::Idle);
    assert!(comes_true_within(TIMEOUT, || asleep(d, &key)));
    key
}

fn asleep_row(d: &TestDaemon, c: &mut TestClient) -> String {
    asleep_in(d, c, &d.work_str())
}

fn asleep(d: &TestDaemon, key: &str) -> bool {
    let rail = TestClient::current(&d.socket());
    let v = view(&rail, key);
    !v.open && v.asleep
}

/// A session that sends, awake and with no Janus state, so it never sleeps; attached by `c`.
fn sender(d: &TestDaemon, c: &mut TestClient, name: &str) -> String {
    let (key, _) = c.start_session(name, &d.work_str());
    c.attach(&key, 0, 0);
    key
}

/// `argos_send(to, text)` from inside the session `by`: the answer and whether it is an error.
fn send(d: &TestDaemon, c: &mut TestClient, by: &str, to: &str, text: &str) -> (String, bool) {
    let call = mcp_inside(
        d,
        c,
        by,
        "argos_send",
        serde_json::json!({"session": to, "text": text}),
        None,
    );
    mcp_result(&call, Duration::from_secs(10))
}

fn kept(d: &TestDaemon, c: &mut TestClient, by: &str, to: &str, text: &str) {
    let (answer, error) = send(d, c, by, to, text);
    assert!(!error, "{answer}");
}

/// The woken row rests again, in a new state: Janus writes it as at the end of a turn.
fn rests(d: &TestDaemon, _c: &mut TestClient, key: &str) {
    let pid = || {
        let rail = TestClient::current(&d.socket());
        let v = view(&rail, key);
        v.pid.filter(|_| v.open)
    };
    assert!(comes_true_within(TIMEOUT, || pid().is_some()));
    let pid = pid().unwrap();
    // A new second, so the rest begins after the last message typed.
    std::thread::sleep(Duration::from_millis(1100));
    write_janus_with(
        &d.paths.janus_dir,
        ID,
        "waiting",
        Some("finished"),
        pid,
        serde_json::Value::Null,
        &iso_now(),
    );
}

/// Now as Janus writes it, `YYYY-MM-DDTHH:MM:SSZ` (the civil date from the days since 1970).
fn iso_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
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

fn waiting(d: &TestDaemon) -> Mailbox {
    fs::read_to_string(d.paths.home.join("mail.json"))
        .map(|t| Mailbox::from_json(&t).unwrap())
        .unwrap_or_default()
}

/// The fake Claude Code's echo of a message it read: once per message typed (the terminal's own
/// echo of the keys shows it a second time, without `eco:`).
fn said(from: &str, text: &str) -> String {
    format!("eco:\u{1b}[200~Recado de {from}, guardado pelo Argos até você voltar: {text}")
}

#[test]
fn two_senders_three_messages_arrive_in_order_once_each() {
    let d = start();
    let mut c = d.client();
    let key = asleep_row(&d, &mut c);
    let a = sender(&d, &mut c, "remetente-a");
    let b = sender(&d, &mut c, "remetente-b");
    kept(&d, &mut c, &a, "dorme", "primeiro");
    kept(&d, &mut c, &b, "dorme", "segundo");
    kept(&d, &mut c, &a, "dorme", "terceiro");
    assert_eq!(waiting(&d).count_for(&key, i64::MAX), 3);
    c.attach(&key, 0, 0);
    for (from, text) in [
        ("remetente-a", "primeiro"),
        ("remetente-b", "segundo"),
        ("remetente-a", "terceiro"),
    ] {
        rests(&d, &mut c, &key);
        c.wait_text(&key, &said(from, text));
    }
    // Each was found after the one before (`wait_text` reads on from the last match): the order.
    assert!(comes_true_within(TIMEOUT, || waiting(&d)
        .count_for(&key, i64::MAX)
        == 0));
    // None comes again, even past another rest.
    rests(&d, &mut c, &key);
    for (from, text) in [
        ("remetente-a", "primeiro"),
        ("remetente-b", "segundo"),
        ("remetente-a", "terceiro"),
    ] {
        assert!(!c.shows_within(&key, &said(from, text), Duration::from_millis(1500)));
    }
}

#[test]
fn a_restart_in_the_middle_neither_loses_nor_repeats() {
    let mut d = start();
    let mut c = d.client();
    let key = asleep_row(&d, &mut c);
    let a = sender(&d, &mut c, "remetente-a");
    for text in ["primeiro", "segundo", "terceiro"] {
        kept(&d, &mut c, &a, "dorme", text);
    }
    c.attach(&key, 0, 0);
    rests(&d, &mut c, &key);
    c.wait_text(&key, &said("remetente-a", "primeiro"));
    assert!(comes_true_within(TIMEOUT, || waiting(&d)
        .count_for(&key, i64::MAX)
        == 2));
    drop(c);
    d.restart();
    assert_eq!(waiting(&d).count_for(&key, i64::MAX), 2);
    let mut c = d.client();
    assert_eq!(
        reply_error(&c.request(Request::Resume { key: key.clone() })),
        None
    );
    c.attach(&key, 0, 0);
    for text in ["segundo", "terceiro"] {
        rests(&d, &mut c, &key);
        c.wait_text(&key, &said("remetente-a", text));
    }
    assert!(comes_true_within(TIMEOUT, || waiting(&d)
        .count_for(&key, i64::MAX)
        == 0));
    // The one typed before the restart never comes again.
    rests(&d, &mut c, &key);
    assert!(!c.shows_within(
        &key,
        &said("remetente-a", "primeiro"),
        Duration::from_millis(1500)
    ));
}

#[test]
fn a_message_that_could_not_be_typed_stays_in_the_queue() {
    let d = start();
    let mut c = d.client();
    let key = asleep_row(&d, &mut c);
    let a = sender(&d, &mut c, "remetente-a");
    kept(&d, &mut c, &a, "dorme", "espera a caixa");
    c.next_sessions_within(Duration::from_secs(5), |s| {
        s.iter().any(|v| v.key == key && v.open)
    });
    c.attach(&key, 0, 0);
    // His draft in the box: nothing is typed over it.
    c.input(&key, "abc");
    rests(&d, &mut c, &key);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(waiting(&d).count_for(&key, i64::MAX), 1);
    assert!(!c.shows_within(&key, &said("remetente-a", "espera a caixa"), Duration::ZERO));
    // He erases it, key by key: the message goes.
    for _ in 0..3 {
        c.input(&key, "\x7f");
    }
    c.wait_text(&key, &said("remetente-a", "espera a caixa"));
    assert!(comes_true_within(TIMEOUT, || waiting(&d)
        .count_for(&key, i64::MAX)
        == 0));
}

#[test]
fn a_message_for_a_row_awake_or_only_closed_is_refused() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("acordada", &d.work_str());
    let a = sender(&d, &mut c, "remetente-a");
    assert_eq!(send(&d, &mut c, &a, "acordada", "oi"), (AWAKE.into(), true));
    c.input(&key, "/exit\r");
    c.next_sessions(|s| s.iter().any(|v| v.key == key && !v.open));
    assert_eq!(
        send(&d, &mut c, &a, "acordada", "oi"),
        (CLOSED.into(), true)
    );
    assert_eq!(waiting(&d).count_for(&key, i64::MAX), 0);
}

#[test]
fn a_client_that_is_not_the_session_it_names_is_refused() {
    // Review of #145: any client of the socket typed "Recado de central…" into a sleeping session.
    let d = start();
    let mut c = d.client();
    let key = asleep_row(&d, &mut c);
    let a = sender(&d, &mut c, "remetente-a");
    let sent = c.request(Request::Send {
        to: key.clone(),
        by: a.clone(),
        text: "de fora".into(),
        due: None,
    });
    assert_eq!(reply_error(&sent).as_deref(), Some(NOT_INSIDE));
    let woken = c.request(Request::Wake {
        key: key.clone(),
        by: a.clone(),
    });
    assert_eq!(reply_error(&woken).as_deref(), Some(NOT_INSIDE));
    // `argosd send --by` from outside the session: the argument is not trusted.
    let (code, out, err) = send_cli(&d, "dorme", &a, "de fora");
    assert_eq!((code, out.as_str(), err.trim()), (Some(1), "", NOT_INSIDE));
    assert_eq!(waiting(&d).count_for(&key, i64::MAX), 0);
    std::thread::sleep(Duration::from_millis(500));
    assert!(asleep(&d, &key));
}

#[test]
fn a_message_for_a_row_of_another_profile_is_refused() {
    let d = start_with(Opts {
        table: Some("alfa\t{root}/work\nbeta\t{root}/beta\npadrao\talfa\n".into()),
        ..Opts::default()
    });
    let beta = d.dir.path().join("beta");
    fs::create_dir_all(&beta).unwrap();
    let mut c = d.client();
    let key = asleep_in(&d, &mut c, &beta.display().to_string());
    let a = sender(&d, &mut c, "remetente-a");
    let (answer, error) = send(&d, &mut c, &a, "dorme", "de outro perfil");
    assert!(error, "{answer}");
    let file = d.paths.home.join("recado.txt");
    fs::write(&file, "de outro perfil").unwrap();
    c.input(
        &a,
        &format!(
            "send {} {} {a} dorme {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            d.paths.home.display(),
            file.display()
        ),
    );
    c.wait_text(&a, "send-exit:1");
    assert_eq!(waiting(&d).count_for(&key, i64::MAX), 0);
    assert!(asleep(&d, &key));
}

#[test]
fn a_wake_that_does_not_open_leaves_the_row_asleep_and_the_message_for_the_next() {
    // A wake again two seconds after one that did not open it.
    let d = start_with(Opts {
        mail_wake_again_secs: Some(2),
        ..Opts::default()
    });
    let folder = d.work().join("sub");
    fs::create_dir_all(&folder).unwrap();
    let mut c = d.client();
    let key = asleep_in(&d, &mut c, &folder.display().to_string());
    let a = sender(&d, &mut c, "remetente-a");
    // Its folder went away: the wave cannot open it.
    fs::remove_dir_all(&folder).unwrap();
    kept(&d, &mut c, &a, "dorme", "para depois");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(asleep(&d, &key));
    assert_eq!(waiting(&d).count_for(&key, i64::MAX), 1);
    // The folder is back: the next try opens it by itself, and the message goes, once.
    fs::create_dir_all(&folder).unwrap();
    c.next_sessions_within(Duration::from_secs(10), |s| {
        s.iter().any(|v| v.key == key && v.open)
    });
    c.attach(&key, 0, 0);
    rests(&d, &mut c, &key);
    c.wait_text(&key, &said("remetente-a", "para depois"));
    assert!(comes_true_within(TIMEOUT, || waiting(&d)
        .count_for(&key, i64::MAX)
        == 0));
    rests(&d, &mut c, &key);
    assert!(!c.shows_within(
        &key,
        &said("remetente-a", "para depois"),
        Duration::from_millis(1500)
    ));
}

#[test]
fn a_restart_with_the_row_still_in_the_queue_of_the_waves_delivers_its_message_once() {
    // Review of #145: the queue of the waves lives in memory. A long settle keeps three senders
    // "starting", so the gate is full and the woken row waits in the queue.
    let mut d = start_with(Opts {
        waves_settle_ms: Some(60_000),
        ..Opts::default()
    });
    let mut c = d.client();
    let key = asleep_row(&d, &mut c);
    let a = sender(&d, &mut c, "remetente-a");
    sender(&d, &mut c, "remetente-b");
    sender(&d, &mut c, "remetente-c");
    kept(&d, &mut c, &a, "dorme", "depois do reinicio");
    assert!(comes_true_within(TIMEOUT, || {
        let rail = TestClient::current(&d.socket());
        let v = view(&rail, &key);
        v.queued && !v.open
    }));
    drop(c);
    d.restart();
    assert_eq!(waiting(&d).count_for(&key, i64::MAX), 1);
    let mut c = d.client();
    // Nothing is starting in the new life: it opens by itself, and the message goes, once.
    c.next_sessions_within(Duration::from_secs(10), |s| {
        s.iter().any(|v| v.key == key && v.open)
    });
    c.attach(&key, 0, 0);
    rests(&d, &mut c, &key);
    c.wait_text(&key, &said("remetente-a", "depois do reinicio"));
    assert!(comes_true_within(TIMEOUT, || waiting(&d)
        .count_for(&key, i64::MAX)
        == 0));
    rests(&d, &mut c, &key);
    assert!(!c.shows_within(
        &key,
        &said("remetente-a", "depois do reinicio"),
        Duration::from_millis(1500)
    ));
}

#[test]
fn at_start_a_row_with_a_message_stays_past_the_seven_days_and_a_message_off_the_rail_leaves() {
    // Review of #145: the expiry at start kept no row for its messages.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let old = now - argos_core::registry::RETENTION_SECS - 3600;
    let mut registry = argos_core::registry::Registry::default();
    for (key, name) in [
        ("k-com-recado", "com-recado"),
        ("k-sem-recado", "sem-recado"),
    ] {
        registry.add(key.into(), name, "{root}/work", old).unwrap();
        registry.sleep(key, old);
    }
    let mut mailbox = Mailbox::default();
    mailbox
        .push("k-com-recado", "remetente-a", "ainda vale", old)
        .unwrap();
    mailbox
        .push("k-fora", "remetente-a", "de ninguém", old)
        .unwrap();
    let d = start_with(Opts {
        sessions_json: Some(registry.to_json()),
        mail_json: Some(mailbox.to_json()),
        ..Opts::default()
    });
    let rail = TestClient::current(&d.socket());
    assert!(rail.iter().any(|v| v.key == "k-com-recado"));
    assert!(rail.iter().all(|v| v.key != "k-sem-recado"));
    let kept = waiting(&d);
    assert_eq!(kept.count_for("k-com-recado", i64::MAX), 1);
    assert_eq!(kept.count_for("k-fora", i64::MAX), 0);
}

#[test]
fn dismiss_reports_two_kept_messages_and_removes_only_its_mail() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let mut registry = argos_core::registry::Registry::default();
    let mut mailbox = Mailbox::default();
    for key in ["gone", "stays"] {
        registry.add(key.into(), key, "{root}/work", now).unwrap();
        registry.close(key, now);
        mailbox.push(key, "sender", "first", now).unwrap();
    }
    mailbox.push("gone", "sender", "second", now).unwrap();
    let d = start_with(Opts {
        sessions_json: Some(registry.to_json()),
        mail_json: Some(mailbox.to_json()),
        ..Opts::default()
    });
    let reply = d.client().request(Request::Dismiss {
        key: "gone".into(),
        force: false,
    });
    assert_eq!(reply_error(&reply), None);
    assert_eq!(serde_json::to_value(reply).unwrap()["mail_left"], 2);
    let remaining = waiting(&d);
    assert_eq!(remaining.count_for("gone", i64::MAX), 0);
    assert_eq!(remaining.count_for("stays", i64::MAX), 1);
}

/// `argosd send <name> --by <key>` with `text` on standard input, from the test's own process.
fn send_cli(d: &TestDaemon, name: &str, by: &str, text: &str) -> (Option<i32>, String, String) {
    use std::io::Write;
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_argosd"))
        .args(["send", name, "--by", by])
        .env_clear()
        .env("HOME", &d.paths.user_home)
        .env("ARGOS_HOME", &d.paths.home)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// `argosd send` from inside the session `by`, as the plugin's hook runs it: the exit code and
/// what it printed.
fn send_inside(
    d: &TestDaemon,
    c: &mut TestClient,
    by: &str,
    name: &str,
    text: &str,
) -> (String, String, String) {
    let file = d.paths.home.join(format!("recado-{by}-{name}.txt"));
    fs::write(&file, text).unwrap();
    c.input(
        by,
        &format!(
            "send {} {} {by} {name} {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            d.paths.home.display(),
            file.display()
        ),
    );
    let done = d.paths.home.join(format!("recado-{by}-{name}.txt.code"));
    assert!(comes_true_within(TIMEOUT, || fs::read_to_string(&done)
        .is_ok_and(|t| t.ends_with('\n'))));
    let read =
        |ext: &str| fs::read_to_string(format!("{}.{ext}", file.display())).unwrap_or_default();
    (read("code").trim().to_string(), read("out"), read("err"))
}

#[test]
fn argosd_send_keeps_a_message_for_a_sleeping_row_and_says_so() {
    let d = start();
    let mut c = d.client();
    let key = asleep_row(&d, &mut c);
    // The sender: another row, awake, whose name on the rail signs the message.
    let by = sender(&d, &mut c, "remetente");
    let (code, out, err) = send_inside(&d, &mut c, &by, "dorme", "linha um\nlinha dois");
    assert_eq!(code, "0", "{err}");
    assert_eq!(out.trim(), argos_core::mail::kept("dorme"));
    let kept = waiting(&d);
    assert_eq!(kept.count_for(&key, i64::MAX), 1);
    let letter = kept.first_for(&key, i64::MAX).unwrap();
    assert_eq!(
        (letter.from.as_str(), letter.text.as_str()),
        ("remetente", "linha um\nlinha dois")
    );
}

#[test]
fn argosd_send_lets_a_message_for_a_row_awake_go_as_a_send_message() {
    let d = start();
    let mut c = d.client();
    let (awake, _) = c.start_session("acordada", &d.work_str());
    let by = sender(&d, &mut c, "remetente");
    let (code, out, err) = send_inside(&d, &mut c, &by, "acordada", "oi");
    assert_eq!(code, "1");
    assert!(out.is_empty());
    assert_eq!(err.trim(), AWAKE);
    assert_eq!(waiting(&d).count_for(&awake, i64::MAX), 0);
}

// ── The reminder at its time: a closed row, or one gone from the rail, gets a new session ──

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

/// The fake Claude Code's first prompt of the session named `name`, once it was born.
fn born_prompt(d: &TestDaemon, c: &mut TestClient, name: &str) -> String {
    let sessions = c.next_sessions(|s| s.iter().any(|v| v.name == name && v.open));
    let key = sessions
        .iter()
        .find(|v| v.name == name)
        .unwrap()
        .key
        .clone();
    c.attach(&key, 0, 0);
    c.wait_text(&key, "args:");
    d.argv_born(name).last().cloned().unwrap_or_default()
}

#[test]
fn a_reminder_due_for_a_closed_row_opens_a_new_session_in_its_folder() {
    let now = unix_now();
    let mut registry = argos_core::registry::Registry::default();
    registry
        .add("k-fechada".into(), "obra", "{root}/work", now - 600)
        .unwrap();
    registry.close("k-fechada", now - 300);
    let mut mailbox = Mailbox::default();
    mailbox
        .remind(
            "k-fechada",
            "central",
            "rodar a suíte",
            now - 100,
            now - 5,
            "{root}/work",
        )
        .unwrap();
    let d = start_with(Opts {
        sessions_json: Some(registry.to_json()),
        mail_json: Some(mailbox.to_json()),
        ..Opts::default()
    });
    let mut c = d.client();
    assert_eq!(
        born_prompt(&d, &mut c, "obra-2"),
        "Lembrete de central, guardado pelo Argos para agora: rodar a suíte"
    );
    let rail = TestClient::current(&d.socket());
    let new = rail.iter().find(|v| v.name == "obra-2").unwrap();
    assert_eq!(new.cwd, d.work_str());
    assert!(support::comes_true_within(Duration::from_secs(5), || {
        waiting(&d).is_empty()
    }));
}

#[test]
fn a_reminder_whose_row_left_the_rail_opens_in_the_nearest_folder_that_is_there() {
    let now = unix_now();
    let mut mailbox = Mailbox::default();
    mailbox
        .remind(
            "k-fora",
            "central",
            "conferir o deploy",
            now - 100,
            now - 5,
            "{root}/work/sumiu",
        )
        .unwrap();
    let d = start_with(Opts {
        mail_json: Some(mailbox.to_json()),
        ..Opts::default()
    });
    let mut c = d.client();
    assert_eq!(
        born_prompt(&d, &mut c, "work"),
        "Lembrete de central, guardado pelo Argos para agora: conferir o deploy"
    );
    let rail = TestClient::current(&d.socket());
    assert_eq!(
        rail.iter().find(|v| v.name == "work").unwrap().cwd,
        d.work_str()
    );
    assert!(support::comes_true_within(Duration::from_secs(5), || {
        waiting(&d).is_empty()
    }));
}

#[test]
fn a_reminder_before_its_time_opens_nothing_and_stays() {
    let now = unix_now();
    let mut registry = argos_core::registry::Registry::default();
    registry
        .add("k-fechada".into(), "obra", "{root}/work", now - 600)
        .unwrap();
    registry.close("k-fechada", now - 300);
    let mut mailbox = Mailbox::default();
    mailbox
        .remind(
            "k-fechada",
            "central",
            "amanhã",
            now - 100,
            now + 3600,
            "{root}/work",
        )
        .unwrap();
    let d = start_with(Opts {
        sessions_json: Some(registry.to_json()),
        mail_json: Some(mailbox.to_json()),
        ..Opts::default()
    });
    std::thread::sleep(Duration::from_millis(800));
    let rail = TestClient::current(&d.socket());
    assert_eq!(rail.len(), 1, "{rail:?}");
    assert_eq!(waiting(&d).count_for("k-fechada", i64::MAX), 1);
}

// ── argos_remind: a session sets a reminder for itself, or for a row of its profile ──

/// `argos_remind` from inside the session `by`: the answer and whether it is an error.
fn remind(d: &TestDaemon, c: &mut TestClient, by: &str, args: serde_json::Value) -> (String, bool) {
    let call = mcp_inside(d, c, by, "argos_remind", args, None);
    mcp_result(&call, Duration::from_secs(10))
}

#[test]
fn argos_remind_keeps_a_reminder_for_the_session_with_its_time_and_folder() {
    let d = start();
    let mut c = d.client();
    let by = sender(&d, &mut c, "obra");
    let before = unix_now();
    let (answer, error) = remind(
        &d,
        &mut c,
        &by,
        serde_json::json!({"at": "00:00", "text": "rodar a suíte"}),
    );
    assert!(!error, "{answer}");
    assert!(
        answer.starts_with("Marcado: o Argos entrega o lembrete a obra em "),
        "{answer}"
    );
    assert!(answer.contains(" às 00:00."), "{answer}");
    let kept = waiting(&d);
    let letter = kept.reminders_due(i64::MAX)[0].clone();
    assert_eq!(
        (
            letter.to.as_str(),
            letter.from.as_str(),
            letter.text.as_str()
        ),
        (by.as_str(), "obra", "rodar a suíte")
    );
    // The folder kept is the real one (on macOS the temporary folder is under `/var`, a link to
    // `/private/var`).
    let real = fs::canonicalize(d.work()).unwrap().display().to_string();
    assert_eq!(letter.folder.as_deref(), Some(real.as_str()));
    let due = letter.due.unwrap();
    assert!(
        due > before && due <= before + 86_400 + 60,
        "{due} {before}"
    );
    // Not due yet: nothing typed, the row stays as it was.
    assert!(kept.first_for(&by, before).is_none());
}

#[test]
fn argos_remind_refuses_a_time_it_cannot_read_and_keeps_nothing() {
    let d = start();
    let mut c = d.client();
    let by = sender(&d, &mut c, "obra");
    let (answer, error) = remind(
        &d,
        &mut c,
        &by,
        serde_json::json!({"at": "amanhã", "text": "rodar a suíte"}),
    );
    assert!(error);
    assert_eq!(answer, argos_core::mail::WHEN);
    assert!(waiting(&d).is_empty());
}

#[test]
fn a_reminder_sent_over_the_socket_from_outside_the_session_is_refused() {
    let d = start();
    let mut c = d.client();
    let by = sender(&d, &mut c, "obra");
    let sent = c.request(Request::Send {
        to: by.clone(),
        by: by.clone(),
        text: "de fora".into(),
        due: Some(unix_now() + 600),
    });
    assert_eq!(reply_error(&sent).as_deref(), Some(NOT_INSIDE));
    assert!(waiting(&d).is_empty());
}

// ── review of #249: proofs ──

#[test]
fn review249_a_reminder_for_tomorrow_does_not_make_an_awake_row_take_a_message() {
    let d = start();
    let mut c = d.client();
    let awake = sender(&d, &mut c, "acordada");
    let (answer, error) = remind(
        &d,
        &mut c,
        &awake,
        serde_json::json!({"at": "00:00", "text": "amanhã"}),
    );
    assert!(!error, "{answer}");
    let by = sender(&d, &mut c, "remetente");
    let (code, out, err) = send_inside(&d, &mut c, &by, "acordada", "oi");
    assert_eq!((code.as_str(), err.trim()), ("1", AWAKE), "{out}");
}

#[test]
fn review249_a_reminder_too_long_to_open_a_session_is_refused_when_set() {
    let d = start();
    let mut c = d.client();
    let by = sender(&d, &mut c, "obra");
    let long = "x".repeat(argos_core::launch::PROMPT_MAX + 1);
    let (answer, error) = remind(
        &d,
        &mut c,
        &by,
        serde_json::json!({"at": "00:00", "text": long}),
    );
    assert!(error, "accepted: {}", &answer[..answer.len().min(120)]);
    assert_eq!(answer, argos_core::mail::TOO_LONG_TO_OPEN);
    assert!(waiting(&d).is_empty());
}

#[test]
fn review249_a_row_whose_folder_links_into_a_client_takes_no_reminder_from_outside() {
    let d = start();
    let mut c = d.client();
    let root = d.paths.user_home.clone();
    let real = root.join("workspace/negocios/clientes/acme-inventada");
    fs::create_dir_all(&real).unwrap();
    let link = root.join("atalho");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    // Baseline: the same row in the client's real folder is refused.
    let (inside, _) = c.start_session("cliente", &real.display().to_string());
    let by = sender(&d, &mut c, "fora");
    let (answer, error) = remind(
        &d,
        &mut c,
        &by,
        serde_json::json!({"at": "00:00", "text": "x", "session": "cliente"}),
    );
    assert!(
        error && answer == argos_core::mail::CROSSES,
        "baseline: {answer}"
    );
    let _ = inside;
    // Through the link: the same client's folder, so the same refusal.
    c.start_session("atalho", &link.display().to_string());
    let (answer, error) = remind(
        &d,
        &mut c,
        &by,
        serde_json::json!({"at": "00:00", "text": "x", "session": "atalho"}),
    );
    assert!(error, "accepted through the link: {answer}");
}

#[test]
fn a_reminder_for_tomorrow_keeps_no_row_on_the_rail_past_its_days() {
    // A message keeps a closed row on the rail past the seven days; a reminder not due does not:
    // the row goes, and the reminder stays, to open a new session at its time.
    let now = unix_now();
    let old = now - 8 * 86_400;
    let mut registry = argos_core::registry::Registry::default();
    registry
        .add("k-velha".into(), "velha", "{root}/work", old)
        .unwrap();
    registry.close("k-velha", old);
    let mut mailbox = Mailbox::default();
    mailbox
        .remind(
            "k-velha",
            "central",
            "amanhã",
            now - 100,
            now + 86_400,
            "{root}/work",
        )
        .unwrap();
    let d = start_with(Opts {
        sessions_json: Some(registry.to_json()),
        mail_json: Some(mailbox.to_json()),
        ..Opts::default()
    });
    let rail = TestClient::current(&d.socket());
    assert!(rail.iter().all(|v| v.key != "k-velha"), "{rail:?}");
    assert_eq!(waiting(&d).reminders_due(i64::MAX).len(), 1);
}

#[test]
fn reminders_due_together_open_one_session_at_a_time() {
    // After the Mac was off, every reminder came due at once: each Janus tick opens one, never
    // all of them in the same instant.
    let now = unix_now();
    let mut registry = argos_core::registry::Registry::default();
    let mut mailbox = Mailbox::default();
    for (key, name) in [("k-a", "obra-a"), ("k-b", "obra-b"), ("k-c", "obra-c")] {
        registry
            .add(key.into(), name, "{root}/work", now - 600)
            .unwrap();
        registry.close(key, now - 300);
        mailbox
            .remind(key, "central", "na hora", now - 100, now - 5, "{root}/work")
            .unwrap();
    }
    let d = start_with(Opts {
        sessions_json: Some(registry.to_json()),
        mail_json: Some(mailbox.to_json()),
        ..Opts::default()
    });
    let opened = || {
        TestClient::current(&d.socket())
            .iter()
            .filter(|v| v.open && v.name.ends_with("-2"))
            .count()
    };
    let deadline = std::time::Instant::now() + TIMEOUT;
    let mut seen = 0;
    while seen < 3 {
        assert!(std::time::Instant::now() < deadline, "only {seen} opened");
        let now = opened();
        assert!(now <= seen + 1, "{now} opened at once, after {seen}");
        seen = now;
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_reminder_never_opens_through_a_link_out_of_its_client() {
    // The client's folder is a link to a folder of no client: the climb from its gone subfolder
    // stops there, nothing opens, and the reminder leaves.
    let mut d = start();
    let root = d.paths.user_home.clone();
    let out = root.join("fora");
    fs::create_dir_all(&out).unwrap();
    let clients = root.join("workspace/negocios/clientes");
    fs::create_dir_all(&clients).unwrap();
    std::os::unix::fs::symlink(&out, clients.join("acme-inventada")).unwrap();
    let now = unix_now();
    let mut mailbox = Mailbox::default();
    let folder = clients.join("acme-inventada/sumiu").display().to_string();
    mailbox
        .remind(
            "k-fora",
            "central",
            "no cliente",
            now - 100,
            now - 5,
            &folder,
        )
        .unwrap();
    d.restart_with(|home| fs::write(home.join("mail.json"), mailbox.to_json()).unwrap());
    assert!(comes_true_within(TIMEOUT, || waiting(&d).is_empty()));
    let rail = TestClient::current(&d.socket());
    assert!(rail.is_empty(), "{rail:?}");
}

#[test]
fn a_reminder_for_a_row_opened_through_a_link_keeps_the_real_folder() {
    // Both in the same client, one through a link: allowed, and the folder kept is where the
    // link leads, so at its time the new session opens in the client's folder, not beside the link.
    let d = start();
    let mut c = d.client();
    let root = d.paths.user_home.clone();
    let real = root.join("workspace/negocios/clientes/acme-inventada");
    fs::create_dir_all(&real).unwrap();
    let link = root.join("atalho");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let (by, _) = c.start_session("cliente", &real.display().to_string());
    c.attach(&by, 0, 0);
    c.start_session("atalho", &link.display().to_string());
    let (answer, error) = remind(
        &d,
        &mut c,
        &by,
        serde_json::json!({"at": "00:00", "text": "x", "session": "atalho"}),
    );
    assert!(!error, "{answer}");
    let kept = waiting(&d);
    let letter = kept.reminders_due(i64::MAX)[0].clone();
    let real = fs::canonicalize(&real).unwrap().display().to_string();
    assert_eq!(letter.folder.as_deref(), Some(real.as_str()));
}

#[test]
fn a_reminder_not_due_is_not_in_the_lists_count_of_messages() {
    let d = start();
    let mut c = d.client();
    let by = sender(&d, &mut c, "obra");
    let (answer, error) = remind(
        &d,
        &mut c,
        &by,
        serde_json::json!({"at": "00:00", "text": "amanhã"}),
    );
    assert!(!error, "{answer}");
    assert_eq!(waiting(&d).reminders_due(i64::MAX).len(), 1);
    let rail = TestClient::current(&d.socket());
    assert_eq!(view(&rail, &by).mail, 0);
}
