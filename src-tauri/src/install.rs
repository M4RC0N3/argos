//! The packaged window's first launch, on the Mac. The rules are `argos_core::install`, the
//! launchd steps `argosd::launchd`; this only looks at what is there. It never replaces or
//! restarts an argosd that runs: an installed one is left as it is, a window that carries none
//! (his `make install`) does nothing, and a newer package only says so, through `Heard`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use argos_core::install::{self, Answer, First, Found, Layout, Place};
use argosd::launchd;

/// What the first launch did: whether the package carries an argosd, the line the rail says,
/// and whether the app menu has the update item (an installed package, `install::upgrade_item`).
pub struct Launched {
    pub packaged: bool,
    pub said: Option<String>,
    pub place: Place,
}

/// Looks, and does only what is missing. `user_home` is the person's home; the window's own
/// program and the argosd beside it are read from the running executable.
pub fn first_launch(user_home: &Path) -> Launched {
    let Ok(exe) = std::env::current_exe() else {
        return Launched {
            packaged: false,
            said: None,
            place: Place::Drag,
        };
    };
    let bundled = exe.with_file_name("argosd");
    let packaged = bundled.is_file();
    // His make install window carries no argosd: it asks launchd and the socket nothing.
    if !packaged {
        return Launched {
            packaged,
            said: None,
            place: Place::Drag,
        };
    }
    let layout = Layout::of(user_home);
    let found = Found {
        binary: layout.argosd.exists(),
        plist: layout.plist.exists(),
        loaded: launchd::loaded(),
        running: launchd::running(&layout.home),
    };
    // The allowlist compares real paths, both sides.
    let program = fs::canonicalize(&exe).unwrap_or(exe);
    let home = fs::canonicalize(user_home).unwrap_or_else(|_| user_home.to_path_buf());
    let place = install::place(&program, &home);
    // A loaded job is booted out only when the rule found no argosd running (no pid, a silent
    // socket): it holds no session. A running one is `First::Running`, and nothing is touched.
    let clear = || {
        if found.loaded && !found.running {
            launchd::bootout(launchd::BOOTOUT_WITHIN)
        } else {
            Ok(())
        }
    };
    let done = match install::first_launch(packaged, found, place) {
        First::NotPackaged | First::Installed => Ok(None),
        First::Drag => Ok(Some(install::DRAG.to_string())),
        First::Running => Ok(Some(install::RUNNING.to_string())),
        First::Load => launchd::load(&layout.plist).map(|()| None),
        First::WritePlist => clear()
            .and_then(|()| launchd::write_plist(&layout, &program))
            .and_then(|()| launchd::load(&layout.plist))
            .map(|()| None),
        First::Install => clear()
            .and_then(|()| launchd::put_binary(&bundled, &layout))
            .and_then(|()| launchd::write_plist(&layout, &program))
            .and_then(|()| launchd::load(&layout.plist))
            .map(|()| Some(install::INSTALLED.to_string())),
    };
    let said = done.unwrap_or_else(|e| Some(format!("O processo de fundo não foi instalado: {e}")));
    Launched {
        packaged,
        said,
        place,
    }
}

/// The app menu's update item, his act: the open sessions counted now, the dialog, and only
/// with "reiniciar" typed and the verb clicked, the swap of `argosd upgrade`. No page and no
/// socket operation reaches here: only the native menu's event. It waits for him, so it runs
/// off the main thread; what happened is said in an alert.
pub fn upgrade(user_home: &Path) {
    // One dialog at a time, the removal's included: a second click while one is open does nothing.
    if OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    ask_and_swap(user_home);
    OPEN.store(false, Ordering::SeqCst);
}

/// One of the two dialogs (update, removal) is open.
static OPEN: AtomicBool = AtomicBool::new(false);

/// The app menu's remove item, his act: the open sessions counted now, the dialog, and only with
/// "remover" typed and the verb clicked, `launchd::remove` and the app to the Trash. Like the
/// update, only the native menu's event reaches here, off the main thread. True when argosd is
/// gone, and the window, with nothing left to show, quits.
pub fn remove(user_home: &Path) -> bool {
    if OPEN.swap(true, Ordering::SeqCst) {
        return false;
    }
    let gone = ask_and_remove(user_home);
    OPEN.store(false, Ordering::SeqCst);
    gone
}

fn ask_and_remove(user_home: &Path) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let bundled = exe.with_file_name("argosd");
    if !bundled.is_file() {
        return false;
    }
    let icon = icon(&exe);
    let text = install::remove_dialog(open_sessions(&bundled));
    let answered = osascript(install::REMOVE_SCRIPT, &[&text, &icon]);
    let (ended_well, printed) = answered.unwrap_or((false, String::new()));
    if !install::remove_answer(ended_well, &printed) {
        return false;
    }
    if let Err(e) = launchd::remove(&Layout::of(user_home)) {
        let _ = osascript(install::UPGRADE_RESULT_SCRIPT, &[&e, &icon]);
        return false;
    }
    let program = fs::canonicalize(&exe).unwrap_or(exe);
    let app = bundle(&program);
    if app.is_some_and(|a| to_trash(a).is_ok()) {
        let _ = osascript(install::UPGRADE_RESULT_SCRIPT, &[install::REMOVED, &icon]);
    } else {
        let _ = osascript(
            install::UPGRADE_RESULT_SCRIPT,
            &[install::TRASH_REFUSED, &icon],
        );
        // The Finder, with the app selected, for him to drag it.
        if let Some(a) = app {
            let _ = Command::new("/usr/bin/open").arg("-R").arg(a).status();
        }
    }
    true
}

/// The `.app` the window runs from: `<bundle>.app/Contents/MacOS/<program>`.
fn bundle(program: &Path) -> Option<&Path> {
    program
        .parent()?
        .parent()?
        .parent()
        .filter(|b| b.extension().is_some_and(|x| x == "app"))
}

/// The bundle to the system's Trash, where the Finder's "Put Back" returns it, by
/// `NSFileManager`, which asks no permission (the Finder by AppleScript would ask for Automation).
fn to_trash(bundle: &Path) -> Result<(), String> {
    use objc2_foundation::{NSFileManager, NSURL};
    let url = NSURL::from_directory_path(bundle).ok_or("caminho inválido")?;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| e.localizedDescription().to_string())
}

fn ask_and_swap(user_home: &Path) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let bundled = exe.with_file_name("argosd");
    if !bundled.is_file() {
        return;
    }
    let icon = icon(&exe);
    let text = install::upgrade_dialog(open_sessions(&bundled));
    let answered = osascript(install::UPGRADE_SCRIPT, &[&text, &icon]);
    let (ended_well, printed) = answered.unwrap_or((false, String::new()));
    if install::dialog_answer(ended_well, &printed) == Answer::No {
        return;
    }
    // The dialog waited for him: in the meantime the Terminal's argosd upgrade, or another
    // window, may have swapped it already, and a second swap would close every session again.
    let layout = Layout::of(user_home);
    let read = |p: &Path| fs::read(p).ok();
    if install::already(read(&layout.argosd).as_deref(), read(&bundled).as_deref()) {
        let _ = osascript(install::UPGRADE_RESULT_SCRIPT, &[install::ALREADY, &icon]);
        return;
    }
    let said = match launchd::swap(&bundled, &layout) {
        Ok(line) => line.to_string(),
        Err(e) => e,
    };
    let _ = osascript(install::UPGRADE_RESULT_SCRIPT, &[&said, &icon]);
}

/// How many sessions are open, by the package's own argosd as a client of the socket; None when
/// it does not answer.
fn open_sessions(argosd: &Path) -> Option<usize> {
    let out = Command::new(argosd)
        .args(["list", "--json"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let all: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let open = all
        .as_array()?
        .iter()
        .filter(|s| s.get("open").and_then(serde_json::Value::as_bool) == Some(true))
        .count();
    Some(open)
}

/// The package's icon for the dialogs: the `.icns` in `Contents/Resources`, or an empty path,
/// which the scripts take as the system's icon.
fn icon(exe: &Path) -> String {
    let Some(resources) = exe
        .parent()
        .and_then(Path::parent)
        .map(|c| c.join("Resources"))
    else {
        return String::new();
    };
    fs::read_dir(resources)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "icns"))
        .and_then(|p| p.to_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Runs a fixed script on `osascript -`, the script by standard input and `words` as its
/// arguments, never put into the script. Some((exit ok, what it printed)), or None when
/// osascript did not run.
fn osascript(script: &str, words: &[&str]) -> Option<(bool, String)> {
    let mut child = Command::new("/usr/bin/osascript")
        .arg("-")
        .args(words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(script.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    ))
}
