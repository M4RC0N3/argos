//! Pausing every session at once, and taking them back where they stopped (`argos_core::pause`).
//! A row with something under way is frozen: SIGSTOP down its process tree, parents first; a row
//! at rest gets `/exit` by the sleep path and closes, losing nothing. The resume continues the
//! frozen rows at once, children first, and sends the closed ones through the waves. Only the
//! window pauses and resumes, with the column terminal's lock.
//!
//! What a pause stopped is on disk before it is stopped: `home/paused.json`, private, replaced
//! whole, holds every stopped process with its start time, so a fall of argosd never leaves a
//! process stopped that the next start does not know. That start continues each one whose start
//! is still the one kept (its hang-up was only pending, and it goes), and the pause goes on with
//! its rows closed, until he resumes.

#[cfg(unix)]
use std::collections::HashSet;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use argos_core::janus::Activity;
#[cfg(unix)]
use argos_core::pause::Fate;
use argos_core::pause::{self, Frozen, Paused};
use argos_core::proto::{self, Message, PausedAs};
use argos_core::sleep::Late;

use crate::platform::PrivateMode;
use crate::server::{Client, Daemon, Inner, now};
use crate::session::{Session, lock};
use crate::terminal::{self, Credentials};

/// The sender a frozen row's note on the way back is signed with.
const NOTE_FROM: &str = "Argos";

/// A pause that holds, in memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PauseState {
    /// When he paused (Unix seconds).
    pub(crate) at: i64,
    /// The frozen rows, each with the processes stopped, in the order they were stopped.
    pub(crate) frozen: BTreeMap<String, Frozen>,
    /// The rows told `/exit` by the pause, with when and his last key then; once each exits it
    /// is `closed`.
    pub(crate) closing: BTreeMap<String, (i64, Option<std::time::Instant>)>,
    /// The rows the pause closed, which the resume sends through the waves.
    pub(crate) closed: BTreeSet<String>,
    /// He resumed while some rows were still closing: nothing holds any more, and each of those
    /// goes into the waves once it exits.
    pub(crate) resumed: bool,
    /// Lived through a start of argosd: the resume opens the centrals and the chiefs of the
    /// sectors left on as that start would have.
    pub(crate) from_start: bool,
}

impl PauseState {
    /// The file: a row still closing counts as closed, since its process runs and the hang-up of a
    /// fall takes it.
    fn to_file(&self) -> Paused {
        Paused {
            v: pause::VERSION,
            at: self.at,
            frozen: self.frozen.values().cloned().collect(),
            closed: self
                .closed
                .iter()
                .chain(self.closing.keys())
                .cloned()
                .collect(),
        }
    }

    fn empty(&self) -> bool {
        self.frozen.is_empty() && self.closing.is_empty() && self.closed.is_empty()
    }

    /// Whether the window sees a pause: one he has not resumed.
    fn holds(&self) -> bool {
        !self.resumed
    }
}

#[derive(Default)]
pub(crate) struct Pause {
    pub(crate) state: Option<PauseState>,
    /// Whether `paused.json` may be written: not when it was there and could not be read.
    writable: bool,
    /// What the file held when argosd came up, whole or salvaged, until `pause_at_start`.
    found: Option<Paused>,
    /// Rows that closed after he resumed, for the waves at the next tick.
    requeue: Vec<String>,
}

fn path(home: &Path) -> PathBuf {
    home.join("paused.json")
}

/// Whether a pause is on disk under `home`.
pub(crate) fn on_disk(home: &Path) -> bool {
    path(home).exists()
}

/// What a restart of argosd hears while a pause is on disk and argosd `running` (`argosd upgrade`,
/// the app's update item): a stopped tree would outlive it with only its hang-up pending, and the
/// resume comes first. Any file there counts, one that does not read too. With argosd gone, the
/// restart is the way out: its start continues what the pause stopped.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn restart_refusal(home: &Path, running: bool) -> Option<&'static str> {
    (running && on_disk(home)).then_some(pause::RESTART_REFUSED)
}

/// What removing Argos from the window hears while a pause is on disk, argosd alive or not: no
/// start follows a removal to continue what the pause stopped, so a stopped tree would stay
/// stopped (as `make uninstall` refuses).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn remove_refusal(home: &Path) -> Option<&'static str> {
    on_disk(home).then_some(pause::REMOVE_REFUSED)
}

impl Pause {
    /// From `home`: nothing and writable with no file; one that does not read whole is set aside
    /// as `paused.json.bad-<unix>`, and what can be salvaged of it is kept, so no process it
    /// stopped stays stopped; one that cannot be read stays and is never written over.
    pub(crate) fn load(home: &Path, now: i64) -> Pause {
        let file = path(home);
        let text = match fs::read(&file) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Pause {
                    writable: true,
                    ..Pause::default()
                };
            }
            Err(e) => {
                eprintln!("argosd: a pausa não abriu ({e}); o arquivo fica onde está");
                return Pause::default();
            }
        };
        match Paused::from_json(&text) {
            Ok(found) => Pause {
                writable: true,
                found: Some(found),
                ..Pause::default()
            },
            Err(_) => {
                let aside = home.join(format!("paused.json.bad-{now}"));
                let writable = fs::rename(&file, &aside).is_ok();
                if writable {
                    eprintln!("argosd: a pausa não leu; ficou em {}", aside.display());
                } else {
                    eprintln!("argosd: a pausa não leu e não saiu do lugar");
                }
                Pause {
                    writable,
                    found: pause::lenient(&text, now),
                    ..Pause::default()
                }
            }
        }
    }

    /// The pause to `paused.json`, or the file gone when nothing holds: once he resumed, nothing
    /// it named is stopped any more, and a fall must not bring the pause back.
    pub(crate) fn save(&self, home: &Path) -> io::Result<()> {
        if !self.writable {
            return Err(io::Error::other("o arquivo da pausa não pode ser gravado"));
        }
        let Some(state) = self.state.as_ref().filter(|s| s.holds()) else {
            return match fs::remove_file(path(home)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => crate::platform::sync_dir(home),
            };
        };
        let tmp = home.join("paused.json.tmp");
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .private_mode(0o600)
            .open(&tmp)?;
        file.write_all(state.to_file().to_json().as_bytes())?;
        file.sync_all()?;
        drop(file);
        crate::platform::set_mode(&tmp, 0o600)?;
        fs::rename(&tmp, path(home))?;
        crate::platform::sync_dir(home)
    }

    /// Saved, with a line in the log when it was not.
    fn keep(&self, home: &Path) {
        if let Err(e) = self.save(home) {
            eprintln!("argosd: a pausa não foi gravada ({e})");
        }
    }
}

/// A signal of the pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) enum Sig {
    Stop,
    Cont,
}

/// Sends `sig` to `pid`, only to a pid above 1 that fits a `pid_t` (`pause::signalable`): every
/// signal of the pause goes through here. False when nothing was sent.
pub(crate) fn signal(pid: u32, sig: Sig) -> bool {
    let Some(pid) = pause::signalable(pid) else {
        return false;
    };
    #[cfg(unix)]
    {
        let sig = match sig {
            Sig::Stop => libc::SIGSTOP,
            Sig::Cont => libc::SIGCONT,
        };
        // SAFETY: kill(2) to one process, a pid above 1 (never a group, never every process).
        unsafe { libc::kill(pid, sig) == 0 }
    }
    #[cfg(not(unix))]
    {
        let _ = (pid, sig);
        false
    }
}

/// A row to freeze: its key, the roots of its trees, and whether it is told where it was.
#[cfg(unix)]
pub(crate) type FreezeRow = (String, Vec<u32>, bool);

/// What one pass adds for a row: its key, whether it is told where it was, and each new process
/// with its start.
#[cfg(unix)]
type Recorded<'a> = (&'a str, bool, Vec<(u32, i64)>);

/// Why nothing more froze.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unfrozen {
    /// The table of processes did not read (`ps` did not answer): no tree is known.
    NoTable,
    /// `paused.json` could not be written: nothing is stopped without its record.
    NotKept,
}

#[cfg(unix)]
impl Unfrozen {
    pub(crate) fn said(self) -> &'static str {
        match self {
            Unfrozen::NoTable => pause::NO_PROCESSES,
            Unfrozen::NotKept => pause::NOT_KEPT,
        }
    }
}

/// Stops `rows`, in two passes, each over a table of processes `read` gives, with what stays
/// outside (Claude Code's daemon and its workers) found by `outside_of` in that same table; the
/// second pass stops what was born after the first (a hook). In each pass every new process is
/// recorded with its start and the file written once (`save`), before any signal of that pass: a
/// fall in between leaves a record with no process stopped, never a process stopped with no
/// record. A process that is gone (no start), or not signalable, is left out.
///
/// With no table for the first pass, nothing stops (`NoTable`); with none for the second, the
/// first stands. A write that fails stops nothing of its pass and takes its processes off the
/// record (`NotKept`); what earlier passes stopped is the caller's to continue. `Ok` names the
/// rows that froze nothing (their process is not in the table): they are not counted frozen.
#[cfg(unix)]
pub(crate) fn freeze_all(
    pause: &mut Pause,
    rows: &[FreezeRow],
    mut read: impl FnMut() -> Option<pause::Table>,
    outside_of: impl Fn(&pause::Table) -> HashSet<u32>,
    started: impl Fn(u32) -> Option<i64>,
    mut save: impl FnMut(&Pause) -> io::Result<()>,
    mut send: impl FnMut(u32, Sig) -> bool,
) -> Result<Vec<String>, Unfrozen> {
    if pause.state.is_none() {
        return Err(Unfrozen::NotKept);
    }
    // An all-idle pause asks nothing of `ps`, and a `ps` that does not answer cannot fail it.
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    for pass in 0..2 {
        let Some(table) = read() else {
            if pass == 0 {
                return Err(Unfrozen::NoTable);
            }
            break;
        };
        let outside = outside_of(&table);
        let mut new: Vec<Recorded<'_>> = Vec::new();
        {
            let state = pause.state.as_ref().expect("checked above");
            for (key, roots, note) in rows {
                let known: HashSet<u32> = state
                    .frozen
                    .get(key)
                    .map(|f| f.procs.iter().map(|(p, _)| *p).collect())
                    .unwrap_or_default();
                let mut add: Vec<(u32, i64)> = Vec::new();
                for &root in roots {
                    // A worker is outside every other tree, and the root of its own.
                    let mut out = outside.clone();
                    out.remove(&root);
                    for pid in pause::freeze_order(root, &table, &out) {
                        if known.contains(&pid)
                            || add.iter().any(|(p, _)| *p == pid)
                            || pause::signalable(pid).is_none()
                        {
                            continue;
                        }
                        if let Some(at) = started(pid) {
                            add.push((pid, at));
                        }
                    }
                }
                if !add.is_empty() {
                    new.push((key, *note, add));
                }
            }
        }
        if new.is_empty() {
            continue;
        }
        let state = pause.state.as_mut().expect("checked above");
        for (key, note, add) in &new {
            let entry = state
                .frozen
                .entry(key.to_string())
                .or_insert_with(|| Frozen {
                    key: key.to_string(),
                    note: *note,
                    procs: Vec::new(),
                });
            entry.note |= *note;
            entry.procs.extend(add.iter().copied());
        }
        if save(pause).is_err() {
            let state = pause.state.as_mut().expect("checked above");
            for (key, _, add) in &new {
                if let Some(entry) = state.frozen.get_mut(*key) {
                    entry.procs.retain(|p| !add.contains(p));
                    if entry.procs.is_empty() {
                        state.frozen.remove(*key);
                    }
                }
            }
            return Err(Unfrozen::NotKept);
        }
        for (_, _, add) in &new {
            for &(pid, _) in add {
                send(pid, Sig::Stop);
            }
        }
    }
    let state = pause.state.as_mut().expect("checked above");
    let mut left = Vec::new();
    for (key, _, _) in rows {
        if state.frozen.get(key).is_none_or(|f| f.procs.is_empty()) {
            state.frozen.remove(key);
            left.push(key.clone());
        }
    }
    Ok(left)
}

/// Continues every frozen row and forgets them: what a pause that could not be kept undoes. How
/// many processes went on.
#[cfg(unix)]
pub(crate) fn thaw_all(pause: &mut Pause, started: impl Fn(u32) -> Option<i64>) -> usize {
    pause.state.as_mut().map_or(0, |state| {
        std::mem::take(&mut state.frozen)
            .values()
            .map(|f| thaw(f, &started))
            .sum()
    })
}

/// Continues only `keys` and takes them out of the pause, which holds for the rest: a spared row
/// that could not freeze runs, outside it, as it really is. How many processes went on.
#[cfg(unix)]
pub(crate) fn release_rows(
    pause: &mut Pause,
    keys: &[String],
    started: impl Fn(u32) -> Option<i64>,
) -> usize {
    let Some(state) = pause.state.as_mut() else {
        return 0;
    };
    keys.iter()
        .filter_map(|k| state.frozen.remove(k))
        .map(|f| thaw(&f, &started))
        .sum()
}

/// Continues what a frozen row stopped, children first: only a process whose start is still the
/// one kept, so a pid another process took is never touched.
pub(crate) fn thaw(f: &Frozen, started: &impl Fn(u32) -> Option<i64>) -> usize {
    let same: Vec<u32> = f
        .procs
        .iter()
        .filter(|&&(pid, at)| started(pid) == Some(at))
        .map(|&(pid, _)| pid)
        .collect();
    pause::thaw_order(&same)
        .into_iter()
        .filter(|&pid| signal(pid, Sig::Cont))
        .count()
}

impl Inner {
    /// The row is in the pause, frozen, told `/exit` by it, or closed by it.
    pub(crate) fn is_paused(&self, key: &str) -> bool {
        self.pause.state.as_ref().is_some_and(|s| {
            s.frozen.contains_key(key) || s.closing.contains_key(key) || s.closed.contains(key)
        })
    }

    /// Its process tree is stopped: nothing may reach its terminal.
    pub(crate) fn is_frozen(&self, key: &str) -> bool {
        self.pause
            .state
            .as_ref()
            .is_some_and(|s| s.frozen.contains_key(key))
    }

    /// A pause he has not resumed holds: what types into rows and opens them waits.
    pub(crate) fn pause_holds(&self) -> bool {
        self.pause.state.as_ref().is_some_and(PauseState::holds)
    }

    /// How the rail shows the row in the pause.
    pub(crate) fn paused_as(&self, key: &str, open: bool) -> Option<PausedAs> {
        let s = self.pause.state.as_ref()?;
        if s.frozen.contains_key(key) || s.closing.contains_key(key) {
            Some(PausedAs::Frozen)
        } else if !open && s.closed.contains(key) {
            Some(PausedAs::Closed)
        } else {
            None
        }
    }
}

/// `hh:mm` of `at`, local.
fn hhmm(at: i64) -> String {
    let stamp = argos_core::front::stamp(at, crate::central::utc_offset(at));
    stamp.split_at(stamp.len().saturating_sub(5)).1.to_string()
}

fn band(state: &PauseState) -> String {
    pause::band(
        &hhmm(state.at),
        state.frozen.len(),
        state.closing.len() + state.closed.len(),
    )
}

impl Daemon {
    /// The message of the pause as it is now, with what the window says of it.
    pub(crate) fn pause_line(&self, inner: &Inner, said: Option<String>) -> Arc<str> {
        let state = inner.pause.state.as_ref().filter(|s| s.holds());
        proto::encode(&Message::Pause {
            since: state.map(|s| s.at),
            available: cfg!(unix),
            said: said.or_else(|| state.map(band)),
        })
        .into()
    }

    /// The pause changed: every window hears it, and the rail.
    fn pause_changed(&self, inner: &mut Inner, said: Option<String>) {
        let line = self.pause_line(inner, said);
        for c in inner.clients.iter().filter(|c| c.window.is_some()) {
            c.push(Arc::clone(&line));
        }
        self.changed(inner);
    }

    /// The pids that never freeze with a row: each Claude Code background worker (the roster's
    /// `replPid`) and the daemon above it, which may sit inside one session's tree and run other
    /// rows' conversations.
    #[cfg(unix)]
    fn outside_pids(&self, table: &pause::Table) -> HashSet<u32> {
        let workers: Vec<u32> = self
            .roster_paths()
            .iter()
            .filter_map(|roster| fs::read_to_string(roster).ok())
            .flat_map(|text| argos_core::background::workers(&text))
            .collect();
        workers
            .iter()
            .flat_map(|w| [Some(*w), table.get(w).map(|(parent, _)| *parent)])
            .flatten()
            .collect()
    }

    /// The roots of a frozen row's trees: its session's process, and, for a row on a conversation
    /// in Claude Code's background, the worker that runs it (by its Janus record).
    #[cfg(unix)]
    fn roots(inner: &Inner, key: &str, session: &Session) -> Vec<u32> {
        let mut roots: Vec<u32> = session.pid().into_iter().collect();
        if inner.forked.contains(key)
            && let Some(worker) = inner
                .registry
                .get(key)
                .and_then(|r| r.claude_session_id.as_deref())
                .and_then(|id| inner.outside.get(id))
                .and_then(|w| w.pid)
        {
            roots.push(worker);
        }
        roots
    }

    /// The rows to freeze, each with the roots of its trees and whether it is told where it was.
    #[cfg(unix)]
    fn to_freeze<'a>(
        inner: &Inner,
        rows: impl Iterator<Item = &'a (String, Arc<Session>, Fate, bool)>,
    ) -> Vec<FreezeRow> {
        rows.map(|(key, session, _, note)| (key.clone(), Self::roots(inner, key, session), *note))
            .collect()
    }

    /// Freezes `rows` (`freeze_all`) on the tables `ps` gives now, each with what stays outside
    /// read from it; the rows frozen are named in the log. On `Err` the caller decides what to
    /// continue.
    #[cfg(unix)]
    fn freeze_rows(&self, inner: &mut Inner, rows: &[FreezeRow]) -> Result<(), Unfrozen> {
        let home = self.paths.home.clone();
        let left = freeze_all(
            &mut inner.pause,
            rows,
            crate::procs::table,
            |t| self.outside_pids(t),
            crate::procs::started,
            |p| p.save(&home),
            signal,
        )?;
        for (key, _, _) in rows.iter().filter(|r| !left.contains(&r.0)) {
            if let Some(r) = inner.registry.get(key) {
                eprintln!("argosd: sessão {} congelada", r.number);
            }
        }
        Ok(())
    }

    /// A pause that could not be made: every frozen row goes on, and nothing holds.
    #[cfg(unix)]
    fn undo_pause(&self, inner: &mut Inner, why: Unfrozen) -> String {
        // Rows already told `/exit` close as he closed them: the reply says so.
        let told = inner.pause.state.as_ref().map_or(0, |s| s.closing.len());
        thaw_all(&mut inner.pause, crate::procs::started);
        inner.pause.state = None;
        inner.pause.keep(&self.paths.home);
        pause::not_held(told, why.said()).to_string()
    }

    /// The window's pause: what runs freezes, what rests closes by `/exit`. With a pause on, the
    /// band as it is, and nothing changes.
    pub(crate) fn pause(&self, client: &Client, asked: Credentials<'_>) -> Result<String, String> {
        terminal::the_window(client, asked).map_err(|_| pause::ONLY_WINDOW.to_string())?;
        if !cfg!(unix) {
            return Err(pause::UNAVAILABLE.into());
        }
        let mut inner = lock(&self.inner);
        if let Some(state) = inner.pause.state.as_ref().filter(|s| s.holds()) {
            return Ok(band(state));
        }
        let t = now();
        // A pause with nothing in it first: a file that cannot be written stops nothing.
        let before = inner.pause.state.take();
        // Rows still closing from a resume just before are this pause's: once out, they are
        // closed by it, and its resume brings them back.
        inner.pause.state = Some(PauseState {
            at: t,
            closing: before
                .as_ref()
                .map(|b| b.closing.clone())
                .unwrap_or_default(),
            ..PauseState::default()
        });
        if inner.pause.save(&self.paths.home).is_err() {
            inner.pause.state = before;
            return Err(pause::NOT_KEPT.into());
        }
        self.pause_rows(&mut inner, t)?;
        let state = inner.pause.state.as_ref().expect("the pause just made");
        let said = band(state);
        eprintln!(
            "argosd: pausa, {} congeladas, {} fechando",
            state.frozen.len(),
            state.closing.len()
        );
        self.pause_changed(&mut inner, Some(said.clone()));
        Ok(said)
    }

    #[cfg(not(unix))]
    fn pause_rows(&self, _inner: &mut Inner, _t: i64) -> Result<(), String> {
        Err(pause::UNAVAILABLE.into())
    }

    /// Every open row of every profile, by `pause::fate`: the frozen first, so a file that cannot
    /// be written undoes them before any `/exit` is typed; then the closing, and a closing row
    /// whose box is not empty freezes too.
    #[cfg(unix)]
    fn pause_rows(&self, inner: &mut Inner, t: i64) -> Result<(), String> {
        let open: Vec<(String, Arc<Session>, Fate, bool)> = inner
            .registry
            .records
            .iter()
            .filter(|r| r.closed_at.is_none())
            .filter_map(|r| {
                let session = inner.sessions.get(&r.key).filter(|s| s.is_open())?;
                let mut row = self.sleep_row(inner, &r.key, session, false);
                row.central = r.central;
                Some((
                    r.key.clone(),
                    Arc::clone(session),
                    pause::fate(&row),
                    pause::noted(&row),
                ))
            })
            .collect();
        let first = Self::to_freeze(inner, open.iter().filter(|r| r.2 == Fate::Freeze));
        if let Err(why) = self.freeze_rows(inner, &first) {
            return Err(self.undo_pause(inner, why));
        }
        let mut late = Vec::new();
        for row in open.iter().filter(|r| r.2 == Fate::Close) {
            let (key, session) = (&row.0, &row.1);
            let before = session.last_key();
            if session.type_command("/exit") {
                if let Some(state) = inner.pause.state.as_mut() {
                    state.closing.insert(key.clone(), (t, before));
                }
                // A row the sleep told `/exit` just before is the pause's now.
                inner.sleep.exiting(key);
            } else {
                late.push(row);
            }
        }
        inner.pause.keep(&self.paths.home);
        let late = Self::to_freeze(inner, late.into_iter());
        if let Err(why) = self.freeze_rows(inner, &late) {
            // The ones told `/exit` close as he closed them; nothing stays stopped.
            return Err(self.undo_pause(inner, why));
        }
        Ok(())
    }

    /// At each Janus tick: a row told `/exit` by the pause that did not close in ten seconds is
    /// hung up, and one he typed into after it, or at work again (`pause::late` spares it),
    /// freezes instead. Rows that closed after he resumed go into the waves.
    pub(crate) fn pause_tick(&self) {
        let requeue = {
            let mut guard = lock(&self.inner);
            let inner = &mut *guard;
            let requeue = std::mem::take(&mut inner.pause.requeue);
            let Some(state) = inner.pause.state.as_ref() else {
                drop(guard);
                if !requeue.is_empty() {
                    self.queue_resumes(requeue);
                }
                return;
            };
            let t = now();
            let resumed = state.resumed;
            let mut ended = Vec::new();
            let mut spared = Vec::new();
            for (key, (at, before)) in &state.closing {
                let Some(session) = inner.sessions.get(key).filter(|s| s.is_open()) else {
                    continue;
                };
                let working = matches!(inner.activity.get(key), Some((Activity::Working, _)));
                match pause::late(*at, t, *before, session.last_key(), working) {
                    Late::Wait => {}
                    Late::End => ended.push(Arc::clone(session)),
                    Late::Spare => spared.push((key.clone(), Arc::clone(session))),
                }
            }
            for session in ended {
                session.kill();
            }
            if !spared.is_empty() {
                for (key, _) in &spared {
                    if let Some(state) = inner.pause.state.as_mut() {
                        state.closing.remove(key);
                    }
                }
                if !resumed {
                    self.spare(inner, &spared);
                }
                inner.pause.keep(&self.paths.home);
            }
            if inner
                .pause
                .state
                .as_ref()
                .is_some_and(|s| s.resumed && s.closing.is_empty())
            {
                inner.pause.state = None;
                inner.pause.keep(&self.paths.home);
            }
            requeue
        };
        if !requeue.is_empty() {
            self.queue_resumes(requeue);
        }
    }

    /// Rows spared from their `/exit` freeze instead. One that cannot freeze (no table, a write
    /// that failed) goes on and leaves the pause, which holds for the rest; the file says so.
    #[cfg(unix)]
    fn spare(&self, inner: &mut Inner, spared: &[(String, Arc<Session>)]) {
        let rows: Vec<FreezeRow> = spared
            .iter()
            .map(|(key, session)| (key.clone(), Self::roots(inner, key, session), false))
            .collect();
        if self.freeze_rows(inner, &rows).is_err() {
            let keys: Vec<String> = rows.into_iter().map(|r| r.0).collect();
            release_rows(&mut inner.pause, &keys, crate::procs::started);
        }
        self.pause_settle(inner);
        let said = inner.pause.state.as_ref().map(band);
        self.pause_changed(inner, said);
    }

    #[cfg(not(unix))]
    fn spare(&self, _inner: &mut Inner, _spared: &[(String, Arc<Session>)]) {}

    /// A row's process exited: true when the pause closed it at rest, and it is closed and paused.
    /// A frozen row that exited (ended by force) leaves the pause; one that closed after he
    /// resumed goes into the waves.
    pub(crate) fn pause_exited(&self, inner: &mut Inner, key: &str) -> bool {
        let Some(state) = inner.pause.state.as_mut() else {
            return false;
        };
        let mut paused = false;
        if state.closing.remove(key).is_some() {
            if state.resumed {
                inner.pause.requeue.push(key.to_string());
            } else {
                state.closed.insert(key.to_string());
                paused = true;
            }
        } else if state.frozen.remove(key).is_none() {
            return false;
        }
        if paused && let Some(r) = inner.registry.get(key) {
            eprintln!("argosd: sessão {} fechada pela pausa", r.number);
        }
        self.pause_settle(inner);
        paused
    }

    /// The pause with nothing left in it ends; either way the file follows.
    fn pause_settle(&self, inner: &mut Inner) {
        if inner.pause.state.as_ref().is_some_and(PauseState::empty) {
            inner.pause.state = None;
        }
        inner.pause.keep(&self.paths.home);
    }

    /// A frozen row's note on the way back, through the mail queue: typed once it rests.
    fn note_back(&self, inner: &mut Inner, key: &str, from: i64, to: i64) {
        let text = pause::back_note(from, to, crate::central::utc_offset(to));
        if inner.mail.mailbox.push(key, NOTE_FROM, &text, to).is_ok() {
            inner.mail.save(&self.paths.home);
        }
    }

    /// The window's resume: every frozen row goes on at once, children first, and the ones that
    /// were at work hear where they were; the rows the pause closed go into the waves. With no
    /// pause, nothing changes.
    pub(crate) fn pause_resume(
        &self,
        client: &Client,
        asked: Credentials<'_>,
    ) -> Result<String, String> {
        terminal::the_window(client, asked).map_err(|_| pause::ONLY_WINDOW.to_string())?;
        let (said, queued, from_start) = {
            let mut guard = lock(&self.inner);
            let inner = &mut *guard;
            let Some(state) = inner.pause.state.as_mut().filter(|s| s.holds()) else {
                return Ok(pause::resuming(0, 0));
            };
            let at = state.at;
            let frozen = std::mem::take(&mut state.frozen);
            let closed: Vec<String> = std::mem::take(&mut state.closed).into_iter().collect();
            let closing = state.closing.len();
            let from_start = state.from_start;
            state.resumed = true;
            let t = now();
            // The centrals first: he needs them first.
            let mut order: Vec<&Frozen> = frozen.values().collect();
            order.sort_by_key(|f| !inner.registry.get(&f.key).is_some_and(|r| r.central));
            for f in &order {
                thaw(f, &crate::procs::started);
            }
            for f in frozen.values().filter(|f| f.note) {
                self.note_back(inner, &f.key, at, t);
            }
            for key in &closed {
                if let Some(r) = inner.registry.records.iter_mut().find(|r| &r.key == key) {
                    r.paused = false;
                }
            }
            if closing == 0 {
                inner.pause.state = None;
            }
            // Resumed, the file goes (`save`).
            inner.pause.keep(&self.paths.home);
            let said = pause::resuming(frozen.len(), closed.len() + closing);
            eprintln!(
                "argosd: retomada, {} soltas, {} na fila",
                frozen.len(),
                closed.len() + closing
            );
            self.pause_changed(inner, Some(said.clone()));
            // A central the start of argosd closed opens as that start opens it, new; the rest
            // goes into the waves.
            let rest: Vec<String> = closed
                .into_iter()
                .filter(|k| !(from_start && inner.registry.get(k).is_some_and(|r| r.central)))
                .collect();
            (said, rest, from_start)
        };
        if from_start {
            if self.paths.central {
                self.central_at_start();
            }
            self.open_powered_chiefs();
        }
        self.queue_resumes(queued);
        Ok(said)
    }

    /// The window's "retomar esta": one row out of the pause, frozen (it goes on now, and hears
    /// where it was) or closed by it (the resume of always, ahead of the waves). The last row
    /// ends the pause.
    pub(crate) fn pause_resume_one(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        key: &str,
    ) -> Result<String, String> {
        terminal::the_window(client, asked).map_err(|_| pause::ONLY_WINDOW.to_string())?;
        let closed = {
            let mut guard = lock(&self.inner);
            let inner = &mut *guard;
            let Some(state) = inner.pause.state.as_mut().filter(|s| s.holds()) else {
                return Ok(String::new());
            };
            let at = state.at;
            if let Some(f) = state.frozen.remove(key) {
                thaw(&f, &crate::procs::started);
                if f.note {
                    self.note_back(inner, key, at, now());
                }
                self.pause_end_if_empty(inner, 1, 0);
                false
            } else {
                state.closed.contains(key)
            }
        };
        if closed {
            // `resume` takes it out of the pause once it opens (`pause_left`).
            self.resume(key)?;
        }
        Ok(String::new())
    }

    /// After one row left the pause: the pause with nothing left ends, and the window hears it.
    fn pause_end_if_empty(&self, inner: &mut Inner, back: usize, queued: usize) {
        let ends = inner.pause.state.as_ref().is_some_and(PauseState::empty);
        self.pause_settle(inner);
        let said = if ends {
            eprintln!("argosd: retomada, {back} soltas, {queued} na fila");
            Some(pause::resuming(back, queued))
        } else {
            inner.pause.state.as_ref().map(band)
        };
        self.pause_changed(inner, said);
    }

    /// A row the pause closed opened again (his "retomar", the resume's waves): it is no longer in
    /// the pause.
    pub(crate) fn pause_left(&self, inner: &mut Inner, key: &str) {
        let Some(state) = inner.pause.state.as_mut() else {
            return;
        };
        if state.closed.remove(key) && state.holds() {
            self.pause_end_if_empty(inner, 1, 0);
        }
    }

    /// An end with force: a frozen row goes on first, or its hang-up would only wait; it and a row
    /// told `/exit` leave the pause, and close as he closed them.
    pub(crate) fn pause_release(&self, inner: &mut Inner, key: &str) {
        let Some(state) = inner.pause.state.as_mut() else {
            return;
        };
        let frozen = state.frozen.remove(key);
        let closing = state.closing.remove(key).is_some();
        if let Some(f) = &frozen {
            thaw(f, &crate::procs::started);
        }
        if frozen.is_some() || closing {
            let holds = state.holds();
            self.pause_settle(inner);
            if holds {
                let said = inner.pause.state.as_ref().map(band);
                self.pause_changed(inner, said);
            }
        }
    }

    /// A row left the rail: it leaves the pause too, and the resume does not bring it back.
    pub(crate) fn pause_forget(&self, inner: &mut Inner, key: &str) {
        let Some(state) = inner.pause.state.as_mut() else {
            return;
        };
        let was = state.frozen.remove(key).is_some()
            | state.closing.remove(key).is_some()
            | state.closed.remove(key);
        if was {
            self.pause_settle(inner);
        }
    }

    /// At start, before anything opens: with a pause on disk, every process it stopped whose start
    /// is still the one kept is continued (its pending hang-up takes it), each row it names is
    /// closed and paused, and the pause goes on: no central nor chief opens until he resumes. A
    /// row that is not on the rail any more is left out. Without one, no row stays paused.
    pub(crate) fn pause_at_start(&self) {
        let mut guard = lock(&self.inner);
        let inner = &mut *guard;
        let Some(found) = inner.pause.found.take() else {
            let stale: Vec<String> = inner
                .registry
                .records
                .iter()
                .filter(|r| r.paused)
                .map(|r| r.key.clone())
                .collect();
            for r in inner.registry.records.iter_mut() {
                r.paused = false;
            }
            if !stale.is_empty() {
                self.changed(inner);
            }
            return;
        };
        let thawed = pause::survivors(&found, crate::procs::started)
            .into_iter()
            .filter(|&pid| signal(pid, Sig::Cont))
            .count();
        eprintln!("argosd: pausa lembrada, {thawed} processos soltos");
        let t = now();
        let closed: BTreeSet<String> = found
            .frozen
            .iter()
            .map(|f| f.key.clone())
            .chain(found.closed.iter().cloned())
            .filter(|key| inner.registry.get(key).is_some())
            .collect();
        for key in &closed {
            inner.registry.pause_close(key, t);
        }
        inner.pause.state = Some(PauseState {
            at: found.at,
            closed,
            from_start: true,
            ..PauseState::default()
        });
        self.pause_settle(inner);
        self.changed(inner);
    }
}

/// The pause as argosd comes up: the file read (or set aside) in `home`.
pub(crate) fn load(home: &Path, now: i64) -> Pause {
    Pause::load(home, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    fn stopped(pid: u32) -> bool {
        let out = Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .trim_start()
            .starts_with('T')
    }

    fn holding(home: &Path) -> Pause {
        let mut p = Pause::load(home, 1);
        p.state = Some(PauseState {
            at: 100,
            ..PauseState::default()
        });
        p
    }

    /// Pids no process can have (Linux's pid_max is 4194304, the Mac's 99998): signals sent to
    /// them in a test reach nobody.
    const FAKE: u32 = 2_147_483_000;

    fn row(key: &str, root: u32) -> FreezeRow {
        (key.to_string(), vec![root], false)
    }

    fn table(entries: &[(u32, u32, &str)]) -> pause::Table {
        entries
            .iter()
            .map(|&(pid, parent, c)| (pid, (parent, c.to_string())))
            .collect()
    }

    fn wait_running(pid: u32) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while stopped(pid) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        !stopped(pid)
    }

    #[test]
    fn every_stopped_process_is_on_disk_before_its_signal_and_the_next_start_continues_it() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        let mut p = holding(home);
        let mut sent = Vec::new();
        let left = freeze_all(
            &mut p,
            &[(String::from("k"), vec![pid], true)],
            crate::procs::table,
            |_| HashSet::new(),
            crate::procs::started,
            |p| p.save(home),
            |to, sig| {
                // The record is there before the signal goes.
                let text = fs::read_to_string(path(home)).unwrap();
                let on = Paused::from_json(&text).unwrap();
                assert!(
                    on.frozen
                        .iter()
                        .any(|f| f.procs.iter().any(|(p, _)| *p == to))
                );
                sent.push((to, sig));
                signal(to, sig)
            },
        )
        .unwrap();
        assert!(left.is_empty());
        assert_eq!(sent, vec![(pid, Sig::Stop)]);
        assert!(stopped(pid));
        let mode = fs::metadata(path(home)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // argosd dies right after the signal: the next start finds the process and continues it.
        drop(p);
        let next = Pause::load(home, 2);
        let found = next.found.expect("the pause is on disk");
        assert_eq!(pause::survivors(&found, crate::procs::started), vec![pid]);
        for pid in pause::survivors(&found, crate::procs::started) {
            assert!(signal(pid, Sig::Cont));
        }
        assert!(wait_running(pid));
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_written_stops_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut p = holding(home);
        p.writable = false;
        let mut sent = 0;
        let got = freeze_all(
            &mut p,
            &[row("k", FAKE)],
            || Some(table(&[(FAKE, 100, "zsh")])),
            |_| HashSet::new(),
            |_| Some(7),
            |p| p.save(home),
            |_, _| {
                sent += 1;
                true
            },
        );
        assert_eq!(got, Err(Unfrozen::NotKept));
        assert_eq!(sent, 0);
        assert!(p.state.unwrap().frozen.is_empty());
    }

    #[test]
    fn with_no_row_to_freeze_no_table_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut p = holding(home);
        let mut reads = 0;
        let got = freeze_all(
            &mut p,
            &[],
            || {
                reads += 1;
                None
            },
            |_| HashSet::new(),
            |_| Some(7),
            |_| Ok(()),
            |_, _| true,
        );
        assert_eq!(got, Ok(Vec::new()), "an all-idle pause does not hang on ps");
        assert_eq!(reads, 0);
    }

    #[test]
    fn with_no_process_table_nothing_stops_and_the_pause_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut p = holding(home);
        let (mut sent, mut saved) = (0, 0);
        let got = freeze_all(
            &mut p,
            &[row("k", FAKE)],
            || None,
            |_| HashSet::new(),
            |_| Some(7),
            |_| {
                saved += 1;
                Ok(())
            },
            |_, _| {
                sent += 1;
                true
            },
        );
        assert_eq!(got, Err(Unfrozen::NoTable));
        assert_eq!((sent, saved), (0, 0));
        assert!(p.state.unwrap().frozen.is_empty());
        assert_eq!(Unfrozen::NoTable.said(), pause::NO_PROCESSES);
        assert_eq!(Unfrozen::NotKept.said(), pause::NOT_KEPT);
    }

    #[test]
    fn what_stays_outside_is_read_from_the_same_table_as_each_pass() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut p = holding(home);
        // The row's shell, then Claude Code's background daemon born inside it, and its worker
        // (another row's conversation). The second read finds a hook born in between.
        let (root, daemon, worker, hook) = (FAKE, FAKE + 1, FAKE + 2, FAKE + 3);
        let first = table(&[
            (root, 100, "zsh"),
            (daemon, root, "claude"),
            (worker, daemon, "claude"),
        ]);
        let mut second = first.clone();
        second.insert(hook, (root, "node".to_string()));
        let mut tables = vec![first, second].into_iter();
        let seen = std::cell::RefCell::new(Vec::new());
        let mut sent = Vec::new();
        freeze_all(
            &mut p,
            &[row("k", root)],
            || tables.next(),
            |t: &pause::Table| {
                seen.borrow_mut().push(t.len());
                // The worker, and its parent as this table says it.
                let parent = t.get(&worker).map(|(pp, _)| *pp);
                [Some(worker), parent].into_iter().flatten().collect()
            },
            |_| Some(5),
            |_| Ok(()),
            |to, _| {
                sent.push(to);
                true
            },
        )
        .unwrap();
        assert_eq!(
            *seen.borrow(),
            vec![3, 4],
            "one outside per pass, from its own table"
        );
        assert_eq!(sent, vec![root, hook]);
        assert_eq!(
            p.state.unwrap().frozen["k"].procs,
            vec![(root, 5), (hook, 5)]
        );
    }

    #[test]
    fn a_second_read_that_fails_keeps_what_the_first_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut p = holding(home);
        let mut tables = vec![table(&[(FAKE, 100, "zsh")])].into_iter();
        let mut sent = Vec::new();
        let left = freeze_all(
            &mut p,
            &[row("k", FAKE)],
            || tables.next(),
            |_| HashSet::new(),
            |_| Some(5),
            |_| Ok(()),
            |to, _| {
                sent.push(to);
                true
            },
        )
        .unwrap();
        assert!(left.is_empty());
        assert_eq!(sent, vec![FAKE]);
    }

    #[test]
    fn a_row_whose_process_is_not_in_the_table_is_not_counted_frozen() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut p = holding(home);
        let left = freeze_all(
            &mut p,
            &[row("ida", FAKE + 9), row("fica", FAKE)],
            || Some(table(&[(FAKE, 100, "zsh")])),
            |_| HashSet::new(),
            |_| Some(5),
            |_| Ok(()),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(left, vec!["ida".to_string()]);
        let state = p.state.unwrap();
        assert!(!state.frozen.contains_key("ida"));
        assert!(state.frozen.contains_key("fica"));
    }

    #[test]
    fn a_process_already_recorded_or_gone_or_not_signalable_is_not_stopped_again() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut p = holding(home);
        let mut sent = Vec::new();
        // 0 and 1 are never signalled, `FAKE + 2` is gone, and the second read finds the root
        // again with `FAKE + 3` born in between.
        let t0 = table(&[
            (FAKE, 1, "zsh"),
            (0, FAKE, "x"),
            (1, FAKE, "x"),
            (FAKE + 2, FAKE, "x"),
        ]);
        let mut t1 = t0.clone();
        t1.insert(FAKE + 3, (FAKE, "node".to_string()));
        let mut tables = vec![t0, t1].into_iter();
        let started = |pid: u32| (pid != FAKE + 2).then_some(5);
        freeze_all(
            &mut p,
            &[row("k", FAKE)],
            || tables.next(),
            |_| HashSet::new(),
            started,
            |_| Ok(()),
            |to, _| {
                sent.push(to);
                true
            },
        )
        .unwrap();
        assert_eq!(sent, vec![FAKE, FAKE + 3]);
        assert_eq!(
            p.state.unwrap().frozen["k"].procs,
            vec![(FAKE, 5), (FAKE + 3, 5)]
        );
    }

    #[test]
    fn a_write_that_fails_mid_way_stops_nothing_more_and_thaw_all_continues_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut child = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = child.id();
        let mut p = holding(home);
        // The first pass is written and stopped; the second read finds a process born in
        // between, and its write fails.
        let t0 = table(&[(pid, 100, "sleep")]);
        let mut t1 = t0.clone();
        t1.insert(FAKE, (pid, "node".to_string()));
        let mut tables = vec![t0, t1].into_iter();
        let mut writes = 0;
        let mut sent = Vec::new();
        let got = freeze_all(
            &mut p,
            &[row("k", pid)],
            || tables.next(),
            |_| HashSet::new(),
            |q| {
                if q == FAKE {
                    Some(5)
                } else {
                    crate::procs::started(q)
                }
            },
            |q| {
                writes += 1;
                if writes == 1 {
                    q.save(home)
                } else {
                    Err(io::Error::other("disco cheio"))
                }
            },
            |to, sig| {
                sent.push(to);
                to == pid && signal(to, sig)
            },
        );
        assert_eq!(got, Err(Unfrozen::NotKept));
        assert_eq!(sent, vec![pid], "nothing of the failed write was stopped");
        assert!(stopped(pid));
        // What the caller does then: every frozen row continues, and the pause is undone.
        let frozen = p.state.as_ref().unwrap().frozen["k"].procs.clone();
        assert_eq!(
            frozen.len(),
            1,
            "the failed write left the record: {frozen:?}"
        );
        assert_eq!(thaw_all(&mut p, crate::procs::started), 1);
        assert!(p.state.as_ref().unwrap().frozen.is_empty());
        assert!(wait_running(pid));
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn a_spared_row_that_cannot_freeze_leaves_the_pause_and_the_rest_holds() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let mut a = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let mut b = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let (pa, pb) = (a.id(), b.id());
        let mut p = holding(home);
        freeze_all(
            &mut p,
            &[row("a", pa)],
            || Some(table(&[(pa, 100, "sleep")])),
            |_| HashSet::new(),
            crate::procs::started,
            |q| q.save(home),
            signal,
        )
        .unwrap();
        // The spared row `b`: its first pass stops it, and its second write fails.
        let t0 = table(&[(pb, 100, "sleep")]);
        let mut t1 = t0.clone();
        t1.insert(FAKE, (pb, "node".to_string()));
        let mut tables = vec![t0, t1].into_iter();
        let mut writes = 0;
        let got = freeze_all(
            &mut p,
            &[row("b", pb)],
            || tables.next(),
            |_| HashSet::new(),
            |q| {
                if q == FAKE {
                    Some(5)
                } else {
                    crate::procs::started(q)
                }
            },
            |q| {
                writes += 1;
                if writes == 1 {
                    q.save(home)
                } else {
                    Err(io::Error::other("disco cheio"))
                }
            },
            |to, sig| to != FAKE && signal(to, sig),
        );
        assert_eq!(got, Err(Unfrozen::NotKept));
        assert!(stopped(pb));
        let back = release_rows(&mut p, &["b".to_string()], crate::procs::started);
        assert_eq!(back, 1);
        p.save(home).unwrap();
        assert!(wait_running(pb), "the spared row runs again");
        assert!(stopped(pa), "the rest of the pause holds");
        let on = Paused::from_json(&fs::read_to_string(path(home)).unwrap()).unwrap();
        assert_eq!(
            on.frozen.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(),
            vec!["a"]
        );
        signal(pa, Sig::Cont);
        for c in [&mut a, &mut b] {
            c.kill().unwrap();
            c.wait().unwrap();
        }
    }

    #[test]
    fn a_file_that_does_not_read_goes_aside_and_what_it_froze_is_salvaged() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        fs::write(
            path(home),
            r#"{"v":7,"at":3,"frozen":[{"key":"k","procs":[[4242,9],["x",1]]}],"closed":["c"],"new":true}"#,
        )
        .unwrap();
        let p = Pause::load(home, 12);
        assert!(home.join("paused.json.bad-12").exists());
        assert!(!path(home).exists());
        let found = p.found.unwrap();
        assert_eq!(found.frozen[0].procs, vec![(4242, 9)]);
        assert_eq!(found.closed, vec!["c".to_string()]);
        assert!(p.writable);
    }

    #[test]
    fn a_pause_on_disk_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!on_disk(dir.path()));
        fs::write(path(dir.path()), "{}").unwrap();
        assert!(on_disk(dir.path()));
    }

    #[test]
    fn upgrade_and_swap_refuse_while_a_pause_is_on_disk_and_argosd_runs() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(restart_refusal(dir.path(), true), None);
        fs::write(path(dir.path()), "não é json").unwrap();
        assert_eq!(
            restart_refusal(dir.path(), true),
            Some(pause::RESTART_REFUSED)
        );
        // With argosd gone, the next start continues what it stopped: nothing to wait for.
        assert_eq!(restart_refusal(dir.path(), false), None);
    }

    #[test]
    fn remove_refuses_while_a_pause_is_on_disk_whether_argosd_runs_or_not() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(remove_refusal(dir.path()), None);
        fs::write(path(dir.path()), "não é json").unwrap();
        // Unlike a restart, no start follows a removal to continue what the pause stopped: a dead
        // argosd refuses too, as `make uninstall` does.
        assert_eq!(remove_refusal(dir.path()), Some(pause::REMOVE_REFUSED));
    }

    #[test]
    fn the_file_counts_a_row_still_closing_as_closed() {
        let state = PauseState {
            at: 5,
            closing: BTreeMap::from([("b".to_string(), (6, None))]),
            closed: BTreeSet::from(["a".to_string()]),
            ..PauseState::default()
        };
        let file = state.to_file();
        assert_eq!(file.closed, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(file.v, pause::VERSION);
    }
}
