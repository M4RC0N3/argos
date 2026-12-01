//! Groups of the rail: the window makes, renames and takes away a group, a folder with a label,
//! and each session is in the group whose folder holds its own.

mod support;

use std::fs;

use argos_core::proto::{Group, Message, Request};
use support::{Opts, TestDaemon, reply_error};

fn folder(d: &TestDaemon, name: &str) -> String {
    let path = d.work().join(name);
    fs::create_dir_all(&path).unwrap();
    fs::canonicalize(&path).unwrap().display().to_string()
}

fn make(label: &str, folder: &str) -> Request {
    Request::GroupCreate {
        // With no table of profiles, every folder is in the default one.
        profile: "workspace".into(),
        label: label.into(),
        folder: folder.into(),
        nonce: String::new(),
    }
}

fn groups_heard(c: &mut support::TestClient, pred: impl Fn(&[Group]) -> bool) -> Vec<Group> {
    match c.next_matching(
        |m| matches!(m, Message::Sessions { groups, .. } if pred(groups)),
        support::TIMEOUT,
    ) {
        Message::Sessions { groups, .. } => groups,
        _ => unreachable!(),
    }
}

#[test]
fn a_session_in_the_folder_of_a_group_is_in_it() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    assert_eq!(reply_error(&c.request(make("Loja", &loja))), None);
    let groups = groups_heard(&mut c, |g| !g.is_empty());
    assert_eq!(groups[0].label, "Loja");
    assert_eq!(groups[0].folder, loja);
    let id = groups[0].id.clone();

    let inside = folder(&d, "loja/api");
    let key = c.create("na-loja", &inside);
    let outside = c.create("fora", &d.work_str());
    let sessions = c.next_sessions(|s| s.len() >= 2);
    let of = |k: &str| sessions.iter().find(|s| s.key == k).unwrap().group.clone();
    assert_eq!(of(&key), Some(id.clone()));
    assert_eq!(of(&outside), None);

    // The file keeps it for the next life of the argosd.
    let text = fs::read_to_string(d.paths.home.join("groups.json")).unwrap();
    assert!(text.contains(&id), "{text}");
}

#[test]
fn rename_and_remove_reach_the_rail_and_the_sessions_stay() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    c.request(make("Loja", &loja));
    let id = groups_heard(&mut c, |g| !g.is_empty())[0].id.clone();
    let key = c.create("na-loja", &loja);

    let renamed = c.request(Request::GroupRename {
        group: id.clone(),
        label: "Loja nova".into(),
        nonce: String::new(),
    });
    assert_eq!(reply_error(&renamed), None);
    groups_heard(&mut c, |g| {
        g.first().is_some_and(|g| g.label == "Loja nova")
    });

    let removed = c.request(Request::GroupRemove {
        group: id.clone(),
        nonce: String::new(),
    });
    assert_eq!(reply_error(&removed), None);
    let sessions = c.next_sessions(|s| s.iter().any(|s| s.key == key && s.group.is_none()));
    assert!(sessions.iter().any(|s| s.key == key && s.open));
}

#[test]
fn what_cannot_be_a_group_is_refused() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    let gone = d.work().join("sumiu").display().to_string();
    assert_eq!(
        reply_error(&c.request(make("Sumiu", &gone))).as_deref(),
        Some(format!("A pasta não existe: {gone}").as_str())
    );
    assert_eq!(
        reply_error(&c.request(make("  ", &loja))).as_deref(),
        Some(argos_core::groups::BAD_LABEL)
    );
    c.request(make("Loja", &loja));
    assert_eq!(
        reply_error(&c.request(make("Outra", &loja))).as_deref(),
        Some(format!("A pasta {loja} já é do grupo Loja.").as_str())
    );
    let other = Request::GroupCreate {
        profile: "pessoal".into(),
        label: "Loja".into(),
        folder: loja.clone(),
        nonce: String::new(),
    };
    assert_eq!(
        reply_error(&c.request(other)).as_deref(),
        Some(
            format!("A pasta {loja} é do perfil workspace; o grupo fica no perfil pessoal.")
                .as_str()
        )
    );
    assert_eq!(
        reply_error(&c.request(Request::GroupRemove {
            group: "nenhum".into(),
            nonce: String::new(),
        }))
        .as_deref(),
        Some(argos_core::groups::GONE)
    );
}
