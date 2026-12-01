//! How many lines of history a terminal keeps above its screen, in argosd and in the window's
//! xterm. His words of 26/11, ~14:1x: "nao preciso dessas mensagem AQUI NO MEU TERMINAL, nao tem
//! sentido". Measured that day: argosd held 266 MB for 42 open sessions, almost all of it the
//! 2,000 lines each (a vt100 cell is 32 bytes; 2,000 × 169 columns × 32 = 10.8 MB a session).
//! Claude Code keeps the conversation itself; the terminal only keeps what scrolled by. A session
//! keeps about four screens; the column shell keeps the longer history, since what scrolls by
//! there is command output, not messages.

/// Lines a Claude Code session keeps above its screen.
pub const SESSION_LINES: usize = 200;

/// Lines the column shell keeps above its screen.
pub const SHELL_LINES: usize = 2000;

/// The lines kept above the screen: `shell` for the column shell, otherwise a session.
pub fn kept_lines(shell: bool) -> usize {
    if shell { SHELL_LINES } else { SESSION_LINES }
}
