//! The profile files argosd reads: the Argos's own table first, `<home>/profiles.json`, as the
//! perfis files it stands for (`argos_core::profile::from_argos`); with none, the perfis files
//! themselves, `~/.config/perfis/raizes.tsv` and `politica.json`. Every reader of a table goes
//! through here.

use crate::platform::PrivateMode;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use argos_core::profile::{ARGOS_TABLE, NewProfile, add_from_window, from_argos, set_from_outside};

/// The table text (`raizes.tsv`'s format) and the policy text (`politica.json`'s); each None when
/// it is missing.
pub struct Files {
    pub table: Option<String>,
    pub policy: Option<String>,
}

/// The files as they are now. A `profiles.json` that breaks the rule is set aside as
/// `profiles.json.bad-<now>`, said once in the log, and the perfis files answer; one that cannot be
/// read (permission, disk) stays where it is, and the perfis files answer.
pub fn read(home: &Path, user_home: &Path, now: i64) -> Files {
    let file = home.join(ARGOS_TABLE);
    match fs::read_to_string(&file) {
        Ok(text) => match from_argos(&text) {
            Ok(files) => {
                return Files {
                    table: Some(files.table),
                    policy: Some(files.policy),
                };
            }
            Err(_) => set_aside_unless_written(home, now),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => eprintln!("argosd: a tabela de perfis do Argos não abriu ({e})"),
    }
    let perfis = user_home.join(".config/perfis");
    Files {
        table: fs::read_to_string(perfis.join("raizes.tsv")).ok(),
        policy: fs::read_to_string(perfis.join("politica.json")).ok(),
    }
}

/// The text of `profiles.json` as it is, for what the perfis files cannot say (who made a
/// profile); None when there is none. Its rule is read by the caller.
pub fn argos_text(home: &Path) -> Option<String> {
    fs::read_to_string(home.join(ARGOS_TABLE)).ok()
}

/// The reader's setting aside, only with no writer at work (review of #112): it takes the lock
/// without waiting, or leaves it for the next look, and reads the file again under it, because a
/// `set` may have written a good table over the bad one in between.
fn set_aside_unless_written(home: &Path, now: i64) {
    let Ok(lock) = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .private_mode(0o600)
        .open(home.join(LOCK))
    else {
        return;
    };
    // SAFETY: `flock` on a descriptor this function owns, kept open until it returns.
    if !crate::platform::lock(&lock, false) {
        return;
    }
    if let Ok(text) = fs::read_to_string(home.join(ARGOS_TABLE))
        && let Err(why) = from_argos(&text)
    {
        set_aside(home, &why, now);
    }
}

/// A `profiles.json` that breaks the rule, moved to `profiles.json.bad-<now>` and said once; the
/// caller holds the lock.
fn set_aside(home: &Path, why: &str, now: i64) {
    let file = home.join(ARGOS_TABLE);
    let aside = home.join(format!("{ARGOS_TABLE}.bad-{now}"));
    match fs::rename(&file, &aside) {
        Ok(()) => eprintln!(
            "argosd: a tabela de perfis do Argos não lê ({why}); ficou em {}",
            aside.display()
        ),
        // Another reader set it aside first, or it cannot move: the next look tries again.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => eprintln!(
            "argosd: a tabela de perfis do Argos não lê ({why}) e não saiu do lugar ({e})"
        ),
    }
}

/// The lock every writer of `profiles.json` holds from reading the table of now to the swap (slice
/// 3 part B): `argosd profiles set` and, in part D, the window's "Novo perfil", two processes.
/// Released when the file closes.
const LOCK: &str = "profiles.json.lock";

/// `argosd profiles set`: the table a writer from outside the window hands in, written over the
/// outside profiles of `profiles.json` (`set_from_outside`), `0600`, by an atomic swap under the
/// lock; how many profiles the table holds now, or why it is refused (the file untouched).
pub fn set(home: &Path, incoming: &str, now: i64) -> Result<usize, String> {
    let text = write_under_lock(home, now, |current| set_from_outside(current, incoming))?;
    Ok(serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v["perfis"].as_array().map(Vec::len))
        .unwrap_or(0))
}

/// "Novo perfil" (slice 3 part D): the window's profile added to `profiles.json` under the same
/// lock as `set` (`add_from_window`), with its new account folder made `0700` only once the rule
/// let it in, and before the table names it.
pub fn add(
    home: &Path,
    user_home: &Path,
    new: &NewProfile,
    new_account: bool,
    now: i64,
) -> Result<(), String> {
    let perfis_files = user_home.join(".config/perfis/raizes.tsv").exists();
    write_under_lock(home, now, |current| {
        let real = |path: &str| fs::canonicalize(path).ok().map(|p| p.display().to_string());
        let text = add_from_window(current, perfis_files, new, real)?;
        if new_account {
            // Not recursive: a folder that appeared since the check is an error too, never an
            // account taken over (review of #117).
            fs::DirBuilder::new()
                .private_mode(0o700)
                .create(&new.claude)
                .map_err(|e| match e.kind() {
                    io::ErrorKind::AlreadyExists => taken_account(&new.claude),
                    _ => format!("A conta nova não foi criada ({e})."),
                })?;
        }
        Ok(text)
    })
    .map(|_| ())
}

/// Under the lock: the table of now (one that breaks the rule set aside), the new text `next`
/// makes of it, and the atomic swap, `0600`; the text written, or why nothing was.
fn write_under_lock(
    home: &Path,
    now: i64,
    next: impl FnOnce(Option<&str>) -> Result<String, String>,
) -> Result<String, String> {
    let failed = |e: io::Error| format!("A tabela de perfis do Argos não foi gravada ({e}).");
    fs::DirBuilder::new()
        .recursive(true)
        .private_mode(0o700)
        .create(home)
        .map_err(failed)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .private_mode(0o600)
        .open(home.join(LOCK))
        .map_err(failed)?;
    // SAFETY: `flock` on a descriptor this function owns, kept open until it returns.
    if !crate::platform::lock(&lock, true) {
        return Err(failed(io::Error::last_os_error()));
    }
    let file = home.join(ARGOS_TABLE);
    let current = match fs::read_to_string(&file) {
        Ok(text) => match from_argos(&text) {
            Ok(_) => Some(text),
            Err(why) => {
                set_aside(home, &why, now);
                None
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("A tabela de perfis do Argos não abriu ({e}).")),
    };
    let text = next(current.as_deref())?;
    let tmp = home.join(format!(".{ARGOS_TABLE}.{}.tmp", std::process::id()));
    let wrote = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .private_mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
        .and_then(|()| crate::platform::set_mode(&tmp, 0o600))
        .and_then(|()| fs::rename(&tmp, &file));
    if let Err(e) = wrote {
        let _ = fs::remove_file(&tmp);
        return Err(failed(e));
    }
    // The folder too, so a power cut after the swap never brings back an empty table
    // (`pending_store` does the same; review of #112). The table is in place already: a folder
    // that does not sync is said, not a refusal (review of #112's second head).
    if let Err(e) = crate::platform::sync_dir(home) {
        eprintln!("argosd: a pasta do Argos não sincronizou depois da tabela de perfis ({e})");
    }
    drop(lock);
    Ok(text)
}

/// `argosd profiles`: the table written, laid out again, or None when there is none; one that
/// breaks the rule is its sentence, and stays where it is (the reader sets it aside).
pub fn shown(home: &Path) -> Result<Option<String>, String> {
    let text = match fs::read_to_string(home.join(ARGOS_TABLE)) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("A tabela de perfis do Argos não abriu ({e}).")),
    };
    from_argos(&text)?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut out = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    out.push('\n');
    Ok(Some(out))
}

/// "Nova" over a folder that is there: it would take that account's login, memory and mode.
fn taken_account(path: &str) -> String {
    format!("A pasta da conta nova já existe: {path}. Escolha \"Uma que já existe\".")
}

/// Who asks a profile of the window and is not the window.
pub const NOT_THE_WINDOW: &str = "Só a janela do Argos cria um perfil.";

impl crate::server::Daemon {
    /// "Novo perfil" (slice 3 part D): only the window, with the column terminal's lock first.
    /// The folders and an account that exists are read by their real path (review of #114: a
    /// root by a link never matches a session's folder); a new account is `~/.claude-<id>`.
    pub(crate) fn profile_create(
        &self,
        client: &crate::server::Client,
        asked: crate::terminal::Credentials<'_>,
        id: &str,
        rotulo: Option<String>,
        folders: &[String],
        conta: Option<&str>,
    ) -> Result<(), String> {
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let real = |path: &str| {
            fs::canonicalize(path)
                .ok()
                .filter(|p| p.is_dir())
                .map(|p| p.display().to_string())
        };
        let mut pastas: Vec<String> = Vec::new();
        for folder in folders {
            let path = real(folder).ok_or_else(|| format!("A pasta não existe: {folder}"))?;
            if !pastas.contains(&path) {
                pastas.push(path);
            }
        }
        let (claude, new_account) = match conta {
            Some(account) => (
                real(account).ok_or_else(|| format!("A conta escolhida não existe: {account}"))?,
                false,
            ),
            None => {
                let account = self.paths.user_home.join(format!(".claude-{id}"));
                if account.symlink_metadata().is_ok() {
                    return Err(taken_account(&account.display().to_string()));
                }
                (account.display().to_string(), true)
            }
        };
        let new = NewProfile {
            id: id.to_string(),
            rotulo,
            pastas,
            claude,
        };
        add(
            &self.paths.home,
            &self.paths.user_home,
            &new,
            new_account,
            crate::server::now(),
        )?;
        eprintln!("argosd: perfil {id} criado");
        let mut inner = crate::session::lock(&self.inner);
        self.changed(&mut inner);
        Ok(())
    }
}
