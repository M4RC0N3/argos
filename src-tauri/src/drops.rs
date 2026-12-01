//! What the shell does with a file dropped on the window, by the rules of `argos_core::drop`: a file
//! the system only staged for the drag is copied under the argos home at the moment of the drop, and
//! the copy is what gets pasted. Each drag also leaves one line of counts in `drops.log`, which says
//! where a drop that pasted nothing stopped.

use argosd::platform::PrivateMode;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use argos_core::drop::{DROP_LOG, DROP_LOG_MAX, DROPS, Received, copy_name, expired, is_staged};

/// The paths to paste for `paths`, staged files replaced by their copies, and what happened.
/// A staged file that cannot be copied keeps its own path: pasting it is no worse than before.
pub fn receive(
    paths: &[PathBuf],
    home: &Path,
    temp_dir: &Path,
    stamp_ms: u128,
) -> (Vec<String>, Received) {
    let mut got = Received {
        files: paths.len(),
        ..Received::default()
    };
    let out = paths
        .iter()
        .map(|path| {
            if !is_staged(path, temp_dir) || path.is_dir() {
                return path.to_string_lossy().into_owned();
            }
            got.staged += 1;
            match copy(path, home, stamp_ms) {
                Some(copied) => {
                    got.copied += 1;
                    copied.to_string_lossy().into_owned()
                }
                None => {
                    if !path.exists() {
                        got.missing += 1;
                    }
                    path.to_string_lossy().into_owned()
                }
            }
        })
        .collect();
    (out, got)
}

fn copy(path: &Path, home: &Path, stamp_ms: u128) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let drops = home.join(DROPS);
    DirBuilder::new()
        .recursive(true)
        .private_mode(0o700)
        .create(&drops)
        .ok()?;
    let target = drops.join(copy_name(name, stamp_ms));
    let bytes = fs::read(path).ok()?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .private_mode(0o600)
        .open(&target)
        .ok()?;
    file.write_all(&bytes).ok()?;
    Some(target)
}

/// Removes the copies past keeping. Nothing else in the folder is touched, and a folder that does
/// not exist is fine.
pub fn sweep(home: &Path) {
    let Ok(entries) = fs::read_dir(home.join(DROPS)) else {
        return;
    };
    let now = seconds(SystemTime::now());
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().map(seconds).unwrap_or(now);
        if expired(modified, now) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Appends one line to the drop log, starting it over past its size.
pub fn note(home: &Path, line: &str) {
    let log = home.join(DROP_LOG);
    let long = fs::metadata(&log)
        .map(|m| m.len() > DROP_LOG_MAX)
        .unwrap_or(false);
    let mut options = OpenOptions::new();
    options.create(true).private_mode(0o600);
    if long {
        options.write(true).truncate(true);
    } else {
        options.append(true);
    }
    if let Ok(mut file) = options.open(&log) {
        let _ = file.write_all(line.as_bytes());
    }
}

/// Seconds since the epoch.
pub fn seconds(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
