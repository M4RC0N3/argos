//! A conversation a session sent into Claude Code's own background process: the window stays on
//! it, but the process that runs it is the background daemon's, not argos's. Claude Code says
//! which conversation each background worker resumed in its roster
//! (`<CLAUDE_CONFIG_DIR>/daemon/roster.json`), and only that tie lets a line follow it: the
//! daemon's spares inherit the `ARGOS_SESSION` of whichever session started the daemon, so the
//! Janus record's `argos:<key>` names that line for every session of the profile, and is not read.

use serde_json::Value;

use crate::launch::is_session_id;

/// Where Claude Code keeps the roster of its background workers, under a config folder.
pub const ROSTER: &str = "daemon/roster.json";

/// The conversation that the background worker running `pid` as `session_id` resumed (a fork
/// gets a new id; a plain resume keeps it). None when the roster has no such worker, when it was
/// not a resume, or when anything in it is not what Claude Code writes today.
pub fn resumed_from(roster: &str, pid: u32, session_id: &str) -> Option<String> {
    let roster: Value = serde_json::from_str(roster).ok()?;
    roster
        .get("workers")?
        .as_object()?
        .values()
        .find(|w| {
            w.get("replPid").and_then(Value::as_u64) == Some(u64::from(pid))
                && w.get("sessionId").and_then(Value::as_str) == Some(session_id)
        })
        .and_then(|w| {
            let launch = w.get("dispatch")?.get("launch")?;
            if launch.get("mode").and_then(Value::as_str) != Some("resume") {
                return None;
            }
            // A path to the transcript (`…/<id>.jsonl`) or the bare id.
            let from = launch.get("sessionId")?.as_str()?;
            let from = from.rsplit('/').next()?;
            let from = from.strip_suffix(".jsonl").unwrap_or(from);
            is_session_id(from).then(|| from.to_string())
        })
}

/// The processes the roster names as its workers' (`replPid`), whatever they run. None for a
/// roster that is not what Claude Code writes today.
pub fn workers(roster: &str) -> Vec<u32> {
    let Ok(roster) = serde_json::from_str::<Value>(roster) else {
        return Vec::new();
    };
    roster
        .get("workers")
        .and_then(Value::as_object)
        .map(|all| {
            all.values()
                .filter_map(|w| w.get("replPid")?.as_u64()?.try_into().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// The Claude Code config folders of the perfis table (`claude<TAB>profile<TAB>folder`), in its
/// order, each once.
pub fn claude_homes(table: &str) -> Vec<String> {
    let mut homes: Vec<String> = Vec::new();
    for line in table.lines() {
        if let ["claude", _, folder] = line.split('\t').collect::<Vec<_>>()[..] {
            let folder = folder.trim_end_matches('/');
            if !folder.is_empty() && !homes.iter().any(|h| h == folder) {
                homes.push(folder.to_string());
            }
        }
    }
    homes
}

/// A conversation sent into the background: `to`, a worker's, resumed `from`, in `cwd`. The
/// worker's record names no line it can be trusted for (its `argos:<key>` is the daemon starter's),
/// so the tie is `from`, the conversation the line holds, and the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fork {
    pub from: String,
    pub to: String,
    pub cwd: String,
}

/// The most forks followed from one conversation: a chain longer than this is not one line's.
const MAX_FORKS: usize = 8;

/// The conversation a line in `cwd` runs now, from the one its own process last said: each fork
/// of that conversation into the background, in order. A fork of another line's conversation, or
/// in another folder, is not this line's.
pub fn followed<'a>(forks: &'a [Fork], cwd: &str, said: &'a str) -> &'a str {
    let cwd = cwd.trim_end_matches('/');
    let mut id = said;
    for _ in 0..MAX_FORKS {
        let Some(f) = forks
            .iter()
            .find(|f| f.from == id && f.cwd.trim_end_matches('/') == cwd)
        else {
            break;
        };
        id = &f.to;
    }
    id
}

/// What holds a line whose conversation lives on outside argos, by the conversations alive outside
/// it that hold the line (`holders`: the ones that name it, and its own conversation).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Nothing outside argos holds it.
    Free,
    /// Only its own conversation, in background workers the roster ties to it (a fork of what the
    /// line holds, in its folder): nothing of his is open on them, no window to close. argos stops
    /// them (`claude stop`, which keeps the conversation) and opens the line once they are gone
    /// (30/11, 15:20: a restart left the central's conversation in a worker, and the new central
    /// waited for it with no end).
    Stop(Vec<String>),
    /// Anything else: the conversation open in another terminal, or a worker the roster ties to
    /// a conversation no line holds. The line waits for it to close, as before.
    Wait,
}

/// The conversations a line in `cwd` ran, from `said`, the one it holds, through each fork of it
/// the roster tied in that folder.
fn chain<'a>(forks: &'a [Fork], cwd: &str, said: &'a str) -> Vec<&'a str> {
    let cwd = cwd.trim_end_matches('/');
    let mut chain = vec![said];
    let mut id = said;
    for _ in 0..MAX_FORKS {
        let Some(f) = forks
            .iter()
            .find(|f| f.from == id && f.cwd.trim_end_matches('/') == cwd)
        else {
            break;
        };
        id = &f.to;
        if chain.contains(&id) {
            break;
        }
        chain.push(id);
    }
    chain
}

/// Whether `id` runs in a background worker the roster ties to the line in `cwd` that holds
/// `said`: the end of a fork, in that folder, on the line's chain.
fn worker_of(forks: &[Fork], cwd: &str, said: &str, id: &str) -> bool {
    let folder = cwd.trim_end_matches('/');
    chain(forks, cwd, said).contains(&id)
        && forks
            .iter()
            .any(|f| f.to == id && f.cwd.trim_end_matches('/') == folder)
}

/// What holds the line in `cwd` that holds `said`, by the conversations alive outside argos that
/// hold it (`holders`). `others` are the other lines, each `(cwd, said)`: a holder the roster ties
/// to another line's chain is that line's worker, not this one's. A spare inherits the
/// `ARGOS_SESSION` of whoever started Claude Code's daemon (on 30/11, the central), so every worker
/// names that line; it does not hold it. What is left holds it: `Stop` when each one is the line's
/// own worker, `Wait` when any is not.
pub fn hold(
    forks: &[Fork],
    cwd: &str,
    said: Option<&str>,
    holders: &[String],
    others: &[(&str, &str)],
) -> Hold {
    let mut left: Vec<String> = holders
        .iter()
        .filter(|h| {
            !others
                .iter()
                .any(|(cwd, said)| worker_of(forks, cwd, said, h))
        })
        .cloned()
        .collect();
    if left.is_empty() {
        return Hold::Free;
    }
    let Some(said) = said else {
        return Hold::Wait;
    };
    if left.iter().all(|h| worker_of(forks, cwd, said, h)) {
        left.sort();
        left.dedup();
        Hold::Stop(left)
    } else {
        Hold::Wait
    }
}

/// The shell line that stops a background worker, as he stops one: `claude stop <short id>`
/// (Claude Code's roster keys each worker by the first 8 characters of its conversation).
pub fn stop_command(claude: &str, id: &str) -> String {
    let short: String = id.chars().take(8).collect();
    format!(
        "{} stop {}",
        crate::launch::program(claude),
        crate::launch::quote(&short)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workers_of_a_roster_are_its_repl_processes() {
        let roster = r#"{"proto": 1, "workers": {
            "w1": {"sessionId": "a", "replPid": 4101},
            "w2": {"sessionId": "b", "replPid": 4102},
            "w3": {"sessionId": "c"}
        }}"#;
        let mut found = workers(roster);
        found.sort_unstable();
        assert_eq!(found, [4101, 4102]);
        assert!(workers("not json").is_empty());
        assert!(workers(r#"{"proto": 1}"#).is_empty());
    }

    const OLD: &str = "3c1d9e20-7a4b-4c5d-8e6f-1a2b3c4d5e6f";
    const NEW: &str = "9e8d7c6b-5a49-4382-a716-0f1e2d3c4b5a";

    /// The shape of the roster Claude Code wrote in November 2026, cut to what is read.
    fn roster(pid: u32, id: &str, mode: &str, from: &str) -> String {
        serde_json::json!({
            "proto": 1,
            "supervisorPid": 4200,
            "workers": {
                &id[..8]: {
                    "pid": 4240,
                    "sessionId": id,
                    "cwd": "/h/x",
                    "dispatch": {
                        "sessionId": id,
                        "source": "slash",
                        "launch": {"mode": mode, "sessionId": from, "fork": true},
                    },
                    "replPid": pid,
                }
            }
        })
        .to_string()
    }

    #[test]
    fn a_fork_into_the_background_names_the_conversation_it_came_from() {
        let text = roster(
            4242,
            NEW,
            "resume",
            &format!("/h/.claude-x/projects/-h-x/{OLD}.jsonl"),
        );
        assert_eq!(resumed_from(&text, 4242, NEW).as_deref(), Some(OLD));
        // The bare id reads the same.
        let text = roster(4242, NEW, "resume", OLD);
        assert_eq!(resumed_from(&text, 4242, NEW).as_deref(), Some(OLD));
    }

    #[test]
    fn only_the_worker_of_that_process_and_that_conversation_counts() {
        let text = roster(4242, NEW, "resume", OLD);
        assert_eq!(resumed_from(&text, 1234, NEW), None);
        assert_eq!(resumed_from(&text, 4242, OLD), None);
    }

    #[test]
    fn a_worker_that_resumed_nothing_names_nothing() {
        assert_eq!(
            resumed_from(&roster(4242, NEW, "new", OLD), 4242, NEW),
            None
        );
        assert_eq!(
            resumed_from(&roster(4242, NEW, "resume", "x; rm -rf ~"), 4242, NEW),
            None
        );
        assert_eq!(resumed_from("{", 4242, NEW), None);
        assert_eq!(resumed_from("{\"workers\":[]}", 4242, NEW), None);
    }

    fn fork(from: &str, to: &str, cwd: &str) -> Fork {
        Fork {
            from: from.into(),
            to: to.into(),
            cwd: cwd.into(),
        }
    }

    #[test]
    fn a_line_follows_the_conversation_it_sent_into_the_background() {
        const THIRD: &str = "5d4c3b2a-1908-4f7e-9d6c-5b4a39281706";
        let forks = [fork(OLD, NEW, "/h/x/"), fork(NEW, THIRD, "/h/x")];
        // Its own process still says the old one: the line runs the newest.
        assert_eq!(followed(&forks, "/h/x", OLD), THIRD);
        assert_eq!(followed(&forks, "/h/x", NEW), THIRD);
        assert_eq!(followed(&[], "/h/x", OLD), OLD);
    }

    #[test]
    fn a_fork_of_another_folder_or_conversation_is_not_followed() {
        const OTHER: &str = "1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d";
        let forks = [fork(OLD, NEW, "/h/y")];
        assert_eq!(followed(&forks, "/h/x", OLD), OLD);
        let forks = [fork(NEW, OLD, "/h/x")];
        assert_eq!(followed(&forks, "/h/x", OTHER), OTHER);
    }

    #[test]
    fn a_loop_of_forks_ends() {
        let forks = [fork(OLD, NEW, "/h/x"), fork(NEW, OLD, "/h/x")];
        let id = followed(&forks, "/h/x", OLD);
        assert!(id == OLD || id == NEW);
    }

    #[test]
    fn the_claude_homes_come_from_the_table_each_once() {
        let table = "a\t/h/w\nb\t/h/b\nclaude\ta\t/h/.claude\n\
                     codex\ta\t/h/.codex\nclaude\tb\t/h/.claude-b/\n\
                     claude\tc\t/h/.claude\npadrao\ta\n";
        assert_eq!(claude_homes(table), ["/h/.claude", "/h/.claude-b"]);
        assert!(claude_homes("").is_empty());
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn nothing_outside_leaves_the_line_free() {
        assert_eq!(hold(&[], "/h/x", Some(OLD), &[], &[]), Hold::Free);
        assert_eq!(hold(&[], "/h/x", None, &[], &[]), Hold::Free);
    }

    #[test]
    fn the_line_s_own_conversation_in_a_worker_is_stopped() {
        // 30/11: the central's conversation went to a worker at 12:17; after the restart the
        // line holds the fork's id, and only that worker holds it.
        let forks = [fork(OLD, NEW, "/h/x")];
        assert_eq!(
            hold(&forks, "/h/x/", Some(NEW), &ids(&[NEW]), &[]),
            Hold::Stop(ids(&[NEW]))
        );
        // A line that still says the conversation it sent there stops the fork too.
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[NEW]), &[]),
            Hold::Stop(ids(&[NEW]))
        );
    }

    #[test]
    fn a_stranger_with_the_conversation_makes_the_line_wait() {
        // The conversation open in iTerm: no roster ties it, he has a window to close.
        assert_eq!(hold(&[], "/h/x", Some(OLD), &ids(&[OLD]), &[]), Hold::Wait);
        // Nor without a conversation of its own to tie it to.
        let forks = [fork(OLD, NEW, "/h/x")];
        assert_eq!(hold(&forks, "/h/x", None, &ids(&[NEW]), &[]), Hold::Wait);
    }

    #[test]
    fn a_worker_of_another_line_or_folder_makes_the_line_wait() {
        const OTHER: &str = "1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d";
        // A spare inherits the `ARGOS_SESSION` of whoever started the daemon: the worker names
        // this line, but runs another line's conversation.
        let forks = [fork(OTHER, NEW, "/h/x")];
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[NEW]), &[]),
            Hold::Wait
        );
        // The same fork, in another folder, is not this line's.
        let forks = [fork(OLD, NEW, "/h/y")];
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[NEW]), &[]),
            Hold::Wait
        );
    }

    #[test]
    fn its_own_worker_beside_a_stranger_still_waits() {
        const OTHER: &str = "1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d";
        let forks = [fork(OLD, NEW, "/h/x")];
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[NEW, OTHER]), &[]),
            Hold::Wait
        );
    }

    #[test]
    fn every_fork_on_the_line_s_chain_is_stopped() {
        const THIRD: &str = "5d4c3b2a-1908-4f7e-9d6c-5b4a39281706";
        let forks = [fork(OLD, NEW, "/h/x"), fork(NEW, THIRD, "/h/x")];
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[THIRD, NEW, NEW]), &[]),
            // Each once, in a stable order.
            Hold::Stop(ids(&[THIRD, NEW]))
        );
        // A loop of forks ends.
        let forks = [fork(OLD, NEW, "/h/x"), fork(NEW, OLD, "/h/x")];
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[NEW]), &[]),
            Hold::Stop(ids(&[NEW]))
        );
    }

    #[test]
    fn the_stop_names_the_short_id_as_he_types_it() {
        assert_eq!(stop_command("claude", NEW), "claude stop '9e8d7c6b'");
        assert_eq!(
            stop_command("/a b/claude", NEW),
            "'/a b/claude' stop '9e8d7c6b'"
        );
    }

    #[test]
    fn another_line_s_worker_that_only_names_this_line_does_not_hold_it() {
        // 30/11: the central started Claude Code's daemon, so every spare names it. Another line
        // sent its conversation there: its worker names the central, and is that line's.
        const OTHER: &str = "1b2c3d4e-5f60-4a7b-8c9d-0e1f2a3b4c5d";
        const OLD_STRANGER: &str = "2c3d4e5f-6a7b-4c8d-9e0f-1a2b3c4d5e6f";
        const OTHER_FORK: &str = "6a5b4c3d-2e1f-4a0b-9c8d-7e6f5a4b3c2d";
        let forks = [fork(OLD, NEW, "/h/x"), fork(OTHER, OTHER_FORK, "/h/y")];
        let others = [("/h/y", OTHER)];
        // Alone, it leaves the central free.
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[OTHER_FORK]), &others),
            Hold::Free
        );
        // Beside the central's own worker, only the own one is stopped.
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[NEW, OTHER_FORK]), &others),
            Hold::Stop(ids(&[NEW]))
        );
        // A stranger still holds it, whatever the other lines are.
        assert_eq!(
            hold(
                &forks,
                "/h/x",
                Some(OLD),
                &ids(&[NEW, OLD_STRANGER]),
                &others
            ),
            Hold::Wait
        );
        // Without the other line, the same worker is not known as anyone's: it holds.
        assert_eq!(
            hold(&forks, "/h/x", Some(OLD), &ids(&[OTHER_FORK]), &[]),
            Hold::Wait
        );
    }
}
