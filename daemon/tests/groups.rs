//! Groups of the rail: the window makes, changes and takes away a group, a label with the folder
//! its "+" opens a session in, and each session is in the group he put it in.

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
        folders: vec![],
        session: None,
        nonce: String::new(),
    }
}

fn born_in(c: &mut support::TestClient, name: &str, cwd: &str, group: &str) -> Message {
    c.request(Request::Create {
        name: name.into(),
        cwd: cwd.into(),
        resume: None,
        prompt: None,
        folders: vec![],
        nonce: String::new(),
        auto_title: false,
        group: Some(group.into()),
        profile: None,
    })
}

fn assign(c: &mut support::TestClient, key: &str, group: Option<&str>) -> Option<String> {
    reply_error(&c.request(Request::GroupAssign {
        key: key.into(),
        group: group.map(String::from),
        nonce: String::new(),
    }))
}

fn group_of(c: &mut support::TestClient, key: &str, group: Option<&str>) {
    c.next_sessions(|s| {
        s.iter()
            .any(|v| v.key == key && v.group.as_deref() == group)
    });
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
fn a_session_is_in_the_group_it_was_born_or_put_in_not_in_its_folder_s() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    assert_eq!(reply_error(&c.request(make("Loja", &loja))), None);
    let groups = groups_heard(&mut c, |g| !g.is_empty());
    assert_eq!(groups[0].label, "Loja");
    assert_eq!(groups[0].folder, loja);
    let id = groups[0].id.clone();

    // Born by the group's "+": in it. Opened in the same folder some other way: in none.
    let born = born_in(&mut c, "pelo-mais", &loja, &id);
    assert_eq!(reply_error(&born), None);
    let key = support::reply_key(&born).unwrap();
    let same_folder = c.create("na-mesma-pasta", &loja);
    let sessions = c.next_sessions(|s| s.len() >= 2);
    let of = |k: &str| sessions.iter().find(|s| s.key == k).unwrap().group.clone();
    assert_eq!(of(&key), Some(id.clone()));
    assert_eq!(of(&same_folder), None);

    // Moved in, wherever its folder is, and out again.
    let elsewhere = c.create("fora", &d.work_str());
    assert_eq!(assign(&mut c, &elsewhere, Some(&id)), None);
    group_of(&mut c, &elsewhere, Some(&id));
    assert_eq!(assign(&mut c, &elsewhere, None), None);
    group_of(&mut c, &elsewhere, None);

    // The files keep both for the next life of the argosd.
    let text = fs::read_to_string(d.paths.home.join("groups.json")).unwrap();
    assert!(text.contains(&id), "{text}");
    let text = fs::read_to_string(d.paths.home.join("sessions.json")).unwrap();
    assert_eq!(
        text.matches(&format!("\"group\":\"{id}\"")).count(),
        1,
        "{text}"
    );
}

#[test]
fn a_group_made_from_a_session_has_it_and_two_groups_share_a_folder() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    let key = c.create("cadastro", &loja);
    let other = c.create("api", &loja);
    let mut from = make("Cadastro", &loja);
    if let Request::GroupCreate { session, .. } = &mut from {
        *session = Some(key.clone());
    }
    assert_eq!(reply_error(&c.request(from)), None);
    // One line of the rail says the group and the session in it.
    let Message::Sessions {
        sessions, groups, ..
    } = c.next_matching(
        |m| matches!(m, Message::Sessions { groups, .. } if !groups.is_empty()),
        support::TIMEOUT,
    )
    else {
        unreachable!()
    };
    let id = groups[0].id.clone();
    let first = sessions.iter().find(|v| v.key == key).unwrap();
    assert_eq!(first.group, Some(id.clone()));
    // A second group of the same folder, for another subject.
    assert_eq!(reply_error(&c.request(make("API", &loja))), None);
    let groups = groups_heard(&mut c, |g| g.len() == 2);
    assert_eq!(assign(&mut c, &other, Some(&groups[1].id)), None);
    let sessions = c.next_sessions(|s| s.iter().any(|v| v.key == other && v.group.is_some()));
    let of = |k: &str| sessions.iter().find(|s| s.key == k).unwrap().group.clone();
    assert_eq!(of(&key), Some(id));
    assert_eq!(of(&other), Some(groups[1].id.clone()));
}

#[test]
fn a_group_that_is_gone_and_a_session_that_is_gone_are_refused() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    let key = c.create("na-loja", &loja);
    assert_eq!(
        assign(&mut c, &key, Some("nenhum")).as_deref(),
        Some(argos_core::groups::GONE)
    );
    assert_eq!(
        reply_error(&born_in(&mut c, "outra", &loja, "nenhum")).as_deref(),
        Some(argos_core::groups::GONE)
    );
    c.request(make("Loja", &loja));
    let id = groups_heard(&mut c, |g| !g.is_empty())[0].id.clone();
    assert_eq!(
        assign(&mut c, "fora-do-trilho", Some(&id)).as_deref(),
        Some("Essa sessão não existe mais.")
    );
}

#[test]
fn rename_and_remove_reach_the_rail_and_the_sessions_stay() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    c.request(make("Loja", &loja));
    let id = groups_heard(&mut c, |g| !g.is_empty())[0].id.clone();
    let key = c.create("na-loja", &loja);
    assert_eq!(assign(&mut c, &key, Some(&id)), None);
    group_of(&mut c, &key, Some(&id));

    let renamed = c.request(Request::GroupEdit {
        group: id.clone(),
        label: "Loja nova".into(),
        folders: vec![],
        nonce: String::new(),
    });
    assert_eq!(reply_error(&renamed), None);
    groups_heard(&mut c, |g| {
        g.first().is_some_and(|g| g.label == "Loja nova")
    });

    let removed = c.request(Request::GroupRemove {
        group: id.clone(),
        nonce: String::new(),
        sessions: false,
    });
    assert_eq!(reply_error(&removed), None);
    let sessions = c.next_sessions(|s| s.iter().any(|s| s.key == key && s.group.is_none()));
    assert!(sessions.iter().any(|s| s.key == key && s.open));
}

#[test]
fn a_group_deleted_with_its_sessions_ends_them_and_takes_them_off_the_rail() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    c.request(make("Loja", &loja));
    let id = groups_heard(&mut c, |g| !g.is_empty())[0].id.clone();
    // One open, one closed, and one of the same folder he never put in the group.
    let open = c.create("aberta", &loja);
    assert_eq!(assign(&mut c, &open, Some(&id)), None);
    let closed = c.create("fechada", &loja);
    assert_eq!(assign(&mut c, &closed, Some(&id)), None);
    let outside = c.create("de-fora", &loja);
    c.request(Request::End {
        key: closed.clone(),
        force: true,
    });
    c.next_sessions(|s| s.iter().any(|s| s.key == closed && !s.open));

    let deleted = c.request(Request::GroupRemove {
        group: id.clone(),
        nonce: String::new(),
        sessions: true,
    });
    assert_eq!(reply_error(&deleted), None);
    // The rail with the one of outside still open, and neither of the group's.
    c.next_sessions(|s| {
        s.iter().any(|s| s.key == outside && s.open)
            && !s.iter().any(|s| s.key == open || s.key == closed)
    });
    groups_heard(&mut c, |g| g.is_empty());
    // Nothing of them is left in the registry either.
    let kept = fs::read_to_string(d.paths.home.join("sessions.json")).unwrap();
    assert!(!kept.contains(&open) && !kept.contains(&closed));
    assert!(kept.contains(&outside));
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
    let other = Request::GroupCreate {
        profile: "pessoal".into(),
        label: "Loja".into(),
        folder: loja.clone(),
        folders: vec![],
        session: None,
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
            sessions: false,
        }))
        .as_deref(),
        Some(argos_core::groups::GONE)
    );
}

#[test]
fn a_group_keeps_the_folders_its_sessions_also_work_in() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let api = folder(&d, "api");
    let docs = folder(&d, "docs");
    let mut c = d.client();
    // The group's own folder and a repeated one are left out, as in a session's.
    let reply = c.request(Request::GroupCreate {
        profile: "workspace".into(),
        label: "Loja".into(),
        folder: loja.clone(),
        folders: vec![api.clone(), loja.clone(), format!("{api}/")],
        session: None,
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
    let groups = groups_heard(&mut c, |g| !g.is_empty());
    assert_eq!(groups[0].folders, std::slice::from_ref(&api));
    let id = groups[0].id.clone();

    let edited = c.request(Request::GroupEdit {
        group: id.clone(),
        label: "Loja".into(),
        folders: vec![docs.clone(), api.clone()],
        nonce: String::new(),
    });
    assert_eq!(reply_error(&edited), None);
    let groups = groups_heard(&mut c, |g| g.first().is_some_and(|g| g.folders.len() == 2));
    assert_eq!(groups[0].folders, [docs.clone(), api.clone()]);
}

#[test]
fn the_folders_of_a_group_are_refused_as_a_session_s() {
    let d = TestDaemon::start(Opts::default());
    let loja = folder(&d, "loja");
    let mut c = d.client();
    let gone = d.work().join("sumiu").display().to_string();
    let with = |folders: Vec<String>| Request::GroupCreate {
        profile: "workspace".into(),
        label: "Loja".into(),
        folder: loja.clone(),
        folders,
        session: None,
        nonce: String::new(),
    };
    assert_eq!(
        reply_error(&c.request(with(vec![gone.clone()]))).as_deref(),
        Some(format!("A pasta não existe: {gone}").as_str())
    );
    let nine: Vec<String> = (0..9).map(|n| folder(&d, &format!("p{n}"))).collect();
    assert_eq!(
        reply_error(&c.request(with(nine))).as_deref(),
        Some("Um grupo leva até 8 pastas a mais.")
    );
    assert_eq!(
        reply_error(&c.request(with(vec!["relativa".into()]))).as_deref(),
        Some("A pasta a mais pede o caminho inteiro: relativa")
    );
}
