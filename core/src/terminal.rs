//! `terminal`: what a card's button may place at the prompt of a row's column terminal, the bytes
//! that place it, and when the shell is at its prompt. The text goes as a bracketed paste and
//! never with a line break: it waits at the prompt, and only his Enter runs it.

/// Characters a placed command may have, counted as characters, not bytes.
pub const PLACE_MAX: usize = 2000;

pub const EMPTY: &str = "Não há comando para levar.";
pub const TOO_LONG: &str = "O comando passa de 2000 caracteres.";
pub const MANY_LINES: &str = "Comando de várias linhas não vai ao terminal; use o copiar.";
pub const UNSEEN: &str = "O comando tem um caractere que não se vê; use o copiar.";
/// The shell is not at its prompt: a command of his runs, or the shell is not reading a line.
pub const BUSY: &str = "O terminal está ocupado.";
/// The shell has not reached its first prompt yet.
pub const STARTING: &str = "O terminal ainda está abrindo.";
/// A client of the socket that is not the window asked for a column terminal.
pub const NOT_THE_WINDOW: &str = "Só a janela do Argos fala com o terminal da coluna.";
/// Ending the session, or letting its row go, would kill the command its shell runs.
pub const RUNNING: &str = "O terminal desta sessão está rodando um comando.";

/// The characters he cannot see, or that a terminal acts on, as inclusive ranges, sorted, with
/// the runs that touch merged, written here because `core` has no Unicode tables: the controls
/// (Cc), the whole Cf category of Unicode 16, the line and paragraph separators, every space but
/// U+0020 (Zs), private use, the code points Unicode says not to draw
/// (`Default_Ignorable_Code_Point`), and the braille blank.
const HIDDEN: &[(char, char)] = &[
    // The C0 controls, tab and Esc among them.
    ('\u{0}', '\u{1f}'),
    // DEL, the C1 controls (the 8-bit CSI among them) and the no-break space.
    ('\u{7f}', '\u{a0}'),
    // Soft hyphen.
    ('\u{ad}', '\u{ad}'),
    // Combining grapheme joiner.
    ('\u{34f}', '\u{34f}'),
    // Arabic number signs.
    ('\u{600}', '\u{605}'),
    // Arabic letter mark.
    ('\u{61c}', '\u{61c}'),
    // Arabic end of ayah.
    ('\u{6dd}', '\u{6dd}'),
    // Syriac abbreviation mark.
    ('\u{70f}', '\u{70f}'),
    // Arabic pound and piastre marks above.
    ('\u{890}', '\u{891}'),
    // Arabic disputed end of ayah.
    ('\u{8e2}', '\u{8e2}'),
    // Hangul choseong and jungseong fillers.
    ('\u{115f}', '\u{1160}'),
    // Ogham space mark.
    ('\u{1680}', '\u{1680}'),
    // Khmer inherent vowels.
    ('\u{17b4}', '\u{17b5}'),
    // Mongolian free variation selectors and vowel separator.
    ('\u{180b}', '\u{180f}'),
    // The spaces from en quad to hair space, the zero widths and the direction marks.
    ('\u{2000}', '\u{200f}'),
    // Line and paragraph separators, embeddings and overrides, narrow no-break space.
    ('\u{2028}', '\u{202f}'),
    // Medium mathematical space, word joiner, invisible operators, isolates and the deprecated
    // format characters.
    ('\u{205f}', '\u{206f}'),
    // Braille blank.
    ('\u{2800}', '\u{2800}'),
    // Ideographic space.
    ('\u{3000}', '\u{3000}'),
    // Hangul filler.
    ('\u{3164}', '\u{3164}'),
    // Private use, which shows whatever a font put there.
    ('\u{e000}', '\u{f8ff}'),
    // Variation selectors.
    ('\u{fe00}', '\u{fe0f}'),
    // Zero width no-break space (BOM).
    ('\u{feff}', '\u{feff}'),
    // Halfwidth Hangul filler.
    ('\u{ffa0}', '\u{ffa0}'),
    // Reserved as ignorable, and the interlinear annotation marks.
    ('\u{fff0}', '\u{fffb}'),
    // Kaithi number sign and number sign above.
    ('\u{110bd}', '\u{110bd}'),
    ('\u{110cd}', '\u{110cd}'),
    // Egyptian hieroglyph format controls.
    ('\u{13430}', '\u{1343f}'),
    // Shorthand format controls.
    ('\u{1bca0}', '\u{1bca3}'),
    // Musical symbol format controls.
    ('\u{1d173}', '\u{1d17a}'),
    // Tags, the variation selectors supplement, and the rest of the block reserved as ignorable.
    ('\u{e0000}', '\u{e0fff}'),
    // Supplementary private use areas A and B.
    ('\u{f0000}', '\u{ffffd}'),
    ('\u{100000}', '\u{10fffd}'),
];

/// The marks of a bracketed paste: what comes between them the shell puts in the line it reads,
/// as text, never as keys.
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";

fn unseen(c: char) -> bool {
    HIDDEN.iter().any(|&(lo, hi)| (lo..=hi).contains(&c))
}

/// The text to place for `raw`, the command a card shows, or why not. One `!` in front goes (the
/// mark of a shell line for Claude Code), with the spaces right after it, and so do the line
/// breaks at the end. Nothing else is trimmed or rewritten: the text placed is what he saw.
/// Refused in this order: nothing left but spaces, more than `PLACE_MAX` characters, a line break
/// inside, a character he cannot see.
pub fn text(raw: &str) -> Result<String, &'static str> {
    let line = match raw.strip_prefix('!') {
        Some(rest) => rest.trim_start_matches(' '),
        None => raw,
    };
    let line = line.trim_end_matches(['\n', '\r']);
    if line.chars().all(|c| c == ' ') {
        Err(EMPTY)
    } else if line.chars().count() > PLACE_MAX {
        Err(TOO_LONG)
    } else if line.contains(['\n', '\r']) {
        Err(MANY_LINES)
    } else if line.chars().any(unseen) {
        Err(UNSEEN)
    } else {
        Ok(line.to_string())
    }
}

/// The bytes that place `raw` at the prompt, or why not: the text `text` accepts, between the paste
/// marks, and nothing else. It is the one way to the bytes, so no text reaches the shell unchecked.
pub fn paste(raw: &str) -> Result<Vec<u8>, &'static str> {
    text(raw).map(|line| bytes(&line))
}

/// The text between the paste marks and nothing else. No carriage return and no line feed: the
/// line waits for his Enter.
fn bytes(text: &str) -> Vec<u8> {
    [PASTE_START, text.as_bytes(), PASTE_END].concat()
}

/// Whether the shell is at its prompt, where a paste lands as text in the line it reads: the shell
/// holds the terminal's foreground, so no command of his runs, and bracketed paste is on, which
/// zsh turns on only while it reads a line.
pub fn at_prompt(foreground_is_shell: bool, bracketed: bool) -> bool {
    foreground_is_shell && bracketed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `text` gives for a command that is placed as it is.
    fn placed(line: &str) -> Result<String, &'static str> {
        Ok(line.to_string())
    }

    /// `c` inside an invented command.
    fn inside(c: char) -> String {
        format!("make{c}install")
    }

    /// Each of `chars`, inside a command, is refused as a character he cannot see.
    fn refuses_each(chars: &[char]) {
        for &c in chars {
            assert_eq!(text(&inside(c)), Err(UNSEEN), "{c:?}");
        }
    }

    /// Each of `chars`, inside a command, is placed as it is.
    fn passes_each(chars: &[char]) {
        for &c in chars {
            assert_eq!(text(&inside(c)), placed(&inside(c)), "{c:?}");
        }
    }

    #[test]
    fn strips_the_bang_and_the_last_newline() {
        assert_eq!(text("! make install\n"), placed("make install"));
        assert_eq!(text("!make install"), placed("make install"));
        assert_eq!(text("!   make install\r\n\n"), placed("make install"));
        // One bang only, and nothing else is trimmed: the text placed is the text he saw.
        assert_eq!(text("!! make install"), placed("! make install"));
        assert_eq!(text("  make install  "), placed("  make install  "));
        assert_eq!(text("  make"), placed("  make"));
    }

    #[test]
    fn refuses_empty() {
        for raw in ["", "!", "! ", "!  \n", "\n", "\r\n"] {
            assert_eq!(text(raw), Err(EMPTY), "{raw:?}");
        }
        // Only spaces is nothing to place either.
        for raw in [" ", "   ", "  \r\n"] {
            assert_eq!(text(raw), Err(EMPTY), "{raw:?}");
        }
    }

    #[test]
    fn the_ceiling_is_named_in_its_phrase() {
        assert!(TOO_LONG.contains(&format!(" {PLACE_MAX} ")));
    }

    #[test]
    fn the_ceiling_counts_characters() {
        let ceiling = "é".repeat(PLACE_MAX);
        assert_eq!(text(&ceiling), placed(&ceiling));
        assert_eq!(text(&format!("{ceiling}é")), Err(TOO_LONG));
        // An accented letter and an emoji: 2000 characters are 6000 bytes and 3000 UTF-16 units,
        // and they still fit.
        let mixed = "é\u{1f600}".repeat(PLACE_MAX / 2);
        assert_eq!(mixed.len(), 6000);
        assert_eq!(mixed.encode_utf16().count(), 3000);
        assert_eq!(text(&mixed), placed(&mixed));
        assert_eq!(text(&format!("{mixed}é")), Err(TOO_LONG));
        // The bang and the last line breaks go before the count, and the ceiling is named before
        // a line break inside.
        assert_eq!(text(&format!("! {ceiling}\n")), placed(&ceiling));
        assert_eq!(text(&format!("{ceiling}\nx")), Err(TOO_LONG));
    }

    #[test]
    fn refuses_a_newline_inside() {
        for raw in [
            "make\ninstall",
            "make\rinstall",
            "make\r\ninstall\n",
            "\nmake install",
        ] {
            assert_eq!(text(raw), Err(MANY_LINES), "{raw:?}");
        }
        // A line break is named before a character he cannot see.
        assert_eq!(text("make\n\tinstall"), Err(MANY_LINES));
    }

    #[test]
    fn refuses_the_end_of_a_bracketed_paste() {
        // The end mark inside would close the paste early, and the shell would read the rest as
        // keys he never pressed.
        assert_eq!(text("a\x1b[201~b"), Err(UNSEEN));
    }

    #[test]
    fn refuses_c1() {
        // The 8-bit CSI: a terminal that reads C1 takes it as Esc and `[`, the start of a key.
        assert_eq!(text("\u{9b}"), Err(UNSEEN));
        refuses_each(&['\u{7f}', '\u{80}', '\u{85}', '\u{9f}']);
    }

    #[test]
    fn refuses_a_direction_mark() {
        // A right-to-left override turns what follows around on the screen: what he reads is not
        // what would run.
        assert_eq!(text("\u{202e}"), Err(UNSEEN));
        refuses_each(&['\u{61c}', '\u{200e}', '\u{200f}']);
        refuses_each(&['\u{202a}', '\u{2066}', '\u{2069}']);
    }

    #[test]
    fn refuses_a_tab() {
        // A tab reads as spaces.
        assert_eq!(text("make\tinstall"), Err(UNSEEN));
        // Only spaces go after the bang.
        assert_eq!(text("!\tmake install"), Err(UNSEEN));
    }

    #[test]
    fn refuses_a_no_break_space() {
        // It reads as a space, and the shell does not split a word on it.
        assert_eq!(text("make\u{a0}install"), Err(UNSEEN));
        // Nor any other space but U+0020.
        refuses_each(&['\u{1680}', '\u{2000}', '\u{2007}', '\u{200a}']);
        refuses_each(&['\u{202f}', '\u{205f}', '\u{3000}']);
    }

    #[test]
    fn refuses_the_other_unseen_characters() {
        // The other controls.
        refuses_each(&['\u{0}', '\u{7}', '\u{1b}', '\u{1f}']);
        // The line and paragraph separators.
        refuses_each(&['\u{2028}', '\u{2029}']);
        // Private use, which shows whatever a font put there.
        refuses_each(&['\u{e000}', '\u{f8ff}', '\u{f0000}', '\u{ffffd}']);
        refuses_each(&['\u{100000}', '\u{10fffd}']);
    }

    #[test]
    fn refuses_every_format_character() {
        // The whole Cf category of Unicode 16, each run at both ends.
        refuses_each(&['\u{ad}', '\u{600}', '\u{605}', '\u{61c}']);
        refuses_each(&['\u{6dd}', '\u{70f}', '\u{890}', '\u{891}']);
        refuses_each(&['\u{8e2}', '\u{180e}', '\u{200b}', '\u{200f}']);
        refuses_each(&['\u{202a}', '\u{202e}', '\u{2060}', '\u{2064}']);
        refuses_each(&['\u{2066}', '\u{206f}', '\u{feff}', '\u{fff9}']);
        refuses_each(&['\u{fffb}', '\u{110bd}', '\u{110cd}', '\u{13430}']);
        refuses_each(&['\u{1343f}', '\u{1bca0}', '\u{1bca3}', '\u{1d173}']);
        refuses_each(&['\u{1d17a}', '\u{e0001}', '\u{e0020}', '\u{e007f}']);
    }

    #[test]
    fn refuses_what_unicode_says_not_to_draw() {
        // Default_Ignorable_Code_Point beyond Cf, each run at both ends: the combining grapheme
        // joiner, the Hangul fillers, the Khmer inherent vowels, the Mongolian selectors, U+2065,
        // the variation selectors, U+FFF0–FFF8 and the whole U+E0000–E0FFF block.
        refuses_each(&['\u{34f}', '\u{115f}', '\u{1160}', '\u{17b4}']);
        refuses_each(&['\u{17b5}', '\u{180b}', '\u{180f}', '\u{2065}']);
        refuses_each(&['\u{3164}', '\u{fe00}', '\u{fe0f}', '\u{ffa0}']);
        refuses_each(&['\u{fff0}', '\u{fff8}', '\u{e0000}', '\u{e0100}']);
        refuses_each(&['\u{e01ef}', '\u{e0fff}']);
    }

    #[test]
    fn refuses_the_braille_blank() {
        // It draws as a space and is no space: a word would hide behind it.
        assert_eq!(text("make\u{2800}install"), Err(UNSEEN));
    }

    #[test]
    fn the_neighbours_outside_are_seen() {
        // Just outside each run, where the code point is an assigned, visible character.
        passes_each(&['~', '\u{a1}', '\u{ac}', '\u{ae}']);
        passes_each(&['\u{606}', '\u{61b}', '\u{61d}', '\u{6de}']);
        passes_each(&['\u{710}', '\u{115e}', '\u{1161}', '\u{167f}']);
        passes_each(&['\u{1681}', '\u{17b3}', '\u{180a}', '\u{1810}']);
        passes_each(&['\u{2010}', '\u{2027}', '\u{2030}', '\u{205e}']);
        passes_each(&['\u{2070}', '\u{27ff}', '\u{2801}', '\u{3001}']);
        passes_each(&['\u{3163}', '\u{3165}', '\u{f900}', '\u{fdff}']);
        passes_each(&['\u{fe10}', '\u{ff9f}', '\u{ffa1}', '\u{fffc}']);
        passes_each(&['\u{110bc}', '\u{110be}', '\u{1342f}', '\u{1bc9f}']);
    }

    #[test]
    fn an_emoji_with_a_variation_selector_is_refused() {
        // The cost of refusing the variation selectors, taken on purpose: the U+FE0F that asks for
        // a heart's emoji picture is a character nobody sees. The heart alone passes.
        assert_eq!(text("echo \u{2764}\u{fe0f}"), Err(UNSEEN));
        assert_eq!(text("echo \u{2764}"), placed("echo \u{2764}"));
    }

    #[test]
    fn a_look_alike_letter_passes() {
        // A Cyrillic `е` in place of the Latin `e`: the rule does not judge look-alikes. He sees a
        // letter, and that letter is what the shell gets.
        assert_eq!(text("make t\u{435}st"), placed("make t\u{435}st"));
    }

    #[test]
    fn a_paste_never_holds_a_return() {
        // A line break inside is refused, and no byte goes.
        for raw in ["make\rinstall", "make\ninstall", "a\r\nb"] {
            assert_eq!(paste(raw), Err(MANY_LINES), "{raw:?}");
        }
        // A text that passes goes between the marks, and its last line breaks never go.
        let sent = paste("! make install\r\n").unwrap();
        assert_eq!(sent, b"\x1b[200~make install\x1b[201~");
        assert!(!sent.contains(&b'\r'));
        assert!(!sent.contains(&b'\n'));
        // The marks and the text's UTF-8, nothing more.
        let held = paste("é\u{1f600}").unwrap();
        assert_eq!(held, "\x1b[200~é\u{1f600}\x1b[201~".as_bytes());
    }

    #[test]
    fn a_paste_refuses_what_text_refuses() {
        let long = "é".repeat(PLACE_MAX + 1);
        for (raw, refusal) in [
            ("! \n", EMPTY),
            ("   ", EMPTY),
            (long.as_str(), TOO_LONG),
            ("make\ninstall", MANY_LINES),
            ("a\x1b[201~b", UNSEEN),
            ("make\u{a0}install", UNSEEN),
        ] {
            assert_eq!(text(raw), Err(refusal), "{raw:?}");
            assert_eq!(paste(raw), Err(refusal), "{raw:?}");
        }
    }

    #[test]
    fn at_prompt_needs_both() {
        assert!(at_prompt(true, true));
        // A command of his holds the terminal (a `vim` turns bracketed paste on too): the paste
        // would go to it.
        assert!(!at_prompt(false, true));
        // The shell is not reading a line, so it would not take the paste as text.
        assert!(!at_prompt(true, false));
        assert!(!at_prompt(false, false));
    }
}
