//! The centrals inside argos (spec §8.10, spec perfis §6 and §11): one per profile of the perfis
//! table, number 1, opened at start unless another central of that profile beats. When one falls
//! it stays closed, and only a request opens it again. A central lives one day: the first time it
//! rests after the morning, it gives way to a new one (`argos_core::morning`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use argos_core::launch::{CENTRAL_ROLE, Launch};
use argos_core::morning;
use argos_core::profile::ProfileTable;
use argos_core::registry::Record;

use argos_core::background::Hold;

use crate::server::{Daemon, Inner, now};
use crate::session::lock;
use crate::terminal;
use crate::worker_stop::{gave_up, hold_of};

pub const ITERM_OPEN: &str = "A central do iTerm está aberta; feche-a antes.";
/// The reply for a central whose profile left the perfis table: resumed, it would be a second
/// central of the default, whose folder it now falls under (spec perfis §11).
pub const CENTRAL_GONE: &str =
    "O perfil desta central saiu da tabela de perfis; ela não abre mais.";
/// The reply with no perfis table: no profile is known, so no central opens (spec perfis §11).
pub const NO_TABLE: &str =
    "Sem a tabela de perfis (~/.config/perfis/raizes.tsv), nenhuma central abre.";
/// The reply while a central argos started lives on outside it: its Claude Code of an earlier
/// life of argosd, or one that moved into Claude Code's own background process (its remote
/// control), which a restart does not end. A second central would hear every request of the Mesa
/// too (the restart of 08/11).
pub const CENTRAL_ELSEWHERE: &str =
    "A central de antes segue aberta fora do argos; feche-a lá antes.";
/// The reply while what holds a central is only its own conversation in Claude Code's background
/// process (30/11, 15:20): argos stops it there (`worker_stop`), and the new central opens once it
/// is gone. Nothing of his is open on it, so nothing tells him to close it.
pub const CENTRAL_STOPPING: &str = "A central de antes seguia no fundo do Claude Code; o argos a está parando e abre a nova assim que ela sair.";

/// The reply once argos gave up stopping the central's own worker (`worker_stop::STOP_TRIES`
/// failures in a row): the `claude stop` is his.
pub fn central_stop_failed(short: &str) -> String {
    format!(
        "A central de antes segue no fundo do Claude Code, e o argos não conseguiu pará-la; pare-a com `claude stop {short}`."
    )
}
/// The reply of a background process started with `ARGOS_CENTRAL=off` (development).
pub const CENTRAL_OFF: &str = "Este processo de fundo não abre a central (ARGOS_CENTRAL=off).";

/// A heartbeat this recent says the central lives (`ALIVE_FOR` in `plugins/leitura/hooks/central.js`).
const ALIVE_FOR_MS: i64 = 90_000;

/// How long (seconds) a central told `/exit` for a new day has to close before it is hung up.
const RENEW_WAIT: i64 = 30;

/// Local time minus UTC at `now`, in seconds, as this Mac's time zone says; 0 if it cannot say.
pub fn utc_offset(now: i64) -> i64 {
    crate::platform::utc_offset(now)
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Whether a central's heartbeat (the text of `~/.cache/central/alive`) says another central
/// lives: `at` in milliseconds no more than 90 s before `now_ms`, not `"ended": true` (the test of
/// `plugins/leitura/bin/central` and `centralClosed` in its loop), and later than `own_until_ms`.
///
/// argos's own central writes the same file, and the beat names no writer. A beat from up to
/// `own_until_ms` is that central's, which is gone: while it was open no other central could
/// open (`bin/central` and argosd both refuse while a beat is fresh), and a hung-up Claude Code
/// may never write `"ended": true`.
pub fn heartbeat_alive(text: &str, now_ms: i64, own_until_ms: Option<i64>) -> bool {
    let Ok(heard) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let ended = heard.get("ended").and_then(serde_json::Value::as_bool) == Some(true);
    let at = heard.get("at").and_then(serde_json::Value::as_f64);
    !ended
        && at.is_some_and(|at| {
            at.is_finite()
                && now_ms as f64 - at <= ALIVE_FOR_MS as f64
                && own_until_ms.is_none_or(|own| at > own as f64)
        })
}

/// The files a profile's central beats in: its own, and for the default also the old one, which the
/// mod and `bin/central` still write for one version (spec perfis §6).
pub fn alive_paths(dir: &Path, profile: &str, is_default: bool) -> Vec<PathBuf> {
    let mut paths = vec![dir.join(profile).join("alive")];
    if is_default {
        paths.push(dir.join("alive"));
    }
    paths
}

/// Whether another central of this profile beats right now (the iTerm one, or one an earlier
/// argos left).
pub fn central_alive(
    dir: &Path,
    profile: &str,
    is_default: bool,
    own_until_ms: Option<i64>,
) -> bool {
    alive_paths(dir, profile, is_default).iter().any(|path| {
        fs::read_to_string(path).is_ok_and(|text| heartbeat_alive(&text, now_ms(), own_until_ms))
    })
}

/// Whether a record is the central of `profile`: by its folder's profile in the table, and the
/// default's also by its folder, because a profile that left the table falls under the default and
/// its central must never count as the default's (spec perfis §11).
pub(crate) fn mine(table: &ProfileTable, profile: &str, default_folder: &str, r: &Record) -> bool {
    r.central
        && r.profile_in(table) == profile
        && (profile != table.default_id()
            || r.cwd.trim_end_matches('/') == default_folder.trim_end_matches('/'))
}

/// Whether a central belongs to no profile of `table` any more.
pub(crate) fn gone(table: &ProfileTable, default_folder: &str, r: &Record) -> bool {
    r.central
        && !table
            .views(&BTreeMap::new())
            .iter()
            .any(|v| mine(table, &v.id, default_folder, r))
}

/// The profiles of `table` with no central record and not yet `tried` with this table.
pub(crate) fn missing(
    table: &ProfileTable,
    default_folder: &str,
    records: &[Record],
    tried: &BTreeSet<String>,
) -> Vec<String> {
    table
        .views(&BTreeMap::new())
        .into_iter()
        .map(|v| v.id)
        .filter(|id| !tried.contains(id))
        .filter(|id| !records.iter().any(|r| mine(table, id, default_folder, r)))
        .collect()
}

/// Up to when (milliseconds) a beat may be the one a central of argos left: the end of the second
/// it closed in (`closed_at` is in seconds; a restart closes it at the new start, after the old
/// process and its central died), or now while the registry has it open (its process is going),
/// or later, when its Claude Code lived on outside argos until then (`left_until`). None when
/// argos never had that central.
pub(crate) fn own_beats_until(inner: &Inner, central: impl Fn(&Record) -> bool) -> Option<i64> {
    let central = inner.registry.records.iter().find(|r| central(r))?;
    let own = central.closed_at.map_or_else(now_ms, |at| (at + 1) * 1000);
    Some(
        inner
            .left_until
            .get(&central.key)
            .map_or(own, |&left| left.max(own)),
    )
}

/// The role of a central whose profile names none: the one the person approved as version zero on
/// 24/11 (`assets/central.md`), with no duck-os, desk session, routines or client rules.
const BUILT_IN_ROLE: &str = include_str!("../assets/central.md");

/// The built-in role as a file Claude Code can read (`--append-system-prompt-file`), `0600`,
/// written again only when it differs, by an atomic swap.
fn built_in_role(home: &Path) -> std::io::Result<PathBuf> {
    use crate::platform::PrivateMode;
    use std::io::Write;
    let file = home.join("central.md");
    if fs::read_to_string(&file).is_ok_and(|text| text == BUILT_IN_ROLE) {
        return Ok(file);
    }
    // One temp file per write, not per process: two threads of argosd may write it at once
    // (review of #116).
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = home.join(format!(".central.md.{}.{n}.tmp", std::process::id()));
    let wrote = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .private_mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(BUILT_IN_ROLE.as_bytes()))
        .and_then(|()| fs::rename(&tmp, &file));
    if let Err(e) = wrote {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(file)
}

impl Daemon {
    /// Whether `r` is the central of the profile its folder is in.
    pub(crate) fn is_central(&self, table: &ProfileTable, r: &Record) -> bool {
        let profile = r.profile_in(table);
        self.central_folder(table, table.default_id())
            .is_some_and(|default_folder| mine(table, profile, &default_folder, r))
    }

    /// The folder a profile's central is born in: its first root, or the workspace for a profile
    /// with none (the default, until perfis slice 5 writes its root). None for a profile the table
    /// does not have.
    fn central_folder(&self, table: &ProfileTable, profile: &str) -> Option<String> {
        table
            .views(&BTreeMap::new())
            .into_iter()
            .find(|v| v.id == profile)
            .map(|v| {
                v.root
                    .unwrap_or_else(|| self.paths.workspace.to_string_lossy().into_owned())
            })
    }

    /// The file of a profile's central role (slice 3 part C): with the Argos's table, the one its
    /// `papel_central` names, or the role argosd carries (`assets/central.md`, written to
    /// `<home>/central.md`); with the perfis files, None: the role of today, `CENTRAL_ROLE` in the
    /// home.
    pub(crate) fn role_of(&self, profile: &str) -> Option<String> {
        let json = crate::profiles::argos_text(&self.paths.home)?;
        argos_core::profile::from_argos(&json).ok()?;
        argos_core::profile::central_role(&json, profile).or_else(|| {
            built_in_role(&self.paths.home)
                .map(|p| p.display().to_string())
                .map_err(|e| eprintln!("argosd: o papel embutido da central não foi gravado ({e})"))
                .ok()
        })
    }

    /// Why no central of `profile` opens with no written role: it would exit at birth with
    /// nothing said.
    fn no_role(&self, profile: &str) -> Option<String> {
        let role = self
            .role_of(profile)
            .map_or_else(|| self.paths.user_home.join(CENTRAL_ROLE), PathBuf::from);
        (!role.is_file()).then(|| format!("O papel da central não está em {}.", role.display()))
    }

    /// Why a central's record may not open now: the central is off, there is no table, no written
    /// role, its profile left the table, or another central of its profile beats. None: it may.
    pub(crate) fn central_blocked(&self, inner: &Inner, r: &Record) -> Option<String> {
        if !self.paths.central {
            return Some(CENTRAL_OFF.into());
        }
        let Some(table) = self.profile_table() else {
            return Some(NO_TABLE.into());
        };
        if let Some(why) = self.no_role(r.profile_in(&table)) {
            return Some(why);
        }
        let default_folder = self.central_folder(&table, table.default_id())?;
        if gone(&table, &default_folder, r) {
            return Some(CENTRAL_GONE.into());
        }
        match hold_of(inner, r) {
            Hold::Free => {}
            Hold::Stop(ids) => {
                return Some(gave_up(inner, &ids).map_or_else(
                    || CENTRAL_STOPPING.into(),
                    |short| central_stop_failed(&short),
                ));
            }
            Hold::Wait => return Some(CENTRAL_ELSEWHERE.into()),
        }
        let is_default = mine(&table, table.default_id(), &default_folder, r);
        let profile = r.profile_in(&table);
        central_alive(
            &self.paths.central_dir,
            profile,
            is_default,
            own_beats_until(inner, |x| x.key == r.key),
        )
        .then(|| ITERM_OPEN.into())
    }

    /// Whether a central's profile left the table: then it may leave the rail. Never with no
    /// table, which may be missing for a moment.
    pub(crate) fn central_gone(&self, r: &Record) -> bool {
        let Some(table) = self.profile_table() else {
            return false;
        };
        let Some(default_folder) = self.central_folder(&table, table.default_id()) else {
            return false;
        };
        gone(&table, &default_folder, r)
    }

    /// At start: every profile's central opens, unless another one of it beats. A central of an
    /// earlier life opens again, as after a restart.
    pub(crate) fn central_at_start(&self) {
        // With a pause on, the centrals wait for his resume, which opens them first; with a
        // drain, for the start after the bootout.
        if lock(&self.inner).opens_wait() {
            return;
        }
        let Some(table) = self.profile_table() else {
            eprintln!("argosd: {NO_TABLE}");
            return;
        };
        let ids: Vec<String> = table
            .views(&BTreeMap::new())
            .into_iter()
            .map(|v| v.id)
            .collect();
        {
            let mut inner = lock(&self.inner);
            inner.central_tried = ids.iter().cloned().collect();
            inner.central_table = Some(table);
        }
        for id in ids {
            self.open_logged(&id);
        }
    }

    /// The centrals a new table asks for: of a profile that has none, once per table. A central
    /// that fell has its record and stays closed.
    pub(crate) fn open_missing_centrals(&self) {
        if !self.paths.central || lock(&self.inner).opens_wait() {
            return;
        }
        let Some(table) = self.profile_table() else {
            return;
        };
        let Some(default_folder) = self.central_folder(&table, table.default_id()) else {
            return;
        };
        let wanted = {
            let mut inner = lock(&self.inner);
            self.drop_gone_centrals(&mut inner, &table, &default_folder);
            if inner.central_table.as_ref() != Some(&table) {
                inner.central_table = Some(table.clone());
                inner.central_tried.clear();
            }
            let wanted = missing(
                &table,
                &default_folder,
                &inner.registry.records,
                &inner.central_tried,
            );
            inner.central_tried.extend(wanted.iter().cloned());
            wanted
        };
        for id in wanted {
            self.open_logged(&id);
        }
    }

    /// A closed central whose profile left the table leaves the rail: the window hides centrals in
    /// the list, and the default's rail, where it now falls, would hold one more hidden row. Its
    /// column terminal goes with it, running a command or not (hung up, never dropped:
    /// `terminal::hang_up`): with its row hidden, nobody could see or stop what it runs.
    fn drop_gone_centrals(&self, inner: &mut Inner, table: &ProfileTable, default_folder: &str) {
        let gone: Vec<(String, Option<String>)> = inner
            .registry
            .records
            .iter()
            .filter(|r| r.closed_at.is_some() && gone(table, default_folder, r))
            .map(|r| (r.key.clone(), r.claude_session_id.clone()))
            .collect();
        let mut left = false;
        for (key, conversation) in gone {
            if inner.registry.dismiss(&key, true).is_ok() {
                inner.sessions.remove(&key);
                inner.activity.remove(&key);
                inner.title_seen.remove(&key);
                terminal::hang_up(&inner.terminals, &key);
                self.pause_forget(inner, &key);
                self.pages_forget(inner, &key, conversation.as_deref());
                eprintln!("argosd: a central {key} saiu do trilho: o perfil dela saiu da tabela");
                left = true;
            }
        }
        if left {
            self.changed(inner);
        }
    }

    fn open_logged(&self, id: &str) {
        match self.open_central(Some(id)) {
            Ok(_) => {}
            Err(e) if e == ITERM_OPEN => {
                eprintln!("argosd: a central de {id} bate em outro lugar; a do argos fica fechada");
            }
            Err(e) if e == CENTRAL_STOPPING => {
                eprintln!(
                    "argosd: a central de {id} de antes seguia no fundo do Claude Code; o argos a para, e a nova abre quando ela sair"
                );
            }
            Err(e) if e == CENTRAL_ELSEWHERE => {
                eprintln!(
                    "argosd: a central de {id} de antes segue viva fora do argos; a nova espera ela fechar"
                );
            }
            Err(e) => eprintln!("argosd: a central de {id} não abriu ({e})"),
        }
    }

    /// A profile's central once it is open here (none: the default's): born, or opened again
    /// after a fall, with `CLAUDE_CENTRAL=1 claude -n central --allowedTools SendMessage` in the
    /// profile's folder, where the shell picks its account. Refused while another central of the
    /// profile beats, and with no table.
    pub(crate) fn open_central(&self, profile: Option<&str>) -> Result<String, String> {
        if !self.paths.central {
            return Err(CENTRAL_OFF.into());
        }
        let Some(table) = self.profile_table() else {
            return Err(NO_TABLE.into());
        };
        let profile = profile.unwrap_or(table.default_id()).to_string();
        if let Some(why) = self.no_role(&profile) {
            return Err(why);
        }
        let default_folder = self
            .central_folder(&table, table.default_id())
            .expect("the default is a profile of its table");
        let Some(folder) = self.central_folder(&table, &profile) else {
            return Err(format!("Perfil desconhecido: {profile}"));
        };
        let is_default = profile == table.default_id();
        let is_mine = |r: &Record| mine(&table, &profile, &default_folder, r);
        let mut inner = lock(&self.inner);
        if let Some(r) = inner.registry.records.iter().find(|r| is_mine(r))
            && r.closed_at.is_none()
            && inner.sessions.get(&r.key).is_some_and(|s| s.is_open())
        {
            return Ok(r.key.clone());
        }
        if let Some(r) = inner.registry.records.iter().find(|r| is_mine(r)).cloned() {
            match hold_of(&inner, &r) {
                Hold::Free => {}
                Hold::Stop(ids) => {
                    self.stop_workers(&mut inner, &r, &ids);
                    inner.central_waiting.insert(profile.clone());
                    return Err(gave_up(&inner, &ids).map_or_else(
                        || CENTRAL_STOPPING.into(),
                        |short| central_stop_failed(&short),
                    ));
                }
                Hold::Wait => {
                    inner.central_waiting.insert(profile.clone());
                    return Err(CENTRAL_ELSEWHERE.into());
                }
            }
        }
        if central_alive(
            &self.paths.central_dir,
            &profile,
            is_default,
            own_beats_until(&inner, is_mine),
        ) {
            return Err(ITERM_OPEN.into());
        }
        let born = uuid::Uuid::new_v4().to_string();
        let r = inner
            .registry
            .ensure_central(born, &folder, now(), is_mine)
            .clone();
        // Where its folder is the root of several profiles, the record says whose central it is.
        if r.profile_in(&table) != profile {
            inner.registry.set_profile(&r.key, Some(profile.clone()));
        }
        let new = !inner.sessions.contains_key(&r.key) && r.closed_at.is_none();
        if r.closed_at.is_some() {
            let _ = inner.registry.reopen(&r.key);
        }
        let started = if Path::new(&folder).is_dir() {
            let role = self.role_of(&profile);
            self.launch(
                &mut inner,
                &r.key,
                &Launch::Central {
                    role: role.as_deref(),
                },
                &folder,
                true,
            )
        } else {
            Err(format!("A pasta não existe: {folder}"))
        };
        if let Err(e) = started {
            if new {
                inner.registry.records.retain(|x| x.key != r.key);
            } else if let Some(back) = inner.registry.records.iter_mut().find(|x| x.key == r.key) {
                back.closed_at = r.closed_at.or(Some(now()));
            }
            self.changed(&mut inner);
            return Err(e);
        }
        eprintln!("argosd: a central de {profile} abriu (sessão {})", r.number);
        self.changed(&mut inner);
        Ok(r.key)
    }

    /// The centrals that wait for one of argos alive outside it: once that one is gone (it
    /// closed, or its process died), the new one opens, and the beats the old one left until now
    /// count as the line's own.
    pub(crate) fn open_waiting_centrals(&self) {
        let free: Vec<String> = {
            let mut inner = lock(&self.inner);
            if inner.central_waiting.is_empty() || inner.opens_wait() {
                return;
            }
            let Some(table) = self.profile_table() else {
                return;
            };
            let Some(default_folder) = self.central_folder(&table, table.default_id()) else {
                return;
            };
            let waiting: Vec<String> = inner.central_waiting.iter().cloned().collect();
            let mut free = Vec::new();
            for profile in waiting {
                let central = inner
                    .registry
                    .records
                    .iter()
                    .find(|r| mine(&table, &profile, &default_folder, r))
                    .cloned();
                if let Some(r) = central {
                    match hold_of(&inner, &r) {
                        Hold::Free => {}
                        // Its own conversation in a worker: stopped when due, and waited for.
                        Hold::Stop(ids) => {
                            self.stop_workers(&mut inner, &r, &ids);
                            continue;
                        }
                        Hold::Wait => continue,
                    }
                    inner.left_until.insert(r.key, now_ms());
                }
                inner.central_waiting.remove(&profile);
                free.push(profile);
            }
            free
        };
        for profile in free {
            self.open_logged(&profile);
        }
    }

    /// A new day for the centrals. A central born before this morning that rests, with nobody
    /// typing into it, is told `/exit`, by the same guard as `/rename`. Once it closed it opens
    /// again in its line, number 1, with a new conversation. One that does not close within
    /// `RENEW_WAIT` is hung up. One he opened again himself in the meantime is left alone.
    pub(crate) fn renew_centrals(&self) {
        let Some(day) = self.paths.central_morning else {
            return;
        };
        // An `/exit` typed into a stopped process would be read on the way back: the new day
        // waits for the resume, and a drain's restart brings the day anyway.
        if lock(&self.inner).opens_wait() {
            return;
        }
        // A post's occupant is reborn too (slice 3.5, part E): the sessions named for a sector's
        // post, in that post's profile. A task never is.
        let occupants = self.occupants();
        let table = self.profile_table();
        let is_post = |r: &Record| {
            occupants
                .get(&r.name)
                .is_some_and(|o| table.as_ref().is_some_and(|t| r.profile_in(t) == o.profile))
        };
        let now = now();
        let offset = utc_offset(now);
        let mut tell = Vec::new();
        let mut hang_up = Vec::new();
        let mut reopen = Vec::new();
        {
            let mut inner = lock(&self.inner);
            let centrals: Vec<Record> = inner
                .registry
                .records
                .iter()
                .filter(|r| (r.central && self.paths.central) || (!r.central && is_post(r)))
                .cloned()
                .collect();
            for r in centrals {
                let session = inner.sessions.get(&r.key).cloned();
                let born = inner.born.get(&r.key).copied();
                if let Some(&told) = inner.renewing.get(&r.key) {
                    if r.closed_at.is_some() {
                        inner.renewing.remove(&r.key);
                        let profile = table.as_ref().map(|t| r.profile_in(t).to_string());
                        reopen.push((r.central, r.key.clone(), profile));
                    } else if born.is_some_and(|b| b > told) {
                        inner.renewing.remove(&r.key);
                    } else if now - told >= RENEW_WAIT {
                        hang_up.extend(session);
                    }
                    continue;
                }
                let (Some(session), Some(born)) = (session, born) else {
                    continue;
                };
                if r.closed_at.is_some() || !session.is_open() {
                    continue;
                }
                let activity = inner.activity.get(&r.key).map(|(a, _)| *a);
                let since = inner.since.get(&r.key).copied();
                if morning::renew(
                    born,
                    now,
                    offset,
                    day,
                    activity,
                    since,
                    session.last_input(),
                ) {
                    tell.push((r.key, r.number, session));
                }
            }
        }
        for (key, number, session) in tell {
            if session.type_command("/exit") {
                lock(&self.inner).renewing.insert(key, now);
                eprintln!("argosd: a sessão {number} dá lugar a uma nova: é outro dia");
            }
        }
        for session in hang_up {
            session.kill();
        }
        for (central, key, profile) in reopen {
            if !central {
                self.reopen_post(&key);
            } else if let Some(profile) = &profile {
                self.open_logged(profile);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heartbeat_says_whether_a_central_lives() {
        let now = 1_793_234_209_203;
        let alive = |text: &str| heartbeat_alive(text, now, None);
        assert!(alive(&format!("{{\"at\":{now},\"ended\":false}}")));
        assert!(alive(&format!("{{\"at\":{}}}", now - 90_000)));
        assert!(!alive(&format!("{{\"at\":{}}}", now - 90_001)));
        assert!(!alive(&format!("{{\"at\":{now},\"ended\":true}}")));
        assert!(!alive("{\"ended\":false}"));
        assert!(!alive("{\"at\":\"agora\"}"));
        assert!(!alive("not json"));
        assert!(!alive(""));
    }

    #[test]
    fn a_beat_of_argos_own_central_is_not_another_central() {
        let now = 1_793_234_209_203;
        let beat = format!("{{\"at\":{},\"ended\":false}}", now - 5_000);
        assert!(!heartbeat_alive(&beat, now, Some(now - 5_000)));
        assert!(!heartbeat_alive(&beat, now, Some(now)));
        assert!(heartbeat_alive(&beat, now, Some(now - 5_001)));
    }
}
