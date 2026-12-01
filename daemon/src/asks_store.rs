//! The book of his asks on disk (livro de pedidos, slice 1): one file a day, `<home>/asks/
//! <YYYY-MM-DD>.jsonl` (the date is local, `offset` seconds east of UTC), folder `0700` and files
//! `0600`, one JSON object a line, appended and never rewritten. An `ask` line is an entry
//! without its answer, an `answer` line gives one to it. Nothing here logs a text, and an error
//! names only the path.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use argos_core::asks::{AskLine, Book, Entry, Line, Reply};

use crate::platform::{self, PrivateMode};

/// How many local dates the store keeps: today and the 29 before it.
pub const KEEP_DAYS: u32 = 30;

/// The one boundary of the store: a local day is kept when `today - day < KEEP_DAYS`. `prune`
/// and `kept_at` ask here, and argosd loads `KEEP_DAYS` days.
fn kept(today: i64, day: i64) -> bool {
    today - day < i64::from(KEEP_DAYS)
}

/// Whether the instant `at` falls on a local day the store keeps, seen at `now` (`kept`).
pub fn kept_at(at: i64, now: i64, offset: i64) -> bool {
    kept(day_of(now, offset), day_of(at, offset))
}

fn folder(home: &Path) -> PathBuf {
    home.join("asks")
}

/// Days since 1970-01-01 of the local date of `at`.
fn day_of(at: i64, offset: i64) -> i64 {
    (at + offset).div_euclid(86_400)
}

/// `(year, month, day)` of a day number (proleptic Gregorian).
fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The day number of a civil date.
fn days_from(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn file_of(home: &Path, day: i64) -> PathBuf {
    let (y, m, d) = civil(day);
    folder(home).join(format!("{y:04}-{m:02}-{d:02}.jsonl"))
}

/// The day a file name (`YYYY-MM-DD.jsonl`, exactly) stands for.
fn day_in(name: &str) -> Option<i64> {
    let stem = name.strip_suffix(".jsonl")?;
    let b = stem.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !b
        .iter()
        .enumerate()
        .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    {
        return None;
    }
    let (y, m, d) = (
        stem[..4].parse().ok()?,
        stem[5..7].parse().ok()?,
        stem[8..].parse().ok()?,
    );
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days_from(y, m, d))
}

fn named(path: &Path, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {}", path.display(), e.kind()))
}

fn append(home: &Path, day: i64, line: &Line) -> io::Result<()> {
    let dir = folder(home);
    DirBuilder::new()
        .recursive(true)
        .private_mode(0o700)
        .create(&dir)
        .and_then(|()| platform::set_mode(&dir, 0o700))
        .map_err(|e| named(&dir, e))?;
    let path = file_of(home, day);
    let mut text = serde_json::to_string(line).map_err(io::Error::other)?;
    text.push('\n');
    let mut write = || -> io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .private_mode(0o600)
            .open(&path)?;
        platform::set_file_mode(&file, 0o600)?;
        // A crash mid-line leaves no newline: the next line must not be glued onto it.
        let len = file.metadata()?.len();
        if len > 0 {
            let mut last = [0u8; 1];
            platform::read_at(&file, &mut last, len - 1)?;
            if last[0] != b'\n' {
                text.insert(0, '\n');
            }
        }
        file.write_all(text.as_bytes())
    };
    write().map_err(|e| named(&path, e))
}

/// Adds the message `entry` (its answer, if any, is not written: `append_answer` does that) to
/// the file of the local date of its `at`.
pub fn append_ask(home: &Path, entry: &Entry, offset: i64) -> io::Result<()> {
    let line = Line::Ask(AskLine::of(entry));
    append(home, day_of(entry.at, offset), &line)
}

/// Adds the reply to message `id`, to the file of the local date of the reply's own `at`.
pub fn append_answer(home: &Path, id: &str, reply: &Reply, offset: i64) -> io::Result<()> {
    let line = Line::Answer {
        id: id.to_string(),
        text: reply.text.clone(),
        at: reply.at,
        block: reply.block.clone(),
    };
    append(home, day_of(reply.at, offset), &line)
}

/// The book of the last `days` local dates (today included): every ask line of the window
/// first, then every answer line, so an answer whose file is older than its ask's still links.
/// A line that does not parse is skipped (a file may be mid-write), and a missing folder is an
/// empty book.
pub fn load(home: &Path, days: u32, now: i64, offset: i64) -> Book {
    let today = day_of(now, offset);
    let mut book = Book::default();
    let mut answers = Vec::new();
    for day in (today - i64::from(days) + 1)..=today {
        let Ok(text) = fs::read(file_of(home, day)) else {
            continue;
        };
        for raw in text.split(|b| *b == b'\n') {
            match serde_json::from_slice::<Line>(raw) {
                Ok(Line::Ask(ask)) => {
                    book.restore(ask.into_entry());
                }
                Ok(Line::Answer {
                    id,
                    text,
                    at,
                    block,
                }) => answers.push((id, text, at, block)),
                Err(_) => {}
            }
        }
    }
    for (id, text, at, block) in answers {
        book.answer_to(&id, &text, block, at);
    }
    book
}

/// Deletes the day files outside the window (`kept`), and nothing else;
/// how many it removed.
pub fn prune(home: &Path, now: i64, offset: i64) -> io::Result<usize> {
    let dir = folder(home);
    let listing = match fs::read_dir(&dir) {
        Ok(listing) => listing,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(named(&dir, e)),
    };
    let today = day_of(now, offset);
    let mut removed = 0;
    for item in listing {
        let item = item.map_err(|e| named(&dir, e))?;
        let name = item.file_name();
        let Some(day) = name.to_str().and_then(day_in) else {
            continue;
        };
        if !kept(today, day) {
            fs::remove_file(item.path()).map_err(|e| named(&item.path(), e))?;
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::{fs::Permissions, os::unix::fs::PermissionsExt};

    /// 2026-11-26 12:00:00 UTC.
    const NOW: i64 = 1_795_694_400;
    const DAY: i64 = 86_400;

    fn entry(id: &str, at: i64, text: &str) -> Entry {
        Entry {
            id: id.into(),
            key: "k-loja".into(),
            conversation: "c-1".into(),
            text: text.into(),
            cut: false,
            at,
            answer: None,
        }
    }

    fn reply(text: &str, at: i64) -> Reply {
        Reply {
            text: text.into(),
            at,
            block: None,
        }
    }

    #[test]
    fn the_date_arithmetic_agrees_with_the_calendar() {
        assert_eq!(civil(day_of(NOW, 0)), (2026, 11, 26));
        assert_eq!(days_from(2026, 11, 26), day_of(NOW, 0));
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(day_of(NOW + 13 * 3_600, -3 * 3_600)), (2026, 11, 26));
        assert_eq!(civil(day_of(NOW + 13 * 3_600, 0)), (2026, 11, 27));
        assert_eq!(day_in("2026-11-26.jsonl"), Some(day_of(NOW, 0)));
        assert_eq!(day_in("2026-11-26.jsonl.bak"), None);
        assert_eq!(day_in("notes.jsonl"), None);
    }

    #[test]
    fn an_ask_then_an_answer_replays_with_the_reply() {
        let home = tempfile::tempdir().unwrap();
        let e = entry("a1", NOW - 600, "como está a vitrine?");
        append_ask(home.path(), &e, 0).unwrap();
        append_answer(home.path(), "a1", &reply("Pronta.", NOW - 300), 0).unwrap();
        append_ask(home.path(), &entry("a2", NOW - 100, "e o resto?"), 0).unwrap();
        let book = load(home.path(), 7, NOW, 0);
        assert_eq!(book.entries.len(), 2);
        assert_eq!(book.entries[0].text, "como está a vitrine?");
        assert_eq!(book.entries[0].answer, Some(reply("Pronta.", NOW - 300)));
        assert_eq!(book.entries[1].answer, None);
    }

    #[test]
    fn a_replayed_cut_entry_keeps_its_id_and_mark() {
        let home = tempfile::tempdir().unwrap();
        let mut e = entry("deadbeef00000001", NOW - 60, "texto longo cortado");
        e.cut = true;
        append_ask(home.path(), &e, 0).unwrap();
        let book = load(home.path(), 1, NOW, 0);
        assert_eq!(book.entries, vec![e]);
    }

    #[test]
    fn files_older_than_30_days_are_pruned() {
        let home = tempfile::tempdir().unwrap();
        append_ask(home.path(), &entry("old", NOW - 30 * DAY, "velho"), 0).unwrap();
        append_ask(home.path(), &entry("edge", NOW - 29 * DAY, "no limite"), 0).unwrap();
        append_ask(home.path(), &entry("new", NOW, "novo"), 0).unwrap();
        let other = folder(home.path()).join("notes.txt");
        fs::write(&other, "x").unwrap();
        let odd = folder(home.path()).join("2020-01-01.jsonl.bak");
        fs::write(&odd, "x").unwrap();
        assert_eq!(prune(home.path(), NOW, 0).unwrap(), 1);
        assert!(!file_of(home.path(), day_of(NOW - 30 * DAY, 0)).exists());
        assert!(file_of(home.path(), day_of(NOW - 29 * DAY, 0)).exists());
        assert!(file_of(home.path(), day_of(NOW, 0)).exists());
        assert!(other.exists() && odd.exists());
        assert_eq!(prune(home.path(), NOW, 0).unwrap(), 0);
        assert_eq!(prune(&home.path().join("nada"), NOW, 0).unwrap(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn the_store_files_are_0600() {
        let home = tempfile::tempdir().unwrap();
        let dir = folder(home.path());
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, Permissions::from_mode(0o755)).unwrap();
        let day = file_of(home.path(), day_of(NOW, 0));
        fs::write(&day, "").unwrap();
        fs::set_permissions(&day, Permissions::from_mode(0o644)).unwrap();
        append_ask(home.path(), &entry("a1", NOW, "oi"), 0).unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&folder(home.path())), 0o700);
        assert_eq!(mode(&file_of(home.path(), day_of(NOW, 0))), 0o600);
    }

    #[test]
    fn a_half_written_line_is_skipped() {
        let home = tempfile::tempdir().unwrap();
        append_ask(home.path(), &entry("a1", NOW - 10, "inteira"), 0).unwrap();
        let path = file_of(home.path(), day_of(NOW, 0));
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"op\":\"ask\",\"id\":\"a2\",\"key\":\"k\",\"conv")
            .unwrap();
        file.write_all(b"\n{\"op\":\"answer\",\"id\":\"a1\",\"text\":\"ok\",\"at\":5}\n")
            .unwrap();
        drop(file);
        let book = load(home.path(), 1, NOW, 0);
        assert_eq!(book.entries.len(), 1);
        assert_eq!(book.entries[0].answer, Some(reply("ok", 5)));
    }

    #[test]
    fn load_reads_only_the_last_days() {
        let home = tempfile::tempdir().unwrap();
        for (id, back) in [("d0", 0), ("d1", 1), ("d2", 2)] {
            append_ask(home.path(), &entry(id, NOW - back * DAY, id), 0).unwrap();
        }
        let ids = |days| -> Vec<String> {
            load(home.path(), days, NOW, 0)
                .entries
                .into_iter()
                .map(|e| e.id)
                .collect()
        };
        assert_eq!(ids(1), ["d0"]);
        assert_eq!(ids(2), ["d1", "d0"]);
        assert_eq!(ids(3), ["d2", "d1", "d0"]);
    }

    #[test]
    fn the_local_date_picks_the_file() {
        let home = tempfile::tempdir().unwrap();
        // 23:30 local on the 26th at UTC-3 is already the 27th in UTC.
        let at = NOW + 14 * 3_600 + 30 * 60;
        append_ask(home.path(), &entry("a1", at, "tarde"), -3 * 3_600).unwrap();
        let name = file_of(home.path(), day_of(at, -3 * 3_600));
        assert!(name.ends_with("2026-11-26.jsonl"), "{name:?}");
    }

    #[test]
    fn a_line_after_a_crash_without_newline_is_not_glued() {
        let home = tempfile::tempdir().unwrap();
        append_ask(home.path(), &entry("a1", NOW - 10, "um"), 0).unwrap();
        let path = file_of(home.path(), day_of(NOW, 0));
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"op\":\"ask\",\"id\":\"cortada").unwrap();
        drop(file);
        append_ask(home.path(), &entry("a2", NOW - 5, "dois"), 0).unwrap();
        let ids: Vec<String> = load(home.path(), 1, NOW, 0)
            .entries
            .into_iter()
            .map(|e| e.id)
            .collect();
        assert_eq!(ids, ["a1", "a2"]);
    }

    #[test]
    fn an_answer_in_an_older_file_than_its_ask_still_links() {
        let home = tempfile::tempdir().unwrap();
        // The ask lands on today's file, its reply on yesterday's (a skewed instant).
        append_answer(home.path(), "a1", &reply("Antes.", NOW - DAY), 0).unwrap();
        append_ask(home.path(), &entry("a1", NOW, "depois"), 0).unwrap();
        let book = load(home.path(), 7, NOW, 0);
        assert_eq!(book.entries[0].answer, Some(reply("Antes.", NOW - DAY)));
    }

    #[test]
    fn an_answer_with_its_block_replays_with_it() {
        let home = tempfile::tempdir().unwrap();
        append_ask(home.path(), &entry("a1", NOW - 60, "e a vitrine?"), 0).unwrap();
        let mut given = reply("Olhei.", NOW - 30);
        given.block = Some(argos_core::asks::Block {
            label: "Atenção".into(),
            text: "a chave inventada venceu.".into(),
        });
        append_answer(home.path(), "a1", &given, 0).unwrap();
        let book = load(home.path(), 1, NOW, 0);
        assert_eq!(book.entries[0].answer, Some(given));
    }
}
