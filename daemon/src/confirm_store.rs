//! His ok in the Argos window for a company action a session asks through the MCP, and for what his
//! phone asks (`remote_store.rs`). The asker's request waits, with no reply, while the dialog is on
//! his screen; the reply goes out when he answers, the time runs out, the window goes away or the
//! asker's connection does. Two turns, each of one confirmation at a time: the sessions' and the
//! phone's, so the phone never holds the central's turn and the central never holds the phone's.
//! Nothing is kept after it: a restart forgets it. The log says the number, the action and who
//! asked, never the reason or a challenge.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use argos_core::company::Asker;
use argos_core::confirm::{self, Dialog};
use argos_core::proto::{self, CompanyAction, Message};
use argos_core::remote;

use crate::server::{Client, Daemon, Inner};
use crate::session::lock;
use crate::terminal::{self, Credentials};

/// The confirmations of this life of argosd: the one of each turn on his screen, and the number
/// of the next.
#[derive(Default)]
pub(crate) struct Confirms {
    /// A session's (`company_ask`).
    now: Option<Asking>,
    /// The phone's: a sector (`company_ask_remote`) or a key (`remote_key_offer`).
    pub(crate) remote: Option<Asking>,
    next: u64,
}

/// What a confirmation asks.
pub(crate) enum Asked {
    Company(CompanyAction),
    /// Saving a phone's key: only the window says yes to it.
    Key(remote::Key),
}

/// A confirmation on his screen.
pub(crate) struct Asking {
    pub(crate) ask: u64,
    /// The asker's connection, and the id its request waits for a reply on.
    client: Arc<Client>,
    id: u64,
    profile: String,
    pub(crate) asked: Asked,
    /// The `Message::Confirm` line, for a window that starts listening while it is on.
    line: Arc<str>,
    /// Whether the phone asked it (its turn).
    phone: bool,
    /// The challenge the phone signs, until a signature checked (`remote::verify`).
    pub(crate) challenge: Option<String>,
}

/// Which turn a confirmation takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    Sessions,
    Phone,
}

/// A confirmation to open: who asks, what, and the dialog's words.
pub(crate) struct Opening {
    pub(crate) turn: Turn,
    pub(crate) client: Arc<Client>,
    pub(crate) id: u64,
    pub(crate) profile: String,
    pub(crate) asked: Asked,
    pub(crate) dialog: Dialog,
    pub(crate) by: String,
    pub(crate) reason: String,
    pub(crate) code: Option<String>,
    /// Whether it opens with no window that listens: the phone answers a sector itself.
    pub(crate) without_window: bool,
}

/// How a confirmation leaves his screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Yes,
    No,
    /// His yes or no from the phone (`confirm_answer_remote`).
    YesPhone,
    NoPhone,
    Expired,
    /// No window that shows confirmations is left.
    NoWindow,
    /// The asker's connection went away: there is no one to tell.
    Withdrawn,
}

impl Confirms {
    fn slot(&mut self, ask: u64) -> Option<&mut Option<Asking>> {
        if self.now.as_ref().is_some_and(|a| a.ask == ask) {
            Some(&mut self.now)
        } else if self.remote.as_ref().is_some_and(|a| a.ask == ask) {
            Some(&mut self.remote)
        } else {
            None
        }
    }

    /// Whether `ask` is the sessions' turn's, on his screen: the phone never answers it.
    pub(crate) fn sessions_ask(&self, ask: u64) -> bool {
        self.now.as_ref().is_some_and(|a| a.ask == ask)
    }

    fn on_screen(&self, ask: u64) -> bool {
        [&self.now, &self.remote]
            .iter()
            .any(|a| a.as_ref().is_some_and(|a| a.ask == ask))
    }
}

impl Daemon {
    /// The window, with this connection's nonce, shows confirmations from now on, the ones on his
    /// screen included.
    pub(crate) fn confirm_listen(
        &self,
        client: &Client,
        asked: Credentials<'_>,
    ) -> Result<(), String> {
        terminal::the_window(client, asked).map_err(|_| confirm::NOT_THE_WINDOW.to_string())?;
        client.listens.store(true, Ordering::Release);
        let inner = lock(&self.inner);
        for on in [&inner.confirm.now, &inner.confirm.remote]
            .into_iter()
            .flatten()
        {
            client.push(Arc::clone(&on.line));
        }
        Ok(())
    }

    /// The session `by` asks, from inside itself, for an action that needs his ok. A refusal is
    /// replied at once; otherwise the reply waits for the end of the confirmation.
    pub(crate) fn company_ask(
        &self,
        client: &Arc<Client>,
        fd: crate::platform::Conn<'_>,
        id: u64,
        by: &str,
        action: CompanyAction,
        reason: &str,
    ) {
        if let Err(why) = self.ask(client, fd, id, by, action, reason) {
            client.reply(id, Err(why));
        }
    }

    fn ask(
        &self,
        client: &Arc<Client>,
        fd: crate::platform::Conn<'_>,
        id: u64,
        by: &str,
        action: CompanyAction,
        reason: &str,
    ) -> Result<(), String> {
        let asker = self.asker(client, fd, by)?;
        let who = Asker {
            central: asker.central,
            name: &asker.name,
        };
        let dialog: Dialog = match &action {
            CompanyAction::Power { sector, on } => {
                if let Err(why) = confirm::may_power(&who) {
                    eprintln!("argosd: empresa recusada {}", asker.key);
                    return Err(why);
                }
                self.power_dialog(&asker.profile, sector, *on)?
            }
            CompanyAction::Hire { post } => {
                if let Err(why) = confirm::may_hire(&who) {
                    eprintln!("argosd: empresa recusada {}", asker.key);
                    return Err(why);
                }
                self.hire_dialog(&asker.profile, post)?
            }
        };
        let log = |ask| confirm::log_asked(ask, &action, &asker.key);
        let mut inner = lock(&self.inner);
        self.open_confirm(
            &mut inner,
            Opening {
                turn: Turn::Sessions,
                client: Arc::clone(client),
                id,
                profile: asker.profile.clone(),
                asked: Asked::Company(action.clone()),
                dialog,
                by: asker.name.clone(),
                reason: confirm::reason(reason),
                code: None,
                without_window: false,
            },
            &log,
            None,
        )
        .map(|_| ())
    }

    /// Puts a confirmation on his screen, in its turn: every listening window hears it, and it
    /// leaves by itself after `confirm_secs`. `challenge` makes the one the phone signs, from the
    /// number and when it leaves. The number, when it leaves and the challenge; the asker hears the
    /// refusal of a busy turn or of no window.
    pub(crate) fn open_confirm(
        &self,
        inner: &mut Inner,
        opening: Opening,
        log: &dyn Fn(u64) -> String,
        challenge: Option<&dyn Fn(u64, i64) -> String>,
    ) -> Result<(u64, i64, Option<String>), String> {
        let secs = self.paths.confirm_secs;
        let listening: Vec<Arc<Client>> = inner
            .clients
            .iter()
            .filter(|c| c.window.is_some() && c.listens.load(Ordering::Acquire))
            .cloned()
            .collect();
        let any_window = inner.clients.iter().any(|c| c.window.is_some());
        let busy = match opening.turn {
            Turn::Sessions => inner.confirm.now.is_some(),
            Turn::Phone => inner.confirm.remote.is_some(),
        };
        if busy {
            return Err(match opening.turn {
                Turn::Sessions => confirm::BUSY,
                Turn::Phone => remote::BUSY,
            }
            .into());
        }
        inner.confirm.next += 1;
        let ask = inner.confirm.next;
        eprintln!("{}", log(ask));
        if !opening.without_window {
            if !any_window {
                eprintln!("{}", confirm::log_end(ask, "sem janela"));
                return Err(confirm::WINDOW_CLOSED.into());
            }
            if listening.is_empty() {
                eprintln!("{}", confirm::log_end(ask, "sem janela"));
                return Err(confirm::OLD_WINDOW.into());
            }
        }
        let until = crate::server::now().saturating_add(i64::try_from(secs).unwrap_or(i64::MAX));
        let action = match &opening.asked {
            Asked::Company(a) => confirm::kind(a),
            Asked::Key(_) => "key",
        };
        let line: Arc<str> = proto::encode(&Message::Confirm {
            ask,
            profile: opening.profile.clone(),
            title: opening.dialog.title,
            what: opening.dialog.what,
            verb: opening.dialog.verb,
            by: opening.by,
            reason: opening.reason,
            secs,
            until,
            action: action.into(),
            code: opening.code,
        })
        .into();
        for window in &listening {
            window.push(Arc::clone(&line));
        }
        let challenge = challenge.map(|make| make(ask, until));
        let asking = Asking {
            ask,
            client: opening.client,
            id: opening.id,
            profile: opening.profile,
            asked: opening.asked,
            line,
            phone: opening.turn == Turn::Phone,
            challenge: challenge.clone(),
        };
        match opening.turn {
            Turn::Sessions => inner.confirm.now = Some(asking),
            Turn::Phone => inner.confirm.remote = Some(asking),
        }
        if let Some(me) = self.me.upgrade() {
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(secs)).await;
                me.confirm_end(ask, End::Expired);
            });
        }
        Ok((ask, until, challenge))
    }

    /// His answer to the confirmation `ask`, from the window only. A confirmation that is not on
    /// his screen any more stays as it ended.
    pub(crate) fn confirm_answer(
        &self,
        client: &Client,
        asked: Credentials<'_>,
        ask: u64,
        yes: bool,
    ) -> Result<(), String> {
        if terminal::the_window(client, asked).is_err() {
            return Err(confirm::NOT_THE_WINDOW.into());
        }
        if !lock(&self.inner).confirm.on_screen(ask) {
            return Err(confirm::GONE.into());
        }
        self.confirm_end(ask, if yes { End::Yes } else { End::No });
        Ok(())
    }

    /// A connection went away: the asker's withdraws its confirmation, and the last window that
    /// showed one ends it as with no window, but for the phone's sector, which the phone answers.
    pub(crate) fn confirm_forget(&self, client: &Client) {
        let ends: Vec<(u64, End)> = {
            let inner = lock(&self.inner);
            let listening = inner.clients.iter().any(|c| {
                c.id != client.id && c.window.is_some() && c.listens.load(Ordering::Acquire)
            });
            let mut ends = Vec::new();
            if let Some(on) = &inner.confirm.now {
                if on.client.id == client.id {
                    ends.push((on.ask, End::Withdrawn));
                } else if !listening {
                    ends.push((on.ask, End::NoWindow));
                }
            }
            if let Some(on) = &inner.confirm.remote {
                if on.client.id == client.id {
                    ends.push((on.ask, End::Withdrawn));
                } else if !listening && matches!(on.asked, Asked::Key(_)) {
                    ends.push((on.ask, End::NoWindow));
                }
            }
            ends
        };
        for (ask, end) in ends {
            self.confirm_end(ask, end);
        }
    }

    /// The confirmation `ask` leaves his screen, if it is still on it: every listening window
    /// hears it, the action runs only with his yes, and the asker hears what happened.
    pub(crate) fn confirm_end(&self, ask: u64, end: End) {
        let on = self.confirm_take(&mut lock(&self.inner), ask);
        if let Some(on) = on {
            self.confirm_finish(on, end);
        }
    }

    /// Takes the confirmation `ask` off his screen, telling every listening window.
    pub(crate) fn confirm_take(&self, inner: &mut Inner, ask: u64) -> Option<Asking> {
        let on = inner.confirm.slot(ask)?.take()?;
        let gone: Arc<str> = proto::encode(&Message::ConfirmGone { ask }).into();
        for c in inner
            .clients
            .iter()
            .filter(|c| c.listens.load(Ordering::Acquire))
        {
            c.push(Arc::clone(&gone));
        }
        Some(on)
    }

    /// What ending a confirmation taken off his screen does: the log, the action on a yes, and
    /// the reply to the asker.
    pub(crate) fn confirm_finish(&self, on: Asking, end: End) {
        let word = match end {
            End::Yes => "aceita",
            End::No => "recusada",
            End::YesPhone => "aceita pelo celular",
            End::NoPhone => "recusada pelo celular",
            End::Expired => "expirou",
            End::NoWindow => "sem janela",
            End::Withdrawn => "retirada",
        };
        eprintln!("{}", confirm::log_end(on.ask, word));
        let result = match end {
            End::Yes | End::YesPhone => match &on.asked {
                Asked::Company(CompanyAction::Power { sector, on: power }) => {
                    self.power(&on.profile, sector, *power)
                }
                Asked::Company(CompanyAction::Hire { post }) => self.hire(&on.profile, post),
                Asked::Key(key) => self.remote_key_save(key.clone()),
            },
            End::No => Err(confirm::REFUSED.into()),
            End::NoPhone => Err(remote::REFUSED_PHONE.into()),
            End::Expired if on.phone => Err(remote::expired(self.paths.confirm_secs)),
            End::Expired => Err(confirm::expired(self.paths.confirm_secs)),
            End::NoWindow => Err(confirm::WINDOW_CLOSED.into()),
            End::Withdrawn => return,
        };
        on.client.reply(on.id, result.map(|()| None));
    }
}
