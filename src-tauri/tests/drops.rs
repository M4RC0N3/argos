//! The shell's side of a drop: staged files are copied under the argos home before they are pasted,
//! old copies go, and every drag leaves one line of counts.
//! Unix only: the Windows pipe has its own tests (`daemon/tests/windows.rs`).
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use argos_lib::drops::{note, receive, sweep};

struct Place {
    _dir: tempfile::TempDir,
    home: PathBuf,
    temp: PathBuf,
    mine: PathBuf,
}

fn place() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("argos");
    let temp = dir.path().join("T");
    let mine = dir.path().join("Desktop");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(temp.join("TemporaryItems/NSIRD_screencaptureui_x")).unwrap();
    fs::create_dir_all(&mine).unwrap();
    Place {
        _dir: dir,
        home,
        temp,
        mine,
    }
}

#[test]
fn a_staged_file_is_pasted_from_its_copy() {
    let p = place();
    let shot = p
        .temp
        .join("TemporaryItems/NSIRD_screencaptureui_x/Screenshot 1.png");
    fs::write(&shot, b"png").unwrap();
    let (paths, got) = receive(std::slice::from_ref(&shot), &p.home, &p.temp, 42);
    assert_eq!(got.copied, 1);
    let copy = PathBuf::from(&paths[0]);
    assert_eq!(copy, p.home.join("drops/42-Screenshot 1.png"));
    assert_eq!(fs::read(&copy).unwrap(), b"png");
    assert_eq!(
        fs::metadata(&copy).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(p.home.join("drops"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
}

#[test]
fn a_file_of_his_is_pasted_where_it_is() {
    let p = place();
    let file = p.mine.join("notes.md");
    fs::write(&file, b"x").unwrap();
    let (paths, got) = receive(std::slice::from_ref(&file), &p.home, &p.temp, 1);
    assert_eq!(paths, vec![file.to_string_lossy().into_owned()]);
    assert_eq!((got.files, got.staged, got.copied), (1, 0, 0));
    assert!(!p.home.join("drops").exists());
}

#[test]
fn a_staged_file_already_gone_keeps_its_path_and_is_counted() {
    let p = place();
    let gone = p
        .temp
        .join("TemporaryItems/NSIRD_screencaptureui_x/gone.png");
    let (paths, got) = receive(std::slice::from_ref(&gone), &p.home, &p.temp, 1);
    assert_eq!(paths, vec![gone.to_string_lossy().into_owned()]);
    assert_eq!((got.staged, got.copied, got.missing), (1, 0, 1));
}

#[test]
fn a_staged_folder_is_pasted_where_it_is() {
    let p = place();
    let folder = p.temp.join("TemporaryItems/NSIRD_screencaptureui_x");
    let (paths, got) = receive(std::slice::from_ref(&folder), &p.home, &p.temp, 1);
    assert_eq!(paths, vec![folder.to_string_lossy().into_owned()]);
    assert_eq!(got.copied, 0);
}

#[test]
fn old_copies_go_and_new_ones_stay() {
    let p = place();
    let drops = p.home.join("drops");
    fs::create_dir_all(&drops).unwrap();
    let old = drops.join("1-old.png");
    let new = drops.join("2-new.png");
    fs::write(&old, b"o").unwrap();
    fs::write(&new, b"n").unwrap();
    let eight_days = SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60);
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(eight_days)
        .unwrap();
    sweep(&p.home);
    assert!(!old.exists());
    assert!(new.exists());
}

#[test]
fn sweeping_with_no_drops_folder_does_nothing() {
    let p = place();
    sweep(&p.home);
    assert!(!p.home.join("drops").exists());
}

#[test]
fn the_log_keeps_lines_and_starts_over_when_too_long() {
    let p = place();
    note(&p.home, "1 enter\n");
    note(&p.home, "2 drop files=1 staged=1 copied=1 missing=0\n");
    let log = p.home.join("drops.log");
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "1 enter\n2 drop files=1 staged=1 copied=1 missing=0\n"
    );
    assert_eq!(
        fs::metadata(&log).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::write(&log, vec![b'x'; 70 * 1024]).unwrap();
    note(&p.home, "3 leave\n");
    assert_eq!(fs::read_to_string(&log).unwrap(), "3 leave\n");
}
