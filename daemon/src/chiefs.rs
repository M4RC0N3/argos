//! The chiefs (the per-sector switch he approved on 24/11). Which sectors are on is
//! `~/.argos/empresa.json` (`0600`), a profile's sector ids, changed only by `company_power` from
//! the window. A sector turned on opens its chief: the session named for the sector's chief post,
//! in the sector's first folder, with its role's model and effort (`company::cargo`) and
//! `company::wake_chief`, never `CLAUDE_CENTRAL`; its role reaches it by the perfis' post hook, as
//! any post's. Turned off, the chief is told `CLOSE_CHIEF`, and once it rests after that turn the
//! argosd types `/exit` (a model cannot type it to itself); one that does not close within
//! `EXIT_WAIT` is hung up. No other session closes. In the morning a post's occupant is reborn with
//! a new conversation, as the central is (`renew_centrals`). The log names the post and the sector
//! only.

use crate::platform::PrivateMode;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use argos_core::company::{self, CHIEF, CLOSE_CHIEF, Company, WAKE_POST};
use argos_core::confirm::{Opening, Seat};
use argos_core::janus::Activity;
use argos_core::launch::Launch;

use crate::server::{Client, Daemon, Inner, now, real_dir};
use crate::session::lock;
use crate::terminal::{self, Credentials};

/// A program that is not the window asked to turn a sector on or off.
pub const NOT_THE_WINDOW: &str = "Só a janela do Argos liga e desliga a empresa.";
/// A sector the profile's company does not have.
pub const NO_SUCH_SECTOR: &str = "Esse setor não existe na empresa deste perfil.";

/// How long a chief told `/exit` may take to close before it is hung up.
const EXIT_WAIT: i64 = 30;

/// Where a chief told to close is: the message not typed yet (its box was not empty), typed at
/// that time, or `/exit` typed at that time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Closing {
    Tell,
    Told(i64),
    Exited(i64),
}

/// A sector's post, by its occupant's name.
pub(crate) struct Occupant {
    pub(crate) profile: String,
    pub(crate) role: String,
    pub(crate) sector: String,
    pub(crate) label: String,
    /// The sector's folders, where the occupant opens (`company::post_folder`).
    pub(crate) folders: Vec<String>,
}

/// A sector's chief as the argosd opens it.
struct Chief {
    name: String,
    folder: String,
    folders: Vec<String>,
    label: String,
}

fn power_path(home: &Path) -> PathBuf {
    home.join("empresa.json")
}

/// The sectors that are on, by profile. A file that does not read is no sector on.
pub fn read_power(home: &Path) -> BTreeMap<String, BTreeSet<String>> {
    try_read_power(home).unwrap_or_default()
}

/// The sectors that are on, by profile: no file is none on, and a file that does not read is
/// None, for whoever must not take it as every sector off (the chiefs waiting in the queue).
pub fn try_read_power(home: &Path) -> Option<BTreeMap<String, BTreeSet<String>>> {
    match fs::read_to_string(power_path(home)) {
        Ok(text) => serde_json::from_str(&text).ok(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(BTreeMap::new()),
        Err(_) => None,
    }
}

/// Writes them with `0600`, on the disk before they replace the file.
fn save_power(home: &Path, power: &BTreeMap<String, BTreeSet<String>>) -> io::Result<()> {
    let tmp = home.join("empresa.json.tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .private_mode(0o600)
        .open(&tmp)?;
    let text = serde_json::to_string(power).map_err(io::Error::other)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    crate::platform::set_mode(&tmp, 0o600)?;
    fs::rename(&tmp, power_path(home))?;
    crate::platform::sync_dir(home)
}

impl Daemon {
    fn company_text(&self) -> Option<String> {
        fs::read_to_string(self.paths.user_home.join(".config/perfis/empresa.json")).ok()
    }

    fn company_named(&self, text: &str, profile: &str) -> Result<Option<Company>, String> {
        company::from_json(text, profile)
    }

    /// The sectors of `profile` that are on, for the map.
    pub(crate) fn powered(&self, profile: &str) -> Vec<String> {
        read_power(&self.paths.home)
            .remove(profile)
            .map(|s| s.into_iter().collect())
            .unwrap_or_default()
    }

    /// Turns a sector on or off: the window only, and a sector of the profile's company.
    pub(crate) fn company_power(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        profile: &str,
        sector: &str,
        on: bool,
    ) -> Result<(), String> {
        terminal::the_window(client, asked).map_err(|_| NOT_THE_WINDOW.to_string())?;
        self.power(profile, sector, on)
    }

    /// The dialog that asks his ok to turn `sector` of `profile` on or off: the sector's label, its
    /// chief and the folder it opens in, as he reads them.
    pub(crate) fn power_dialog(
        &self,
        profile: &str,
        sector: &str,
        on: bool,
    ) -> Result<argos_core::confirm::Dialog, String> {
        let text = self.company_text().ok_or(NO_SUCH_SECTOR)?;
        let found = self.company_named(&text, profile)?.ok_or(NO_SUCH_SECTOR)?;
        if !found.sectors.iter().any(|s| s.id == sector) {
            return Err(NO_SUCH_SECTOR.into());
        }
        let chief = Self::chief_of(&found, sector)
            .ok_or_else(|| format!("O setor {sector} não tem pasta para o chefe abrir."))?;
        let home = self.paths.user_home.display().to_string();
        Ok(argos_core::confirm::power(
            &chief.label,
            &chief.name,
            &argos_core::list::folder(&chief.folder, &home),
            on,
        ))
    }

    /// The post `post` of the profile's company, if it may be hired now, and how its occupant
    /// opens: the row with its name, as the registry holds it, is its seat (`confirm::hire_target`).
    fn hire_target(
        &self,
        profile: &str,
        post: &str,
    ) -> Result<(String, argos_core::confirm::Hire), String> {
        let text = self
            .company_text()
            .ok_or(argos_core::confirm::NO_SUCH_POST)?;
        let found = self
            .company_named(&text, profile)?
            .ok_or(argos_core::confirm::NO_SUCH_POST)?;
        let accounts = self.claude_accounts();
        let inner = lock(&self.inner);
        let seat = |name: &str| {
            inner
                .registry
                .records
                .iter()
                .find(|r| r.name == name)
                .map_or(Seat::Vacant, |r| {
                    argos_core::confirm::seat(
                        r.closed_at.is_some(),
                        r.arriving,
                        r.asleep,
                        &r.cwd,
                        r.claude_session_id.is_some(),
                        r.claude_session_id
                            .as_deref()
                            .and_then(|id| crate::transcript::written(&accounts, id)),
                    )
                })
        };
        let hire = argos_core::confirm::hire_target(&found, post, &seat, &real_dir)?;
        Ok((text, hire))
    }

    /// The dialog of hiring `post`, or why it may not be hired.
    pub(crate) fn hire_dialog(
        &self,
        profile: &str,
        post: &str,
    ) -> Result<argos_core::confirm::Dialog, String> {
        let (_, hire) = self.hire_target(profile, post)?;
        let home = self.paths.user_home.display().to_string();
        Ok(argos_core::confirm::hire(
            &hire,
            &argos_core::list::folder(&hire.folder, &home),
        ))
    }

    /// His yes to hiring `post`, checked again now: he may have hired or resumed it from the window
    /// while the ask was on his screen. A vacant post's occupant opens as the morning opens a post,
    /// with its role's model and effort and `WAKE_POST`; a closed occupant with a conversation
    /// opens as his "retomar" opens it (`resume`), and one without, as the morning, in its row.
    pub(crate) fn hire(&self, profile: &str, post: &str) -> Result<(), String> {
        let (text, hire) = self.hire_target(profile, post)?;
        if hire.opening == Opening::Resume {
            let key = lock(&self.inner)
                .registry
                .records
                .iter()
                .find(|r| r.name == hire.post)
                .map(|r| r.key.clone())
                .ok_or(argos_core::confirm::NO_SUCH_POST)?;
            self.resume(&key)?;
            eprintln!("argosd: posto {} reaberto", hire.post);
            return Ok(());
        }
        let cargo = company::cargo(&text, profile, &hire.role);
        let launch = Launch::Post {
            name: &hire.post,
            model: cargo.model.as_deref(),
            effort: cargo.effort.as_deref(),
            prompt: WAKE_POST,
        };
        let mut inner = lock(&self.inner);
        self.open_post(
            &mut inner,
            &hire.post,
            std::slice::from_ref(&hire.folder),
            &launch,
        )?;
        if hire.opening == Opening::New {
            eprintln!("argosd: posto {} contratado", hire.post);
        } else {
            eprintln!("argosd: posto {} reaberto", hire.post);
        }
        self.changed(&mut inner);
        Ok(())
    }

    /// Turns a sector of the profile's company on or off, whoever asked: the window's button, or
    /// his yes to a session's ask.
    pub(crate) fn power(&self, profile: &str, sector: &str, on: bool) -> Result<(), String> {
        let text = self.company_text().ok_or(NO_SUCH_SECTOR)?;
        let found = self.company_named(&text, profile)?.ok_or(NO_SUCH_SECTOR)?;
        if !found.sectors.iter().any(|s| s.id == sector) {
            return Err(NO_SUCH_SECTOR.into());
        }
        let mut power = read_power(&self.paths.home);
        let sectors = power.entry(profile.to_string()).or_default();
        let changed = if on {
            sectors.insert(sector.to_string())
        } else {
            sectors.remove(sector)
        };
        power.retain(|_, s| !s.is_empty());
        if changed && let Err(e) = save_power(&self.paths.home, &power) {
            eprintln!("argosd: a empresa não foi gravada ({e})");
            return Err("A empresa não foi gravada.".into());
        }
        if changed {
            eprintln!(
                "argosd: setor {sector} {}",
                if on { "ligado" } else { "desligado" }
            );
        }
        if on {
            self.open_chief(&found, sector, &text, profile)
        } else {
            self.close_chief(&found, sector);
            self.changed(&mut lock(&self.inner));
            Ok(())
        }
    }

    fn chief_of(company: &Company, sector: &str) -> Option<Chief> {
        let s = company.sectors.iter().find(|s| s.id == sector)?;
        let (_, post, folder) = company::chiefs(company, None)
            .into_iter()
            .find(|(x, _, _)| x.id == s.id)?;
        Some(Chief {
            name: post.name.clone(),
            folder,
            folders: s.folders.clone(),
            label: s.label.clone(),
        })
    }

    /// Opens a sector's chief, or leaves it as it is when it is open.
    fn open_chief(
        &self,
        company: &Company,
        sector: &str,
        text: &str,
        profile: &str,
    ) -> Result<(), String> {
        let chief = Self::chief_of(company, sector)
            .ok_or_else(|| format!("O setor {sector} não tem pasta para o chefe abrir."))?;
        let cargo = company::cargo(text, profile, CHIEF);
        let wake = company::wake_chief(&chief.label);
        let launch = Launch::Post {
            name: &chief.name,
            model: cargo.model.as_deref(),
            effort: cargo.effort.as_deref(),
            prompt: &wake,
        };
        let mut inner = lock(&self.inner);
        let mine: Vec<String> = inner
            .registry
            .records
            .iter()
            .filter(|r| r.name == chief.name)
            .map(|r| r.key.clone())
            .collect();
        inner.closing.retain(|k, _| !mine.contains(k));
        self.open_post(&mut inner, &chief.name, &chief.folders, &launch)?;
        eprintln!("argosd: chefe {} aberto", chief.name);
        self.changed(&mut inner);
        Ok(())
    }

    /// The session `name` started with `launch`, a new conversation: left as it is when open,
    /// opened again in its line when closed, or a new line in the sector's first folder. A line
    /// whose folder is outside the sector's `folders` opens in the first of them, and its record
    /// moves there (`company::post_folder`): outside them the perfis hook loads no role.
    fn open_post(
        &self,
        inner: &mut Inner,
        name: &str,
        folders: &[String],
        launch: &Launch,
    ) -> Result<(), String> {
        let found = inner
            .registry
            .records
            .iter()
            .find(|r| r.name == name)
            .map(|r| (r.key.clone(), r.closed_at.is_some(), r.cwd.clone()));
        let (key, new, was, cwd) = match found {
            Some((key, false, _)) if inner.sessions.get(&key).is_some_and(|s| s.is_open()) => {
                return Ok(());
            }
            Some((key, closed, was)) => {
                let cwd = company::post_folder(&was, folders, real_dir).to_string();
                if !Path::new(&cwd).is_dir() {
                    return Err(format!("A pasta não existe: {cwd}"));
                }
                if closed {
                    inner
                        .registry
                        .reopen(&key)
                        .map_err(|e| e.message().to_string())?;
                }
                (key, false, was, cwd)
            }
            None => {
                let Some(first) = folders.first() else {
                    return Err(format!("O posto {name} não tem pasta para abrir."));
                };
                if !Path::new(first).is_dir() {
                    return Err(format!("A pasta não existe: {first}"));
                }
                let key = uuid::Uuid::new_v4().to_string();
                inner
                    .registry
                    .add(key.clone(), name, first, now())
                    .map_err(|e| e.message().to_string())?;
                (key, true, first.clone(), first.clone())
            }
        };
        if let Err(e) = self.launch(inner, &key, launch, &cwd, false) {
            if new {
                inner.registry.records.retain(|r| r.key != key);
            } else if let Some(r) = inner.registry.records.iter_mut().find(|r| r.key == key) {
                r.closed_at = r.closed_at.or(Some(now()));
            }
            return Err(e);
        }
        if cwd != was
            && let Some(r) = inner.registry.records.iter_mut().find(|r| r.key == key)
        {
            // The conversation it held lives under the folder it left: a resume of it from here
            // would find nothing. The new one links when Janus or the plugin reports it.
            r.cwd = cwd.clone();
            r.claude_session_id = None;
            eprintln!("argosd: posto {name} mudou para a pasta do setor");
        }
        Ok(())
    }

    /// Tells a sector's chief to write the desk; the loop closes it once it rests.
    fn close_chief(&self, company: &Company, sector: &str) {
        let Some(chief) = Self::chief_of(company, sector) else {
            return;
        };
        let mut inner = lock(&self.inner);
        let Some(key) = inner
            .registry
            .records
            .iter()
            .find(|r| r.name == chief.name && r.closed_at.is_none())
            .map(|r| r.key.clone())
        else {
            return;
        };
        inner.closing.insert(key, Closing::Tell);
        drop(inner);
        self.close_chiefs();
    }

    /// Each tick: the chiefs told to close move on. A message not typed is typed when the box is
    /// empty; a chief that rests after it gets `/exit`; one that does not close is hung up.
    pub(crate) fn close_chiefs(&self) {
        let now = now();
        let mut inner = lock(&self.inner);
        // Nothing is typed into a stopped chief: the closing waits for the resume.
        if inner.closing.is_empty() || inner.pause_holds() {
            return;
        }
        let closing: Vec<(String, Closing)> =
            inner.closing.iter().map(|(k, c)| (k.clone(), *c)).collect();
        for (key, state) in closing {
            let session = inner.sessions.get(&key).cloned();
            let open = inner
                .registry
                .get(&key)
                .is_some_and(|r| r.closed_at.is_none())
                && session.as_ref().is_some_and(|s| s.is_open());
            let Some(session) = session.filter(|_| open) else {
                inner.closing.remove(&key);
                continue;
            };
            let next = match state {
                // Only to a chief at rest: typed while it works, the message waits in Claude
                // Code's queue, and the short rest between the two turns would read as the rest
                // after it (review of #123).
                Closing::Tell => (inner
                    .activity
                    .get(&key)
                    .is_some_and(|(a, _)| *a == Activity::Idle)
                    && session.type_command(CLOSE_CHIEF))
                .then_some(Closing::Told(now)),
                Closing::Told(told) => {
                    let rests = inner
                        .activity
                        .get(&key)
                        .is_some_and(|(a, _)| *a == Activity::Idle)
                        && inner.since.get(&key).is_some_and(|at| *at > told);
                    (rests && session.type_command("/exit")).then_some(Closing::Exited(now))
                }
                Closing::Exited(at) => {
                    if now - at >= EXIT_WAIT {
                        session.kill();
                    }
                    None
                }
            };
            if let Some(next) = next {
                inner.closing.insert(key, next);
            }
        }
    }

    /// At start: the chief of every sector left on goes into the queue of the `sessao` class,
    /// after the central and three starting at a time (`waves`).
    pub(crate) fn open_powered_chiefs(&self) {
        // With a pause on, a chief the pause closed comes back with the resume; with a drain,
        // with the start after the bootout.
        if lock(&self.inner).opens_wait() {
            return;
        }
        let chiefs: Vec<(String, String)> = read_power(&self.paths.home)
            .into_iter()
            .flat_map(|(profile, sectors)| sectors.into_iter().map(move |s| (profile.clone(), s)))
            .collect();
        if !chiefs.is_empty() {
            self.queue_chiefs(chiefs);
        }
    }

    /// The chief of `sector`, when the queue lets it through: read the company again, since it
    /// may have changed while the chief waited.
    pub(crate) fn open_chief_of(&self, profile: &str, sector: &str) -> Result<(), String> {
        // Turned off while it waited: it does not open. A file that does not read keeps it.
        if try_read_power(&self.paths.home)
            .is_some_and(|power| !power.get(profile).is_some_and(|on| on.contains(sector)))
        {
            return Err(format!("O setor {sector} foi desligado."));
        }
        let text = self.company_text().ok_or(NO_SUCH_SECTOR)?;
        let found = self.company_named(&text, profile)?.ok_or(NO_SUCH_SECTOR)?;
        self.open_chief(&found, sector, &text, profile)
            .inspect_err(|e| {
                eprintln!("argosd: o chefe do setor {sector} não abriu ({e})");
            })
    }

    /// The posts of every profile's company by occupant name: its profile, its role and its
    /// sector's label. Services are not here: only a sector's posts are reborn in the morning.
    pub(crate) fn occupants(&self) -> BTreeMap<String, Occupant> {
        let mut out = BTreeMap::new();
        let Some(text) = self.company_text() else {
            return out;
        };
        let Ok(file) = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(&text) else {
            return out;
        };
        for profile in file.keys() {
            let Ok(Some(found)) = self.company_named(&text, profile) else {
                continue;
            };
            for s in &found.sectors {
                for p in &s.posts {
                    out.insert(
                        p.name.clone(),
                        Occupant {
                            profile: profile.clone(),
                            role: p.role.clone(),
                            sector: s.id.clone(),
                            label: s.label.clone(),
                            folders: s.folders.clone(),
                        },
                    );
                }
            }
        }
        out
    }

    /// A post's occupant, reborn in its line with a new conversation: its role's model and
    /// effort, and the chief's wake or `WAKE_POST`.
    pub(crate) fn reopen_post(&self, key: &str) {
        let Some(text) = self.company_text() else {
            return;
        };
        let name = {
            let inner = lock(&self.inner);
            match inner.registry.get(key) {
                Some(r) => r.name.clone(),
                None => return,
            }
        };
        let Some(Occupant {
            profile,
            role,
            sector,
            label,
            folders,
        }) = self.occupants().remove(&name)
        else {
            return;
        };
        // A chief whose sector was turned off while it gave way stays closed (review of #123).
        if role == CHIEF && !self.powered(&profile).contains(&sector) {
            return;
        }
        let cargo = company::cargo(&text, &profile, &role);
        let wake = if role == CHIEF {
            company::wake_chief(&label)
        } else {
            WAKE_POST.to_string()
        };
        let launch = Launch::Post {
            name: &name,
            model: cargo.model.as_deref(),
            effort: cargo.effort.as_deref(),
            prompt: &wake,
        };
        let mut inner = lock(&self.inner);
        match self.open_post(&mut inner, &name, &folders, &launch) {
            Ok(()) => eprintln!("argosd: posto {name} renasceu: é outro dia"),
            Err(e) => eprintln!("argosd: o posto {name} não renasceu ({e})"),
        }
        self.changed(&mut inner);
    }
}
