//! `argosd list [--json] [--profile <id>]`: the rail for the central and for programs, without the
//! window.

mod support;

use argos_core::proto::SessionView;
use support::{Opts, cli};

#[test]
fn list_json_is_the_rail_as_the_socket_sends_it() {
    let d = support::TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, pid) = c.start_session("teste-um", &d.work_str());
    let (code, out) = cli(&d.paths.home, &["list", "--json"]);
    assert_eq!(code, Some(0), "{out}");
    let rail: Vec<SessionView> = serde_json::from_str(out.trim()).expect(&out);
    let s = rail.iter().find(|s| s.key == key).expect(&out);
    assert_eq!(s.name, "teste-um");
    assert_eq!(s.cwd, d.work_str());
    assert_eq!(s.pid, Some(pid));
    assert!(s.open);
    // Every field is on the wire, `last_input_at` too: a program tells "no input" from "an argosd
    // that does not say".
    assert!(out.contains(r#""last_input_at":"#), "{out}");
}

#[test]
fn list_prints_a_table_for_a_person() {
    let d = support::TestDaemon::start(Opts::default());
    let mut c = d.client();
    c.start_session("teste-um", &d.work_str());
    let (code, out) = cli(&d.paths.home, &["list"]);
    assert_eq!(code, Some(0), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].starts_with("nº"), "{out}");
    assert!(lines.iter().any(|l| l.contains("teste-um")), "{out}");
}

#[test]
fn list_profile_keeps_only_that_profiles_sessions() {
    let d = support::TestDaemon::start(Opts::default());
    let mut c = d.client();
    c.start_session("teste-um", &d.work_str());
    let (code, out) = cli(&d.paths.home, &["list", "--json", "--profile", "nenhum"]);
    assert_eq!(code, Some(0), "{out}");
    let rail: Vec<SessionView> = serde_json::from_str(out.trim()).expect(&out);
    assert!(rail.is_empty(), "{out}");
    let (code, out) = cli(&d.paths.home, &["list", "--profile", "nenhum"]);
    assert_eq!(code, Some(0), "{out}");
    assert_eq!(out.trim(), "Nenhuma sessão no trilho.");
}

#[test]
fn list_with_no_background_process_exits_3() {
    let home = tempfile::tempdir().unwrap();
    let (code, out) = cli(home.path(), &["list", "--json"]);
    assert_eq!(code, Some(3), "{out}");
}

#[test]
fn list_refuses_an_unknown_flag() {
    let home = tempfile::tempdir().unwrap();
    let (code, out) = cli(home.path(), &["list", "--tudo"]);
    assert_eq!(code, Some(2), "{out}");
    assert!(out.contains("uso: argosd"), "{out}");
}
