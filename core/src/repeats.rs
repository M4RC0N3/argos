//! When two requests are one: the words of their titles, compared as sets, with no model (the
//! duck-os's `repeats.py`, spec 2026-11-01 mesa de frentes §4.2). An agent asking again rewrites
//! the sentence, so what counts is how much of the shorter title the other one has. Inside a
//! session two shared words do; between sessions, where one errand may be two, it takes three.
//! Two titles that differ in a number are two requests however much else they share, a count
//! written out too; so are two that each name another project, and two that each carry their own
//! command. Under the same command a count written out is only the agent's wording, and a digit
//! and a project's name still part them. A command that runs a script of the request's own (a
//! file an agent wrote in a temp folder for it) is the act itself: with it on both sides one
//! shared word will do, but not none. A wrong join hides a request of his, so the rule leans to
//! leaving two apart.

use std::collections::BTreeSet;

/// A title's words, folded (`words`).
pub type Words = BTreeSet<String>;

/// How much of the shorter title the other one must have.
pub const MIN_OVERLAP: f64 = 0.7;
/// Shared words inside one session, and between sessions.
pub const MIN_SHARED: usize = 2;
pub const MIN_SHARED_ACROSS: usize = 3;

/// A shorter word says nothing, unless it is a number.
const SHORTEST: usize = 3;
/// A shorter first word of a project's name is any sentence's.
const NAME_SHORTEST: usize = 4;

/// Words that say nothing about which errand it is (the duck-os's `_EMPTY`).
const EMPTY: &[&str] = &[
    "uma", "uns", "umas", "dos", "das", "nos", "nas", "para", "por", "com", "sem", "que", "aos",
    "sao", "era", "isto", "isso", "esse", "essa", "esses", "essas", "este", "esta", "ele", "ela",
    "sim", "nao", "mais", "como", "qual", "quais", "depois", "antes", "agora", "cerca", "sobre",
    "fica", "ficar", "vou", "sigo", "pode",
];

/// A count written out ("um" and "uma" are also articles, so they say nothing).
const NUMBER_WORDS: &[&str] = &[
    "dois",
    "duas",
    "tres",
    "quatro",
    "cinco",
    "seis",
    "sete",
    "oito",
    "nove",
    "dez",
    "onze",
    "doze",
    "treze",
    "catorze",
    "quatorze",
    "quinze",
    "dezesseis",
    "dezessete",
    "dezoito",
    "dezenove",
    "vinte",
    "trinta",
    "quarenta",
    "cinquenta",
    "cem",
    "mil",
];

/// What hands a script a file to run, and a script's extensions.
const RUNNERS: &[&str] = &["bash", "sh", "zsh", "python", "python3", "node"];
const SCRIPTS: &[&str] = &[".sh", ".bash", ".zsh", ".py", ".js", ".mjs", ".cjs"];
/// Where an agent writes a script for one ask, the Mac's too.
const SCRATCH: &[&str] = &["/tmp/", "/private/tmp/", "/var/folders/"];

/// The format characters (Unicode category Cf) as of Unicode 15: invisible, so no word break.
fn invisible(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2 | 0x180E
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF
        | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Lower case, no accents, no invisible characters, single spaces: the duck-os's
/// `privacy.fold`, how titles are compared.
pub fn fold(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    use unicode_normalization::char::canonical_combining_class;
    let plain: String = text
        .nfkd()
        .filter(|&c| canonical_combining_class(c) == 0 && !invisible(c))
        .flat_map(char::to_lowercase)
        .collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The runs of `[a-z0-9$]` of a folded text.
fn tokens(folded: &str) -> impl Iterator<Item = &str> {
    folded
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '$'))
        .filter(|t| !t.is_empty())
}

fn is_number(word: &str) -> bool {
    word.bytes().all(|b| b.is_ascii_digit())
}

/// A title's words: folded, with no word that says nothing, and none shorter than three letters
/// unless it is a number.
pub fn words(title: &str) -> Words {
    tokens(&fold(title))
        .filter(|w| !EMPTY.contains(w) && (w.len() >= SHORTEST || is_number(w)))
        .map(str::to_string)
        .collect()
}

/// The word a title names each of these projects by: the first of its name ("loja" for
/// loja-app), when it is long enough to say something.
pub fn names<'a>(projects: impl IntoIterator<Item = &'a str>) -> Words {
    projects
        .into_iter()
        .filter_map(|project| {
            let folded = fold(project);
            let head = tokens(&folded).next()?.to_string();
            (head.len() >= NAME_SHORTEST && !EMPTY.contains(&head.as_str()) && !is_number(&head))
                .then_some(head)
        })
        .collect()
}

fn digits(found: &Words) -> bool {
    found.iter().any(|w| w.bytes().any(|b| b.is_ascii_digit()))
}

fn numbered(found: &Words) -> bool {
    digits(found) || found.iter().any(|w| NUMBER_WORDS.contains(&w.as_str()))
}

/// A path as POSIX `normpath` reads it: `.` and `..` resolved by the text, slashes squeezed.
fn normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".into();
    }
    let leading = path.len() - path.trim_start_matches('/').len();
    let root = match leading {
        0 => "",
        2 => "//",
        _ => "/",
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if !root.is_empty() => {}
            p => parts.push(p),
        }
    }
    let joined = format!("{root}{}", parts.join("/"));
    if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

/// A command that runs a script of the request's own: a file in a temp folder, with a script's
/// extension, handed to a shell or an interpreter or run itself, with nothing after it but
/// options. `make migrate` runs no file, `./manage.py migrate` takes the act after the file, a
/// repo's `scripts/deploy.sh` is the repo's, and a path alone is a file to read.
fn own_script(command: &str) -> bool {
    let mut parts: Vec<&str> = command.split_whitespace().collect();
    let handed = parts.first().is_some_and(|p| RUNNERS.contains(p));
    if handed {
        parts.remove(0);
    }
    let named: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|p| !p.starts_with('-'))
        .collect();
    if named.len() != 1
        || !SCRATCH.iter().any(|s| normpath(named[0]).starts_with(s))
        || !SCRIPTS.iter().any(|s| named[0].ends_with(s))
    {
        return false;
    }
    handed || (parts[0] == named[0] && parts.len() > 1)
}

/// The commands as acts: each with its spaces squeezed to one, none empty.
fn acts(commands: &[String]) -> BTreeSet<String> {
    commands
        .iter()
        .filter(|c| !c.trim().is_empty())
        .map(|c| c.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// Two requests that are two however their words read: each its own command, each its own
/// number, each another project.
pub fn vetoed(a: &Words, b: &Words, names: &Words, commands: (&[String], &[String])) -> bool {
    let (one, two) = (acts(commands.0), acts(commands.1));
    if !one.is_empty() && !two.is_empty() && one != two {
        return true; // each its own script: two acts
    }
    // Under the same command, a count written out is only the agent's wording.
    let counted: fn(&Words) -> bool = if !one.is_empty() && !two.is_empty() {
        digits
    } else {
        numbered
    };
    let only_a: Words = a.difference(b).cloned().collect();
    let only_b: Words = b.difference(a).cloned().collect();
    (counted(&only_a) && counted(&only_b))
        || (only_a.intersection(names).next().is_some()
            && only_b.intersection(names).next().is_some())
}

/// Whether two requests are one. `names`: the words projects are named by (`names`);
/// `commands`: each request's own.
pub fn same_request(
    a: &Words,
    b: &Words,
    same_session: bool,
    names: &Words,
    commands: (&[String], &[String]),
) -> bool {
    // An empty side shares nothing, and the floor is at least one shared word.
    if vetoed(a, b, names, commands) {
        return false;
    }
    let (one, two) = (acts(commands.0), acts(commands.1));
    let shared = a.intersection(b).count();
    if !one.is_empty() && one == two && one.iter().all(|act| own_script(act)) && shared > 0 {
        return true; // one file of its own run the same way: one act
    }
    let floor = if same_session {
        MIN_SHARED
    } else {
        MIN_SHARED_ACROSS
    };
    shared >= floor && shared as f64 / a.len().min(b.len()) as f64 >= MIN_OVERLAP
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: (&[String], &[String]) = (&[], &[]);

    fn same(a: &str, b: &str, same_session: bool) -> bool {
        same_request(&words(a), &words(b), same_session, &Words::new(), NONE)
    }

    fn with(
        a: &str,
        b: &str,
        same_session: bool,
        names: &Words,
        commands: (&[&str], &[&str]),
    ) -> bool {
        let one: Vec<String> = commands.0.iter().map(|c| c.to_string()).collect();
        let two: Vec<String> = commands.1.iter().map(|c| c.to_string()).collect();
        same_request(&words(a), &words(b), same_session, names, (&one, &two))
    }

    fn projects() -> Words {
        names(["loja-app", "pomar", "workspace", "farol"])
    }

    #[test]
    fn a_repeat_in_other_words_is_the_same_request() {
        assert!(same(
            "Reiniciar o roteador",
            "Reiniciar o roteador, conferir a luz verde e avisar a sala nova:",
            true
        ));
        assert!(same(
            "fecho o lote K12 com o servidor como ambiente de teste? São cerca de 12 min e US$ 0,40 \
             para a versão 2.1 da base 9, mais os 300 em CPU à noite",
            "o \"sim\" era para o lote K12, fechar com o servidor como ambiente de teste, cerca de \
             12 min e US$ 0,40, mais os 300 em CPU à noite?",
            true
        ));
    }

    #[test]
    fn neighbours_that_only_sound_alike_stay_apart() {
        for (a, b) in [
            (
                "O envio de avisos sai do módulo para um processo pequeno no host?",
                "A fila de recados fica no módulo do painel?",
            ),
            (
                "Ver o saldo e quanto as horas custaram em março",
                "Pôr saldo nas horas de uso antes de amanhã à tarde?",
            ),
            ("Reiniciar o hub do MCP", "Reiniciar o roteador"),
        ] {
            assert!(!same(a, b, true), "{a} / {b}");
        }
    }

    #[test]
    fn each_side_with_its_own_number_is_two_requests() {
        for same_session in [true, false] {
            assert!(!same(
                "Juntar o PR 41 do farol na main",
                "Juntar o PR 42 do farol na main",
                same_session
            ));
            assert!(!same(
                "Fechar o lote K12 com o servidor à noite",
                "Fechar o lote K13 com o servidor à noite",
                same_session
            ));
        }
        // A number on one side alone is a detail the agent added.
        assert!(same(
            "Reiniciar o roteador e colar o texto",
            "Reiniciar o roteador e colar o texto às 15",
            true
        ));
        // Written out, a count parts them as a digit does.
        assert!(!same(
            "Juntar e publicar quatro PRs da loja",
            "Juntar e publicar sete PRs da loja",
            true
        ));
    }

    #[test]
    fn across_sessions_three_words_are_needed() {
        assert!(same("Reiniciar o roteador", "Reiniciar o roteador", true));
        assert!(!same("Reiniciar o roteador", "Reiniciar o roteador", false));
        assert!(same(
            "Reiniciar o roteador e colar o texto",
            "Reiniciar o roteador, colar o texto no painel",
            false
        ));
    }

    #[test]
    fn an_empty_title_matches_nothing() {
        assert!(words("").is_empty());
        assert!(words("a de em para").is_empty());
        assert!(!same("", "Reiniciar o roteador", true));
        assert!(!same("", "", true));
    }

    #[test]
    fn words_fold_and_keep_numbers() {
        let got: Vec<String> = words("Referência do K12: 19 min, US$ 3")
            .into_iter()
            .collect();
        assert_eq!(got, ["19", "3", "k12", "min", "referencia", "us$"]);
        // An invisible character inside a word is no break.
        let got: Vec<String> = words("re\u{200b}start o serv\u{ad}idor")
            .into_iter()
            .collect();
        assert_eq!(got, ["restart", "servidor"]);
        assert_eq!(fold("  Ação\tÉ  "), "acao e");
    }

    #[test]
    fn a_projects_name_is_the_first_word_of_it() {
        let got: Vec<String> = names([
            "loja-app",
            "pomar",
            "deploy-platform",
            "seu-agente",
            "voo-sp",
            "",
        ])
        .into_iter()
        .collect();
        assert_eq!(got, ["deploy", "loja", "pomar"]);
    }

    const LOJA: &str = "Juntar e publicar quatro PRs da loja, numa janela comum do terminal";
    const LOJA_SCRIPT: &str = "bash /tmp/claude-501/loja-manha.sh";
    const POMAR: &str = "Juntar e publicar os sete PRs do pomar, numa janela comum do terminal";
    const POMAR_SCRIPT: &str = "bash ~/.cache/pomar/rodada.sh";
    const LOJA_AGAIN: &str =
        "Juntar #55–#58 da loja e publicar, numa janela comum do terminal, fora do Argos";

    #[test]
    fn another_project_count_or_script_makes_two_requests() {
        let p = projects();
        for same_session in [true, false] {
            assert!(!with(
                LOJA,
                POMAR,
                same_session,
                &p,
                (&[LOJA_SCRIPT], &[POMAR_SCRIPT])
            ));
            assert!(!with(LOJA, POMAR, same_session, &p, (&[], &[])));
        }
        // The same title over two scripts is two acts.
        assert!(!with(
            LOJA,
            LOJA,
            true,
            &Words::new(),
            (&[LOJA_SCRIPT], &[POMAR_SCRIPT])
        ));
        // Without the projects' names the two titles join: the names part them.
        let a = "Juntar e publicar os PRs da loja, numa janela comum do terminal";
        let b = "Juntar e publicar os PRs do pomar, numa janela comum do terminal";
        assert!(!with(a, b, true, &p, (&[], &[])));
        assert!(same(a, b, true));
    }

    #[test]
    fn the_same_command_asked_again_in_other_words_is_one_request() {
        // Two spaces in the command are still the same command, and a count written out is only
        // the agent's wording over it.
        assert!(with(
            LOJA,
            LOJA_AGAIN,
            false,
            &projects(),
            (&[LOJA_SCRIPT], &["bash  /tmp/claude-501/loja-manha.sh"])
        ));
        // The agent added the command when it asked again.
        assert!(with(LOJA, LOJA, true, &Words::new(), (&[LOJA_SCRIPT], &[])));
    }

    #[test]
    fn the_same_command_still_parts_a_digit_and_a_project() {
        let migrate: &[&str] = &["make migrate"];
        assert!(!with(
            "Rodar make migrate depois de juntar o PR 190",
            "Rodar make migrate depois de juntar o PR 191",
            false,
            &Words::new(),
            (migrate, migrate)
        ));
        assert!(!with(
            "Rodar make migrate na loja depois do merge",
            "Rodar make migrate no pomar depois do merge",
            true,
            &projects(),
            (migrate, migrate)
        ));
    }

    const STEP: &str = "bash /tmp/claude-501/x/scratchpad/noite/api.sh";
    const PUBLISH: &str = "Publicar a API e rodar as mudanças no banco (etapa 6, de novo)";
    const PUBLISH_AGAIN: &str = "Etapa 6, publicação da API na produção";

    #[test]
    fn the_same_script_of_its_own_in_other_words_is_one_request() {
        assert!(!same(PUBLISH, PUBLISH_AGAIN, false));
        assert!(with(
            PUBLISH,
            PUBLISH_AGAIN,
            false,
            &Words::new(),
            (&[STEP], &[STEP])
        ));
        // As posixpath.normpath: two leading slashes stay, and "//tmp" is no temp folder; three
        // or more read as one (review of #216).
        let both = |command: &str| {
            with(
                PUBLISH,
                PUBLISH_AGAIN,
                false,
                &Words::new(),
                (&[command], &[command]),
            )
        };
        assert!(!both("bash //tmp/claude-501/x/api.sh"));
        assert!(both("bash ///tmp/claude-501/x/api.sh"));
        // Options, the runner's or the script's, say nothing about which act it is.
        for command in [
            "bash -x /tmp/claude-501/x/api.sh",
            "/tmp/claude-501/x/api.sh --dry-run",
            "python3 -u /tmp/claude-501/x/migrar.py",
        ] {
            assert!(
                with(
                    PUBLISH,
                    PUBLISH_AGAIN,
                    false,
                    &Words::new(),
                    (&[command], &[command])
                ),
                "{command}"
            );
        }
    }

    #[test]
    fn a_command_any_request_may_share_still_needs_the_words() {
        for command in [
            "make migrate",
            "git pull --ff-only",
            "make -C ~/workspace/apps/x migrate",
            "./manage.py migrate",
            "bin/rails db:migrate",
            "./gradlew build",
            "/usr/bin/make migrate",
            "python /w/apps/x/manage.py migrate",
            "bash /w/apps/x/scripts/migrate.sh",
            "python /w/apps/x/manage.py",
            "bash /Users/fulano/workspace/apps/x/scripts/deploy.sh",
            "bash /tmp/../w/apps/x/scripts/migrate.sh",
        ] {
            assert!(
                !with(
                    "Rodar a migração da tabela nova",
                    "Atualizar a main e conferir a tabela",
                    false,
                    &Words::new(),
                    (&[command], &[command])
                ),
                "{command}"
            );
        }
    }

    #[test]
    fn a_path_shown_alone_or_named_from_its_folder_still_needs_the_words() {
        for command in [
            "docs/plano.md",
            "/w/apps/x/docs/plano.md",
            "/w/apps/x/scripts/deploy.sh",
            "/tmp/claude-501/x/api.sh",
        ] {
            for same_session in [true, false] {
                assert!(
                    !with(
                        "Revisar o sumário do plano",
                        "Conferir os números de custo do plano",
                        same_session,
                        &Words::new(),
                        (&[command], &[command])
                    ),
                    "{command}"
                );
            }
        }
        for command in [
            "./scripts/deploy.sh",
            "bash ./scripts/deploy.sh",
            "bash scripts/deploy.sh",
        ] {
            assert!(
                !with(
                    "Publicar a página nova",
                    "Publicar o conserto do cadastro",
                    false,
                    &Words::new(),
                    (&[command], &[command])
                ),
                "{command}"
            );
        }
    }

    #[test]
    fn the_same_script_of_its_own_still_needs_a_word_and_parts_two_numbers() {
        let run: &[&str] = &["bash /tmp/claude-501/x/scratchpad/run.sh"];
        for same_session in [true, false] {
            assert!(!with(
                "Esvaziar a fila",
                "Reiniciar o servidor",
                same_session,
                &Words::new(),
                (run, run)
            ));
        }
        assert!(!with(
            "Etapa 5, publicar a página",
            "Etapa 6, publicar a API",
            false,
            &Words::new(),
            (&[STEP], &[STEP])
        ));
    }
}
