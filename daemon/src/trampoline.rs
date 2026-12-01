//! `argosd launch`: the first process of a session on Windows, in the session's own console, where
//! the login shell is on the Mac. It installs the `argos-session` plugin in the account the first
//! time (`ARGOS_PLUGIN_DIR`, `ARGOS_PLUGIN_MARK`), as `launch::plugin_first` does there, then runs
//! Claude Code from the argument vector argosd wrote (`ARGOS_LAUNCH`, JSON) and ends with its exit
//! code. Nothing of the vector passes through a shell: `std::process::Command` writes the command
//! line by the rule `claude.exe` reads it with.

use std::process::{Command, ExitCode, Stdio};

/// The line on the session's screen while the plugin installs (`launch::plugin_first`'s).
const PLUGIN_LINE: &str = "Instalando o plugin do Argos nesta conta.";

pub fn run() -> ExitCode {
    let argv: Vec<String> = std::env::var("ARGOS_LAUNCH")
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let Some((program, args)) = argv.split_first() else {
        eprintln!("argosd launch: falta o ARGOS_LAUNCH");
        return ExitCode::from(1);
    };
    if let (Ok(dir), Ok(marker)) = (
        std::env::var("ARGOS_PLUGIN_DIR"),
        std::env::var("ARGOS_PLUGIN_MARK"),
    ) && !std::path::Path::new(&marker).exists()
    {
        install_plugin(program, &dir, &marker);
    }
    let mut child = match Command::new(program)
        .args(args)
        .env_remove("ARGOS_LAUNCH")
        .env_remove("ARGOS_PLUGIN_DIR")
        .env_remove("ARGOS_PLUGIN_MARK")
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            eprintln!("O Claude Code não abriu: {e}");
            return ExitCode::from(1);
        }
    };
    ignore_interrupt();
    match child.wait() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
        Err(_) => ExitCode::from(1),
    }
}

/// Claude Code's own commands, quiet; the marker only when the install went well. A failure
/// leaves the session without the plugin, and the next one tries again.
fn install_plugin(claude: &str, dir: &str, marker: &str) {
    println!("{PLUGIN_LINE}");
    let quiet = |args: &[&str]| {
        Command::new(claude)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let _ = quiet(&["plugin", "marketplace", "add", dir]);
    if quiet(&["plugin", "install", argos_core::launch::ARGOS_PLUGIN]) {
        let _ = std::fs::write(marker, b"");
    }
}

/// Ctrl+C in the console goes to every process in it: this one waits for Claude Code, which reads
/// the key itself, and must not die first. Set after the child is born, so it does not inherit it.
fn ignore_interrupt() {
    #[cfg(windows)]
    // SAFETY: a null handler with TRUE only sets this process to ignore Ctrl+C.
    unsafe {
        windows_sys::Win32::System::Console::SetConsoleCtrlHandler(None, 1);
    }
}
