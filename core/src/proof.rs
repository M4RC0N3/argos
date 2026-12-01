//! What a check's note cites as proof that a request was done, as the duck-os reads it
//! (`backend/app/terminal/proof.py`): a PR (repository and number), a commit (7 to 40 hex
//! digits), a file's path or a time with the state seen. Pure: no IO. A PR or a commit is a need,
//! which someone has to confirm; a file or a time is plain proof, read as enough on its own.
//!
//! Each pattern takes what it read out of the note, so a URL's path is no file and a PR's number
//! is read once.
//!
//! A note proves only what it says was done or seen. A file or a time is plain proof only with a
//! word of a closed list that says so (`DONE`: "feito", "rodei", "vi", "conferi", "mesclado"…): a
//! time alone may be a plan. And nothing in the note may say the request was not done, put it off,
//! or failed (`NOT_DONE`, `FAILED`): then it proves nothing on any path, whatever time, id, PR or
//! commit it carries. The duck-os's `proof.py` reads a time alone as proof, and a failure only for
//! the plain proof; this reads less as proof, on purpose (the false positive of 29/11).

/// A PR or a commit the note cites, for someone to confirm: a PR merged, a commit on the default
/// branch. `repo` is as written: `owner/name`, a bare word before `#N` (which may be no
/// repository at all: then the PR is no proof), or none.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Need {
    pub kind: NeedKind,
    pub reference: String,
    pub repo: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedKind {
    Pr,
    Commit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proof {
    pub needs: Vec<Need>,
    /// It cites a file's path or a time, with a word that says it was done or seen.
    pub plain: bool,
}

/// A note a pattern could not read within its backtracking limit (`fancy_regex`): it proves
/// nothing, neither plain proof nor his answer, and the request stays as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unread;

use std::sync::LazyLock;

use fancy_regex::Regex;

/// Each pattern as `proof.py` writes it, read with Python's classes (`python`), compiled once.
fn pattern(source: &str) -> Regex {
    Regex::new(&python(source)).expect("a pattern of proof.py compiles")
}

/// Python's `\w` on a str: a letter, a number or `_`. Rust's also takes a combining mark and a
/// connector (`‿`), and leaves out a number that is no digit (`²`, `½`).
const WORD: &str = r"\p{L}\p{N}_";
/// Python's `\s` on a str: Unicode's spaces, and \x1c to \x1f, which Rust's leaves out.
const SPACE: &str = r"\s\x1c-\x1f";

/// A pattern of `proof.py` with Python's `\w`, `\s`, `\S` and `\b` written out, in a class too,
/// so each reads a note as the duck-os does. `\b` is the edge between a Python word character
/// and anything else, as two lookarounds.
fn python(source: &str) -> String {
    let word = format!("[{WORD}]");
    let mut out = String::new();
    let mut class = false;
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let next = chars.next().expect("an escape has its character");
                match (class, next) {
                    (false, 'w') => out.push_str(&word),
                    (false, 's') => out.push_str(&format!("[{SPACE}]")),
                    (false, 'S') => out.push_str(&format!("[^{SPACE}]")),
                    (false, 'b') => {
                        out.push_str(&format!("(?:(?<={word})(?!{word})|(?<!{word})(?={word}))"))
                    }
                    (true, 'w') => out.push_str(WORD),
                    (_, 'W' | 'B') | (true, 's' | 'S' | 'b') => {
                        panic!("no pattern of proof.py has \\{next} here")
                    }
                    _ => {
                        out.push('\\');
                        out.push(next);
                    }
                }
            }
            '[' if !class => {
                class = true;
                out.push(c);
            }
            ']' if class => {
                class = false;
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

static URL: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"https://github\.com/([\w.-]+/[\w.-]+)/pull/(\d+)"));
static OWNED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?<![\w/.-])([\w.-]+/[\w.-]+)#(\d+)"));
static PR: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?<![\w])(?:PR|pr)\s*#?(\d+)"));
static NAMED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?<![\w/#.-])([\w.-]+)\s+#(\d+)"));
static BARE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?<![\w&])#(\d+)"));
/// A word before "#N" that names no repository: the PR is the request's own ("o #218").
const FUNCTION_WORDS: &[&str] = &[
    "o", "a", "os", "as", "do", "da", "dos", "das", "no", "na", "nos", "nas", "ao", "aos", "à",
    "às", "de", "em", "e", "um", "uma", "pelo", "pela", "com",
];
static ANY_URL: LazyLock<Regex> = LazyLock::new(|| pattern(r"https?://\S+"));
/// An id of a request, a conversation or a reminder, as notes cite them: "(pedido 76a682a4)",
/// "Repetido do c67bd5fa", "a conversa c9ea0b31", "o lembrete ab12cd34".
static REQUEST: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?i:pedidos?|repetid[oa]|repete|conversas?|lembretes?)\s+(?:d[oea]\s+)?[0-9a-f]{8,}")
});
/// A sentence's period may follow.
static SHA: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?<![\w/.-])[0-9a-f]{7,40}(?![\w/-]|\.\w)"));
static ABSOLUTE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?<![\w:/~.])~?/(?:[\w.@+-]+/)+[\w@+-][\w.@+-]*\.[A-Za-z0-9]{1,8}(?::\d+)?(?![\w/])")
});
static RELATIVE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?<![\w/~.-])[\w.-]+(?:/[\w.-]+)*/[\w-]+\.[A-Za-z0-9]{1,8}(?::\d+)?(?![\w/])")
});
/// "às 14:05: ok".
static TIME: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?<![\d:])(?:[01]?\d|2[0-3])[:h][0-5]\d(?::[0-5]\d)?(?!\d|:\d)"));

/// His answer to a decision, as a session writes it in the check: "Ele respondeu: …", "Respondeu
/// no terminal: …", "Respondido por ele …", "Palavra dele às …". The subject is him: "ele" right
/// before the verb, or no subject at the start of a sentence; "o gh confirmou" or "a sessão
/// decidiu" are no answer of his.
const VERBS: &str =
    r"(?:respondeu|escolheu|aprovou|decidiu|disse|liberou|autorizou|aceitou|confirmou)(?!-se)";
static ANSWER: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        r"(?i)\bele\s+(?:já\s+|também\s+)?{VERBS}\b|(?:^|(?<=[.;:!?])\s+){VERBS}\b|\b(?:resposta|palavra) dele\b|\brespondid[oa] por ele\b"
    ))
});
/// Nothing in the clause before the answer may deny or doubt it.
static DENIED: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)\b(?:não|nao|sem|nunca|nem|se|ninguém|ninguem|ainda)\b"));
/// Where a clause ends, for what comes before an answer, and where a sentence ends, for what
/// comes after it ("Ele respondeu: decide depois." reads past the colon).
const CLAUSE: [char; 5] = ['.', ';', ':', '!', '?'];
const SENTENCE: [char; 4] = ['.', ';', '!', '?'];
/// "não", also as the Mac writes it (NFD: "a" and the combining tilde).
const NAO: &str = "n[ãa]\u{303}?o";
/// A failure written down ("falhou", "não abriu", "erro", "permissão negada", "exit 1", "ficou
/// vermelho", "deu ruim", "segue aberto"). One denied right before ("não falhou", "nada quebrou",
/// "nenhum teste falhou", "0 falharam", "sem erro", "não deu erro") or about what the work repaired
/// ("o argosd que não respondia", "corrige o erro de login") is none (`failure_written`).
static FAILED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        concat!(
            r"(?i)(?<!não )(?<!nao )\b(?:ainda\s+{nao}|falh(?:ou|aram|ando|am|as?)|quebr(?:ou|ado|ada)|travou|caiu",
            r"|erros?|negad[oa]s?|exit\s+[1-9]\d*|vermelh[oa]s?|nada\s+funcion\w*|deu\s+(?:ruim|pau)",
            r"|(?:segue|seguem|continua|continuam|ainda)\s+(?:abert[oa]s?|iguais|igual|pendentes?|parad[oa]s?)",
            r"|{nao}\s+(?:funciona\w*|respond\w*|subiu|rodou|abriu|voltou|pass(?:ou|a|am)|carreg\w*|sobe|roda|abre))\b",
            r"|(?<!não )(?<!nao )\bdeu\s+erro\b|\bcom\s+erros?\b|\berro\s+\d{{3}}\b"
        ),
        nao = NAO
    ))
});
/// What right before a failure denies it: "nada", "nenhum teste", "sem", "0", "não deu".
static FAILURE_DENIED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        concat!(
            r"(?i)(?:\b(?:nada|nenhum|nenhuma|sem)\s+(?:[\w-]+\s+)?|(?:^|[^0-9])0\s+(?:[\w-]+\s+)?",
            r"|\b{nao}\s+(?:deu|houve|teve|tem|há|ha)\s+)$"
        ),
        nao = NAO
    ))
});
/// What right before a failure makes it a thing the work repaired: an article, a noun and "que"
/// ("o build que quebrou", "o caso em que a janela não abria"), or a verb of fixing ("corrige o
/// erro", "conserta a falha"; not "não resolveu o erro"); "vi que", "mostra que" and "mas o deploy"
/// are no such clause.
static FAILURE_REPAIRED: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"(?i)(?:\b(?:o|a|os|as|um|uma|uns|umas|do|da|dos|das|no|na|nos|nas|ao|aos|à|às|este|esta|esse|essa|pelo|pela)",
        r"\s+[\w.-]+\s+(?:(?:em|no|na|do|da)\s+)?que\s+(?:(?:o|a|os|as|um|uma)\s+[\w.-]+\s+)?",
        r"|(?<!não )(?<!nao )\b(?:corrig\w*|corrij\w*|consert\w*|resolv\w*|arrum\w*|trat\w*|fix\w*|evit\w*|elimin\w*)",
        r"\s+(?:(?:o|a|os|as|um|uma)\s+)?)$"
    ))
});
/// The request not done, put off, planned or pending: a negated participle, with or without its
/// verb ("não foi feito", "não concluído", "não tinha sido aplicado", "não está pronto"), a negated
/// past ("não rodei", "não o fez", "não consegui", "não instalou", "não resolveu", "não houve",
/// "não deu tempo"; "não deu erro" is no not-done),
/// "nada foi feito", a deferral, a reminder, a retry, a plan or a pending ("ficou pra", "adiado",
/// "agendado", "virou lembrete", "lembrete … para", "tento de novo", "amanhã", "vou", "vai", "será",
/// "falta", "pendente"), and a done word that is no statement: a condition, a wish, a duty, an
/// ongoing, a doubt, hearsay, a half or a negation after it ("se", "quando", "espero", "precisa",
/// "deve", "sendo", "rodando", "talvez", "acho", "disse que", "quase", "metade", "nem", "? Não",
/// "feito não", "só que não"). "nada ficou para depois" and "não falta nada" put nothing off, and a
/// failure's participle negated ("não ficou travado") is no not-done.
static NOT_DONE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(&format!(
        concat!(
            r"(?i)(?<!nada )\b(?:",
            r"{nao}\s+(?:(?:foi|foram|est[áa]|est[ãa]o|ficou|ficaram|(?:tinha|tinham|havia|haviam|tem|t[êe]m)\s+sido)\s+)?",
            r"(?:\w+mente\s+|ainda\s+|bem\s+)?(?!{broke})(?:\w+[aií]d[oa]s?|feit[oa]s?|pront[oa]s?|poss[íi]vel|entregue)",
            r"|{nao}\s+(?:deu\s+(?:cert[oa]|tempo|para|pra)|houve)",
            r"|{nao}\s+(?!(?:foi|foram|ficou|ficaram|esteve)\s+(?:\w+mente\s+)?{broke})",
            r"(?:[oa]s?\s+|me\s+|se\s+)?(?!(?:falh|quebr|trav|ca[ií])\w*\b|deu\b)",
            r"(?:\w+(?:ei|i|í|amos|emos|imos|ou|iu|eu)|fiz\w*|fez|pude|consegu\w*)",
            r"|nada\s+(?:foi\s+|est[áa]\s+|ficou\s+)?(?:feit[oa]|pront[oa])",
            r"|fic(?:ou|a|ará|aram)\s+(?:para|pra)|(?:re)?agendad[oa]s?|adiad[oa]s?|remarcad[oa]s?",
            r"|vir(?:ou|a)\s+lembrete|lembretes?\s+(?:[\w-]+\s+){{0,3}}?para|tent(?:o|arei|amos|aremos)\s+de\s+novo",
            r"|amanh[ãa]|vou|vai|v[ãa]o|vamos|irei|ir[áa]|iremos|ir[ãa]o|ser[áa]|ser[ãa]o",
            r"|(?<!não )(?<!nao )faltam?|pendentes?",
            r"|se|quando|(?<!o )(?<!um )(?<!do )(?<!no )(?<!esse )(?<!este )caso|assim\s+que",
            r"|espero|esperamos|precisa|precisam|deve|devem|devia|deveria|talvez|acho|achamos|parece",
            r"|disse\s+que|dizem\s+que|quase|parcial\w*|metade|em\s+parte|sendo|a\s+ser",
            r"|pront[oa]s?\s+(?:para|pra)|rodando|nem|(?:feit|pront)[oa]s?\s+{nao}|s[óo]\s+que\s+{nao}",
            r")\b|\?\s*{nao}\b"
        ),
        nao = NAO,
        broke = r"(?:travad|quebrad|falhad|parad|ca[ií]d|negad)[oa]s?\b"
    ))
});
/// A word that says the work was done or seen, in the past, by the one who did it or passive: the
/// only words that make a file or a time plain proof.
static DONE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"(?i)\b(?:feit[oa]s?|fiz(?:emos)?|fez|pront[oa]s?|vi|vimos|viu|vist[oa]s?|escrit[oa]s?|entregue|existem?",
        r"|pass(?:ou|aram)|no\s+ar",
        r"|(?:rod|mescl|junt|instal|grav|cri|envi|mand|apag|atualiz|configur|reinici|consert|salv|fech|test",
        r"|confirm|termin|implement|ajust|mud|adicion|integr|ger|cadastr|import|export|migr|copi|renome|limp",
        r"|assin|registr|anot)(?:ei|ou|amos|ad[oa]s?)",
        r"|(?:apliqu|publiqu|ligu|desligu|pagu|lanc|verifiqu|troqu|marqu|tir)ei",
        r"|(?:aplic|public|lig|deslig|pag|lanç|verific|troc|marc|tir)(?:ou|amos|ad[oa]s?)",
        r"|(?:confer|sub|remov|corrig|resolv|respond|receb|conclu|preench|inclu|escolh|devolv|exclu|mov)",
        r"(?:i|í|eu|iu|emos|imos|id[oa]s?|íd[oa]s?)",
        r")\b"
    ))
});
static PUT_OFF: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(?:ainda\s+n[ãa]o|vai\s+(?:pensar|decidir|ver|responder)|depois|mais\s+tarde|n[ãa]o\s+(?:decidiu|sabe))\b",
    )
});

/// Whether `pattern` matches anywhere in `text`.
fn found(pattern: &Regex, text: &str) -> Result<bool, Unread> {
    pattern.is_match(text).map_err(|_| Unread)
}

/// The note as `proof.py` reads it: a list of characters, where what a pattern read turns into as
/// many spaces, so every position stays where it was.
struct Note {
    chars: Vec<char>,
}

/// A match: where it starts, in characters, and each of its groups.
type Taken = (usize, Vec<Option<String>>);

impl Note {
    /// Each match of `pattern` over the note as it is now; what it read is blanked as it goes, as
    /// `take` and `blank` do.
    fn take(&mut self, pattern: &Regex) -> Result<Vec<Taken>, Unread> {
        let text: String = self.chars.iter().collect();
        // The character each byte of the text starts, for the positions of a match.
        let mut at = vec![0; text.len() + 1];
        for (n, (i, c)) in text.char_indices().enumerate() {
            for slot in at.iter_mut().skip(i).take(c.len_utf8()) {
                *slot = n;
            }
        }
        at[text.len()] = self.chars.len();
        let mut out = Vec::new();
        for caps in pattern.captures_iter(&text) {
            let caps = caps.map_err(|_| Unread)?;
            let whole = caps.get(0).expect("a match has its whole");
            let (start, end) = (at[whole.start()], at[whole.end()]);
            for c in &mut self.chars[start..end] {
                *c = ' ';
            }
            let groups = (0..caps.len())
                .map(|n| caps.get(n).map(|m| m.as_str().to_string()))
                .collect();
            out.push((start, groups));
        }
        Ok(out)
    }
}

/// What `note` cites (the duck-os's `proof.read`); `Unread` when a pattern could not read it.
/// Every match of `pattern` in `text`, each at its place in characters; `Unread` when the pattern
/// could not read it, never fewer matches.
fn every(pattern: &Regex, text: &str) -> Result<Vec<(usize, String)>, Unread> {
    pattern
        .find_iter(text)
        .map(|m| m.map(|m| (text[..m.start()].chars().count(), m.as_str().to_string())))
        .collect::<Result<_, _>>()
        .map_err(|_| Unread)
}

/// Whether the note writes down a failure: one not denied right before it, nor in a clause about
/// what the work repaired. Read on at most the 120 characters before each.
fn failure_written(note: &str) -> Result<bool, Unread> {
    for m in FAILED.find_iter(note) {
        let m = m.map_err(|_| Unread)?;
        let before = &note[..m.start()];
        let from = before.char_indices().rev().nth(119).map_or(0, |(at, _)| at);
        let before = &before[from..];
        if !found(&FAILURE_DENIED, before)? && !found(&FAILURE_REPAIRED, before)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn read(note: &str) -> Result<Proof, Unread> {
    let mut text = Note {
        chars: note.chars().collect(),
    };
    let mut cited: Vec<(usize, Need)> = Vec::new();
    let group = |caps: &[Option<String>], n: usize| caps.get(n).cloned().flatten();
    let need = |reference: Option<String>, repo: Option<String>| Need {
        kind: NeedKind::Pr,
        reference: reference.unwrap_or_default(),
        repo,
    };
    for (at, caps) in text.take(&URL)? {
        cited.push((at, need(group(&caps, 2), group(&caps, 1))));
    }
    for (at, caps) in text.take(&OWNED)? {
        cited.push((at, need(group(&caps, 2), group(&caps, 1))));
    }
    for (at, caps) in text.take(&PR)? {
        cited.push((at, need(group(&caps, 1), None)));
    }
    for (at, caps) in text.take(&NAMED)? {
        let word = group(&caps, 1).unwrap_or_default();
        let repo = (!FUNCTION_WORDS.contains(&word.to_lowercase().as_str())).then_some(word);
        cited.push((at, need(group(&caps, 2), repo)));
    }
    for (at, caps) in text.take(&BARE)? {
        cited.push((at, need(group(&caps, 1), None)));
    }
    text.take(&ANY_URL)?;
    text.take(&REQUEST)?;
    // Only a run with a digit and a letter is a commit; any other is left as it was.
    let snapshot: String = text.chars.iter().collect();
    for (at, sha) in every(&SHA, &snapshot)? {
        if sha.chars().any(|c| c.is_ascii_digit()) && sha.chars().any(|c| c.is_ascii_alphabetic()) {
            let len = sha.chars().count();
            for c in &mut text.chars[at..at + len] {
                *c = ' ';
            }
            cited.push((
                at,
                Need {
                    kind: NeedKind::Commit,
                    reference: sha,
                    repo: None,
                },
            ));
        }
    }
    // Each of the three blanks what it read, whatever the others found.
    let absolute = !text.take(&ABSOLUTE)?.is_empty();
    let relative = !text.take(&RELATIVE)?.is_empty();
    let time = !text.take(&TIME)?.is_empty();
    // Read last, so a note too hard to read is still `Unread` before it reads as not done.
    if found(&NOT_DONE, note)? || failure_written(note)? {
        return Ok(Proof::default());
    }
    let plain = (absolute || relative || time) && found(&DONE, note)?;
    cited.sort_by_key(|(at, _)| *at);
    let mut needs: Vec<Need> = Vec::new();
    for (_, need) in cited {
        if !needs.contains(&need) {
            needs.push(need);
        }
    }
    Ok(Proof { needs, plain })
}

/// Whether the note of a checked decision is his answer, so the decision is answered (the
/// duck-os's `proof.answer`): him as the verb's subject, nothing in the clause before it that
/// denies or doubts it, and nothing after it, up to the sentence's end, that puts it off.
/// `Unread` when a pattern could not read it: never his answer.
pub fn answer(note: &str) -> Result<bool, Unread> {
    for m in ANSWER.find_iter(note) {
        let m = m.map_err(|_| Unread)?;
        let head = &note[..m.start()];
        let before = head.rfind(CLAUSE).map_or(head, |at| &head[at + 1..]);
        let tail = &note[m.end()..];
        let after = tail.find(SENTENCE).map_or(tail, |at| &tail[..at]);
        if !found(&DENIED, before)? && !found(&PUT_OFF, after)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How long each call of `gh` or `git` may take, in seconds (the duck-os's `GH_TIMEOUT`).
pub const GH_TIMEOUT_SECS: u64 = 15;

/// A GitHub `origin`, by ssh or https (the duck-os's `_REMOTE`).
static REMOTE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"github\.com[:/]([\w.-]+)/([\w.-]+?)(?:\.git)?/?$"));

/// `owner/name` of a GitHub remote's address, or none.
pub fn remote_repo(url: &str) -> Option<String> {
    let caps = REMOTE.captures(url.trim()).ok()??;
    Some(format!(
        "{}/{}",
        caps.get(1)?.as_str(),
        caps.get(2)?.as_str()
    ))
}

/// What `gh` says of a need (the duck-os's `verdict`): a PR merged or a commit the default branch
/// has is a yes; a PR found and not merged is a no, which says the work is not done; nothing
/// found says nothing, since notes are full of hex that is no commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Yes,
    No,
    Unknown,
}

/// A command's output, trimmed, or none when it failed (`run` is `gh` or `git` as he runs them,
/// each within `GH_TIMEOUT_SECS`).
pub type Run<'a> = dyn FnMut(&[String]) -> Option<String> + 'a;

fn out(run: &mut Run<'_>, argv: &[&str]) -> Option<String> {
    let argv: Vec<String> = argv.iter().map(|a| a.to_string()).collect();
    run(&argv)
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty())
}

/// `owner/name` of the folder's `origin` on GitHub, or none.
fn repo_of(cwd: &str, run: &mut Run<'_>) -> Option<String> {
    remote_repo(&out(
        run,
        &["git", "-C", cwd, "remote", "get-url", "origin"],
    )?)
}

/// Where a need may live (the duck-os's `candidates`): `owner/name` as written; a bare name under
/// the owner of the folder's `origin` (else his `gh` login) and nothing else, since a word that is
/// no repository ("o passo #2") must prove nothing; no name, the folder's own repository. The
/// duck-os's request project is no part: its rule names project folders.
fn candidates(repo: Option<&str>, cwd: &str, run: &mut Run<'_>) -> Vec<String> {
    if let Some(r) = repo.filter(|r| r.contains('/')) {
        return vec![r.to_string()];
    }
    let here = repo_of(cwd, run);
    match repo {
        Some(name) => {
            let owner = match &here {
                Some(h) => h.split('/').next().map(str::to_string),
                None => out(run, &["gh", "api", "user", "-q", ".login"]),
            };
            owner
                .map(|o| vec![format!("{o}/{name}")])
                .unwrap_or_default()
        }
        None => here.into_iter().collect(),
    }
}

/// What `gh` says of one need; the first repository where the PR or the commit exists decides.
pub fn verdict(need: &Need, cwd: &str, run: &mut Run<'_>) -> Verdict {
    for repo in candidates(need.repo.as_deref(), cwd, run) {
        let Some(branch) = out(
            run,
            &[
                "gh",
                "repo",
                "view",
                &repo,
                "--json",
                "defaultBranchRef",
                "-q",
                ".defaultBranchRef.name",
            ],
        ) else {
            continue;
        };
        match need.kind {
            NeedKind::Pr => {
                let state = out(
                    run,
                    &[
                        "gh",
                        "pr",
                        "view",
                        &need.reference,
                        "-R",
                        &repo,
                        "--json",
                        "state",
                        "-q",
                        ".state",
                    ],
                );
                if let Some(state) = state {
                    return if state == "MERGED" {
                        Verdict::Yes
                    } else {
                        Verdict::No
                    };
                }
            }
            NeedKind::Commit => {
                let compare = format!("repos/{repo}/compare/{branch}...{}", need.reference);
                if let Some(status) = out(run, &["gh", "api", &compare, "-q", ".status"]) {
                    // a branch's commit is no contradiction
                    return if status == "identical" || status == "behind" {
                        Verdict::Yes
                    } else {
                        Verdict::Unknown
                    };
                }
            }
        }
    }
    Verdict::Unknown
}

/// (the needs that hold, the PRs found unmerged), for the weighing (`Pending::prove_in`).
pub fn judged(needs: &[Need], cwd: &str, run: &mut Run<'_>) -> (Vec<Need>, Vec<Need>) {
    let mut yes = Vec::new();
    let mut no = Vec::new();
    for n in needs {
        match verdict(n, cwd, run) {
            Verdict::Yes => yes.push(n.clone()),
            Verdict::No => no.push(n.clone()),
            Verdict::Unknown => {}
        }
    }
    (yes, no)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pr(reference: &str, repo: Option<&str>) -> Need {
        Need {
            kind: NeedKind::Pr,
            reference: reference.into(),
            repo: repo.map(str::to_string),
        }
    }

    fn commit(reference: &str) -> Need {
        Need {
            kind: NeedKind::Commit,
            reference: reference.into(),
            repo: None,
        }
    }

    /// Every case is made up and was read by the duck-os's `proof.read` itself first.
    fn reads(note: &str, needs: &[Need], plain: bool) {
        assert_eq!(
            read(note),
            Ok(Proof {
                needs: needs.to_vec(),
                plain
            }),
            "{note}"
        );
    }

    #[test]
    fn a_check_with_a_plain_proof_leaves_into_the_fold() {
        // A file's path or a time, with a word that says it was done or seen: enough on its own.
        reads(
            "Vi o arquivo ~/workspace/apps/loja/saida.md com o resumo.",
            &[],
            true,
        );
        reads("Rodou às 14:05: ok.", &[], true);
        reads("Vi src/lib/painel.ts:12 mudado.", &[], true);
        reads("às 9h30 vi no ar.", &[], true);
        reads("Vi 29/11 às 10h05", &[], true);
        reads("Vi 10:00:00 e 123:45", &[], true);
        reads("Vi ~/notas/x.md e ./scripts/y.sh", &[], true);
        // A line after the path, or a dot in the name, still a file.
        reads("Vi /tmp/foo.bar:12x", &[], true);
        reads("Vi o /tmp/a/b.md:12x", &[], true);
        reads("Vi a/b.c.d", &[], true);
        // A failure seen is no proof it was done; one denied is.
        reads("Às 14:05 ainda não subiu.", &[], false);
        reads(
            "O arquivo /tmp/x/relatorio.pdf falhou ao abrir.",
            &[],
            false,
        );
        reads("Não falhou: vi o /tmp/a/b.log às 10:00.", &[], true);
        // Nothing a file or a time.
        reads("Feito, sem prova.", &[], false);
        reads("o 12:61 não é hora, nem 24:00.", &[], false);
        reads("o caminho a/b não tem extensão.", &[], false);
        reads("Veja https://exemplo.com/a/b.txt agora.", &[], false);
    }

    #[test]
    fn a_pr_or_a_commit_is_a_need_to_confirm() {
        reads(
            "Juntei o vinimlo/loja#12.",
            &[pr("12", Some("vinimlo/loja"))],
            false,
        );
        reads(
            "https://github.com/vinimlo/loja/pull/7 mesclado, e o /tmp/a/b.txt existe.",
            &[pr("7", Some("vinimlo/loja"))],
            true,
        );
        reads(
            "https://github.com/a/b/pull/4",
            &[pr("4", Some("a/b"))],
            false,
        );
        reads("github.com/a/b/pull/4", &[], false);
        reads("PR 31 mesclado.", &[pr("31", None)], false);
        // Cited twice, it is one need.
        reads("o PR #12 subiu; o PR #12 passou", &[pr("12", None)], false);
        // A link is no commit: what looks like one inside it is part of the address, and
        // without its scheme it is read as text.
        reads(
            "vi em https://exemplo.test/build?id=abc1234 que passou",
            &[],
            false,
        );
        reads(
            "vi em exemplo.test/build?id=abc1234 que passou",
            &[commit("abc1234")],
            false,
        );
        // A word before "#N" names the repository, unless it names none ("o #218").
        reads(
            "No #218 e loja #9.",
            &[pr("218", None), pr("9", Some("loja"))],
            false,
        );
        reads(
            "loja-app #5 e pr#6",
            &[pr("5", Some("loja-app")), pr("6", None)],
            false,
        );
        reads("Feito em loja.app/pull #3", &[pr("3", None)], false);
        // Glued to a word, an entity or a path: no PR.
        reads("ver#12 e x&#13;", &[], false);
        reads("o supr 3 caiu", &[], false);
        reads("x/vinimlo/loja#12", &[], false);
        // A commit: hex with a digit and a letter, never a request's or a conversation's id.
        reads("Commit 3f2a9c1 na main.", &[commit("3f2a9c1")], false);
        reads("veja o abc1234def no main", &[commit("abc1234def")], false);
        reads("o de9f001.", &[commit("de9f001")], false);
        reads(
            "abc1234.md é arquivo? e abc1234. fim",
            &[commit("abc1234")],
            false,
        );
        for none in [
            "Mesmo pedido do 51c2c3e2, sem nada a ver.",
            "A conversa c9ea0b31 acabou.",
            "repetido do abc12345 e repete 0011aa22",
            "pedidos de 1a2b3c4d",
            "deadbeef sozinho",
            "1234567 só números",
            "commit ABC1234 maiúsculo",
            "o hash 0123abc/x",
            "o abc1234.md mudou",
        ] {
            reads(none, &[], false);
        }
    }

    #[test]
    fn a_decision_s_note_is_his_answer_only_with_him_as_its_subject() {
        for (note, his) in [
            ("Ele respondeu: segue com a B.", true),
            ("Respondeu no terminal: sim.", true),
            ("Palavra dele às 10:00: troca.", true),
            ("Respondido por ele no celular.", true),
            ("Ele já aprovou a troca.", true),
            ("Escolheu a B. Depois volta.", true),
            ("ele também disse que sim", true),
            ("ESCOLHEU a A.", true),
            ("Ninguém respondeu; ele disse não.", true),
            ("Sem resposta; ele aprovou ontem? não.", true),
            ("Ele respondeu. Depois eu sigo.", true),
            // A colon ends the clause before the answer, never the sentence after it.
            ("Sem dúvida: ele aprovou.", true),
            ("Ainda: escolheu a A.", true),
            ("Ele não respondeu ainda.", false),
            ("Ele respondeu que decide depois.", false),
            ("Ele decidiu: mais tarde.", false),
            ("se ele aprovou, sigo", false),
            ("O gh confirmou o merge.", false),
            ("Confirmou-se o merge.", false),
            ("A sessão decidiu sozinha.", false),
        ] {
            assert_eq!(answer(note), Ok(his), "{note}");
        }
        // A clause ends at its last mark before the answer, not at its first.
        assert_eq!(answer("Ok. Não sei: ele aprovou a A."), Ok(true));
        assert_eq!(answer("Feito. Sem pressa; ele escolheu a B."), Ok(true));
    }

    #[test]
    fn a_note_reads_its_words_and_spaces_as_python_does() {
        // The duck-os reads a note with Python's `re`, whose \w is a letter, a number or `_`, and
        // whose \s is also \x1c to \x1f. Each case was read by proof.py first.
        // A combining mark (a name as the Mac writes it, NFD) is no word: the path breaks there.
        reads("Gravei /tmp/sai\u{301}da.log.", &[], false);
        reads("Ver rela\u{301}torio #3.", &[pr("3", Some("torio"))], false);
        // \x1c to \x1f are spaces.
        reads("PR\u{1f}12 mesclado.", &[pr("12", None)], false);
        reads("PR\u{1c}#12 mesclado.", &[pr("12", None)], false);
        assert_eq!(answer("Ele\u{1f}respondeu: sim."), Ok(true));
        // A link ends at one of them, and a path may follow.
        reads("Vi https://exemplo.test/a\u{1f}/tmp/x.log", &[], true);
        // A word's edge is Python's: after a combining mark, and before a connector.
        assert_eq!(answer("a\u{301}ele aprovou."), Ok(true));
        assert_eq!(answer("ele aprovou\u{203f}x"), Ok(true));
        // A number that is not a digit (², ½) is a word.
        reads("v\u{b2} #12", &[pr("12", Some("v\u{b2}"))], false);
        reads("v\u{bd} #12", &[pr("12", Some("v\u{bd}"))], false);
        // So a commit before one of them is no commit, as before a word.
        reads("Subiu abc1234.\u{b2}", &[], false);
        reads("Subiu abc1234.\u{301}", &[commit("abc1234")], false);
        reads("Subiu abc1234.\u{203f}", &[commit("abc1234")], false);
        // A connector (‿) is not.
        reads("a\u{203f}b #12", &[pr("12", Some("b"))], false);
        reads("Gravei /tmp/a\u{203f}b.log.", &[], false);
    }

    #[test]
    fn a_note_too_hard_to_read_says_so_and_proves_nothing() {
        // A pattern that passes its backtracking limit is an error, never a "no": a long note that
        // writes down a failure is no plain proof, and one with his answer is no unanswered one.
        let filler = "a ".repeat(62_500);
        assert_eq!(read(&format!("{filler}Às 14:05 falhou.")), Err(Unread));
        let longer = "a ".repeat(125_000);
        assert_eq!(answer(&format!("{longer}Ele respondeu: sim.")), Err(Unread));
        assert_eq!(read(&format!("{longer}Às 14:05 vi.")), Err(Unread));
        // The commits' scan says so too, never fewer commits (review of #220, P8). In `read` the
        // patterns before it pass their limit first (measured: SHA passes it at about 1M
        // characters of hex, with OWNED, PR, NAMED and BARE), so its scan is pinned with one
        // that passes it.
        assert_eq!(every(&FAILED, &longer), Err(Unread));
        assert_eq!(
            every(&SHA, "Subiu abc1234 e def5678."),
            Ok(vec![(6, "abc1234".into()), (16, "def5678".into())])
        );
    }

    #[test]
    fn a_note_that_writes_down_it_was_not_done_proves_nothing_on_any_path() {
        // The false positive of 29/11: a check whose note says the request was not done, with a
        // time and an id of another tool that reads as a commit, left the list as done. A
        // deferral, a reminder, a retry, a plan, a not-ready, a pending or a failure proves
        // nothing either, whatever time, id, PR or commit it carries (reviews of #234).
        for note in [
            "Não foi feito: virou lembrete no duck-os para amanhã às 09:00 (ab12cd34).",
            "Não foi feito: ficou para segunda às 08:30, lembrete criado (0f1e2d3c).",
            "Nao foi feita às 10:00, ficou para depois.",
            "NÃO FOI FEITO às 10:00.",
            "Na\u{303}o foi feito às 10:00.",
            "Não fiz: o PR #12 segue aberto.",
            "Ainda não está feito; vi o /tmp/a/b.log às 10:00.",
            "Não foi concluído, só o commit abc1234 subiu.",
            "Não fizemos o vinimlo/loja#7 ainda.",
            "Virou lembrete no duck-os para amanhã às 09:00 (ab12cd34).",
            "Ficou para amanhã às 09:00, lembrete criado.",
            "Adiado para segunda às 08:30.",
            "Não foi possível: fica para amanhã às 09:00.",
            "Não consegui rodar; tento de novo às 10:00.",
            "Não rodei: ficou para 09:00.",
            "Nada foi feito ainda; vi o /tmp/a/b.log às 10:00.",
            "Não está pronto; conferi às 10:00.",
            "Não foi totalmente feito às 10:00.",
            "Não foi aplicado; vi às 10:00.",
            "Ele não o fez; vi às 10:00.",
            "Não foi mesclado: o PR #12 segue aberto, vi às 10:00.",
            "Não deu certo às 10:00.",
            "Reagendado para 09:00 (ab12cd34).",
            "Vou rodar às 10:00.",
            "Vamos subir o PR #12 às 10:00.",
            // second review
            "Não foi feito por falta de acesso; vi às 10:00.",
            "Não foi feito por enquanto; vi às 10:00.",
            "Não foi concluído por causa do CI, às 10:00.",
            "Não foi aprovado pelo CI às 10:00.",
            "Feito às 10:00, o bug não foi resolvido pelo #10 e sim por este.",
            "Não feito; vi às 10:00.",
            "Não concluído às 10:00.",
            "Não tinha sido feito; vi às 10:00.",
            "Juntei o PR #12, mas o deploy falhou às 10:00.",
            "O commit abc1234 subiu e o build quebrou.",
            "Ficou pra segunda às 08:30.",
            "Fica pra amanhã às 09:00.",
            "Ele vai rodar às 10:00.",
            "Será feito às 10:00.",
            "Rodo amanhã às 09:00.",
            "Agendado para 09:00 de segunda.",
            "Criei um lembrete no duck-os para 09:00.",
            "Falta o merge; conferi às 10:00.",
            "Pendente; conferi às 10:00.",
            "Não subi o deploy; conferi às 10:00.",
            "Não conferi; vi às 10:00 que segue igual.",
            "Não rodamos às 10:00.",
            "Ele não instalou às 10:00.",
            "Não houve deploy às 10:00.",
            "Não deu tempo às 10:00.",
            "A sessão vai subir o PR #12 às 10:00.",
            "Vi que falhou às 10:00.",
            "O log mostra que o deploy falhou às 10:00.",
            // third review: a done word says the action happened, not that it went well
            "Rodei às 10:00: erro de permissão.",
            "Rodei às 10:00: permissão negada.",
            "Rodei às 10:00: exit 1.",
            "Rodei às 10:00: falha no teste X.",
            "Rodei às 10:00: 3 testes falham.",
            "Rodei às 10:00 e nada funcionou.",
            "Rodei às 10:00 e o CI ficou vermelho.",
            "Rodei às 10:00 e deu ruim.",
            "Conferi às 10:00: segue aberto.",
            "Conferi às 10:00: ainda aberto.",
            "Conferi às 10:00: continua igual.",
            "Juntei o PR #12: erro no deploy.",
            // a done word that is no statement: a condition, a wish, an ongoing, a doubt, a half,
            // a negation after it
            "Se passar às 10:00, está feito.",
            "Quando estiver feito, aviso; 10:00.",
            "Espero que esteja feito às 10:00.",
            "Precisa ser feito às 10:00.",
            "A ser feito às 10:00.",
            "Deve ficar pronto às 10:00.",
            "Está sendo feito às 10:00.",
            "Rodando desde 10:00 (vi o /tmp/a/b.log).",
            "Pronto para rodar às 10:00.",
            "Talvez feito às 10:00.",
            "Acho que foi feito às 10:00.",
            "Ele disse que foi feito às 10:00.",
            "Quase pronto às 10:00.",
            "Parcialmente feito às 10:00.",
            "Metade feita às 10:00.",
            "Feito pela metade às 10:00.",
            "Instalado às 10:00? Não.",
            "FEITO NÃO; VI ÀS 10:00.",
            "feito.. só que não; 10:00",
            "Nem feito nem marcado; olhei às 10:00.",
            // fourth review: a negated past in -eu, and a fix negated
            "Rodei às 10:00; não resolveu.",
            "Apliquei às 10:00, mas não resolveu o erro.",
        ] {
            reads(note, &[], false);
        }
        // A reminder's id is no commit, as a request's is not.
        reads("Criei o lembrete ab12cd34 às 10:00.", &[], true);
    }

    #[test]
    fn a_time_or_a_file_proves_only_with_a_word_that_says_it_was_done_or_seen() {
        // The time alone is no observation: it may be a plan in words the rule does not know.
        for note in [
            "às 10:00.",
            "O arquivo /tmp/a/b.md.",
            "Segunda às 08:30, como combinado.",
            "Às 10:00 o deploy.",
        ] {
            reads(note, &[], false);
        }
        for note in [
            "Feito às 10:00: o relatório está em /tmp/a/b.md.",
            "Rodei às 14:05 e vi o resultado no /tmp/a/b.log.",
            "Instalado às 10:00, a janela abriu com a lista nova.",
            "Conferi às 10:00: a tarefa está no ar.",
            "Gravei em /tmp/saida.txt.",
            "Subiu às 10:00.",
            "O CI passou às 10:00.",
            "Apliquei o perfil às 10:00.",
            "Publicado às 10:00.",
            "Não falhou: vi o /tmp/a/b.log às 10:00.",
            "Feito às 10:00, nada ficou para depois.",
            "Feito às 10:00; nada quebrou.",
            "Rodei às 10:00: 1428 passaram, 0 falharam.",
            "Feito às 10:00, o teste que falhava agora passa.",
            "Rodei às 10:00 sem erro.",
            "Feito às 10:00; não falta nada.",
            "Feito às 10:00; o app não ficou travado.",
            "Rodei às 10:00; não deu erro.",
        ] {
            reads(note, &[], true);
        }
        reads("Rodei às 10:00: 1428 passaram, 10 falharam.", &[], false);
    }

    #[test]
    fn a_failure_the_work_repaired_leaves_a_pr_or_a_commit_to_confirm() {
        // A failure in a clause about what the fix repaired ("o argosd que não respondia") is no
        // failure of the work; one the note says happened ("mas o deploy falhou", "vi que
        // falhou") is.
        reads(
            "PR #12 mesclado, conserta o argosd que não respondia.",
            &[pr("12", None)],
            false,
        );
        reads(
            "Mesclado o #12, que conserta o build que quebrou às 22:00.",
            &[pr("12", None)],
            true,
        );
        reads(
            "Subiu no a5f3670b; o CI que caiu ontem voltou.",
            &[commit("a5f3670b")],
            false,
        );
        reads(
            "Juntei o PR #12; nenhum teste falhou.",
            &[pr("12", None)],
            false,
        );
        reads(
            "Juntei o PR #12, corrige o caso em que a janela não abria.",
            &[pr("12", None)],
            false,
        );
        reads("Juntei o PR #12.", &[pr("12", None)], false);
        reads(
            "Juntei o PR #12, corrige o erro de login.",
            &[pr("12", None)],
            false,
        );
        reads(
            "Juntei o PR #12, que conserta a falha no login.",
            &[pr("12", None)],
            false,
        );
    }

    #[test]
    fn what_a_pattern_read_is_read_by_no_other() {
        // Each was read by proof.py first, and each fails the reading of one of the review's
        // surviving mutants of #218.
        // The failure is read on the note as written: a link that says it failed counts.
        reads("Vi /tmp/saida.log; https://exemplo.test/falhou", &[], false);
        // "às" before "#N" names no repository.
        reads("Mesclado às #12.", &[pr("12", None)], false);
        // A link is read before an owner's #N: blanked, it leaves a space before what is glued to
        // it (a case of revisao-argos-217's).
        reads(
            "Ver https://github.com/dono/repo/pull/7dono/outro#9",
            &[pr("7", Some("dono/repo")), pr("9", Some("dono/outro"))],
            false,
        );
        // A commit is blanked: what follows it is no time.
        reads(
            "Subiu no commit abcd1e2:30 de hoje.",
            &[commit("abcd1e2")],
            false,
        );
    }
}
