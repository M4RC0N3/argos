//! The talks between profiles on disk: `home/talks.json`, private, replaced whole on every change,
//! like the messages. The rule is `argos_core::talk`. A call comes from a session of the Argos
//! speaking from inside itself (`inside`); its profile's `fala_com` is read from the perfis policy
//! (`~/.config/perfis/politica.json`), never from the Argos's own table, and the private list from
//! `home/privado.txt`. At a Janus tick, each delivery is typed into its row as the watcher's notice
//! is: at rest, with an empty box, one text a turn shared with the messages. The log says the call
//! and the row, never a text.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use argos_core::janus::Activity;
use argos_core::mail;
use argos_core::profile::labels;
use argos_core::proto::TalkCall;
use argos_core::registry::RegistryError;
use argos_core::talk::{self, Book, Passee, Route, Who, World};

use crate::mail_store::real_or_nearest;
use crate::platform::{Conn, PrivateMode};
use crate::server::{Client, Daemon, now};
use crate::session::lock;

/// A call from anything but a session of the Argos speaking from inside itself.
pub(crate) use argos_core::talk::NOT_INSIDE;

#[derive(Default)]
pub(crate) struct Talks {
    pub(crate) book: Book,
    /// Whether `talks.json` may be written: not when it was there and could not be read.
    writable: bool,
}

fn path(home: &Path) -> PathBuf {
    home.join("talks.json")
}

/// The private list, one term per line (`talk::stems`); absent, no term is checked by the machine,
/// and each central's door stays the same.
pub(crate) fn private_path(home: &Path) -> PathBuf {
    home.join("privado.txt")
}

/// The perfis policy, where each profile's `fala_com` is.
fn perfis_policy(user_home: &Path) -> Option<String> {
    fs::read_to_string(user_home.join(".config/perfis/politica.json")).ok()
}

impl Talks {
    /// From `home`: empty and writable with no file; one that does not read is set aside as
    /// `talks.json.bad-<unix>`; one that cannot be read stays and is never written over.
    pub(crate) fn load(home: &Path, now: i64) -> Talks {
        let file = path(home);
        let text = match fs::read(&file) {
            Ok(bytes) => String::from_utf8(bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Talks {
                    writable: true,
                    ..Talks::default()
                };
            }
            Err(e) => {
                eprintln!("argosd: as conversas não abriram ({e}); o arquivo fica onde está");
                return Talks::default();
            }
        };
        match text.and_then(|t| Book::from_json(&t)) {
            Ok(book) => Talks {
                book,
                writable: true,
            },
            Err(_) => {
                let aside = home.join(format!("talks.json.bad-{now}"));
                let writable = fs::rename(&file, &aside).is_ok();
                if writable {
                    eprintln!(
                        "argosd: as conversas não leram; ficaram em {}",
                        aside.display()
                    );
                } else {
                    eprintln!("argosd: as conversas não leram e não saíram do lugar");
                }
                // The ids go on past the time: one the old book gave, still in a frame some
                // central read, never names a new conversation.
                Talks {
                    book: Book::starting_at(u64::try_from(now).unwrap_or(0)),
                    writable,
                }
            }
        }
    }

    pub(crate) fn save(&self, home: &Path) {
        if !self.writable {
            return;
        }
        let write = || -> io::Result<()> {
            // The pid in the name: two writers never share a temporary (#244's note).
            let tmp = home.join(format!("talks.json.tmp-{}", std::process::id()));
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .private_mode(0o600)
                .open(&tmp)?;
            file.write_all(self.book.to_json().as_bytes())?;
            file.sync_all()?;
            drop(file);
            crate::platform::set_mode(&tmp, 0o600)?;
            fs::rename(&tmp, path(home))?;
            crate::platform::sync_dir(home)
        };
        if let Err(e) = write() {
            eprintln!("argosd: as conversas não foram gravadas ({e})");
        }
    }
}

/// Whether a row is a client's: its folder or one of its extra folders, by the real path.
fn of_client(cwd: &str, folders: &[String]) -> bool {
    talk::of_client(cwd, folders, real_or_nearest)
}

fn call_word(call: &TalkCall) -> &'static str {
    match call {
        TalkCall::Open { .. } => "abrir",
        TalkCall::Reply { .. } => "responder",
        TalkCall::Review { .. } => "conferir",
        TalkCall::Decide { .. } => "decidir",
        TalkCall::Mine {} => "ler",
    }
}

impl Daemon {
    /// A call of the talks between profiles from the session `by`, which speaks from inside
    /// itself; the line it reads, or why not.
    pub(crate) fn talk(
        &self,
        client: &Client,
        fd: Conn<'_>,
        by: &str,
        call: TalkCall,
    ) -> Result<String, String> {
        let me = self.inside(client, fd, by).map_err(|key| {
            eprintln!(
                "argosd: conversa recusada {}",
                key.as_deref().unwrap_or("-")
            );
            NOT_INSIDE.to_string()
        })?;
        let t = now();
        let offset = crate::platform::utc_offset(t);
        let table = self.table();
        let labels = labels(self.policy().as_deref());
        let talks_to = talk::talks_to(perfis_policy(&self.paths.user_home).as_deref(), &me.profile);
        // No file, no list; a file that does not read refuses what would send, rather than check
        // nothing in silence.
        let private = match fs::read_to_string(private_path(&self.paths.home)) {
            Ok(text) => talk::stems(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                if !matches!(call, TalkCall::Mine {}) {
                    eprintln!("argosd: a lista privada não leu ({e}); conversa recusada");
                    return Err(talk::PRIVATE_UNREADABLE.to_string());
                }
                Vec::new()
            }
        };
        // The rows read first, their real paths outside the lock.
        let (row, passee_row) = {
            let inner = lock(&self.inner);
            let row = inner
                .registry
                .get(&me.key)
                .cloned()
                .ok_or_else(|| RegistryError::Unknown.message().to_string())?;
            let passee = match &call {
                TalkCall::Decide {
                    session: Some(name),
                    ..
                } => inner
                    .registry
                    .records
                    .iter()
                    .filter(|r| r.profile_in(&table) == me.profile)
                    .find(|r| r.key == *name)
                    .or_else(|| {
                        // By name, or by the number the rail shows.
                        inner
                            .registry
                            .records
                            .iter()
                            .filter(|r| r.profile_in(&table) == me.profile)
                            .find(|r| r.name == *name || r.number.to_string() == *name)
                    })
                    .cloned(),
                _ => None,
            };
            (row, passee)
        };
        let passee = passee_row.map(|r| Passee {
            key: r.key.clone(),
            profile: r.profile_in(&table).to_string(),
            live: r.closed_at.is_none() || r.asleep,
            central: self.is_central(&table, &r),
            of_client: of_client(&r.cwd, &r.folders),
        });
        let who = Who {
            profile: &me.profile,
            key: &me.key,
            central: me.central,
            of_client: of_client(&row.cwd, &row.folders),
        };
        let world = World {
            talks_to: &talks_to,
            private: &private,
            labels: &labels,
            now: t,
            offset,
        };
        let word = call_word(&call);
        let mut inner = lock(&self.inner);
        let before = inner.talks.book.clone();
        let book = &mut inner.talks.book;
        let out = match call {
            TalkCall::Open {
                to,
                kind,
                subject,
                text,
            } => book.open(&who, &world, &to, &kind, &subject, &text),
            TalkCall::Reply { conversation, text } => {
                book.reply(&who, &world, &conversation, &text)
            }
            TalkCall::Review {
                message,
                action,
                reason,
            } => book.review(&who, &world, &message, &action, reason.as_deref()),
            TalkCall::Decide {
                conversation,
                action,
                session,
                reason,
            } => {
                if action.trim() == "passar" && session.is_none() {
                    Err(talk::PASS_NEEDS.to_string())
                } else {
                    book.decide(
                        &who,
                        &world,
                        &conversation,
                        &action,
                        passee.as_ref(),
                        reason.as_deref(),
                    )
                }
            }
            TalkCall::Mine {} => Ok(book.mine(&who, &labels)),
        };
        book.prune(t);
        if inner.talks.book != before {
            inner.talks.save(&self.paths.home);
        }
        eprintln!(
            "argosd: conversa, {word} de {}: {}",
            row.number,
            if out.is_ok() { "feito" } else { "recusado" }
        );
        out
    }

    /// At a Janus tick: each delivery of the talks goes its way (`Book::route`), its row found
    /// now. A central's is typed into the open central of its profile; a session's into its row,
    /// which sleeping wakes through the waves and gone hands its side back to its central.
    pub(crate) fn deliver_talks(&self) {
        if lock(&self.inner).talks.book.deliveries.is_empty() {
            return;
        }
        let t = now();
        let table = self.table();
        let labels = labels(self.policy().as_deref());
        let again = self.paths.mail_wake_again_secs;
        let mut wake: Vec<String> = Vec::new();
        {
            let mut inner = lock(&self.inner);
            let inner = &mut *inner;
            let mut changed = false;
            let mut typed: HashSet<String> = HashSet::new();
            for d in inner.talks.book.deliveries.clone() {
                let key = match &d.session {
                    Some(k) => Some(k.clone()),
                    None => inner
                        .registry
                        .records
                        .iter()
                        .filter(|r| r.closed_at.is_none() && r.profile_in(&table) == d.profile)
                        .find(|r| self.is_central(&table, r))
                        .map(|r| r.key.clone()),
                };
                let row = key.as_deref().and_then(|k| inner.registry.get(k)).cloned();
                let seat = talk::seat(
                    row.as_ref()
                        .map(|r| {
                            let open = r.closed_at.is_none();
                            let idle =
                                matches!(inner.activity.get(&r.key), Some((Activity::Idle, _)));
                            let since = inner.since.get(&r.key).copied();
                            let last = inner.mail.last.get(&r.key).copied();
                            let live = inner.sessions.get(&r.key).is_some_and(|s| s.is_open());
                            talk::Row {
                                open,
                                asleep: r.asleep,
                                queued: inner.waves.queued(&r.key),
                                paused: r.paused || inner.is_paused(&r.key),
                                ready: open
                                    && live
                                    && !typed.contains(&r.key)
                                    && mail::ready(idle, since, last, t),
                                waits_on_him: inner.sleep.waits(&r.key),
                            }
                        })
                        .as_ref(),
                    d.session.is_some(),
                );
                match inner.talks.book.route(&d, seat) {
                    Route::Type => {
                        let Some(r) = row else { continue };
                        let Some(session) = inner.sessions.get(&r.key).cloned() else {
                            continue;
                        };
                        // Not typed (his draft in the box): it stays, for the next tick.
                        if session.type_command(&talk::typed(&d)) {
                            inner.talks.book.delivered(d.id);
                            inner.mail.last.insert(r.key.clone(), t);
                            typed.insert(r.key.clone());
                            changed = true;
                            eprintln!("argosd: conversa entregue a {}", r.number);
                        }
                    }
                    Route::Wait => {}
                    Route::Wake => {
                        let Some(r) = row else { continue };
                        let tried = inner.mail.tried.get(&r.key).copied();
                        if !inner.opens_wait()
                            && !wake.contains(&r.key)
                            && mail::wakes(r.asleep, inner.waves.queued(&r.key), tried, t, again)
                        {
                            inner.mail.tried.insert(r.key.clone(), t);
                            eprintln!("argosd: conversa para {} acorda a linha", r.number);
                            wake.push(r.key.clone());
                        }
                    }
                    Route::ToCentral => {
                        inner.talks.book.to_central(d.id, &labels, t);
                        changed = true;
                        eprintln!("argosd: conversa de uma linha fechada volta à central");
                    }
                    Route::Drop => {
                        changed |= inner.talks.book.drop_delivery(d.id);
                    }
                }
            }
            if changed {
                inner.talks.save(&self.paths.home);
            }
        }
        if !wake.is_empty() {
            self.queue_resumes(wake);
        }
    }
}
