//! How many lines of history a terminal keeps above its screen (his words of 26/11: "eu nao
//! preciso dessas mensagem AQUI NO MEU TERMINAL"). A Claude Code session keeps a short history;
//! the column shell keeps the longer one, since it holds command output, not messages.

use argos_core::history::{SESSION_LINES, SHELL_LINES, kept_lines};

#[test]
fn a_session_keeps_two_hundred_lines() {
    assert_eq!(SESSION_LINES, 200);
    assert_eq!(kept_lines(false), SESSION_LINES);
}

#[test]
fn the_column_shell_keeps_two_thousand() {
    assert_eq!(SHELL_LINES, 2000);
    assert_eq!(kept_lines(true), SHELL_LINES);
}

#[test]
fn a_full_session_history_stays_near_a_megabyte() {
    // A vt100 cell is 32 bytes; his sessions are 169 columns wide (measured 26/11). At 2,000
    // lines each held 10.8 MB; at 200, about 1.1 MB.
    let bytes = SESSION_LINES * 169 * 32;
    assert!(bytes <= 1_100_000, "{bytes}");
}
