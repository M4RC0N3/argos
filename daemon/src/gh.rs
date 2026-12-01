//! `gh` and `git` as he runs them, for the session's `argosd mcp` (`proof::judged`), never for the
//! background process: each call within its time, its output or none. A missing program,
//! a failure, a call past the time (killed) or an output that is no text all say none.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How often a running call is looked at.
const POLL: Duration = Duration::from_millis(20);

/// The output of `argv` (the program first) within `limit`, or none: the session's check gives
/// each call what is left of its time, at most `GH_TIMEOUT_SECS`.
pub(crate) fn within(argv: &[String], limit: Duration) -> Option<String> {
    let (program, args) = argv.split_first()?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // read on a thread of its own, for a full pipe never to hold the call
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        stdout.read_to_end(&mut out).map(|_| out)
    });
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let out = reader.join().ok()?.ok()?;
    status
        .success()
        .then(|| String::from_utf8(out).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    fn run(a: &[String]) -> Option<String> {
        within(a, Duration::from_secs(argos_core::proof::GH_TIMEOUT_SECS))
    }

    #[test]
    fn its_output_when_it_succeeds_and_none_otherwise() {
        assert_eq!(
            run(&argv(&["sh", "-c", "echo main"])).as_deref(),
            Some("main\n")
        );
        assert_eq!(run(&argv(&["sh", "-c", "echo main; exit 1"])), None);
        assert_eq!(run(&argv(&["programa-que-nao-existe-inventado"])), None);
        assert_eq!(run(&[]), None);
    }

    #[test]
    fn a_call_past_its_time_is_killed_and_says_none() {
        let started = Instant::now();
        let got = within(
            &argv(&["sh", "-c", "sleep 5; echo tarde"]),
            Duration::from_millis(300),
        );
        assert_eq!(got, None);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
    }
}
