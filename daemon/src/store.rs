//! The registry on disk: `home/sessions.json`, private, replaced whole on every change.

use crate::platform::PrivateMode;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use argos_core::registry::Registry;

fn registry_path(home: &Path) -> PathBuf {
    home.join("sessions.json")
}

/// The registry in `home`: empty when there is no file. A file that is not a registry is kept
/// aside as `sessions.json.bad-<unix>`, and the registry starts empty. A file that cannot be read
/// (permission, disk) is an error, and the file stays where it is: launchd tries again.
pub fn load(home: &Path, now: i64) -> io::Result<Registry> {
    let path = registry_path(home);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Registry::default()),
        Err(e) => {
            eprintln!("argosd: o registro não abriu ({e}); ele fica onde está");
            return Err(e);
        }
    };
    Ok(match Registry::from_json(&text) {
        Ok(registry) => registry,
        Err(_) => {
            let aside = home.join(format!("sessions.json.bad-{now}"));
            match fs::rename(&path, &aside) {
                Ok(()) => eprintln!("argosd: o registro não leu; ficou em {}", aside.display()),
                Err(e) => eprintln!("argosd: o registro não leu e não saiu do lugar ({e})"),
            }
            Registry::default()
        }
    })
}

/// Writes the registry to a temporary file with `0600`, on the disk before it renames it over
/// `sessions.json`, and the folder after: a crash or a power cut leaves the old file or the new
/// one, never half of one.
pub fn save(home: &Path, registry: &Registry) -> io::Result<()> {
    let tmp = home.join("sessions.json.tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .private_mode(0o600)
        .open(&tmp)?;
    file.write_all(registry.to_json().as_bytes())?;
    file.sync_all()?;
    drop(file);
    crate::platform::set_mode(&tmp, 0o600)?;
    fs::rename(&tmp, registry_path(home))?;
    crate::platform::sync_dir(home)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_registry_that_cannot_be_read_stays_in_place_and_nothing_starts() {
        // A read that fails (permission, disk) is not a broken file: set aside, the rail would start
        // empty and the next save would write the empty one over it.
        let home = tempfile::tempdir().unwrap();
        let mut registry = Registry::default();
        registry.ensure_central("k".into(), "/w", 1, |r| r.central);
        save(home.path(), &registry).unwrap();
        let path = registry_path(home.path());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        let loaded = load(home.path(), 7);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            loaded.map(|_| ()).map_err(|e| e.kind()),
            Err(io::ErrorKind::PermissionDenied)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), registry.to_json());
        let names: Vec<_> = fs::read_dir(home.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["sessions.json"]);
    }

    #[test]
    fn no_file_is_an_empty_registry_and_a_broken_one_goes_aside() {
        let home = tempfile::tempdir().unwrap();
        assert!(load(home.path(), 7).unwrap().records.is_empty());
        fs::write(registry_path(home.path()), "{not json").unwrap();
        assert!(load(home.path(), 7).unwrap().records.is_empty());
        assert!(home.path().join("sessions.json.bad-7").exists());
    }
}
