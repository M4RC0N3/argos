//! The installed argosd and its LaunchAgent, on the Mac: what `make install-daemon` and
//! `make restart-daemon` do, for the packaged window's first launch and for `argosd upgrade`.
//! The rules are
//! `argos_core::install`; this only runs `launchctl` and moves files.

use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use argos_core::install::{self, Fill, LABEL, Layout};

/// `make install-daemon`'s template, the one file both fill.
pub const TEMPLATE: &str = include_str!("../../launchd/com.melo.argosd.plist.in");

/// How long a `bootout` may take before nothing is replaced (`RESTART_WAIT` of the Makefile).
pub const BOOTOUT_WITHIN: Duration = Duration::from_secs(10);

fn domain() -> String {
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    format!("gui/{uid}")
}

fn job() -> String {
    format!("{}/{LABEL}", domain())
}

fn launchctl(args: &[&str]) -> io::Result<bool> {
    Command::new("/bin/launchctl")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
}

/// `launchctl print` answers for the job.
pub fn loaded() -> bool {
    launchctl(&["print", &job()]).unwrap_or(false)
}

/// The job's process, from `launchctl print` (its `pid = N` line); None when it is not loaded or
/// has no process.
pub fn pid() -> Option<u32> {
    let out = Command::new("/bin/launchctl")
        .args(["print", &job()])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|line| line.trim().strip_prefix("pid = ")?.trim().parse().ok())
}

/// An argosd runs for this home: the job has a process, or the socket answers. Either way it
/// holds sessions, and nothing here may boot it out.
pub fn running(home: &Path) -> bool {
    pid().is_some() || std::os::unix::net::UnixStream::connect(crate::socket_path(home)).is_ok()
}

/// `launchctl enable` and `bootstrap` of the plist, as `make install-daemon` (`Makefile:158`).
pub fn load(plist: &Path) -> io::Result<()> {
    launchctl(&["enable", &job()])?;
    let plist = plist
        .to_str()
        .ok_or_else(|| io::Error::other("o caminho do LaunchAgent não é texto"))?;
    if launchctl(&["bootstrap", &domain(), plist])? {
        Ok(())
    } else {
        Err(io::Error::other(
            "o launchctl bootstrap recusou o LaunchAgent",
        ))
    }
}

/// `bootout`, then waits for the job to be gone, as `make restart-daemon`: every open session
/// closes here. An error when it is still there after `within`.
pub fn bootout(within: Duration) -> io::Result<()> {
    let _ = launchctl(&["bootout", &job()]);
    let until = Instant::now() + within;
    while loaded() {
        if Instant::now() >= until {
            return Err(io::Error::other(format!(
                "o argosd antigo não saiu em {} s",
                within.as_secs()
            )));
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

/// `source` to `~/.argos/bin/argosd` through `argosd.new` and a rename, as `make install-daemon`:
/// a process running the old file keeps its own. The folders are `0700`.
pub fn put_binary(source: &Path, layout: &Layout) -> io::Result<()> {
    let bin = layout
        .argosd
        .parent()
        .ok_or_else(|| io::Error::other("~/.argos/bin"))?;
    for dir in [layout.home.as_path(), bin] {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    fs::copy(source, &layout.staged)?;
    fs::set_permissions(&layout.staged, fs::Permissions::from_mode(0o755))?;
    fs::rename(&layout.staged, &layout.argosd)
}

/// The LaunchAgent, from the template, with `window` as argosd's `ARGOS_WINDOW`; written
/// through a `.new` and a rename.
pub fn write_plist(layout: &Layout, window: &Path) -> io::Result<()> {
    let lang = std::env::var("LANG")
        .ok()
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "en_US.UTF-8".into());
    let fill = Fill {
        argosd: &layout.argosd,
        log: &layout.log,
        lang: &lang,
        window,
    };
    let text = install::launch_agent(TEMPLATE, &fill).map_err(io::Error::other)?;
    if let Some(dir) = layout.plist.parent() {
        fs::create_dir_all(dir)?;
    }
    let staged = layout.plist.with_extension("plist.new");
    fs::write(&staged, text)?;
    fs::rename(&staged, &layout.plist)
}

/// After his "remover", what the window's remove item does before the app goes to the Trash:
/// `bootout` (every open session closes here), then the LaunchAgent goes. A `bootout` that does
/// not end within [`BOOTOUT_WITHIN`] removes nothing more, and a pause on disk nothing at all. `~/.argos` stays whole, its binary
/// included, as `make uninstall` leaves it.
pub fn remove(layout: &Layout) -> Result<(), String> {
    // Before the bootout: while the sessions are paused, nothing is removed.
    if let Some(refusal) = crate::pause::remove_refusal(&layout.home) {
        return Err(refusal.into());
    }
    bootout(BOOTOUT_WITHIN).map_err(|_| install::REMOVE_STUCK.to_string())?;
    match fs::remove_file(&layout.plist) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(install::plist_stays(&e.to_string(), &layout.plist)),
    }
}

/// After his "reiniciar", what `argosd upgrade` and the window's update item do: `bootout`,
/// `source` to `~/.argos/bin/argosd`, and `bootstrap`, which runs with the old binary or the new
/// one, so argosd comes back either way. Every open session closes here. The phrase says what
/// happened.
pub fn swap(source: &Path, layout: &Layout) -> Result<&'static str, String> {
    // Before the bootout: while the sessions are paused, nothing is restarted.
    if let Some(refusal) = crate::pause::restart_refusal(&layout.home, running(&layout.home)) {
        return Err(refusal.into());
    }
    // The sessions close in waves first, the central last; the bootout takes what is left.
    crate::cli::drain_before_restart(&layout.home)?;
    bootout(BOOTOUT_WITHIN).map_err(|e| format!("{e}; nada foi trocado."))?;
    let put = put_binary(source, layout);
    load(&layout.plist).map_err(|e| install::not_back(&e.to_string(), &domain(), &layout.plist))?;
    match put {
        Ok(()) => Ok(install::UPDATED),
        Err(e) => Err(format!(
            "O binário novo não foi posto ({e}); o argosd voltou com o de antes."
        )),
    }
}
