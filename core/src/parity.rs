//! The parity of the Pendências: the requests the Argos reads from the answers the argosd keeps in
//! its old pages (`pages.rs`), side by side with the ones the duck-os holds for the same
//! conversations, for the week of parity before he chooses the source (spec 2026-11-17 §4.3).
//! Read only: nothing here enters a list, and the report says counts and ids, never his text.
//!
//! Both sides name a request by the same three things, its conversation, the whole answer and its
//! order in it: the duck-os by SHA-256 (`job_id`), the Argos by FNV-1a (`pending::arrival_id`).
//! So the id the duck-os gave a request is known from the stored answer, when the text it got is
//! the same byte for byte; when not (the 32 KiB cut of a page, another copy of the turn), the pair
//! falls back to the conversation, the kind and the title.

use std::collections::{HashMap, HashSet};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::answer;
use crate::panorama::parse_at;
use crate::pending::{Kind, named, squeeze};

/// How near a file's first page, before or after it, a duck-os request left unpaired counts as
/// before the pages. The duck-os reads a resumed conversation's older answers at once and stamps
/// them the second it first sees it, which is about the first page's: a request of the first
/// page's own answer pairs by id, and one unpaired that near is that history. The limit: one the
/// Argos read differently in that first minute is out of the count too.
pub const SLACK: i64 = 60;

/// A conversation's file of old pages: when its first entry is, and its answers.
pub struct File {
    pub conversation: String,
    /// The `at` of the file's first entry: what the duck-os asked before it has no page here.
    pub start: i64,
    /// Each `answer` and `part` entry (a message written before a tool), `(at, text)`, oldest first.
    pub answers: Vec<(i64, String)>,
}

/// A request the duck-os holds, as its page or its copy says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theirs {
    pub id: String,
    pub conversation: String,
    pub kind: Kind,
    pub title: String,
    pub commands: Vec<String>,
    pub asked_at: Option<i64>,
}

/// What matched and what did not, by the duck-os's ids.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Report {
    /// Files of old pages read.
    pub conversations: usize,
    /// Answers in them.
    pub answers: usize,
    /// Requests the Argos reads in those answers.
    pub asked: usize,
    /// The same id, kind, title and commands.
    pub same: Vec<String>,
    pub kind_differs: Vec<String>,
    pub title_differs: Vec<String>,
    pub commands_differ: Vec<String>,
    /// No request with the id, one of the same conversation, kind and title: `(the id the Argos
    /// expected, the duck-os's)`.
    pub by_title: Vec<(String, String)>,
    /// The id the duck-os would have given it.
    pub only_argos: Vec<String>,
    /// Asked in a conversation with a file, from its first page on.
    pub only_duckos: Vec<String>,
    /// Asked in a conversation with a file, before its first page or unpaired within `SLACK` of
    /// it: out of the count.
    pub before_pages: usize,
    /// Asked in a conversation with no file: out of the count.
    pub other_conversations: usize,
    /// Read by the Argos, not on the duck-os's page and not looked up (the cap, a failed lookup):
    /// not known to differ, so out of the count.
    pub unchecked: Vec<String>,
    /// Requests of the duck-os of a kind this rule does not read: out of the count.
    pub unknown_kind: usize,
}

/// The id the duck-os gives the request of `order` in `text` (`backend/app/terminal/jobs.py`,
/// `job_id`): 16 hex characters of SHA-256.
pub fn duckos_id(conversation: &str, text: &str, order: u32) -> String {
    let digest = Sha256::digest(format!("{conversation}\0{text}\0{order}").as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// A request the Argos reads, with the id the duck-os would give it.
struct Ours {
    id: String,
    conversation: String,
    kind: Kind,
    title: String,
    commands: Vec<String>,
}

/// The requests the Argos reads, once each: the same answer kept twice in a conversation is one
/// row of the duck-os.
fn ours(files: &[File]) -> Vec<Ours> {
    let mut out = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    for file in files {
        for (_, text) in &file.answers {
            for asked in answer::requests(text) {
                let id = duckos_id(&file.conversation, text, asked.order);
                if !ids.insert(id.clone()) {
                    continue;
                }
                out.push(Ours {
                    id,
                    conversation: file.conversation.clone(),
                    kind: asked.kind,
                    title: asked.title,
                    commands: asked.commands,
                });
            }
        }
    }
    out
}

/// Every id the duck-os would hold for the answers of `files`, in order: what to look up by id
/// when its page does not bring it (one he took off).
pub fn expected(files: &[File]) -> Vec<String> {
    ours(files).into_iter().map(|o| o.id).collect()
}

fn same_commands(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| squeeze(x) == squeeze(y))
}

/// The two sides, side by side. A duck-os request pairs with one of the Argos at most.
/// `unchecked`: the ids the duck-os was not asked about (`Report::unchecked`).
pub fn compare(files: &[File], theirs: &[Theirs], unchecked: &[String]) -> Report {
    let ours = ours(files);
    let mut report = Report {
        conversations: files.len(),
        answers: files.iter().map(|f| f.answers.len()).sum(),
        asked: ours.len(),
        ..Report::default()
    };
    let by_id: HashMap<&str, &Theirs> = theirs.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut paired: HashSet<&str> = HashSet::new();
    let mut unpaired: Vec<&Ours> = Vec::new();
    for o in &ours {
        let Some(t) = by_id.get(o.id.as_str()) else {
            unpaired.push(o);
            continue;
        };
        paired.insert(t.id.as_str());
        let list = if t.kind != o.kind {
            &mut report.kind_differs
        } else if named(&t.title) != named(&o.title) {
            &mut report.title_differs
        } else if !same_commands(&t.commands, &o.commands) {
            &mut report.commands_differ
        } else {
            &mut report.same
        };
        list.push(o.id.clone());
    }
    for o in unpaired {
        let found = theirs.iter().find(|t| {
            !paired.contains(t.id.as_str())
                && t.conversation == o.conversation
                && t.kind == o.kind
                && named(&t.title) == named(&o.title)
        });
        match found {
            Some(t) => {
                paired.insert(t.id.as_str());
                report.by_title.push((o.id.clone(), t.id.clone()));
            }
            None if unchecked.contains(&o.id) => report.unchecked.push(o.id.clone()),
            None => report.only_argos.push(o.id.clone()),
        }
    }
    let starts: HashMap<&str, i64> = files
        .iter()
        .map(|f| (f.conversation.as_str(), f.start))
        .collect();
    for t in theirs.iter().filter(|t| !paired.contains(t.id.as_str())) {
        match starts.get(t.conversation.as_str()) {
            None => report.other_conversations += 1,
            Some(&start) if t.asked_at.is_some_and(|at| at <= start + SLACK) => {
                report.before_pages += 1
            }
            Some(_) => report.only_duckos.push(t.id.clone()),
        }
    }
    report
}

fn line(out: &mut String, label: &str, ids: &[String]) {
    out.push_str(&format!("{label}: {}", ids.len()));
    if !ids.is_empty() {
        out.push_str(&format!(" · {}", ids.join(" ")));
    }
    out.push('\n');
}

impl Report {
    /// The report as he reads it: counts, then the ids of each kind of mismatch.
    pub fn text(&self) -> String {
        let mut out = format!(
            "conversas com páginas: {} · respostas: {} · pedidos lidos pelo Argos: {}\n",
            self.conversations, self.answers, self.asked
        );
        out.push_str(&format!("iguais: {}\n", self.same.len()));
        line(&mut out, "tipo diferente", &self.kind_differs);
        line(&mut out, "título diferente", &self.title_differs);
        line(&mut out, "comandos diferentes", &self.commands_differ);
        let pairs: Vec<String> = self
            .by_title
            .iter()
            .map(|(a, b)| format!("{a}={b}"))
            .collect();
        line(
            &mut out,
            "só pelo título, o texto da resposta difere (Argos=duck-os)",
            &pairs,
        );
        line(&mut out, "só no Argos", &self.only_argos);
        line(&mut out, "só no duck-os", &self.only_duckos);
        line(
            &mut out,
            "não conferidos no duck-os (o teto ou a busca falhou), fora da conta",
            &self.unchecked,
        );
        out.push_str(&format!(
            "do duck-os, fora da conta: {} antes da primeira página da conversa, {} em conversas sem página, {} de um tipo que não leio\n",
            self.before_pages, self.other_conversations, self.unknown_kind
        ));
        out
    }
}

fn text_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// A job and then its repeats into `out`; one of a kind this rule does not read is counted in
/// `unknown`, and its repeats still read.
fn one(job: &Value, out: &mut Vec<Theirs>, unknown: &mut usize) -> Result<(), String> {
    let id = text_of(job, "id").ok_or("um pedido sem id")?;
    let kind = match text_of(job, "kind") {
        Some("task") => Some(Kind::Task),
        Some("decision") => Some(Kind::Decision),
        _ => None,
    };
    match kind {
        None => *unknown += 1,
        Some(kind) => out.push(Theirs {
            id: id.to_string(),
            conversation: text_of(job, "sessionId").unwrap_or_default().to_string(),
            kind,
            title: text_of(job, "title").unwrap_or_default().to_string(),
            commands: job
                .get("commands")
                .and_then(Value::as_array)
                .map(|c| {
                    c.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            asked_at: text_of(job, "askedAt").and_then(|at| parse_at(at, 0)),
        }),
    }
    for repeat in job
        .get("repeats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        one(repeat, out, unknown)?;
    }
    Ok(())
}

/// What the duck-os's page brings: its requests, and how many were of a kind not read.
#[derive(Debug, Default)]
pub struct Read {
    pub theirs: Vec<Theirs>,
    pub unknown_kind: usize,
}

/// The requests of the duck-os's page (`GET /api/terminal/jobs`): what waits here and elsewhere,
/// the done of the page's conversation and the fold, each with its repeats.
pub fn theirs_of_page(json: &str) -> Result<Read, String> {
    let page: Value =
        serde_json::from_str(json).map_err(|_| "a página do duck-os não é JSON".to_string())?;
    let mut read = Read::default();
    let mut any = false;
    for list in ["here", "elsewhere", "done", "cleared"] {
        let Some(jobs) = page.get(list).and_then(Value::as_array) else {
            continue;
        };
        any = true;
        for job in jobs {
            one(job, &mut read.theirs, &mut read.unknown_kind)?;
        }
    }
    if !any {
        return Err("a página do duck-os não traz pedidos".to_string());
    }
    Ok(read)
}

/// A request's own copy (`GET /api/terminal/jobs/<id>`); one of a kind not read is no copy.
pub fn theirs_of_copy(json: &str) -> Result<Theirs, String> {
    let copy: Value =
        serde_json::from_str(json).map_err(|_| "a cópia do duck-os não é JSON".to_string())?;
    let job = copy
        .get("job")
        .ok_or("a cópia do duck-os não traz o pedido")?;
    let mut flat = job.clone();
    if let Some(map) = flat.as_object_mut() {
        map.remove("repeats");
    }
    let (mut out, mut unknown) = (Vec::new(), 0);
    one(&flat, &mut out, &mut unknown)?;
    out.pop()
        .ok_or_else(|| "a cópia do duck-os traz um pedido de um tipo que não leio".to_string())
}
