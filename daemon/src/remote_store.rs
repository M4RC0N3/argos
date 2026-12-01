//! His phone turns a sector on or off with a passkey. The keys live in `home/remote-keys.json`,
//! private and replaced whole, like the fronts. A key enters only with his yes in the window, after
//! he compares the 6-digit code with the phone; a sector changes only with his yes in the window or
//! a phone signature that `argos_core::remote::verify` checks. The phone's asks take their own turn
//! (`confirm_store::Turn::Phone`) and their own limit. The log never carries a challenge, a
//! signature, a client data or a key.

use crate::platform::PrivateMode;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use argos_core::proto::{self, CompanyAction, Message};
use argos_core::remote::{self, Assertion, Challenges, Config, Key, Keys, Rate, Refusal};

use crate::confirm_store::{Asked, End, Opening, Turn};
use crate::server::{Client, Daemon, Inner, now};
use crate::session::lock;
use crate::terminal::{self, Credentials};

/// The phone's state in this life of argosd: the keys on file, whether the file may be written,
/// the challenges handed out for a key, and its count of asks.
#[derive(Default)]
pub(crate) struct Remote {
    keys: Keys,
    writable: bool,
    challenges: Challenges,
    rate: Rate,
}

impl Remote {
    pub(crate) fn load(home: &Path, now: i64) -> Remote {
        let (keys, writable) = load(home, now);
        Remote {
            keys,
            writable,
            ..Remote::default()
        }
    }
}

fn path(home: &Path) -> PathBuf {
    home.join("remote-keys.json")
}

/// The keys in `home`, and whether the file may be written back: none and writable with no file;
/// a file that does not read is set aside as `remote-keys.json.bad-<unix>`; one that cannot be
/// opened stays where it is and is never written over.
pub fn load(home: &Path, now: i64) -> (Keys, bool) {
    let file = path(home);
    let text = match fs::read(&file) {
        Ok(bytes) => String::from_utf8(bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return (Keys::default(), true),
        Err(e) => {
            eprintln!("argosd: as chaves do celular não abriram ({e}); o arquivo fica onde está");
            return (Keys::default(), false);
        }
    };
    match text.and_then(|t| Keys::from_json(&t)) {
        Ok(keys) => (keys, true),
        Err(_) => {
            let aside = home.join(format!("remote-keys.json.bad-{now}"));
            match fs::rename(&file, &aside) {
                Ok(()) => {
                    eprintln!(
                        "argosd: as chaves do celular não leram; ficaram em {}",
                        aside.display()
                    );
                    (Keys::default(), true)
                }
                Err(e) => {
                    eprintln!("argosd: as chaves do celular não leram e não saíram do lugar ({e})");
                    (Keys::default(), false)
                }
            }
        }
    }
}

/// Writes the keys with `0600`, on the disk before they replace `remote-keys.json`.
pub fn save(home: &Path, keys: &Keys) -> io::Result<()> {
    let tmp = home.join("remote-keys.json.tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .private_mode(0o600)
        .open(&tmp)?;
    file.write_all(keys.to_json().as_bytes())?;
    file.sync_all()?;
    drop(file);
    crate::platform::set_mode(&tmp, 0o600)?;
    fs::rename(&tmp, path(home))?;
    crate::platform::sync_dir(home)
}

/// 32 bytes from the system's generator.
fn random() -> Result<[u8; 32], String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| remote::NO_RANDOM.to_string())?;
    Ok(bytes)
}

impl Daemon {
    fn remote_config(&self) -> Result<Config, String> {
        self.paths
            .remote
            .clone()
            .ok_or_else(|| remote::NOT_CONFIGURED.into())
    }

    /// Writes the keys, when the file may be written.
    fn remote_keys_write(&self, inner: &Inner) -> io::Result<()> {
        if !inner.remote.writable {
            return Err(io::Error::other("o arquivo das chaves não leu"));
        }
        save(&self.paths.home, &inner.remote.keys)
    }

    /// The phone's keys, never the keys themselves: whether the phone is configured, and each
    /// key's id, when it was saved and its label. Any client.
    pub(crate) fn remote_keys(&self, client: &Client, id: u64) {
        let keys = lock(&self.inner).remote.keys.views();
        client.push(
            proto::encode(&Message::RemoteKeys {
                configured: self.paths.remote.is_some(),
                keys,
            })
            .into(),
        );
        client.reply(id, Ok(None));
    }

    /// A challenge for the phone to create a passkey with, used once and alive 120 s. Any client.
    pub(crate) fn remote_key_challenge(&self, client: &Client, id: u64) {
        let result = self.remote_config().and_then(|config| {
            let random = random()?;
            let challenge = lock(&self.inner).remote.challenges.issue(&random, now());
            client.push(
                proto::encode(&Message::RemoteChallenge {
                    challenge,
                    user: config.user(),
                    rp_id: config.rp_id,
                })
                .into(),
            );
            Ok(None)
        });
        client.reply(id, result);
    }

    /// The phone offers a passkey: checked, then the window asks him, with the code he compares
    /// with the phone. The reply comes when he answered there, or at once with a refusal.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn remote_key_offer(
        &self,
        client: &Arc<Client>,
        id: u64,
        challenge: &str,
        credential: &str,
        spki: &str,
        client_data: &str,
        label: &str,
    ) {
        if let Err(why) =
            self.key_offer(client, id, challenge, credential, spki, client_data, label)
        {
            client.reply(id, Err(why));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn key_offer(
        &self,
        client: &Arc<Client>,
        id: u64,
        challenge: &str,
        credential: &str,
        spki: &str,
        client_data: &str,
        label: &str,
    ) -> Result<(), String> {
        let config = self.remote_config()?;
        let at = now();
        let mut inner = lock(&self.inner);
        if !inner.remote.rate.allow(at) {
            return Err(remote::TOO_MANY.into());
        }
        if !inner.remote.challenges.take(challenge, at) {
            eprintln!("{}", remote::log_offer_refused(Refusal::Challenge));
            return Err(remote::BAD_OFFER.into());
        }
        let offered = remote::offer(&config, challenge, credential, spki, client_data, label, at)
            .map_err(|why| {
            eprintln!("{}", remote::log_offer_refused(why));
            if why == Refusal::NotP256 {
                remote::NOT_P256
            } else {
                remote::BAD_OFFER
            }
            .to_string()
        })?;
        if inner.remote.keys.has(&offered.key.id) {
            return Err(remote::KNOWN_KEY.into());
        }
        let key_id = offered.key.id.clone();
        let dialog = remote::key_dialog(&offered.key.label);
        self.open_confirm(
            &mut inner,
            Opening {
                turn: Turn::Phone,
                client: Arc::clone(client),
                id,
                profile: String::new(),
                asked: Asked::Key(offered.key),
                dialog,
                by: remote::BY_PHONE.into(),
                reason: String::new(),
                code: Some(offered.code),
                without_window: false,
            },
            &|ask| remote::log_offered(ask, &key_id),
            None,
        )
        .map(|_| ())
    }

    /// His yes in the window to a key: it goes on file. Checked again: the same key may have
    /// entered while the dialog was on his screen.
    pub(crate) fn remote_key_save(&self, key: Key) -> Result<(), String> {
        let mut inner = lock(&self.inner);
        let id = key.id.clone();
        inner.remote.keys.add(key)?;
        if let Err(e) = self.remote_keys_write(&inner) {
            eprintln!("argosd: as chaves do celular não foram gravadas ({e})");
            let _ = inner.remote.keys.remove(&id);
            return Err(remote::KEY_NOT_SAVED.into());
        }
        eprintln!("{}", remote::log_saved(&id));
        Ok(())
    }

    /// Takes a phone's key out: the window only, with this connection's nonce.
    pub(crate) fn remote_key_remove(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        credential: &str,
    ) -> Result<(), String> {
        terminal::the_window(client, asked).map_err(|_| remote::REMOVE_BY_WINDOW.to_string())?;
        self.remote_config()?;
        let mut inner = lock(&self.inner);
        let before = inner.remote.keys.clone();
        let id = inner.remote.keys.remove(credential)?;
        if let Err(e) = self.remote_keys_write(&inner) {
            eprintln!("argosd: as chaves do celular não foram gravadas ({e})");
            inner.remote.keys = before;
            return Err(remote::KEY_NOT_SAVED.into());
        }
        eprintln!("{}", remote::log_removed(&id));
        Ok(())
    }

    /// The phone asks to turn a sector of `profile` on or off. Opening changes nothing: the
    /// asking connection hears `remote_ask` with the challenge to sign, and the reply when the
    /// confirmation ends. The window shows it too, and whoever answers first counts.
    pub(crate) fn company_ask_remote(
        &self,
        client: &Arc<Client>,
        id: u64,
        profile: &str,
        action: CompanyAction,
    ) {
        if let Err(why) = self.ask_remote(client, id, profile, action) {
            client.reply(id, Err(why));
        }
    }

    fn ask_remote(
        &self,
        client: &Arc<Client>,
        id: u64,
        profile: &str,
        action: CompanyAction,
    ) -> Result<(), String> {
        let config = self.remote_config()?;
        let CompanyAction::Power { sector, on } = &action else {
            return Err(remote::ONLY_POWER.into());
        };
        if !lock(&self.inner).remote.rate.allow(now()) {
            return Err(remote::TOO_MANY.into());
        }
        let dialog = self.power_dialog(profile, sector, *on)?;
        let random = random()?;
        let words = dialog.clone();
        let mut inner = lock(&self.inner);
        let (ask, until, challenge) = self.open_confirm(
            &mut inner,
            Opening {
                turn: Turn::Phone,
                client: Arc::clone(client),
                id,
                profile: profile.to_string(),
                asked: Asked::Company(action.clone()),
                dialog,
                by: remote::BY_PHONE.into(),
                reason: String::new(),
                code: None,
                without_window: true,
            },
            &|ask| remote::log_asked(ask, sector, *on),
            Some(&|ask, until| remote::ask_challenge(ask, sector, *on, until, &random)),
        )?;
        client.push(
            proto::encode(&Message::RemoteAsk {
                ask,
                challenge: challenge.unwrap_or_default(),
                rp_id: config.rp_id,
                title: words.title,
                what: words.what,
                verb: words.verb,
                until,
            })
            .into(),
        );
        Ok(())
    }

    /// The phone's answer to its ask `ask`: a no ends it; a yes only with a signature that
    /// checks, which ends it as his yes. A signature that does not check leaves it open until its
    /// time. Any client; only the phone's own sector asks are answered here: a session's ask
    /// (`NOT_PHONES`) and a key (`KEY_BY_WINDOW`) are refused and stay on his screen.
    pub(crate) fn confirm_answer_remote(
        &self,
        ask: u64,
        yes: bool,
        assertion: Option<Assertion>,
    ) -> Result<(), String> {
        let config = self.remote_config()?;
        let mut guard = lock(&self.inner);
        let inner = &mut *guard;
        if inner.confirm.sessions_ask(ask) {
            return Err(remote::NOT_PHONES.into());
        }
        let Some(on) = inner.confirm.remote.as_mut().filter(|a| a.ask == ask) else {
            return Err(argos_core::confirm::GONE.into());
        };
        if matches!(on.asked, Asked::Key(_)) {
            return Err(remote::KEY_BY_WINDOW.into());
        }
        let end = if yes {
            let assertion = assertion.ok_or(remote::NO_SIGNATURE)?;
            let mut keys = inner.remote.keys.clone();
            if let Err(why) = remote::verify(&config, &mut on.challenge, &mut keys, &assertion) {
                eprintln!("{}", remote::log_refused(why));
                return Err(remote::BAD_SIGNATURE.into());
            }
            inner.remote.keys = keys;
            if let Err(e) = self.remote_keys_write(inner) {
                // The challenge is used up either way: the same signature never counts twice.
                eprintln!("argosd: o contador do celular não foi gravado ({e})");
            }
            End::YesPhone
        } else {
            End::NoPhone
        };
        let taken = self.confirm_take(inner, ask);
        drop(guard);
        if let Some(on) = taken {
            self.confirm_finish(on, end);
        }
        Ok(())
    }
}
