//! The messages for a sleeping session, on disk: `home/mail.json`, private, replaced whole on
//! every change, like the fronts. The rule is `argos_core::mail`. A message is kept, the row is
//! woken through the waves, and at a Janus tick the message is typed once the row rests with an
//! empty box; it leaves the file only once typed. The log says the row and what happened, never
//! the text.

use crate::platform::Conn;
use crate::platform::PrivateMode;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use argos_core::janus::Activity;
use argos_core::mail::{self, Mailbox};
use argos_core::registry::RegistryError;

use crate::company_store::Caller;
use crate::server::{Client, Daemon, Inner, now};
use crate::session::lock;

#[derive(Default)]
pub(crate) struct Mail {
    pub(crate) mailbox: Mailbox,
    /// Whether `mail.json` may be written: not when it was there and could not be read.
    writable: bool,
    /// When a message was last typed into each row (Unix seconds); the talks between profiles
    /// share it, so a row gets one text per turn from either.
    pub(crate) last: HashMap<String, i64>,
    /// When each sleeping row with a message was last put in the queue of the waves for it.
    pub(crate) tried: HashMap<String, i64>,
}

fn path(home: &Path) -> PathBuf {
    home.join("mail.json")
}

impl Mail {
    /// From `home`: empty and writable with no file; one that does not read is set aside as
    /// `mail.json.bad-<unix>`; one that cannot be read stays and is never written over.
    pub(crate) fn load(home: &Path, now: i64) -> Mail {
        let file = path(home);
        let text = match fs::read(&file) {
            Ok(bytes) => String::from_utf8(bytes).map_err(|e| e.to_string()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Mail {
                    writable: true,
                    ..Mail::default()
                };
            }
            Err(e) => {
                eprintln!("argosd: os recados não abriram ({e}); o arquivo fica onde está");
                return Mail::default();
            }
        };
        match text.and_then(|t| Mailbox::from_json(&t)) {
            Ok(mailbox) => Mail {
                mailbox,
                writable: true,
                ..Mail::default()
            },
            Err(_) => {
                let aside = home.join(format!("mail.json.bad-{now}"));
                let writable = fs::rename(&file, &aside).is_ok();
                if writable {
                    eprintln!(
                        "argosd: os recados não leram; ficaram em {}",
                        aside.display()
                    );
                } else {
                    eprintln!("argosd: os recados não leram e não saíram do lugar");
                }
                Mail {
                    writable,
                    ..Mail::default()
                }
            }
        }
    }

    pub(crate) fn save(&self, home: &Path) {
        if !self.writable {
            return;
        }
        let write = || -> io::Result<()> {
            let tmp = home.join("mail.json.tmp");
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .private_mode(0o600)
                .open(&tmp)?;
            file.write_all(self.mailbox.to_json().as_bytes())?;
            file.sync_all()?;
            drop(file);
            crate::platform::set_mode(&tmp, 0o600)?;
            fs::rename(&tmp, path(home))?;
            crate::platform::sync_dir(home)
        };
        if let Err(e) = write() {
            eprintln!("argosd: os recados não foram gravados ({e})");
        }
    }

    /// At start: the messages of a row no longer on the rail (its record went while argosd was
    /// not there to forget them) leave, and the log says how many.
    pub(crate) fn keep_rows_of(&mut self, home: &Path, registry: &argos_core::registry::Registry) {
        let mut gone = 0;
        // Every row with anything kept, a reminder not due yet too: `forget` keeps reminders.
        for key in self.mailbox.rows(i64::MAX) {
            if registry.get(&key).is_none() {
                gone += self.mailbox.forget(&key);
            }
        }
        if gone > 0 {
            eprintln!("argosd: {gone} recado(s) de linhas fora do trilho saíram ao subir");
            self.save(home);
        }
    }

    /// Whether a message waits for the row at `now`: a row with one does not sleep. A reminder
    /// counts from its time, so one set for tomorrow keeps no row awake.
    pub(crate) fn waits_for(&self, key: &str, now: i64) -> bool {
        self.mailbox.first_for(key, now).is_some()
    }
}

impl Daemon {
    /// The session `by`, speaking from inside itself, and the row `to` of its own profile it
    /// reaches (review of #145): the sender is read from the rail, never from the request.
    pub(crate) fn reaching(
        &self,
        client: &Client,
        fd: Conn<'_>,
        to: &str,
        by: &str,
    ) -> Result<Caller, String> {
        let sender = self.inside(client, fd, by).map_err(|key| {
            eprintln!("argosd: recado recusado {}", key.as_deref().unwrap_or("-"));
            mail::NOT_INSIDE.to_string()
        })?;
        let table = self.table();
        let theirs = lock(&self.inner)
            .registry
            .get(to)
            .map(|r| r.profile_in(&table).to_string())
            .ok_or_else(|| RegistryError::Unknown.message().to_string())?;
        mail::may_reach(&sender.profile, &theirs)?;
        Ok(sender)
    }

    /// A message for a sleeping row of its profile, from the session `by`, which signs it: kept,
    /// and the row woken. A row awake, or closed and not asleep, is refused, so two paths never
    /// both deliver.
    pub(crate) fn send(
        &self,
        client: &Client,
        fd: Conn<'_>,
        to: &str,
        by: &str,
        text: &str,
    ) -> Result<(), String> {
        let from = self.reaching(client, fd, to, by)?.name;
        let from = from.as_str();
        let wake = {
            let mut inner = lock(&self.inner);
            let r = inner
                .registry
                .get(to)
                .cloned()
                .ok_or_else(|| RegistryError::Unknown.message().to_string())?;
            // A paused row takes its messages too: the resume brings it back, and they wait.
            let paused = inner.is_paused(to);
            if !paused {
                mail::accepts(
                    r.closed_at.is_none(),
                    r.asleep,
                    inner.waves.queued(to),
                    inner.mail.mailbox.count_for(to, now()),
                )?;
            }
            inner.mail.mailbox.push(to, from, text, now())?;
            inner.mail.save(&self.paths.home);
            eprintln!("argosd: recado para {} guardado", r.number);
            // Woken only when asleep and not on its way already; a pause wakes nobody, nor a
            // drain: the message waits, and the wake for mail takes it after the restart.
            !paused && !inner.drain_holds() && r.asleep && !inner.waves.queued(to)
        };
        if wake {
            self.queue_resumes(vec![to.to_string()]);
        }
        Ok(())
    }

    /// At a Janus tick: every sleeping row with a message waiting goes into the queue of the waves
    /// (`mail::wakes`), whatever took it out of it: a restart, which empties the queue, a resume that
    /// failed. A row that did not open waits `mail_wake_again_secs` for the next try.
    pub(crate) fn wake_for_mail(&self) {
        let t = now();
        let again = self.paths.mail_wake_again_secs;
        let wake: Vec<String> = {
            let mut inner = lock(&self.inner);
            if inner.mail.mailbox.is_empty() || inner.opens_wait() {
                return;
            }
            let rows: Vec<String> = inner
                .mail
                .mailbox
                .rows(t)
                .into_iter()
                .filter(|key| {
                    let asleep = inner.registry.get(key).is_some_and(|r| r.asleep);
                    let queued = inner.waves.queued(key);
                    let tried = inner.mail.tried.get(key).copied();
                    mail::wakes(asleep, queued, tried, t, again)
                })
                .collect();
            for key in &rows {
                inner.mail.tried.insert(key.clone(), t);
                if let Some(r) = inner.registry.get(key) {
                    eprintln!("argosd: recado para {} acorda a linha", r.number);
                }
            }
            rows
        };
        if !wake.is_empty() {
            self.queue_resumes(wake);
        }
    }

    /// At a Janus tick: the oldest message of each awake row that rests with an empty box is typed,
    /// one per row and per turn.
    pub(crate) fn deliver_mail(&self) {
        let mut inner = lock(&self.inner);
        if inner.mail.mailbox.is_empty() {
            return;
        }
        let t = now();
        for key in inner.mail.mailbox.rows(t) {
            let Some(session) = inner.sessions.get(&key).cloned() else {
                continue;
            };
            // Nothing is typed into a stopped process.
            if inner.is_paused(&key) {
                continue;
            }
            let open = inner
                .registry
                .get(&key)
                .is_some_and(|r| r.closed_at.is_none());
            let idle = matches!(inner.activity.get(&key), Some((Activity::Idle, _)));
            let since = inner.since.get(&key).copied();
            let last = inner.mail.last.get(&key).copied();
            if !open || !session.is_open() || !mail::ready(idle, since, last, t) {
                continue;
            }
            let Some(letter) = inner.mail.mailbox.first_for(&key, t).cloned() else {
                continue;
            };
            // Not typed (his draft in the box): it stays first, for the next tick.
            if session.type_command(&mail::typed(&letter)) {
                inner.mail.mailbox.delivered(letter.id);
                inner.mail.last.insert(key.clone(), t);
                inner.mail.save(&self.paths.home);
                if let Some(r) = inner.registry.get(&key) {
                    eprintln!("argosd: recado para {} entregue", r.number);
                }
            }
        }
    }

    /// A reminder for a row of its profile, from the session `by`, which signs it, due at `due`:
    /// kept with the row's folder, for an awake row too (unlike a message), within the time
    /// `mail::due_ok` takes and the client rule of `mail::remind_pair`.
    pub(crate) fn remind(
        &self,
        client: &Client,
        fd: Conn<'_>,
        to: &str,
        by: &str,
        text: &str,
        due: i64,
    ) -> Result<(), String> {
        let sender = self.reaching(client, fd, to, by)?;
        let t = now();
        mail::due_ok(due, t)?;
        mail::fits(&sender.name, text)?;
        let (by_cwd, to_cwd) = {
            let inner = lock(&self.inner);
            let cwd = |key: &str| {
                inner
                    .registry
                    .get(key)
                    .map(|r| r.cwd.clone())
                    .ok_or_else(|| RegistryError::Unknown.message().to_string())
            };
            (cwd(&sender.key)?, cwd(to)?)
        };
        // By their real paths, read from the disk with the lock let go: a row opened through a
        // link into a client's folder is that client's, and a `..` is read away.
        let (by_real, to_real) = (real_or_nearest(&by_cwd), real_or_nearest(&to_cwd));
        mail::remind_pair(&by_real, &to_real)?;
        let mut inner = lock(&self.inner);
        // The row may have left the rail meanwhile: one that is not there takes nothing.
        let r = inner
            .registry
            .get(to)
            .cloned()
            .ok_or_else(|| RegistryError::Unknown.message().to_string())?;
        inner
            .mail
            .mailbox
            .remind(to, &sender.name, text, t, due, &to_real)?;
        inner.mail.save(&self.paths.home);
        eprintln!("argosd: lembrete para {} guardado", r.number);
        Ok(())
    }

    /// At a Janus tick: each reminder due for a row that is closed and not asleep, or gone from
    /// the rail (`mail::way`), opens a new session in its folder, the nearest one still there in
    /// his home, named after its row (or the folder) with a free number, the reminder its first
    /// prompt. One that cannot open leaves, with why in the log, so no tick tries it again.
    pub(crate) fn open_for_reminders(&self) {
        let t = now();
        let home = self.paths.user_home.display().to_string();
        let real_home = crate::server::real_dir(&home);
        // One a tick: reminders that came due together (the Mac was off) open one after the
        // other, never all in the same instant.
        let (due, mut names) = {
            let inner = lock(&self.inner);
            if inner.mail.mailbox.is_empty() || inner.opens_wait() {
                return;
            }
            let due: Vec<(mail::Letter, Option<String>)> = inner
                .mail
                .mailbox
                .reminders_due(t)
                .into_iter()
                .filter_map(|l| {
                    let row = inner.registry.get(&l.to);
                    let way = mail::way(
                        row.is_some(),
                        row.is_some_and(|r| r.closed_at.is_none()),
                        row.is_some_and(|r| r.asleep),
                        inner.waves.queued(&l.to),
                    );
                    (way == mail::Way::Open).then(|| (l.clone(), row.map(|r| r.name.clone())))
                })
                .take(1)
                .collect();
            let names: Vec<String> = inner
                .registry
                .records
                .iter()
                .map(|r| r.name.clone())
                .collect();
            (due, names)
        };
        for (letter, row_name) in due {
            // A folder there whose real path is of its own client: a link out of it is not.
            let is_dir = |p: &str| {
                crate::server::real_dir(p).is_some_and(|real| mail::same_client(&real, p))
            };
            let folder = letter.folder.as_deref().unwrap_or("");
            let home = mail::home_of(folder, &home, real_home.as_deref());
            let opened = mail::open_folder(folder, home, &is_dir)
                .ok_or_else(|| "a pasta não existe mais".to_string())
                .and_then(|folder| {
                    // The folder's suggestion is for him to finish: its last hyphen goes; the
                    // home itself suggests nothing, and the session is a `lembrete`.
                    let base = row_name.clone().unwrap_or_else(|| {
                        let s = argos_core::name::suggest_name(&folder, home);
                        match s.trim_end_matches('-') {
                            "" => "lembrete".to_string(),
                            base => base.to_string(),
                        }
                    });
                    let name = argos_core::name::free_name(&base, |n| names.iter().any(|t| t == n))
                        .ok_or_else(|| "o trilho está cheio".to_string())?;
                    self.create(
                        &name,
                        &folder,
                        None,
                        Some(&mail::opening(&letter)),
                        &[],
                        false,
                        None,
                        None,
                    )
                    .map(|key| (name, key))
                });
            let mut inner = lock(&self.inner);
            inner.mail.mailbox.delivered(letter.id);
            inner.mail.save(&self.paths.home);
            match opened {
                Ok((name, key)) => {
                    names.push(name);
                    let number = inner.registry.get(&key).map_or(0, |r| r.number);
                    eprintln!("argosd: lembrete {} abriu a sessão {number}", letter.id);
                }
                Err(why) => eprintln!("argosd: lembrete {} não abriu ({why}) e saiu", letter.id),
            }
        }
    }

    /// A row left the rail: its messages go with it, and the log says how many.
    pub(crate) fn mail_forget(&self, inner: &mut Inner, key: &str) -> usize {
        inner.mail.last.remove(key);
        inner.mail.tried.remove(key);
        let gone = inner.mail.mailbox.forget(key);
        if gone > 0 {
            eprintln!("argosd: {gone} recado(s) de {key} saíram com a linha");
            inner.mail.save(&self.paths.home);
        }
        gone
    }
}

/// A folder's real path (`real_dir`), or, when it is gone, its nearest folder above that is
/// there, real, with the rest of the path after it; `.` and `..` read away first.
pub(crate) fn real_or_nearest(folder: &str) -> String {
    let folder = mail::lexical(folder);
    let path = Path::new(&folder);
    for above in path.ancestors() {
        if let Some(real) = crate::server::real_dir(&above.display().to_string()) {
            let rest = path.strip_prefix(above).unwrap_or(Path::new(""));
            if rest.as_os_str().is_empty() {
                return real;
            }
            return Path::new(&real).join(rest).display().to_string();
        }
    }
    folder
}
