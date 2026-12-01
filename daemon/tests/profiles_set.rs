//! `argosd profiles` and `argosd profiles set`: the writer from outside the window hands in the
//! table on standard input, and the window's profiles stay.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use argos_core::profile::ProfileTable;

/// Runs `argosd <args>` with `ARGOS_HOME` in `home`, `input` on standard input.
fn argosd(home: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_argosd"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("ARGOS_HOME", home.join(".argos"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the argosd binary runs");
    // A refusal may come before argosd reads it all: a closed pipe is its answer.
    if let Err(e) = child.stdin.take().unwrap().write_all(input) {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn table(home: &Path) -> String {
    fs::read_to_string(home.join(".argos/profiles.json")).unwrap()
}

fn ids(json: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap();
    v["perfis"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_string())
        .collect()
}

const OUTSIDE: &str = r#"{"padrao":"casa","perfis":[
    {"id":"casa","pastas":["/h/casa"],"claude":"/h/.claude","dono":"perfis"},
    {"id":"rua","pastas":["/h/rua"],"claude":"/h/.claude-rua","dono":"perfis"}]}"#;

const WITH_WINDOW: &str = r#"{"padrao":"casa","perfis":[
    {"id":"casa","pastas":["/h/casa"],"claude":"/h/.claude","dono":"perfis"},
    {"id":"obra","pastas":["/h/obra"],"claude":"/h/.claude-obra","dono":"argos"}]}"#;

fn with_table(json: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join(".argos")).unwrap();
    fs::write(home.path().join(".argos/profiles.json"), json).unwrap();
    home
}

#[test]
fn set_writes_a_private_table_that_the_reader_takes() {
    let home = tempfile::tempdir().unwrap();
    let out = argosd(home.path(), &["profiles", "set"], OUTSIDE.as_bytes());
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "Tabela de perfis gravada: 2 perfis.\n");
    let file = home.path().join(".argos/profiles.json");
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(home.path().join(".argos"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    // What argosd reads at its next look: the table written, ahead of any perfis file.
    let files = argosd::profiles::read(&home.path().join(".argos"), home.path(), 0);
    let t = ProfileTable::parse(&files.table.unwrap()).unwrap();
    assert_eq!(t.of("/h/rua/x"), "rua");
    assert_eq!(t.default_id(), "casa");
    // No temp file left behind.
    let left: Vec<_> = fs::read_dir(home.path().join(".argos"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn set_keeps_the_profiles_made_in_the_window() {
    let home = with_table(WITH_WINDOW);
    let out = argosd(home.path(), &["profiles", "set"], OUTSIDE.as_bytes());
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(ids(&table(home.path())), ["casa", "rua", "obra"]);
}

#[test]
fn a_refused_set_leaves_the_file_as_it_was() {
    let home = with_table(WITH_WINDOW);
    let before = fs::metadata(home.path().join(".argos/profiles.json"))
        .unwrap()
        .modified()
        .unwrap();
    let clash = r#"{"padrao":"casa","perfis":[
        {"id":"obra","pastas":["/h/outra"],"claude":"/h/.c","dono":"perfis"}]}"#;
    let out = argosd(home.path(), &["profiles", "set"], clash.as_bytes());
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "O perfil obra foi criado na janela do Argos; escolha outro nome.\n"
    );
    assert!(out.stdout.is_empty());
    assert_eq!(table(home.path()), WITH_WINDOW);
    assert_eq!(
        fs::metadata(home.path().join(".argos/profiles.json"))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
    // A table cut in the middle (the writer died) is not JSON: refused, the file intact.
    let cut = &OUTSIDE[..OUTSIDE.len() / 2];
    let out = argosd(home.path(), &["profiles", "set"], cut.as_bytes());
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).starts_with("A tabela de perfis do Argos não é JSON válido"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(table(home.path()), WITH_WINDOW);
}

#[test]
fn set_over_a_table_that_does_not_read_sets_it_aside() {
    let home = with_table(r#"{"padrao":"rua","perfis":[]}"#);
    let out = argosd(home.path(), &["profiles", "set"], OUTSIDE.as_bytes());
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(ids(&table(home.path())), ["casa", "rua"]);
    let aside: Vec<_> = fs::read_dir(home.path().join(".argos"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("profiles.json.bad-"))
        .collect();
    assert_eq!(aside.len(), 1, "{aside:?}");
    assert!(
        text(&out.stderr).contains("a tabela de perfis do Argos não lê"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn set_refuses_more_than_256_kib() {
    let home = with_table(WITH_WINDOW);
    let big = format!("{OUTSIDE}{}", " ".repeat(262_144));
    let out = argosd(home.path(), &["profiles", "set"], big.as_bytes());
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stderr), "A tabela passa de 256 KiB.\n");
    assert_eq!(table(home.path()), WITH_WINDOW);
}

#[test]
fn two_sets_at_once_leave_one_whole_table() {
    let home = with_table(WITH_WINDOW);
    let one = OUTSIDE.to_string();
    let two = r#"{"padrao":"lago","perfis":[
        {"id":"lago","pastas":["/h/lago"],"claude":"/h/.claude-lago","dono":"perfis"}]}"#;
    for _ in 0..10 {
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| argosd(home.path(), &["profiles", "set"], one.as_bytes()));
            let b = s.spawn(|| argosd(home.path(), &["profiles", "set"], two.as_bytes()));
            (a.join().unwrap(), b.join().unwrap())
        });
        assert!(a.status.success() && b.status.success());
        let got = ids(&table(home.path()));
        assert!(
            got == ["casa", "rua", "obra"] || got == ["lago", "obra"],
            "{got:?}"
        );
    }
}

#[test]
fn profiles_prints_the_table_or_says_there_is_none() {
    let home = tempfile::tempdir().unwrap();
    let out = argosd(home.path(), &["profiles"], b"");
    assert!(out.status.success());
    assert_eq!(
        text(&out.stdout),
        "Sem a tabela do Argos: valem ~/.config/perfis/raizes.tsv e politica.json.\n"
    );
    let home = with_table(WITH_WINDOW);
    let out = argosd(home.path(), &["profiles"], b"");
    assert!(out.status.success());
    assert_eq!(ids(&text(&out.stdout)), ["casa", "obra"]);
    // One that breaks the rule: the sentence, and the file stays where it is.
    let home = with_table(r#"{"padrao":"rua","perfis":[]}"#);
    let out = argosd(home.path(), &["profiles"], b"");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "O perfil padrão não está na tabela: rua\n"
    );
    assert!(home.path().join(".argos/profiles.json").exists());
}

#[test]
fn set_waits_for_the_lock_another_writer_holds() {
    use std::os::unix::io::AsRawFd;
    use std::time::{Duration, Instant};
    // The window's "Novo perfil" (part D) writes from argosd, another process, under the same
    // lock: a set that did not wait for it would write over the profile it adds.
    let home = with_table(WITH_WINDOW);
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.path().join(".argos/profiles.json.lock"))
        .unwrap();
    assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) }, 0);
    let started = Instant::now();
    let waited = std::thread::scope(|s| {
        let set = s.spawn(|| argosd(home.path(), &["profiles", "set"], OUTSIDE.as_bytes()));
        std::thread::sleep(Duration::from_millis(400));
        // While the lock is held, nothing is written.
        assert_eq!(table(home.path()), WITH_WINDOW);
        drop(lock);
        set.join().unwrap()
    });
    // Mutation: no lock -> the set is done before the 400 ms and the table already changed.
    assert!(waited.status.success(), "{}", text(&waited.stderr));
    assert!(started.elapsed() >= Duration::from_millis(400));
    assert_eq!(ids(&table(home.path())), ["casa", "rua", "obra"]);
}

#[test]
fn set_refuses_bytes_that_are_not_utf8() {
    // Review of #112: a byte that is not UTF-8 would be written as U+FFFD into a folder.
    let home = with_table(WITH_WINDOW);
    let mut bad = OUTSIDE.as_bytes().to_vec();
    let at = OUTSIDE.find("/h/rua").unwrap() + 3;
    bad[at] = 0xff;
    let out = argosd(home.path(), &["profiles", "set"], &bad);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stderr), "A tabela não é texto UTF-8.\n");
    assert_eq!(table(home.path()), WITH_WINDOW);
}

#[test]
fn the_reader_sets_aside_only_with_no_writer_at_work() {
    use std::os::unix::io::AsRawFd;
    // Review of #112: a reader that set aside without the lock could take away the good table a
    // set had just written over the bad one.
    let home = with_table(r#"{"padrao":"rua","perfis":[]}"#);
    let argos = home.path().join(".argos");
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(argos.join("profiles.json.lock"))
        .unwrap();
    assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) }, 0);
    // A child forked while the lock is held keeps a copy of its descriptor until it execs, and a
    // flock belongs to the open file, not to one descriptor: closing ours does not free it while
    // the copy lives. The other tests of this binary fork argosd from their threads at any moment
    // (2 runs in 5 failed on the node, 25/11). Here another thread forks on purpose, and the child
    // says through a pipe that it holds the copy, which it keeps for 500 ms before it execs.
    let mut pipe = [0; 2];
    assert_eq!(unsafe { libc::pipe(pipe.as_mut_ptr()) }, 0);
    let (said, say) = (pipe[0], pipe[1]);
    let forked = std::thread::spawn(move || {
        let mut child = Command::new("/bin/sh");
        child.args(["-c", "exit 0"]);
        // SAFETY: only `write` and `usleep`, async-signal-safe, between fork and exec.
        unsafe {
            use std::os::unix::process::CommandExt;
            child.pre_exec(move || {
                libc::write(say, b"x".as_ptr().cast(), 1);
                libc::usleep(500_000);
                Ok(())
            });
        }
        child.status().unwrap()
    });
    let mut byte = 0u8;
    assert_eq!(unsafe { libc::read(said, (&raw mut byte).cast(), 1) }, 1);
    let files = argosd::profiles::read(&argos, home.path(), 1);
    // Mutation: set aside under a writer's lock -> the file is gone.
    assert!(files.table.is_none());
    assert!(argos.join("profiles.json").exists());
    // The writer is done: it unlocks the open file, which frees it whatever copy a child holds.
    // Mutation: only `drop(lock)` -> the child's copy keeps it, and nothing is set aside.
    assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_UN) }, 0);
    drop(lock);
    argosd::profiles::read(&argos, home.path(), 2);
    let set_aside = !argos.join("profiles.json").exists();
    forked.join().unwrap();
    unsafe {
        libc::close(said);
        libc::close(say);
    }
    assert!(set_aside);
    assert!(argos.join("profiles.json.bad-2").exists());
}
