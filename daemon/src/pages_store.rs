//! The old pages of each conversation on disk: `<home>/pages/<conversation>.jsonl`, the folder
//! `0700` and each file `0600`, one JSON line per entry (the rules are `argos_core::pages`). It is
//! the one file of argosd's own that keeps the turns: every accepted turn appends its answer.
//! Past `pages::FILE_MAX` the file is written again with only its newest entries, through a
//! temporary file and a rename, and the `n` of each entry, the page cursor, stays. The files of a
//! row leave with it, and on start a file untouched for the rail's seven days leaves. A line that
//! does not read is skipped, never a crash. The log says the row and counts, never a text.

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use argos_core::pages::{self, Entry, Page, Who};
use argos_core::proto::{self, Message};
use argos_core::registry::RETENTION_SECS;

use crate::platform::PrivateMode;
use crate::server::{Client, Daemon, Inner};
use crate::session::lock;
use crate::terminal::{self, Credentials};

/// What argosd knows of the files in this life: the next `n` of each conversation it appended
/// to, and the conversations each row appended to, which leave with the row.
#[derive(Default)]
pub(crate) struct Pages {
    next: HashMap<String, u64>,
    by_row: HashMap<String, BTreeSet<String>>,
}

/// What a client that is not the window hears for `pages`.
pub const NOT_THE_WINDOW: &str = "Só a janela do Argos lê as páginas antigas.";

pub(crate) fn folder(home: &Path) -> PathBuf {
    home.join(pages::DIR)
}

/// The file of a conversation: none for an id that is no conversation's (`pages::file_name`).
fn path_of(home: &Path, conversation: &str) -> Option<PathBuf> {
    pages::file_name(conversation).map(|name| folder(home).join(name))
}

/// The entries of a file's bytes, oldest first: a line that does not read, or whose `n` does not
/// grow past the one before it, is skipped, so a page is always cut from an ordered file.
fn parse(bytes: &[u8]) -> Vec<Entry> {
    let mut all: Vec<Entry> = Vec::new();
    for line in bytes.split(|b| *b == b'\n') {
        let Some(e) = std::str::from_utf8(line).ok().and_then(pages::read) else {
            continue;
        };
        if all.last().is_some_and(|last| e.n <= last.n) {
            continue;
        }
        all.push(e);
    }
    all
}

/// Every entry of a conversation's file, oldest first: none with no file, or for an id that is no
/// conversation's.
pub(crate) fn all(home: &Path, conversation: &str) -> io::Result<Vec<Entry>> {
    let Some(path) = path_of(home, conversation) else {
        return Ok(Vec::new());
    };
    match fs::read(&path) {
        Ok(bytes) => Ok(parse(&bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// The page of a conversation that ends just before `before` (`pages::page`).
pub(crate) fn page_of(home: &Path, conversation: &str, before: Option<u64>) -> io::Result<Page> {
    Ok(pages::page(&all(home, conversation)?, before))
}

/// Whether a file of `len` bytes is past its ceiling and is cut: at the ceiling, it stays whole.
fn over(len: u64) -> bool {
    len > pages::FILE_MAX
}

/// Whether a file last changed at `modified` has been left for the rail's seven days at `now`:
/// at exactly seven days it leaves, as a closed row does. A time ahead of `now` is not old.
fn stale(modified: SystemTime, now: SystemTime) -> bool {
    now.duration_since(modified)
        .is_ok_and(|age| age >= Duration::from_secs(RETENTION_SECS as u64))
}

fn private_folder(home: &Path) -> io::Result<()> {
    let dir = folder(home);
    match DirBuilder::new().private_mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    crate::platform::set_mode(&dir, 0o700)
}

/// The `n` after the last entry of the file at `path`: 1 with no file or no entry that reads.
fn next_of(path: &Path) -> io::Result<u64> {
    match fs::read(path) {
        Ok(bytes) => Ok(parse(&bytes).last().map_or(1, |e| e.n + 1)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(1),
        Err(e) => Err(e),
    }
}

/// Writes only the newest entries that fit the low mark (`pages::keep_from`) to a temporary file,
/// on the disk before it replaces the file, and the folder after: a crash leaves the old file or
/// the new one, never half of one. How many entries left.
fn trim(path: &Path) -> io::Result<usize> {
    let all = parse(&fs::read(path)?);
    let from = pages::keep_from(&all);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let write = || -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .private_mode(0o600)
            .open(&tmp)?;
        let text: String = all[from..].iter().map(pages::to_line).collect();
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        crate::platform::set_mode(&tmp, 0o600)?;
        fs::rename(&tmp, path)?;
        match path.parent() {
            Some(dir) => crate::platform::sync_dir(dir),
            None => Ok(()),
        }
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(from)
}

impl Pages {
    /// What `who` said in row `key`'s `conversation`, at `at`, as the next entry of the
    /// conversation's file; then the file is cut when it passed its ceiling. The `n` written, or
    /// none: an id that is no conversation's and a text with nothing to read write nothing.
    pub(crate) fn append(
        &mut self,
        home: &Path,
        key: &str,
        conversation: &str,
        who: Who,
        text: &str,
        at: i64,
    ) -> io::Result<Option<u64>> {
        let Some(path) = path_of(home, conversation) else {
            return Ok(None);
        };
        let n = match self.next.get(conversation) {
            Some(n) => *n,
            None => next_of(&path)?,
        };
        let Some(entry) = pages::entry(n, at, who, text) else {
            return Ok(None);
        };
        private_folder(home)?;
        let mut line = pages::to_line(&entry);
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .private_mode(0o600)
            .open(&path)?;
        crate::platform::set_mode(&path, 0o600)?;
        // A crash mid-line leaves no line break: the new line must not be glued onto it.
        let len = file.metadata()?.len();
        if len > 0 {
            let mut last = [0u8; 1];
            file.seek(SeekFrom::Start(len - 1))?;
            file.read_exact(&mut last)?;
            if last[0] != b'\n' {
                line.insert(0, '\n');
            }
        }
        file.write_all(line.as_bytes())?;
        let len = file.metadata()?.len();
        drop(file);
        self.next.insert(conversation.to_string(), n + 1);
        self.by_row
            .entry(key.to_string())
            .or_default()
            .insert(conversation.to_string());
        if over(len) {
            trim(&path)?;
        }
        Ok(Some(n))
    }

    /// Row `key` left the rail: the files of the conversations it appended to in this life and of
    /// `current`, its conversation now, leave with it, but never one a row still on the rail
    /// holds (`held`). How many files left.
    pub(crate) fn forget(
        &mut self,
        home: &Path,
        key: &str,
        current: Option<&str>,
        held: impl Fn(&str) -> bool,
    ) -> usize {
        let mut conversations = self.by_row.remove(key).unwrap_or_default();
        conversations.extend(current.map(String::from));
        let mut gone = 0;
        for conversation in conversations {
            if held(&conversation) {
                continue;
            }
            self.next.remove(&conversation);
            if let Some(path) = path_of(home, &conversation)
                && fs::remove_file(&path).is_ok()
            {
                gone += 1;
            }
        }
        gone
    }
}

/// On start: every file in the folder left for the rail's seven days (`stale`) leaves, but never
/// the file of a conversation a row on the rail holds (`held`), nor a folder. How many left.
pub(crate) fn sweep_old(home: &Path, now: SystemTime, held: impl Fn(&str) -> bool) -> usize {
    let Ok(listing) = fs::read_dir(folder(home)) else {
        return 0;
    };
    let mut gone = 0;
    for item in listing.flatten() {
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if !meta.is_file() || !meta.modified().is_ok_and(|m| stale(m, now)) {
            continue;
        }
        let name = item.file_name();
        let conversation = name.to_str().and_then(|n| n.strip_suffix(".jsonl"));
        if conversation.is_some_and(&held) {
            continue;
        }
        if fs::remove_file(item.path()).is_ok() {
            gone += 1;
        }
    }
    gone
}

impl Daemon {
    /// What `who` said in row `key`'s `conversation`, into its file, with the store's turn
    /// (`pages`, taken while `inner` was held, so the turns land in their order) and never
    /// `inner`. A failure is one line in the log, without the text, and never fails the turn.
    pub(crate) fn pages_append(
        &self,
        pages: &mut Pages,
        key: &str,
        conversation: &str,
        who: Who,
        text: &str,
        at: i64,
    ) {
        if let Err(e) = pages.append(&self.paths.home, key, conversation, who, text, at) {
            eprintln!("argosd: a página de {key} não foi gravada ({})", e.kind());
        }
    }

    /// Row `key` left the rail, with `current` its conversation then: its files go with it, and
    /// the log says how many.
    pub(crate) fn pages_forget(&self, inner: &Inner, key: &str, current: Option<&str>) {
        let held = |c: &str| inner.registry.holder_of(c).is_some();
        let gone = lock(&self.pages).forget(&self.paths.home, key, current, held);
        log_forgot(key, gone);
    }

    /// One page of the row's current conversation, to the window: no entries for a row off the
    /// rail, with no conversation or with no file yet. Any other client hears `NOT_THE_WINDOW`,
    /// because a page holds his own words.
    pub(crate) fn pages(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        key: &str,
        before: Option<u64>,
    ) -> Result<(), String> {
        terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let conversation = lock(&self.inner)
            .registry
            .get(key)
            .and_then(|r| r.claude_session_id.clone());
        let page = conversation
            .as_deref()
            .map(|c| {
                page_of(&self.paths.home, c, before).unwrap_or_else(|e| {
                    eprintln!("argosd: as páginas de {key} não leram ({})", e.kind());
                    empty()
                })
            })
            .unwrap_or_else(empty);
        client.push(
            proto::encode(&Message::Pages {
                key: key.to_string(),
                conversation,
                before,
                entries: page.entries,
                older: page.older,
            })
            .into(),
        );
        Ok(())
    }
}

fn empty() -> Page {
    Page {
        entries: Vec::new(),
        older: None,
    }
}

/// The log line of a row's files leaving: the row and how many, never a text. Nothing for none.
pub(crate) fn log_forgot(key: &str, gone: usize) {
    if gone > 0 {
        eprintln!("argosd: páginas de {key} saíram com a linha ({gone})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const A: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
    const B: &str = "1b2c3d4e-5f60-4b7c-9d8e-0f1a2b3c4d5e";
    const AT: i64 = 1_795_000_000;

    fn file(home: &Path, conversation: &str) -> PathBuf {
        path_of(home, conversation).unwrap()
    }

    fn numbers(home: &Path, conversation: &str) -> Vec<u64> {
        all(home, conversation)
            .unwrap()
            .iter()
            .map(|e| e.n)
            .collect()
    }

    fn mode(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn entries_number_from_one_and_the_next_life_goes_on_from_the_last_line() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pages::default();
        for (i, text) in ["Uma.", "Duas.", "Três."].iter().enumerate() {
            let n = p
                .append(home.path(), "k", A, Who::Answer, text, AT + i as i64)
                .unwrap();
            assert_eq!(n, Some(i as u64 + 1));
        }
        // A new life of argosd knows nothing in memory: it reads the file's last line.
        let mut again = Pages::default();
        assert_eq!(
            again
                .append(home.path(), "k", A, Who::Him, "Quatro.", AT + 3)
                .unwrap(),
            Some(4)
        );
        let all = all(home.path(), A).unwrap();
        assert_eq!(all.iter().map(|e| e.n).collect::<Vec<_>>(), [1, 2, 3, 4]);
        assert_eq!(all[3].who, Who::Him);
        assert_eq!(all[3].at, AT + 3);
        assert_eq!(all[0].text, "Uma.");
        // Each conversation has its own numbers.
        assert_eq!(
            p.append(home.path(), "k", B, Who::Answer, "Outra.", AT)
                .unwrap(),
            Some(1)
        );
    }

    #[test]
    fn the_folder_is_0700_and_the_file_0600_even_when_they_were_not() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pages::default();
        p.append(home.path(), "k", A, Who::Answer, "Feito.", AT)
            .unwrap();
        assert_eq!(mode(&folder(home.path())), 0o700);
        assert_eq!(mode(&file(home.path(), A)), 0o600);
        fs::set_permissions(folder(home.path()), fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(file(home.path(), A), fs::Permissions::from_mode(0o644)).unwrap();
        p.append(home.path(), "k", A, Who::Answer, "De novo.", AT)
            .unwrap();
        assert_eq!(mode(&folder(home.path())), 0o700);
        assert_eq!(mode(&file(home.path(), A)), 0o600);
    }

    #[test]
    fn an_id_that_is_no_conversation_and_a_blank_text_write_nothing() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pages::default();
        for id in ["c-inventada", "../sessions", ""] {
            assert_eq!(
                p.append(home.path(), "k", id, Who::Answer, "Feito.", AT)
                    .unwrap(),
                None
            );
        }
        assert!(!folder(home.path()).exists());
        assert_eq!(
            p.append(home.path(), "k", A, Who::Answer, " \n\t ", AT)
                .unwrap(),
            None
        );
        assert!(!file(home.path(), A).exists());
        // A blank text takes no number.
        assert_eq!(
            p.append(home.path(), "k", A, Who::Answer, "Feito.", AT)
                .unwrap(),
            Some(1)
        );
        assert!(all(home.path(), "c-inventada").unwrap().is_empty());
        assert_eq!(page_of(home.path(), "../sessions", None).unwrap(), empty());
    }

    #[test]
    fn a_line_that_does_not_read_is_skipped_and_the_next_is_not_glued_onto_it() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pages::default();
        p.append(home.path(), "k", A, Who::Answer, "Uma.", AT)
            .unwrap();
        let mut f = OpenOptions::new()
            .append(true)
            .open(file(home.path(), A))
            .unwrap();
        // A line of something else, then one cut by a crash, with no line break.
        f.write_all(b"not json\n{\"n\":2,\"at\":5,\"who\":\"answer\",\"te")
            .unwrap();
        drop(f);
        assert_eq!(numbers(home.path(), A), [1]);
        assert_eq!(
            p.append(home.path(), "k", A, Who::Answer, "Duas.", AT)
                .unwrap(),
            Some(2)
        );
        assert_eq!(numbers(home.path(), A), [1, 2]);
        // A new life skips them too, and numbers after the last line that reads.
        let mut again = Pages::default();
        assert_eq!(
            again
                .append(home.path(), "k", A, Who::Answer, "Três.", AT)
                .unwrap(),
            Some(3)
        );
    }

    #[test]
    fn a_line_whose_number_does_not_grow_is_skipped() {
        let line = |n: u64| pages::to_line(&pages::entry(n, AT, Who::Answer, "x").unwrap());
        let bytes = [line(1), line(3), line(3), line(2), line(4)].concat();
        let got: Vec<u64> = parse(bytes.as_bytes()).iter().map(|e| e.n).collect();
        assert_eq!(got, [1, 3, 4]);
    }

    #[test]
    fn a_file_is_cut_one_byte_past_its_ceiling_and_not_at_it() {
        assert!(!over(pages::FILE_MAX - 1));
        assert!(!over(pages::FILE_MAX));
        assert!(over(pages::FILE_MAX + 1));
    }

    #[test]
    fn past_the_ceiling_the_oldest_leave_and_the_cursors_stay() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pages::default();
        let text = "y".repeat(pages::ENTRY_MAX - 100);
        let line = pages::to_line(&pages::entry(1, AT, Who::Answer, &text).unwrap()).len() as u64;
        // One entry more than the ceiling holds.
        let count = pages::FILE_MAX / line + 1;
        for n in 1..=count {
            assert_eq!(
                p.append(home.path(), "k", A, Who::Answer, &text, AT)
                    .unwrap(),
                Some(n)
            );
        }
        let len = fs::metadata(file(home.path(), A)).unwrap().len();
        assert!(len <= pages::FILE_KEEP, "cut to the low mark: {len}");
        assert_eq!(mode(&file(home.path(), A)), 0o600);
        let kept = numbers(home.path(), A);
        assert!(kept[0] > 1, "the oldest left");
        assert_eq!(*kept.last().unwrap(), count, "the newest stayed");
        assert!(kept.windows(2).all(|w| w[1] == w[0] + 1));
        // The numbers go on from where they were, in this life and the next.
        assert_eq!(
            p.append(home.path(), "k", A, Who::Answer, &text, AT)
                .unwrap(),
            Some(count + 1)
        );
        // The turn after a cut appends, and rewrites nothing: the oldest kept stays.
        assert_eq!(numbers(home.path(), A)[0], kept[0], "no second cut");
        let mut again = Pages::default();
        assert_eq!(
            again
                .append(home.path(), "k", A, Who::Answer, "Mais.", AT)
                .unwrap(),
            Some(count + 2)
        );
        // A page asked before the first kept entry is the start: nothing older.
        let first = numbers(home.path(), A)[0];
        let top = page_of(home.path(), A, Some(first)).unwrap();
        assert!(top.entries.is_empty());
        assert_eq!(top.older, None);
        let names: Vec<_> = fs::read_dir(folder(home.path()))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [format!("{A}.jsonl")], "no temporary file stays");
    }

    #[test]
    fn a_page_from_the_file_has_the_cursor_of_the_one_before() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pages::default();
        let count = pages::PAGE_TURNS as u64 + 2;
        for n in 1..=count {
            p.append(home.path(), "k", A, Who::Answer, &format!("Turno {n}."), AT)
                .unwrap();
        }
        let newest = page_of(home.path(), A, None).unwrap();
        assert_eq!(newest.entries.len(), pages::PAGE_TURNS);
        assert_eq!(newest.entries.last().unwrap().n, count);
        assert_eq!(newest.older, Some(3));
        let before = page_of(home.path(), A, newest.older).unwrap();
        assert_eq!(
            before.entries.iter().map(|e| e.n).collect::<Vec<_>>(),
            [1, 2]
        );
        assert_eq!(before.older, None);
        assert_eq!(page_of(home.path(), B, None).unwrap(), empty());
    }

    #[test]
    fn a_row_takes_its_files_but_never_one_another_row_holds() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pages::default();
        let c = "2c3d4e5f-6071-4c8d-8e9f-1a2b3c4d5e6f";
        p.append(home.path(), "k1", A, Who::Answer, "Uma.", AT)
            .unwrap();
        p.append(home.path(), "k1", B, Who::Answer, "Outra.", AT)
            .unwrap();
        // The row's conversation now, written in an earlier life.
        fs::write(
            file(home.path(), c),
            pages::to_line(&pages::entry(1, AT, Who::Answer, "Antes.").unwrap()),
        )
        .unwrap();
        let held = |x: &str| x == B;
        assert_eq!(p.forget(home.path(), "k1", Some(c), held), 2);
        assert!(!file(home.path(), A).exists());
        assert!(file(home.path(), B).exists(), "another row holds it");
        assert!(!file(home.path(), c).exists());
        // Gone with them, the numbers start again.
        assert_eq!(
            p.append(home.path(), "k2", A, Who::Answer, "Nova.", AT)
                .unwrap(),
            Some(1)
        );
        // A row that wrote nothing, with no conversation or no file, takes none.
        assert_eq!(p.forget(home.path(), "k3", None, |_| false), 0);
        assert_eq!(
            p.forget(
                home.path(),
                "k3",
                Some("3d4e5f60-7182-4d9e-9fa0-2b3c4d5e6f70"),
                |_| false
            ),
            0
        );
        assert_eq!(p.forget(home.path(), "k3", Some("../x"), |_| false), 0);
    }

    #[test]
    fn a_file_is_old_at_exactly_seven_days_and_not_a_second_before() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(AT as u64);
        let week = Duration::from_secs(RETENTION_SECS as u64);
        assert!(!stale(now - week + Duration::from_secs(1), now));
        assert!(stale(now - week, now));
        assert!(stale(now - week - Duration::from_secs(1), now));
        assert!(!stale(now, now));
        assert!(!stale(now + Duration::from_secs(60), now), "ahead of now");
    }

    #[test]
    fn on_start_the_files_left_for_seven_days_leave_but_not_a_held_one() {
        let home = tempfile::tempdir().unwrap();
        let mut p = Pages::default();
        let c = "2c3d4e5f-6071-4c8d-8e9f-1a2b3c4d5e6f";
        for id in [A, B, c] {
            p.append(home.path(), "k", id, Who::Answer, "Feito.", AT)
                .unwrap();
        }
        let stray = folder(home.path()).join("outro.jsonl.tmp");
        fs::write(&stray, "x").unwrap();
        let inner = folder(home.path()).join("pasta");
        fs::create_dir(&inner).unwrap();
        let now = SystemTime::now();
        let week = Duration::from_secs(RETENTION_SECS as u64);
        let old = now - week - Duration::from_secs(10);
        for path in [file(home.path(), A), file(home.path(), B), stray.clone()] {
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        assert_eq!(sweep_old(home.path(), now, |x| x == B), 2);
        assert!(!file(home.path(), A).exists());
        assert!(file(home.path(), B).exists(), "a row on the rail holds it");
        assert!(file(home.path(), c).exists(), "written now");
        assert!(!stray.exists());
        assert!(inner.exists(), "a folder is not a file");
        assert_eq!(sweep_old(&home.path().join("nada"), now, |_| false), 0);
    }
}
