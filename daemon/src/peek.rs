//! A session's screen as text, from the `screen` an `attach` 0×0 sends (`session::redraw`), for a
//! program that reads without the window: `argosd screen` and `argos_read`.

use crate::session::{MAX_COLS, MAX_ROWS, drawn_rows};

use argos_core::input_box;

use std::num::NonZeroU16;

/// Every line the screen holds, history first, with no colors and no blank lines at the end, and
/// the input box as he typed it (`input_box::marked`).
///
/// With history, `redraw` writes every line (history and screen) as text and colors, one row each,
/// before the screen's own state: that part, up to the first escape that is not a color, is the
/// text. With none, only the state comes, drawn by cursor moves, so it is drawn here, in a terminal
/// as large as a session gets: the rows land where the session has them.
pub fn screen_text(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(data);
    let head = no_colors(&text[..state_start(&text)]);
    let size = |n| NonZeroU16::new(n).expect("the limits are not 0");
    let mut term = vt100::Parser::new(size(MAX_ROWS), size(MAX_COLS), 0);
    term.process(data);
    let mut lines: Vec<String> = if head.trim().is_empty() {
        term.screen()
            .rows(0, MAX_COLS)
            .map(|row| row.trim_end().to_string())
            .collect()
    } else {
        head.split("\r\n")
            .map(|line| line.trim_end().to_string())
            .collect()
    };
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    // What Claude Code offers in the box (its suggestion, drawn faint) is marked: read as his
    // last input, it made sessions say he typed what he never did (18/11/2026). Either way the
    // data ends with the screen's state, so the parser holds the screen as the session shows it.
    match input_box::contents(&drawn_rows(term.screen())) {
        Some(contents) => input_box::marked(lines, &contents),
        None => lines,
    }
}

/// Where the first escape that is not a color (`ESC [ … m`) starts, or the end.
fn state_start(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != 0x1b {
            i += 1;
            continue;
        }
        if bytes.get(i + 1) != Some(&b'[') {
            return i;
        }
        let mut end = i + 2;
        while end < bytes.len() && !(0x40..=0x7e).contains(&bytes[end]) {
            end += 1;
        }
        if bytes.get(end) != Some(&b'm') {
            return i;
        }
        i = end + 1;
    }
    bytes.len()
}

/// `text` without its `ESC [ … m` sequences.
fn no_colors(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            for c in chars.by_ref() {
                if c == 'm' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The last `n` lines.
pub fn tail(mut lines: Vec<String>, n: usize) -> Vec<String> {
    let skip = lines.len().saturating_sub(n);
    lines.split_off(skip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::redraw;
    use argos_core::input_box::SUGGESTED;

    fn term(rows: u16, cols: u16, text: &str) -> vt100::Parser {
        let size = |n| std::num::NonZeroU16::new(n).unwrap();
        let mut p = vt100::Parser::new(size(rows), size(cols), 1000);
        p.process(text.as_bytes());
        p
    }

    #[test]
    fn a_screen_with_history_reads_every_line_in_order() {
        let mut text = String::new();
        for i in 1..=12 {
            text.push_str(&format!("\x1b[3{}mlinha {i}\x1b[m\r\n", i % 7));
        }
        text.push_str("\x1b[1m❯ \x1b[m");
        let p = term(5, 40, &text);
        assert!(p.screen().scrollback_len() > 0, "the test needs history");
        let lines = screen_text(redraw(p.screen()).as_bytes());
        let mut want: Vec<String> = (1..=12).map(|i| format!("linha {i}")).collect();
        want.push("❯".into());
        assert_eq!(lines, want);
    }

    #[test]
    fn a_screen_with_no_history_reads_what_it_shows() {
        // Drawn by cursor moves, as Claude Code draws: no line breaks to split on.
        let p = term(
            6,
            40,
            "\x1b[2;3HDo you want to proceed?\x1b[4;3H\x1b[32m❯ 1. Yes\x1b[m",
        );
        assert_eq!(p.screen().scrollback_len(), 0);
        let lines = screen_text(redraw(p.screen()).as_bytes());
        assert_eq!(lines, ["", "  Do you want to proceed?", "", "  ❯ 1. Yes"]);
    }

    #[test]
    fn the_suggestion_in_the_box_is_told_as_not_typed() {
        let rule = "─".repeat(30);
        // As Claude Code draws it (recorded on 18/11/2026): faint, the spaces cursor moves.
        let suggestion = "\x1b[m❯\u{a0}\x1b[2mbash\x1b[C/tmp/x.sh\x1b[m";
        let want = format!("❯ [{SUGGESTED}: bash /tmp/x.sh]");
        // Drawn by cursor moves, with no history.
        let p = term(
            8,
            40,
            &format!("\x1b[2;1H{rule}\x1b[3;1H{suggestion}\x1b[4;1H{rule}\x1b[5;3Hrodapé"),
        );
        assert_eq!(p.screen().scrollback_len(), 0);
        let lines = screen_text(redraw(p.screen()).as_bytes());
        assert_eq!(lines[2], want, "{lines:?}");
        assert_eq!(lines.last().unwrap(), "  rodapé");
        // With history: the lines come from the text, the faint from the screen.
        let mut text: String = (1..=12).map(|i| format!("linha {i}\r\n")).collect();
        text.push_str(&format!("{rule}\r\n{suggestion}\r\n{rule}\r\n  rodapé"));
        let p = term(6, 40, &text);
        assert!(p.screen().scrollback_len() > 0, "the test needs history");
        let lines = screen_text(redraw(p.screen()).as_bytes());
        assert!(lines.contains(&want), "{lines:?}");
        assert!(
            !lines.iter().any(|l| l.contains("❯\u{a0}bash")),
            "{lines:?}"
        );
    }

    #[test]
    fn what_he_typed_in_the_box_stays_as_it_is() {
        let rule = "─".repeat(30);
        let p = term(
            6,
            40,
            &format!("\x1b[1;1H{rule}\x1b[2;1H\x1b[m❯\u{a0}rascunho dele\x1b[3;1H{rule}"),
        );
        let lines = screen_text(redraw(p.screen()).as_bytes());
        assert_eq!(lines[1], "❯\u{a0}rascunho dele");
    }

    #[test]
    fn an_empty_screen_has_no_lines() {
        let p = term(6, 40, "");
        assert!(screen_text(redraw(p.screen()).as_bytes()).is_empty());
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        let lines: Vec<String> = (1..=5).map(|i| i.to_string()).collect();
        assert_eq!(tail(lines.clone(), 2), ["4", "5"]);
        assert_eq!(tail(lines, 9).len(), 5);
    }
}
