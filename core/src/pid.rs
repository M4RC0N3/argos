//! Whether the process alive under a record's pid is the one that wrote the record. macOS reuses
//! pids: on 26/11 at 12:48, the pid of a test Claude Code that died on 22/11 went to a system
//! service, its record "came back to life", and the window showed a session outside argos waiting
//! for him that no one was running. A pid that answers `kill(pid, 0)` is only a process with that
//! number; the one that wrote the record started before the record's last write.

/// Seconds a process may seem to start after a record it wrote: the record's times are whole
/// seconds, and the clock can step a little between the two readings.
pub const SLACK: i64 = 2;

/// Whether the process under a record's pid started after the record's last write, `SLACK`
/// apart, so it is not the one that wrote it. `started` is when that process started, in Unix
/// seconds; `written` are the record's own times (`updated_at`, `since`, the file's modification
/// time), any of them unreadable. Without the start or without any time, nothing says the pid was
/// reused, and the record is kept as before.
pub fn reused(started: Option<i64>, written: &[Option<i64>]) -> bool {
    match (started, written.iter().flatten().max()) {
        (Some(started), Some(last)) => started > last.saturating_add(SLACK),
        _ => false,
    }
}

/// The seconds `ps -o etime=` says a process has run: `[[dd-]hh:]mm:ss`, with the spaces `ps`
/// puts around it, and None for anything else. The same on macOS and Linux, in every locale,
/// unlike `lstart`.
pub fn elapsed(text: &str) -> Option<i64> {
    let text = text.trim();
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (Some(number(days)?), clock),
        None => (None, text),
    };
    let parts: Vec<i64> = clock.split(':').map(number).collect::<Option<_>>()?;
    let (hours, minutes, seconds) = match (days, parts.as_slice()) {
        (None, [m, s]) => (0, *m, *s),
        (_, [h, m, s]) if *h < 24 => (*h, *m, *s),
        _ => return None,
    };
    (minutes < 60 && seconds < 60)
        .then(|| days.unwrap_or(0) * 86_400 + hours * 3_600 + minutes * 60 + seconds)
}

/// Digits only: no sign, no space.
fn number(text: &str) -> Option<i64> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::janus::utc_seconds;

    #[test]
    fn the_process_that_wrote_the_record_keeps_it() {
        // Started, then wrote: the times come after the start.
        assert!(!reused(Some(100), &[Some(200), Some(150), Some(200)]));
        // Started and wrote in the same second.
        assert!(!reused(Some(200), &[Some(200), Some(200), Some(200)]));
        // A session idle for days: its record is old, and it is older still.
        assert!(!reused(Some(100), &[Some(100 + 4 * 86_400), None, None]));
    }

    #[test]
    fn a_pid_reused_after_the_record_was_written_is_another_process() {
        assert!(reused(Some(1_000), &[Some(200), Some(150), Some(200)]));
        // The case of 26/11: written on 22/11 at 18:11 UTC; the service under the same pid started
        // on 26/11 at 12:48 in Salvador (15:48 UTC).
        let written = utc_seconds("2026-11-22T18:11:08Z");
        let service = utc_seconds("2026-11-26T15:48:00Z");
        assert!(reused(service, &[written, written, written]));
    }

    #[test]
    fn an_unreadable_start_keeps_the_record_as_before() {
        assert!(!reused(None, &[Some(200), Some(150), Some(200)]));
        assert!(!reused(None, &[]));
    }

    #[test]
    fn a_record_with_no_readable_time_is_kept_as_before() {
        assert!(!reused(Some(1_000), &[]));
        assert!(!reused(Some(1_000), &[None, None, None]));
    }

    #[test]
    fn the_last_write_is_what_counts() {
        // `since` is old, but the file was written after the process started: the process wrote it.
        assert!(!reused(Some(500), &[None, Some(100), Some(600)]));
        assert!(!reused(Some(500), &[Some(600), Some(100), None]));
        // Every time before the start: reused, whichever are missing.
        assert!(reused(Some(500), &[None, Some(100), Some(300)]));
    }

    #[test]
    fn a_start_within_the_slack_is_still_the_same_process() {
        assert!(!reused(Some(200 + SLACK), &[Some(200)]));
        assert!(reused(Some(200 + SLACK + 1), &[Some(200)]));
        assert_eq!(SLACK, 2);
    }

    #[test]
    fn ps_says_how_long_a_process_has_run() {
        assert_eq!(elapsed("00:00"), Some(0));
        assert_eq!(elapsed("05:07"), Some(307));
        assert_eq!(elapsed("  05:07\n"), Some(307));
        assert_eq!(elapsed("01:02:03"), Some(3_723));
        assert_eq!(elapsed("2-01:02:03"), Some(2 * 86_400 + 3_723));
        assert_eq!(elapsed("123-00:00:00"), Some(123 * 86_400));
        for bad in [
            "",
            " ",
            "5",
            ":",
            "05:",
            ":07",
            "05:60",
            "60:00:00",
            "01:60:00",
            "24:00:00",
            "1:02:03:04",
            "2-03:04",
            "-01:02",
            "a-01:02:03",
            "01:0x",
            "+1:02",
            "05 :07",
        ] {
            assert_eq!(elapsed(bad), None, "{bad:?}");
        }
    }
}
