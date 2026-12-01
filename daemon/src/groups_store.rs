//! The groups of the rail, on disk: `home/groups.json`, private, replaced whole on every change,
//! like the owners of the fronts (`front_store.rs`). The rule is `argos_core::groups`; the log
//! says only that a group was made, renamed or taken away, by its id.

use crate::platform::PrivateMode;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use argos_core::groups::{Groups, check_label};
use argos_core::terminal::NOT_THE_WINDOW;

use crate::server::{Client, Daemon, Inner};
use crate::session::lock;
use crate::terminal::Credentials;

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

    /// "Novo grupo": `folder` by its real path, in the profile the rail shows, which must be the
    /// folder's own (a group of one profile never holds the sessions of another).
    pub(crate) fn group_create(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        profile: &str,
        label: &str,
        folder: &str,
    ) -> Result<(), String> {
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let folder = real(folder).ok_or_else(|| format!("A pasta não existe: {folder}"))?;
        let table = self.profile_table().unwrap_or_default();
        let theirs = table.of(&folder);
        if theirs != profile {
            return Err(format!(
                "A pasta {folder} é do perfil {theirs}; o grupo fica no perfil {profile}."
            ));
        }
        check_label(label)?;
        let id = uuid::Uuid::new_v4().to_string();
        let mut inner = lock(&self.inner);
        inner.groups.add(&id, profile, label, &folder)?;
        eprintln!("argosd: grupo {id} criado");
        self.groups_changed(&mut inner);
        Ok(())
    }

    pub(crate) fn group_rename(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        id: &str,
        label: &str,
    ) -> Result<(), String> {
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let mut inner = lock(&self.inner);
        inner.groups.rename(id, label)?;
        eprintln!("argosd: grupo {id} renomeado");
        self.groups_changed(&mut inner);
        Ok(())
    }

    pub(crate) fn group_remove(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        id: &str,
    ) -> Result<(), String> {
        crate::terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let mut inner = lock(&self.inner);
        inner.groups.remove(id)?;
        eprintln!("argosd: grupo {id} tirado");
        self.groups_changed(&mut inner);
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
        groups.add("g1", "rumo", "Garçom", "/w/g").unwrap();
        save(home.path(), &groups).unwrap();
        assert_eq!(load(home.path(), 7), (groups, true));
    }
}
