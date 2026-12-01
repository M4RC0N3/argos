//! Who owns each front, on disk: `home/fronts.json`, private, replaced whole on every change, like
//! the requests (`pending_store.rs`). The rule is `argos_core::front`; the log says only the row
//! and what happened, never the front.

use crate::platform::PrivateMode;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use argos_core::front::{self, Fronts, Notice};
use argos_core::proto::{self, FrontView, Message};

use crate::central::utc_offset;
use crate::server::{Client, Daemon, Inner, now};
use crate::session::lock;

fn path(home: &Path) -> PathBuf {
    home.join("fronts.json")
}

/// The owners in `home`, and whether the file may be written back: empty and writable with no
/// file; a file that does not read is set aside as `fronts.json.bad-<unix>`; one that cannot be
/// read stays where it is and is never written over.
pub fn load(home: &Path, now: i64) -> (Fronts, bool) {
    let file = path(home);
    let text = match fs::read(&file) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Fronts::default(), true),
        Err(e) => {
            eprintln!("argosd: as frentes não abriram ({e}); o arquivo fica onde está");
            return (Fronts::default(), false);
        }
    };
    match text.and_then(|t| Fronts::from_json(&t)) {
        Ok(fronts) => (fronts, true),
        Err(_) => {
            let aside = home.join(format!("fronts.json.bad-{now}"));
            match fs::rename(&file, &aside) {
                Ok(()) => {
                    eprintln!(
                        "argosd: as frentes não leram; ficaram em {}",
                        aside.display()
                    );
                    (Fronts::default(), true)
                }
                Err(e) => {
                    eprintln!("argosd: as frentes não leram e não saíram do lugar ({e})");
                    (Fronts::default(), false)
                }
            }
        }
    }
}

/// Writes the owners with `0600`, on the disk before they replace `fronts.json`.
pub fn save(home: &Path, fronts: &Fronts) -> io::Result<()> {
    let tmp = home.join("fronts.json.tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .private_mode(0o600)
        .open(&tmp)?;
    file.write_all(fronts.to_json().as_bytes())?;
    file.sync_all()?;
    drop(file);
    crate::platform::set_mode(&tmp, 0o600)?;
    fs::rename(&tmp, path(home))?;
    crate::platform::sync_dir(home)
}

impl Daemon {
    fn fronts_save(&self, inner: &Inner) {
        if !inner.fronts_writable {
            return;
        }
        if let Err(e) = save(&self.paths.home, &inner.fronts) {
            eprintln!("argosd: as frentes não foram gravadas ({e})");
        }
    }

    /// A row's accepted turn: its state line takes, keeps or lets go of a front, and a session
    /// that came second to one hears who owns it, before the reply.
    pub(crate) fn front_turn(&self, inner: &mut Inner, client: &Client, key: &str, text: &str) {
        let mut changed = self.fronts_pruned(inner);
        let Some(product) = inner.registry.get(key).map(|r| r.cwd.clone()) else {
            return;
        };
        let line = front::state_line(text);
        let at = now();
        let out = inner.fronts.turn(key, &product, line.as_ref(), at);
        if out.released {
            eprintln!("argosd: frente solta {key}");
        }
        if out.took {
            eprintln!("argosd: frente tomada {key}");
        }
        if let Some(notice) = &out.notice {
            eprintln!("argosd: frente avisada {key}");
            client.push(
                proto::encode(&Message::Front {
                    notice: self.front_notice(inner, notice),
                })
                .into(),
            );
        }
        changed |= out.released || out.took || out.notice.is_some();
        if changed {
            self.fronts_save(inner);
        }
    }

    fn front_notice(&self, inner: &Inner, notice: &Notice) -> String {
        let name = inner
            .registry
            .get(&notice.owner)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| notice.owner.clone());
        let since = front::stamp(notice.since, utc_offset(notice.since));
        front::notice_text(notice, &name, &since)
    }

    /// The process of a row's session exited with argosd up: it owns nothing now.
    pub(crate) fn front_closed(&self, inner: &mut Inner, key: &str) {
        if inner.fronts.closed(key) {
            eprintln!("argosd: frente solta {key}");
            self.fronts_save(inner);
        }
    }

    /// Owners and notices of rows no longer on the rail go; whether any did.
    fn fronts_pruned(&self, inner: &mut Inner) -> bool {
        let gone: Vec<String> = inner
            .fronts
            .owners
            .iter()
            .map(|o| o.session.clone())
            .chain(inner.fronts.told.iter().map(|t| t.session.clone()))
            .filter(|k| inner.registry.get(k).is_none())
            .collect();
        let mut any = false;
        for key in gone {
            any |= inner.fronts.closed(&key);
        }
        any
    }

    /// The owned fronts, to the client that asked.
    pub(crate) fn fronts_list(&self, client: &Client) {
        let mut inner = lock(&self.inner);
        if self.fronts_pruned(&mut inner) {
            self.fronts_save(&inner);
        }
        let fronts = inner
            .fronts
            .owners
            .iter()
            .map(|o| {
                let r = inner.registry.get(&o.session);
                FrontView {
                    front: o.front.clone(),
                    key: o.session.clone(),
                    name: r.map(|r| r.name.clone()).unwrap_or_default(),
                    cwd: r.map(|r| r.cwd.clone()).unwrap_or_default(),
                    since: o.since,
                }
            })
            .collect();
        client.push(proto::encode(&Message::Fronts { fronts }).into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_owners_come_back_from_disk_and_a_bad_file_is_set_aside() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(load(home.path(), 1), (Fronts::default(), true));
        let mut fronts = Fronts::default();
        let line = front::StateLine {
            word: "andando".into(),
            front: Some("memória".into()),
        };
        fronts.turn("k", "/w", Some(&line), 5);
        save(home.path(), &fronts).unwrap();
        let mode = fs::metadata(path(home.path()))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(load(home.path(), 1), (fronts, true));
        fs::write(path(home.path()), "not json").unwrap();
        assert_eq!(load(home.path(), 9), (Fronts::default(), true));
        assert!(home.path().join("fronts.json.bad-9").exists());
    }
}
