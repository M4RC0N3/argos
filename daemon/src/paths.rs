//! Where argosd keeps its state, and what it starts sessions with.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use argos_core::janus::OPENING_SECS;
use argos_core::morning::{MORNING, parse_morning};

/// The MCP hub of the workspace (`cerebro/arquitetura/port-map.md`).
const HUB_HEALTH: &str = "http://127.0.0.1:4120/health";
const HUB_WAIT_SECS: u64 = 60;
/// The program of the installed window.
const WINDOW: &str = "/Applications/Argos.app/Contents/MacOS/argos";

#[derive(Clone, Debug)]
pub struct Paths {
    /// `~/.argos`: the socket and the registry.
    pub home: PathBuf,
    /// Where `argosd state` writes one record per session, from the `argos-claude` plugin's
    /// hooks: `ARGOS_STATE_DIR`, by default `<home>/state`. Read before the Janus folder.
    pub state_dir: PathBuf,
    /// Where the Janus emitter writes one state file per session.
    pub janus_dir: PathBuf,
    pub shell: String,
    pub claude: String,
    /// Whether this process opens the central.
    pub central: bool,
    /// Where the centrals beat: `<dir>/<profile>/alive`, and the default also `<dir>/alive`.
    pub central_dir: PathBuf,
    pub workspace: PathBuf,
    /// The person's home: the perfis table and policy hang from it.
    pub user_home: PathBuf,
    pub janus_poll_ms: u64,
    /// How long a session with no record of its own counts as opening after its process starts,
    /// on a Mac with the Janus folder (`argos_core::janus::without_record`).
    pub janus_opening_secs: i64,
    /// The address that says the MCP hub is up; a central waits for it. None: no wait.
    pub hub_health: Option<String>,
    /// How long a central waits for it: a dead hub never leaves him without a central.
    pub hub_wait_secs: u64,
    /// When a central's day starts, in seconds after local midnight: the first time it rests after
    /// that, a central born before gives way to a new one. None: a central lives until it falls.
    pub central_morning: Option<i64>,
    /// How long his ok to a session's company action may take (`ARGOS_CONFIRM_SECS`).
    pub confirm_secs: u64,
    /// The program of the window: only a peer that runs it is the window.
    pub window: PathBuf,
    /// His phone's passkey (`ARGOS_REMOTE_RP_ID` and `ARGOS_REMOTE_ORIGIN`, both): none, and every
    /// remote operation is refused.
    pub remote: Option<argos_core::remote::Config>,
    /// The `argos-session` plugin folder the app carries, the marketplace a profile made in the
    /// window installs from: `ARGOS_PLUGIN_DIR`, or `Resources/plugin/argos-session` beside the
    /// window's program.
    pub plugin_dir: PathBuf,
    /// Whether "Retomar todas" waits for memory (`ARGOS_WAVES_MEMORY`, `on`; `off` leaves the
    /// count of starting sessions alone).
    pub waves_memory: bool,
    /// How long (milliseconds) a resumed session with no record of its own counts as starting
    /// (`ARGOS_WAVES_SETTLE_MS`, `argos_core::waves::SETTLE_MAX_MS`).
    pub waves_settle_ms: i64,
    /// How many sessions may be awake before the queue holds the next (`ARGOS_WAVES_AWAKE_MAX`,
    /// `argos_core::queue::AWAKE_MAX`).
    pub waves_awake_max: usize,
    /// How long (seconds) a row rests before it sleeps (`ARGOS_SLEEP_AFTER_SECS`,
    /// `argos_core::sleep::SLEEP_AFTER`; `off` turns the sleep off).
    pub sleep_after_secs: Option<i64>,
    /// How long (seconds) a sleeping row with a message waits before another wake, after one that
    /// did not open it (`ARGOS_MAIL_WAKE_AGAIN_SECS`, `argos_core::mail::WAKE_AGAIN`).
    pub mail_wake_again_secs: i64,
    /// The environment of this process; a session takes only `ENV_KEEP` from it.
    pub inherited: BTreeMap<String, String>,
}

impl Paths {
    /// From this process's environment: `ARGOS_HOME` (`~/.argos`), `ARGOS_JANUS_DIR`
    /// (`~/.janus/sessions`), `ARGOS_SHELL` (`/bin/zsh`), `ARGOS_CLAUDE` (`claude`),
    /// `ARGOS_CENTRAL` (`on`; `off` turns it off), `ARGOS_CENTRAL_DIR`
    /// (`~/.cache/central`), `ARGOS_WORKSPACE` (`~/workspace`), `ARGOS_JANUS_POLL_MS`
    /// (`1000`), `ARGOS_HUB_HEALTH` (`http://127.0.0.1:4120/health`; `off` turns the wait off),
    /// `ARGOS_HUB_WAIT_SECS` (`60`), `ARGOS_CENTRAL_MORNING` (`05:00`, local; `HH:MM` or
    /// `HH:MM:SS`, and `off` or anything else turns the new central of the morning off) and
    /// `ARGOS_WINDOW` (`/Applications/Argos.app/Contents/MacOS/argos`) and `ARGOS_PLUGIN_DIR`
    /// (`Resources/plugin/argos-session` beside the window's program), `ARGOS_WAVES_MEMORY` (`on`;
    /// `off` turns the memory gate of "Retomar todas" off) `ARGOS_WAVES_SETTLE_MS` (`30000`) and `ARGOS_SLEEP_AFTER_SECS` (`10800`; `off` turns the
    /// sleep of idle rows off).
    pub fn from_env() -> io::Result<Paths> {
        let vars = std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect();
        Paths::from_vars(vars)
    }

    fn from_vars(vars: BTreeMap<String, String>) -> io::Result<Paths> {
        let home = vars
            .get("HOME")
            .filter(|h| !h.is_empty())
            // Windows names the person's folder USERPROFILE; HOME is there only when set by hand.
            .or_else(|| vars.get("USERPROFILE").filter(|_| cfg!(windows)))
            .filter(|h| !h.is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME não está definido"))?;
        let path = |var: &str, default: &str| {
            vars.get(var)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(default))
        };
        let text = |var: &str, default: &str| {
            vars.get(var)
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| default.to_string())
        };
        let argos = path("ARGOS_HOME", ".argos");
        let state_dir = vars
            .get("ARGOS_STATE_DIR")
            .filter(|v| !v.is_empty())
            .map_or_else(|| argos.join("state"), PathBuf::from);
        #[allow(unused_mut)]
        let mut paths = Paths {
            home: argos,
            state_dir,
            janus_dir: path("ARGOS_JANUS_DIR", ".janus/sessions"),
            shell: text("ARGOS_SHELL", "/bin/zsh"),
            claude: text("ARGOS_CLAUDE", "claude"),
            central: vars.get("ARGOS_CENTRAL").map(String::as_str) != Some("off"),
            central_dir: path("ARGOS_CENTRAL_DIR", ".cache/central"),
            workspace: path("ARGOS_WORKSPACE", "workspace"),
            janus_poll_ms: vars
                .get("ARGOS_JANUS_POLL_MS")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1000),
            janus_opening_secs: vars
                .get("ARGOS_JANUS_OPENING_SECS")
                .and_then(|v| v.parse().ok())
                .unwrap_or(OPENING_SECS),
            hub_health: Some(text("ARGOS_HUB_HEALTH", HUB_HEALTH)).filter(|h| h != "off"),
            hub_wait_secs: vars
                .get("ARGOS_HUB_WAIT_SECS")
                .and_then(|v| v.parse().ok())
                .unwrap_or(HUB_WAIT_SECS),
            central_morning: vars
                .get("ARGOS_CENTRAL_MORNING")
                .map_or(Some(MORNING), |v| parse_morning(v)),
            confirm_secs: vars
                .get("ARGOS_CONFIRM_SECS")
                .and_then(|v| v.parse().ok())
                .filter(|s| *s > 0)
                .unwrap_or(argos_core::confirm::CONFIRM_SECS),
            window: PathBuf::from(text("ARGOS_WINDOW", WINDOW)),
            remote: argos_core::remote::Config::of(
                vars.get("ARGOS_REMOTE_RP_ID").map(String::as_str),
                vars.get("ARGOS_REMOTE_ORIGIN").map(String::as_str),
            ),
            plugin_dir: vars
                .get("ARGOS_PLUGIN_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    let window = PathBuf::from(text("ARGOS_WINDOW", WINDOW));
                    window
                        .parent()
                        .and_then(Path::parent)
                        .map(|contents| contents.join("Resources/plugin/argos-session"))
                        .unwrap_or_default()
                }),
            waves_memory: vars.get("ARGOS_WAVES_MEMORY").map(String::as_str) != Some("off"),
            waves_settle_ms: vars
                .get("ARGOS_WAVES_SETTLE_MS")
                .and_then(|v| v.parse().ok())
                .filter(|s| *s > 0)
                .unwrap_or(argos_core::waves::SETTLE_MAX_MS),
            waves_awake_max: vars
                .get("ARGOS_WAVES_AWAKE_MAX")
                .and_then(|v| v.parse().ok())
                .filter(|n| *n > 0)
                .unwrap_or(argos_core::queue::AWAKE_MAX),
            mail_wake_again_secs: vars
                .get("ARGOS_MAIL_WAKE_AGAIN_SECS")
                .and_then(|v| v.parse().ok())
                .filter(|s: &i64| *s > 0)
                .unwrap_or(argos_core::mail::WAKE_AGAIN),
            sleep_after_secs: match vars.get("ARGOS_SLEEP_AFTER_SECS").map(String::as_str) {
                Some("off") => None,
                Some(v) => Some(
                    v.parse()
                        .ok()
                        .filter(|s: &i64| *s > 0)
                        .unwrap_or(argos_core::sleep::SLEEP_AFTER),
                ),
                None => Some(argos_core::sleep::SLEEP_AFTER),
            },
            user_home: home,
            inherited: vars,
        };
        #[cfg(windows)]
        windows_defaults(&mut paths);
        #[cfg(target_os = "linux")]
        linux_defaults(&mut paths);
        // A standalone build opens no central and waits for no MCP hub, unless a variable says so.
        if cfg!(feature = "standalone") {
            if !paths.inherited.contains_key("ARGOS_CENTRAL") {
                paths.central = false;
            }
            if !paths.inherited.contains_key("ARGOS_HUB_HEALTH") {
                paths.hub_health = None;
            }
        }
        Ok(paths)
    }
}

/// What differs on Windows when no variable says otherwise: PowerShell for the column terminal
/// (`pwsh.exe` on the PATH, else Windows PowerShell), no central and no MCP hub to wait for, and
/// the window and the plugin beside argosd's own program, where the installer puts them.
#[cfg(windows)]
fn windows_defaults(paths: &mut Paths) {
    let var = |name: &str| {
        paths
            .inherited
            .iter()
            .find(|(k, v)| k.eq_ignore_ascii_case(name) && !v.is_empty())
            .map(|(_, v)| v.clone())
    };
    if var("ARGOS_SHELL").is_none() {
        let pwsh = var("PATH").and_then(|path| {
            path.split(';')
                .map(|dir| Path::new(dir.trim().trim_matches('"')).join("pwsh.exe"))
                .find(|p| p.is_file())
        });
        let root = var("SystemRoot").unwrap_or_else(|| r"C:\Windows".to_string());
        paths.shell =
            argos_core::windows::pick_shell(pwsh.as_deref().and_then(Path::to_str), &root);
    }
    if var("ARGOS_CENTRAL").is_none() {
        paths.central = false;
    }
    if var("ARGOS_HUB_HEALTH").is_none() {
        paths.hub_health = None;
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    if let Some(dir) = beside {
        if var("ARGOS_WINDOW").is_none() {
            paths.window = dir.join("argos.exe");
        }
        if var("ARGOS_PLUGIN_DIR").is_none() {
            paths.plugin_dir = dir.join("plugin").join("argos-session");
        }
    }
}

/// What differs on Linux when no variable says otherwise: the account's login shell for the column
/// terminal (sessions are born by a POSIX one, `server.rs`), and the window and the plugin where
/// the package puts them, beside argosd's own program (`argos_core::linux::installed`).
#[cfg(target_os = "linux")]
fn linux_defaults(paths: &mut Paths) {
    let set = |name: &str| paths.inherited.get(name).is_some_and(|v| !v.is_empty());
    let (shell, window, plugin) = (
        set("ARGOS_SHELL"),
        set("ARGOS_WINDOW"),
        set("ARGOS_PLUGIN_DIR"),
    );
    if !shell {
        paths.shell = argos_core::linux::login_shell(
            account_shell().as_deref(),
            paths.inherited.get("SHELL").map(String::as_str),
        );
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    if let Some(dir) = beside {
        let installed = pieces_beside(&dir, &paths.user_home, &paths.inherited);
        if !window {
            paths.window = installed.window;
        }
        if !plugin {
            paths.plugin_dir = installed.plugin_dir;
        }
    }
}

/// The window and the plugin of an argosd whose program is in `dir`: through `atual` when this
/// argosd is the installed one (`linux::through_current`), else beside it. Through `atual`, an
/// update that points it at a new version makes the new window the one this argosd accepts (the
/// lock reads the window's path again at each connection), with no restart that would close the
/// sessions; and the plugin's folder, which the account keeps, outlives the old version.
#[cfg(target_os = "linux")]
fn pieces_beside(
    dir: &Path,
    user_home: &Path,
    inherited: &BTreeMap<String, String>,
) -> argos_core::linux::Installed {
    let var = |k: &str| inherited.get(k).map(String::as_str);
    let at = argos_core::linux::layout(user_home, var("XDG_DATA_HOME"), var("XDG_CONFIG_HOME"));
    let current_bin = std::fs::canonicalize(at.current.join("usr").join("bin")).ok();
    let named = argos_core::linux::through_current(dir, &at.current, current_bin.as_deref());
    argos_core::linux::installed(&named)
}

/// The login shell the account database names for this process's user (`pw_shell`).
#[cfg(target_os = "linux")]
fn account_shell() -> Option<String> {
    use std::ffi::CStr;
    // SAFETY: `pwd`, `buf` and `out` are live locals for the call; `buf` holds `buf.len()` bytes,
    // and `pw_shell` points into `buf` while it lives.
    unsafe {
        let mut pwd: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 16 * 1024];
        let mut out: *mut libc::passwd = std::ptr::null_mut();
        let got = libc::getpwuid_r(
            libc::getuid(),
            &mut pwd,
            buf.as_mut_ptr(),
            buf.len(),
            &mut out,
        );
        if got != 0 || out.is_null() || pwd.pw_shell.is_null() {
            return None;
        }
        CStr::from_ptr(pwd.pw_shell)
            .to_str()
            .ok()
            .map(str::to_string)
    }
}

/// `home/argosd.sock` on Unix, a pipe of the home's on Windows (`transport::address`).
pub fn socket_path(home: &Path) -> PathBuf {
    crate::transport::address(home)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn the_central_waits_for_the_hub_by_default() {
        let p = Paths::from_vars(vars(&[("HOME", "/Users/v")])).unwrap();
        assert_eq!(
            p.hub_health.as_deref(),
            Some("http://127.0.0.1:4120/health")
        );
        assert_eq!(p.hub_wait_secs, 60);
    }

    #[test]
    fn a_central_lives_from_one_morning_to_the_next_unless_told_otherwise() {
        let p = Paths::from_vars(vars(&[("HOME", "/Users/v")])).unwrap();
        assert_eq!(p.central_morning, Some(5 * 3600));
        let at = |v: &str| {
            Paths::from_vars(vars(&[("HOME", "/Users/v"), ("ARGOS_CENTRAL_MORNING", v)]))
                .unwrap()
                .central_morning
        };
        assert_eq!(at("06:30"), Some(6 * 3600 + 30 * 60));
        assert_eq!(at("off"), None);
        assert_eq!(at("6h"), None);
    }

    #[test]
    fn the_wait_for_the_hub_can_change_or_go() {
        let p = Paths::from_vars(vars(&[
            ("HOME", "/Users/v"),
            ("ARGOS_HUB_HEALTH", "http://127.0.0.1:9/h"),
            ("ARGOS_HUB_WAIT_SECS", "5"),
        ]))
        .unwrap();
        assert_eq!(p.hub_health.as_deref(), Some("http://127.0.0.1:9/h"));
        assert_eq!(p.hub_wait_secs, 5);
        let off = Paths::from_vars(vars(&[("HOME", "/Users/v"), ("ARGOS_HUB_HEALTH", "off")]));
        assert_eq!(off.unwrap().hub_health, None);
    }

    #[test]
    fn the_window_is_the_installed_app_unless_told_otherwise() {
        let p = Paths::from_vars(vars(&[("HOME", "/Users/v")])).unwrap();
        #[cfg(not(target_os = "linux"))]
        assert_eq!(
            p.window,
            PathBuf::from("/Applications/Argos.app/Contents/MacOS/argos")
        );
        // On Linux the package puts the window beside argosd's own program.
        #[cfg(target_os = "linux")]
        assert_eq!(
            p.window,
            std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join("argos")
        );
        let dev = Paths::from_vars(vars(&[
            ("HOME", "/Users/v"),
            ("ARGOS_WINDOW", "/tmp/janela-teste/argos"),
        ]))
        .unwrap();
        assert_eq!(dev.window, PathBuf::from("/tmp/janela-teste/argos"));
    }

    /// An installed argosd names the window and the plugin through `atual`: after an update
    /// points `atual` at a new version, the new window is the one it accepts, with no restart
    /// (review of #167 at e8322f7), and the plugin's folder outlives the old version.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_installed_argosd_finds_the_window_through_atual() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join(".local/share/argos");
        for v in ["0.1.0-a", "0.1.0-b"] {
            let bin = root.join(v).join("usr/bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join("argos"), v).unwrap();
        }
        std::os::unix::fs::symlink("0.1.0-a", root.join("atual")).unwrap();
        let running = std::fs::canonicalize(root.join("0.1.0-a/usr/bin")).unwrap();
        let got = pieces_beside(&running, home.path(), &BTreeMap::new());
        assert_eq!(got.window, root.join("atual/usr/bin/argos"));
        assert_eq!(
            got.plugin_dir,
            root.join("atual/usr/lib/Argos/plugin/argos-session")
        );
        // The update: `atual` moves to the new version while this argosd runs from the old one.
        std::fs::remove_file(root.join("atual")).unwrap();
        std::os::unix::fs::symlink("0.1.0-b", root.join("atual")).unwrap();
        assert_eq!(
            std::fs::canonicalize(&got.window).unwrap(),
            std::fs::canonicalize(root.join("0.1.0-b/usr/bin/argos")).unwrap()
        );
        // An argosd that is not the installed one: its own folder.
        let elsewhere = home.path().join("dev/bin");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let other = pieces_beside(&elsewhere, home.path(), &BTreeMap::new());
        assert_eq!(other.window, elsewhere.join("argos"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn on_linux_the_shell_is_the_accounts_unless_told_otherwise() {
        let set = Paths::from_vars(vars(&[("HOME", "/h"), ("ARGOS_SHELL", "/bin/x")])).unwrap();
        assert_eq!(set.shell, "/bin/x");
        // With no variable, what the account database says, else $SHELL, else /bin/sh: never zsh
        // by default, which a Linux account may not have.
        let p = Paths::from_vars(vars(&[("HOME", "/h"), ("SHELL", "/bin/y")])).unwrap();
        let expected =
            argos_core::linux::login_shell(super::account_shell().as_deref(), Some("/bin/y"));
        assert_eq!(p.shell, expected);
    }

    #[test]
    fn defaults_hang_from_the_home() {
        let p = Paths::from_vars(vars(&[("HOME", "/Users/v")])).unwrap();
        assert_eq!(p.home, PathBuf::from("/Users/v/.argos"));
        assert_eq!(p.janus_dir, PathBuf::from("/Users/v/.janus/sessions"));
        #[cfg(not(target_os = "linux"))]
        assert_eq!(
            (p.shell.as_str(), p.claude.as_str()),
            ("/bin/zsh", "claude")
        );
        // On Linux the shell is the account's login shell, never a bare name.
        #[cfg(target_os = "linux")]
        assert!(
            p.shell.starts_with('/') && p.claude == "claude",
            "{}",
            p.shell
        );
        assert!(p.central);
        assert_eq!(p.central_dir, PathBuf::from("/Users/v/.cache/central"));
        assert_eq!(p.workspace, PathBuf::from("/Users/v/workspace"));
        assert_eq!(p.user_home, PathBuf::from("/Users/v"));
        assert_eq!(p.janus_poll_ms, 1000);
        assert_eq!(p.janus_opening_secs, 120);
        assert_eq!(
            socket_path(&p.home),
            PathBuf::from("/Users/v/.argos/argosd.sock")
        );
    }

    #[test]
    fn the_environment_overrides() {
        let p = Paths::from_vars(vars(&[
            ("HOME", "/Users/v"),
            ("ARGOS_HOME", "/tmp/a"),
            ("ARGOS_CENTRAL", "off"),
            ("ARGOS_JANUS_POLL_MS", "100"),
            ("ARGOS_JANUS_OPENING_SECS", "5"),
            ("ARGOS_SHELL", "/bin/sh"),
        ]))
        .unwrap();
        assert_eq!(p.home, PathBuf::from("/tmp/a"));
        assert!(!p.central);
        assert_eq!(p.janus_poll_ms, 100);
        assert_eq!(p.janus_opening_secs, 5);
        assert_eq!(p.shell, "/bin/sh");
        assert!(Paths::from_vars(vars(&[])).is_err());
    }
}
