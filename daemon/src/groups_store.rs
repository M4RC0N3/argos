//! The groups of the rail, on disk: `home/groups.json`, private, replaced whole on every change,
//! like the owners of the fronts (`front_store.rs`). The rule is `argos_core::groups`; which
//! group a session is in is kept in its record (`sessions.json`). The log says only that a group
//! was made, changed or taken away, and that a session went in or out of one, by its id.

use crate::platform::PrivateMode;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::company_store::NO_SUCH_SESSION;
use argos_core::groups::{GONE, Groups, NOT_THE_CENTRAL, check_label};
use argos_core::launch::{FOLDERS_TOO_MANY, extra_folders, foreign_folder, real_folders};
use argos_core::terminal::NOT_THE_WINDOW;

use crate::server::{Client, Daemon, Inner, real_dir};
use crate::session::lock;
use crate::terminal::Credentials;

/// The ninth folder beyond a group's own, in the words of the session's refusal.
pub(crate) const GROUP_FOLDERS_TOO_MANY: &str = "Um grupo leva até 8 pastas a mais.";

fn path(home: &Path) -> PathBuf {
    home.join("groups.json")
}

/// The groups in `home`, and whether the file may be written back: none and writable with no
/// file; a file that does not read is set aside as `groups.json.bad-<unix>`; one that cannot be
/// read stays where it is and is never written over.
pub fn load(home: &Path, now: i64) -> (Groups, bool) {
    let file = path(home);
    let text = match fs::read(&file) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Groups::default(), true),
        Err(e) => {
            eprintln!("argosd: os grupos não abriram ({e}); o arquivo fica onde está");
            return (Groups::default(), false);
        }
    };
    match text.and_then(|t| Groups::from_json(&t)) {
        Ok(groups) => (groups, true),
        Err(_) => {
            let aside = home.join(format!("groups.json.bad-{now}"));
            match fs::rename(&file, &aside) {
                Ok(()) => {
                    eprintln!(
                        "argosd: os grupos não leram; ficaram em {}",
                        aside.display()
                    );
                    (Groups::default(), true)
                }
                Err(e) => {
                    eprintln!("argosd: os grupos não leram e não saíram do lugar ({e})");
                    (Groups::default(), false)
                }
            }
        }
    }
}

/// Writes the groups with `0600`, on the disk before they replace `groups.json`.
pub fn save(home: &Path, groups: &Groups) -> io::Result<()> {
    let tmp = home.join("groups.json.tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .private_mode(0o600)
        .open(&tmp)?;
    file.write_all(groups.to_json().as_bytes())?;
    file.sync_all()?;
    drop(file);
    crate::platform::set_mode(&tmp, 0o600)?;
    fs::rename(&tmp, path(home))?;
    crate::platform::sync_dir(home)
}

/// A folder by its real path, when it is a folder.
fn real(folder: &str) -> Option<String> {
    fs::canonicalize(folder)
        .ok()
        .filter(|p| p.is_dir())
        .map(|p| p.display().to_string())
}

impl Daemon {
    /// Writes the groups and sends every window its rail; a file that could not be read is never
    /// written over, and the change then lives until the argosd restarts.
    fn groups_changed(&self, inner: &mut Inner) {
        if inner.groups_writable
            && let Err(e) = save(&self.paths.home, &inner.groups)
        {
            eprintln!("argosd: os grupos não foram gravados ({e})");
        }
        self.publish(inner);
    }

    /// The registry on disk, after a group changed which sessions are in it.
    fn registry_saved(&self, inner: &Inner) {
        if let Err(e) = crate::store::save(&self.paths.home, &inner.registry) {
            eprintln!("argosd: o registro não foi gravado ({e})");
        }
    }

    /// The folders beyond a group's own, as a session's (`extra_folders`, `real_folders`,
    /// `foreign_folder`): whole paths, by their real paths, up to `FOLDERS_MAX`, none of another
    /// profile, the group's own and a repeated one left out.
    fn group_folders(
        &self,
        folder: &str,
        profile: &str,
        asked: &[String],
    ) -> Result<Vec<String>, String> {
        let extra = extra_folders(folder, asked).map_err(|e| {
            if e == FOLDERS_TOO_MANY {
                GROUP_FOLDERS_TOO_MANY.to_string()
            } else {
                e
            }
        })?;
        let extra = real_folders(folder, &extra, real_dir)?;
        let table = self.profile_table().map(|t| t.resolved(real_dir));
        match foreign_folder(table.as_ref(), folder, Some(profile), &extra) {
            Some(refusal) => Err(refusal),
            None => Ok(extra),
        }
    }

    /// The group `group` for the session `key`, which must be on the rail, not a central, and of
    /// the group's profile; no group asked is no group.
    fn group_for(
        &self,
        inner: &Inner,
        key: &str,
        group: Option<&str>,
    ) -> Result<Option<String>, String> {
        let table = self.profile_table().unwrap_or_default();
        let r = inner.registry.get(key).ok_or(NO_SUCH_SESSION)?;
        let Some(group) = group else { return Ok(None) };
        if r.central {
            return Err(NOT_THE_CENTRAL.to_string());
        }
        let found = inner.groups.for_session(group, r.profile_in(&table))?;
        Ok(Some(found.id.clone()))
    }

    /// The group a session about to be born in `cwd` asks for (a group's "+"): the window's only,
    /// and of the folder's profile.
    pub(crate) fn group_at_birth(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        cwd: &str,
        group: Option<&str>,
        profile: Option<&str>,
    ) -> Result<Option<String>, String> {
        let Some(group) = group else { return Ok(None) };
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let table = self.profile_table().unwrap_or_default();
        let found = lock(&self.inner)
            .groups
            .for_session(group, table.of_chosen(cwd, profile))
            .map(|g| g.id.clone())?;
        Ok(Some(found))
    }

    /// "Mover para o grupo" and "Tirar do grupo": the session goes into a group of its profile,
    /// or out of every one. Kept in its record.
    pub(crate) fn group_assign(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        key: &str,
        group: Option<&str>,
    ) -> Result<(), String> {
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let mut inner = lock(&self.inner);
        let group = self.group_for(&inner, key, group)?;
        let said = group.clone().unwrap_or_else(|| "-".into());
        if inner.registry.set_group(key, group) {
            eprintln!("argosd: grupo {said} sessão {key}");
            self.changed(&mut inner);
        }
        Ok(())
    }

    /// "Novo grupo": `folder` by its real path, in the profile the rail shows, which must be the
    /// folder's own (a group of one profile never holds the sessions of another), the folders
    /// its sessions also work in, and the session that is its first, when it is made from one.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn group_create(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        profile: &str,
        label: &str,
        folder: &str,
        folders: &[String],
        session: Option<&str>,
    ) -> Result<(), String> {
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let folder = real(folder).ok_or_else(|| format!("A pasta não existe: {folder}"))?;
        let table = self.profile_table().unwrap_or_default();
        // A folder several profiles share may hold a group of each.
        let theirs = table.of(&folder);
        if !table.owners(&folder).contains(&profile) {
            return Err(format!(
                "A pasta {folder} é do perfil {theirs}; o grupo fica no perfil {profile}."
            ));
        }
        check_label(label)?;
        let folders = self.group_folders(&folder, profile, folders)?;
        let id = uuid::Uuid::new_v4().to_string();
        let mut inner = lock(&self.inner);
        if let Some(key) = session {
            let r = inner.registry.get(key).ok_or(NO_SUCH_SESSION)?;
            if r.central {
                return Err(NOT_THE_CENTRAL.to_string());
            }
            if r.profile_in(&table) != profile {
                return Err(argos_core::groups::OTHER_PROFILE.to_string());
            }
        }
        inner.groups.add(&id, profile, label, &folder, &folders)?;
        eprintln!("argosd: grupo {id} criado");
        if let Some(key) = session
            && inner.registry.set_group(key, Some(id.clone()))
        {
            eprintln!("argosd: grupo {id} sessão {key}");
            self.registry_saved(&inner);
        }
        self.groups_changed(&mut inner);
        Ok(())
    }

    /// "Editar grupo": its label and the folders beyond its own, checked as at its making.
    pub(crate) fn group_edit(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        id: &str,
        label: &str,
        folders: &[String],
    ) -> Result<(), String> {
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let (folder, profile) = lock(&self.inner)
            .groups
            .get(id)
            .map(|g| (g.folder.clone(), g.profile.clone()))
            .ok_or_else(|| GONE.to_string())?;
        check_label(label)?;
        let folders = self.group_folders(&folder, &profile, folders)?;
        let mut inner = lock(&self.inner);
        inner.groups.edit(id, label, &folders)?;
        eprintln!("argosd: grupo {id} mudado");
        self.groups_changed(&mut inner);
        Ok(())
    }

    pub(crate) fn group_remove(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        id: &str,
        sessions: bool,
    ) -> Result<(), String> {
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let mut inner = lock(&self.inner);
        inner.groups.remove(id)?;
        eprintln!("argosd: grupo {id} tirado");
        // "Apagar grupo e sessões": a closed row of it leaves the rail now; an open one is hung
        // up (as a forced end: a paused one goes on first) and leaves when its process ends.
        let mut hang_up = Vec::new();
        if sessions {
            let keys: Vec<String> = inner
                .registry
                .records
                .iter()
                .filter(|r| !r.central && r.group.as_deref() == Some(id))
                .map(|r| r.key.clone())
                .collect();
            for key in keys {
                let open = inner.sessions.get(&key).cloned().filter(|s| s.is_open());
                match open {
                    Some(session) => {
                        if inner.is_paused(&key) {
                            self.pause_release(&mut inner, &key);
                        }
                        inner.leaving.insert(key);
                        hang_up.push(session);
                    }
                    None => {
                        inner.registry.close(&key, crate::server::now());
                        self.take_off(&mut inner, &key);
                    }
                }
            }
        }
        // Its sessions go on, in no group: a group made later never takes them by its id.
        if inner.registry.leave_group(id) || sessions {
            self.registry_saved(&inner);
        }
        self.groups_changed(&mut inner);
        drop(inner);
        for session in hang_up {
            session.kill();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_file_is_no_group_and_a_broken_one_goes_aside() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(load(home.path(), 7), (Groups::default(), true));
        fs::write(path(home.path()), "{not json").unwrap();
        assert_eq!(load(home.path(), 7), (Groups::default(), true));
        assert!(home.path().join("groups.json.bad-7").exists());
    }

    #[test]
    fn the_groups_read_back_from_the_file() {
        let home = tempfile::tempdir().unwrap();
        let mut groups = Groups::default();
        groups
            .add("g1", "rumo", "Garçom", "/w/g", &["/w/h".into()])
            .unwrap();
        save(home.path(), &groups).unwrap();
        assert_eq!(load(home.path(), 7), (groups, true));
    }
}
