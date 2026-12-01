//! `argosd screen <name|key> [--lines N]`: the end of a session's screen as text, read without
//! resizing it.

mod support;

use support::{Opts, TestClient, TestDaemon, cli, view};

#[test]
fn screen_prints_the_end_of_the_screen_as_text() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let (code, out) = cli(&d.paths.home, &["screen", "teste-um", "--lines", "5"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("args:"), "{out}");
    assert!(!out.contains('\x1b'), "no escapes: {out:?}");
    assert!(out.lines().count() <= 5, "{out}");
    // Read at size 0×0: the session kept the window's size.
    let mut again = TestClient::connect(&d.socket());
    let rail = again.next_sessions(|_| true);
    assert!(view(&rail, &key).open);
}

#[test]
fn screen_of_a_session_not_on_the_rail_says_so() {
    let d = TestDaemon::start(Opts::default());
    let (code, out) = cli(&d.paths.home, &["screen", "nenhuma"]);
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(
        out.trim(),
        "Nenhuma sessão no trilho com esse nome ou chave: nenhuma"
    );
}

/// What `argosd raw` printed, in order: each output decoded to text, and each size change as
/// `resize:<cols>x<rows>`.
fn raw_events(out: &str) -> (serde_json::Value, Vec<String>) {
    use base64::Engine;
    let raw: serde_json::Value = serde_json::from_str(out.trim()).expect("one JSON line");
    let events = raw["events"]
        .as_array()
        .expect("events")
        .iter()
        .map(|e| match (e.get("output"), e.get("resize")) {
            (Some(data), _) => String::from_utf8_lossy(
                &base64::engine::general_purpose::STANDARD
                    .decode(data.as_str().unwrap())
                    .unwrap(),
            )
            .into_owned(),
            (_, Some(size)) => format!("resize:{}x{}", size["cols"], size["rows"]),
            _ => panic!("an event of no kind: {e}"),
        })
        .collect();
    (raw, events)
}

#[test]
fn raw_gives_the_last_bytes_the_session_drew_and_where_its_size_changed() {
    // Defect of 18/11: rows of a table were gone from the screen, and nothing kept what Claude
    // Code had written. The bytes themselves, with the size changes among them, show it next time.
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    c.send(argos_core::proto::Request::Resize {
        key: key.clone(),
        cols: 90,
        rows: 30,
    });
    c.input(&key, "linha-crua\r");
    c.wait_text(&key, "eco:linha-crua");
    let (code, out) = cli(&d.paths.home, &["raw", "teste-um"]);
    assert_eq!(code, Some(0), "{out}");
    let (raw, events) = raw_events(&out);
    assert_eq!(raw["key"], serde_json::json!(key));
    let at = |needle: &str| {
        events
            .iter()
            .position(|e| e.contains(needle))
            .unwrap_or_else(|| panic!("no {needle} in {events:?}"))
    };
    assert!(at("args:") < at("resize:90x30"), "{events:?}");
    assert!(at("resize:90x30") < at("eco:linha-crua"), "{events:?}");
    // Read at 0×0, as `screen`: the session kept its size.
    assert!(view(&TestClient::current(&d.socket()), &key).open);
}

#[test]
fn raw_of_a_session_not_on_the_rail_says_so() {
    let d = TestDaemon::start(Opts::default());
    let (code, out) = cli(&d.paths.home, &["raw", "nenhuma"]);
    assert_eq!(code, Some(1), "{out}");
    assert_eq!(
        out.trim(),
        "Nenhuma sessão no trilho com esse nome ou chave: nenhuma"
    );
}

#[test]
fn raw_of_a_closed_session_gives_nothing_to_any_client() {
    // Review of #87: only the CLI refused a closed row; the socket gave its bytes to any client.
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    c.input(&key, "/exit\r");
    c.next_sessions_within(std::time::Duration::from_secs(5), |s| {
        s.iter().any(|v| v.key == key && !v.open)
    });
    let reply = c.request(argos_core::proto::Request::Raw { key: key.clone() });
    assert_eq!(
        support::reply_error(&reply).as_deref(),
        Some(argos_core::proto::NO_SCREEN)
    );
}
