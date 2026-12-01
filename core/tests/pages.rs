//! The old pages a session's terminal shows above its 200 lines when he scrolls up (his words of
//! 26/11: "só carrega mensagens antigas quando voce rola para cima, e faz paginacao"). The source
//! is argosd's own file per conversation, his choice of 27/11: every entry is his prompt or an
//! answer, one JSON line each. The texts here are invented.

use argos_core::asks::PROMPT_KEPT;
use argos_core::pages::{
    ENTRY_MAX, Entry, FILE_KEEP, FILE_MAX, PAGE_BYTES, PAGE_TURNS, Who, entry, file_name,
    keep_from, page, read, to_line,
};

fn log(count: u64) -> Vec<Entry> {
    (1..=count)
        .map(|n| {
            let who = if n % 2 == 1 { Who::Him } else { Who::Answer };
            entry(n, 1_795_000_000 + n as i64, who, &format!("turno {n}")).unwrap()
        })
        .collect()
}

fn numbers(entries: &[Entry]) -> Vec<u64> {
    entries.iter().map(|e| e.n).collect()
}

#[test]
fn the_first_page_is_the_newest_turns_oldest_first() {
    let all = log(20);
    let p = page(&all, None);
    assert_eq!(p.entries.len(), PAGE_TURNS);
    let want: Vec<u64> = (21 - PAGE_TURNS as u64..=20).collect();
    assert_eq!(numbers(&p.entries), want);
    assert_eq!(p.older, Some(want[0]), "the cursor of the next, older page");
}

#[test]
fn the_cursor_gives_the_page_before_it_and_the_start_has_none() {
    let all = log(20);
    let first = page(&all, None);
    let second = page(&all, first.older);
    let top = 21 - PAGE_TURNS as u64;
    assert_eq!(*numbers(&second.entries).last().unwrap(), top - 1);
    let mut cursor = second.older;
    let mut last = second;
    while let Some(c) = cursor {
        last = page(&all, Some(c));
        cursor = last.older;
    }
    assert_eq!(last.entries[0].n, 1, "the conversation's first entry");
    assert_eq!(last.older, None);
}

#[test]
fn a_page_never_shows_a_part_of_a_turn() {
    // A message the session wrote before a tool, in the same turn, is kept as a part: the parity
    // report reads it, and the band he approved shows only his prompts and the answers.
    let all: Vec<Entry> = (1..=20u64)
        .map(|n| {
            let who = match n % 3 {
                0 => Who::Part,
                1 => Who::Him,
                _ => Who::Answer,
            };
            entry(n, 1_795_000_000 + n as i64, who, &format!("turno {n}")).unwrap()
        })
        .collect();
    let first = page(&all, None);
    assert_eq!(first.entries.len(), PAGE_TURNS);
    let mut shown = numbers(&first.entries);
    let mut cursor = first.older;
    while let Some(c) = cursor {
        let p = page(&all, Some(c));
        shown.splice(0..0, numbers(&p.entries));
        cursor = p.older;
    }
    let want: Vec<u64> = (1..=20).filter(|n| n % 3 != 0).collect();
    assert_eq!(shown, want, "every prompt and answer once, no part");
    // Only parts before the cursor: the start of the conversation.
    let parts: Vec<Entry> = (1..=3u64)
        .map(|n| entry(n, 1_795_000_000, Who::Part, "Vou olhar antes.").unwrap())
        .collect();
    let p = page(&parts, None);
    assert_eq!((p.entries.len(), p.older), (0, None));
    // A part reads back from its line.
    let part = entry(3, 1_795_000_003, Who::Part, "Vou olhar antes.").unwrap();
    assert!(to_line(&part).contains(r#""who":"part""#));
    assert_eq!(read(&to_line(&part)), Some(part));
}

#[test]
fn an_empty_log_or_a_cursor_at_the_start_has_no_page() {
    assert!(page(&[], None).entries.is_empty());
    assert_eq!(page(&[], None).older, None);
    let all = log(4);
    let p = page(&all, Some(1));
    assert!(p.entries.is_empty());
    assert_eq!(p.older, None);
}

#[test]
fn a_page_keeps_under_its_bytes_and_always_has_one_entry() {
    let big = "x".repeat(ENTRY_MAX);
    let all: Vec<Entry> = (1..=6)
        .map(|n| entry(n, 0, Who::Answer, &big).unwrap())
        .collect();
    let p = page(&all, None);
    let bytes: usize = p.entries.iter().map(|e| e.text.len()).sum();
    assert!(bytes <= PAGE_BYTES || p.entries.len() == 1, "{bytes}");
    assert!(!p.entries.is_empty());
    assert_eq!(*numbers(&p.entries).last().unwrap(), 6);
    assert_eq!(p.older, Some(p.entries[0].n));
}

#[test]
fn an_entry_is_cut_on_a_character_and_a_blank_one_is_none() {
    let long = "é".repeat(ENTRY_MAX);
    let e = entry(1, 0, Who::Answer, &long).unwrap();
    assert!(e.text.len() <= ENTRY_MAX);
    assert!(e.text.chars().all(|c| c == 'é'));
    assert!(entry(2, 0, Who::Him, "  \n\t ").is_none());
}

#[test]
fn a_line_reads_back_and_anything_else_is_refused() {
    let e = entry(
        7,
        1_795_000_007,
        Who::Answer,
        "Feito.\n\tCom uma linha a mais.",
    )
    .unwrap();
    let line = to_line(&e);
    assert!(line.ends_with('\n'));
    assert_eq!(line.matches('\n').count(), 1, "one line in the file");
    assert_eq!(read(&line), Some(e));

    let good = r#"{"n":1,"at":5,"who":"him","text":"oi"}"#;
    assert!(read(good).is_some());
    for bad in [
        r#"{"n":1,"at":5,"who":"him","text":"oi","extra":1}"#,
        r#"{"n":1,"at":5,"who":"someone","text":"oi"}"#,
        r#"{"n":1,"at":5,"who":"him","text":"oi\u001b[2J"}"#,
        r#"{"n":1,"at":5,"who":"him"}"#,
        "not json",
    ] {
        assert!(read(bad).is_none(), "{bad}");
    }
    let too_long = format!(
        r#"{{"n":1,"at":5,"who":"him","text":"{}"}}"#,
        "x".repeat(ENTRY_MAX + 1)
    );
    assert!(read(&too_long).is_none());
}

#[test]
fn the_file_is_named_by_a_conversation_id_and_nothing_else() {
    assert_eq!(
        file_name("0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d").as_deref(),
        Some("0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d.jsonl")
    );
    for bad in [
        "",
        "../sessions",
        "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d/x",
        "0A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D",
        "0a1b2c3d4e5f4a6b8c7d9e0f1a2b3c4d",
    ] {
        assert!(file_name(bad).is_none(), "{bad}");
    }
}

#[test]
fn past_the_file_ceiling_the_oldest_entries_leave_first() {
    let all = log(10);
    assert_eq!(keep_from(&all), 0, "small: everything stays");
    let line = "y".repeat(ENTRY_MAX - 100);
    let count = FILE_MAX as usize / line.len() + 10;
    let big: Vec<Entry> = (1..=count as u64)
        .map(|n| entry(n, 0, Who::Answer, &line).unwrap())
        .collect();
    let from = keep_from(&big);
    assert!(from > 0);
    let kept: usize = big[from..].iter().map(|e| to_line(e).len()).sum();
    assert!(kept as u64 <= FILE_KEEP, "{kept}");
    let one_more: usize = big[from - 1..].iter().map(|e| to_line(e).len()).sum();
    assert!(one_more as u64 > FILE_KEEP, "it keeps as many as fit");
}

#[test]
fn a_cut_leaves_room_so_the_next_one_waits_for_a_mebibyte_more() {
    // Past the ceiling the file is cut to the low mark, not to the ceiling: each turn after a cut
    // would otherwise rewrite the whole file again (review of #186), holding the pages' turn.
    let line = "y".repeat(ENTRY_MAX - 100);
    let count = FILE_MAX as usize / line.len() + 2;
    let big: Vec<Entry> = (1..=count as u64)
        .map(|n| entry(n, 0, Who::Answer, &line).unwrap())
        .collect();
    let kept: u64 = big[keep_from(&big)..]
        .iter()
        .map(|e| to_line(e).len() as u64)
        .sum();
    assert!(FILE_MAX - kept >= 1024 * 1024, "{kept}");
}

// The edges, one test each (outside review of 27/11: these mutations of `pages.rs` survived).

#[test]
fn two_entries_that_sum_exactly_the_page_bytes_share_a_page() {
    let half = "x".repeat(PAGE_BYTES / 2);
    let all: Vec<Entry> = (1..=3)
        .map(|n| entry(n, 0, Who::Answer, &half).unwrap())
        .collect();
    let p = page(&all, None);
    assert_eq!(numbers(&p.entries), vec![2, 3]);
    assert_eq!(p.older, Some(2));
}

#[test]
fn a_text_past_the_ceiling_is_cut_to_exactly_the_ceiling() {
    let e = entry(1, 0, Who::Answer, &"x".repeat(ENTRY_MAX + 5)).unwrap();
    assert_eq!(e.text.len(), ENTRY_MAX);
    assert!(e.cut, "an answer cut at the ceiling is marked");
}

#[test]
fn a_cut_in_the_middle_of_a_character_steps_back_to_its_start() {
    // "a" then two-byte characters: byte ENTRY_MAX falls inside one of them.
    let text = format!("a{}", "é".repeat(ENTRY_MAX));
    let e = entry(1, 0, Who::Answer, &text).unwrap();
    assert_eq!(e.text.len(), ENTRY_MAX - 1);
    assert!(e.text.starts_with('a'));
}

#[test]
fn control_characters_leave_and_a_line_break_and_a_tab_stay() {
    let e = entry(1, 0, Who::Answer, "a\u{1b}[2Jb\r\nc\td").unwrap();
    assert_eq!(e.text, "a[2Jb\nc\td");
}

#[test]
fn his_message_is_cut_at_the_books_characters_with_the_books_mark() {
    // One rule for his words, the book's: 9,000 characters keep 8,000, marked as cut.
    let long = "é".repeat(PROMPT_KEPT + 1_000);
    let e = entry(1, 0, Who::Him, &long).unwrap();
    assert_eq!(e.text.chars().count(), PROMPT_KEPT);
    assert!(e.cut);
    assert!(to_line(&e).contains(r#""cut":true"#));
    assert_eq!(read(&to_line(&e)), Some(e));
    // Exactly the book's characters: whole, and no mark in the file.
    let whole = entry(2, 0, Who::Him, &"é".repeat(PROMPT_KEPT)).unwrap();
    assert_eq!(whole.text.chars().count(), PROMPT_KEPT);
    assert!(!whole.cut);
    assert!(!to_line(&whole).contains("cut"));
    // The same text from the session is an answer: its ceiling is the bytes, not the book's.
    let answer = entry(3, 0, Who::Answer, &long).unwrap();
    assert_eq!(answer.text.chars().count(), PROMPT_KEPT + 1_000);
    assert!(!answer.cut);
    // A message the session wrote before a tool is the session's too.
    let part = entry(5, 0, Who::Part, &long).unwrap();
    assert_eq!(part.text.chars().count(), PROMPT_KEPT + 1_000);
    assert!(!part.cut);
    // A line of before the mark reads as not cut.
    let before = read(r#"{"n":4,"at":5,"who":"him","text":"oi"}"#).unwrap();
    assert!(!before.cut);
}

#[test]
fn a_text_of_exactly_the_ceiling_reads_back() {
    let e = entry(9, 3, Who::Answer, &"z".repeat(ENTRY_MAX)).unwrap();
    assert_eq!(e.text.len(), ENTRY_MAX);
    assert!(!e.cut);
    assert_eq!(read(&to_line(&e)), Some(e));
}

#[test]
fn lines_that_sum_exactly_the_low_mark_all_stay_in_a_cut() {
    let make = |n: u64, len: usize| entry(n, 0, Who::Answer, &"y".repeat(len)).unwrap();
    let body = ENTRY_MAX / 2;
    let mut all = Vec::new();
    let mut total = 0usize;
    let mut n = 1;
    loop {
        let e = make(n, body);
        let len = to_line(&e).len();
        // leave room for a last entry that closes the sum exactly
        if total + len + 1000 > FILE_KEEP as usize {
            break;
        }
        total += len;
        all.push(e);
        n += 1;
    }
    let overhead = to_line(&make(n, 1)).len() - 1;
    let last = make(n, FILE_KEEP as usize - total - overhead);
    all.push(last);
    let sum: usize = all.iter().map(|e| to_line(e).len()).sum();
    assert_eq!(sum as u64, FILE_KEEP);
    assert_eq!(keep_from(&all), 0);
}

#[test]
fn a_letter_past_f_is_no_conversation_id() {
    assert!(file_name("0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4g").is_none());
}
