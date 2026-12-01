//! Where each profile's account takes his Pendências from (`profile::pending_source`): read from
//! the account's `settings.json` at a Janus tick, only when the file changed, for the rail's
//! profiles (`ProfileView::pending`). The account's file is the source, so nothing is kept on disk.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use argos_core::profile::{PendingSource, pending_source};

use crate::server::Daemon;
use crate::session::lock;

/// The settings file of an account, where the engine keeps the plugins' options.
const SETTINGS: &str = "settings.json";

/// What was read of each account, by its folder: the file's time of change when read, and the
/// source it gave.
#[derive(Default)]
pub(crate) struct Sources {
    read: HashMap<PathBuf, (Option<SystemTime>, Option<PendingSource>)>,
}

impl Sources {
    pub(crate) fn of(&self, account: &Path) -> Option<PendingSource> {
        self.read.get(account).and_then(|(_, source)| *source)
    }
}

/// The most a settings file is read, in bytes: past it, it is no settings.
const SETTINGS_MAX: u64 = 1 << 20;

/// The text of a settings file, only a plain file, through its links, of at most `SETTINGS_MAX`
/// bytes: a pipe would hold the Janus tick on its read for good, and a link to a device that never
/// ends (`/dev/zero`) would grow without end. Anything else reads as no settings.
fn settings(file: &Path) -> Option<String> {
    use std::io::Read;
    let meta = std::fs::metadata(file).ok()?;
    if !meta.is_file() || meta.len() > SETTINGS_MAX {
        return None;
    }
    let mut text = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(SETTINGS_MAX + 1)
        .read_to_string(&mut text)
        .ok()?;
    (text.len() as u64 <= SETTINGS_MAX).then_some(text)
}

/// A profile's account folder: its `claude` line in the table, else `~/.claude`, where the shell's
/// `claude` runs with no account of its own.
pub(crate) fn account_of(account: Option<&str>, user_home: &Path) -> PathBuf {
    account.map_or_else(|| user_home.join(".claude"), PathBuf::from)
}

impl Daemon {
    /// At a Janus tick: each account of the table whose settings changed is read again, outside
    /// the lock, and the rail goes out again when a profile's source changed.
    pub(crate) fn read_pending_sources(&self) {
        let Some(table) = self.profile_table() else {
            return;
        };
        let accounts: Vec<PathBuf> = table
            .views(&BTreeMap::new())
            .iter()
            .map(|v| account_of(v.account.as_deref(), &self.paths.user_home))
            .collect();
        let known: HashMap<PathBuf, Option<SystemTime>> = lock(&self.inner)
            .pending_sources
            .read
            .iter()
            .map(|(a, (at, _))| (a.clone(), *at))
            .collect();
        let mut found = Vec::new();
        for account in accounts {
            let file = account.join(SETTINGS);
            let at = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
            if known.get(&account) == Some(&at) {
                continue;
            }
            let source = at
                .and_then(|_| settings(&file))
                .as_deref()
                .and_then(pending_source);
            found.push((account, at, source));
        }
        if found.is_empty() {
            return;
        }
        let mut inner = lock(&self.inner);
        let mut changed = false;
        for (account, at, source) in found {
            changed |= inner.pending_sources.of(&account) != source;
            inner.pending_sources.read.insert(account, (at, source));
        }
        if changed {
            self.publish(&mut inner);
        }
    }
}
