//! The AppImage installs itself, with no root.
//!
//! An AppImage runs from a mount whose folder changes at each opening and goes away with the
//! window: argosd cannot run from it, and the window's lock would refuse a reopened window with
//! another path. So the first time the window runs from the AppImage it takes it apart in a folder
//! of its own (`argos_core::linux::layout`), points `atual` at it, writes the menu entry and the
//! user unit of systemd, links `~/.argos/bin/argosd`, and starts the installed window instead.
//! Installing never restarts an argosd that answers: updating it is an act of his.
//! The rules (where, what each file says, when) are `argos_core::linux`'s; this is only the IO.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use argos_core::linux::{
    Layout, Placement, desktop_entry, from_the_mount, layout, placement, unit,
};

/// The unit's name, as the window's `kickstart` starts it.
const UNIT: &str = crate::client::SYSTEMD_UNIT;

fn env_layout() -> Option<Layout> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let var = |k: &str| std::env::var(k).ok();
    Some(layout(
        &home,
        var("XDG_DATA_HOME").as_deref(),
        var("XDG_CONFIG_HOME").as_deref(),
    ))
}

/// Called first thing in `main`: when the window runs from the AppImage, installs it and starts
/// the installed window, and the process ends here. Anywhere else, returns and the window runs.
/// A failed install says why and ends: the window never runs from the mount.
pub fn settle() {
    let (Ok(exe), Some(at)) = (std::env::current_exe(), env_layout()) else {
        return;
    };
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
    if placement(&exe, &at.root, appimage.as_deref()) != Placement::FromAppImage {
        return;
    }
    let Some(appimage) = appimage else { return };
    match install(&at, &appimage, &exe) {
        Ok(window) => {
            let vars: BTreeMap<String, String> = std::env::vars().collect();
            let mut command = Command::new(&window);
            command.args(std::env::args_os().skip(1));
            for key in from_the_mount(&vars) {
                command.env_remove(key);
            }
            // The PATH keeps what is not the mount's.
            if let Some(path) = argos_core::linux::path_without_mount(&vars) {
                command.env("PATH", path);
            }
            // Its own session: the mount, and the runtime waiting on this process, end here.
            // SAFETY: setsid is async-signal-safe and touches nothing of the parent.
            unsafe {
                command.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                });
            }
            match command.stdin(Stdio::null()).spawn() {
                Ok(_) => std::process::exit(0),
                Err(e) => refuse(&format!("a janela instalada não abriu: {e}")),
            }
        }
        Err(e) => refuse(&format!("a instalação não terminou ({e})")),
    }
}

/// The window never runs from the mount: its path would change at each opening, and an argosd
/// started beside it would lose its program when the window closed.
fn refuse(why: &str) -> ! {
    eprintln!("argos: {why}. A AppImage não abre montada; nada foi aberto.");
    std::process::exit(1)
}

/// Whether this window runs from the AppImage's mount (only when `settle` could not install).
pub fn mounted() -> bool {
    let (Ok(exe), Some(at)) = (std::env::current_exe(), env_layout()) else {
        return false;
    };
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
    placement(&exe, &at.root, appimage.as_deref()) == Placement::FromAppImage
}

fn private_dir(dir: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// Writes `text` at `path` by a rename, so nobody reads half a file.
fn write_file(path: &Path, text: &str, mode: u32) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("novo");
    {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(mode)
            .open(&tmp)?;
        io::Write::write_all(&mut file, text.as_bytes())?;
        file.sync_all()?;
    }
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    fs::rename(&tmp, path)
}

/// Points `link` at `target`, by a rename of a new link over the old one.
fn point(link: &Path, target: &Path) -> io::Result<()> {
    let tmp = link.with_extension("novo");
    let _ = fs::remove_file(&tmp);
    std::os::unix::fs::symlink(target, &tmp)?;
    fs::rename(&tmp, link)
}

/// Whether an argosd answers on this account's socket.
fn argosd_answers() -> bool {
    argosd::Paths::from_env()
        .map(|p| std::os::unix::net::UnixStream::connect(argosd::socket_path(&p.home)).is_ok())
        .unwrap_or(false)
}

fn systemctl(args: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Installs the AppImage at `appimage` (whose window is `exe`) and returns the installed window.
fn install(at: &Layout, appimage: &Path, exe: &Path) -> io::Result<PathBuf> {
    let id = argos_core::linux::version_id(env!("CARGO_PKG_VERSION"), &fs::read(exe)?);
    let dir = at.version(&id);
    private_dir(&at.root)?;
    if !dir.join("AppRun").exists() {
        let tmp = at.root.join(format!(".novo-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        private_dir(&tmp)?;
        let status = Command::new(appimage)
            .arg("--appimage-extract")
            .current_dir(&tmp)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()?;
        if !status.success() {
            let _ = fs::remove_dir_all(&tmp);
            return Err(io::Error::other(format!(
                "a AppImage não se desmontou ({status})"
            )));
        }
        let _ = fs::remove_dir_all(&dir);
        fs::rename(tmp.join("squashfs-root"), &dir)?;
        let _ = fs::remove_dir_all(&tmp);
    }
    point(&at.current, Path::new(&id))?;
    // ~/.argos as argosd keeps it, its log private before systemd appends to it, and the link the
    // plugin's hooks and MCP server use.
    let argos = at
        .argosd_link
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| io::Error::other("~/.argos"))?;
    private_dir(argos)?;
    private_dir(at.argosd_link.parent().unwrap_or(argos))?;
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(argos.join("argosd.log"))?;
    point(
        &at.argosd_link,
        &at.current.join("usr").join("bin").join("argosd"),
    )?;
    write_file(&at.desktop, &desktop_entry(&at.current), 0o644)?;
    write_file(&at.unit, &unit(&at.current), 0o644)?;
    // With no user manager of systemd (a container, WSL) the window's kickstart starts argosd.
    if systemctl(&["daemon-reload"]) {
        if argosd_answers() {
            systemctl(&["enable", UNIT]);
        } else {
            systemctl(&["enable", "--now", UNIT]);
        }
    }
    sweep(at, &id);
    Ok(at.current.join("AppRun"))
}

/// Takes away the versions other than `keep` that no process runs from (an argosd of before keeps
/// its own until he updates it).
fn sweep(at: &Layout, keep: &str) {
    let Ok(entries) = fs::read_dir(&at.root) else {
        return;
    };
    let running = running_programs();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let path = entry.path();
        let name = name.to_string_lossy();
        if name == keep
            || name == argos_core::linux::CURRENT
            || name.starts_with('.')
            || !path.is_dir()
            || running.iter().any(|exe| exe.starts_with(&path))
        {
            continue;
        }
        let _ = fs::remove_dir_all(&path);
    }
}

/// The programs of this account's processes (`/proc/<pid>/exe`, readable only for its own).
fn running_programs() -> Vec<PathBuf> {
    processes().into_iter().map(|(_, exe)| exe).collect()
}

/// This account's processes and their programs.
fn processes() -> Vec<(libc::pid_t, PathBuf)> {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let pid = e.file_name().to_str()?.parse().ok()?;
            Some((pid, fs::read_link(e.path().join("exe")).ok()?))
        })
        .collect()
}

/// Ends (SIGTERM) every process of this account that runs from `root`, but this one.
fn stop_installed(root: &Path) {
    let me = std::process::id() as libc::pid_t;
    for (pid, exe) in processes() {
        if pid != me && exe.starts_with(root) {
            // SAFETY: kill has no memory preconditions; a pid gone since is an error we ignore.
            unsafe {
                libc::kill(pid, libc::SIGTERM);
            }
        }
    }
}

/// `argos --desinstalar`: stops and takes away the unit, the menu entry, the link and every
/// version; `~/.argos` stays. Stopping argosd closes every open session, so it says how many and
/// asks for "remover" typed first.
pub fn uninstall() -> i32 {
    let Some(at) = env_layout() else {
        eprintln!("argos: falta HOME.");
        return 1;
    };
    let open = open_sessions();
    let mut answer = String::new();
    println!(
        "Remover fecha as {open} sessões abertas. O estado em ~/.argos fica onde está.\nDigite remover para seguir:"
    );
    if io::stdin().read_line(&mut answer).is_err() || answer.trim() != "remover" {
        println!("Nada foi removido.");
        return 1;
    }
    systemctl(&["disable", "--now", UNIT]);
    // An argosd the window started without systemd, and the windows, end too: nothing runs from
    // a folder about to go.
    stop_installed(&at.root);
    let _ = fs::remove_file(&at.unit);
    systemctl(&["daemon-reload"]);
    let _ = fs::remove_file(&at.desktop);
    let _ = fs::remove_file(&at.argosd_link);
    let _ = fs::remove_dir_all(&at.root);
    println!("O Argos saiu desta conta. ~/.argos ficou.");
    0
}

/// How many sessions are open, by the installed argosd's own list; 0 when nothing answers.
fn open_sessions() -> usize {
    let Some(at) = env_layout() else { return 0 };
    let Ok(out) = Command::new(&at.argosd_link)
        .args(["list", "--json"])
        .stderr(Stdio::null())
        .output()
    else {
        return 0;
    };
    serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
        .map(|rows| {
            rows.iter()
                .filter(|r| r.get("open").and_then(serde_json::Value::as_bool) == Some(true))
                .count()
        })
        .unwrap_or(0)
}
