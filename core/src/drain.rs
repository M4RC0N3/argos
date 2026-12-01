//! The restart closes the sessions in waves before the bootout. On 29/11 at 22:50:40 the bootout
//! let the kernel hang up about thirty sessions in the same second: 6 s with the system at 80 %
//! and `kernel_task` at 300 %, paging back processes only for them to die. argosd now closes them
//! itself, a few at a time, the rest first and the central last, and the bootout comes after.
//! The rule lives here, with no IO: argosd hangs up the PTYs and reads the clock.

use crate::waves::Kind;

/// At most this many sessions are closing at once.
pub const MAX_CLOSING: usize = 4;
/// A session that has not left this long (8 s) after its hang-up stops holding a slot: the drain
/// goes on, and the bootout closes it.
pub const CLOSE_WAIT_MS: i64 = 8_000;
/// The whole drain ends here (60 s), whatever is left: the bootout closes the rest.
pub const DRAIN_MAX_MS: i64 = 60_000;

/// A session hung up by the drain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closing {
    pub key: String,
    /// When it was hung up (Unix milliseconds).
    pub since_ms: i64,
    /// Its process left.
    pub gone: bool,
}

/// A session the drain will close, by its kind in the order of the waves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrainRow {
    pub key: String,
    pub kind: Kind,
}

/// How many more may be hung up now: `MAX_CLOSING` less the ones that still count (not gone,
/// hung up less than `CLOSE_WAIT_MS` ago).
pub fn slots(closing: &[Closing], now: i64) -> usize {
    let holding = closing
        .iter()
        .filter(|c| !c.gone && now - c.since_ms < CLOSE_WAIT_MS)
        .count();
    MAX_CLOSING.saturating_sub(holding)
}

/// The order they close in: the rest first, then the rows that hold a front, then the posts and
/// the chiefs, and the central last, so the rail loses what matters last. Ties keep their order.
pub fn order(rows: &mut [DrainRow]) {
    rows.sort_by_key(|r| std::cmp::Reverse(r.kind));
}

/// After a drain, nothing opens for this long (2 min): the bootout comes right after, and a
/// central or a wave reopened in between would only be hung up again. A bootout that never
/// comes lets the sessions open again once it passes.
pub const HOLD_AFTER_MS: i64 = 120_000;

/// Whether a drain still holds what would open a session: while it runs (`ended_ms` none), and
/// `HOLD_AFTER_MS` after it ended.
pub fn holds(ended_ms: Option<i64>, now: i64) -> bool {
    ended_ms.is_none_or(|ended| now - ended < HOLD_AFTER_MS)
}

/// What a drain asked from inside the Argos hears, and nothing closes: from a session or a column
/// terminal it would close every session of every profile, the centrals too, with no "reiniciar"
/// typed by him.
pub const FROM_INSIDE: &str = "O fechamento em ondas roda só fora do Argos, no iTerm ou no Terminal (o make restart-daemon, o argosd upgrade): de dentro de uma sessão ou do terminal da coluna, ele fecharia todas as sessões, as centrais também, sem o reiniciar digitado. Nada fechou.";

/// Whether a drain is asked from inside the Argos: the asker runs with a session's or a column
/// terminal's mark (`marked`, `ARGOS_SESSION` or `ARGOS_TERMINAL`), or one of its ancestors
/// (`ancestors`) is the process of an open session or a column terminal (`inside`), for a client
/// that dropped the marks.
pub fn asked_from_inside(marked: bool, ancestors: &[u32], inside: &[u32]) -> bool {
    marked || ancestors.iter().any(|p| inside.contains(p))
}

/// Whether the drain is over: nothing left to close, or its ceiling reached.
pub fn done(started_ms: i64, now: i64, left: usize) -> bool {
    left == 0 || now - started_ms >= DRAIN_MAX_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closing(key: &str, since_ms: i64, gone: bool) -> Closing {
        Closing {
            key: key.into(),
            since_ms,
            gone,
        }
    }

    #[test]
    fn the_constants_are_the_planned_ones() {
        assert_eq!(MAX_CLOSING, 4);
        assert_eq!(CLOSE_WAIT_MS, 8_000);
        assert_eq!(DRAIN_MAX_MS, 60_000);
    }

    #[test]
    fn four_close_at_once() {
        assert_eq!(slots(&[], 0), 4);
        let four: Vec<Closing> = (0..4)
            .map(|i| closing(&format!("k{i}"), 0, false))
            .collect();
        assert_eq!(slots(&four, 1_000), 0);
        assert_eq!(slots(&four[..3], 1_000), 1);
    }

    #[test]
    fn a_gone_row_frees_its_slot() {
        let mut four: Vec<Closing> = (0..4)
            .map(|i| closing(&format!("k{i}"), 0, false))
            .collect();
        four[2].gone = true;
        assert_eq!(slots(&four, 1_000), 1);
    }

    #[test]
    fn a_row_past_close_wait_no_longer_holds_a_slot() {
        let one = [closing("k", 0, false)];
        assert_eq!(slots(&one, CLOSE_WAIT_MS - 1), 3);
        assert_eq!(slots(&one, CLOSE_WAIT_MS), 4);
    }

    #[test]
    fn the_central_closes_last() {
        let row = |key: &str, kind| DrainRow {
            key: key.into(),
            kind,
        };
        let mut rows = vec![
            row("central", Kind::Central),
            row("resto-1", Kind::Rest),
            row("posto", Kind::Post),
            row("frente", Kind::Front),
            row("chefe", Kind::Chief),
            row("resto-2", Kind::Rest),
        ];
        order(&mut rows);
        let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(
            keys,
            ["resto-1", "resto-2", "frente", "posto", "chefe", "central"]
        );
    }

    #[test]
    fn the_drain_ends_at_its_ceiling_or_when_nothing_is_left() {
        assert!(done(0, DRAIN_MAX_MS, 5));
        assert!(!done(0, DRAIN_MAX_MS - 1, 5));
        assert!(!done(0, 1, 5));
        assert!(done(0, 1, 0));
    }

    #[test]
    fn nothing_opens_while_a_drain_runs_and_for_a_while_after() {
        assert_eq!(HOLD_AFTER_MS, 120_000);
        assert!(holds(None, 0));
        assert!(holds(Some(1_000), 1_000));
        assert!(holds(Some(1_000), 1_000 + HOLD_AFTER_MS - 1));
        assert!(!holds(Some(1_000), 1_000 + HOLD_AFTER_MS));
    }

    #[test]
    fn a_drain_from_inside_the_argos_is_refused() {
        // A session's or a column terminal's mark.
        assert!(asked_from_inside(true, &[], &[]));
        // No mark, but a session (200) or a column terminal (500) above it.
        assert!(asked_from_inside(false, &[300, 200, 1], &[200, 500]));
        assert!(asked_from_inside(false, &[300, 500, 1], &[200, 500]));
        // His iTerm or Terminal: nothing of the Argos above it.
        assert!(!asked_from_inside(false, &[300, 1], &[200, 500]));
        assert!(!asked_from_inside(false, &[], &[]));
        assert!(FROM_INSIDE.ends_with("Nada fechou."));
    }
}
