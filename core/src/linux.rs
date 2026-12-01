//! How argosd finds its pieces and its shells on Linux.
//!
//! On the Mac the shell is `/bin/zsh`, the window is in `/Applications` and the plugin in the app's
//! `Resources`. On Linux none of that is fixed: the column terminal is the user's login shell (the
//! one `/etc/passwd` names), a session is born by a POSIX shell (its command line is quoted for
//! one), and the window and the plugin come from the package, beside argosd's own program.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The shell when neither the account nor the environment names one.
pub const FALLBACK_SHELL: &str = "/bin/sh";

/// The shells that read a command line quoted by `launch::quote` as it was meant: the POSIX family.
/// fish, nushell, xonsh and the others read quotes their own way, so a session is not born by them.
const POSIX_SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "mksh", "ash", "yash"];

/// The account's login shell: the one the account database names (`pw_shell`), else `$SHELL`,
/// else `/bin/sh`. Only an absolute path counts: an empty field or a bare name says nothing.
pub fn login_shell(passwd: Option<&str>, env: Option<&str>) -> String {
    [passwd, env]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| s.starts_with('/') && s.len() > 1)
        .unwrap_or(FALLBACK_SHELL)
        .to_string()
}

/// The shell a session is born by (`<shell> -l -i -c '<command>'`): the login shell when it is a
/// POSIX one, else `/bin/sh`, which still reads `~/.profile` as a login shell.
pub fn session_shell(login: &str) -> &str {
    let name = Path::new(login)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    if POSIX_SHELLS.contains(&name) {
        login
    } else {
        FALLBACK_SHELL
    }
}

/// Where the package puts the window and the plugin, from the folder of argosd's own program: the
/// window beside it (`usr/bin/argos`), the plugin in the app's resources
/// (`usr/lib/Argos/plugin/argos-session`, Tauri's resource folder on Linux).
pub struct Installed {
    pub window: PathBuf,
    pub plugin_dir: PathBuf,
}

pub fn installed(bin_dir: &Path) -> Installed {
    let root = bin_dir.parent().unwrap_or(bin_dir);
    Installed {
        window: bin_dir.join("argos"),
        plugin_dir: root
            .join("lib")
            .join("Argos")
            .join("plugin")
            .join("argos-session"),
    }
}

/// Where an install of the AppImage lives, for one account, without root: each version taken
/// apart in its own folder under `$XDG_DATA_HOME/argos` (`~/.local/share/argos`), `atual` pointing
/// at the one in use, the menu entry, the user unit of systemd, and the link `~/.argos/bin/argosd`,
/// where the plugin's hooks and its MCP server find argosd, as on the Mac.
pub struct Layout {
    pub root: PathBuf,
    pub current: PathBuf,
    pub desktop: PathBuf,
    pub unit: PathBuf,
    pub argosd_link: PathBuf,
}

impl Layout {
    /// The folder of one version (`<package version>-<mark of the window's program>`).
    pub fn version(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }
}

/// The name of the link to the version in use.
pub const CURRENT: &str = "atual";

/// The layout for `home`, with `$XDG_DATA_HOME` and `$XDG_CONFIG_HOME` when they are absolute
/// (the XDG rule: a relative value is ignored).
pub fn layout(home: &Path, data: Option<&str>, config: Option<&str>) -> Layout {
    let absolute = |v: Option<&str>| v.filter(|v| v.starts_with('/')).map(PathBuf::from);
    let data = absolute(data).unwrap_or_else(|| home.join(".local").join("share"));
    let config = absolute(config).unwrap_or_else(|| home.join(".config"));
    let root = data.join("argos");
    Layout {
        current: root.join(CURRENT),
        root,
        desktop: data.join("applications").join("argos.desktop"),
        unit: config.join("systemd").join("user").join("argosd.service"),
        argosd_link: home.join(".argos").join("bin").join("argosd"),
    }
}

/// Where the window runs from, for the AppImage's first opening.
#[derive(Debug, PartialEq, Eq)]
pub enum Placement {
    /// From the AppImage itself (its mount, or its runtime's own extraction): the mount's path
    /// changes at each opening and goes away with the window, so it installs and runs the
    /// installed one.
    FromAppImage,
    /// From an install under the root: it runs as it is.
    Installed,
    /// Not from an AppImage (a development build, a folder taken apart by hand): as it is.
    Elsewhere,
}

/// `exe` is the window's own program, `appimage` the `$APPIMAGE` the runtime sets (inherited, so
/// the installed copy started from a mount still has it).
pub fn placement(exe: &Path, root: &Path, appimage: Option<&Path>) -> Placement {
    if exe.starts_with(root) {
        Placement::Installed
    } else if appimage.is_some() {
        Placement::FromAppImage
    } else {
        Placement::Elsewhere
    }
}

/// A path as one quoted word of systemd: `\` and `"` escaped, `%` (a specifier) doubled.
fn systemd_word(path: &Path) -> String {
    let text = path.to_string_lossy();
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' | '"' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The user unit of systemd that runs argosd from the version in use: what it creates is private
/// (`UMask=0077`, as `~/.argos` is `0700`), its log is `~/.argos/argosd.log` (where the
/// LaunchAgent writes it on the Mac; the install creates it `0600` first), and it starts at login.
/// Stopping it closes every session, as `make restart-daemon` does on the Mac.
pub fn unit(current: &Path) -> String {
    let argosd = systemd_word(&current.join("usr").join("bin").join("argosd"));
    format!(
        "[Unit]\n\
         Description=Argos: o processo de fundo das sessões (argosd)\n\
         \n\
         [Service]\n\
         ExecStart={argosd}\n\
         UMask=0077\n\
         Restart=on-failure\n\
         StandardOutput=append:%h/.argos/argosd.log\n\
         StandardError=append:%h/.argos/argosd.log\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

/// A path as the one argument of a desktop entry's `Exec`, by the spec: quoted, with `"`, `` ` ``,
/// `$` and `\` escaped inside the quotes; then every backslash doubled by the string rule, which
/// is read first; and `%` (a field code) doubled.
fn exec_word(path: &Path) -> String {
    let text = path.to_string_lossy();
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '\\' => out.push_str("\\\\\\\\"),
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The menu entry of the installed window.
pub fn desktop_entry(current: &Path) -> String {
    let exec = exec_word(&current.join("AppRun"));
    let icon = current
        .join("usr/share/icons/hicolor/128x128/apps/argos.png")
        .to_string_lossy()
        .into_owned();
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Argos\n\
         Comment=As sessões do Claude Code numa janela\n\
         Exec={exec}\n\
         Icon={icon}\n\
         Terminal=false\n\
         Categories=Development;\n\
         StartupWMClass=argos\n"
    )
}

/// The variables of the desktop a session and a column terminal take from argosd on Linux, besides
/// `launch::ENV_KEEP`: Claude Code's image paste and the terminal's graphic programs need them.
pub const DESKTOP_ENV: &[&str] = &[
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "XDG_RUNTIME_DIR",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_SESSION_TYPE",
    "XDG_CURRENT_DESKTOP",
];

/// Adds to `env` each of `DESKTOP_ENV` that `inherited` has, and nothing else.
pub fn with_desktop(env: &mut BTreeMap<String, String>, inherited: &BTreeMap<String, String>) {
    for key in DESKTOP_ENV {
        if let Some(v) = inherited.get(*key).filter(|v| !v.is_empty()) {
            env.insert((*key).to_string(), v.clone());
        }
    }
}

/// The folder name of one version: the package's version and the FNV-1a 64 of the window's own
/// program, so two builds of the same version never share a folder.
pub fn version_id(package: &str, window: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in window {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{package}-{hash:016x}")
}

/// The names the AppImage's runtime sets for the program it starts.
const RUNTIME_VARS: &[&str] = &["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

/// What the installed window must not inherit from the one that ran from the mount: the runtime's
/// own variables, and every variable that names the mount (`APPDIR`), which goes away with it.
pub fn from_the_mount(env: &BTreeMap<String, String>) -> Vec<String> {
    let mount = env
        .get("APPDIR")
        .filter(|d| d.starts_with('/') && d.len() > 1);
    env.iter()
        .filter(|(k, v)| {
            RUNTIME_VARS.contains(&k.as_str()) || mount.is_some_and(|m| v.contains(m.as_str()))
        })
        .map(|(k, _)| k.clone())
        .collect()
}

/// The PATH a session and a column terminal start with on Linux: the Mac's base
/// (`launch::BASE_PATH`) and the folder of Claude Code's native installer (`~/.local/bin`), which
/// a login shell may not add: zsh does not read `~/.profile`, where Ubuntu adds it.
pub fn base_path(home: &Path) -> String {
    format!(
        "{}:{}",
        crate::launch::BASE_PATH,
        home.join(".local").join("bin").display()
    )
}

/// The PATH without the mount's folders, for a program started from a window that ran from the
/// AppImage; `None` when there is no mount or no PATH (nothing to change).
pub fn path_without_mount(env: &BTreeMap<String, String>) -> Option<String> {
    let mount = env
        .get("APPDIR")
        .filter(|d| d.starts_with('/') && d.len() > 1)?;
    let path = env.get("PATH")?;
    Some(
        path.split(':')
            .filter(|dir| !dir.starts_with(mount.as_str()))
            .collect::<Vec<_>>()
            .join(":"),
    )
}

/// The folder argosd names its pieces by: `<atual>/usr/bin` when `atual` leads to argosd's own
/// folder (`current_bin` is where `<atual>/usr/bin` resolves to), so what is written down with it
/// (the plugin's marketplace in the account) outlives the version; else its own folder.
pub fn through_current(bin_dir: &Path, current: &Path, current_bin: Option<&Path>) -> PathBuf {
    if current_bin == Some(bin_dir) {
        current.join("usr").join("bin")
    } else {
        bin_dir.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_shell_is_the_accounts_then_the_environments_then_sh() {
        assert_eq!(
            login_shell(Some("/usr/bin/fish"), Some("/bin/bash")),
            "/usr/bin/fish"
        );
        assert_eq!(login_shell(None, Some("/bin/bash")), "/bin/bash");
        assert_eq!(login_shell(Some(""), Some("/usr/bin/zsh")), "/usr/bin/zsh");
        assert_eq!(login_shell(Some("bash"), None), "/bin/sh");
        assert_eq!(login_shell(Some("  "), Some("")), "/bin/sh");
        assert_eq!(login_shell(Some("/"), None), "/bin/sh");
        assert_eq!(login_shell(None, None), "/bin/sh");
    }

    #[test]
    fn a_session_is_born_by_a_posix_shell() {
        assert_eq!(session_shell("/bin/bash"), "/bin/bash");
        assert_eq!(session_shell("/usr/bin/zsh"), "/usr/bin/zsh");
        assert_eq!(session_shell("/bin/dash"), "/bin/dash");
        assert_eq!(session_shell("/bin/sh"), "/bin/sh");
        // fish and nushell read quotes their own way: the session goes by /bin/sh.
        assert_eq!(session_shell("/usr/bin/fish"), "/bin/sh");
        assert_eq!(session_shell("/usr/bin/nu"), "/bin/sh");
        // A name that only ends like bash is not bash.
        assert_eq!(session_shell("/opt/x/notbash"), "/bin/sh");
        assert_eq!(session_shell(""), "/bin/sh");
    }

    #[test]
    fn the_window_and_the_plugin_are_where_the_package_puts_them() {
        let got = installed(Path::new("/home/v/.local/share/argos/app/usr/bin"));
        assert_eq!(
            got.window,
            PathBuf::from("/home/v/.local/share/argos/app/usr/bin/argos")
        );
        assert_eq!(
            got.plugin_dir,
            PathBuf::from("/home/v/.local/share/argos/app/usr/lib/Argos/plugin/argos-session")
        );
    }

    #[test]
    fn the_install_lives_in_the_xdg_folders_of_the_account() {
        let home = Path::new("/home/v");
        let at = layout(home, None, None);
        assert_eq!(at.root, PathBuf::from("/home/v/.local/share/argos"));
        assert_eq!(
            at.current,
            PathBuf::from("/home/v/.local/share/argos/atual")
        );
        assert_eq!(
            at.desktop,
            PathBuf::from("/home/v/.local/share/applications/argos.desktop")
        );
        assert_eq!(
            at.unit,
            PathBuf::from("/home/v/.config/systemd/user/argosd.service")
        );
        assert_eq!(at.argosd_link, PathBuf::from("/home/v/.argos/bin/argosd"));
        assert_eq!(
            at.version("0.1.0-ab12"),
            PathBuf::from("/home/v/.local/share/argos/0.1.0-ab12")
        );
        // The XDG variables move the data and the config, only when absolute.
        let moved = layout(home, Some("/d"), Some("/c"));
        assert_eq!(moved.root, PathBuf::from("/d/argos"));
        assert_eq!(moved.unit, PathBuf::from("/c/systemd/user/argosd.service"));
        let relative = layout(home, Some("d"), Some(""));
        assert_eq!(relative.root, at.root);
        assert_eq!(relative.unit, at.unit);
        // ~/.argos stays where argosd keeps it, whatever the XDG variables say.
        assert_eq!(moved.argosd_link, at.argosd_link);
    }

    #[test]
    fn the_appimage_installs_itself_only_when_it_runs_from_its_own_mount() {
        let root = Path::new("/home/v/.local/share/argos");
        let appimage = Some(Path::new("/home/v/Downloads/Argos.AppImage"));
        // From the mount (or the runtime's own extraction): install, then run the installed one.
        assert_eq!(
            placement(
                Path::new("/tmp/.mount_ArgosX1/usr/bin/argos"),
                root,
                appimage
            ),
            Placement::FromAppImage
        );
        // The installed copy, which keeps APPIMAGE from the mount that started it: just run.
        assert_eq!(
            placement(
                Path::new("/home/v/.local/share/argos/0.1.0-ab/usr/bin/argos"),
                root,
                appimage
            ),
            Placement::Installed
        );
        // Not an AppImage (cargo tauri dev, a folder taken apart by hand): just run.
        assert_eq!(
            placement(Path::new("/w/target/debug/argos"), root, None),
            Placement::Elsewhere
        );
        // A path that only starts with the root's text is not inside it.
        assert_eq!(
            placement(
                Path::new("/home/v/.local/share/argos-other/usr/bin/argos"),
                root,
                appimage
            ),
            Placement::FromAppImage
        );
    }

    #[test]
    fn the_unit_starts_the_installed_argosd_privately_and_logs_where_the_mac_does() {
        let text = unit(Path::new("/home/v/.local/share/argos/atual"));
        assert!(text.contains("\nExecStart=\"/home/v/.local/share/argos/atual/usr/bin/argosd\"\n"));
        assert!(text.contains("\nUMask=0077\n"));
        assert!(text.contains("\nRestart=on-failure\n"));
        assert!(text.contains("\nStandardError=append:%h/.argos/argosd.log\n"));
        assert!(text.contains("\nWantedBy=default.target\n"));
        // A % is systemd's specifier, a quote or a backslash its escape: all three are escaped.
        let odd = unit(Path::new("/home/a \"b\\c%d/atual"));
        assert!(
            odd.contains("ExecStart=\"/home/a \\\"b\\\\c%%d/atual/usr/bin/argosd\""),
            "{odd}"
        );
    }

    #[test]
    fn the_desktop_entry_opens_the_installed_window() {
        let text = desktop_entry(Path::new("/home/v/.local/share/argos/atual"));
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains("\nName=Argos\n"));
        assert!(text.contains("\nExec=\"/home/v/.local/share/argos/atual/AppRun\"\n"));
        assert!(text.contains(
            "\nIcon=/home/v/.local/share/argos/atual/usr/share/icons/hicolor/128x128/apps/argos.png\n"
        ));
        assert!(text.contains("\nTerminal=false\n"));
        // Exec's escapes, by the spec: a quote, a backquote, a dollar and a backslash take a
        // backslash inside the quotes, then the string rule doubles every backslash, and %% is a %.
        let odd = desktop_entry(Path::new("/h/a\"`$\\%"));
        assert!(
            odd.contains("Exec=\"/h/a\\\\\"\\\\`\\\\$\\\\\\\\%%/AppRun\""),
            "{odd}"
        );
    }

    #[test]
    fn a_session_and_a_terminal_keep_the_desktop_they_were_started_in() {
        let inherited: BTreeMap<String, String> = [
            ("DISPLAY", ":0"),
            ("WAYLAND_DISPLAY", "wayland-0"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus"),
            ("XAUTHORITY", "/run/user/1000/xauth"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_x/usr/lib"),
            ("APPIMAGE", "/h/Argos.AppImage"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let mut env = BTreeMap::from([("TERM".to_string(), "xterm-256color".to_string())]);
        with_desktop(&mut env, &inherited);
        assert_eq!(env["DISPLAY"], ":0");
        assert_eq!(env["WAYLAND_DISPLAY"], "wayland-0");
        assert_eq!(env["XDG_RUNTIME_DIR"], "/run/user/1000");
        assert_eq!(
            env["DBUS_SESSION_BUS_ADDRESS"],
            "unix:path=/run/user/1000/bus"
        );
        assert_eq!(env["XAUTHORITY"], "/run/user/1000/xauth");
        assert_eq!(env["TERM"], "xterm-256color");
        // What the AppImage's runtime set for the window never reaches a session.
        assert!(!env.contains_key("LD_LIBRARY_PATH") && !env.contains_key("APPIMAGE"));
        // What is not there is not invented.
        let mut bare = BTreeMap::new();
        with_desktop(&mut bare, &BTreeMap::new());
        assert!(bare.is_empty());
    }

    #[test]
    fn a_version_is_named_by_the_package_and_the_windows_bytes() {
        let a = version_id("0.1.0", b"one build");
        assert!(
            a.starts_with("0.1.0-") && a.len() == "0.1.0-".len() + 16,
            "{a}"
        );
        assert_eq!(a, version_id("0.1.0", b"one build"));
        // Another build of the same version is another folder.
        assert_ne!(a, version_id("0.1.0", b"another build"));
    }

    #[test]
    fn what_the_mount_set_does_not_follow_the_installed_window() {
        let env: BTreeMap<String, String> = [
            ("APPDIR", "/tmp/.mount_Ab12"),
            ("APPIMAGE", "/h/Argos.AppImage"),
            ("ARGV0", "./Argos.AppImage"),
            ("OWD", "/h"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_Ab12/usr/lib:/opt/x"),
            (
                "GDK_PIXBUF_MODULE_FILE",
                "/tmp/.mount_Ab12/usr/lib/loaders.cache",
            ),
            ("PATH", "/tmp/.mount_Ab12/usr/bin:/usr/bin"),
            ("HOME", "/h"),
            ("DISPLAY", ":0"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let mut gone = from_the_mount(&env);
        gone.sort();
        assert_eq!(
            gone,
            [
                "APPDIR",
                "APPIMAGE",
                "ARGV0",
                "GDK_PIXBUF_MODULE_FILE",
                "LD_LIBRARY_PATH",
                "OWD",
                "PATH"
            ]
        );
        // With no APPDIR only the runtime's own names go.
        let bare: BTreeMap<String, String> = [
            ("APPIMAGE".to_string(), "/a".to_string()),
            ("HOME".to_string(), "/h".to_string()),
        ]
        .into();
        assert_eq!(from_the_mount(&bare), ["APPIMAGE"]);
    }

    #[test]
    fn the_path_has_the_folder_of_claude_codes_native_installer() {
        // zsh as a login shell does not read ~/.profile, where Ubuntu adds ~/.local/bin: the
        // first sample's session closed at once, with no claude to run (45910868074).
        assert_eq!(
            base_path(Path::new("/home/v")),
            "/usr/bin:/bin:/usr/sbin:/sbin:/home/v/.local/bin"
        );
    }

    #[test]
    fn the_path_keeps_what_is_not_the_mounts() {
        let env = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        assert_eq!(
            path_without_mount(&env(&[
                ("APPDIR", "/tmp/.mount_Ab"),
                (
                    "PATH",
                    "/tmp/.mount_Ab/usr/bin:/usr/bin:/tmp/.mount_Ab/x:/bin"
                )
            ])),
            Some("/usr/bin:/bin".to_string())
        );
        // With no mount, or no PATH, nothing to say.
        assert_eq!(path_without_mount(&env(&[("PATH", "/usr/bin")])), None);
        assert_eq!(
            path_without_mount(&env(&[("APPDIR", "/tmp/.mount_Ab")])),
            None
        );
    }

    #[test]
    fn an_installed_argosd_names_its_folder_through_atual() {
        let current = Path::new("/h/.local/share/argos/atual");
        let version_bin = Path::new("/h/.local/share/argos/0.1.0-ab/usr/bin");
        // `atual` leads to this argosd's own folder: the plugin is named through it, so a new
        // version that takes the old one away does not take the plugin's folder with it.
        assert_eq!(
            through_current(version_bin, current, Some(version_bin)),
            PathBuf::from("/h/.local/share/argos/atual/usr/bin")
        );
        // An argosd of another version, or with no install: its own folder.
        assert_eq!(
            through_current(
                version_bin,
                current,
                Some(Path::new("/h/.local/share/argos/0.2.0-cd/usr/bin"))
            ),
            version_bin
        );
        assert_eq!(through_current(version_bin, current, None), version_bin);
    }
}
