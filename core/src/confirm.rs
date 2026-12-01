//! His ok in the Argos window for a company action an agent asks through the MCP: the dialog's
//! words, the session's reason as it may be shown, who may ask, and what the agent hears. One
//! confirmation at a time, and nothing is kept after it: that state is argosd's. No IO.

use std::time::Duration;

use crate::company::{Asker, CHIEF, Company};
use crate::proto::CompanyAction;

/// How long he has to answer, by default (`ARGOS_CONFIRM_SECS` in argosd).
pub const CONFIRM_SECS: u64 = 120;

/// The most of a session's reason the dialog shows, in characters.
pub const REASON_MAX: usize = 200;

pub const WINDOW_CLOSED: &str =
    "A janela do Argos está fechada, e esta ação pede o ok dele nela. Nada mudou.";
pub const OLD_WINDOW: &str =
    "A janela do Argos aberta é de antes das confirmações e precisa do make install. Nada mudou.";
pub const BUSY: &str = "Outra confirmação está na tela dele. Nada mudou; peça de novo depois.";
pub const REFUSED: &str = "Ele recusou na janela do Argos. Nada mudou.";
pub const NOT_THE_WINDOW: &str = "Só a janela do Argos responde a uma confirmação.";
/// An answer to a confirmation that is no longer on his screen (answered, expired or withdrawn).
pub const GONE: &str = "Essa confirmação já saiu da tela.";
pub const ONLY_CENTRAL_POWER: &str = "Só a central liga e desliga um setor.";
pub const ONLY_CENTRAL_HIRE: &str = "Só a central contrata um posto; peça a ela.";
pub const NO_SUCH_POST: &str = "Esse posto não existe na empresa deste perfil.";
pub const CHIEF_BY_POWER: &str =
    "O chefe de um setor abre pelo Ligar do setor (argos_company_power).";
pub const SERVICE_BY_WINDOW: &str =
    "Um serviço não tem pasta na empresa; ele abre pela janela do Argos.";

/// Claude Code gives up on a tool call before his answer could come.
pub const CLAUDE_GIVES_UP: &str =
    "O Claude Code desiste desta chamada antes do prazo do ok dele (MCP_TOOL_TIMEOUT). Nada mudou.";

/// How long `argosd mcp` may wait for his answer, by the `MCP_TOOL_TIMEOUT` (milliseconds) Claude
/// Code hands down: 5 s less, so the server stops waiting, and argosd takes the dialog off his
/// screen, before Claude Code stops listening. None with no such limit: Claude Code's default is
/// about 28 hours, far beyond `CONFIRM_SECS`.
pub fn give_up_after(tool_timeout_ms: Option<&str>) -> Option<Duration> {
    let ms: u64 = tool_timeout_ms?.trim().parse().ok()?;
    Some(Duration::from_millis(ms).saturating_sub(Duration::from_secs(5)))
}

/// Whether a wait of `give_up` leaves him the whole of `secs` to answer.
pub fn time_enough(give_up: Option<Duration>, secs: u64) -> bool {
    give_up.is_none_or(|g| g >= Duration::from_secs(secs))
}

/// The log line of an ask: its number, the action, the sector and the asking row's key. Never
/// the reason, which this does not take.
pub fn log_asked(ask: u64, action: &CompanyAction, by: &str) -> String {
    match action {
        CompanyAction::Power { sector, on } => {
            let word = if *on { "power-on" } else { "power-off" };
            format!("argosd: confirmação {ask} pedida {word} {sector} por {by}")
        }
        CompanyAction::Hire { post } => {
            format!("argosd: confirmação {ask} pedida hire {post} por {by}")
        }
    }
}

/// What is asked, for the window's icon: `power` or `hire`.
pub fn kind(action: &CompanyAction) -> &'static str {
    match action {
        CompanyAction::Power { .. } => "power",
        CompanyAction::Hire { .. } => "hire",
    }
}

/// The log line of how a confirmation ended (`aceita`, `recusada`, `expirou`, `sem janela`,
/// `retirada`).
pub fn log_end(ask: u64, word: &str) -> String {
    format!("argosd: confirmação {ask} {word}")
}

/// What the agent hears when he did not answer within `secs`.
pub fn expired(secs: u64) -> String {
    format!(
        "Ele não respondeu na janela do Argos em {}. Nada mudou.",
        span(secs)
    )
}

/// `secs` as he reads it: "1 minuto", "2 minutos", "45 s".
pub fn span(secs: u64) -> String {
    match secs {
        60 => "1 minuto".to_string(),
        s if s % 60 == 0 => format!("{} minutos", s / 60),
        s => format!("{s} s"),
    }
}

/// The dialog: its question, what happens with the yes, and the verb of its button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    pub title: String,
    pub what: String,
    pub verb: String,
}

/// Turning a sector on (its chief `chief` opens in `folder`) or off.
pub fn power(sector: &str, chief: &str, folder: &str, on: bool) -> Dialog {
    if on {
        Dialog {
            title: format!("Ligar o setor {sector}?"),
            what: format!("O chefe {chief} abre em {folder} e começa a trabalhar."),
            verb: "Ligar".into(),
        }
    } else {
        Dialog {
            title: format!("Desligar o setor {sector}?"),
            what: format!("O chefe {chief} escreve a mesa e fecha; as tarefas ficam."),
            verb: "Desligar".into(),
        }
    }
}

/// The dialog of `h`, with its folder as he reads it (`folder`): a vacant post is hired, a closed
/// occupant reopened.
pub fn hire(h: &Hire, folder: &str) -> Dialog {
    let post = &h.post;
    let label = &h.label;
    match h.opening {
        Opening::New => Dialog {
            title: format!("Contratar o posto {post} ({label})?"),
            what: format!("A sessão {post} abre em {folder}."),
            verb: "Contratar".into(),
        },
        Opening::Resume | Opening::Fresh => Dialog {
            title: format!("Reabrir o posto {post} ({label})?"),
            what: format!("A sessão {post} volta em {folder}, {}.", conversation(h)),
            verb: "Reabrir".into(),
        },
    }
}

/// What the agent hears when he said yes to `h`, with its folder as he read it.
pub fn hired(h: &Hire, folder: &str) -> String {
    let post = &h.post;
    match h.opening {
        Opening::New => {
            format!("Ele aceitou: a sessão {post} abre em {folder}, ocupante do posto {post}.")
        }
        Opening::Resume | Opening::Fresh => format!(
            "Ele aceitou: a sessão {post} volta em {folder}, {}, ocupante do posto {post}.",
            conversation(h)
        ),
    }
}

fn conversation(h: &Hire) -> &'static str {
    if h.opening == Opening::Resume {
        "com a mesma conversa"
    } else {
        "com uma conversa nova"
    }
}

/// The row with a post's name, as the caller sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seat<'a> {
    /// No row has its name: the post is "a contratar".
    Vacant,
    /// Open, or closed and arriving (it opens by itself once its conversation closes outside).
    Open,
    /// Closed because it slept: it wakes by `argos_wake` or the waves.
    Asleep,
    /// Closed (a restart, an end, the pause), in `folder`, with or without a conversation id.
    Closed { folder: &'a str, conversation: bool },
}

/// The seat of a row as the registry or the rail holds it: closed or not, arriving, asleep, its
/// folder, whether it has a conversation id (`id`) and whether an account wrote that conversation
/// down (`written`: None when no account could be read). A closed row arriving opens by itself,
/// so it is as open; a sleeping one wakes by its own path. A conversation is an id that is not
/// known to be unwritten, as the "Retomar todas" counts it: a row closed before its first message
/// has an id from birth and nothing to resume.
pub fn seat<'a>(
    closed: bool,
    arriving: bool,
    asleep: bool,
    folder: &'a str,
    id: bool,
    written: Option<bool>,
) -> Seat<'a> {
    if !closed || arriving {
        Seat::Open
    } else if asleep {
        Seat::Asleep
    } else {
        Seat::Closed {
            folder,
            conversation: id && written != Some(false),
        }
    }
}

/// How the occupant of a hired post opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// A new row, in the sector's first folder.
    New,
    /// The closed row resumes its conversation, in its own folder, as his "retomar" does.
    Resume,
    /// The closed row, which never wrote a conversation down, opens with a new one where its
    /// role loads (`company::post_folder`), as the morning does.
    Fresh,
}

/// A post of a sector, as hiring opens it: its occupant's name, role, label, folder and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hire {
    pub post: String,
    pub role: String,
    pub label: String,
    /// Where it opens: the sector's first folder for a new row, the row's own for a resume.
    pub folder: String,
    pub opening: Opening,
}

/// The post `post` of `company`, if it may be hired: a post of a sector, not its chief (who opens
/// with Ligar), whose row (`seat`) is not open nor asleep. A closed occupant counts as vacant for
/// hiring: his yes reopens that row (the defect of 30/11, when a restart left posts closed that no
/// agent could reopen). A service has no folder in the company, and opens from the window. `real`
/// is the real path of a folder, None for one that is not there.
pub fn hire_target<'s>(
    company: &Company,
    post: &str,
    seat: &dyn Fn(&str) -> Seat<'s>,
    real: &dyn Fn(&str) -> Option<String>,
) -> Result<Hire, String> {
    if company.services.iter().any(|p| p.name == post) {
        return Err(SERVICE_BY_WINDOW.into());
    }
    let (sector, found) = company
        .sectors
        .iter()
        .find_map(|s| s.posts.iter().find(|p| p.name == post).map(|p| (s, p)))
        .ok_or(NO_SUCH_POST)?;
    if found.role == CHIEF {
        return Err(CHIEF_BY_POWER.into());
    }
    let (opening, folder) = match seat(post) {
        Seat::Open => {
            return Err(format!("O posto {post} já tem ocupante: a sessão {post}."));
        }
        Seat::Asleep => {
            return Err(format!(
                "O posto {post} tem ocupante dormindo: a sessão {post}. Acorde-a com o argos_wake."
            ));
        }
        Seat::Closed {
            folder,
            conversation: true,
        } => (Opening::Resume, folder.to_string()),
        Seat::Closed {
            folder,
            conversation: false,
        } => (
            Opening::Fresh,
            crate::company::post_folder(folder, &sector.folders, real).to_string(),
        ),
        Seat::Vacant => {
            let first = sector.folders.first().ok_or_else(|| {
                format!("O setor {} não tem pasta para o posto abrir.", sector.id)
            })?;
            (Opening::New, first.clone())
        }
    };
    Ok(Hire {
        post: found.name.clone(),
        role: found.role.clone(),
        label: found.label.clone(),
        folder,
        opening,
    })
}

/// The session's reason as the dialog shows it: on one line, every control or invisible
/// character a space, trimmed, and cut at `REASON_MAX` characters. It is the agent's text, shown
/// marked as such, never his.
pub fn reason(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| {
            if c.is_control() || is_invisible(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words: Vec<&str> = flat.split_whitespace().collect();
    words.join(" ").chars().take(REASON_MAX).collect()
}

/// Format and private-use characters, which draw nothing or what the font wants.
fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{E000}'..='\u{F8FF}')
}

/// Whether `asker` may ask to hire a post: the central only (decision C; the review of #125).
pub fn may_hire(asker: &Asker<'_>) -> Result<(), String> {
    if asker.central {
        Ok(())
    } else {
        Err(ONLY_CENTRAL_HIRE.into())
    }
}

/// Whether `asker` may ask to turn a sector on or off: the central only (decision C).
pub fn may_power(asker: &Asker<'_>) -> Result<(), String> {
    if asker.central {
        Ok(())
    } else {
        Err(ONLY_CENTRAL_POWER.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dialog_says_what_turning_a_sector_on_or_off_does() {
        assert_eq!(
            power("padaria", "padaria-chefe", "~/padaria", true),
            Dialog {
                title: "Ligar o setor padaria?".into(),
                what: "O chefe padaria-chefe abre em ~/padaria e começa a trabalhar.".into(),
                verb: "Ligar".into(),
            }
        );
        assert_eq!(
            power("ateliê", "atelie-chefe", "~/atelie", false),
            Dialog {
                title: "Desligar o setor ateliê?".into(),
                what: "O chefe atelie-chefe escreve a mesa e fecha; as tarefas ficam.".into(),
                verb: "Desligar".into(),
            }
        );
    }

    #[test]
    fn the_reason_is_one_line_with_nothing_invisible_and_at_most_200_characters() {
        assert_eq!(
            reason("  A fornada\nde domingo\u{200B}travou.\u{1b}[31m "),
            "A fornada de domingo travou. [31m"
        );
        let long = "é".repeat(300);
        assert_eq!(reason(&long).chars().count(), 200);
        assert_eq!(reason(""), "");
    }

    #[test]
    fn only_the_central_turns_a_sector_on_or_off() {
        let central = Asker {
            central: true,
            name: "central",
        };
        assert_eq!(may_power(&central), Ok(()));
        for name in ["padaria-chefe", "tarefa-um"] {
            let asker = Asker {
                central: false,
                name,
            };
            assert_eq!(
                may_power(&asker),
                Err("Só a central liga e desliga um setor.".to_string())
            );
        }
    }

    #[test]
    fn the_agent_hears_the_plans_sentences() {
        assert_eq!(
            expired(120),
            "Ele não respondeu na janela do Argos em 2 minutos. Nada mudou."
        );
        assert_eq!(
            expired(60),
            "Ele não respondeu na janela do Argos em 1 minuto. Nada mudou."
        );
        assert_eq!(
            expired(2),
            "Ele não respondeu na janela do Argos em 2 s. Nada mudou."
        );
        for text in [WINDOW_CLOSED, OLD_WINDOW, BUSY, REFUSED] {
            assert!(
                text.ends_with("Nada mudou.") || text.ends_with("depois."),
                "{text}"
            );
        }
    }

    #[test]
    fn the_wait_stops_5_s_before_claude_code_does_and_only_a_long_one_asks_him() {
        assert_eq!(give_up_after(None), None);
        assert_eq!(give_up_after(Some("abc")), None);
        assert_eq!(give_up_after(Some("60000")), Some(Duration::from_secs(55)));
        assert_eq!(give_up_after(Some("1000")), Some(Duration::ZERO));
        assert!(time_enough(None, 120));
        assert!(time_enough(give_up_after(Some("100000000")), 120));
        assert!(time_enough(give_up_after(Some("125000")), 120));
        assert!(!time_enough(give_up_after(Some("60000")), 120));
    }

    #[test]
    fn the_log_says_the_number_the_action_the_sector_and_who_never_the_reason() {
        let on = CompanyAction::Power {
            sector: "padaria".into(),
            on: true,
        };
        let off = CompanyAction::Power {
            sector: "padaria".into(),
            on: false,
        };
        assert_eq!(
            log_asked(3, &on, "k-central"),
            "argosd: confirmação 3 pedida power-on padaria por k-central"
        );
        assert_eq!(
            log_asked(4, &off, "k-central"),
            "argosd: confirmação 4 pedida power-off padaria por k-central"
        );
        assert_eq!(log_end(3, "aceita"), "argosd: confirmação 3 aceita");
        let hire = CompanyAction::Hire {
            post: "horta-codigo".into(),
        };
        assert_eq!(
            log_asked(5, &hire, "k-central"),
            "argosd: confirmação 5 pedida hire horta-codigo por k-central"
        );
    }

    /// An invented company: the sector `horta`, its chief, two posts, and a service.
    const COMPANY: &str = r#"{"oficina": {
        "setores": [{"id": "horta", "rotulo": "A horta", "pastas": ["/u/horta", "/u/rega"],
            "postos": [{"nome": "horta-chefe", "cargo": "chefe"},
                       {"nome": "horta-codigo", "cargo": "codigo", "rotulo": "código"},
                       {"nome": "horta-loja", "cargo": "loja"}]}],
        "servicos": [{"nome": "revisao-oficina"}]}}"#;

    fn company() -> crate::company::Company {
        crate::company::from_json(COMPANY, "oficina")
            .unwrap()
            .unwrap()
    }

    #[test]
    fn only_the_central_hires_a_post() {
        let central = Asker {
            central: true,
            name: "central",
        };
        assert_eq!(may_hire(&central), Ok(()));
        for name in ["horta-chefe", "tarefa-um"] {
            let asker = Asker {
                central: false,
                name,
            };
            assert_eq!(
                may_hire(&asker),
                Err("Só a central contrata um posto; peça a ela.".to_string())
            );
        }
    }

    fn same(path: &str) -> Option<String> {
        Some(path.to_string())
    }

    fn at<'a>(seat: Seat<'a>) -> impl Fn(&str) -> Seat<'a> {
        move |_| seat
    }

    #[test]
    fn a_vacant_post_of_a_sector_is_hired_in_the_sectors_first_folder() {
        let none = at(Seat::Vacant);
        assert_eq!(
            hire_target(&company(), "horta-codigo", &none, &same),
            Ok(Hire {
                post: "horta-codigo".into(),
                role: "codigo".into(),
                label: "código".into(),
                folder: "/u/horta".into(),
                opening: Opening::New,
            })
        );
        // With no `rotulo`, the cargo names it.
        assert_eq!(
            hire_target(&company(), "horta-loja", &none, &same).map(|h| h.label),
            Ok("loja".into())
        );
    }

    #[test]
    fn a_post_is_refused_when_it_is_not_one_to_hire() {
        let none = at(Seat::Vacant);
        assert_eq!(
            hire_target(&company(), "pomar-codigo", &none, &same),
            Err("Esse posto não existe na empresa deste perfil.".into())
        );
        assert_eq!(
            hire_target(&company(), "horta-chefe", &none, &same),
            Err("O chefe de um setor abre pelo Ligar do setor (argos_company_power).".into())
        );
        assert_eq!(
            hire_target(&company(), "revisao-oficina", &none, &same),
            Err("Um serviço não tem pasta na empresa; ele abre pela janela do Argos.".into())
        );
    }

    #[test]
    fn an_open_arriving_or_asleep_occupant_is_not_hired() {
        // Open, or closed and arriving (it opens by itself once its conversation closes outside).
        assert_eq!(
            hire_target(&company(), "horta-codigo", &at(Seat::Open), &same),
            Err("O posto horta-codigo já tem ocupante: a sessão horta-codigo.".into())
        );
        // A sleeping occupant wakes by its own path.
        assert_eq!(
            hire_target(&company(), "horta-codigo", &at(Seat::Asleep), &same),
            Err(
                "O posto horta-codigo tem ocupante dormindo: a sessão horta-codigo. Acorde-a com o argos_wake."
                    .into()
            )
        );
    }

    #[test]
    fn a_closed_row_arriving_is_as_open_and_a_sleeping_one_is_asleep() {
        let written = Some(true);
        assert_eq!(
            seat(false, false, false, "/u/horta", true, written),
            Seat::Open
        );
        assert_eq!(
            seat(true, true, false, "/u/horta", true, written),
            Seat::Open
        );
        assert_eq!(
            seat(true, false, true, "/u/horta", true, written),
            Seat::Asleep
        );
        let closed = |conversation| Seat::Closed {
            folder: "/u/horta",
            conversation,
        };
        assert_eq!(
            seat(true, false, false, "/u/horta", true, written),
            closed(true)
        );
        assert_eq!(
            seat(true, false, false, "/u/horta", false, None),
            closed(false)
        );
    }

    #[test]
    fn a_closed_row_has_a_conversation_only_when_it_was_written_down() {
        let closed = |conversation| Seat::Closed {
            folder: "/u/horta",
            conversation,
        };
        // An id from birth, closed before its first message: no account wrote it down, and a
        // resume would find no conversation.
        assert_eq!(
            seat(true, false, false, "/u/horta", true, Some(false)),
            closed(false)
        );
        // No account to read: as the "Retomar todas" does, the id is taken as a conversation.
        assert_eq!(
            seat(true, false, false, "/u/horta", true, None),
            closed(true)
        );
    }

    #[test]
    fn a_chief_or_service_with_a_closed_row_is_still_refused() {
        let closed = at(Seat::Closed {
            folder: "/u/horta",
            conversation: true,
        });
        assert_eq!(
            hire_target(&company(), "horta-chefe", &closed, &same),
            Err("O chefe de um setor abre pelo Ligar do setor (argos_company_power).".into())
        );
        assert_eq!(
            hire_target(&company(), "revisao-oficina", &closed, &same),
            Err("Um serviço não tem pasta na empresa; ele abre pela janela do Argos.".into())
        );
    }

    #[test]
    fn a_closed_post_reopens_with_its_conversation_in_its_own_folder() {
        // A resume never moves: the conversation lives under the folder it began in.
        let closed = at(Seat::Closed {
            folder: "/u/fora",
            conversation: true,
        });
        let h = hire_target(&company(), "horta-codigo", &closed, &same).unwrap();
        assert_eq!((h.opening, h.folder.as_str()), (Opening::Resume, "/u/fora"));
        assert_eq!(
            hire(&h, "~/fora"),
            Dialog {
                title: "Reabrir o posto horta-codigo (código)?".into(),
                what: "A sessão horta-codigo volta em ~/fora, com a mesma conversa.".into(),
                verb: "Reabrir".into(),
            }
        );
        assert_eq!(
            hired(&h, "~/fora"),
            "Ele aceitou: a sessão horta-codigo volta em ~/fora, com a mesma conversa, ocupante do posto horta-codigo."
        );
    }

    #[test]
    fn a_closed_post_without_a_conversation_opens_a_new_one_where_its_role_loads() {
        let outside = at(Seat::Closed {
            folder: "/u/fora",
            conversation: false,
        });
        let h = hire_target(&company(), "horta-codigo", &outside, &same).unwrap();
        assert_eq!((h.opening, h.folder.as_str()), (Opening::Fresh, "/u/horta"));
        let inside = at(Seat::Closed {
            folder: "/u/rega/canteiro",
            conversation: false,
        });
        let h = hire_target(&company(), "horta-codigo", &inside, &same).unwrap();
        assert_eq!(
            (h.opening, h.folder.as_str()),
            (Opening::Fresh, "/u/rega/canteiro")
        );
        assert_eq!(
            hire(&h, "~/canteiro"),
            Dialog {
                title: "Reabrir o posto horta-codigo (código)?".into(),
                what: "A sessão horta-codigo volta em ~/canteiro, com uma conversa nova.".into(),
                verb: "Reabrir".into(),
            }
        );
        assert_eq!(
            hired(&h, "~/canteiro"),
            "Ele aceitou: a sessão horta-codigo volta em ~/canteiro, com uma conversa nova, ocupante do posto horta-codigo."
        );
    }

    #[test]
    fn the_dialog_and_the_yes_say_what_hiring_does() {
        let h = hire_target(&company(), "horta-codigo", &at(Seat::Vacant), &same).unwrap();
        assert_eq!(
            hire(&h, "~/horta"),
            Dialog {
                title: "Contratar o posto horta-codigo (código)?".into(),
                what: "A sessão horta-codigo abre em ~/horta.".into(),
                verb: "Contratar".into(),
            }
        );
        assert_eq!(
            hired(&h, "~/horta"),
            "Ele aceitou: a sessão horta-codigo abre em ~/horta, ocupante do posto horta-codigo."
        );
    }

    #[test]
    fn the_window_draws_the_icon_by_the_action() {
        assert_eq!(
            kind(&CompanyAction::Power {
                sector: "horta".into(),
                on: true
            }),
            "power"
        );
        assert_eq!(
            kind(&CompanyAction::Hire {
                post: "horta-loja".into()
            }),
            "hire"
        );
    }
}
