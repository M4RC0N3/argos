//! The talks between profiles in argosd, on the binary's code: a session of one profile writes to
//! another, its own central releases it, the other profile's central passes it to a session, and
//! each text arrives typed into its row at rest. The fake Claude Code echoes each line it reads
//! (`eco:`). Every name and text here is made up.

mod support;

use std::fs;
use std::time::Duration;

use argos_core::proto::{Request, TalkCall};
use argos_core::talk::{Book, CLIENT, DIRECTION, NOT_INSIDE, PRIVATE_UNREADABLE};
use support::{
    Opts, TIMEOUT, TestClient, TestDaemon, comes_true_within, mcp_inside, mcp_result, reply_error,
    view, write_janus,
};

/// Two profiles: `casa` at the workspace and `obra` at `<home>/oficina`, each with its central;
/// with `declared`, the perfis policy has each one's `fala_com` toward the other.
fn two_profiles(declared: bool) -> (TestDaemon, TestClient, String, String) {
    let d = TestDaemon::start(Opts {
        central: true,
        table: None,
        ..Opts::default()
    });
    let oficina = d.paths.user_home.join("oficina");
    fs::create_dir_all(&oficina).unwrap();
    fs::write(
        d.paths.home.join("profiles.json"),
        format!(
            r#"{{"padrao":"casa","perfis":[{{"id":"casa","rotulo":"Casa","pastas":["{}"],"claude":"{}/.claude","dono":"perfis"}},{{"id":"obra","rotulo":"Obra","pastas":["{}"],"claude":"{}/.claude-obra","dono":"perfis"}}]}}"#,
            d.paths.workspace.display(),
            d.paths.user_home.display(),
            oficina.display(),
            d.paths.user_home.display()
        ),
    )
    .unwrap();
    if declared {
        let perfis = d.paths.user_home.join(".config/perfis");
        fs::create_dir_all(&perfis).unwrap();
        fs::write(
            perfis.join("politica.json"),
            r#"{"perfis":{"casa":{"rotulo":"Casa","fala_com":["obra"]},"obra":{"rotulo":"Obra","fala_com":["casa"]}}}"#,
        )
        .unwrap();
    }
    let mut c = d.client();
    let _ = c.request(Request::OpenCentral { profile: None });
    let _ = c.request(Request::OpenCentral {
        profile: Some("obra".into()),
    });
    let oficina = oficina.display().to_string();
    let sessions = c.next_sessions(|s| s.iter().filter(|v| v.central && v.open).count() == 2);
    let central_of = |folder: &str| {
        sessions
            .iter()
            .find(|v| v.central && v.cwd == folder)
            .unwrap()
            .key
            .clone()
    };
    let casa = central_of(&d.paths.workspace.display().to_string());
    let obra = central_of(&oficina);
    c.attach(&casa, 0, 0);
    c.attach(&obra, 0, 0);
    (d, c, casa, obra)
}

/// A session of `folder`, attached, with no Janus state yet.
fn session(c: &mut TestClient, name: &str, folder: &str) -> String {
    let (key, _) = c.start_session(name, folder);
    c.attach(&key, 0, 0);
    key
}

/// The row rests, as Janus writes it at the end of a turn: a text waiting for it is typed.
fn rests(d: &TestDaemon, key: &str, id: &str) {
    let rail = TestClient::current(&d.socket());
    let pid = view(&rail, key).pid.unwrap();
    write_janus(&d.paths.janus_dir, id, "waiting", Some("finished"), pid);
}

fn tool(
    d: &TestDaemon,
    c: &mut TestClient,
    key: &str,
    name: &str,
    args: serde_json::Value,
) -> (String, bool) {
    let call = mcp_inside(d, c, key, name, args, None);
    mcp_result(&call, Duration::from_secs(10))
}

fn book(d: &TestDaemon) -> Book {
    fs::read_to_string(d.paths.home.join("talks.json"))
        .map(|t| Book::from_json(&t).unwrap())
        .unwrap_or_default()
}

#[test]
fn a_message_goes_through_both_centrals_and_reaches_the_session_passed() {
    let (d, mut c, casa, obra) = two_profiles(true);
    let pede = session(&mut c, "pede", &d.paths.workspace.display().to_string());
    let (said, error) = tool(
        &d,
        &mut c,
        &pede,
        "argos_talk_open",
        serde_json::json!({"para": "obra", "tipo": "pergunta", "assunto": "Porta do serviço",
            "texto": "Qual a porta do serviço inventado?"}),
    );
    assert!(!error, "{said}");
    assert!(
        said.contains("aguardando saída") && said.contains("com Obra"),
        "{said}"
    );
    // On disk, private.
    use std::os::unix::fs::PermissionsExt;
    let file = d.paths.home.join("talks.json");
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let b = book(&d);
    let (conversation, message) = (b.conversations[0].id.clone(), b.messages[0].id.clone());

    // Its own central reads it at rest, and releases it.
    rests(&d, &casa, "a1b2c3d4-0000-4000-8000-00000000000a");
    c.wait_text(
        &casa,
        &format!("Conversa {conversation}, mensagem {message}: chame argos_talk_review"),
    );
    c.wait_text(&casa, "eco:> Qual a porta do serviço inventado?");
    let (said, error) = tool(
        &d,
        &mut c,
        &casa,
        "argos_talk_review",
        serde_json::json!({"mensagem": message, "acao": "liberar"}),
    );
    assert!(!error && said.contains("saiu"), "{said}");

    // The other profile's central gets the entry door, and passes it to a session of hers.
    rests(&d, &obra, "a1b2c3d4-0000-4000-8000-00000000000b");
    c.wait_text(
        &obra,
        &format!("Decida com argos_talk_decide na conversa {conversation}"),
    );
    let atende = session(
        &mut c,
        "atende",
        &d.paths.user_home.join("oficina").display().to_string(),
    );
    let number = view(&TestClient::current(&d.socket()), &atende).number;
    let (said, error) = tool(
        &d,
        &mut c,
        &obra,
        "argos_talk_decide",
        // By the number the rail shows, as the tool's description offers.
        serde_json::json!({"conversa": conversation, "acao": "passar", "sessao": number.to_string()}),
    );
    assert!(!error, "{said}");
    rests(&d, &atende, "a1b2c3d4-0000-4000-8000-00000000000c");
    c.wait_text(
        &atende,
        &format!("Responda com argos_talk_reply na conversa {conversation}"),
    );
    assert!(
        comes_true_within(TIMEOUT, || book(&d).deliveries.is_empty()),
        "every delivery typed once"
    );
    // The writer sees it delivered.
    let (mine, error) = tool(&d, &mut c, &pede, "argos_talks", serde_json::json!({}));
    assert!(!error && mine.contains("[entregue]"), "{mine}");
}

#[test]
fn only_a_session_from_inside_itself_talks() {
    let (d, mut c, _casa, _obra) = two_profiles(true);
    let pede = session(&mut c, "pede", &d.paths.workspace.display().to_string());
    let reply = c.request(Request::Talk {
        by: pede,
        call: TalkCall::Mine {},
    });
    assert_eq!(reply_error(&reply).as_deref(), Some(NOT_INSIDE));
    assert!(!d.paths.home.join("talks.json").exists());
}

#[test]
fn a_client_session_talks_to_nobody_and_its_text_is_never_kept() {
    let (d, mut c, _casa, _obra) = two_profiles(true);
    let folder = d.paths.workspace.join("negocios/clientes/acme");
    fs::create_dir_all(&folder).unwrap();
    let pede = session(&mut c, "pede", &folder.display().to_string());
    let (said, error) = tool(
        &d,
        &mut c,
        &pede,
        "argos_talk_open",
        serde_json::json!({"para": "obra", "tipo": "ideia", "assunto": "Ideia",
            "texto": "texto-que-nao-sai"}),
    );
    assert!(error && said.contains(CLIENT), "{said}");
    let text = fs::read_to_string(d.paths.home.join("talks.json")).unwrap();
    assert!(text.contains("\"rule\":\"client\""), "{text}");
    assert!(!text.contains("texto-que-nao-sai"), "{text}");
}

#[test]
fn with_no_fala_com_in_the_perfis_policy_a_profile_opens_nothing() {
    let (d, mut c, _casa, _obra) = two_profiles(false);
    let pede = session(&mut c, "pede", &d.paths.workspace.display().to_string());
    let (said, error) = tool(
        &d,
        &mut c,
        &pede,
        "argos_talk_open",
        serde_json::json!({"para": "obra", "tipo": "ideia", "assunto": "Ideia", "texto": "x"}),
    );
    assert!(error && said.contains(DIRECTION), "{said}");
    assert!(book(&d).conversations.is_empty());
}

#[test]
fn a_private_list_that_does_not_read_sends_nothing() {
    let (d, mut c, _casa, _obra) = two_profiles(true);
    use std::os::unix::fs::PermissionsExt;
    let file = d.paths.home.join("privado.txt");
    fs::write(&file, "termo-inventado\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let pede = session(&mut c, "pede", &d.paths.workspace.display().to_string());
    let (said, error) = tool(
        &d,
        &mut c,
        &pede,
        "argos_talk_open",
        serde_json::json!({"para": "obra", "tipo": "ideia", "assunto": "Ideia", "texto": "x"}),
    );
    assert!(error && said.contains(PRIVATE_UNREADABLE), "{said}");
    assert!(book(&d).conversations.is_empty());
    // Reading its own talks sends nothing: it still answers.
    let (mine, error) = tool(&d, &mut c, &pede, "argos_talks", serde_json::json!({}));
    assert!(!error, "{mine}");
}

#[test]
fn after_a_book_that_did_not_read_no_old_id_comes_back() {
    let (mut d, _c, _casa, _obra) = two_profiles(true);
    d.restart_with(|home| fs::write(home.join("talks.json"), "{").unwrap());
    let mut c = d.client();
    assert!(fs::read_dir(&d.paths.home).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("talks.json.bad-")
    }));
    let pede = session(&mut c, "pede", &d.paths.workspace.display().to_string());
    let (said, error) = tool(
        &d,
        &mut c,
        &pede,
        "argos_talk_open",
        serde_json::json!({"para": "obra", "tipo": "ideia", "assunto": "Ideia", "texto": "x"}),
    );
    assert!(!error, "{said}");
    let id = book(&d).conversations[0].id.clone();
    let n: u64 = id[1..].parse().unwrap();
    assert!(n > 1_700_000_000, "{id}");
}
