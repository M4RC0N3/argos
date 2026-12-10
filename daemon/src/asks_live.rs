//! The book of his asks, live (livro de pedidos, slice 1): each message he types in a rail
//! session reaches argosd from inside it (`argosd ask`, from the plugin's `UserPromptSubmit`),
//! the turn that follows gives it its answer (`argosd turn`), and both are appended to the store
//! (`asks_store`). Nothing here logs a text: an error names only the store's file.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use argos_core::asks::{Book, Entry, Reply, RowSeen, block_of, volta};
use argos_core::pages::Who;
use argos_core::proto::{self, Message};
use argos_core::registry::RegistryError;

use crate::asks_store;
use crate::platform::Conn;
use crate::server::{Client, Daemon, Inner, now};
use crate::session::lock;
use crate::store;
use crate::terminal::{self, Credentials};

/// An ask from a process that is not inside the row's open session.
pub const NOT_THE_SESSION: &str = "Só a própria sessão manda a pergunta dela ao Argos.";

/// An `asks` from a client that is not the window: his text leaves argosd only to the window.
pub const NOT_THE_WINDOW: &str = "Só a janela do Argos lê o livro.";

/// The longest ask taken, in bytes: the same ceiling as a turn's.
pub const ASK_TOO_LONG: &str = "A pergunta passa de 256 KiB.";

/// What `opened_by` says when a program that is not the window opened the row with a prompt and
/// did not say which row it speaks for.
pub const OPENED_BY_A_PROGRAM: &str = "-";

/// The store's turn to append: taken while `inner` is held, right after the book took the lines,
/// and held past `inner` while they are written. So the file order is the memory order, and no
/// disk write runs under `inner`. Order: `inner`, then this; never the other way.
static STORE: Mutex<()> = Mutex::new(());

/// A line the book took, still to be appended to the store.
enum Write {
    Ask(Entry),
    Answer(String, Reply),
}

/// The book in argosd's memory, with what it needs to keep it.
#[derive(Default)]
pub(crate) struct Asks {
    pub(crate) book: Book,
    /// The first prompt of each row another program opened with one, by key, until its first
    /// ask: that ask, with the same text, is not his. Memory only.
    pub(crate) openings: HashMap<String, String>,
    /// The local day the store was last pruned.
    pub(crate) pruned: Option<i64>,
}

impl Asks {
    /// The book of the store's window, the files outside it removed first.
    pub(crate) fn load(home: &Path, now: i64) -> Asks {
        let offset = crate::central::utc_offset(now);
        let mut asks = Asks::default();
        asks.prune(home, now, offset);
        asks.book = asks_store::load(home, asks_store::KEEP_DAYS, now, offset);
        asks
    }

    /// Once a local day: the store's old files leave the disk, and their entries the memory.
    fn prune(&mut self, home: &Path, now: i64, offset: i64) {
        let today = (now + offset).div_euclid(86_400);
        if self.pruned == Some(today) {
            return;
        }
        self.pruned = Some(today);
        match asks_store::prune(home, now, offset) {
            Ok(0) => {}
            Ok(n) => eprintln!("argosd: livro, {n} arquivos antigos saíram"),
            Err(e) => eprintln!("argosd: livro não limpou {e}"),
        }
        self.book
            .entries
            .retain(|e| asks_store::kept_at(e.at, now, offset));
    }
}

impl Daemon {
    /// A message he typed in row `key`'s conversation. Only from a process inside the row's open
    /// session (`speaks_for`, as a turn). The first one of a row another program opened, with
    /// that program's prompt as its text, is not his and is dropped.
    pub(crate) fn asks_ask(
        &self,
        client: &Client,
        fd: Conn<'_>,
        key: &str,
        conversation: &str,
        text: &str,
    ) -> Result<(), String> {
        if text.len() > crate::pending_store::TURN_MAX {
            return Err(ASK_TOO_LONG.into());
        }
        if lock(&self.inner).registry.get(key).is_none() {
            return Err(RegistryError::Unknown.message().into());
        }
        if !self.speaks_for(client, fd, key) {
            eprintln!("argosd: pergunta {key} recusada");
            return Err(NOT_THE_SESSION.into());
        }
        self.asks_keep(key, conversation, text, now());
        Ok(())
    }

    /// The ask of row `key`, its origin already checked, into the book and then the store, and,
    /// when the book took it as his, into the conversation's old pages: the pages' turn is taken
    /// before the rail is let go, as the turn's answer, so his message and the answer land in
    /// their order.
    pub(crate) fn asks_keep(&self, key: &str, conversation: &str, text: &str, at: i64) {
        let offset = crate::central::utc_offset(at);
        let mut inner = lock(&self.inner);
        let opened_by_another = inner
            .registry
            .get(key)
            .is_some_and(|r| r.opened_by.is_some());
        if let Some(opening) = inner.asks.openings.remove(key)
            && opened_by_another
            && opening.trim() == text.trim()
        {
            return;
        }
        let Some(id) = inner.asks.book.ask(key, conversation, text, at) else {
            return;
        };
        let Some(entry) = inner.asks.book.entries.iter().find(|e| e.id == id).cloned() else {
            return;
        };
        let turn = lock(&STORE);
        let mut pages = lock(&self.pages);
        drop(inner);
        self.asks_write(vec![Write::Ask(entry)], offset, turn);
        self.pages_append(&mut pages, key, conversation, Who::Him, text, at);
    }

    /// Appends what the book took, in its order, holding the store's turn, never `inner`.
    fn asks_write(&self, writes: Vec<Write>, offset: i64, _turn: MutexGuard<'_, ()>) {
        for write in writes {
            let written = match &write {
                Write::Ask(entry) => asks_store::append_ask(&self.paths.home, entry, offset),
                Write::Answer(id, reply) => {
                    asks_store::append_answer(&self.paths.home, id, reply, offset)
                }
            };
            if let Err(e) = written {
                eprintln!("argosd: livro não gravou {e}");
            }
        }
    }

    /// A turn of `conversation` was accepted: every message of it still without an answer, from
    /// before now, gets this one, with the turn's lead block. Called after the turn's own
    /// handling, which it never changes.
    pub(crate) fn asks_turn(&self, conversation: &str, text: &str) {
        let at = now();
        let offset = crate::central::utc_offset(at);
        let block = block_of(text);
        let mut inner = lock(&self.inner);
        let given = inner.asks.book.answer_open(conversation, text, block, at);
        if given.is_empty() {
            return;
        }
        let writes: Vec<Write> = given
            .into_iter()
            .filter_map(|id| {
                let reply = inner
                    .asks
                    .book
                    .entries
                    .iter()
                    .find(|e| e.id == id)
                    .and_then(|e| e.answer.clone())?;
                Some(Write::Answer(id, reply))
            })
            .collect();
        let turn = lock(&STORE);
        drop(inner);
        self.asks_write(writes, offset, turn);
    }

    /// A row a program that is not the window created with a first prompt: the record says it
    /// was opened by another (`OPENED_BY_A_PROGRAM` until `asks_opened_by` names who), and the
    /// prompt is kept until the row's first ask.
    pub(crate) fn asks_opened(&self, key: &str, prompt: &str) {
        let mut inner = lock(&self.inner);
        let Some(record) = inner.registry.records.iter_mut().find(|r| r.key == key) else {
            return;
        };
        record.opened_by = Some(OPENED_BY_A_PROGRAM.into());
        inner
            .asks
            .openings
            .insert(key.to_string(), prompt.to_string());
        self.asks_saved(&inner);
    }

    /// `argos_open` says which row opened `key` (`company_hang`, right after the create): a
    /// record that says only "a program" now names it. Nothing else changes.
    pub(crate) fn asks_opened_by(&self, key: &str, by: &str) {
        let mut inner = lock(&self.inner);
        if inner.registry.get(by).is_none() {
            return;
        }
        let Some(record) = inner.registry.records.iter_mut().find(|r| r.key == key) else {
            return;
        };
        if record.opened_by.as_deref() != Some(OPENED_BY_A_PROGRAM) {
            return;
        }
        record.opened_by = Some(by.to_string());
        self.asks_saved(&inner);
    }

    /// The registry on disk after `opened_by` changed (it is not on the rail, so no window is
    /// told).
    fn asks_saved(&self, inner: &Inner) {
        if let Err(e) = store::save(&self.paths.home, &inner.registry) {
            eprintln!("argosd: o registro não foi gravado ({e})");
        }
    }

    /// The Volta of `profile` (the table's default without one), to the window that asked: the
    /// profile's rows from the registry, each with what he last typed in it in this life of
    /// argosd. Only the window, with the column terminal's lock.
    pub(crate) fn asks_volta(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        profile: Option<&str>,
    ) -> Result<(), String> {
        terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        let table = self.table();
        let profile = profile.unwrap_or_else(|| table.default_id()).to_string();
        let at = now();
        let offset = crate::central::utc_offset(at);
        let inner = lock(&self.inner);
        let rows: Vec<RowSeen> = inner
            .registry
            .records
            .iter()
            .filter(|r| r.profile_in(&table) == profile)
            .map(|r| RowSeen {
                key: r.key.clone(),
                name: r.name.clone(),
                last_input_at: inner.sessions.get(&r.key).and_then(|s| s.last_input()),
            })
            .collect();
        let volta = volta(&inner.asks.book, &rows, at, offset);
        client.push(Arc::from(proto::encode(&Message::Asks { profile, volta })));
        Ok(())
    }

    /// The daily prune, from the Janus tick.
    pub(crate) fn asks_prune(&self) {
        let now = now();
        let offset = crate::central::utc_offset(now);
        let mut inner = lock(&self.inner);
        inner.asks.prune(&self.paths.home, now, offset);
    }
}
