//! `command`: a slash command a program types into a session (the quota governor's `/effort
//! high`), and when it may. The empty input box is the daemon's to check, with the write.

use crate::janus::Activity;

/// Characters a command may have, its `/` included.
pub const COMMAND_MAX: usize = 200;

pub const NOT_A_COMMAND: &str = "Um comando começa por / e cabe numa linha.";
pub const CLOSED: &str = "A sessão está fechada.";
pub const NOT_AT_REST: &str = "A sessão não está parada; o comando fica para depois.";
/// The input box may hold his draft: the command would join it.
pub const DRAFT: &str = "A sessão pode ter texto digitado; o comando fica para depois.";

/// Why `text` is not one slash command on one line, or None: a `/`, a command's name right after
/// it, at most `COMMAND_MAX` characters and no control character (an Enter inside would send the
/// rest as a prompt; Esc or a paste mark leave the box in a state nobody can tell).
pub fn text_refusal(text: &str) -> Option<&'static str> {
    let named = text
        .strip_prefix('/')
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_alphanumeric());
    let fits = text.chars().count() <= COMMAND_MAX;
    if named && fits && !text.chars().any(char::is_control) {
        None
    } else {
        Some(NOT_A_COMMAND)
    }
}

/// Why a command may not be typed into a session in this state, or None. `activity` is None for
/// a closed session. Only at rest with nothing behind it: at work it would queue as his next
/// prompt, a question or a permission would take the keys, a command running behind is his,
/// opening has no box drawn yet, and with no state nobody knows what the screen shows.
pub fn state_refusal(activity: Option<Activity>) -> Option<&'static str> {
    match activity {
        Some(Activity::Idle) => None,
        Some(_) => Some(NOT_AT_REST),
        None => Some(CLOSED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_one_slash_command_on_one_line() {
        assert_eq!(text_refusal("/effort high"), None);
        assert_eq!(text_refusal("/model"), None);
        let longest = format!("/{}", "a".repeat(COMMAND_MAX - 1));
        assert_eq!(text_refusal(&longest), None);
        for text in [
            "",
            "/",
            "/ effort",
            "effort high",
            // An Enter inside would send the rest as a prompt; Esc or a paste mark would leave the
            // box in a state nobody can tell.
            "/effort high\r",
            "/effort\nhigh",
            "/effort\x1b[A",
            "/effort\u{9b}A",
            "/effort\x7f",
            "/effort\t",
        ] {
            assert_eq!(text_refusal(text), Some(NOT_A_COMMAND), "{text:?}");
        }
        let too_long = format!("/{}", "a".repeat(COMMAND_MAX));
        assert_eq!(text_refusal(&too_long), Some(NOT_A_COMMAND));
        // Characters, not bytes.
        let accented = format!("/a {}", "é".repeat(COMMAND_MAX - 3));
        assert_eq!(text_refusal(&accented), None);
        let accented_too_long = format!("/a {}", "é".repeat(COMMAND_MAX - 2));
        assert_eq!(text_refusal(&accented_too_long), Some(NOT_A_COMMAND));
    }

    #[test]
    fn only_a_session_at_rest_with_nothing_behind_takes_a_command() {
        assert_eq!(state_refusal(Some(Activity::Idle)), None);
        // At work it would queue as his next prompt; a question or a permission would take the
        // keys; a command running behind is his; opening, the box is not drawn yet; with no
        // state nobody knows what the screen shows.
        for activity in [
            Activity::Working,
            Activity::Waiting,
            Activity::Background,
            Activity::Starting,
            Activity::Unknown,
        ] {
            assert_eq!(
                state_refusal(Some(activity)),
                Some(NOT_AT_REST),
                "{activity:?}"
            );
        }
        assert_eq!(state_refusal(None), Some(CLOSED));
    }
}
