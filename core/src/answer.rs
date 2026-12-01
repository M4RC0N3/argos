//! The requests of a finished answer: each "Para você" and "Decisão sua" an agent wrote, read
//! from the markdown of the turn, by the rule duck-os keeps (`backend/app/terminal/render.py`,
//! `_chunks`, `_piece`, `_first_sentence` and `_body`), line by line instead of by a markdown
//! parser: only a quote at the top level holds a request.

use crate::pending::Kind;

/// One request of an answer, in the order the answer has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub kind: Kind,
    /// Counts the requests of the whole answer, from 0.
    pub order: u32,
    /// The first sentence of a task, or a decision's question, without a final period and with no
    /// markdown marks (the terminal shows none).
    pub title: String,
    /// The rest, a decision's recommendation first, without its commands: as the window shows it,
    /// with no markdown marks.
    pub body: String,
    /// What it asks him to run, in order, without repeats.
    pub commands: Vec<String>,
    /// A decision's recommendation as the duck-os card reads it (`recommendation`); none for a
    /// task.
    pub recommendation: Option<String>,
    /// The request it repeats, by the id the block names (`relayed`).
    pub relayed: Option<String>,
}

const LABELS: [(&str, Kind); 2] = [("Para você", Kind::Task), ("Decisão sua", Kind::Decision)];

/// The infos of a fence that holds a command: none, or a shell.
const SHELLS: [&str; 6] = ["", "sh", "bash", "zsh", "shell", "console"];

/// The requests of `text`; none for an answer that cannot hold one. A quote holds requests only
/// when every chunk of it is one; otherwise it is a highlight, as on the page.
pub fn requests(text: &str) -> Vec<Asked> {
    if !LABELS.iter().any(|(label, _)| text.contains(label)) {
        return Vec::new();
    }
    let lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let mut out = Vec::new();
    let mut fence: Option<Fence> = None;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(open) = fence {
            if open.closed_by(line) {
                fence = None;
            }
            i += 1;
            continue;
        }
        if let Some(open) = Fence::opened_by(line) {
            fence = Some(open);
            i += 1;
            continue;
        }
        if quoted(line).is_none() {
            i += 1;
            continue;
        }
        let start = i;
        while i < lines.len() && quoted(lines[i]).is_some() {
            i += 1;
        }
        let order = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let found: Vec<Option<Asked>> = chunks(&lines[start..i])
            .into_iter()
            .zip(order..)
            .map(|(chunk, n)| piece(&chunk, n))
            .collect();
        if !found.is_empty() && found.iter().all(Option::is_some) {
            out.extend(found.into_iter().flatten());
        }
    }
    out
}

/// A code fence: its character and how many open it.
#[derive(Clone, Copy)]
struct Fence {
    mark: char,
    len: usize,
}

impl Fence {
    fn opened_by(line: &str) -> Option<Fence> {
        let rest = indented(line)?;
        let mark = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
        let len = rest.chars().take_while(|c| *c == mark).count();
        (len >= 3).then_some(Fence { mark, len })
    }

    fn closed_by(self, line: &str) -> bool {
        indented(line).is_some_and(|rest| {
            let len = rest.chars().take_while(|c| *c == self.mark).count();
            len >= self.len && rest[len * self.mark.len_utf8()..].trim().is_empty()
        })
    }

    /// The info after the marks of an opening line.
    fn info(self, line: &str) -> &str {
        indented(line).map_or("", |rest| {
            rest[self.len * self.mark.len_utf8()..]
                .trim_start_matches(self.mark)
                .trim()
        })
    }
}

/// The line without up to 3 spaces before it, or `None` with 4 or more (code, not a block).
fn indented(line: &str) -> Option<&str> {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    (spaces <= 3).then(|| &line[spaces..])
}

/// What a quote's line says inside the quote, or `None` for a line out of a quote.
fn quoted(line: &str) -> Option<&str> {
    let rest = indented(line)?.strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

/// A label line: its kind and what follows it on the line.
fn label(inner: &str) -> Option<(Kind, &str)> {
    let rest = inner.trim().strip_prefix("**")?;
    LABELS.iter().find_map(|(name, kind)| {
        let after = rest.strip_prefix(name)?;
        let head = after
            .strip_prefix(":**")
            .or_else(|| after.strip_prefix("**:"))?;
        Some((*kind, head.trim_start_matches([' ', '\t'])))
    })
}

/// A quote's inner lines cut at each label outside a fence: one request per chunk. Empty when the
/// quote does not open with a label.
fn chunks<'a>(raw: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut chunks: Vec<Vec<&str>> = Vec::new();
    let mut fence: Option<Fence> = None;
    for line in raw {
        let inner = quoted(line).unwrap_or(line);
        match fence {
            Some(open) if open.closed_by(inner) => fence = None,
            Some(_) => {}
            None => fence = Fence::opened_by(inner),
        }
        if fence.is_none() && label(inner).is_some() {
            chunks.push(vec![inner]);
        } else if let Some(last) = chunks.last_mut() {
            last.push(inner);
        } else if !inner.trim().is_empty() {
            return Vec::new();
        }
    }
    for chunk in &mut chunks {
        while chunk.last().is_some_and(|l| l.trim().is_empty()) {
            chunk.pop();
        }
    }
    chunks
}

/// A line that starts a block: a list item or a fence.
pub(crate) fn starts_block(line: &str) -> bool {
    let Some(rest) = indented(line) else {
        return false;
    };
    if Fence::opened_by(line).is_some() {
        return true;
    }
    if let Some(after) = rest.strip_prefix(['-', '*', '+']) {
        return after.starts_with([' ', '\t']);
    }
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    (1..=9).contains(&digits)
        && rest[digits..].starts_with(['.', ')'])
        && rest[digits + 1..].starts_with([' ', '\t'])
}

/// Up to the first `.` or `?` that ends a sentence, never one inside inline code; the rest after.
fn first_sentence(line: &str) -> (&str, &str) {
    let mut in_code = false;
    for (i, ch) in line.char_indices() {
        if ch == '`' {
            in_code = !in_code;
        } else if !in_code && (ch == '.' || ch == '?') {
            let after = &line[i + 1..];
            if after.is_empty() || after.starts_with(char::is_whitespace) {
                return (&line[..=i], after.trim());
            }
        }
    }
    (line, "")
}

/// The text as the terminal shows it: no code or bold marks.
fn plain(text: &str) -> String {
    text.replace("**", "").replace('`', "")
}

/// A lone inline code on a line: what it holds.
fn lone_code(line: &str) -> Option<&str> {
    let inner = line.trim().strip_prefix('`')?.strip_suffix('`')?;
    (!inner.is_empty() && !inner.contains('`')).then_some(inner)
}

/// The request of a chunk opened by a label, or `None` when it names nothing.
fn piece(chunk: &[&str], order: u32) -> Option<Asked> {
    let (kind, head) = label(chunk.first()?)?;
    let mut head = head.trim().to_string();
    let mut rest: Vec<&str> = chunk[1..].to_vec();
    let named_by_block = head.is_empty() && rest.first().is_some_and(|l| starts_block(l));
    if named_by_block {
        head = first_words(&rest)?;
    } else if head.is_empty() && rest.first().is_some_and(|l| !l.trim().is_empty()) {
        head = rest.remove(0).trim().to_string();
    }
    if head.is_empty() {
        return None;
    }
    let title = match kind {
        Kind::Task => {
            let (title, more) = first_sentence(&head);
            let (title, more) = (title.to_string(), more.to_string());
            if !more.is_empty() && !named_by_block {
                return finish(kind, order, &title, &[&[more.as_str()], &rest[..]].concat()).map(
                    |asked| Asked {
                        relayed: relayed(&chunk.join("\n")),
                        ..asked
                    },
                );
            }
            title
        }
        Kind::Decision => head.clone(),
    };
    let advice = match kind {
        Kind::Decision if !named_by_block => recommendation(&rest),
        _ => None,
    };
    finish(kind, order, &title, &rest).map(|asked| Asked {
        recommendation: advice,
        relayed: relayed(&chunk.join("\n")),
        ..asked
    })
}

/// The most of a recommendation read, in characters: the answer that quotes it fits 4000, and a
/// turn of 256 KiB never makes its reading long.
pub const ADVICE_MAX: usize = 4000;
/// Links in links read past this many levels stay as written: each level is a call.
const LINK_DEPTH: usize = 4;

/// A decision's recommendation, as the duck-os reads it (`_piece` in its `render.py`) and its card
/// shows it (`plain` in `PendingColumn.svelte`): the lines right under the question up to a blank
/// line, a list or a fence, without a last line that says the session goes ahead on it ("Sem
/// resposta em 2 h: sigo a recomendada. Desfaz: …"), as the text of their markdown on one line.
/// None when that leaves nothing he could read.
fn recommendation(rest: &[&str]) -> Option<String> {
    let mut advice: Vec<&str> = rest
        .iter()
        .take_while(|l| !l.trim().is_empty() && !starts_block(l))
        .copied()
        .collect();
    if advice.len() > 1 && advice.last().is_some_and(|l| goes_ahead(l.trim())) {
        advice.pop();
    }
    let cut: String = advice.join("\n").chars().take(ADVICE_MAX).collect();
    let text = inline_text(&cut, 0);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// "Sem resposta em <1 to 99> h: sigo a recomendada. Desfaz: <something>" (`FOLLOWS`).
pub(crate) fn goes_ahead(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("Sem resposta em ") else {
        return false;
    };
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    (1..=2).contains(&digits)
        && !rest.starts_with('0')
        && rest[digits..]
            .strip_prefix(" h: sigo a recomendada. Desfaz: ")
            .is_some_and(|undo| undo.starts_with(|c: char| !c.is_whitespace()))
}

/// The text inline markdown draws, as a page's `textContent` reads it: code as written, a link's
/// words, an image as nothing, emphasis and bold without their marks. A `_` inside a word and a
/// `*` or `_` with a space on both sides are no marks. `depth` counts the links it is inside.
fn inline_text(md: &str, depth: usize) -> String {
    let chars: Vec<char> = md.chars().collect();
    let paired = paired_marks(&chars);
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '&'
            && let Some((decoded, after)) = entity(&chars, i)
        {
            out.push(decoded);
            i = after;
            continue;
        }
        if c == '\\' && chars.get(i + 1).is_some_and(|n| n.is_ascii_punctuation()) {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if c == '`' {
            let run = chars[i..].iter().take_while(|&&x| x == '`').count();
            if let Some(end) = closing_ticks(&chars, i + run, run) {
                let code: String = chars[i + run..end].iter().collect();
                let trimmed = if code.len() > 1 && code.starts_with(' ') && code.ends_with(' ') {
                    &code[1..code.len() - 1]
                } else {
                    code.as_str()
                };
                out.push_str(trimmed);
                i = end + run;
                continue;
            }
            out.extend(std::iter::repeat_n('`', run));
            i += run;
            continue;
        }
        let image = c == '!' && chars.get(i + 1) == Some(&'[');
        if c == '[' || image {
            let open = if image { i + 1 } else { i };
            if let Some((words, after)) = link(&chars, open) {
                if image {
                } else if depth < LINK_DEPTH {
                    out.push_str(&inline_text(&words, depth + 1));
                } else {
                    out.push_str(&words);
                }
                i = after;
                continue;
            }
        }
        if c == '*' || c == '_' {
            let run = chars[i..].iter().take_while(|&&x| x == c).count();
            if !paired.contains(&i) {
                out.extend(std::iter::repeat_n(c, run));
            }
            i += run;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// The starts of the runs of `*` or `_` that pair into emphasis or bold: an opener (no space after
/// it) with the next closer (no space before it) of the same mark and length. A `_` inside a word
/// is never one, and a run with no pair stays as written. Code spans are skipped.
fn paired_marks(chars: &[char]) -> std::collections::HashSet<usize> {
    let mut paired = std::collections::HashSet::new();
    let mut open: Vec<(char, usize, usize)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            i += 2;
            continue;
        }
        if c == '`' {
            let run = chars[i..].iter().take_while(|&&x| x == '`').count();
            i = closing_ticks(chars, i + run, run).map_or(i + run, |end| end + run);
            continue;
        }
        if c != '*' && c != '_' {
            i += 1;
            continue;
        }
        let run = chars[i..].iter().take_while(|&&x| x == c).count();
        let before = i.checked_sub(1).map(|b| chars[b]);
        let after = chars.get(i + run).copied();
        let space = |x: Option<char>| x.is_none_or(char::is_whitespace);
        let word = |x: Option<char>| x.is_some_and(char::is_alphanumeric);
        let inside_word = c == '_' && word(before) && word(after);
        let (opens, closes) = (
            !space(after) && !inside_word,
            !space(before) && !inside_word,
        );
        if closes && let Some(at) = open.iter().rposition(|&(m, n, _)| m == c && n == run) {
            paired.insert(open[at].2);
            paired.insert(i);
            open.truncate(at);
        } else if opens {
            open.push((c, run, i));
        }
        i += run;
    }
    paired
}

/// The character of an entity at `at` (`&amp;`, `&#33;`, `&#x21;` and the few a page writes),
/// and the index after its `;`.
fn entity(chars: &[char], at: usize) -> Option<(char, usize)> {
    let end = chars[at..].iter().take(12).position(|&x| x == ';')? + at;
    let name: String = chars[at + 1..end].iter().collect();
    let decoded = match name.as_str() {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        n => {
            // As markdown-it: 1 to 7 decimal or 1 to 6 hex digits, and a code it would not
            // decode is the replacement character.
            let number = n.strip_prefix('#')?;
            let (digits, radix, most) = match number.strip_prefix(['x', 'X']) {
                Some(hex) => (hex, 16, 6),
                None => (number, 10, 7),
            };
            // An empty number fails to parse below and stays as written.
            if digits.chars().count() > most || !digits.chars().all(|d| d.is_digit(radix)) {
                return None;
            }
            let code = u32::from_str_radix(digits, radix).ok()?;
            char::from_u32(code)
                .filter(|_| valid_code(code))
                .unwrap_or('\u{FFFD}')
        }
    };
    Some((decoded, end + 1))
}

/// A code point an entity may stand for, as markdown-it's `isValidEntityCode` reads it: never a
/// control character (an ESC would reach the recommendation), a surrogate nor a noncharacter.
/// The surrogates and past U+10FFFF are also what `char::from_u32` refuses; they stay here so
/// the rule reads as markdown-it's.
fn valid_code(c: u32) -> bool {
    !(c <= 0x08
        || c == 0x0B
        || (0x0E..=0x1F).contains(&c)
        || (0x7F..=0x9F).contains(&c)
        || (0xD800..=0xDFFF).contains(&c)
        || (0xFDD0..=0xFDEF).contains(&c)
        || c & 0xFFFF == 0xFFFF
        || c & 0xFFFF == 0xFFFE
        || c > 0x10FFFF)
}

/// Where a run of `run` backticks closes a code span opened before `from`.
fn closing_ticks(chars: &[char], from: usize, run: usize) -> Option<usize> {
    let mut j = from;
    while j < chars.len() {
        if chars[j] == '`' {
            let here = chars[j..].iter().take_while(|&&x| x == '`').count();
            if here == run {
                return Some(j);
            }
            j += here;
        } else {
            j += 1;
        }
    }
    None
}

/// `[words](target)` from the `[` at `open`: the words and the index after the `)`.
fn link(chars: &[char], open: usize) -> Option<(String, usize)> {
    let mut depth = 0;
    let mut close = None;
    for (j, &x) in chars.iter().enumerate().skip(open) {
        match x {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(j);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = chars[close + 2..].iter().position(|&x| x == ')')? + close + 2;
    Some((chars[open + 1..close].iter().collect(), end + 1))
}

/// What a list or a fence right under the label says first.
fn first_words(rest: &[&str]) -> Option<String> {
    let first = rest.first()?;
    let words = if let Some(open) = Fence::opened_by(first) {
        rest.get(1)
            .filter(|l| !open.closed_by(l))
            .map_or("", |l| l.trim())
    } else {
        let item = indented(first).unwrap_or(first);
        item.trim_start_matches(|c: char| c.is_ascii_digit() || "-*+.)".contains(c))
            .trim()
    };
    (!words.is_empty()).then(|| words.to_string())
}

/// The duck-os's `RELAYED`, `\s*\(pedido ([0-9a-f]{16})\)`, taken out of a title: the mention of
/// the request a repeat names, which his line never shows.
fn without_relayed(title: &str) -> String {
    const OPEN: &str = "(pedido ";
    let mut out = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(at) = rest.find(OPEN) {
        let after = &rest[at + OPEN.len()..];
        let id = after.get(..16).filter(|id| {
            id.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        });
        if id.is_some() && after[16..].starts_with(')') {
            // The `\s*` before the mention eats every space before it, also one an unmatched
            // "(pedido " left in what is already out.
            out.push_str(&rest[..at]);
            out.truncate(out.trim_end().len());
            rest = &after[17..];
        } else {
            out.push_str(&rest[..at + OPEN.len()]);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// The id a block names as the request it repeats, as the duck-os's `RELAYED.search` over the
/// block: the first "(pedido <16 hex digits>)", in the title or below it.
fn relayed(block: &str) -> Option<String> {
    const OPEN: &str = "(pedido ";
    block.match_indices(OPEN).find_map(|(at, _)| {
        let after = &block[at + OPEN.len()..];
        let id = after.get(..16)?;
        let hex = id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        (hex && after[16..].starts_with(')')).then(|| id.to_string())
    })
}

fn finish(kind: Kind, order: u32, title: &str, rest: &[&str]) -> Option<Asked> {
    let title = plain(title);
    let title = title.trim().strip_suffix('.').unwrap_or(title.trim());
    if title.trim_matches([' ', '.']).is_empty() {
        return None;
    }
    let shown = without_relayed(title);
    let title = if shown.trim().is_empty() {
        title
    } else {
        shown.trim()
    };
    let (body, commands) = body(rest);
    Some(Asked {
        kind,
        order,
        title: title.to_string(),
        body,
        commands,
        recommendation: None,
        relayed: None,
    })
}

/// The rest of a request: its paragraphs, and apart the commands it asks to run (a lone inline
/// code on its lines, or a fence of a shell).
fn body(rest: &[&str]) -> (String, Vec<String>) {
    let mut text: Vec<String> = Vec::new();
    let mut commands: Vec<String> = Vec::new();
    let mut add = |command: String| {
        if !commands.contains(&command) {
            commands.push(command);
        }
    };
    let mut i = 0;
    while i < rest.len() {
        let line = rest[i];
        if let Some(open) = Fence::opened_by(line) {
            let shell = SHELLS.contains(&open.info(line));
            let start = i + 1;
            i = start;
            while i < rest.len() && !open.closed_by(rest[i]) {
                i += 1;
            }
            let content = rest[start..i].join("\n");
            if shell && !content.trim().is_empty() {
                add(content);
            } else {
                text.extend(rest[start..i].iter().map(|l| (*l).to_string()));
            }
            i += 1;
            continue;
        }
        let alone = |n: usize| n >= rest.len() || rest[n].trim().is_empty();
        match lone_code(line) {
            Some(code) if (i == 0 || alone(i - 1)) && alone(i + 1) => add(code.to_string()),
            _ => text.push(plain(line)),
        }
        i += 1;
    }
    let mut body = text.join("\n");
    while body.contains("\n\n\n") {
        body = body.replace("\n\n\n", "\n\n");
    }
    (body.trim().to_string(), commands)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_pairs_only_with_one_it_can_reach() {
        let rec = |text: &str| requests(text).remove(0).recommendation;
        // A `*` outside code never pairs with one inside it.
        assert_eq!(
            rec("> **Decisão sua:** Qual?\n> Recomendo a*b e `c*d`.\n"),
            Some("Recomendo a*b e c*d.".into())
        );
        // An escaped `*` is no mark, so the one ahead of it has no pair.
        assert_eq!(
            rec("> **Decisão sua:** Qual?\n> Recomendo \\*a e b*.\n"),
            Some("Recomendo *a e b*.".into())
        );
        // A `_` inside a word is no mark.
        assert_eq!(
            rec("> **Decisão sua:** Qual?\n> Recomendo foo_bar e baz_qux.\n"),
            Some("Recomendo foo_bar e baz_qux.".into())
        );
    }

    #[test]
    fn an_invalid_entity_code_reads_as_the_replacement_character() {
        // As markdown-it reads a numeric entity: a code it would not decode is U+FFFD, so no
        // ESC nor NUL reaches the recommendation.
        let rec = |line: &str| {
            requests(&format!("> **Decisão sua:** Qual?\n> {line}\n"))
                .remove(0)
                .recommendation
                .unwrap()
        };
        assert_eq!(
            rec("Recomendo &#27;[2J e &#0; e &#x7f; e &#65;."),
            "Recomendo \u{FFFD}[2J e \u{FFFD} e \u{FFFD} e A."
        );
        // The vertical tab, the noncharacters and past U+10FFFF; their neighbours read.
        for invalid in [
            "&#11;",
            "&#xFDD0;",
            "&#xFDEF;",
            "&#xFFFE;",
            "&#xFFFF;",
            "&#x1FFFE;",
            "&#x10FFFF;",
            "&#x110000;",
            "&#xD800;",
        ] {
            assert_eq!(rec(&format!("a {invalid} b")), "a \u{FFFD} b", "{invalid}");
        }
        assert_eq!(
            rec("a &#xFDCF; &#xFDF0; &#xFFFD; b"),
            "a \u{FDCF} \u{FDF0} \u{FFFD} b"
        );
        // Up to 7 decimal or 6 hex digits; more stays as written.
        assert_eq!(rec("a &#0000065; &#x000041; &#X41; b"), "a A A A b");
        assert_eq!(rec("a &#00000065; b"), "a &#00000065; b");
        assert_eq!(rec("a &#x0000041; b"), "a &#x0000041; b");
        assert_eq!(rec("a &#; &#x; &#1a; b"), "a &#; &#x; &#1a; b");
        // A sign is no digit, though Rust's parse would take it.
        assert_eq!(
            rec("a &#+65; &#-65; &#x+41; b"),
            "a &#+65; &#-65; &#x+41; b"
        );
    }

    #[test]
    fn an_unpaired_mark_stays_and_entities_read_as_their_character() {
        let rec = |text: &str| requests(text).remove(0).recommendation;
        // A `*` or `_` with no pair is no mark, as the duck-os card leaves it.
        assert_eq!(
            rec("> **Decisão sua:** Quantas?\n> Recomendo 2*3 vezes.\n"),
            Some("Recomendo 2*3 vezes.".into())
        );
        assert_eq!(
            rec("> **Decisão sua:** Qual?\n> Recomendo _a primeira e *depois* a outra.\n"),
            Some("Recomendo _a primeira e depois a outra.".into())
        );
        // Entities read as their character, but not inside code.
        assert_eq!(
            rec("> **Decisão sua:** Qual?\n> Recomendo A &amp; B &lt;ok&gt; &#33; e `&amp;`.\n"),
            Some("Recomendo A & B <ok> ! e &amp;.".into())
        );
    }

    #[test]
    fn a_recommendation_deep_or_long_is_read_in_bounded_work() {
        // Links nested deeper than any page draws them would recurse once a level: past the
        // depth, the words stay as written, and a turn of 256 KiB never takes the stack.
        let deep = format!(
            "> **Decisão sua:** Qual?\n> {}x{}\n",
            "[".repeat(100_000),
            "](u)".repeat(100_000)
        );
        let rec = requests(&deep).remove(0).recommendation.unwrap();
        assert!(rec.chars().count() <= ADVICE_MAX, "{}", rec.len());
        // A long paragraph is cut before it is read.
        let long = format!("> **Decisão sua:** Qual?\n> {}\n", "a ".repeat(50_000));
        let rec = requests(&long).remove(0).recommendation.unwrap();
        assert!(rec.chars().count() <= ADVICE_MAX);
        // The cut is 4000 characters, by value: a cap raised far past it lets a 256 KiB
        // paragraph back into the reading, which took seconds on an unpaired `[`.
        let solid = format!("> **Decisão sua:** Qual?\n> {}\n", "a".repeat(50_000));
        let rec = requests(&solid).remove(0).recommendation.unwrap();
        assert_eq!(rec.chars().count(), 4000);
        let open = format!("> **Decisão sua:** Qual?\n> {}x\n", "[".repeat(200_000));
        let rec = requests(&open).remove(0).recommendation.unwrap();
        assert_eq!(
            rec,
            "[".repeat(4000),
            "an unpaired bracket stays as written, cut"
        );
        // Six links in links, inside the cut: the first four read, the rest stay as written.
        let six = format!(
            "> **Decisão sua:** Qual?\n> {}x{}\n",
            "[".repeat(6),
            "](u)".repeat(6)
        );
        assert_eq!(
            requests(&six).remove(0).recommendation.as_deref(),
            Some("[x](u)")
        );
        // Within the depth, a link in a link reads as one.
        let two = "> **Decisão sua:** Qual?\n> Veja [a [página](x)](y).\n";
        assert_eq!(
            requests(two).remove(0).recommendation.as_deref(),
            Some("Veja a página.")
        );
    }

    #[test]
    fn a_decision_s_recommendation_is_read_as_the_duck_os_reads_it() {
        let rec = |text: &str| requests(text).remove(0).recommendation;
        // Its lines are one line, as the duck-os card reads its html's text.
        assert_eq!(
            rec("> **Decisão sua:** Trocar?\n> Recomendo depois,\n> porque custa igual.\n"),
            Some("Recomendo depois, porque custa igual.".into())
        );
        // A lone code is the recommendation, and the next paragraph is not.
        assert_eq!(
            rec("> **Decisão sua:** Qual?\n> `make deploy`\n>\n> Outro parágrafo.\n"),
            Some("make deploy".into())
        );
        // A block right under the question: no recommendation.
        assert_eq!(
            rec("> **Decisão sua:** Rodar?\n> ```sh\n> make x\n> ```\n>\n> Outro parágrafo.\n"),
            None
        );
        assert_eq!(rec("> **Decisão sua:** Qual?\n> - um\n> - outro\n"), None);
        // Links, emphasis, bold and code lose their marks; a word with an underscore and a lone
        // asterisk keep theirs.
        assert_eq!(
            rec(
                "> **Decisão sua:** Qual?\n> Recomendo [a página](https://x.test/a), _depois_ e **já**: `um_dois`, snake_case e 2 * 3.\n"
            ),
            Some("Recomendo a página, depois e já: um_dois, snake_case e 2 * 3.".into())
        );
        // The line that it goes ahead on it is no part of it.
        assert_eq!(
            rec(
                "> **Decisão sua:** Trocar?\n> Recomendo depois.\n> Sem resposta em 2 h: sigo a recomendada. Desfaz: `git revert x`\n"
            ),
            Some("Recomendo depois.".into())
        );
        // An image alone leaves nothing he could read.
        assert_eq!(rec("> **Decisão sua:** Qual?\n> ![um](x.png)\n"), None);
        // A task has none.
        assert_eq!(rec("> **Para você:** Rodar.\n> Depois confira.\n"), None);
    }

    fn task(order: u32, title: &str, body: &str, commands: &[&str]) -> Asked {
        Asked {
            kind: Kind::Task,
            order,
            title: title.into(),
            body: body.into(),
            commands: commands.iter().map(|c| (*c).into()).collect(),
            recommendation: None,
            relayed: None,
        }
    }

    #[test]
    fn a_task_with_its_command() {
        let text = "Texto.\n\n> **Para você:** Rodar o roteiro inventado. Depois confira.\n>\n> `make -C ~/lugar/inventado restart`\n";
        assert_eq!(
            requests(text),
            [task(
                0,
                "Rodar o roteiro inventado",
                "Depois confira.",
                &["make -C ~/lugar/inventado restart"],
            )]
        );
    }

    #[test]
    fn a_decision_with_its_recommendation() {
        let text =
            "> **Decisão sua:** Trocar agora ou no fim do mês?\n> Recomendo no fim do mês.\n";
        assert_eq!(
            requests(text),
            [Asked {
                kind: Kind::Decision,
                order: 0,
                title: "Trocar agora ou no fim do mês?".into(),
                body: "Recomendo no fim do mês.".into(),
                commands: vec![],
                recommendation: Some("Recomendo no fim do mês.".into()),
                relayed: None,
            }]
        );
    }

    #[test]
    fn the_label_with_the_colon_outside() {
        let got = requests("> **Para você**: Abrir o painel inventado.\n");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].title, "Abrir o painel inventado");
    }

    #[test]
    fn two_labels_in_one_quote_are_two_requests() {
        let text = "> **Para você:** Rodar o primeiro.\n>\n> **Para você:** Rodar o segundo.\n";
        let got = requests(text);
        assert_eq!(
            got,
            [
                task(0, "Rodar o primeiro", "", &[]),
                task(1, "Rodar o segundo", "", &[])
            ]
        );
    }

    #[test]
    fn orders_count_the_whole_answer() {
        let text = "> **Para você:** Um.\n\nMeio.\n\n> **Decisão sua:** Dois ou três?\n";
        let got = requests(text);
        assert_eq!(got.iter().map(|a| a.order).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn a_label_inside_a_fence_is_no_request() {
        let text = "Exemplo:\n\n```markdown\n> **Para você:** Rodar o roteiro inventado.\n>\n> `make x`\n```\n";
        assert_eq!(requests(text), []);
    }

    #[test]
    fn a_quote_that_opens_with_something_else_holds_none() {
        let text = "> **Atenção:** algo inventado.\n> **Para você:** Rodar x.\n";
        assert_eq!(requests(text), []);
    }

    #[test]
    fn the_head_on_the_next_line() {
        let got = requests("> **Para você:**\n> Rodar o inventado.\n");
        assert_eq!(got, [task(0, "Rodar o inventado", "", &[])]);
    }

    #[test]
    fn a_period_inside_code_does_not_end_the_title() {
        let got = requests("> **Para você:** Rodar `a.b` agora. Depois.\n");
        assert_eq!(got, [task(0, "Rodar a.b agora", "Depois.", &[])]);
    }

    #[test]
    fn a_shell_fence_is_a_command() {
        let text = "> **Para você:** Rodar isto.\n>\n> ```sh\n> make x\n> ```\n";
        let got = requests(text);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].commands, ["make x"]);
    }

    #[test]
    fn a_title_of_periods_is_no_request() {
        assert_eq!(requests("> **Para você:** .\n"), []);
    }

    #[test]
    fn a_block_names_the_request_it_repeats() {
        // As the duck-os's `RELAYED.search(source)`: the first id named, title or body.
        let named = |text: &str| requests(text).remove(0).relayed;
        let id = |s: &str| Some(s.to_string());
        assert_eq!(
            named("> **Para você:** Instalar o relatório (pedido 0123456789abcdef).\n"),
            id("0123456789abcdef")
        );
        assert_eq!(
            named(
                "> **Para você:** Instalar o relatório.\n>\n> De novo o (pedido fedcba9876543210), \
                 não o (pedido 0123456789abcdef).\n"
            ),
            id("fedcba9876543210")
        );
        assert_eq!(
            named("> **Decisão sua:** Juntar o #9? (pedido 00000000000000aa)\n> Recomendo.\n"),
            id("00000000000000aa")
        );
        // A task with more after its first sentence.
        assert_eq!(
            named("> **Para você:** Rodar o roteiro (pedido 0123456789abcdef). Depois confira.\n"),
            id("0123456789abcdef")
        );
        // A mention that is no id first, then one that is.
        assert_eq!(
            named("> **Para você:** Rodar (pedido 12) e (pedido 0123456789abcdef).\n"),
            id("0123456789abcdef")
        );
        // Not an id: capitals, 15 or 17 digits, no closing parenthesis, none named.
        for text in [
            "> **Para você:** Rodar (pedido 0123456789ABCDEF).\n",
            "> **Para você:** Rodar (pedido 0123456789abcde).\n",
            "> **Para você:** Rodar (pedido 0123456789abcdef0).\n",
            "> **Para você:** Rodar (pedido 0123456789abcdef.\n",
            "> **Para você:** Rodar o relatório.\n",
        ] {
            assert_eq!(named(text), None, "{text}");
        }
        // Each request of an answer names its own.
        let two =
            requests("> **Para você:** Um (pedido 0123456789abcdef).\n\n> **Para você:** Dois.\n");
        assert_eq!(two[0].relayed, id("0123456789abcdef"));
        assert_eq!(two[1].relayed, None);
    }

    #[test]
    fn a_relayed_id_never_shows_in_the_title() {
        // As the duck-os: "(pedido <16 hex>)" names the request it repeats, and his line never
        // shows the id; the title of nothing but the mention keeps it.
        let title = |text: &str| requests(text).remove(0).title;
        assert_eq!(
            title("> **Para você:** Instalar o relatório (pedido 0123456789abcdef).\n"),
            "Instalar o relatório"
        );
        assert_eq!(
            title("> **Decisão sua:** Juntar o #9 na ponta `abc`? (pedido 0123456789abcdef)\n"),
            "Juntar o #9 na ponta abc?"
        );
        assert_eq!(
            title("> **Para você:** Rodar  (pedido 0123456789abcdef) agora.\n"),
            "Rodar agora"
        );
        assert_eq!(
            title("> **Para você:** Um (pedido 0123456789abcdef) e (pedido fedcba9876543210).\n"),
            "Um e"
        );
        // A mention first: what follows it, without the space between (review of #214).
        assert_eq!(
            title("> **Para você:** (pedido 0123456789abcdef) Rodar o roteiro.\n"),
            "Rodar o roteiro"
        );
        // The duck-os's `\s*` also eats the space an unmatched "(pedido " left before the id.
        assert_eq!(
            title("> **Para você:** A (pedido (pedido 0123456789abcdef) b.\n"),
            "A (pedido b"
        );
        // Not a request's id: kept as written.
        for kept in [
            "Rodar (pedido 0123456789abcde)",
            "Rodar (pedido 0123456789ABCDEF)",
            "Rodar (pedido 0123456789abcdef0)",
            "Rodar (pedido  0123456789abcdef)",
            "Rodar (pedidos 0123456789abcdef)",
        ] {
            assert_eq!(title(&format!("> **Para você:** {kept}.\n")), kept);
        }
        assert_eq!(
            title("> **Para você:** (pedido 0123456789abcdef).\n"),
            "(pedido 0123456789abcdef)"
        );
    }

    #[test]
    fn an_answer_without_a_label_is_quick() {
        assert_eq!(requests("nada aqui"), []);
        assert_eq!(requests(""), []);
    }

    #[test]
    fn the_vocabulary_examples() {
        let text = "> **Para você:** Reiniciar o hub do MCP.\n>\n> `make -C ~/workspace/infra/mcp-hub restart`\n\n> **Decisão sua:** Trocar agora ou no fim do mês?\n> Recomendo no fim do mês, porque o custo é igual.\n";
        let got = requests(text);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].kind, Kind::Task);
        assert_eq!(got[0].title, "Reiniciar o hub do MCP");
        assert_eq!(
            got[0].commands,
            ["make -C ~/workspace/infra/mcp-hub restart"]
        );
        assert_eq!(got[1].kind, Kind::Decision);
        assert_eq!(got[1].title, "Trocar agora ou no fim do mês?");
        assert_eq!(
            got[1].body,
            "Recomendo no fim do mês, porque o custo é igual."
        );
    }
}
