//! Argos's own requests in argosd: the window reports and takes off, anyone lists and checks,
//! and the list lives in `pending.json` (spec 2026-11-17-argos-app-com-plugins §4.3).

mod support;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use argos_core::pending::{self, AskedIn, Kind, NOT_A_REPEAT, Seen, UNKNOWN};
use argos_core::proto::{self, ClientLine, Message, PROTOCOL_VERSION, Request};
use support::{Opts, TestClient, TestDaemon, reply_error, reply_key};

const NOT_THE_WINDOW: &str = "Só a janela do Argos mexe nas Pendências do Argos.";
const NOT_THE_SESSION: &str = "Só a própria sessão manda o turno dela ao Argos.";
const TURN_TOO_LONG: &str = "O turno passa de 256 KiB.";
const TURN_MAX: usize = 262_144;
const TURN: &str = "Feito.\n\n> **Para você:** Rodar o roteiro inventado.\n>\n> `make -C ~/lugar/inventado restart`\n";
const INVENTED: &str = "00000000-0000-4000-8000-000000000000";

fn seen(key: &str, title: &str) -> Seen {
    Seen {
        key: key.into(),
        conversation: Some("c-inventada".into()),
        kind: Kind::Task,
        title: title.into(),
        body: "Depois confira o resultado.".into(),
        commands: vec!["make -C ~/lugar/inventado restart".into()],
        profile: None,
        name: None,
    }
}

fn report(c: &mut TestClient, key: &str, title: &str) -> Message {
    c.request(Request::PendingSeen {
        seen: seen(key, title),
        nonce: String::new(),
    })
}

fn home(d: &TestDaemon) -> PathBuf {
    d.socket().parent().unwrap().to_path_buf()
}

/// A program that is not the window: `nc` on the socket, so its peer is not this test program.
struct Stranger {
    child: Child,
    stdin: ChildStdin,
    rx: mpsc::Receiver<String>,
}

impl Stranger {
    fn connect(sock: &Path) -> Stranger {
        let mut child = Command::new("nc")
            .arg("-U")
            .arg(sock)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("nc on the PATH");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut s = Stranger { child, stdin, rx };
        s.send(
            1,
            Request::Hello {
                version: PROTOCOL_VERSION,
            },
        );
        assert_eq!(reply_error(&s.reply(1)), None);
        s
    }

    fn send(&mut self, id: u64, request: Request) {
        self.stdin
            .write_all(proto::encode(&ClientLine { id, request }).as_bytes())
            .unwrap();
    }

    fn reply(&mut self, id: u64) -> Message {
        loop {
            let line = self
                .rx
                .recv_timeout(Duration::from_secs(10))
                .expect("a reply");
            if let Ok(m @ Message::Reply { id: i, .. }) = serde_json::from_str::<Message>(&line)
                && i == id
            {
                return m;
            }
        }
    }
}

impl Drop for Stranger {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn the_window_reports_and_the_list_shows_it() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    assert_eq!(reply_error(&report(&mut c, &key, "Rodar o roteiro.")), None);
    let items = c.pending_of(&key);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Rodar o roteiro.");
    assert_eq!(items[0].commands, ["make -C ~/lugar/inventado restart"]);
    c.next_sessions(|s| s.iter().any(|v| v.key == key && v.pending == 1));
    let file = home(&d).join("pending.json");
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    // The same request again is no news.
    assert_eq!(
        reply_error(&report(&mut c, &key, "Rodar o\nroteiro.")),
        None
    );
    assert_eq!(c.pending_of(&key).len(), 1);
}

#[test]
fn the_list_brings_the_other_rows_of_the_profile_apart() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let one = c.create("teste-um", &d.work_str());
    let two = c.create("teste-dois", &d.work_str());
    assert_eq!(reply_error(&report(&mut c, &two, "Ler a outra.")), None);
    assert_eq!(reply_error(&report(&mut c, &one, "Rodar o roteiro.")), None);
    let (here, elsewhere) = c.pending_view_of(&one);
    let titles = |items: &[argos_core::pending::Item]| {
        items.iter().map(|i| i.title.clone()).collect::<Vec<_>>()
    };
    assert_eq!(titles(&here), ["Rodar o roteiro."]);
    assert_eq!(titles(&elsewhere), ["Ler a outra."]);
    let (here, elsewhere) = c.pending_view_of(&two);
    assert_eq!(titles(&here), ["Ler a outra."]);
    assert_eq!(titles(&elsewhere), ["Rodar o roteiro."]);
}

#[test]
fn another_profile_s_rows_never_come_into_elsewhere() {
    let d = TestDaemon::start(Opts {
        table: Some("oficina\t{root}/oficina\npadrao\tworkspace\n".into()),
        ..Opts::default()
    });
    let oficina = d.dir.path().join("oficina");
    std::fs::create_dir_all(&oficina).unwrap();
    let mut c = d.client();
    let mine = c.create("teste-um", &d.work_str());
    let sibling = c.create("teste-dois", &d.work_str());
    let foreign = c.create("teste-tres", &oficina.display().to_string());
    assert_eq!(
        reply_error(&report(&mut c, &mine, "Rodar o roteiro.")),
        None
    );
    assert_eq!(reply_error(&report(&mut c, &sibling, "Ler a irmã.")), None);
    assert_eq!(
        reply_error(&report(&mut c, &foreign, "De outro perfil.")),
        None
    );
    let titles = |items: &[argos_core::pending::Item]| {
        items.iter().map(|i| i.title.clone()).collect::<Vec<_>>()
    };
    let (here, elsewhere) = c.pending_view_of(&mine);
    assert_eq!(titles(&here), ["Rodar o roteiro."]);
    assert_eq!(titles(&elsewhere), ["Ler a irmã."]);
    let (here, elsewhere) = c.pending_view_of(&foreign);
    assert_eq!(titles(&here), ["De outro perfil."]);
    assert!(elsewhere.is_empty(), "{:?}", titles(&elsewhere));
}

#[test]
fn only_the_window_reports_and_takes_off() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    report(&mut c, &key, "Rodar o roteiro.");
    let id = c.pending_of(&key)[0].id.clone();
    let mut s = Stranger::connect(&d.socket());
    s.send(
        2,
        Request::PendingSeen {
            seen: seen(&key, "Plantado."),
            nonce: String::new(),
        },
    );
    s.send(
        3,
        Request::PendingRemove {
            item: id.clone(),
            nonce: String::new(),
        },
    );
    s.send(
        4,
        Request::PendingRestore {
            item: id.clone(),
            nonce: String::new(),
        },
    );
    for n in 2..=4 {
        assert_eq!(reply_error(&s.reply(n)).as_deref(), Some(NOT_THE_WINDOW));
    }
    // The window with a nonce not its own is refused the same way.
    let reply = c.request_as_is(Request::PendingRemove {
        item: id.clone(),
        nonce: INVENTED.into(),
    });
    assert_eq!(reply_error(&reply).as_deref(), Some(NOT_THE_WINDOW));
    let items = c.pending_of(&key);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Rodar o roteiro.");
    // A stranger may list and check: an agent's tools are clients like it.
    s.send(5, Request::PendingList { key: key.clone() });
    assert_eq!(reply_error(&s.reply(5)), None);
    s.send(
        6,
        Request::PendingCheck {
            item: id,
            note: "vi o #140".into(),
            by: None,
        },
    );
    assert_eq!(reply_error(&s.reply(6)), None);
}

#[test]
fn taken_off_and_restored() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    report(&mut c, &key, "Rodar o roteiro.");
    let id = c.pending_of(&key)[0].id.clone();
    let removed = c.request(Request::PendingRemove {
        item: id.clone(),
        nonce: String::new(),
    });
    assert_eq!(reply_error(&removed), None);
    assert!(c.pending_of(&key).is_empty());
    c.next_sessions(|s| s.iter().any(|v| v.key == key && v.pending == 0));
    let restored = c.request(Request::PendingRestore {
        item: id.clone(),
        nonce: String::new(),
    });
    assert_eq!(reply_error(&restored), None);
    assert_eq!(c.pending_of(&key).len(), 1);
    let unknown = c.request(Request::PendingRemove {
        item: "0000000000000000".into(),
        nonce: String::new(),
    });
    assert_eq!(reply_error(&unknown).as_deref(), Some(UNKNOWN));
}

#[test]
fn an_agent_checks_and_it_stays() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    report(&mut c, &key, "Rodar o roteiro.");
    let id = c.pending_of(&key)[0].id.clone();
    let checked = c.request(Request::PendingCheck {
        item: id,
        note: "vi o #140".into(),
        by: None,
    });
    assert_eq!(reply_error(&checked), None);
    let items = c.pending_of(&key);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].note.as_deref(), Some("vi o #140"));
}

#[test]
fn a_check_with_a_plain_proof_leaves_into_the_fold_that_he_undoes_and_clears() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    report(&mut c, &key, "Rodar o roteiro.");
    let id = c.pending_of(&key)[0].id.clone();
    let proof = "Gravei em /tmp/saida.txt.";
    let check = || Request::PendingCheck {
        item: id.clone(),
        note: proof.into(),
        by: Some(key.clone()),
    };
    let mut w = d.client();
    let checked = c.request(check());
    assert_eq!(reply_error(&checked), None);
    assert_eq!(reply_key(&checked).as_deref(), Some("left"));
    // A window hears the row's list without asking: out of the list, into the fold.
    w.next_matching(
        |m| matches!(m, Message::Pending { key: k, items, cleared, .. } if *k == key && items.is_empty() && cleared.iter().any(|i| i.id == id)),
        support::TIMEOUT,
    );
    c.next_sessions(|s| s.iter().any(|v| v.key == key && v.pending == 0));
    let fold = c.pending_fold_of(&key);
    assert_eq!(fold.len(), 1);
    assert_eq!(fold[0].checked_by.as_deref(), Some(key.as_str()));
    assert_eq!(fold[0].note.as_deref(), Some(proof));
    // A check of one in the fold is refused.
    let again = c.request(check());
    assert_eq!(reply_error(&again).as_deref(), Some(pending::LEFT));
    // Only the window clears the fold.
    let refused = c.request_as_is(Request::PendingClear {
        items: vec![id.clone()],
        nonce: INVENTED.into(),
    });
    assert_eq!(reply_error(&refused).as_deref(), Some(NOT_THE_WINDOW));
    // His undo, with no time limit: open again, with no check.
    let back = c.request(Request::PendingRestore {
        item: id.clone(),
        nonce: String::new(),
    });
    assert_eq!(reply_error(&back), None);
    let open = c.pending_of(&key);
    assert_eq!((open.len(), open[0].note.as_deref()), (1, None));
    assert!(c.pending_fold_of(&key).is_empty());
    // Into the fold again, then Limpar: taken off, with no undo.
    assert_eq!(reply_key(&c.request(check())).as_deref(), Some("left"));
    let cleared = c.request(Request::PendingClear {
        items: vec![id.clone()],
        nonce: String::new(),
    });
    assert_eq!(reply_error(&cleared), None);
    assert!(c.pending_fold_of(&key).is_empty());
    assert!(c.pending_of(&key).is_empty());
    let undo = c.request(Request::PendingRestore {
        item: id.clone(),
        nonce: String::new(),
    });
    assert_eq!(reply_error(&undo).as_deref(), Some(UNKNOWN));
    // A check that cites a PR stays, and says so; a row not on the rail is no one's check.
    report(&mut c, &key, "Abrir o conserto.");
    let pr = c.pending_of(&key)[0].id.clone();
    let waits = c.request(Request::PendingCheck {
        item: pr,
        note: "vi o #140".into(),
        by: Some("ffffffffffffffff".into()),
    });
    assert_eq!(reply_key(&waits).as_deref(), Some("waits"));
    let open = c.pending_of(&key);
    assert_eq!(open[0].note.as_deref(), Some("vi o #140"));
    assert_eq!(open[0].checked_by, None);
}

#[test]
fn it_survives_a_restart() {
    let mut d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    report(&mut c, &key, "Rodar o roteiro.");
    drop(c);
    d.restart();
    let mut c = d.client();
    let items = c.pending_of(&key);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Rodar o roteiro.");
}

#[test]
fn a_corrupt_list_is_set_aside() {
    let d = TestDaemon::start(Opts {
        pending_json: Some(("not json".into(), 0o600)),
        ..Opts::default()
    });
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    assert!(c.pending_of(&key).is_empty());
    let aside = fs::read_dir(home(&d))
        .unwrap()
        .filter_map(Result::ok)
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("pending.json.bad-")
        });
    assert!(aside, "the corrupt list was not set aside");
    // A new list starts, and is kept.
    assert_eq!(reply_error(&report(&mut c, &key, "Rodar o roteiro.")), None);
    assert!(home(&d).join("pending.json").exists());
}

#[test]
fn an_unreadable_list_is_never_overwritten() {
    let original = r#"{"items":[]}"#;
    let d = TestDaemon::start(Opts {
        pending_json: Some((original.into(), 0o000)),
        ..Opts::default()
    });
    let file = home(&d).join("pending.json");
    // A test run as root reads a file of mode 0 anyway: nothing to prove there.
    if fs::read_to_string(&file).is_ok() {
        return;
    }
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    assert_eq!(reply_error(&report(&mut c, &key, "Rodar o roteiro.")), None);
    assert_eq!(c.pending_of(&key).len(), 1);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
}

#[test]
fn the_fold_names_a_request_by_its_session_after_the_row_left_the_rail() {
    // The duck-os's `session_title`: the name a row had when it asked stays on its request,
    // by the window and by the turn, and the fold says it after the row is gone.
    let d = TestDaemon::start(Opts {
        table: Some("casa\t{root}/casa\npadrao\tcasa\n".into()),
        ..Opts::default()
    });
    let casa = d.dir.path().join("casa");
    fs::create_dir_all(&casa).unwrap();
    let mut c = d.client();
    let (one, _) = c.start_session("teste-um", &casa.display().to_string());
    let (two, _) = c.start_session("teste-dois", &casa.display().to_string());
    report(&mut c, &one, "Rodar o roteiro.");
    let id = c.pending_of(&one)[0].id.clone();
    assert_eq!(
        c.pending_of(&one)[0].session_name.as_deref(),
        Some("teste-um")
    );
    let other = "> **Para você:** Trocar a chave da horta.\n";
    text_from_inside(&d, &mut c, &two, &two, other);
    c.wait_text(&two, "turn-exit:0");
    let turned = c.pending_of(&two);
    assert_eq!(turned.len(), 1, "{turned:?}");
    assert_eq!(turned[0].session_name.as_deref(), Some("teste-dois"));
    let checked = c.request(Request::PendingCheck {
        item: id.clone(),
        note: "Gravei em /tmp/saida.txt.".into(),
        by: Some(one.clone()),
    });
    assert_eq!(reply_key(&checked).as_deref(), Some("left"));
    let ended = c.request(Request::End {
        key: one.clone(),
        force: true,
    });
    assert_eq!(reply_error(&ended), None);
    c.next_sessions(|s| s.iter().any(|v| v.key == one && !v.open));
    let dismissed = c.request(Request::Dismiss {
        key: one.clone(),
        force: true,
    });
    assert_eq!(reply_error(&dismissed), None);
    let fold = c.pending_fold_of(&two);
    let left = fold
        .iter()
        .find(|i| i.id == id)
        .expect("in the fold of its profile");
    assert_eq!(left.session_name.as_deref(), Some("teste-um"));
}

#[test]
fn a_proof_that_takes_it_into_the_fold_is_saved_and_reaches_the_window_and_the_rail() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let one = c.create("teste-um", &d.work_str());
    assert_eq!(
        reply_error(&report(&mut c, &one, "Abrir o conserto.")),
        None
    );
    let id = c.pending_of(&one)[0].id.clone();
    let checked = c.request(Request::PendingCheck {
        item: id.clone(),
        note: "Subiu no PR #12.".into(),
        by: None,
    });
    assert_eq!(reply_key(&checked).as_deref(), Some("waits"));
    c.next_sessions(|s| s.iter().any(|v| v.key == one && v.pending == 1));
    let pr = argos_core::proof::Need {
        kind: argos_core::proof::NeedKind::Pr,
        reference: "12".into(),
        repo: None,
    };
    let proved = c.request(Request::PendingProve {
        item: id.clone(),
        confirmed: vec![pr],
        contradicted: vec![],
    });
    assert_eq!(reply_error(&proved), None);
    // the window hears the list without it, the rail counts none, and the file keeps it cleared
    c.next_matching(
        |m| matches!(m, Message::Pending { key, items, cleared, .. } if *key == one && items.is_empty() && cleared.iter().any(|i| i.id == id)),
        support::TIMEOUT,
    );
    c.next_sessions(|s| s.iter().any(|v| v.key == one && v.pending == 0));
    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(home(&d).join("pending.json")).unwrap()).unwrap();
    let found = |v: &serde_json::Value| -> bool {
        fn walk(v: &serde_json::Value, id: &str) -> bool {
            match v {
                serde_json::Value::Object(o) => {
                    (o.get("id").and_then(|x| x.as_str()) == Some(id)
                        && o.get("state").and_then(|x| x.as_str()) == Some("cleared"))
                        || o.values().any(|x| walk(x, id))
                }
                serde_json::Value::Array(a) => a.iter().any(|x| walk(x, id)),
                _ => false,
            }
        }
        walk(v, &id)
    };
    assert!(found(&saved), "{saved}");
}

#[test]
fn a_session_off_the_rail_lists_nothing() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let key = c.create("teste-um", &d.work_str());
    report(&mut c, &key, "Rodar o roteiro.");
    let ended = c.request(Request::End {
        key: key.clone(),
        force: true,
    });
    assert_eq!(reply_error(&ended), None);
    c.next_sessions(|s| s.iter().any(|v| v.key == key && !v.open));
    let dismissed = c.request(Request::Dismiss {
        key: key.clone(),
        force: true,
    });
    assert_eq!(reply_error(&dismissed), None);
    assert!(c.pending_of(&key).is_empty());
    // And a report for a row not on the rail is refused.
    let reply = report(&mut c, &key, "Outro.");
    assert!(reply_error(&reply).is_some());
}

/// Sends `TURN` as a finished turn of row `as_key`, from inside the session of row `key`; the
/// session then prints `turn-exit:<code>`.
fn turn_from_inside(d: &TestDaemon, c: &mut TestClient, key: &str, as_key: &str) {
    text_from_inside(d, c, key, as_key, TURN);
}

/// The same with `text` as the answer.
fn text_from_inside(d: &TestDaemon, c: &mut TestClient, key: &str, as_key: &str, text: &str) {
    let file = home(d).join("turno.md");
    fs::write(&file, text).unwrap();
    c.input(
        key,
        &format!(
            "turn {} {} {as_key} c-inventada {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            home(d).display(),
            file.display()
        ),
    );
}

fn turn(key: &str, text: &str) -> Request {
    Request::Turn {
        key: key.into(),
        conversation: "c-inventada".into(),
        text: text.into(),
        elsewhere: false,
    }
}

#[test]
fn a_request_repeating_another_row_s_of_the_profile_goes_under_it() {
    let d = TestDaemon::start(Opts {
        table: Some("perfil-inventado\t{root}/outro\npadrao\tworkspace\n".into()),
        ..Opts::default()
    });
    let outro = d.dir.path().join("outro");
    fs::create_dir_all(&outro).unwrap();
    let mut c = d.client();
    let (foreign, _) = c.start_session("teste-tres", &outro.display().to_string());
    let (one, _) = c.start_session("teste-um", &d.work_str());
    let (two, _) = c.start_session("teste-dois", &d.work_str());
    // Every turn here is of the same made-up conversation: the two answers differ, so the same
    // request is two arrivals, as from two conversations.
    let asked = "> **Para você:** Publicar o relatório mensal de vendas.\n";
    let other_answer = format!("De outro perfil.\n\n{asked}");
    for (key, text) in [(&foreign, other_answer.as_str()), (&one, asked)] {
        text_from_inside(&d, &mut c, key, key, text);
        c.wait_text(key, "turn-exit:0");
    }
    let again = "> **Para você:** Publicar relatório mensal das vendas agora.\n";
    text_from_inside(&d, &mut c, &two, &two, again);
    c.wait_text(&two, "turn-exit:0");
    // The window hears the first's row too, with the repeat under it (review of #216).
    c.next_matching(
        |m| matches!(m, Message::Pending { key, items, .. } if *key == one && items.iter().any(|i| i.repeats.len() == 1)),
        support::TIMEOUT,
    );
    let first = c.pending_of(&one);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(first[0].repeats.len(), 1, "{first:?}");
    assert_eq!(first[0].repeats[0].key, two);
    // The row that repeated it holds it as its own too, as the duck-os's page_view.
    let theirs = c.pending_of(&two);
    assert_eq!(theirs.len(), 1);
    assert_eq!(theirs[0].id, first[0].id);
    // Another profile's, older, was never joined.
    let other = c.pending_of(&foreign);
    assert_eq!(other.len(), 1);
    assert!(other[0].repeats.is_empty());
}

#[test]
fn a_request_stays_in_the_profile_it_was_asked_in() {
    // As the duck-os keeps a request's profile from its birth: a change of the table never moves
    // a request into another profile's list (reviews of #217 and #219).
    let d = TestDaemon::start(Opts {
        table: Some("padrao\tworkspace\n".into()),
        ..Opts::default()
    });
    let moved = d.dir.path().join("movida");
    fs::create_dir_all(&moved).unwrap();
    let mut c = d.client();
    let (one, _) = c.start_session("teste-um", &d.work_str());
    let (two, _) = c.start_session("teste-dois", &moved.display().to_string());
    text_from_inside(
        &d,
        &mut c,
        &one,
        &one,
        "> **Para você:** Publicar o relatório mensal de vendas.\n",
    );
    c.wait_text(&one, "turn-exit:0");
    let again = "> **Para você:** Publicar relatório mensal das vendas agora.\n";
    text_from_inside(&d, &mut c, &two, &two, again);
    c.wait_text(&two, "turn-exit:0");
    let group = c.pending_of(&one);
    assert_eq!(group[0].repeats.len(), 1, "{group:?}");
    assert_eq!(group[0].profile, Some(AskedIn::Default));
    let first = group[0].id.clone();
    assert_eq!(c.pending_of(&two)[0].id, first);
    // A request the window saw keeps its row's profile too. The turns were all of the made-up
    // conversation, whose reports are no news since (`turned`): this one is another's.
    let window = Request::PendingSeen {
        seen: Seen {
            conversation: Some("c-vista".into()),
            ..seen(&two, "Ler a outra.")
        },
        nonce: String::new(),
    };
    assert_eq!(reply_error(&c.request(window)), None);
    let seen = c.pending_of(&two);
    let seen = seen.iter().find(|i| i.title == "Ler a outra.").unwrap();
    assert_eq!(seen.profile, Some(AskedIn::Default));
    // The table gives the second row's folder to a profile of its own: nothing moves there.
    fs::write(
        d.dir.path().join(".config/perfis/raizes.tsv"),
        format!("outro-perfil\t{}\npadrao\tworkspace\n", moved.display()),
    )
    .unwrap();
    let mine = c.pending_of(&one);
    assert_eq!(mine.len(), 1);
    assert_eq!(
        (mine[0].id.as_str(), mine[0].repeats.len()),
        (first.as_str(), 1)
    );
    let (here, elsewhere) = c.pending_view_of(&two);
    assert!(
        here.is_empty() && elsewhere.is_empty(),
        "{here:?} {elsewhere:?}"
    );
    // The rail counts what each list shows.
    let rail = TestClient::current(&d.socket());
    let count = |key: &str| rail.iter().find(|s| s.key == key).unwrap().pending;
    assert_eq!((count(&one), count(&two)), (1, 0));
}

#[test]
fn a_request_of_the_default_stays_when_the_table_names_the_default_otherwise() {
    // The default is the default whatever its id (review of #219: a request asked with no table
    // kept the built-in id, and the first table, with another default, hid it).
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (one, _) = c.start_session("teste-um", &d.work_str());
    turn_from_inside(&d, &mut c, &one, &one);
    c.wait_text(&one, "turn-exit:0");
    let asked = c.pending_of(&one);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].profile, Some(AskedIn::Default));
    let dir = d.dir.path().join(".config/perfis");
    fs::create_dir_all(&dir).unwrap();
    // The first table, then the default renamed.
    for table in ["padrao\tcasa\n", "padrao\tlar\n"] {
        fs::write(dir.join("raizes.tsv"), table).unwrap();
        let items = c.pending_of(&one);
        assert_eq!(items.len(), 1, "{table}");
        assert_eq!(items[0].id, asked[0].id);
        let rail = TestClient::current(&d.socket());
        assert_eq!(rail.iter().find(|s| s.key == one).unwrap().pending, 1);
    }
}

#[test]
fn a_profile_that_becomes_the_default_keeps_its_requests() {
    // Review of #219 at e0cb690: the table made the profile a request was asked in the default,
    // and the request left every list and every count. A stored profile reads against the
    // default of now, as the duck-os's `profiles.same`.
    let d = TestDaemon::start(Opts {
        table: Some("outro\t{root}/outro\ncasa\t{root}/casa\npadrao\tcasa\n".into()),
        ..Opts::default()
    });
    let root = d.dir.path();
    for folder in ["outro", "casa"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    let mut c = d.client();
    let (one, _) = c.start_session("teste-um", &root.join("outro").display().to_string());
    turn_from_inside(&d, &mut c, &one, &one);
    c.wait_text(&one, "turn-exit:0");
    let asked = c.pending_of(&one);
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].profile, Some(AskedIn::Named("outro".into())));
    let tsv = root.join(".config/perfis/raizes.tsv");
    for default in ["outro", "casa"] {
        let table = format!(
            "outro\t{0}/outro\ncasa\t{0}/casa\npadrao\t{default}\n",
            root.display()
        );
        fs::write(&tsv, table).unwrap();
        let items = c.pending_of(&one);
        assert_eq!(items.len(), 1, "{default}");
        assert_eq!(items[0].id, asked[0].id);
        let rail = TestClient::current(&d.socket());
        assert_eq!(
            rail.iter().find(|s| s.key == one).unwrap().pending,
            1,
            "{default}"
        );
    }
    // With outro the default again, its row asks the same: it joins the one kept as outro.
    let table = format!(
        "outro\t{0}/outro\ncasa\t{0}/casa\npadrao\toutro\n",
        root.display()
    );
    fs::write(&tsv, table).unwrap();
    text_from_inside(&d, &mut c, &one, &one, &format!("Outra vez.\n\n{TURN}"));
    c.wait_text(&one, "turn-exit:0");
    let items = c.pending_of(&one);
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].id, asked[0].id);
}

#[test]
fn a_request_joins_only_one_of_the_profile_it_is_asked_in_now() {
    // Review of #219 at 70aa5c5: a row the table moved to another profile asked the same again,
    // and it joined the request kept in the profile of before, leaving its own list empty.
    let d = TestDaemon::start(Opts {
        table: Some("outro\t{root}/a\ncasa\t{root}/casa\npadrao\tcasa\n".into()),
        ..Opts::default()
    });
    let root = d.dir.path();
    for folder in ["a", "casa"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    let mut c = d.client();
    let (one, _) = c.start_session("teste-um", &root.join("a").display().to_string());
    let (two, _) = c.start_session("teste-dois", &root.join("casa").display().to_string());
    let asked = "> **Para você:** Trocar a chave da horta.\n";
    text_from_inside(&d, &mut c, &one, &one, asked);
    c.wait_text(&one, "turn-exit:0");
    let first = c.pending_of(&one);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].profile, Some(AskedIn::Named("outro".into())));
    // The table moves the row's folder to casa.
    let table = format!(
        "outro\t{0}/outro\ncasa\t{0}/a\ncasa\t{0}/casa\npadrao\tcasa\n",
        root.display()
    );
    fs::write(root.join(".config/perfis/raizes.tsv"), table).unwrap();
    // (h) It asks the same again: its own request in casa, listed and counted.
    let again = format!("Outra vez.\n\n{asked}");
    text_from_inside(&d, &mut c, &one, &one, &again);
    c.wait_text(&one, "turn-exit:0");
    let mine = c.pending_of(&one);
    assert_eq!(mine.len(), 1, "{mine:?}");
    assert_ne!(mine[0].id, first[0].id);
    assert_eq!(mine[0].profile, Some(AskedIn::Default));
    // (g) Another row of casa asks something alike: it joins casa's.
    let alike = "> **Para você:** Trocar a chave da horta agora.\n";
    text_from_inside(&d, &mut c, &two, &two, alike);
    c.wait_text(&two, "turn-exit:0");
    let theirs = c.pending_of(&two);
    assert_eq!(theirs.len(), 1, "{theirs:?}");
    assert_eq!(theirs[0].id, mine[0].id);
    let rail = TestClient::current(&d.socket());
    assert_eq!(rail.iter().find(|s| s.key == one).unwrap().pending, 1);
    assert_eq!(rail.iter().find(|s| s.key == two).unwrap().pending, 1);
}

#[test]
fn a_crossed_line_checked_leaves_its_group_and_its_first_s_row_hears_it() {
    // A group kept before a request stored its profile, whose rows the table puts in two
    // profiles (`crossed`): an agent's check of the crossed line checks it alone, and the first's
    // row hears that it left (review of #219: the rows to tell are read before the check).
    let mut d = TestDaemon::start(Opts {
        table: Some("outro-perfil\t{root}/movida\npadrao\tworkspace\n".into()),
        ..Opts::default()
    });
    let moved = d.dir.path().join("movida");
    fs::create_dir_all(&moved).unwrap();
    let mut c = d.client();
    let one = c.create("teste-um", &d.work_str());
    let two = c.create("teste-dois", &moved.display().to_string());
    drop(c);
    let old = format!(
        r#"{{"items":[{{"id":"aaaaaaaaaaaaaaaa","key":"{one}","kind":"task","title":"Publicar o relatório","state":"open","seen_at":100,"repeats":[{{"id":"bbbbbbbbbbbbbbbb","arrival":"bbbbbbbbbbbbbbbb","key":"{two}","title":"Publicar o relatório agora","seen_at":110,"by":"words"}}]}}]}}"#
    );
    d.restart_with(|home| {
        let file = home.join("pending.json");
        fs::write(&file, &old).unwrap();
        fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    });
    let mut c = d.client();
    let crossed = c.pending_of(&two);
    assert_eq!(crossed.len(), 1, "{crossed:?}");
    assert_eq!(crossed[0].id, "bbbbbbbbbbbbbbbb");
    let mut w = d.client();
    let check = Request::PendingCheck {
        item: "bbbbbbbbbbbbbbbb".into(),
        note: "vi feito".into(),
        by: None,
    };
    assert_eq!(reply_error(&c.request(check)), None);
    w.next_matching(
        |m| matches!(m, Message::Pending { key, items, .. } if *key == one && items.iter().any(|i| i.id == "aaaaaaaaaaaaaaaa" && i.repeats.is_empty())),
        support::TIMEOUT,
    );
    let own = c.pending_of(&two);
    assert_eq!(own[0].note.as_deref(), Some("vi feito"));
}

#[test]
fn a_change_to_a_group_reaches_every_row_that_lists_it() {
    // Tirar, desfazer and a check tell the row that repeated the request too, which lists it
    // (review of #219): the window hears it without asking.
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (one, _) = c.start_session("teste-um", &d.work_str());
    let (two, _) = c.start_session("teste-dois", &d.work_str());
    let asked = "> **Para você:** Publicar o relatório mensal de vendas.\n";
    text_from_inside(&d, &mut c, &one, &one, asked);
    c.wait_text(&one, "turn-exit:0");
    let again = "> **Para você:** Publicar relatório mensal das vendas agora.\n";
    text_from_inside(&d, &mut c, &two, &two, again);
    c.wait_text(&two, "turn-exit:0");
    let first = c.pending_of(&one)[0].id.clone();
    // Each change is heard by a window that connects right before it: a client keeps what it
    // skipped, and an earlier list of the row would answer for a change that never told it.
    let mut w = d.client();
    let off = Request::PendingRemove {
        item: first.clone(),
        nonce: String::new(),
    };
    assert_eq!(reply_error(&c.request(off)), None);
    w.next_matching(
        |m| matches!(m, Message::Pending { key, items, .. } if *key == two && items.is_empty()),
        support::TIMEOUT,
    );
    let mut w = d.client();
    let back = Request::PendingRestore {
        item: first.clone(),
        nonce: String::new(),
    };
    assert_eq!(reply_error(&c.request(back)), None);
    w.next_matching(
        |m| matches!(m, Message::Pending { key, items, .. } if *key == two && items.iter().any(|i| i.id == first)),
        support::TIMEOUT,
    );
    let mut w = d.client();
    let check = Request::PendingCheck {
        item: first.clone(),
        note: "vi feito".into(),
        by: None,
    };
    assert_eq!(reply_error(&c.request(check)), None);
    w.next_matching(
        |m| matches!(m, Message::Pending { key, items, .. } if *key == two && items.iter().any(|i| i.id == first && i.note.is_some())),
        support::TIMEOUT,
    );
}

#[test]
fn only_the_window_parts_a_repeat_and_it_comes_back_as_its_own() {
    let mut d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (one, _) = c.start_session("teste-um", &d.work_str());
    let (two, _) = c.start_session("teste-dois", &d.work_str());
    let asked = "> **Para você:** Publicar o relatório mensal de vendas.\n";
    text_from_inside(&d, &mut c, &one, &one, asked);
    c.wait_text(&one, "turn-exit:0");
    let again = "> **Para você:** Publicar relatório mensal das vendas agora.\n";
    text_from_inside(&d, &mut c, &two, &two, again);
    c.wait_text(&two, "turn-exit:0");
    let first = c.pending_of(&one)[0].id.clone();
    let repeat = c.pending_of(&one)[0].repeats[0].id.clone();
    let mut s = Stranger::connect(&d.socket());
    s.send(
        2,
        Request::PendingSeparate {
            item: repeat.clone(),
            nonce: String::new(),
        },
    );
    assert_eq!(reply_error(&s.reply(2)).as_deref(), Some(NOT_THE_WINDOW));
    assert_eq!(c.pending_of(&one)[0].repeats.len(), 1);
    let parted = Request::PendingSeparate {
        item: repeat.clone(),
        nonce: String::new(),
    };
    assert_eq!(reply_error(&c.request(parted.clone())), None);
    // The window hears both rows, without asking: the first's, with nothing under it, and the
    // one parted, its own in its row's.
    c.next_matching(
        |m| matches!(m, Message::Pending { key, items, .. } if *key == one && items.iter().any(|i| i.id == first && i.repeats.is_empty())),
        support::TIMEOUT,
    );
    c.next_matching(
        |m| matches!(m, Message::Pending { key, items, .. } if *key == two && items.iter().any(|i| i.id == repeat)),
        support::TIMEOUT,
    );
    assert!(c.pending_of(&one)[0].repeats.is_empty());
    let own = c.pending_of(&two);
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].id, repeat);
    assert_eq!(
        reply_error(&c.request(parted)).as_deref(),
        Some(NOT_A_REPEAT)
    );
    // It stays parted after a restart.
    drop(c);
    drop(s);
    d.restart();
    let mut c = d.client();
    assert!(c.pending_of(&one)[0].repeats.is_empty());
    assert_eq!(c.pending_of(&two)[0].id, repeat);
}

#[test]
fn a_turn_from_outside_the_session_is_refused() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let reply = c.request(turn(&key, TURN));
    assert_eq!(reply_error(&reply).as_deref(), Some(NOT_THE_SESSION));
    assert!(c.pending_of(&key).is_empty());
}

#[test]
fn a_turn_from_inside_the_session_brings_its_requests() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    turn_from_inside(&d, &mut c, &key, &key);
    c.wait_text(&key, "turn-exit:0");
    let items = c.pending_of(&key);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Rodar o roteiro inventado");
    assert_eq!(items[0].commands, ["make -C ~/lugar/inventado restart"]);
    c.next_sessions(|s| s.iter().any(|v| v.key == key && v.pending == 1));
}

#[test]
fn a_decision_reaches_the_window_worded_for_his_answer_and_the_file_never_keeps_it() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let text = "> **Decisão sua:** Trocar agora ou depois?\n> Recomendo depois.\n\n> **Para você:** Rodar o roteiro inventado.\n";
    text_from_inside(&d, &mut c, &key, &key, text);
    c.wait_text(&key, "turn-exit:0");
    let items = c.pending_of(&key);
    assert_eq!(items.len(), 2);
    let answer = items[0]
        .answer
        .as_ref()
        .expect("a decision is worded for his answer");
    assert_eq!(
        answer.head,
        "Sobre a decisão: Trocar agora ou depois?\nVocê recomendou: Recomendo depois.\nMinha resposta: "
    );
    assert_eq!(items[1].answer, None, "a task has none");
    let file = fs::read_to_string(home(&d).join("pending.json")).unwrap();
    assert!(!file.contains("\"answer\""), "{file}");
    assert!(
        file.contains("\"recommendation\": \"Recomendo depois.\""),
        "{file}"
    );
}

#[test]
fn a_turn_whose_pendencias_are_the_duck_os_keeps_no_request() {
    // His account's Pendências are the duck-os' (the plugin's `pendencias`): the turn still feeds
    // the answers, and no request enters here, by the turn or by the window's report.
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let file = home(&d).join("turno.md");
    fs::write(&file, TURN).unwrap();
    let line = |source: &str| {
        format!(
            "turn {} {} {key} c-inventada {} {source}\r",
            env!("CARGO_BIN_EXE_argosd"),
            home(&d).display(),
            file.display()
        )
    };
    c.input(&key, &line("duck-os"));
    c.wait_text(&key, "turn-exit:0");
    assert!(c.pending_of(&key).is_empty());
    assert_eq!(answers_of(&mut c, &key).len(), 1);
    let reply = report(&mut c, &key, "Rodar o roteiro inventado.");
    assert_eq!(reply_error(&reply), None);
    assert!(c.pending_of(&key).is_empty());
    // A source it does not know is a usage error, and nothing is sent.
    c.input(&key, &line("outra"));
    c.wait_text(&key, "turn-exit:2");
    assert_eq!(answers_of(&mut c, &key).len(), 1);
}

#[test]
fn a_turn_for_another_row_is_refused() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (a, _) = c.start_session("teste-um", &d.work_str());
    let (b, _) = c.start_session("teste-dois", &d.work_str());
    turn_from_inside(&d, &mut c, &a, &b);
    c.wait_text(&a, "turn-exit:1");
    assert!(c.pending_of(&b).is_empty());
}

#[test]
fn a_turn_for_a_closed_row_is_refused() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    c.input(&key, "/exit\r");
    c.next_sessions(|s| s.iter().any(|v| v.key == key && !v.open));
    let reply = c.request(turn(&key, TURN));
    assert_eq!(reply_error(&reply).as_deref(), Some(NOT_THE_SESSION));
    assert!(c.pending_of(&key).is_empty());
}

#[test]
fn a_turn_too_long_is_refused() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let reply = c.request(turn(&key, &"x".repeat(TURN_MAX + 1)));
    assert_eq!(reply_error(&reply).as_deref(), Some(TURN_TOO_LONG));
}

fn turn_part(key: &str, text: &str) -> Request {
    Request::TurnPart {
        key: key.into(),
        conversation: "c-inventada".into(),
        text: text.into(),
        elsewhere: false,
    }
}

#[test]
fn a_part_from_outside_the_session_is_refused() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let reply = c.request(turn_part(&key, TURN));
    assert_eq!(reply_error(&reply).as_deref(), Some(NOT_THE_SESSION));
    assert!(c.pending_of(&key).is_empty());
}

#[test]
fn a_part_too_long_is_refused() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let reply = c.request(turn_part(&key, &"x".repeat(TURN_MAX + 1)));
    assert_eq!(reply_error(&reply).as_deref(), Some(TURN_TOO_LONG));
}

#[test]
fn turn_without_a_session_says_so() {
    let d = TestDaemon::start(Opts::default());
    let (code, out) = support::cli(&home(&d), &["turn", "--conversation", "c-inventada"]);
    assert_eq!(code, Some(1));
    assert!(
        out.contains("argosd turn roda dentro de uma sessão do Argos (falta ARGOS_SESSION)."),
        "{out}"
    );
}

/// The answers `argosd` keeps for `key`, by the `turns` request.
fn answers_of(c: &mut TestClient, key: &str) -> Vec<argos_core::proto::Answer> {
    let reply = c.request(Request::Turns { key: key.into() });
    assert_eq!(reply_error(&reply), None);
    match c.next_matching(
        |m| matches!(m, Message::Turns { key: k, .. } if k == key),
        Duration::from_secs(10),
    ) {
        Message::Turns { answers, .. } => answers,
        _ => unreachable!(),
    }
}

#[test]
fn the_last_answers_are_kept_newest_last_ten_at_most() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    for n in 1..=12 {
        text_from_inside(&d, &mut c, &key, &key, &format!("Resposta {n}."));
        c.wait_text(&key, "turn-exit:0");
    }
    let answers = answers_of(&mut c, &key);
    let texts: Vec<_> = answers.iter().map(|a| a.text.as_str()).collect();
    let wanted: Vec<String> = (3..=12).map(|n| format!("Resposta {n}.")).collect();
    assert_eq!(texts, wanted);
    assert!(answers.iter().all(|a| a.conversation == "c-inventada"));
}

#[test]
fn a_long_answer_is_cut_on_a_character() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    text_from_inside(&d, &mut c, &key, &key, &"é".repeat(20_000));
    c.wait_text(&key, "turn-exit:0");
    let answers = answers_of(&mut c, &key);
    assert_eq!(answers.len(), 1);
    let kept = answers[0].text.len();
    assert!(kept <= 32 * 1024 && kept > 32 * 1024 - 4, "{kept}");
}

#[test]
fn a_refused_turn_keeps_nothing() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let reply = c.request(turn(&key, TURN));
    assert_eq!(reply_error(&reply).as_deref(), Some(NOT_THE_SESSION));
    assert!(answers_of(&mut c, &key).is_empty());
}

#[test]
fn a_row_off_the_rail_has_no_answers() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    turn_from_inside(&d, &mut c, &key, &key);
    c.wait_text(&key, "turn-exit:0");
    assert_eq!(answers_of(&mut c, &key).len(), 1);
    let ended = c.request(Request::End {
        key: key.clone(),
        force: true,
    });
    assert_eq!(reply_error(&ended), None);
    c.next_sessions(|s| s.iter().any(|v| v.key == key && !v.open));
    let dismissed = c.request(Request::Dismiss {
        key: key.clone(),
        force: true,
    });
    assert_eq!(reply_error(&dismissed), None);
    assert!(answers_of(&mut c, &key).is_empty());
}

#[test]
fn the_panorama_reads_the_whole_profile_from_the_one_row_still_open() {
    // The Panorama asks by one row of the profile (the central): the requests of the rows that
    // closed and of one that left the rail come with that row's, every one of the profile.
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let open = c.create("teste-um", &d.work_str());
    let closed = c.create("teste-dois", &d.work_str());
    let gone = c.create("teste-tres", &d.work_str());
    for (key, title) in [
        (&open, "Rodar o roteiro."),
        (&closed, "Ler a outra."),
        (&gone, "Trocar a chave."),
    ] {
        assert_eq!(reply_error(&report(&mut c, key, title)), None);
    }
    for key in [&closed, &gone] {
        let ended = c.request(Request::End {
            key: key.clone(),
            force: true,
        });
        assert_eq!(reply_error(&ended), None);
    }
    for key in [&closed, &gone] {
        c.next_sessions(|s| s.iter().any(|v| &v.key == key && !v.open));
    }
    let dismissed = c.request(Request::Dismiss {
        key: gone.clone(),
        force: true,
    });
    assert_eq!(reply_error(&dismissed), None);
    let mut titles: Vec<String> = argosd::cli::profile_pending(&home(&d), &open)
        .unwrap()
        .into_iter()
        .map(|i| i.title)
        .collect();
    titles.sort();
    assert_eq!(
        titles,
        ["Ler a outra.", "Rodar o roteiro.", "Trocar a chave."]
    );
}
