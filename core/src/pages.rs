//! The old pages a session's terminal shows above its 200 lines (`history.rs`) when he scrolls
//! up, like a chat (his words of 26/11: "só carrega mensagens antigas quando voce rola para cima,
//! e faz paginacao"). The source is argosd's own file per conversation, his choice of 27/11 at the
//! sample's question: every turn argosd accepts adds his prompt and the answer, one JSON line
//! each. These are the rules of that file and of a page, with no IO; argosd keeps the file.

use serde::{Deserialize, Serialize};

/// The folder inside `ARGOS_HOME` that holds one file per conversation.
pub const DIR: &str = "pages";
/// The entries of one page: his prompt and the answer, four turns.
pub const PAGE_TURNS: usize = 8;
/// The text one page carries at most; a single entry larger than this is a page by itself.
pub const PAGE_BYTES: usize = 64 * 1024;
/// One entry's text at most, the same ceiling as the answers argosd keeps in memory.
pub const ENTRY_MAX: usize = 32 * 1024;
/// One conversation's file at most; past it, the oldest entries leave first.
pub const FILE_MAX: u64 = 4 * 1024 * 1024;
/// What a cut leaves of a file past [`FILE_MAX`]: a mebibyte below it, so the turns after a cut
/// append and the next rewrite waits for a mebibyte more, and not every turn rewrites the whole
/// file while holding the pages' turn (review of #186).
pub const FILE_KEEP: u64 = 3 * 1024 * 1024;

/// Who said an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    /// His prompt.
    Him,
    /// The session's answer.
    Answer,
    /// A message the session wrote before a tool, in the same turn (`turn_part`): the parity
    /// report reads it, and no page shows it.
    Part,
}

/// One line of a conversation's file. `n` grows by one per entry and is the page cursor, so it
/// stays the same when the oldest entries leave the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub n: u64,
    /// Unix seconds.
    pub at: i64,
    pub who: Who,
    pub text: String,
    /// The text was longer than its ceiling and the rest was dropped: the book's
    /// [`crate::asks::PROMPT_KEPT`] characters for his message, the book's mark, and [`ENTRY_MAX`]
    /// bytes for what the session wrote. Written only when set, so a line from before it reads
    /// as not cut.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// An entry from what was said: control characters out (a line break and a tab stay), his
/// message cut at the book's [`crate::asks::PROMPT_KEPT`] characters (one rule for his words, the
/// book's), and every text at [`ENTRY_MAX`] bytes on a character, marked `cut` when either cut
/// something. A text with nothing to read is no entry.
pub fn entry(n: u64, at: i64, who: Who, text: &str) -> Option<Entry> {
    let clean: String = text.chars().filter(|c| allowed(*c)).collect();
    if clean.trim().is_empty() {
        return None;
    }
    let kept = match who {
        Who::Him => crate::asks::first_chars(&clean, crate::asks::PROMPT_KEPT),
        Who::Answer | Who::Part => clean.as_str(),
    };
    let mut end = kept.len().min(ENTRY_MAX);
    while !kept.is_char_boundary(end) {
        end -= 1;
    }
    Some(Entry {
        n,
        at,
        who,
        text: kept[..end].to_string(),
        cut: end < clean.len(),
    })
}

fn allowed(c: char) -> bool {
    !c.is_control() || c == '\n' || c == '\t'
}

/// The entry as one line of the file, its line break included.
pub fn to_line(e: &Entry) -> String {
    let mut line = serde_json::to_string(e).expect("an entry always serializes");
    line.push('\n');
    line
}

/// A line of the file back to its entry. A field more or less, another speaker, a control
/// character, an empty or a too long text: not an entry.
pub fn read(line: &str) -> Option<Entry> {
    let e: Entry = serde_json::from_str(line.trim_end_matches('\n')).ok()?;
    let fine =
        e.text.len() <= ENTRY_MAX && !e.text.trim().is_empty() && e.text.chars().all(allowed);
    fine.then_some(e)
}

/// The file of a conversation, by its id: a Claude Code session id (a lowercase UUID) and
/// nothing else, so no name reaches outside [`DIR`].
pub fn file_name(conversation: &str) -> Option<String> {
    let parts: Vec<&str> = conversation.split('-').collect();
    let shape = [8, 4, 4, 4, 12];
    let fine = parts.len() == shape.len()
        && parts.iter().zip(shape).all(|(p, len)| {
            p.len() == len
                && p.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        });
    fine.then(|| format!("{conversation}.jsonl"))
}

/// One page, oldest first, and the cursor of the page before it (`None` at the conversation's
/// start).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub entries: Vec<Entry>,
    pub older: Option<u64>,
}

/// The page that ends just before `before` (the newest page without it): up to [`PAGE_TURNS`]
/// entries and [`PAGE_BYTES`] of text, always at least one entry when there is one. `all` is the
/// file in order, oldest first. A part of a turn ([`Who::Part`]) is on no page.
pub fn page(all: &[Entry], before: Option<u64>) -> Page {
    let shown: Vec<Entry> = all.iter().filter(|e| e.who != Who::Part).cloned().collect();
    let all = &shown[..];
    let end = before.map_or(all.len(), |b| all.partition_point(|e| e.n < b));
    let mut start = end;
    let mut bytes = 0;
    while start > 0 && end - start < PAGE_TURNS {
        let len = all[start - 1].text.len();
        if start < end && bytes + len > PAGE_BYTES {
            break;
        }
        bytes += len;
        start -= 1;
    }
    Page {
        entries: all[start..end].to_vec(),
        older: (start > 0).then(|| all[start].n),
    }
}

/// The first entry that stays when the file is cut to [`FILE_KEEP`]: as many of the newest as fit.
pub fn keep_from(all: &[Entry]) -> usize {
    let mut bytes = 0u64;
    for (i, e) in all.iter().enumerate().rev() {
        bytes += to_line(e).len() as u64;
        if bytes > FILE_KEEP {
            return i + 1;
        }
    }
    0
}
