//! The drain before a restart (`argos_core::drain`): every open session closes a few at a time,
//! the rest first and the central last, before the bootout. Each one is hung up by its PTY, the
//! same SIGHUP the kernel sends when argosd dies, so the rail ends as a restart leaves it: closed,
//! with "retomar", and each row keeps its front, since it did not finish it. Its column terminal
//! is hung up with it. While it runs, and for `drain::HOLD_AFTER_MS` after, nothing opens: no
//! central, no wave, no wake by a message, no new day.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use argos_core::background::Hold;
use argos_core::drain::{self, Closing, DrainRow};
use argos_core::pause;

use crate::server::{Daemon, Inner};
use crate::session::lock;
use crate::terminal;
use crate::worker_stop::hold_of;

/// How often the drain looks at who left and hangs up the next ones.
const TICK: Duration = Duration::from_millis(200);

/// What a second drain hears while one runs.
pub const RUNNING: &str = "Um fechamento em ondas já está em curso.";

/// A drain, from its start until argosd stops.
#[derive(Debug, Default)]
pub(crate) struct DrainState {
    /// When it ended (Unix milliseconds); none while it runs.
    ended_ms: Option<i64>,
    /// The rows it hung up.
    closing: Vec<Closing>,
}

impl Inner {
    /// A drain holds: nothing opens while it runs, nor for a while after.
    pub(crate) fn drain_holds(&self) -> bool {
        self.drain
            .as_ref()
            .is_some_and(|d| drain::holds(d.ended_ms, now_ms()))
    }

    /// What would open a session or type into one waits: a pause he has not resumed, or a drain.
    pub(crate) fn opens_wait(&self) -> bool {
        self.pause_holds() || self.drain_holds()
    }
}

impl Daemon {
    /// Closes every open session in waves, and says what it closed: `fechadas N de M em S s`.
    /// Refused to a client whose process is, or descends from, an open session or a column
    /// terminal (`origin`, its pid; none, it cannot be told, and it is refused), while a pause
    /// holds or is on disk, and while another drain runs. Blocking: up to `drain::DRAIN_MAX_MS`.
    pub(crate) fn drain(&self, origin: Option<u32>) -> Result<String, String> {
        let inside: Vec<u32> = {
            let inner = lock(&self.inner);
            inner
                .sessions
                .values()
                .chain(inner.terminals.values())
                .filter_map(|s| s.pid())
                .collect()
        };
        // The ancestors are read outside the lock: each step up may be a `ps`.
        let from_inside = origin.is_none_or(|pid| {
            let mut line = vec![pid];
            line.extend(crate::procs::ancestors_of(pid));
            drain::asked_from_inside(false, &line, &inside)
        });
        if from_inside {
            eprintln!("argosd: dreno recusado, pedido de dentro do Argos");
            return Err(drain::FROM_INSIDE.into());
        }
        // Read before the lock: it takes it.
        let posts = self.posts_text();
        let started = now_ms();
        let mut rows: Vec<DrainRow> = {
            let mut inner = lock(&self.inner);
            if inner.pause_holds() || crate::pause::on_disk(&self.paths.home) {
                return Err(pause::RESTART_REFUSED.into());
            }
            if inner.drain.as_ref().is_some_and(|d| d.ended_ms.is_none()) {
                return Err(RUNNING.into());
            }
            let open: Vec<String> = inner
                .sessions
                .iter()
                .filter(|(_, s)| s.is_open())
                .map(|(k, _)| k.clone())
                .collect();
            let rows = open
                .into_iter()
                .filter_map(|key| {
                    let (kind, _) = crate::waves::rank(&inner, posts.as_deref(), &key)?;
                    Some(DrainRow { key, kind })
                })
                .collect();
            inner.drain = Some(DrainState::default());
            rows
        };
        let _ends = Ends(&self.inner);
        drain::order(&mut rows);
        let total = rows.len();
        let mut pending: VecDeque<DrainRow> = rows.into();
        let mut stops = Vec::new();
        let closed = loop {
            let t = now_ms();
            {
                let mut inner = lock(&self.inner);
                let Some(state) = inner.drain.as_mut() else {
                    break 0;
                };
                let waiting = state
                    .closing
                    .iter()
                    .filter(|c| !c.gone && t - c.since_ms < drain::CLOSE_WAIT_MS)
                    .count();
                if drain::done(started, t, pending.len() + waiting) {
                    state.ended_ms = Some(t);
                    break state.closing.iter().filter(|c| c.gone).count();
                }
                let slots = drain::slots(&state.closing, t);
                for _ in 0..slots {
                    let Some(row) = pending.pop_front() else {
                        break;
                    };
                    // A row whose conversation runs in Claude Code's background: the hang-up only
                    // closes its window, and the worker would outlive the restart, holding the
                    // line (30/11, 15:20). It is stopped first, as he would stop it.
                    if let Some(r) = inner.registry.get(&row.key).cloned()
                        && let Hold::Stop(ids) = hold_of(&inner, &r)
                    {
                        stops.extend(self.stop_workers(&mut inner, &r, &ids));
                    }
                    let open = inner.sessions.get(&row.key).is_some_and(|s| s.is_open());
                    if open {
                        if let Some(s) = inner.sessions.get(&row.key) {
                            s.kill();
                        }
                        terminal::hang_up(&inner.terminals, &row.key);
                    }
                    // One that left on its own in the meantime had nothing to hang up.
                    if let Some(state) = inner.drain.as_mut() {
                        state.closing.push(Closing {
                            key: row.key,
                            since_ms: t,
                            gone: !open,
                        });
                    }
                }
            }
            std::thread::sleep(TICK);
        };
        // A stop still running would die with argosd at the bootout.
        for stop in stops {
            let _ = stop.join();
        }
        let secs = (now_ms() - started).max(0) / 1000;
        eprintln!("argosd: dreno, {closed} de {total} fechadas em {secs} s");
        Ok(format!("fechadas {closed} de {total} em {secs} s"))
    }

    /// A row's process exited: true when the drain hung it up, so it keeps its front.
    pub(crate) fn drain_exited(&self, inner: &mut Inner, key: &str) -> bool {
        let Some(state) = inner.drain.as_mut() else {
            return false;
        };
        match state.closing.iter_mut().find(|c| c.key == key && !c.gone) {
            Some(c) => {
                c.gone = true;
                true
            }
            None => false,
        }
    }
}

/// Ends the drain when `Daemon::drain` leaves, by its end or by a panic: a drain that never ended
/// would hold every opening until argosd stops.
struct Ends<'a>(&'a Mutex<Inner>);

impl Drop for Ends<'_> {
    fn drop(&mut self) {
        let mut inner = lock(self.0);
        if let Some(state) = inner.drain.as_mut()
            && state.ended_ms.is_none()
        {
            state.ended_ms = Some(now_ms());
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use argos_core::registry::Registry;

    use super::*;

    #[test]
    fn a_drain_that_panics_still_ends_and_lets_the_sessions_open() {
        let root = tempfile::tempdir().unwrap();
        let d = crate::server::tests::daemon(root.path(), Registry::default());
        lock(&d.inner).drain = Some(DrainState::default());
        assert!(lock(&d.inner).drain_holds());
        let fell = catch_unwind(AssertUnwindSafe(|| {
            let _ends = Ends(&d.inner);
            let _inner = lock(&d.inner);
            panic!("a fall in the middle of the drain");
        }));
        assert!(fell.is_err());
        let inner = lock(&d.inner);
        let ended = inner.drain.as_ref().and_then(|s| s.ended_ms);
        assert!(ended.is_some(), "the drain never ended");
        // It holds only for `HOLD_AFTER_MS` from now, no longer until argosd stops.
        assert!(!drain::holds(ended, now_ms() + drain::HOLD_AFTER_MS));
    }
}
