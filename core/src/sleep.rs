//! Idle sessions sleep (his "sim para dormir as sessoes", 25/11 ~16:20). On 25/11, 40 of 50 open
//! sessions had no key of his from the 11:36 restart to 15:45, each `claude` holding ~310 MB. A
//! row at rest for three hours, with nothing that keeps it awake, sleeps: argosd types `/exit`, and
//! the row stays on the rail, closed and asleep, with its conversation. It wakes on his click or
//! `argos_wake`, through the waves. The rule lives here, with no IO.

use crate::janus::Activity;

/// How long (seconds) a row rests, with no key of his, before it sleeps.
pub const SLEEP_AFTER: i64 = 3 * 3600;

/// What `argos_wake` says of a row that is not asleep.
pub const NOT_ASLEEP: &str = "Essa sessão não está dormindo.";

/// What argosd knows of an open row, for the rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub central: bool,
    /// A chief or the occupant of a post (by its name).
    pub post: bool,
    pub activity: Option<Activity>,
    /// When its state began, as Janus wrote it (Unix seconds).
    pub since: Option<i64>,
    /// His last key in this life (Unix seconds).
    pub last_input: Option<i64>,
    /// When its process was spawned in this life (Unix seconds).
    pub born: Option<i64>,
    /// Its last state line said `espera: ele` (kept on disk across a restart).
    pub waits_on_him: bool,
    /// On a conversation its window sent into Claude Code's own background.
    pub forked: bool,
    /// Its column terminal runs a command.
    pub terminal_busy: bool,
    /// Its input box is empty.
    pub box_empty: bool,
}

/// Whether the row sleeps at `now`. A question or a permission on screen is `Waiting`, never
/// `Idle`, so it never sleeps; neither does the central, a post, a row waiting on him, a forked
/// row, a row whose terminal runs a command or one with text in its box. A request of his open in
/// the Pendências does not keep a row awake (his decision of 23/11 for the map, asked again on
/// 25/11): only `espera: ele` does.
pub fn sleeps(r: &Row, now: i64) -> bool {
    sleeps_after(r, now, SLEEP_AFTER)
}

/// `sleeps`, with the rest it takes (seconds) given.
pub fn sleeps_after(r: &Row, now: i64, after: i64) -> bool {
    let rested = |at: Option<i64>| at.is_some_and(|at| now - at >= after);
    r.activity == Some(Activity::Idle)
        && rested(r.since)
        && rested(r.born)
        && r.last_input.is_none_or(|at| now - at >= after)
        && !r.central
        && !r.post
        && !r.waits_on_him
        && !r.forked
        && !r.terminal_busy
        && r.box_empty
}

/// What `argos_wake` says once the row is in the queue of the waves, with `queued` rows in it,
/// itself counted.
pub fn waking(name: &str, queued: usize) -> String {
    if queued <= 1 {
        format!("Acordando: {name} entrou na fila das ondas, a única nela.")
    } else {
        format!("Acordando: {name} entrou na fila das ondas, com {queued} sessões nela.")
    }
}

/// A row told `/exit` to sleep is ended if it has not closed this long after (seconds).
pub const EXIT_WITHIN: i64 = 10;

/// What becomes of a row told `/exit` to sleep that is still open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Late {
    /// Not yet `EXIT_WITHIN` after the `/exit`.
    Wait,
    /// It did not close and he typed nothing since: its process is ended.
    End,
    /// He typed in it after the `/exit`, or it is at work again (review of #145): nothing is
    /// killed.
    Spare,
}

/// `typed_at`, when argos typed `/exit`; `last_input`, his last key in the row; `working`, the
/// row is at work again (a message of another session came in before the `/exit`).
pub fn late(typed_at: i64, now: i64, last_input: Option<i64>, working: bool) -> Late {
    if working || last_input.is_some_and(|k| k >= typed_at) {
        Late::Spare
    } else if now - typed_at >= EXIT_WITHIN {
        Late::End
    } else {
        Late::Wait
    }
}

/// Who holds a post, as the perfis company file says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posts<'a> {
    /// No company file: nobody holds a post.
    NoCompany,
    /// The file's text, which reads.
    Known(&'a str),
    /// A file that does not read: who holds a post is not known.
    Unreadable,
}

/// Whether the row named `name` holds a post, and so never sleeps. Not knowing (review of #145),
/// every row counts as one: the rule stays on the safe side, and nobody sleeps.
pub fn is_post(posts: &Posts<'_>, name: &str) -> bool {
    match posts {
        Posts::NoCompany => false,
        Posts::Known(text) => crate::company::is_post_anywhere(text, name),
        Posts::Unreadable => true,
    }
}
