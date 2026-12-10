//! "Novo perfil" in the window: the window asks argosd for a profile of its own (`dono: argos`) in
//! the Argos's table.

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use argos_core::proto::Request;
use support::{Opts, PROMPT_READY, TestDaemon, reply_error};

const INVENTED: &str = "9c1e4a7b-0d2f-4e6a-8b3c-5d7e9f1a2b4c";

fn create(id: &str, folders: Vec<String>, conta: Option<String>) -> Request {
    Request::ProfileCreate {
        profile: id.into(),
        rotulo: None,
        pastas: folders,
        conta,
        nonce: String::new(),
    }
}

fn table(d: &TestDaemon) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(d.paths.home.join("profiles.json")).unwrap()).unwrap()
}

fn folder(d: &TestDaemon, name: &str) -> String {
    let path = d.paths.user_home.join(name);
    fs::create_dir_all(&path).unwrap();
    fs::canonicalize(&path).unwrap().display().to_string()
}

#[test]
fn the_window_makes_a_profile_with_a_new_account() {
    let d = TestDaemon::start(Opts::default());
    let estudio = folder(&d, "estudio");
    let mut c = d.client();
    let reply = c.request(create("estudio", vec![estudio.clone()], None));
    assert_eq!(reply_error(&reply), None);
    let t = table(&d);
    // With no table at all, it is the default.
    assert_eq!(t["padrao"], "estudio");
    assert_eq!(t["perfis"][0]["dono"], "argos");
    assert_eq!(t["perfis"][0]["pastas"][0], estudio.as_str());
    let account = d.paths.user_home.join(".claude-estudio");
    assert_eq!(t["perfis"][0]["claude"], account.display().to_string());
    assert_eq!(
        fs::metadata(&account).unwrap().permissions().mode() & 0o777,
        0o700
    );
    // The rail hears of it: the window shows the new profile.
    c.next_matching(
        |m| matches!(m, argos_core::proto::Message::Sessions { profiles, .. } if profiles.iter().any(|p| p.id == "estudio")),
        support::TIMEOUT,
    );
}

#[test]
fn two_profiles_share_a_folder_and_a_session_is_of_the_one_it_was_opened_in() {
    // Two subjects in one repository, each with its profile.
    let d = TestDaemon::start(Opts::default());
    let app = folder(&d, "app");
    let notas = folder(&d, "notas");
    let mut c = d.client();
    let first = c.request(create("estudio", vec![app.clone(), notas.clone()], None));
    assert_eq!(reply_error(&first), None);
    let second = c.request(create("obra", vec![app.clone()], None));
    assert_eq!(reply_error(&second), None);
    assert_eq!(table(&d)["perfis"][1]["pastas"][0], app.as_str());

    let born = |c: &mut support::TestClient, name: &str, cwd: &str, profile: Option<&str>| {
        let reply = c.request(Request::Create {
            name: name.into(),
            cwd: cwd.into(),
            resume: None,
            prompt: None,
            folders: vec![],
            nonce: String::new(),
            auto_title: false,
            group: None,
            profile: profile.map(String::from),
        });
        assert_eq!(reply_error(&reply), None);
        support::reply_key(&reply).unwrap()
    };
    let in_obra = born(&mut c, "na-obra", &app, Some("obra"));
    let in_first = born(&mut c, "sem-escolha", &app, None);
    // A profile with no root there is not the session's, whatever is asked.
    let only_one = born(&mut c, "so-de-um", &notas, Some("obra"));
    let rail = c.next_sessions(|s| s.iter().any(|s| s.key == only_one));
    let profile_of = |key: &str| {
        rail.iter()
            .find(|s| s.key == key)
            .map(|s| s.profile.clone())
            .unwrap()
    };
    assert_eq!(profile_of(&in_obra), "obra");
    assert_eq!(profile_of(&in_first), "estudio");
    assert_eq!(profile_of(&only_one), "estudio");
    // The session of the second profile is born with that profile's account.
    let account = d.paths.user_home.join(".claude-obra");
    assert!(account.is_dir());
}

#[test]
fn a_folder_by_a_link_is_kept_by_its_real_path() {
    // Review of #114: a root written by a link never matches a session's folder, kept by the real
    // path, and the session falls into the default profile.
    let d = TestDaemon::start(Opts::default());
    let estudio = folder(&d, "estudio");
    let link = d.paths.user_home.join("atalho");
    std::os::unix::fs::symlink(&estudio, &link).unwrap();
    let mut c = d.client();
    let reply = c.request(create("estudio", vec![link.display().to_string()], None));
    assert_eq!(reply_error(&reply), None);
    assert_eq!(table(&d)["perfis"][0]["pastas"][0], estudio.as_str());
}

#[test]
fn what_cannot_be_is_refused_before_anything_is_written() {
    let d = TestDaemon::start(Opts::default());
    let estudio = folder(&d, "estudio");
    let mut c = d.client();
    let gone = d.paths.user_home.join("sumiu").display().to_string();
    let reply = c.request(create("estudio", vec![gone.clone()], None));
    assert_eq!(
        reply_error(&reply),
        Some(format!("A pasta não existe: {gone}"))
    );
    let no_account = d
        .paths
        .user_home
        .join(".claude-sumiu")
        .display()
        .to_string();
    let reply = c.request(create(
        "estudio",
        vec![estudio.clone()],
        Some(no_account.clone()),
    ));
    assert_eq!(
        reply_error(&reply),
        Some(format!("A conta escolhida não existe: {no_account}"))
    );
    let reply = c.request(create("Estudio", vec![estudio.clone()], None));
    assert_eq!(
        reply_error(&reply).as_deref(),
        Some("O perfil precisa de um nome com letras minúsculas, números e hífen: Estudio")
    );
    assert!(!d.paths.home.join("profiles.json").exists());
    // A name out of the rule makes no account folder either.
    assert!(!d.paths.user_home.join(".claude-Estudio").exists());
}

#[test]
fn while_the_perfis_files_are_the_table_it_waits() {
    let d = TestDaemon::start(Opts {
        table: Some("padrao\tworkspace\n".into()),
        ..Opts::default()
    });
    let estudio = folder(&d, "estudio");
    let mut c = d.client();
    let reply = c.request(create("estudio", vec![estudio], None));
    assert_eq!(
        reply_error(&reply).as_deref(),
        Some(
            "A tabela de perfis ainda é a do perfis: o perfil novo entra depois que o perfis gravar a do Argos."
        )
    );
    assert!(!d.paths.home.join("profiles.json").exists());
}

#[test]
fn only_the_window_makes_a_profile() {
    let d = TestDaemon::start(Opts::default());
    let estudio = folder(&d, "estudio");
    let mut c = d.client();
    let reply = c.request_as_is(Request::ProfileCreate {
        profile: "estudio".into(),
        rotulo: None,
        pastas: vec![estudio],
        conta: None,
        nonce: INVENTED.into(),
    });
    assert_eq!(
        reply_error(&reply).as_deref(),
        Some("Só a janela do Argos cria um perfil.")
    );
    assert!(!d.paths.home.join("profiles.json").exists());
}

#[test]
fn the_column_terminal_of_a_window_profile_takes_its_account() {
    // Review of #114: a `claude` typed in the column terminal would open in the default account.
    let d = TestDaemon::start(Opts {
        zsh: true,
        ..Opts::default()
    });
    let estudio = folder(&d, "estudio");
    let mut c = d.client();
    assert_eq!(
        reply_error(&c.request(create("estudio", vec![estudio.clone()], None))),
        None
    );
    let key = c.create("teste-conta", &estudio);
    c.terminal_open(&key, 120, 30);
    c.wait_shell(&key, PROMPT_READY);
    c.terminal_input(&key, "echo \"conta=$CLAUDE_CONFIG_DIR\"\r");
    c.wait_shell(
        &key,
        &format!(
            "conta={}",
            d.paths.user_home.join(".claude-estudio").display()
        ),
    );
}

#[test]
fn a_new_account_folder_that_already_exists_is_refused() {
    // Review of #117: "Nova" over a folder that exists would take its login, memory and mode.
    let d = TestDaemon::start(Opts::default());
    let estudio = folder(&d, "estudio");
    let account = d.paths.user_home.join(".claude-estudio");
    fs::create_dir_all(&account).unwrap();
    fs::write(account.join("settings.json"), "{}").unwrap();
    let mut c = d.client();
    let reply = c.request(create("estudio", vec![estudio], None));
    assert_eq!(
        reply_error(&reply),
        Some(format!(
            "A pasta da conta nova já existe: {}. Escolha \"Uma que já existe\".",
            account.display()
        ))
    );
    assert!(!d.paths.home.join("profiles.json").exists());
}

#[test]
fn the_first_session_of_a_window_profile_installs_the_plugin_once() {
    let d = TestDaemon::start(Opts::default());
    fs::create_dir_all(&d.paths.plugin_dir).unwrap();
    let estudio = folder(&d, "estudio");
    let mut c = d.client();
    assert_eq!(
        reply_error(&c.request(create("estudio", vec![estudio.clone()], None))),
        None
    );
    c.start_session("teste-um", &estudio);
    let calls = d.paths.user_home.join("plugin-calls.txt");
    let account = d
        .paths
        .user_home
        .join(".claude-estudio")
        .display()
        .to_string();
    // Mutation: no install -> no calls; in another account -> the default's.
    assert_eq!(
        fs::read_to_string(&calls).unwrap(),
        format!(
            "{account}|plugin marketplace add {}\n{account}|plugin install argos-session@argos-session-plugin\n",
            d.paths.plugin_dir.display()
        )
    );
    // The mark is the account's (review of #118), not the profile's.
    let real = fs::canonicalize(&account).unwrap().display().to_string();
    let marks: Vec<_> = fs::read_dir(d.paths.home.join("plugin"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(marks, [argos_core::profile::plugin_mark(&real)]);
    // Once installed, the next session goes straight to Claude Code.
    c.start_session("teste-dois", &estudio);
    assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 2);
    // Another window profile on the same account does not install it again.
    let loja = folder(&d, "loja");
    assert_eq!(
        reply_error(&c.request(create("loja", vec![loja.clone()], Some(account)))),
        None
    );
    c.start_session("teste-tres", &loja);
    assert_eq!(fs::read_to_string(&calls).unwrap().lines().count(), 2);
}

/// Review of #118: "Uma que já existe" may name an account the perfis `aplicar` manages; the
/// plugin never goes there, and the session opens as it would today.
fn no_plugin_on(account: &str) {
    let d = TestDaemon::start(Opts::default());
    fs::create_dir_all(&d.paths.plugin_dir).unwrap();
    let casa = folder(&d, "casa");
    let theirs = folder(&d, account);
    fs::write(
        d.paths.home.join("profiles.json"),
        format!(
            r#"{{"padrao":"casa","perfis":[{{"id":"casa","pastas":["{casa}"],"claude":"{}/.claude-casa","dono":"perfis"}}]}}"#,
            d.paths.user_home.display()
        ),
    )
    .unwrap();
    let estudio = folder(&d, "estudio");
    let mut c = d.client();
    assert_eq!(
        reply_error(&c.request(create("estudio", vec![estudio.clone()], Some(theirs)))),
        None
    );
    c.start_session("teste-um", &estudio);
    assert!(!d.paths.user_home.join("plugin-calls.txt").exists());
}

#[test]
fn a_window_profile_on_the_default_account_installs_nothing() {
    no_plugin_on(".claude");
}

#[test]
fn a_window_profile_on_an_account_of_his_profiles_installs_nothing() {
    no_plugin_on(".claude-casa");
}

#[test]
fn a_session_of_his_profiles_installs_nothing() {
    let d = TestDaemon::start(Opts::default());
    fs::create_dir_all(&d.paths.plugin_dir).unwrap();
    let casa = folder(&d, "casa");
    fs::write(
        d.paths.home.join("profiles.json"),
        format!(
            r#"{{"padrao":"casa","perfis":[{{"id":"casa","pastas":["{casa}"],"claude":"{}/.claude","dono":"perfis"}}]}}"#,
            d.paths.user_home.display()
        ),
    )
    .unwrap();
    let mut c = d.client();
    c.start_session("teste-um", &casa);
    assert!(!d.paths.user_home.join("plugin-calls.txt").exists());
}
