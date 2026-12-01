//! `argosd pending parity`: the report of the week of parity (`argos_core::parity`), read only.
//! It reads the old pages under `~/.argos/pages/` and asks the duck-os its page of requests once,
//! then the page of each conversation with old pages (`?session=`), which also brings what he
//! took off of it, up to a cap, one at a time with a pause: that server is what the Argos is
//! moving off, and one page of a conversation costs it about what one id did. It writes nothing
//! anywhere and needs no argosd: a file read and a few GETs. It prints counts and ids, never a
//! title.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

use argos_core::pages::Who;
use argos_core::parity::{self, File, Theirs};

use crate::mirror::{self, Fail};

/// The most conversations that miss an id looked up in a run.
pub const LOOKUPS_MAX: usize = 200;
/// The pause between two lookups.
const PAUSE: Duration = Duration::from_millis(100);
/// The whole page is seconds of work on a big table.
const PAGE_WITHIN: Duration = Duration::from_secs(30);
/// A conversation's page took from 0.8 to 5.3 s on his duck-os (29/11, 41 of them).
const LOOKUP_WITHIN: Duration = Duration::from_secs(10);

/// The files of old pages, each with its answers from `since` on.
fn files(home: &Path, since: Option<i64>) -> Result<Vec<File>, String> {
    let folder = crate::pages_store::folder(home);
    let read = fs::read_dir(&folder).map_err(|e| format!("Não li {}: {e}", folder.display()))?;
    let mut names: Vec<String> = read
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".jsonl").map(str::to_string))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for conversation in names {
        let entries = crate::pages_store::all(home, &conversation)
            .map_err(|e| format!("Não li as páginas de {conversation}: {}", e.kind()))?;
        let kept: Vec<_> = entries
            .into_iter()
            .filter(|e| since.is_none_or(|s| e.at >= s))
            .collect();
        let Some(first) = kept.first() else {
            continue;
        };
        out.push(File {
            conversation,
            start: first.at,
            answers: kept
                .iter()
                .filter(|e| matches!(e.who, Who::Answer | Who::Part))
                .map(|e| (e.at, e.text.clone()))
                .collect(),
        });
    }
    Ok(out)
}

/// How the lookups went: conversations asked, failed and left out, and the ids the first page
/// did not bring that a conversation's page did (`found`) or did not (`absent`: gone, or never
/// his).
#[derive(Default)]
struct Lookups {
    asked: usize,
    found: usize,
    absent: usize,
    failed: usize,
    left_out: usize,
    /// The lookups stopped after this many failures in a row.
    stopped: bool,
}

/// After this many lookups in a row that fail, the rest is left unchecked: a duck-os that takes
/// the connection and never answers would cost the cap times the lookup's deadline.
const FAILS_IN_A_ROW: usize = 3;

/// The report, or why not, in a sentence.
pub fn run(
    home: &Path,
    addr: &str,
    since: Option<i64>,
    max: usize,
    offset: i64,
) -> Result<String, String> {
    run_paced(home, addr, since, max, offset, PAUSE, LOOKUP_WITHIN)
}

fn run_paced(
    home: &Path,
    addr: &str,
    since: Option<i64>,
    max: usize,
    offset: i64,
    pause: Duration,
    within: Duration,
) -> Result<String, String> {
    let files = files(home, since)?;
    let page = mirror::get(addr, "/api/terminal/jobs", PAGE_WITHIN).map_err(Fail::sentence)?;
    let read = parity::theirs_of_page(&page)?;
    let on_page = read.theirs.len();
    let mut theirs: Vec<Theirs> = read.theirs;
    let mut lookups = Lookups::default();
    let mut unchecked: Vec<String> = Vec::new();
    let mut fails = 0;
    let mut have: HashSet<String> = theirs.iter().map(|t| t.id.clone()).collect();
    // The cap counts the conversations that miss an id; the others are asked for what he took
    // off of them, which only their own page brings.
    let mut capped = 0;
    let mut first = true;
    for file in &files {
        let missing: Vec<String> = parity::expected(std::slice::from_ref(file))
            .into_iter()
            .filter(|id| !have.contains(id))
            .collect();
        let over = !missing.is_empty() && capped >= max;
        if over || lookups.stopped {
            if over {
                lookups.left_out += 1;
            }
            unchecked.extend(missing);
            continue;
        }
        if !missing.is_empty() {
            capped += 1;
        }
        if !first {
            thread::sleep(pause);
        }
        first = false;
        lookups.asked += 1;
        let path = format!("/api/terminal/jobs?session={}", file.conversation);
        let page = mirror::get(addr, &path, within)
            .map_err(|_| ())
            .and_then(|body| parity::theirs_of_page(&body).map_err(|_| ()));
        match page {
            Ok(read) => {
                fails = 0;
                // A waiting one is on both pages: it counts once.
                for t in read.theirs {
                    if have.insert(t.id.clone()) {
                        theirs.push(t);
                    }
                }
                for id in missing {
                    if have.contains(&id) {
                        lookups.found += 1;
                    } else {
                        lookups.absent += 1;
                    }
                }
            }
            Err(()) => {
                fails += 1;
                lookups.failed += 1;
                unchecked.extend(missing);
                lookups.stopped = fails >= FAILS_IN_A_ROW;
            }
        }
    }
    let mut report = parity::compare(&files, &theirs, &unchecked);
    report.unknown_kind = read.unknown_kind;
    let from = files.iter().map(|f| f.start).min();
    let to = files
        .iter()
        .flat_map(|f| f.answers.iter().map(|a| a.0))
        .max();
    let mut out = String::from("Paridade das Pendências, só leitura\n");
    out.push_str(&match (from, to) {
        (Some(a), Some(b)) => format!("janela: das {} às {}\n", clock(a, offset), clock(b, offset)),
        _ => "janela: nenhuma página guardada\n".to_string(),
    });
    out.push_str(&format!(
        "duck-os: {on_page} pedidos na página · {} conversas buscadas ({} sem leitura) · {} deixadas de fora pelo teto de {max} · dos ids que a página não trouxe, {} achados e {} que ele não tem\n",
        lookups.asked,
        lookups.failed,
        lookups.left_out,
        lookups.found,
        lookups.absent,
    ));
    out.push_str("só no duck-os conta também o que ele já tirou (done) nas conversas buscadas\n");
    if lookups.stopped {
        out.push_str(&format!(
            "as buscas por conversa pararam depois de {FAILS_IN_A_ROW} falhas seguidas\n"
        ));
    }
    out.push_str(&report.text());
    Ok(out)
}

/// `dd/mm hh:mm:ss` on his clock.
fn clock(at: i64, offset: i64) -> String {
    let local = at + offset;
    let days = local.div_euclid(86_400);
    let s = local.rem_euclid(86_400);
    let (_, m, d) = civil(days);
    format!(
        "{d:02}/{m:02} {:02}:{:02}:{:02}",
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}

/// A date of the proleptic Gregorian calendar from days since 1970-01-01.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    const CONV: &str = "11111111-1111-4111-8111-111111111111";

    /// A duck-os that answers its page, then each lookup in turn, and counts what it was asked.
    /// It waits 5 s at most for the next one, so a run that asks less fails instead of hanging.
    fn duckos(
        page: String,
        lookups: Vec<&'static str>,
    ) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        listener.set_nonblocking(true).unwrap();
        let handle = thread::spawn(move || {
            let mut asked = Vec::new();
            let answers = std::iter::once(page).chain(lookups.into_iter().map(str::to_string));
            for body in answers {
                let until = std::time::Instant::now() + Duration::from_secs(5);
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(_) if std::time::Instant::now() < until => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => return asked,
                    }
                };
                stream.set_nonblocking(false).unwrap();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap();
                let line = String::from_utf8_lossy(&buf[..n])
                    .lines()
                    .next()
                    .unwrap()
                    .to_string();
                asked.push(line);
                let reply = if body == "404" {
                    "HTTP/1.1 404 Not Found\r\ncontent-length: 2\r\n\r\n{}".to_string()
                } else {
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{body}",
                        body.len()
                    )
                };
                stream.write_all(reply.as_bytes()).unwrap();
            }
            asked
        });
        (addr, handle)
    }

    const CONV2: &str = "22222222-2222-4222-8222-222222222222";
    const CONV3: &str = "33333333-3333-4333-8333-333333333333";

    fn write_pages(home: &Path, lines: &[(u64, i64, &str, &str)]) {
        write_pages_of(home, CONV, lines);
    }

    fn write_pages_of(home: &Path, conv: &str, lines: &[(u64, i64, &str, &str)]) {
        let folder = crate::pages_store::folder(home);
        fs::create_dir_all(&folder).unwrap();
        let body: String = lines
            .iter()
            .map(|(n, at, who, text)| {
                format!(
                    "{}\n",
                    serde_json::json!({"n": n, "at": at, "who": who, "text": text})
                )
            })
            .collect();
        fs::write(folder.join(format!("{conv}.jsonl")), body).unwrap();
    }

    #[test]
    fn the_parts_of_a_turn_are_read_with_its_answers_and_his_prompts_are_not() {
        // A message the session wrote before a tool goes to the pages as a part: the duck-os
        // keeps it as an entry of the turn, and its requests have an id there too.
        let home = tempfile::tempdir().unwrap();
        write_pages(
            home.path(),
            &[
                (1, 100, "him", "Como está a horta?"),
                (2, 101, "part", "Vou olhar antes."),
                (3, 102, "answer", "Feito."),
            ],
        );
        let got = files(home.path(), None).unwrap();
        assert_eq!(got.len(), 1);
        let texts: Vec<&str> = got[0].answers.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(texts, ["Vou olhar antes.", "Feito."]);
    }

    fn job(id: &str, conv: &str, title: &str, at: &str) -> String {
        format!(
            r#"{{"id":"{id}","sessionId":"{conv}","kind":"task","title":"{title}","commands":[],"askedAt":"{at}","repeats":[]}}"#
        )
    }

    #[test]
    fn a_run_reads_the_page_then_each_conversation_up_to_the_cap() {
        let home = tempfile::tempdir().unwrap();
        let one = "> **Para você:** Rodar um.\n";
        let two = "> **Para você:** Rodar dois.\n";
        let three = "> **Para você:** Rodar três.\n";
        let four = "> **Para você:** Rodar quatro.\n";
        write_pages(
            home.path(),
            &[
                (1, 1_000, "him", "pedido inventado"),
                (2, 1_010, "answer", one),
                (3, 1_020, "answer", two),
                (4, 1_030, "answer", three),
            ],
        );
        write_pages_of(home.path(), CONV2, &[(1, 1_040, "answer", four)]);
        // A third conversation whose request the first page brings: it misses no id, so it is
        // asked past the cap, for what he took off of it.
        let five = "> **Para você:** Rodar cinco.\n";
        write_pages_of(home.path(), CONV3, &[(1, 1_050, "answer", five)]);
        let five_id = parity::duckos_id(CONV3, five, 0);
        let one_id = parity::duckos_id(CONV, one, 0);
        let two_id = parity::duckos_id(CONV, two, 0);
        let other = "0123456789abcdef";
        let waiting = "eeeeeeeeeeeeeeee";
        let page = format!(
            r#"{{"here":[{},{}],"elsewhere":[{}],"done":[],"cleared":[]}}"#,
            job(&one_id, CONV, "Rodar um", "1970-01-01T00:16:51Z"),
            job(waiting, CONV, "Espera", "1970-01-01T00:18:30Z"),
            job(&five_id, CONV3, "Rodar cinco", "1970-01-01T00:17:31Z"),
        );
        // The conversation's page brings what he took off of it: one the Argos has, and one
        // it does not. The third answer's request is in neither page: he never had it.
        let of_conv = Box::leak(
            format!(
                r#"{{"here":[{},{}],"elsewhere":[],"done":[{},{}],"cleared":[]}}"#,
                job(&one_id, CONV, "Rodar um", "1970-01-01T00:16:51Z"),
                job(waiting, CONV, "Espera", "1970-01-01T00:18:30Z"),
                job(&two_id, CONV, "Rodar dois", "1970-01-01T00:17:01Z"),
                job(other, CONV, "Outro", "1970-01-01T00:18:00Z"),
            )
            .into_boxed_str(),
        );
        let of_three = r#"{"here":[],"elsewhere":[],"done":[],"cleared":[]}"#;
        let (addr, server) = duckos(page, vec![of_conv, of_three]);
        let out = run_paced(
            home.path(),
            &addr,
            None,
            1,
            0,
            Duration::ZERO,
            LOOKUP_WITHIN,
        )
        .unwrap();
        let asked = server.join().unwrap();
        assert_eq!(asked.len(), 3, "{asked:?}");
        assert_eq!(asked[0], "GET /api/terminal/jobs HTTP/1.1");
        assert_eq!(
            asked[1],
            format!("GET /api/terminal/jobs?session={CONV} HTTP/1.1")
        );
        assert_eq!(
            asked[2],
            format!("GET /api/terminal/jobs?session={CONV3} HTTP/1.1")
        );
        assert!(
            out.contains("2 conversas buscadas (0 sem leitura) · 1 deixadas de fora pelo teto de 1 · dos ids que a página não trouxe, 1 achados e 1 que ele não tem"),
            "{out}"
        );
        assert!(
            out.contains(
                "só no duck-os conta também o que ele já tirou (done) nas conversas buscadas\n"
            ),
            "{out}"
        );
        assert!(out.contains("iguais: 3"), "{out}");
        assert!(out.contains("só no Argos: 1"), "{out}");
        // The waiting one both pages bring counts once.
        assert!(
            out.contains(&format!("só no duck-os: 2 · {waiting} {other}\n")),
            "{out}"
        );
        assert!(
            out.contains(&format!(
                "(o teto ou a busca falhou), fora da conta: 1 · {}",
                parity::duckos_id(CONV2, four, 0)
            )),
            "{out}"
        );
        assert!(
            out.contains("janela: das 01/01 00:16:40 às 01/01 00:17:30"),
            "{out}"
        );
        assert!(
            !out.contains("Rodar")
                && !out.contains("inventado")
                && !out.contains("Outro")
                && !out.contains("Espera"),
            "{out}"
        );
    }

    /// One conversation per answer, each with its own file.
    fn conversations(home: &Path, n: usize) -> Vec<String> {
        (0..n)
            .map(|i| {
                let conv = format!("{i:08x}-1111-4111-8111-111111111111");
                let text = format!("> **Para você:** Rodar {i}.\n");
                write_pages_of(home, &conv, &[(1, 1_010 + i as i64, "answer", &text)]);
                conv
            })
            .collect()
    }

    #[test]
    fn lookups_stop_after_three_failures_in_a_row() {
        let home = tempfile::tempdir().unwrap();
        conversations(home.path(), 5);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let server = thread::spawn(move || {
            let page = r#"{"here":[],"elsewhere":[],"done":[],"cleared":[]}"#;
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{page}",
                page.len()
            );
            stream.write_all(reply.as_bytes()).unwrap();
            drop(stream);
            // Takes each lookup and never answers it.
            let mut held = Vec::new();
            listener.set_nonblocking(true).unwrap();
            let until = std::time::Instant::now() + Duration::from_secs(3);
            while std::time::Instant::now() < until {
                if let Ok((stream, _)) = listener.accept() {
                    held.push(stream);
                }
                thread::sleep(Duration::from_millis(10));
            }
            held.len()
        });
        let out = run_paced(
            home.path(),
            &addr,
            None,
            10,
            0,
            Duration::ZERO,
            Duration::from_millis(200),
        )
        .unwrap();
        assert_eq!(server.join().unwrap(), 3, "{out}");
        assert!(
            out.contains("as buscas por conversa pararam depois de 3 falhas seguidas"),
            "{out}"
        );
        assert!(
            out.contains("3 conversas buscadas (3 sem leitura)"),
            "{out}"
        );
        assert!(
            out.contains("(o teto ou a busca falhou), fora da conta: 5"),
            "{out}"
        );
        assert!(out.contains("só no Argos: 0"), "{out}");
    }

    #[test]
    fn a_lookup_that_reads_starts_the_count_of_failures_again() {
        let home = tempfile::tempdir().unwrap();
        let convs = conversations(home.path(), 6);
        let empty = r#"{"here":[],"elsewhere":[],"done":[],"cleared":[]}"#.to_string();
        let found = parity::duckos_id(&convs[2], "> **Para você:** Rodar 2.\n", 0);
        let of_conv = format!(
            r#"{{"here":[],"elsewhere":[],"done":[{}],"cleared":[]}}"#,
            job(&found, &convs[2], "Rodar 2", "1970-01-01T00:16:52Z")
        );
        // Fail, fail, read, fail, fail, read: never three failures in a row.
        let replies = [
            (200, empty.clone()),
            (500, String::new()),
            (500, String::new()),
            (200, of_conv),
            (500, String::new()),
            (500, String::new()),
            (200, empty),
        ];
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let server = thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            let mut asked = 0;
            let until = std::time::Instant::now() + Duration::from_secs(3);
            while asked < replies.len() && std::time::Instant::now() < until {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let (code, body) = &replies[asked];
                let reply = format!(
                    "HTTP/1.1 {code} X\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(reply.as_bytes()).unwrap();
                asked += 1;
            }
            asked
        });
        let out = run_paced(
            home.path(),
            &addr,
            None,
            10,
            0,
            Duration::ZERO,
            Duration::from_secs(1),
        )
        .unwrap();
        assert_eq!(server.join().unwrap(), 7, "{out}");
        assert!(!out.contains("pararam"), "{out}");
        assert!(
            out.contains("6 conversas buscadas (4 sem leitura) · 0 deixadas de fora pelo teto de 10 · dos ids que a página não trouxe, 1 achados e 1 que ele não tem"),
            "{out}"
        );
        assert!(
            out.contains("(o teto ou a busca falhou), fora da conta: 4"),
            "{out}"
        );
    }

    #[test]
    fn a_duckos_that_is_down_is_said() {
        let home = tempfile::tempdir().unwrap();
        write_pages(
            home.path(),
            &[(1, 1_000, "answer", "> **Para você:** Um.\n")],
        );
        let addr = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .to_string();
        assert_eq!(
            run_paced(
                home.path(),
                &addr,
                None,
                10,
                0,
                Duration::ZERO,
                LOOKUP_WITHIN
            )
            .unwrap_err(),
            "o duck-os não respondeu"
        );
    }
}
