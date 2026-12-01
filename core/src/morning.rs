//! A central lives one day. The first time it rests after the morning, it gives way to a new one
//! in the same line of the rail, so no conversation runs for days (the central package of
//! 05/11/2026, row 8). Both the rule and the clock arithmetic live here, with no IO.

use crate::janus::Activity;

/// When the central's day starts: 05:00 local, in seconds after midnight. That is after his night
/// and before his morning, so the new central is the one he finds.
pub const MORNING: i64 = 5 * 3600;

/// How long (seconds) the old central must have been quiet: no key of his and no turn ending, from
/// wherever it came. A new day never cuts what he is doing.
pub const QUIET_FOR: i64 = 600;

const DAY: i64 = 86_400;

/// `HH:MM` or `HH:MM:SS` as seconds after midnight. None for anything else, `off` included.
pub fn parse_morning(text: &str) -> Option<i64> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len())
        || parts
            .iter()
            .any(|p| p.len() != 2 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let n: Vec<i64> = parts.iter().map(|p| p.parse().unwrap_or(99)).collect();
    let (h, m, s) = (n[0], n[1], n.get(2).copied().unwrap_or(0));
    (h < 24 && m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
}

/// The latest start of a day at or before `now`, `morning` seconds after local midnight. Local
/// time is UTC plus `offset` seconds. All values are Unix seconds.
pub fn day_start(now: i64, offset: i64, morning: i64) -> i64 {
    let local = now + offset;
    let mut start = local.div_euclid(DAY) * DAY + morning;
    if start > local {
        start -= DAY;
    }
    start - offset
}

/// Whether a central born at `born` gives way to a new one at `now`. Four things must hold: it
/// was born before today's day started, it is at rest with nothing running behind it (`Idle`),
/// it has been at rest for `QUIET_FOR` since its state began (`since`, as Janus wrote it), and
/// nobody has typed into it for `QUIET_FOR`. A turn that reaches it outside the terminal (the
/// remote control of his phone) types no key, but its end starts a new state. Without `since`,
/// it stays. Whether the input box is empty is checked when the `/exit` is typed.
pub fn renew(
    born: i64,
    now: i64,
    offset: i64,
    morning: i64,
    activity: Option<Activity>,
    since: Option<i64>,
    last_input: Option<i64>,
) -> bool {
    born < day_start(now, offset, morning)
        && activity == Some(Activity::Idle)
        && since.is_some_and(|at| now - at >= QUIET_FOR)
        && last_input.is_none_or(|at| now - at >= QUIET_FOR)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Salvador, UTC-3, with no summer time.
    const SALVADOR: i64 = -3 * 3600;
    /// 2026-11-05 00:00 in Salvador, in Unix seconds (03:00 UTC).
    const MIDNIGHT: i64 = 1_793_847_600;

    /// At rest since long ago: only the other rules decide.
    const RESTED: Option<i64> = Some(0);

    fn at(h: i64, m: i64) -> i64 {
        MIDNIGHT + h * 3600 + m * 60
    }

    #[test]
    fn the_morning_is_written_as_a_clock() {
        assert_eq!(parse_morning("05:00"), Some(MORNING));
        assert_eq!(parse_morning("23:59:59"), Some(DAY - 1));
        assert_eq!(parse_morning("00:00"), Some(0));
        for bad in [
            "off",
            "",
            "5:00",
            "05",
            "24:00",
            "05:60",
            "05:00:60",
            "05:00:00:00",
            "aa:bb",
        ] {
            assert_eq!(parse_morning(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_day_starts_at_the_latest_morning() {
        assert_eq!(day_start(at(5, 0), SALVADOR, MORNING), at(5, 0));
        assert_eq!(day_start(at(14, 30), SALVADOR, MORNING), at(5, 0));
        assert_eq!(day_start(at(23, 59), SALVADOR, MORNING), at(5, 0));
        // Before 05:00 the day is still yesterday's.
        assert_eq!(day_start(at(4, 59), SALVADOR, MORNING), at(5, 0) - DAY);
        assert_eq!(day_start(at(0, 30), SALVADOR, MORNING), at(5, 0) - DAY);
        // The same instant in UTC: the morning is local.
        assert_eq!(day_start(at(5, 0), 0, MORNING), at(2, 0));
    }

    #[test]
    fn yesterdays_central_gives_way_once_it_rests_after_the_morning() {
        let born = at(9, 0) - DAY;
        let idle = Some(Activity::Idle);
        assert!(renew(born, at(5, 0), SALVADOR, MORNING, idle, RESTED, None));
        assert!(renew(
            born,
            at(10, 0),
            SALVADOR,
            MORNING,
            idle,
            RESTED,
            Some(at(9, 50))
        ));
        // Not before the morning.
        assert!(!renew(
            born,
            at(4, 59),
            SALVADOR,
            MORNING,
            idle,
            RESTED,
            None
        ));
        // A central born this morning lives the day, even one born at 05:00 sharp.
        assert!(!renew(
            at(5, 1),
            at(23, 0),
            SALVADOR,
            MORNING,
            idle,
            RESTED,
            None
        ));
        assert!(!renew(
            at(5, 0),
            at(23, 0),
            SALVADOR,
            MORNING,
            idle,
            RESTED,
            None
        ));
        // One born before 05:00 today gives way at 05:00.
        assert!(renew(
            at(4, 0),
            at(5, 0),
            SALVADOR,
            MORNING,
            idle,
            RESTED,
            None
        ));
    }

    #[test]
    fn a_central_at_work_or_just_typed_into_waits() {
        let born = at(9, 0) - DAY;
        let now = at(6, 0);
        for busy in [
            Activity::Working,
            Activity::Waiting,
            Activity::Background,
            Activity::Starting,
            Activity::Unknown,
        ] {
            assert!(
                !renew(born, now, SALVADOR, MORNING, Some(busy), RESTED, None),
                "{busy:?}"
            );
        }
        assert!(!renew(born, now, SALVADOR, MORNING, None, RESTED, None));
        // His last key is recent: it waits until QUIET_FOR has gone by.
        assert!(!renew(
            born,
            now,
            SALVADOR,
            MORNING,
            Some(Activity::Idle),
            RESTED,
            Some(now - QUIET_FOR + 1)
        ));
        assert!(renew(
            born,
            now,
            SALVADOR,
            MORNING,
            Some(Activity::Idle),
            RESTED,
            Some(now - QUIET_FOR)
        ));
    }

    /// A turn from his phone (Claude Code's remote control) types no key into the terminal: the
    /// old central took its end for the quiet and typed `/exit` two seconds after answering him
    /// (bug of 08/11). The rest counts from the end of the last turn, wherever it came from.
    #[test]
    fn a_central_whose_turn_just_ended_waits_though_no_key_came() {
        let born = at(9, 0) - DAY;
        let now = at(12, 5);
        let idle = Some(Activity::Idle);
        assert!(!renew(
            born,
            now,
            SALVADOR,
            MORNING,
            idle,
            Some(now - 2),
            None
        ));
        assert!(!renew(
            born,
            now,
            SALVADOR,
            MORNING,
            idle,
            Some(now - QUIET_FOR + 1),
            None
        ));
        assert!(renew(
            born,
            now,
            SALVADOR,
            MORNING,
            idle,
            Some(now - QUIET_FOR),
            None
        ));
        // When its rest began is unknown: it stays, since cutting him off is the worse mistake.
        assert!(!renew(born, now, SALVADOR, MORNING, idle, None, None));
    }
}
