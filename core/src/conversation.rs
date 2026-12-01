//! Whether a closed row has a conversation to resume (69838f03). Claude Code writes the
//! conversation down at the first message (`daemon/src/transcript.rs` looks for it); a row closed
//! before any has an id and nothing to resume. argosd looks each id up outside its lock, keeps
//! what it found, and says in the list which closed rows are empty, so the window's "Retomar
//! todas" counts only the others. The rule lives here, with no IO.

/// How long an id not found waits before it is looked up again (seconds).
pub const AGAIN_AFTER: i64 = 60;

/// What argosd found of an id: whether an account wrote it down, and when it looked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known {
    pub written: bool,
    pub at: i64,
}

/// Whether the id is looked up now: never looked up, or not found `AGAIN_AFTER` ago. One found is
/// never looked up again: Claude Code never takes a conversation back.
pub fn due(known: Option<Known>, now: i64) -> bool {
    known.is_none_or(|k| !k.written && now - k.at >= AGAIN_AFTER)
}

/// Whether a row is empty: closed, with an id that argosd looked up and no account wrote. Not
/// looked up yet, or nothing to read (no `projects` folder anywhere), it counts as before.
pub fn empty(open: bool, has_id: bool, known: Option<Known>) -> bool {
    !open && has_id && known.is_some_and(|k| !k.written)
}
