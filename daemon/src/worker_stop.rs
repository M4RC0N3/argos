//! A line's own conversation left in Claude Code's background process (`argos_core::background`):
//! no window of his is open on it, and a worker never closes by itself, so argos stops it as he
//! would, with `claude stop` (the conversation is kept), and the line opens once it is gone. On
//! 30/11 at 15:20 a restart left the central's conversation in a worker, and the new central
//! waited for it with no end, while the window said to close it "there".

use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::Duration;

use argos_core::background::{Hold, followed, hold};
use argos_core::janus::left_by;
use argos_core::registry::Record;

use crate::server::{Daemon, Inner};

/// After a stop that worked, the worker is asked again only after this long (60 s): it may take a
/// moment to leave, and the look at Janus asks at every tick.
const STOP_AGAIN_MS: i64 = 60_000;
/// After a stop that failed, the next try comes this soon (3 s).
const STOP_RETRY_MS: i64 = 3_000;
/// After this many failed stops in a row, argos stops trying and says so: the line names the
/// `claude stop` for him.
pub(crate) const STOP_TRIES: u32 = 3;
/// How long one `claude stop` may take, its login shell included (20 s). The drain waits for the
/// stops it asked, so its client reads for `DRAIN_MAX_MS` plus this.
pub const STOP_LIMIT: Duration = Duration::from_secs(20);

/// The stops asked for one conversation's worker.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tries {
    /// When the last one was asked (Unix milliseconds).
    asked_ms: i64,
    /// Whether one runs now.
    running: bool,
    /// Whether the last one worked.
    worked: bool,
    /// The failed ones in a row.
    failures: u32,
}

/// What a line hears while its own worker holds it: argos is stopping it, or gave up after
/// `STOP_TRIES` failures, with the `claude stop` for him.
pub(crate) fn gave_up(inner: &Inner, ids: &[String]) -> Option<String> {
    ids.iter()
        .find(|id| {
            inner
                .stopping
                .get(*id)
                .is_some_and(|t| t.failures >= STOP_TRIES)
        })
        .map(|id| short(id))
}

/// The first 8 characters of a conversation id, as `claude stop` takes it.
pub(crate) fn short(id: &str) -> String {
    id.chars().take(8).collect()
}

/// What holds `r` outside argos: the conversations alive outside it that name the line
/// (`left_by`), and the line's own conversation, as it holds it or as it followed it into the
/// background; each other line's worker, by the roster, is that line's and does not hold it.
pub(crate) fn hold_of(inner: &Inner, r: &Record) -> Hold {
    let said = r.claude_session_id.as_deref();
    let runs = said.map(|s| followed(&inner.forks, &r.cwd, s));
    let holders: Vec<String> = inner
        .outside
        .iter()
        .filter(|(id, rec)| {
            left_by(rec, &r.key) || Some(id.as_str()) == said || Some(id.as_str()) == runs
        })
        .map(|(id, _)| id.clone())
        .collect();
    let others: Vec<(&str, &str)> = inner
        .registry
        .records
        .iter()
        .filter(|o| o.key != r.key)
        .filter_map(|o| Some((o.cwd.as_str(), o.claude_session_id.as_deref()?)))
        .collect();
    hold(&inner.forks, &r.cwd, said, &holders, &others)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Whether a stop of the worker with these tries is due at `now`: none running, fewer than
/// `STOP_TRIES` failures in a row, and its wait since the last one over.
fn due(t: &Tries, now: i64) -> bool {
    let wait = if t.worked {
        STOP_AGAIN_MS
    } else {
        STOP_RETRY_MS
    };
    !t.running && t.failures < STOP_TRIES && (t.asked_ms == 0 || now - t.asked_ms >= wait)
}

impl Daemon {
    /// Stops the background workers `ids` of line `r`, each on a thread of its own, through the
    /// login shell in the line's folder, where the shell picks the account the line was born
    /// with. A stop is asked only when it is due (`due`). The handles, for whoever must wait for
    /// them (the drain, before the bootout).
    pub(crate) fn stop_workers(
        &self,
        inner: &mut Inner,
        r: &Record,
        ids: &[String],
    ) -> Vec<JoinHandle<()>> {
        let now = now_ms();
        let mut handles = Vec::new();
        for id in ids {
            let tries = inner.stopping.entry(id.clone()).or_default();
            if !due(tries, now) {
                continue;
            }
            tries.asked_ms = now;
            tries.running = true;
            let folder = if Path::new(&r.cwd).is_dir() {
                PathBuf::from(&r.cwd)
            } else {
                self.paths.user_home.clone()
            };
            eprintln!(
                "argosd: sessão {} ({}) segue no fundo do Claude Code; o argos a para",
                r.number, r.name
            );
            match self.spawn_stop(id, folder, r.number, r.name.clone()) {
                Some(h) => handles.push(h),
                None => {
                    let tries = inner.stopping.entry(id.clone()).or_default();
                    tries.running = false;
                    tries.failures += 1;
                }
            }
        }
        handles
    }

    /// A stop of `id` ended: `worked` or not.
    #[cfg(unix)]
    fn stopped(&self, id: &str, worked: bool) {
        let mut inner = crate::session::lock(&self.inner);
        let tries = inner.stopping.entry(id.to_string()).or_default();
        tries.running = false;
        tries.worked = worked;
        tries.failures = if worked { 0 } else { tries.failures + 1 };
    }

    #[cfg(unix)]
    fn spawn_stop(
        &self,
        id: &str,
        folder: PathBuf,
        number: u8,
        name: String,
    ) -> Option<JoinHandle<()>> {
        let command = argos_core::background::stop_command(&self.paths.claude, id);
        #[cfg(target_os = "linux")]
        let argv = argos_core::launch::shell_argv(
            argos_core::linux::session_shell(&self.paths.shell),
            &command,
        );
        #[cfg(not(target_os = "linux"))]
        let argv = argos_core::launch::shell_argv(&self.paths.shell, &command);
        let env = argos_core::launch::base_env(&self.paths.inherited);
        let me = self.me.clone();
        let id = id.to_string();
        std::thread::Builder::new()
            .name("argosd-stop".into())
            .spawn(move || {
                let ran = run(&argv, &env, &folder);
                match &ran {
                    Ok(()) => {
                        eprintln!("argosd: sessão {number} ({name}) parada no fundo do Claude Code")
                    }
                    Err(why) => eprintln!(
                        "argosd: sessão {number} ({name}) não parou no fundo do Claude Code ({why})"
                    ),
                }
                if let Some(daemon) = me.upgrade() {
                    daemon.stopped(&id, ran.is_ok());
                }
            })
            .ok()
    }

    #[cfg(not(unix))]
    fn spawn_stop(&self, _: &str, _: PathBuf, _: u8, _: String) -> Option<JoinHandle<()>> {
        None
    }
}

/// Runs `argv` in `folder` with exactly `env`, within `STOP_LIMIT`: Ok when it exits 0.
#[cfg(unix)]
fn run(
    argv: &[String],
    env: &std::collections::BTreeMap<String, String>,
    folder: &Path,
) -> Result<(), String> {
    use std::process::{Command, Stdio};
    let (program, args) = argv.split_first().ok_or("sem comando")?;
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .envs(env)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + STOP_LIMIT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("saída {}", status.code().unwrap_or(-1))),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("passou de {} s", STOP_LIMIT.as_secs()));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}
