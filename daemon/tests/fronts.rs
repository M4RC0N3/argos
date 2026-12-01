//! Who owns a front, in argosd (plan 2026-11-21-dono-de-frente): the state line of each turn
//! takes, keeps or lets go of one, and a session that came second hears who owns it.

mod support;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use argos_core::proto::{FrontView, Message, Request};
use support::{Opts, TestClient, TestDaemon, reply_error};

fn home(d: &TestDaemon) -> PathBuf {
    d.paths.home.clone()
}

/// Sends `text` as a finished turn of row `key`, from inside its session, which then prints
/// what `argosd turn` printed and `turn-exit:<code>`.
fn turn(d: &TestDaemon, c: &mut TestClient, key: &str, file: &str, text: &str) {
    let path = home(d).join(file);
    fs::write(&path, text).unwrap();
    c.input(
        key,
        &format!(
            "turn {} {} {key} c-inventada {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            home(d).display(),
            path.display()
        ),
    );
}

fn fronts(c: &mut TestClient) -> Vec<FrontView> {
    let id = c.send(Request::Fronts {});
    let got = match c.next_matching(
        |m| matches!(m, Message::Fronts { .. }),
        Duration::from_secs(10),
    ) {
        Message::Fronts { fronts } => fronts,
        _ => unreachable!(),
    };
    let reply = c.next_matching(
        |m| matches!(m, Message::Reply { id: i, .. } if *i == id),
        Duration::from_secs(10),
    );
    assert_eq!(reply_error(&reply), None);
    got
}

const MINE: &str =
    "Feito.\n\n> **Estado:** andando · frente: Memória da janela · próximo: medir · prova: rodei\n";
const SAME: &str = "Comecei.\n\n> **Estado:** esperando · frente: memoria da  janela · espera: ele · prova: nada\n";
const DONE: &str = "Pronto.\n\n> **Estado:** feito · frente: Memória da janela · prova: vi\n";
const NOTICE: &str =
    "Aviso do Argos: a frente \"Memória da janela\" já é da sessão teste-um, desde ";

#[test]
fn the_second_session_on_a_front_hears_who_owns_it_and_the_owner_hears_nothing() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (a, _) = c.start_session("teste-um", &d.work_str());
    let (b, _) = c.start_session("teste-dois", &d.work_str());
    turn(&d, &mut c, &a, "a.md", MINE);
    c.wait_text(&a, "turn-exit:0");
    assert!(!c.shows_within(&a, "Aviso do Argos", Duration::from_millis(300)));
    turn(&d, &mut c, &b, "b.md", SAME);
    c.wait_text(&b, NOTICE);
    c.wait_text(&b, "turn-exit:0");
    let owned = fronts(&mut c);
    assert_eq!(owned.len(), 1);
    assert_eq!(
        (
            owned[0].front.as_str(),
            owned[0].name.as_str(),
            owned[0].key.as_str()
        ),
        ("Memória da janela", "teste-um", a.as_str())
    );
    // The owner's done lets go, and the list is empty.
    turn(&d, &mut c, &a, "a2.md", DONE);
    c.wait_text(&a, "turn-exit:0");
    c.next_matching(|_| true, Duration::from_millis(200));
    assert!(fronts(&mut c).is_empty());
}

#[test]
fn another_folder_has_its_own_owner() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let other = d.dir.path().join("oficina").display().to_string();
    let (a, _) = c.start_session("teste-um", &d.work_str());
    let (b, _) = c.start_session("teste-dois", &other);
    turn(&d, &mut c, &a, "a.md", MINE);
    c.wait_text(&a, "turn-exit:0");
    turn(&d, &mut c, &b, "b.md", SAME);
    c.wait_text(&b, "turn-exit:0");
    assert!(!c.shows_within(&b, "Aviso do Argos", Duration::from_millis(300)));
    assert_eq!(fronts(&mut c).len(), 2);
}

#[test]
fn the_owners_on_disk_come_back_and_one_off_the_rail_goes() {
    // Closed a minute ago: a row closed for 7 days leaves the rail at start.
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - 60;
    let row = format!(
        r#"{{"key":"k-um","number":1,"name":"teste-um","cwd":"{{root}}/work","central":false,"claude_session_id":null,"created_at":{at},"closed_at":{at}}}"#
    );
    let owners = r#"{"owners":[
      {"product":"/w","same":"memoriadajanela","front":"Memória da janela","session":"k-um","since":100},
      {"product":"/w","same":"outra","front":"Outra","session":"k-saiu","since":100}],"told":[]}"#;
    let d = TestDaemon::start(Opts {
        sessions_json: Some(format!("{{\"v\":1,\"sessions\":[{row}]}}")),
        fronts_json: Some(owners.into()),
        ..Opts::default()
    });
    let mut c = d.client();
    let owned = fronts(&mut c);
    assert_eq!(
        owned.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(),
        ["k-um"]
    );
    assert_eq!(owned[0].name, "teste-um");
    let on_disk = fs::read_to_string(home(&d).join("fronts.json")).unwrap();
    assert!(!on_disk.contains("k-saiu"), "{on_disk}");
}
