//! The column terminal of a row: a shell of his own, born in the row's folder, that only the
//! window opens, types into, resizes and places a command in. The shell does not depend on the
//! row's Claude Code, open or closed, and its process is no session's: it never enters
//! `children()`, so a Claude Code started in it is outside the rail. It is hung up when its row
//! leaves the rail (`hang_up`) and when argosd stops (`stop_all`, with every session), and at no
//! other time; a row whose shell runs a command leaves only with his force (`running`), or as the
//! central of a profile that left the table, whose row nobody sees.

use crate::platform::Conn;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use argos_core::launch::{terminal_argv, terminal_env};
use argos_core::proto::TerminalView;
use argos_core::registry::RegistryError;
use argos_core::terminal::{self, BUSY, NOT_THE_WINDOW, STARTING};
use base64::Engine;

use crate::actions::missing_folder;
use crate::peer::Peer;
use crate::server::{Client, Daemon, Inner, now};
use crate::session::{Kind, Session, lock};

/// How long a placement waits for a shell just born to show its first prompt.
const FIRST_PROMPT: Duration = Duration::from_secs(5);
const FIRST_PROMPT_POLL: Duration = Duration::from_millis(20);

/// What a column terminal request shows the lock: the descriptor of the connection it came on,
/// borrowed for that request alone so it never names another connection later, and the nonce it
/// carried.
#[derive(Clone, Copy)]
pub(crate) struct Credentials<'a> {
    pub(crate) fd: Conn<'a>,
    pub(crate) nonce: &'a str,
}

/// The window on the other end of a connection: the process kept when the connection was
/// accepted (`Peer::of`) and the connection's nonce. Only `Window::new` makes one, so a window
/// always has its nonce, and nothing else has one.
pub(crate) struct Window {
    peer: Peer,
    nonce: String,
}

impl Window {
    /// The window of a connection whose peer ran the window's program, with a nonce of its own,
    /// random (UUID v4).
    pub(crate) fn new(peer: Peer) -> Window {
        Window {
            peer,
            nonce: uuid::Uuid::new_v4().to_string(),
        }
    }

    /// The nonce, for the reply to this connection's `hello` alone. Never logged.
    pub(crate) fn nonce(&self) -> &str {
        &self.nonce
    }

    /// Whether `asked` is this connection's nonce: every byte is compared wherever they differ,
    /// so the time taken says nothing of how much of a guess was right. The nonce kept is never
    /// empty (`Window::new`), so an empty one asked never matches.
    fn nonce_is(&self, asked: &str) -> bool {
        let (kept, asked) = (self.nonce.as_bytes(), asked.as_bytes());
        if kept.len() != asked.len() {
            return false;
        }
        let differ = kept
            .iter()
            .zip(asked)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        std::hint::black_box(differ) == 0
    }

    /// Whether the process on the other end of `fd` is still the one kept (`Peer::same`).
    fn same(&self, fd: Conn<'_>) -> bool {
        self.peer.same(&fd)
    }
}

/// Only the window speaks to a column terminal; anything else is refused before anything is done.
/// The lock, the same for the four requests and first in each, in this order: the client is the
/// window, its peer having run the window's program when it connected (`Peer::of`); the request
/// carries this connection's nonce; and the process on the other end is still the one kept
/// (`Peer::same`). Any that fails is `NOT_THE_WINDOW`.
pub(crate) fn the_window(client: &Client, asked: Credentials<'_>) -> Result<(), String> {
    let Some(window) = &client.window else {
        return Err(NOT_THE_WINDOW.into());
    };
    if !window.nonce_is(asked.nonce) {
        return Err(NOT_THE_WINDOW.into());
    }
    if !window.same(asked.fd) {
        return Err(NOT_THE_WINDOW.into());
    }
    Ok(())
}

fn unknown() -> String {
    RegistryError::Unknown.message().into()
}

/// Whether the row's shell runs a command at this instant: asked of its PTY now, never read from
/// the last list the rails got. A row with no live shell runs none.
pub(crate) fn running(terminals: &HashMap<String, Arc<Session>>, key: &str) -> bool {
    terminals.get(key).is_some_and(|s| s.is_open() && s.busy())
}

/// The row `key` left the rail: its shell is cut off (`Session::cut_off`: nothing already on its
/// way to it, keys, a placement or a size, reaches it any more), then hung up (SIGHUP, which zsh
/// passes to its jobs) and let go by every window at once, and its exit (`terminal_exited`) takes
/// it from the map and drops its PTY once the process is gone. A shell that ignores the hang-up
/// lives on until argosd stops, cut off: nothing of it reaches a window, and no key or size
/// reaches it, since `terminal_input` and `terminal_resize` need the row too (`live_terminal`),
/// and what passed that check just before goes nowhere. Never taken from the map here: the
/// PTY's writer, dropped while the shell lives, ends the line at its prompt, an Enter he never
/// gave. Called under the daemon's lock, in the same hold that takes the row away, so no
/// `terminal_open` (which needs the row) gives the key a new shell.
pub(crate) fn hang_up(terminals: &HashMap<String, Arc<Session>>, key: &str) {
    if let Some(shell) = terminals.get(key) {
        shell.cut_off();
        shell.kill();
        shell.detach_all();
    }
}

/// A command placed at the prompt of `shell`, blocking: a shell that has shown no prompt yet is
/// waited for, up to `FIRST_PROMPT`; then the write thread's answer.
fn place(shell: &Session, text: &str) -> Result<(), String> {
    let deadline = Instant::now() + FIRST_PROMPT;
    while shell.prompts() == 0 && shell.is_open() && Instant::now() < deadline {
        thread::sleep(FIRST_PROMPT_POLL);
    }
    if shell.prompts() == 0 {
        return Err(STARTING.into());
    }
    match shell.place(text) {
        Ok(true) => Ok(()),
        Ok(false) => Err(BUSY.into()),
        Err(why) => Err(why.into()),
    }
}

impl Daemon {
    /// The row's column terminal as the rail shows it.
    pub(crate) fn terminal_view(inner: &Inner, key: &str) -> TerminalView {
        let shell = inner.terminals.get(key).filter(|s| s.is_open());
        TerminalView {
            open: shell.is_some(),
            busy: shell.is_some_and(|s| s.busy()),
        }
    }

    /// The row's shell, if the row is on the rail and its shell is alive: a shell whose row left
    /// may outlive it (`hang_up`), and nothing of the window reaches it.
    fn live_terminal(&self, key: &str) -> Option<Arc<Session>> {
        let inner = lock(&self.inner);
        inner.registry.get(key)?;
        inner.terminals.get(key).filter(|s| s.is_open()).cloned()
    }

    /// The window attaches to the row's shell at its size and gets its screen, and a row with no
    /// live shell gets one first, in its folder. The screen and the reply go out before the
    /// daemon's lock is let go: a shell that dies at birth tells the rails so only after them.
    pub(crate) fn terminal_open(
        &self,
        client: &Arc<Client>,
        asked: Credentials<'_>,
        id: u64,
        key: String,
        cols: u16,
        rows: u16,
    ) {
        if let Err(why) = the_window(client, asked) {
            return client.reply(id, Err(why));
        }
        let mut inner = lock(&self.inner);
        let shell = match inner.registry.get(&key).map(|r| r.cwd.clone()) {
            None => Err(unknown()),
            Some(cwd) => match inner.terminals.get(&key).filter(|s| s.is_open()) {
                Some(shell) => Ok(Arc::clone(shell)),
                None => self.terminal_born(&mut inner, &key, &cwd, cols, rows),
            },
        };
        match shell {
            Ok(shell) => {
                // Lock order: the daemon's, then the shell's screen, as where it is born.
                shell.attach(client, cols, rows);
                client.reply(id, Ok(Some(key)));
            }
            Err(why) => client.reply(id, Err(why)),
        }
    }

    /// A shell for the row `key`, in its folder and at the window's size, with nothing of a
    /// session's in its environment. Always a new `Session`: a process started over a live
    /// shell's would drop that shell's PTY while it lives (`Session::exited`).
    fn terminal_born(
        &self,
        inner: &mut Inner,
        key: &str,
        cwd: &str,
        cols: u16,
        rows: u16,
    ) -> Result<Arc<Session>, String> {
        let folder = Path::new(cwd);
        if !(folder.is_absolute() && folder.is_dir()) {
            return Err(missing_folder(cwd));
        }
        let shell = Session::new(key.to_string(), Kind::Terminal);
        // The PTY is opened at the screen's size.
        shell.resize(cols, rows);
        #[cfg(unix)]
        let (argv, mut env) = (
            terminal_argv(&self.paths.shell),
            terminal_env(&self.paths.inherited, key),
        );
        #[cfg(windows)]
        let (argv, mut env) = (
            argos_core::windows::terminal_argv(&self.paths.shell),
            argos_core::windows::terminal_env(&self.paths.inherited, key),
        );
        // On Linux the column terminal keeps the desktop argosd was started in.
        #[cfg(target_os = "linux")]
        argos_core::linux::with_desktop(&mut env, &self.paths.inherited);
        // On Linux the PATH also has Claude Code's native installer folder (`linux::base_path`).
        #[cfg(target_os = "linux")]
        env.insert(
            "PATH".into(),
            argos_core::linux::base_path(&self.paths.user_home),
        );
        // A `claude` typed here takes the account of a profile made in the window, as the row's
        // session does (review of #114).
        env.extend(
            self.accounts_of(
                cwd,
                inner.registry.get(key).and_then(|r| r.profile.as_deref()),
            )
            .vars()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v)),
        );
        let me = self.me.clone();
        let row = key.to_string();
        shell
            .start(&argv, cwd, &env, move |pid| {
                if let Some(daemon) = me.upgrade() {
                    daemon.terminal_exited(&row, pid);
                }
            })
            .map_err(|e| format!("O terminal não abriu: {e}"))?;
        inner.terminals.insert(key.to_string(), Arc::clone(&shell));
        eprintln!("argosd: terminal {key} aberto");
        self.publish(inner);
        Ok(shell)
    }

    /// The shell of the row `key` exited (he typed `exit`, or it was hung up): it leaves, with
    /// the windows that watched it, and the rails say so. A process it left behind may hold its
    /// PTY and write on; that reaches no window, and never the row's next shell's, which speaks
    /// under the same key.
    fn terminal_exited(&self, key: &str, pid: u32) {
        let mut inner = lock(&self.inner);
        let Some(shell) = inner.terminals.get(key).cloned() else {
            return;
        };
        if !shell.exited(pid) {
            return;
        }
        inner.terminals.remove(key);
        shell.detach_all();
        eprintln!("argosd: terminal {key} fechado");
        self.publish(&mut inner);
    }

    /// The window's keys, to the row's live shell; with none, nothing.
    pub(crate) fn terminal_input(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        key: &str,
        data: &str,
    ) -> Result<(), String> {
        the_window(client, asked)?;
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else {
            return Ok(());
        };
        if let Some(shell) = self.live_terminal(key) {
            shell.write(bytes, false, now());
        }
        Ok(())
    }

    /// The window's size, to the row's live shell; with none, nothing.
    pub(crate) fn terminal_resize(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        key: &str,
        cols: u16,
        rows: u16,
    ) -> Result<(), String> {
        the_window(client, asked)?;
        if let Some(shell) = self.live_terminal(key) {
            shell.resize(cols, rows);
        }
        Ok(())
    }

    /// A command the window places at the prompt of the row's shell, with no Enter. Refused, with
    /// the phrase: a client that is not the window, a row that is not on the rail, a text the
    /// rule refuses, a row with no live shell or a shell not at its prompt (`BUSY`), a shell that
    /// showed no prompt in `FIRST_PROMPT` (`STARTING`). The wait and the write thread's answer
    /// run off the async threads, with no lock of the daemon's held, and the reply goes when they
    /// answer.
    pub(crate) fn terminal_place(
        &self,
        client: &Arc<Client>,
        asked: Credentials<'_>,
        id: u64,
        key: String,
        text: String,
    ) {
        let refused = |why: String| client.reply(id, Err(why));
        if let Err(why) = the_window(client, asked) {
            return refused(why);
        }
        let shell = {
            let inner = lock(&self.inner);
            if inner.registry.get(&key).is_none() {
                return refused(unknown());
            }
            inner.terminals.get(&key).filter(|s| s.is_open()).cloned()
        };
        if let Err(why) = terminal::text(&text) {
            return refused(why.into());
        }
        let Some(shell) = shell else {
            return refused(BUSY.into());
        };
        let client = Arc::clone(client);
        tokio::task::spawn_blocking(move || {
            let placed = place(&shell, &text);
            client.reply(id, placed.map(|()| Some(key)));
        });
    }
}
