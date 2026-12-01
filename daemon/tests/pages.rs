//! The old pages in argosd: every message of his that the book takes and every accepted turn go
//! to the file of their conversation, `pages {key, before?, nonce}` gives one page of the row's
//! current conversation to the window alone, and the file leaves with the row. The texts here are
//! invented.

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use argos_core::pages::{Entry, PAGE_TURNS, Who};
use argos_core::proto::{Message, Request};
use support::{Opts, TestClient, TestDaemon, reply_error, view};

fn home(d: &TestDaemon) -> PathBuf {
    d.socket().parent().unwrap().to_path_buf()
}

/// The conversation the row was born with: its file's name.
fn conversation_of(d: &TestDaemon, key: &str) -> String {
    let sessions = TestClient::current(&d.socket());
    view(&sessions, key)
        .claude_session_id
        .clone()
        .expect("a session born in argosd has its conversation")
}

/// Sends `text` as a finished turn of row `key`'s `conversation`, from inside its session, and
/// waits for the turn to be taken.
fn answer(d: &TestDaemon, c: &mut TestClient, key: &str, conversation: &str, text: &str) {
    let file = home(d).join("turno.md");
    fs::write(&file, text).unwrap();
    c.input(
        key,
        &format!(
            "turn {} {} {key} {conversation} {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            home(d).display(),
            file.display()
        ),
    );
    c.wait_text(key, "turn-exit:0");
}

/// Sends `text` as a message he typed in row `key`'s `conversation`, from inside its session, as
/// the plugin's `argosd ask` does.
fn ask(d: &TestDaemon, c: &mut TestClient, key: &str, conversation: &str, text: &str) {
    let file = home(d).join("pergunta.md");
    fs::write(&file, text).unwrap();
    c.input(
        key,
        &format!(
            "ask {} {} {key} {conversation} {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            home(d).display(),
            file.display()
        ),
    );
    c.wait_text(key, "ask-exit:0");
}

/// One page of `key`, by the window's `pages` request: the conversation, the entries and the
/// cursor. Every page echoes the cursor it answers.
fn page(
    c: &mut TestClient,
    key: &str,
    before: Option<u64>,
) -> (Option<String>, Vec<Entry>, Option<u64>) {
    let reply = c.request(Request::Pages {
        key: key.into(),
        before,
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
    match c.next_matching(
        |m| matches!(m, Message::Pages { key: k, .. } if k == key),
        Duration::from_secs(10),
    ) {
        Message::Pages {
            conversation,
            before: echoed,
            entries,
            older,
            ..
        } => {
            assert_eq!(echoed, before, "the page echoes the cursor it answers");
            (conversation, entries, older)
        }
        _ => unreachable!(),
    }
}

fn mode(p: &Path) -> u32 {
    fs::metadata(p).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_turn_goes_to_its_page_and_the_page_comes_back_over_the_socket() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let conversation = conversation_of(&d, &key);
    // Nothing written yet: the conversation, and no entry.
    assert_eq!(
        page(&mut c, &key, None),
        (Some(conversation.clone()), vec![], None)
    );
    let count = PAGE_TURNS as u64 + 1;
    for n in 1..=count {
        answer(
            &d,
            &mut c,
            &key,
            &conversation,
            &format!("Resposta inventada {n}."),
        );
    }
    let (got, entries, older) = page(&mut c, &key, None);
    assert_eq!(got.as_deref(), Some(conversation.as_str()));
    assert_eq!(entries.len(), PAGE_TURNS);
    assert!(entries.iter().all(|e| e.who == Who::Answer));
    assert_eq!(entries.last().unwrap().n, count);
    assert_eq!(
        entries.last().unwrap().text,
        format!("Resposta inventada {count}.")
    );
    assert_eq!(older, Some(2));
    let (_, first, start) = page(&mut c, &key, older);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].n, 1);
    assert_eq!(first[0].text, "Resposta inventada 1.");
    assert_eq!(start, None);
    let folder = home(&d).join("pages");
    let file = folder.join(format!("{conversation}.jsonl"));
    assert_eq!(mode(&folder), 0o700);
    assert_eq!(mode(&file), 0o600);
}

#[test]
fn his_message_goes_to_the_page_before_its_answer() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let conversation = conversation_of(&d, &key);
    ask(
        &d,
        &mut c,
        &key,
        &conversation,
        "como está a vitrine inventada?",
    );
    answer(
        &d,
        &mut c,
        &key,
        &conversation,
        "A vitrine inventada está de pé.",
    );
    // A command of his is not his message for the book, and not for the pages either.
    ask(&d, &mut c, &key, &conversation, "/segue");
    let (_, entries, older) = page(&mut c, &key, None);
    let got: Vec<(u64, Who, &str)> = entries
        .iter()
        .map(|e| (e.n, e.who, e.text.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            (1, Who::Him, "como está a vitrine inventada?"),
            (2, Who::Answer, "A vitrine inventada está de pé."),
        ]
    );
    assert_eq!(older, None);
}

#[test]
fn the_same_message_twice_in_the_same_second_is_one_entry() {
    // The book takes a message once by its conversation, second and text, and the pages take
    // what the book took: the plugin's ask sent twice writes one entry.
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let conversation = conversation_of(&d, &key);
    let file = home(&d).join("pergunta.md");
    fs::write(&file, "uma pergunta inventada, duas vezes").unwrap();
    c.input(
        &key,
        &format!(
            "twice {} {} {key} {conversation} {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            home(&d).display(),
            file.display()
        ),
    );
    c.wait_text(&key, "twice-exit:0");
    let (_, entries, _) = page(&mut c, &key, None);
    let got: Vec<(u64, Who, &str)> = entries
        .iter()
        .map(|e| (e.n, e.who, e.text.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![(1, Who::Him, "uma pergunta inventada, duas vezes")]
    );
}

#[test]
fn a_page_is_for_the_window_alone() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let conversation = conversation_of(&d, &key);
    ask(&d, &mut c, &key, &conversation, "uma pergunta inventada");
    // A program with no nonce, and one with a nonce not its own, hear the phrase, and no page.
    for nonce in ["", "00000000-0000-4000-8000-000000000000"] {
        let reply = c.request_as_is(Request::Pages {
            key: key.clone(),
            before: None,
            nonce: nonce.into(),
        });
        assert_eq!(
            reply_error(&reply).as_deref(),
            Some("Só a janela do Argos lê as páginas antigas."),
            "{nonce}"
        );
    }
    // The window reads it.
    assert_eq!(page(&mut c, &key, None).1.len(), 1);
}

#[test]
fn a_turn_of_an_id_that_is_no_conversation_writes_no_page() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    answer(&d, &mut c, &key, "c-inventada", "Feito.");
    assert!(!home(&d).join("pages").exists());
    let (_, entries, older) = page(&mut c, &key, None);
    assert!(entries.is_empty());
    assert_eq!(older, None);
}

#[test]
fn a_row_off_the_rail_has_no_page_and_its_file_left_with_it() {
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let conversation = conversation_of(&d, &key);
    answer(&d, &mut c, &key, &conversation, "Feito.");
    let file = home(&d).join("pages").join(format!("{conversation}.jsonl"));
    assert!(file.exists());
    let ended = c.request(Request::End {
        key: key.clone(),
        force: true,
    });
    assert_eq!(reply_error(&ended), None);
    c.next_sessions(|s| s.iter().any(|v| v.key == key && !v.open));
    // Closed, the row still has its page.
    assert_eq!(page(&mut c, &key, None).1.len(), 1);
    let dismissed = c.request(Request::Dismiss {
        key: key.clone(),
        force: true,
    });
    assert_eq!(reply_error(&dismissed), None);
    assert!(!file.exists());
    assert_eq!(page(&mut c, &key, None), (None, vec![], None));
    assert_eq!(page(&mut c, "nenhuma", None), (None, vec![], None));
}

/// Sends `text` as a part of a turn of row `key`'s `conversation` (`argosd turn --part`), a
/// message the session wrote before a tool, from inside its session.
fn part(
    d: &TestDaemon,
    c: &mut TestClient,
    key: &str,
    conversation: &str,
    text: &str,
    pendencias: Option<&str>,
) {
    let file = home(d).join("parte.md");
    fs::write(&file, text).unwrap();
    c.input(
        key,
        &format!(
            "part {} {} {key} {conversation} {} {}\r",
            env!("CARGO_BIN_EXE_argosd"),
            home(d).display(),
            file.display(),
            pendencias.unwrap_or("")
        ),
    );
    c.wait_text(key, "part-exit:0");
}

/// The last state line of each row, from the company message.
fn lines_of(c: &mut TestClient, profile: &str) -> std::collections::BTreeMap<String, String> {
    let id = c.send(Request::Company {
        profile: profile.into(),
    });
    let got = match c.next_matching(
        |m| matches!(m, Message::Company { .. }),
        Duration::from_secs(10),
    ) {
        Message::Company { lines, .. } => lines.into_iter().map(|(k, l)| (k, l.word)).collect(),
        _ => unreachable!(),
    };
    c.next_matching(
        |m| matches!(m, Message::Reply { id: i, .. } if *i == id),
        Duration::from_secs(10),
    );
    got
}

/// The answers argosd keeps of a row, oldest first (`turns`).
fn kept_of(c: &mut TestClient, key: &str) -> Vec<String> {
    let reply = c.request(Request::Turns { key: key.into() });
    assert_eq!(reply_error(&reply), None);
    match c.next_matching(
        |m| matches!(m, Message::Turns { key: k, .. } if k == key),
        Duration::from_secs(10),
    ) {
        Message::Turns { answers, .. } => answers.into_iter().map(|a| a.text).collect(),
        _ => unreachable!(),
    }
}

#[test]
fn a_part_with_the_final_s_text_and_the_final_make_one_request() {
    // A message the Stop sent back and the answer written again word for word: the same text has
    // the same ids, so the request is one.
    let d = TestDaemon::start(Opts::default());
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let conversation = conversation_of(&d, &key);
    let text = "Feito.\n\n> **Para você:** Regar a horta inventada.\n\n> **Estado:** livre";
    part(&d, &mut c, &key, &conversation, text, None);
    answer(&d, &mut c, &key, &conversation, text);
    let asked = c.pending_of(&key);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].repeats.is_empty(), "{asked:?}");
}

#[test]
fn a_turn_part_brings_its_requests_and_keeps_the_state_line() {
    // A message the session wrote before a tool, in the same turn: the final answer never had it,
    // and its requests never came in. A part brings them, and goes to the old pages as a part,
    // which no page shows. The state line, the answers kept, his book and the front stay the
    // final answer's.
    const PROFILE: &str = "perfil-teste";
    let d = TestDaemon::start(Opts {
        table: Some(format!("{PROFILE}\t{{root}}/work\npadrao\t{PROFILE}\n")),
        ..Opts::default()
    });
    let mut c = d.client();
    let (key, _) = c.start_session("teste-um", &d.work_str());
    let conversation = conversation_of(&d, &key);
    ask(
        &d,
        &mut c,
        &key,
        &conversation,
        "Como está a vitrine inventada?",
    );
    answer(
        &d,
        &mut c,
        &key,
        &conversation,
        "Feito.\n\n> **Estado:** livre",
    );
    ask(&d, &mut c, &key, &conversation, "E a horta inventada?");
    part(
        &d,
        &mut c,
        &key,
        &conversation,
        "Vou olhar antes.\n\n> **Para você:** Trocar a chave da horta.\n\n> **Estado:** andando · frente: a horta inventada · próximo: olhar · prova: nada",
        None,
    );
    let asked = c.pending_of(&key);
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].title, "Trocar a chave da horta");
    assert_eq!(
        lines_of(&mut c, PROFILE).get(&key).map(String::as_str),
        Some("livre")
    );
    assert_eq!(kept_of(&mut c, &key), ["Feito.\n\n> **Estado:** livre"]);
    let fronts = {
        let id = c.send(Request::Fronts {});
        let got = match c.next_matching(
            |m| matches!(m, Message::Fronts { .. }),
            Duration::from_secs(10),
        ) {
            Message::Fronts { fronts } => fronts,
            _ => unreachable!(),
        };
        c.next_matching(
            |m| matches!(m, Message::Reply { id: i, .. } if *i == id),
            Duration::from_secs(10),
        );
        got
    };
    assert!(fronts.iter().all(|f| f.key != key), "{fronts:?}");
    // His second message waits for the final answer: the part answers nothing in the book.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let book = argosd::asks_store::load(&home(&d), 30, now, argosd::utc_offset(now));
    let second = book
        .entries
        .iter()
        .find(|e| e.text == "E a horta inventada?")
        .unwrap();
    assert!(second.answer.is_none(), "{:?}", second.answer);
    // In the file as a part; on no page.
    let file = home(&d).join("pages").join(format!("{conversation}.jsonl"));
    let lines = fs::read_to_string(&file).unwrap();
    assert_eq!(lines.matches(r#""who":"part""#).count(), 1, "{lines}");
    let (_, entries, _) = page(&mut c, &key, None);
    assert!(entries.iter().all(|e| e.who != Who::Part));
    assert_eq!(entries.len(), 3, "his two messages and the answer");
    // An account whose Pendências are the duck-os': a part brings no request either.
    part(
        &d,
        &mut c,
        &key,
        &conversation,
        "> **Para você:** Regar a horta inventada.\n",
        Some("duck-os"),
    );
    assert_eq!(c.pending_of(&key).len(), 1);
}
