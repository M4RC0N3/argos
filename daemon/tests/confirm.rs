//! His ok in the Argos window for a company action a session asks through the MCP: the central
//! asks, the window that listens shows the dialog, only the window answers, and the call hears what
//! happened.

mod support;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use argos_core::proto::{self, ClientLine, Message, PROTOCOL_VERSION, Request};
use serde_json::json;
use support::{McpCall, Opts, TestClient, TestDaemon, reply_error};

const PROFILE: &str = "perfil-teste";

/// An invented company: `loja`, whose chief opens in the test sessions' folder.
const COMPANY: &str = r#"{
  "perfil-teste": {
    "setores": [
      {"id": "loja", "rotulo": "A loja", "pastas": ["{root}/work"],
       "postos": [{"nome": "loja-chefe", "cargo": "chefe"}, {"nome": "loja-codigo", "cargo": "codigo"}]},
      {"id": "base", "pastas": ["{root}/work"],
       "postos": [{"nome": "base-chefe", "cargo": "chefe"}]}
    ],
    "servicos": [{"nome": "revisao-teste"}]
  }
}"#;

/// The session's reason: it reaches the dialog, and never the log.
const REASON: &str = "A fornada inventada travou e o setor está desligado.";

fn daemon_with(secs: Option<u64>) -> TestDaemon {
    TestDaemon::start(Opts {
        central: true,
        table: Some(format!("{PROFILE}\t{{root}}/work\npadrao\t{PROFILE}\n")),
        company_json: Some(COMPANY.into()),
        confirm_secs: secs,
        ..Opts::default()
    })
}

/// The window, listening for confirmations, and the central's key, attached.
fn window_and_central(d: &TestDaemon) -> (TestClient, String) {
    let mut c = d.client();
    let sessions = c.next_sessions(|s| s.iter().any(|v| v.central && v.open));
    let central = sessions.iter().find(|v| v.central).unwrap().key.clone();
    c.attach(&central, 80, 24);
    (c, central)
}

fn listen(c: &mut TestClient) {
    let reply = c.request(Request::ConfirmListen {
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
}

fn power_on(d: &TestDaemon, c: &mut TestClient, key: &str, sector: &str) -> McpCall {
    support::mcp_inside(
        d,
        c,
        key,
        "argos_company_power",
        json!({"sector": sector, "on": true, "reason": REASON}),
        None,
    )
}

/// The next confirmation the window shows: its number and the message.
fn shown(c: &mut TestClient) -> (u64, Message) {
    let m = c.next_matching(
        |m| matches!(m, Message::Confirm { .. }),
        Duration::from_secs(10),
    );
    match &m {
        Message::Confirm { ask, .. } => (*ask, m.clone()),
        _ => unreachable!(),
    }
}

fn answer(c: &mut TestClient, ask: u64, yes: bool) -> Option<String> {
    reply_error(&c.request(Request::ConfirmAnswer {
        ask,
        yes,
        nonce: String::new(),
    }))
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn powered(d: &TestDaemon) -> String {
    std::fs::read_to_string(d.paths.home.join("empresa.json")).unwrap_or_default()
}

fn result(call: &McpCall) -> (String, bool) {
    support::mcp_result(call, Duration::from_secs(15))
}

#[test]
fn his_yes_in_the_window_turns_the_sector_on_and_opens_its_chief() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let asked_at = unix_now();
    let call = power_on(&d, &mut c, &central, "loja");
    let (ask, m) = shown(&mut c);
    let Message::Confirm { until, .. } = m else {
        unreachable!()
    };
    assert!(
        (asked_at + 120..=unix_now() + 120).contains(&until),
        "{until}"
    );
    assert_eq!(
        m,
        Message::Confirm {
            ask,
            profile: PROFILE.into(),
            title: "Ligar o setor A loja?".into(),
            what: "O chefe loja-chefe abre em ~/work e começa a trabalhar.".into(),
            verb: "Ligar".into(),
            by: "central".into(),
            reason: REASON.into(),
            secs: 120,
            until,
            action: "power".into(),
            code: None,
        }
    );
    // A window that starts listening in the middle hears the same line: the same end, not 120 s
    // more (review of #136).
    let mut late = d.client();
    listen(&mut late);
    assert_eq!(shown(&mut late).1, m);
    assert!(!powered(&d).contains("loja"), "nothing before his yes");
    assert_eq!(answer(&mut c, ask, true), None);
    c.next_matching(
        |m| matches!(m, Message::ConfirmGone { ask: a } if *a == ask),
        Duration::from_secs(10),
    );
    assert_eq!(
        result(&call),
        (
            "Ele aceitou: o setor loja está ligado, e o chefe abre.".to_string(),
            false
        )
    );
    assert!(powered(&d).contains("loja"));
    c.next_sessions(|s| s.iter().any(|v| v.name == "loja-chefe" && v.open));
    // Answered: the same confirmation is gone from his screen.
    assert_eq!(
        answer(&mut c, ask, true).as_deref(),
        Some("Essa confirmação já saiu da tela.")
    );
}

#[test]
fn his_no_changes_nothing() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = power_on(&d, &mut c, &central, "loja");
    let (ask, _) = shown(&mut c);
    assert_eq!(answer(&mut c, ask, false), None);
    assert_eq!(
        result(&call),
        (
            "Ele recusou na janela do Argos. Nada mudou.".to_string(),
            true
        )
    );
    assert!(!powered(&d).contains("loja"));
    assert!(
        !TestClient::current(&d.socket())
            .iter()
            .any(|v| v.name == "loja-chefe")
    );
}

#[test]
fn with_no_answer_in_time_it_expires_and_leaves_his_screen() {
    let d = daemon_with(Some(2));
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = power_on(&d, &mut c, &central, "loja");
    let (ask, _) = shown(&mut c);
    c.next_matching(
        |m| matches!(m, Message::ConfirmGone { ask: a } if *a == ask),
        Duration::from_secs(10),
    );
    assert_eq!(
        result(&call),
        (
            "Ele não respondeu na janela do Argos em 2 s. Nada mudou.".to_string(),
            true
        )
    );
    assert!(!powered(&d).contains("loja"));
}

#[test]
fn a_window_of_before_the_confirmations_hears_nothing_and_the_ask_is_refused() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    let call = power_on(&d, &mut c, &central, "loja");
    assert_eq!(
        result(&call),
        (
            "A janela do Argos aberta é de antes das confirmações e precisa do make install. Nada mudou."
                .to_string(),
            true
        )
    );
}

#[test]
fn with_the_window_closed_the_ask_is_refused_at_once() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    let gate = d.paths.home.join("gate");
    let call = support::mcp_inside(
        &d,
        &mut c,
        &central,
        "argos_company_power",
        json!({"sector": "loja", "on": true, "reason": REASON}),
        Some(&gate),
    );
    support::mcp_pid(&mut c, &central, &call);
    c.close();
    // No window on the socket any more: argosd forgets a closed connection right away.
    assert!(support::comes_true_within(Duration::from_secs(5), || {
        TestClient::connect_quiet(&d.socket());
        true
    }));
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(&gate, "").unwrap();
    assert_eq!(
        result(&call),
        (
            "A janela do Argos está fechada, e esta ação pede o ok dele nela. Nada mudou."
                .to_string(),
            true
        )
    );
    assert!(!powered(&d).contains("loja"));
}

#[test]
fn the_window_that_goes_away_with_the_dialog_on_ends_it_as_closed() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = power_on(&d, &mut c, &central, "loja");
    shown(&mut c);
    c.close();
    assert_eq!(
        result(&call),
        (
            "A janela do Argos está fechada, e esta ação pede o ok dele nela. Nada mudou."
                .to_string(),
            true
        )
    );
    assert!(!powered(&d).contains("loja"));
}

/// `nc` on the socket: a program that is not the window.
fn stranger_answer(sock: &Path, ask: u64, nonce: &str) -> String {
    let lines = [
        proto::encode(&ClientLine {
            id: 1,
            request: Request::Hello {
                version: PROTOCOL_VERSION,
            },
        }),
        proto::encode(&ClientLine {
            id: 2,
            request: Request::ConfirmAnswer {
                ask,
                yes: true,
                nonce: nonce.into(),
            },
        }),
    ]
    .concat();
    let mut child = Command::new("nc")
        .arg("-U")
        .arg(sock)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("nc on the PATH");
    use std::io::{BufRead, BufReader, Write};
    child
        .stdin
        .take()
        .unwrap()
        .write_all(lines.as_bytes())
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut found = String::new();
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        if let Ok(Message::Reply { id: 2, error, .. }) = serde_json::from_str::<Message>(&line) {
            found = error.unwrap_or_default();
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    found
}

#[test]
fn only_the_window_answers_and_a_forged_answer_leaves_the_ask_waiting() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = power_on(&d, &mut c, &central, "loja");
    let (ask, _) = shown(&mut c);
    assert_eq!(
        stranger_answer(&d.socket(), ask, ""),
        "Só a janela do Argos responde a uma confirmação."
    );
    assert_eq!(
        stranger_answer(&d.socket(), ask, c.nonce().unwrap()),
        "Só a janela do Argos responde a uma confirmação."
    );
    // The window with a nonce that is not its connection's.
    assert_eq!(
        reply_error(&c.request_as_is(Request::ConfirmAnswer {
            ask,
            yes: true,
            nonce: "inventado".into(),
        }))
        .as_deref(),
        Some("Só a janela do Argos responde a uma confirmação.")
    );
    assert!(!powered(&d).contains("loja"));
    assert_eq!(answer(&mut c, ask, false), None);
    assert_eq!(
        result(&call).0,
        "Ele recusou na janela do Argos. Nada mudou."
    );
}

#[test]
fn a_second_ask_with_one_on_his_screen_is_refused() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let first = power_on(&d, &mut c, &central, "loja");
    let (ask, _) = shown(&mut c);
    let second = power_on(&d, &mut c, &central, "base");
    assert_eq!(
        result(&second),
        (
            "Outra confirmação está na tela dele. Nada mudou; peça de novo depois.".to_string(),
            true
        )
    );
    assert_eq!(answer(&mut c, ask, false), None);
    assert!(result(&first).1);
}

#[test]
fn a_chief_does_not_turn_a_sector_on_or_off() {
    let d = daemon_with(None);
    let (mut c, _) = window_and_central(&d);
    listen(&mut c);
    let (chief, _) = c.start_session("loja-chefe", &d.work_str());
    let call = power_on(&d, &mut c, &chief, "base");
    assert_eq!(
        result(&call),
        ("Só a central liga e desliga um setor.".to_string(), true)
    );
}

#[test]
fn a_sector_already_as_asked_asks_him_nothing() {
    let d = TestDaemon::start(Opts {
        central: true,
        table: Some(format!("{PROFILE}\t{{root}}/work\npadrao\t{PROFILE}\n")),
        company_json: Some(COMPANY.into()),
        power_json: Some(format!(r#"{{"{PROFILE}": ["base"]}}"#)),
        ..Opts::default()
    });
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = power_on(&d, &mut c, &central, "base");
    assert_eq!(
        result(&call),
        (
            "O setor base já está ligado. Nada mudou.".to_string(),
            false
        )
    );
}

#[test]
fn a_session_that_asks_from_outside_itself_is_refused() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let reply = c.request(Request::CompanyAsk {
        by: central,
        ask: proto::CompanyAction::Power {
            sector: "loja".into(),
            on: true,
        },
        reason: REASON.into(),
    });
    assert_eq!(
        reply_error(&reply).as_deref(),
        Some("Só uma sessão do Argos muda a empresa, e de dentro dela.")
    );
}

/// Waits for the window to hear that the confirmation `ask` left his screen.
fn gone(c: &mut TestClient, ask: u64) {
    c.next_matching(
        |m| matches!(m, Message::ConfirmGone { ask: a } if *a == ask),
        Duration::from_secs(10),
    );
}

#[test]
fn the_ask_leaves_his_screen_when_its_server_goes_away_and_a_late_click_does_nothing() {
    // Claude Code gave up on the call, or the session ended: the server's connection closes,
    // and no click of his may then turn on a sector the asking agent believes was not.
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = power_on(&d, &mut c, &central, "loja");
    let shell = support::mcp_pid(&mut c, &central, &call);
    let (ask, _) = shown(&mut c);
    let killed = Command::new("pkill")
        .args(["-KILL", "-P", &shell.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    gone(&mut c, ask);
    assert_eq!(
        answer(&mut c, ask, true).as_deref(),
        Some("Essa confirmação já saiu da tela.")
    );
    assert!(!powered(&d).contains("loja"));
}

/// A fifo the test writes the server's standard input to, opened once the server reads it.
fn fifo(d: &TestDaemon, name: &str) -> std::path::PathBuf {
    let path = d.paths.home.join(name);
    assert!(
        Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    path
}

#[test]
fn a_call_claude_code_cancels_takes_the_ask_off_his_screen_and_gets_no_answer() {
    use std::io::Write;
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let input = fifo(&d, "entrada");
    let call = support::mcp_inside_fed(&d, &mut c, &central, &input);
    let mut feed = std::fs::OpenOptions::new()
        .write(true)
        .open(&input)
        .unwrap();
    let line = support::tool_call(
        "argos_company_power",
        json!({"sector": "loja", "on": true, "reason": REASON}),
    );
    writeln!(feed, "{line}").unwrap();
    let (ask, _) = shown(&mut c);
    writeln!(
        feed,
        r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":1,"reason":"Esc"}}}}"#
    )
    .unwrap();
    gone(&mut c, ask);
    assert_eq!(
        answer(&mut c, ask, true).as_deref(),
        Some("Essa confirmação já saiu da tela.")
    );
    // The server ends with its standard input; the cancelled call never got an answer. (Its
    // shell stays a zombie of the fake, which never waits for it, so the wait is on the output.)
    drop(feed);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(std::fs::read_to_string(&call.out).unwrap().trim(), "");
    assert!(!powered(&d).contains("loja"));
}

#[test]
fn a_claude_code_that_goes_away_mid_call_takes_the_ask_off_his_screen() {
    use std::io::Write;
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let input = fifo(&d, "entrada");
    let call = support::mcp_inside_fed(&d, &mut c, &central, &input);
    let mut feed = std::fs::OpenOptions::new()
        .write(true)
        .open(&input)
        .unwrap();
    let line = support::tool_call(
        "argos_company_power",
        json!({"sector": "loja", "on": true, "reason": REASON}),
    );
    writeln!(feed, "{line}").unwrap();
    let (ask, _) = shown(&mut c);
    drop(feed);
    gone(&mut c, ask);
    let _ = call;
    assert_eq!(
        answer(&mut c, ask, true).as_deref(),
        Some("Essa confirmação já saiu da tela.")
    );
    assert!(!powered(&d).contains("loja"));
}

#[test]
fn a_cancel_of_another_call_leaves_the_waiting_one_on_his_screen() {
    use std::io::Write;
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let input = fifo(&d, "entrada");
    let call = support::mcp_inside_fed(&d, &mut c, &central, &input);
    let mut feed = std::fs::OpenOptions::new()
        .write(true)
        .open(&input)
        .unwrap();
    let line = support::tool_call(
        "argos_company_power",
        json!({"sector": "loja", "on": true, "reason": REASON}),
    );
    writeln!(feed, "{line}").unwrap();
    let (ask, _) = shown(&mut c);
    // Claude Code gives up on some other call, of id 2: this one, of id 1, still waits for him.
    writeln!(
        feed,
        r#"{{"jsonrpc":"2.0","method":"notifications/cancelled","params":{{"requestId":2,"reason":"Esc"}}}}"#
    )
    .unwrap();
    // Longer than the server's 200 ms between looks at what was given up.
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(answer(&mut c, ask, true), None, "still on his screen");
    gone(&mut c, ask);
    assert_eq!(
        result(&call),
        (
            "Ele aceitou: o setor loja está ligado, e o chefe abre.".to_string(),
            false
        )
    );
    assert!(powered(&d).contains("loja"));
    drop(feed);
}

#[test]
fn the_sessions_other_calls_answer_while_one_waits_for_him() {
    // Claude Code may call tools side by side: the company map, asked while the power call waits
    // for his ok, answers at once instead of waiting up to the whole time behind it.
    use std::io::Write;
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let input = fifo(&d, "entrada");
    let call = support::mcp_inside_fed(&d, &mut c, &central, &input);
    let mut feed = std::fs::OpenOptions::new()
        .write(true)
        .open(&input)
        .unwrap();
    let power = support::tool_call(
        "argos_company_power",
        json!({"sector": "loja", "on": true, "reason": REASON}),
    );
    writeln!(feed, "{power}").unwrap();
    let (ask, _) = shown(&mut c);
    writeln!(
        feed,
        "{}",
        support::tool_call_id(2, "argos_company", json!({}))
    )
    .unwrap();
    let ((map, is_error), at) = support::mcp_answer(&call, 2, Duration::from_secs(15));
    assert!(!is_error, "{map}");
    assert!(map.contains("loja-chefe"), "{map}");
    assert_eq!(at, 0, "the map answers before the power call");
    // A second ask from the same session, with his screen taken, hears the sentence at once.
    writeln!(
        feed,
        "{}",
        support::tool_call_id(
            3,
            "argos_company_power",
            json!({"sector": "base", "on": true, "reason": REASON}),
        )
    )
    .unwrap();
    let (busy, _) = support::mcp_answer(&call, 3, Duration::from_secs(15));
    assert_eq!(
        busy,
        (
            "Outra confirmação está na tela dele. Nada mudou; peça de novo depois.".to_string(),
            true
        )
    );
    assert_eq!(answer(&mut c, ask, true), None);
    let ((on, _), _) = support::mcp_answer(&call, 1, Duration::from_secs(15));
    assert_eq!(on, "Ele aceitou: o setor loja está ligado, e o chefe abre.");
    assert!(!powered(&d).contains("base"));
    drop(feed);
}

fn hire(d: &TestDaemon, c: &mut TestClient, key: &str, post: &str) -> McpCall {
    support::mcp_inside(
        d,
        c,
        key,
        "argos_company_hire",
        json!({"post": post, "reason": REASON}),
        None,
    )
}

fn rows_named(d: &TestDaemon, name: &str) -> usize {
    TestClient::current(&d.socket())
        .iter()
        .filter(|v| v.name == name)
        .count()
}

#[test]
fn his_yes_hires_a_vacant_post_and_its_occupant_opens_in_the_sectors_folder() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = hire(&d, &mut c, &central, "loja-codigo");
    let (ask, m) = shown(&mut c);
    let Message::Confirm {
        title,
        what,
        verb,
        action,
        by,
        ..
    } = m
    else {
        unreachable!()
    };
    assert_eq!(
        (
            title.as_str(),
            what.as_str(),
            verb.as_str(),
            action.as_str(),
            by.as_str()
        ),
        (
            "Contratar o posto loja-codigo (codigo)?",
            "A sessão loja-codigo abre em ~/work.",
            "Contratar",
            "hire",
            "central"
        )
    );
    assert_eq!(rows_named(&d, "loja-codigo"), 0, "nothing before his yes");
    assert_eq!(answer(&mut c, ask, true), None);
    assert_eq!(
        result(&call),
        (
            "Ele aceitou: a sessão loja-codigo abre em ~/work, ocupante do posto loja-codigo."
                .to_string(),
            false
        )
    );
    let rail = c.next_sessions(|s| s.iter().any(|v| v.name == "loja-codigo" && v.open));
    let row = rail.iter().find(|v| v.name == "loja-codigo").unwrap();
    assert_eq!(row.cwd, d.work_str());
}

#[test]
fn his_no_hires_nothing() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = hire(&d, &mut c, &central, "loja-codigo");
    let (ask, _) = shown(&mut c);
    assert_eq!(answer(&mut c, ask, false), None);
    assert_eq!(
        result(&call),
        (
            "Ele recusou na janela do Argos. Nada mudou.".to_string(),
            true
        )
    );
    assert_eq!(rows_named(&d, "loja-codigo"), 0);
}

#[test]
fn a_post_he_hired_from_the_window_meanwhile_is_not_hired_twice() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let call = hire(&d, &mut c, &central, "loja-codigo");
    let (ask, _) = shown(&mut c);
    c.create("loja-codigo", &d.work_str());
    assert_eq!(answer(&mut c, ask, true), None);
    assert_eq!(
        result(&call),
        (
            "O posto loja-codigo já tem ocupante: a sessão loja-codigo.".to_string(),
            true
        )
    );
    assert_eq!(rows_named(&d, "loja-codigo"), 1);
}

#[test]
fn only_the_central_hires_and_only_a_vacant_post_of_a_sector() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    for (post, heard) in [
        (
            "loja-chefe",
            "O chefe de um setor abre pelo Ligar do setor (argos_company_power).",
        ),
        (
            "revisao-teste",
            "Um serviço não tem pasta na empresa; ele abre pela janela do Argos.",
        ),
        (
            "pomar-codigo",
            "Esse posto não existe na empresa deste perfil.",
        ),
    ] {
        let call = hire(&d, &mut c, &central, post);
        assert_eq!(result(&call), (heard.to_string(), true), "{post}");
    }
    let (chief, _) = c.start_session("loja-chefe", &d.work_str());
    let call = hire(&d, &mut c, &chief, "loja-codigo");
    assert_eq!(
        result(&call),
        (
            "Só a central contrata um posto; peça a ela.".to_string(),
            true
        )
    );
    assert_eq!(rows_named(&d, "loja-codigo"), 0);
}

/// The post `post` occupied, then closed by its own `/exit`, as a restart leaves it: its key.
/// With `written`, its account wrote the conversation down (`<id>.jsonl`); without, the account
/// has a `projects` folder that does not hold it: closed before its first message.
fn closed_occupant(d: &TestDaemon, c: &mut TestClient, post: &str, written: bool) -> String {
    let (key, _) = c.start_session(post, &d.work_str());
    c.input(&key, "/exit\r");
    let rail = c.next_sessions(|s| s.iter().any(|v| v.key == key && !v.open));
    let id = rail
        .iter()
        .find(|v| v.key == key)
        .and_then(|v| v.claude_session_id.clone())
        .expect("a session has its id from birth");
    let project = d.paths.user_home.join(".claude/projects/-loja");
    std::fs::create_dir_all(&project).unwrap();
    if written {
        std::fs::write(project.join(format!("{id}.jsonl")), "{}\n").unwrap();
    }
    key
}

/// Waits until the fake Claude Code named `name` runs again with arguments `ok` likes.
fn argv_until(d: &TestDaemon, name: &str, ok: impl Fn(&[String]) -> bool) -> Vec<String> {
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !ok(&d.argv(name)) && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    d.argv(name)
}

#[test]
fn his_yes_reopens_a_closed_post_with_its_conversation_in_the_same_row() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let key = closed_occupant(&d, &mut c, "loja-codigo", true);
    let call = hire(&d, &mut c, &central, "loja-codigo");
    let (ask, m) = shown(&mut c);
    let Message::Confirm {
        title,
        what,
        verb,
        action,
        ..
    } = m
    else {
        unreachable!()
    };
    assert_eq!(
        (
            title.as_str(),
            what.as_str(),
            verb.as_str(),
            action.as_str()
        ),
        (
            "Reabrir o posto loja-codigo (codigo)?",
            "A sessão loja-codigo volta em ~/work, com a mesma conversa.",
            "Reabrir",
            "hire"
        )
    );
    assert_eq!(answer(&mut c, ask, true), None);
    assert_eq!(
        result(&call),
        (
            "Ele aceitou: a sessão loja-codigo volta em ~/work, com a mesma conversa, ocupante do posto loja-codigo."
                .to_string(),
            false
        )
    );
    c.next_sessions(|s| s.iter().any(|v| v.key == key && v.open));
    assert_eq!(
        rows_named(&d, "loja-codigo"),
        1,
        "the same row, not a new one"
    );
    // The fake Claude Code writes its arguments once it runs again.
    let argv = argv_until(&d, "loja-codigo", |a| a.iter().any(|x| x == "--resume"));
    assert!(argv.iter().any(|a| a == "--resume"), "{argv:?}");
}

#[test]
fn a_closed_post_he_resumed_from_the_window_meanwhile_is_not_reopened_twice() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let key = closed_occupant(&d, &mut c, "loja-codigo", true);
    let call = hire(&d, &mut c, &central, "loja-codigo");
    let (ask, _) = shown(&mut c);
    assert_eq!(reply_error(&c.request(Request::Resume { key })), None);
    assert_eq!(answer(&mut c, ask, true), None);
    assert_eq!(
        result(&call),
        (
            "O posto loja-codigo já tem ocupante: a sessão loja-codigo.".to_string(),
            true
        )
    );
    assert_eq!(rows_named(&d, "loja-codigo"), 1);
}

#[test]
fn a_closed_post_never_written_down_reopens_its_row_with_a_new_conversation() {
    let d = daemon_with(None);
    let (mut c, central) = window_and_central(&d);
    listen(&mut c);
    let key = closed_occupant(&d, &mut c, "loja-codigo", false);
    let call = hire(&d, &mut c, &central, "loja-codigo");
    let (ask, m) = shown(&mut c);
    let Message::Confirm {
        title, what, verb, ..
    } = m
    else {
        unreachable!()
    };
    assert_eq!(
        (title.as_str(), what.as_str(), verb.as_str()),
        (
            "Reabrir o posto loja-codigo (codigo)?",
            "A sessão loja-codigo volta em ~/work, com uma conversa nova.",
            "Reabrir"
        )
    );
    assert_eq!(answer(&mut c, ask, true), None);
    assert_eq!(
        result(&call),
        (
            "Ele aceitou: a sessão loja-codigo volta em ~/work, com uma conversa nova, ocupante do posto loja-codigo."
                .to_string(),
            false
        )
    );
    c.next_sessions(|s| s.iter().any(|v| v.key == key && v.open));
    assert_eq!(rows_named(&d, "loja-codigo"), 1, "the same row");
    let wake = argos_core::company::WAKE_POST;
    let argv = argv_until(&d, "loja-codigo", |a| a.iter().any(|x| x == wake));
    assert!(argv.iter().any(|a| a == wake), "{argv:?}");
    assert!(!argv.iter().any(|a| a == "--resume"), "{argv:?}");
}
