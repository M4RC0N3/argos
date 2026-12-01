//! The Argos's watcher in argosd: a profile's `vigia` in the Argos's table, the notice kept for the
//! central as a message, the shadow that only counts, and `argosd watch report`.

mod support;

use std::fs;
use std::time::Duration;

use argos_core::mail::Mailbox;
use argos_core::proto::Request;
use support::{Opts, TestClient, TestDaemon, cli, comes_true_within, reply_error};

/// The Argos's table with one profile, `casa`, rooted at the workspace, and the watcher's own file
/// with its mode (none: no file, every profile off).
fn table(d: &TestDaemon, vigia: Option<&str>) {
    fs::write(
        d.paths.home.join("profiles.json"),
        format!(
            r#"{{"padrao":"casa","perfis":[{{"id":"casa","pastas":["{}"],"claude":"{}/.claude","dono":"perfis"}},{{"id":"obra","pastas":["{}/oficina"],"claude":"{}/.claude-obra","dono":"perfis"}}]}}"#,
            d.paths.workspace.display(),
            d.paths.user_home.display(),
            d.paths.user_home.display(),
            d.paths.user_home.display()
        ),
    )
    .unwrap();
    if let Some(mode) = vigia {
        fs::write(
            d.paths.home.join("vigia.json"),
            format!(r#"{{"casa":"{mode}"}}"#),
        )
        .unwrap();
    }
}

/// A daemon with the central on, the table with `vigia`, the central open and one session, `obra`,
/// in the profile's folder: the client, the central's key and the session's.
fn opened(vigia: Option<&str>) -> (TestDaemon, TestClient, String, String) {
    let d = TestDaemon::start(Opts {
        central: true,
        table: None,
        ..Opts::default()
    });
    table(&d, vigia);
    let mut c = d.client();
    assert_eq!(
        reply_error(&c.request(Request::OpenCentral { profile: None })),
        None
    );
    let sessions = c.next_sessions(|s| s.iter().any(|v| v.central && v.open));
    let central = sessions.iter().find(|v| v.central).unwrap().key.clone();
    let workspace = d.paths.workspace.display().to_string();
    let (key, _) = c.start_session("obra", &workspace);
    (d, c, central, key)
}

/// A finished turn of `key` whose last line is `text`'s.
fn send_turn(d: &TestDaemon, c: &mut TestClient, key: &str, text: &str) {
    let file = d.paths.home.join("turno.md");
    fs::write(&file, text).unwrap();
    c.input(
        key,
        &format!(
            "turn {} {} {key} c-inventada {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            d.paths.home.display(),
            file.display()
        ),
    );
    c.wait_text(key, "turn-exit:0");
}

/// A wait on him that does not say what goes on meanwhile: `sem-segue`, with no time to wait.
const WAITS_WITHOUT_SEGUE: &str = "Pronto.\n\n> **Estado:** esperando · frente: frente-inventada · próximo: passo-inventado · espera: ele\n";

fn mailbox(d: &TestDaemon) -> Mailbox {
    fs::read_to_string(d.paths.home.join("mail.json"))
        .ok()
        .and_then(|t| Mailbox::from_json(&t).ok())
        .unwrap_or_default()
}

/// Until a round of the watcher read `key`'s last line: kept in `watch.json`, which the round writes
/// with the rest of that round, so what it did not tell by then it did not tell for that turn.
fn read_by_a_round(d: &TestDaemon, key: &str) {
    assert!(
        comes_true_within(Duration::from_secs(10), || {
            fs::read_to_string(d.paths.home.join("watch.json")).is_ok_and(|t| t.contains(key))
        }),
        "no round read the line"
    );
}

#[test]
fn with_the_watcher_on_the_notice_waits_for_the_central_as_a_message() {
    let (d, mut c, central, key) = opened(Some("argos"));
    send_turn(&d, &mut c, &key, WAITS_WITHOUT_SEGUE);
    assert!(
        comes_true_within(Duration::from_secs(10), || mailbox(&d)
            .waiting_since(&central, "vigia do Argos")
            .is_some()),
        "no notice for the central"
    );
    let text = fs::read_to_string(d.paths.home.join("mail.json")).unwrap();
    assert!(text.contains("Vigia · 1 exceção desde"), "{text}");
    assert!(
        text.contains("- obra · sem segue · espera por ele há 0 min"),
        "{text}"
    );
    // Closed fields only: the line's own words never reach the central.
    for free in ["frente-inventada", "passo-inventado"] {
        assert!(!text.contains(free), "{free}: {text}");
    }
    // Only one: the same facts are not told twice, round after round.
    std::thread::sleep(Duration::from_millis(600));
    let m = mailbox(&d);
    assert_eq!(m.count_for(&central, i64::MAX), 1);
    // The book is on disk, private.
    let file = d.paths.home.join("watch.json");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(
        !fs::read_to_string(&file)
            .unwrap()
            .contains("frente-inventada")
    );
}

#[test]
fn in_the_shadow_nothing_is_told_and_the_report_counts_it() {
    let (d, mut c, central, key) = opened(Some("sombra"));
    send_turn(&d, &mut c, &key, WAITS_WITHOUT_SEGUE);
    assert!(
        comes_true_within(Duration::from_secs(10), || {
            fs::read_to_string(d.paths.home.join("watch.json"))
                .is_ok_and(|t| t.contains("sem-segue"))
        }),
        "the shadow kept nothing"
    );
    assert!(
        mailbox(&d)
            .waiting_since(&central, "vigia do Argos")
            .is_none()
    );
    let (code, text) = cli(&d.paths.home, &["watch", "report"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("Vigia de casa (sombra)"), "{text}");
    assert!(text.contains("  hoje: sem-segue 1"), "{text}");
}

#[test]
fn with_no_watcher_file_nothing_is_kept_nor_told() {
    let (d, mut c, central, key) = opened(None);
    send_turn(&d, &mut c, &key, WAITS_WITHOUT_SEGUE);
    // Rounds go by (the Janus poll is 100 ms here).
    std::thread::sleep(Duration::from_millis(800));
    assert!(
        mailbox(&d)
            .waiting_since(&central, "vigia do Argos")
            .is_none()
    );
    assert!(
        !d.paths.home.join("watch.json").exists(),
        "an off watcher writes nothing"
    );
    let (_, text) = cli(&d.paths.home, &["watch", "report"]);
    assert_eq!(
        text.trim(),
        "O vigia do Argos não tem livro: nenhum perfil com o vigia ligado ainda."
    );
}

#[test]
fn a_profile_off_in_the_file_is_as_inert_as_no_file() {
    let (d, mut c, central, key) = opened(Some("off"));
    send_turn(&d, &mut c, &key, WAITS_WITHOUT_SEGUE);
    std::thread::sleep(Duration::from_millis(800));
    assert!(
        mailbox(&d)
            .waiting_since(&central, "vigia do Argos")
            .is_none()
    );
    assert!(!d.paths.home.join("watch.json").exists());
}

#[test]
fn a_turn_with_the_line_starts_the_count_over() {
    let (d, mut c, central, key) = opened(Some("argos"));
    let line =
        "Andando.\n\n> **Estado:** andando · frente: frente-inventada · próximo: passo-inventado\n";
    send_turn(&d, &mut c, &key, line);
    for _ in 0..2 {
        send_turn(&d, &mut c, &key, "Um turno sem a linha.\n");
    }
    send_turn(&d, &mut c, &key, line);
    for _ in 0..2 {
        send_turn(&d, &mut c, &key, "Um turno sem a linha.\n");
    }
    std::thread::sleep(Duration::from_millis(800));
    assert!(
        mailbox(&d)
            .waiting_since(&central, "vigia do Argos")
            .is_none(),
        "two and two turns without it are not three"
    );
}

#[test]
fn three_turns_without_the_line_after_one_are_told() {
    let (d, mut c, central, key) = opened(Some("argos"));
    send_turn(
        &d,
        &mut c,
        &key,
        "Começando.\n\n> **Estado:** andando · frente: frente-inventada · próximo: passo-inventado\n",
    );
    for _ in 0..3 {
        send_turn(&d, &mut c, &key, "Um turno sem a linha.\n");
    }
    assert!(
        comes_true_within(Duration::from_secs(10), || mailbox(&d)
            .waiting_since(&central, "vigia do Argos")
            .is_some()),
        "no notice for the central"
    );
    let text = fs::read_to_string(d.paths.home.join("mail.json")).unwrap();
    assert!(
        text.contains("- obra · sem linha · 3 turnos ou mais sem a linha de estado"),
        "{text}"
    );
}

#[test]
fn while_her_notice_waits_the_watcher_holds_the_round() {
    // The central here never rests (no Janus record), so the first notice keeps waiting for her;
    // the next round does not even move the book, so no second notice stacks behind it.
    let (d, mut c, central, key) = opened(Some("argos"));
    send_turn(&d, &mut c, &key, WAITS_WITHOUT_SEGUE);
    assert!(comes_true_within(Duration::from_secs(10), || mailbox(&d)
        .waiting_since(&central, "vigia do Argos")
        .is_some()));
    for _ in 0..3 {
        send_turn(&d, &mut c, &key, "Um turno sem a linha.\n");
    }
    std::thread::sleep(Duration::from_millis(800));
    let kept = fs::read_to_string(d.paths.home.join("watch.json")).unwrap();
    assert!(!kept.contains("sem-linha"), "{kept}");
    assert_eq!(mailbox(&d).count_for(&central, i64::MAX), 1);
}

#[test]
fn with_no_central_open_nothing_is_told_nor_marked() {
    // No central in this daemon: the exception waits for her, never marked as told.
    let d = TestDaemon::start(Opts {
        central: false,
        table: None,
        ..Opts::default()
    });
    table(&d, Some("argos"));
    let mut c = d.client();
    let workspace = d.paths.workspace.display().to_string();
    let (key, _) = c.start_session("obra", &workspace);
    send_turn(&d, &mut c, &key, WAITS_WITHOUT_SEGUE);
    read_by_a_round(&d, &key);
    let kept = fs::read_to_string(d.paths.home.join("watch.json")).unwrap_or_default();
    assert!(!kept.contains("sem-segue"), "{kept}");
    assert!(mailbox(&d).is_empty());
}

#[test]
fn a_central_that_closed_is_not_told_either() {
    // Her row stays on the rail, closed: the notice must not wait in the mailbox of a central
    // that will never read it, nor the exception be marked as told.
    let (d, mut c, central, key) = opened(Some("argos"));
    c.attach(&central, 0, 0);
    c.input(&central, "/exit\r");
    c.next_sessions(|s| s.iter().any(|v| v.key == central && !v.open));
    send_turn(&d, &mut c, &key, WAITS_WITHOUT_SEGUE);
    read_by_a_round(&d, &key);
    assert!(
        mailbox(&d)
            .waiting_since(&central, "vigia do Argos")
            .is_none()
    );
    let kept = fs::read_to_string(d.paths.home.join("watch.json")).unwrap_or_default();
    assert!(!kept.contains("sem-segue"), "{kept}");
}

#[test]
fn the_rows_of_a_profile_whose_watcher_is_off_are_never_kept() {
    let (d, mut c, _, _) = opened(Some("argos"));
    let oficina = d.paths.user_home.join("oficina").display().to_string();
    let (other, _) = c.start_session("rua", &oficina);
    send_turn(&d, &mut c, &other, WAITS_WITHOUT_SEGUE);
    std::thread::sleep(Duration::from_millis(800));
    let kept = fs::read_to_string(d.paths.home.join("watch.json")).unwrap_or_default();
    assert!(!kept.contains(&other), "{kept}");
}
