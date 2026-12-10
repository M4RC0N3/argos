//! The company of each profile, in argosd. The structure is the perfis'
//! `~/.config/perfis/empresa.json`, read when asked; which post a session is a task of is the
//! registry's `post`. The log names the row and the post only.

use crate::platform::Conn;
use std::collections::BTreeMap;
use std::fs;

use argos_core::company::{self, Company, Row};
use argos_core::profile::ProfileTable;
use argos_core::proto::{self, Message};

use crate::server::{Client, Daemon, now};
use crate::session::lock;
use crate::terminal::{self, Credentials};

/// A program that is not the window asked to hang a session on a post.
pub const NOT_THE_WINDOW: &str = "Só a janela do Argos mexe nos postos da empresa.";

/// A post no sector or service of the session's profile has.
pub const NO_SUCH_POST: &str = "Esse posto não existe na empresa deste perfil.";

/// The session is not on the rail.
pub const NO_SUCH_SESSION: &str = "Essa sessão não existe mais.";

/// A request that says it comes from a session (`by`), from a process outside it, or from a
/// session whose conversation went to Claude Code's background.
pub const NOT_FROM_INSIDE: &str = "Só uma sessão do Argos muda a empresa, e de dentro dela.";

impl Daemon {
    /// The company of `profile`, as the perfis file says it now: none with no file or no such
    /// profile in it; an error for a file that does not read.
    fn company_of(&self, profile: &str) -> Result<Option<Company>, String> {
        match fs::read_to_string(self.paths.user_home.join(".config/perfis/empresa.json")) {
            Ok(text) => company::from_json(&text, profile),
            Err(_) => Ok(None),
        }
    }

    pub(crate) fn table(&self) -> ProfileTable {
        self.profile_table().unwrap_or_default()
    }

    /// A `Message::Company` with the map of `profile` and the last state line of each row of it.
    pub(crate) fn company(&self, client: &Client, profile: &str) -> Result<(), String> {
        let found = self.company_of(profile)?;
        let table = self.table();
        let inner = lock(&self.inner);
        let records: Vec<_> = inner
            .registry
            .records
            .iter()
            .filter(|r| r.profile_in(&table) == profile)
            .collect();
        let rail = crate::pending_store::rail(&inner.registry.records, &table);
        let mut lines = BTreeMap::new();
        for r in &records {
            if let Some(line) = inner
                .answers
                .get(&r.key)
                .and_then(|turns| turns.state.as_ref())
            {
                lines.insert(r.key.clone(), line.clone());
            }
        }
        let rows: Vec<Row> = records
            .iter()
            .map(|r| {
                let open = r.closed_at.is_none();
                let said = inner.activity.get(&r.key);
                Row {
                    key: &r.key,
                    name: &r.name,
                    open,
                    post: r.post.as_deref(),
                    activity: open.then(|| {
                        said.map(|(a, _)| *a)
                            .unwrap_or_else(|| self.no_record(&inner, &r.key))
                    }),
                    fell: open
                        && said.is_some_and(|(a, why)| company::fell(Some(*a), why.as_deref())),
                    line: lines.get(&r.key),
                    pending: inner.pending.count_in(&r.key, rail.rail()) as u32,
                    born: open.then(|| inner.born.get(&r.key).copied()).flatten(),
                }
            })
            .collect();
        let view = found.map(|c| company::view(&c, &rows, now()));
        drop(rows);
        client.push(
            proto::encode(&Message::Company {
                profile: profile.to_string(),
                company: view,
                lines,
                on: self.powered(profile),
            })
            .into(),
        );
        Ok(())
    }

    /// Hangs `key` on `post`, or takes it off its post, on a post of the session's own profile.
    /// With no `by`, the window only. With `by`, the session `by` asks from inside itself, for a
    /// session of its own profile, and the company's rule (`company::may_assign`) says whether it
    /// may.
    pub(crate) fn company_assign(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        key: &str,
        post: Option<String>,
        by: Option<&str>,
    ) -> Result<(), String> {
        let asker = match by {
            None => {
                terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
                None
            }
            Some(by) => Some(self.asker(client, asked.fd, by)?),
        };
        let table = self.table();
        let (cwd, name, central, held) = {
            let inner = lock(&self.inner);
            let r = inner.registry.get(key).ok_or(NO_SUCH_SESSION)?;
            (
                r.cwd.clone(),
                r.name.clone(),
                self.is_central(&table, r),
                r.post.clone(),
            )
        };
        let profile = lock(&self.inner)
            .registry
            .get(key)
            .map_or_else(|| table.of(&cwd), |r| r.profile_in(&table))
            .to_string();
        let found = self.company_of(&profile)?;
        if let Some(post) = &post
            && !found.as_ref().is_some_and(|c| has_post(c, post))
        {
            return Err(NO_SUCH_POST.into());
        }
        if let Some(asker) = &asker {
            // Another profile's session is, from here, one that is not on the rail.
            if asker.profile != profile {
                return Err(NO_SUCH_SESSION.into());
            }
            let Some(found) = &found else {
                return Err(NO_SUCH_POST.into());
            };
            let from = company::place_of(found, central, &name, held.as_deref());
            let who = company::Asker {
                central: asker.central,
                name: &asker.name,
            };
            if let Err(why) = company::may_assign(found, &who, &from, post.as_deref()) {
                eprintln!("argosd: empresa recusada {}", asker.key);
                return Err(why);
            }
        }
        self.hang(&mut lock(&self.inner), key, post);
        Ok(())
    }

    /// The session `by` speaking from inside itself: on the rail, open, not followed into Claude
    /// Code's background, and the other end of `client` a process of its tree.
    pub(crate) fn asker(&self, client: &Client, fd: Conn<'_>, by: &str) -> Result<Caller, String> {
        self.inside(client, fd, by).map_err(|key| {
            eprintln!("argosd: empresa recusada {}", key.as_deref().unwrap_or("-"));
            NOT_FROM_INSIDE.to_string()
        })
    }

    /// The session `by` speaking from inside itself, as `asker` reads it; else the key of the row
    /// that was named, when it is on the rail, for the log.
    pub(crate) fn inside(
        &self,
        client: &Client,
        fd: Conn<'_>,
        by: &str,
    ) -> Result<Caller, Option<String>> {
        let table = self.table();
        let found = {
            let inner = lock(&self.inner);
            inner
                .registry
                .get(by)
                .filter(|r| r.closed_at.is_none() && !inner.forked.contains(by))
                .map(|r| Caller {
                    key: r.key.clone(),
                    name: r.name.clone(),
                    profile: r.profile_in(&table).to_string(),
                    central: self.is_central(&table, r),
                })
        };
        match found {
            Some(caller) if self.speaks_for(client, fd, by) && !self.under_a_worker(client, by) => {
                Ok(caller)
            }
            Some(caller) => Err(Some(caller.key)),
            None => Err(None),
        }
    }

    /// Whether a new row may take `name`: a row with a post's name is the post's occupant,
    /// and filling a post is his, from the window (the map's "a contratar"), never a program's or a
    /// session's (decision E). argosd's own Ligar and morning renewal open the post rows without
    /// this way (`open_post`).
    pub(crate) fn may_take_name(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        name: &str,
    ) -> Result<(), String> {
        // Any profile's: the name is one on the whole rail, whatever folder the row is in
        // (security review of #130).
        let Some(text) = self.posts_text() else {
            return Ok(());
        };
        if !company::is_post_anywhere(&text, name) || terminal::the_window(client, asked).is_ok() {
            return Ok(());
        }
        eprintln!("argosd: nome de posto recusado {name}");
        Err(company::post_name_refused(name))
    }

    /// The perfis company file as it reads now, or, while it does not read, the last text of it
    /// that read well in this life of argosd: a row made with a post's name while the file is
    /// broken would become the occupant once it reads again (review of #130). None only with no
    /// good read since argosd started.
    pub(crate) fn posts_text(&self) -> Option<String> {
        let now = fs::read_to_string(self.paths.user_home.join(".config/perfis/empresa.json"))
            .ok()
            .filter(|text| company::reads_well(text));
        let mut inner = lock(&self.inner);
        match now {
            Some(text) => {
                inner.company_good = Some(text.clone());
                Some(text)
            }
            None => inner.company_good.clone(),
        }
    }

    /// `key` was opened by `by`: a task of the post `by` holds, or of the post `by` is a task of.
    /// A caller of no post leaves it on the bench.
    pub(crate) fn company_hang(&self, key: &str, by: &str) -> Result<(), String> {
        let (caller_name, caller_post, cwd) = {
            let inner = lock(&self.inner);
            if inner.registry.get(key).is_none() {
                return Err(NO_SUCH_SESSION.into());
            }
            let caller = inner.registry.get(by).ok_or(NO_SUCH_SESSION)?;
            (caller.name.clone(), caller.post.clone(), caller.cwd.clone())
        };
        let table = self.table();
        let profile = lock(&self.inner)
            .registry
            .get(by)
            .map_or_else(|| table.of(&cwd), |r| r.profile_in(&table))
            .to_string();
        let Some(found) = self.company_of(&profile)? else {
            return Ok(());
        };
        let post = if has_post(&found, &caller_name) {
            Some(caller_name)
        } else {
            caller_post.filter(|p| has_post(&found, p))
        };
        let mut inner = lock(&self.inner);
        if post.is_some()
            && inner
                .registry
                .get(key)
                .ok_or(NO_SUCH_SESSION)?
                .post
                .is_none()
        {
            self.hang(&mut inner, key, post);
        }
        Ok(())
    }

    fn hang(&self, inner: &mut crate::server::Inner, key: &str, post: Option<String>) {
        let said = post.clone().unwrap_or_else(|| "-".into());
        if inner.registry.set_post(key, post) {
            eprintln!("argosd: posto {key} {said}");
            self.changed(inner);
        }
    }
}

impl Daemon {
    /// Whether a Claude Code background worker (a `replPid` of a roster) is the other end of
    /// `client`, or sits between it and the session `key`. A background daemon born inside the
    /// session runs its workers there, each with the `ARGOS_SESSION` of the session that started
    /// it, whatever conversation it runs, another row's included (review of #129): such a caller
    /// is not the session.
    fn under_a_worker(&self, client: &Client, key: &str) -> bool {
        let Some(origin) = client.origin.as_ref() else {
            return false;
        };
        let session = lock(&self.inner).sessions.get(key).and_then(|s| s.pid());
        let sender = origin.pid();
        let mut path = vec![sender];
        path.extend(
            crate::procs::ancestors_of(sender)
                .into_iter()
                .take_while(|p| Some(*p) != session),
        );
        let workers: Vec<u32> = self
            .roster_paths()
            .iter()
            .filter_map(|roster| fs::read_to_string(roster).ok())
            .flat_map(|text| argos_core::background::workers(&text))
            .collect();
        path.iter().any(|p| workers.contains(p))
    }
}

/// A session that asks to change the company, as argosd read it.
pub(crate) struct Caller {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) profile: String,
    pub(crate) central: bool,
}

fn has_post(c: &Company, name: &str) -> bool {
    c.sectors
        .iter()
        .flat_map(|s| s.posts.iter())
        .chain(c.services.iter())
        .any(|p| p.name == name)
}
