//! Records the real Claude Code drawing the reading's pieces, for the window's piece tests
//! (spec 2026-11-04, "Guarda"). A stub of the Messages API on loopback answers with a canned
//! reply (`tests/fixtures/claude/answer.md`), so no account and no tokens are spent; `claude
//! --bare` skips hooks, plugins and CLAUDE.md. Ignored: `make record-claude` runs it, by hand,
//! when Claude Code changes. It writes `tests/fixtures/claude/pieces.live.bin` and `version.txt`;
//! the second answer (`answer-list-callout.md`) writes its own files, with its own version.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde_json::{Value, json};

const COLS: u16 = 110;
const ROWS: u16 = 30;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/claude")
}

fn claude() -> String {
    std::env::var("CLAUDE_BIN")
        .unwrap_or_else(|_| format!("{}/.local/bin/claude", std::env::var("HOME").unwrap()))
}

/// One server-sent event of the Messages API.
fn event(name: &str, data: Value) -> String {
    format!("event: {name}\ndata: {data}\n\n")
}

fn start() -> String {
    event(
        "message_start",
        json!({"type": "message_start", "message": {"id": "msg_fixture", "type": "message", "role": "assistant",
            "model": "claude-haiku-4-5", "content": [], "stop_reason": null, "stop_sequence": null,
            "usage": {"input_tokens": 10, "output_tokens": 1}}}),
    )
}

fn stop(reason: &str) -> Vec<String> {
    vec![
        event(
            "content_block_stop",
            json!({"type": "content_block_stop", "index": 0}),
        ),
        event(
            "message_delta",
            json!({"type": "message_delta", "delta": {"stop_reason": reason, "stop_sequence": null},
                "usage": {"output_tokens": 50}}),
        ),
        event("message_stop", json!({"type": "message_stop"})),
    ]
}

/// A text reply in about `chunks` pieces, as a model streams it.
fn text(reply: &str, chunks: usize) -> Vec<String> {
    let chars: Vec<char> = reply.chars().collect();
    let step = (chars.len() / chunks).max(1);
    let mut out = vec![
        start(),
        event(
            "content_block_start",
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        ),
    ];
    for piece in chars.chunks(step) {
        let piece: String = piece.iter().collect();
        out.push(event(
            "content_block_delta",
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": piece}}),
        ));
    }
    out.extend(stop("end_turn"));
    out
}

/// The calls of the Bash tool the stub makes, in one message: the first prints eight plain lines,
/// the second is too wide for the terminal, the third takes two lines, the fourth five, and the
/// fifth is one word wider than the terminal, and the last has a character two cells wide. Only `printf`, the one
/// command the recording allows.
const CALLS: [&str; 6] = [
    "printf 'saida %s\\n' 1 2 3 4 5 6 7 8",
    "printf '%s %s\\n' \"um texto longo o bastante para passar das cento e dez colunas do terminal\" ./pasta/do/arquivo.txt && printf 'fim\\n'",
    "printf 'um\\n'\nprintf 'dois\\n' --",
    "printf 'a\\n'\nprintf 'b\\n'\nprintf 'c\\n'\nprintf 'd\\n'\nprintf 'e\\n'",
    "printf '%s\\n' alfa-bravo-charlie-delta-echo-foxtrot-golf-hotel-india-juliett-kilo-lima-mike-november-oscar-papa-quebec-romeo-sierra-tango-uniform-victor-whiskey-xray-yankee-zulu-alfa-bravo-charlie-delta-echo-foxtrot-golf-hotel-india-juliett-kilo-lima-mike-november",
    "printf '🚀 %s\\n' \"pronto\" --",
];

fn tool(calls: &[&str]) -> Vec<String> {
    let mut out = vec![start()];
    for (index, command) in calls.iter().enumerate() {
        let input = json!({"command": command, "description": "Print some lines"});
        out.push(event(
            "content_block_start",
            json!({"type": "content_block_start", "index": index,
                "content_block": {"type": "tool_use", "id": format!("toolu_fixture{index}"), "name": "Bash", "input": {}}}),
        ));
        out.push(event(
            "content_block_delta",
            json!({"type": "content_block_delta", "index": index,
                "delta": {"type": "input_json_delta", "partial_json": input.to_string()}}),
        ));
        out.push(event(
            "content_block_stop",
            json!({"type": "content_block_stop", "index": index}),
        ));
    }
    // The stop of the first block again would close nothing; the rest of `stop` ends the message.
    out.extend(stop("tool_use").into_iter().skip(1));
    out
}

/// The kinds of content in the last message of the user.
fn last_user_kinds(body: &Value) -> Vec<String> {
    let messages = body["messages"].as_array().cloned().unwrap_or_default();
    let Some(last) = messages.iter().rev().find(|m| m["role"] == "user") else {
        return vec![];
    };
    match &last["content"] {
        Value::String(_) => vec!["text".into()],
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["type"].as_str().map(String::from))
            .collect(),
        _ => vec![],
    }
}

fn serve(mut stream: TcpStream, answer: &str, calls: &[&str], answered: &AtomicBool) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut head = String::new();
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
        if head.is_empty() {
            head = line.clone();
        }
        if line == "\r\n" {
            break;
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).ok();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let json_reply = |stream: &mut TcpStream, value: Value| {
        let text = value.to_string();
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
            text.len()
        );
    };
    if !head.starts_with("POST") || head.contains("count_tokens") {
        json_reply(&mut stream, json!({"input_tokens": 10}));
        return;
    }
    if body["stream"] != true {
        json_reply(
            &mut stream,
            json!({"id": "msg_fixture", "type": "message", "role": "assistant", "model": "claude-haiku-4-5",
                "content": [{"type": "text", "text": "Teste"}], "stop_reason": "end_turn", "stop_sequence": null,
                "usage": {"input_tokens": 10, "output_tokens": 1}}),
        );
        return;
    }
    let with_tools = body["tools"].as_array().is_some_and(|t| !t.is_empty());
    let is_answer = with_tools && last_user_kinds(&body).iter().any(|k| k == "tool_result");
    let events = if !with_tools {
        text("Teste", 1)
    } else if is_answer {
        text(answer, 40)
    } else {
        tool(calls)
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n"
    );
    for e in events {
        if stream.write_all(e.as_bytes()).is_err() {
            return;
        }
        let _ = stream.flush();
        thread::sleep(Duration::from_millis(30));
    }
    if is_answer {
        answered.store(true, Ordering::SeqCst);
    }
}

#[test]
#[ignore = "runs the installed Claude Code; `make record-claude`"]
fn record_claude_pieces() {
    // Each theme the sessions use: the base's dark, and the Leitura theme of the workspace
    // profile (a copy of ~/.claude/themes/leitura.json, which perfis.toml names), whose colors
    // the window reads.
    record("answer.md", "dark", "pieces.live.bin", "version.txt");
    record(
        "answer.md",
        "custom:leitura",
        "pieces-leitura.live.bin",
        "version.txt",
    );
}

/// A callout inside an item of a numbered list, and the same callout outside it (11/11): an answer
/// of its own and files of their own, so the recordings above and their version stay as they are.
/// The Leitura theme, the one his sessions use.
#[test]
#[ignore = "runs the installed Claude Code; `make record-claude`"]
fn record_claude_list_callout() {
    record(
        "answer-list-callout.md",
        "custom:leitura",
        "list-callout.live.bin",
        "list-callout.version.txt",
    );
}

/// The command the permission recording asks for: no rule allows it, so Claude Code asks, and it
/// still runs when the second file is written.
const ASKED: [&str; 1] = ["touch marca && sleep 30"];

/// A permission Claude Code asks for, and what it draws once he answers (defect of 16/11: the line
/// said "permissão" for as long as the granted command ran). The bytes up to the question go to
/// `permission-asked.live.bin`; the bytes from there to a few seconds after the Enter that grants
/// it, to `permission-granted.live.bin`, so a terminal that drew the first draws the second on top
/// of it. A second run refuses it with Esc instead: all it drew, the question included, to
/// `permission-refused.live.bin`. The Leitura theme, the one his sessions use.
#[test]
#[ignore = "runs the installed Claude Code; `make record-claude`"]
fn record_claude_permission() {
    let run = asked();
    let at = run.save("permission-asked.live.bin", 0);
    // Enter picks the first option, "Yes".
    run.send(b"\r");
    thread::sleep(Duration::from_secs(5));
    assert!(
        !run.answered.load(Ordering::SeqCst),
        "the command ended before the recording"
    );
    run.save("permission-granted.live.bin", at);
    run.version("permission.version.txt");
    drop(run);

    let run = asked();
    let at = run.bytes.lock().unwrap().len();
    run.send(b"\x1b");
    // The screen was quiet before the Esc: wait for what it draws, then for quiet again.
    run.quiet(3, 20, &|| run.bytes.lock().unwrap().len() > at);
    assert!(
        run.bytes.lock().unwrap().len() > at,
        "Claude Code drew nothing after the Esc"
    );
    run.save("permission-refused.live.bin", 0);
}

/// A Claude Code with the permission for `ASKED` on its screen.
fn asked() -> Run {
    let run = launch("answer.md", "custom:leitura", &ASKED);
    run.prompt();
    // The question is drawn word by word too: done once it goes quiet after it.
    run.quiet(3, 60, &|| run.seen("proceed"));
    assert!(
        run.seen("proceed"),
        "Claude Code never asked for the permission"
    );
    run
}

/// Claude Code answering `answer` in `theme`: its bytes go to `out`, its version to `version_file`.
fn record(answer: &str, theme: &str, out: &str, version_file: &str) {
    let run = launch(answer, theme, &CALLS);
    run.prompt();
    // Claude Code places each word by itself, so the answer's text is never whole in the bytes:
    // the stub says when it sent the answer, and the screen is done once it goes quiet after that.
    let done = || run.answered.load(Ordering::SeqCst);
    run.quiet(6, 90, &done);
    assert!(done(), "the stub never sent the canned answer");
    // The recording stops before the hang-up, which prints the line to resume the conversation.
    run.save(out, 0);
    run.version(version_file);
}

/// A Claude Code in a terminal of its own, against the stub, and what it drew so far.
struct Run {
    child: Mutex<Box<dyn portable_pty::Child + Send + Sync>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    bytes: Arc<Mutex<Vec<u8>>>,
    last: Arc<Mutex<Instant>>,
    answered: Arc<AtomicBool>,
    _home: tempfile::TempDir,
    _folder: tempfile::TempDir,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.child.lock().unwrap().kill().ok();
    }
}

impl Run {
    fn seen(&self, text: &str) -> bool {
        String::from_utf8_lossy(&self.bytes.lock().unwrap()).contains(text)
    }

    /// Waits until `until` holds and nothing was drawn for `secs`, at most `cap` seconds.
    fn quiet(&self, secs: u64, cap: u64, until: &dyn Fn() -> bool) {
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(cap) {
            if until() && self.last.lock().unwrap().elapsed() > Duration::from_secs(secs) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn send(&self, b: &[u8]) {
        self.writer.lock().unwrap().write_all(b).unwrap();
    }

    /// Past the folder's trust question, the prompt that starts the turn.
    fn prompt(&self) {
        self.quiet(3, 20, &|| true);
        if self.seen("trust") {
            // Enter alone picks "No, exit": down to "Yes" first.
            self.send(b"\x1b[B");
            thread::sleep(Duration::from_millis(400));
            self.send(b"\r");
            self.quiet(3, 20, &|| true);
        }
        // The text and the Enter apart, or Claude Code reads a paste and does not send it.
        self.send("faça o teste".as_bytes());
        thread::sleep(Duration::from_millis(300));
        self.send(b"\r");
    }

    /// What it drew so far, from byte `from` on, into the fixture `out`; returns how many bytes
    /// it drew in all.
    fn save(&self, out: &str, from: usize) -> usize {
        let bytes = self.bytes.lock().unwrap();
        std::fs::write(fixtures().join(out), &bytes[from..]).unwrap();
        bytes.len()
    }

    fn version(&self, version_file: &str) {
        let version = std::process::Command::new(claude())
            .arg("--version")
            .output()
            .unwrap();
        std::fs::write(fixtures().join(version_file), version.stdout).unwrap();
    }
}

/// Claude Code started in `theme`, with a stub that calls the Bash tool with `calls` and then
/// answers `answer`.
fn launch(answer: &str, theme: &str, calls: &'static [&'static str]) -> Run {
    let answer = std::fs::read_to_string(fixtures().join(answer)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let answered = Arc::new(AtomicBool::new(false));
    let told = answered.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (answer, told) = (answer.clone(), told.clone());
            thread::spawn(move || serve(stream, &answer, calls, &told));
        }
    });
    // A home of its own, so nothing of his machine or his ~/.claude reaches the recording or is
    // written to: `--bare` reads no keychain, and the stub's key comes from `apiKeyHelper`.
    let home = tempfile::Builder::new()
        .prefix("argos-fixture-home")
        .tempdir_in("/tmp")
        .unwrap();
    std::fs::write(
        home.path().join(".claude.json"),
        r#"{"hasCompletedOnboarding":true}"#,
    )
    .unwrap();
    let themes = home.path().join(".claude/themes");
    std::fs::create_dir_all(&themes).unwrap();
    std::fs::copy(
        fixtures().join("leitura-theme.json"),
        themes.join("leitura.json"),
    )
    .unwrap();
    let folder = tempfile::Builder::new()
        .prefix("argos-fixture")
        .tempdir_in("/tmp")
        .unwrap();
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: ROWS,
            cols: COLS,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let mut cmd = CommandBuilder::new(claude());
    let settings = json!({"apiKeyHelper": "echo sk-ant-fixture", "theme": theme}).to_string();
    for arg in [
        "--bare",
        "--model",
        "claude-haiku-4-5",
        "--allowedTools",
        "Bash(printf:*)",
        "--settings",
        &settings,
    ] {
        cmd.arg(arg);
    }
    cmd.env_clear();
    let bin = PathBuf::from(claude())
        .parent()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    for (k, v) in [
        ("HOME", home.path().to_string_lossy().into_owned()),
        ("USER", "argos".into()),
        ("LANG", "pt_BR.UTF-8".into()),
        ("PATH", format!("/usr/bin:/bin:/usr/sbin:/sbin:{bin}")),
        ("TERM", "xterm-256color".into()),
        ("COLORTERM", "truecolor".into()),
        ("TERM_PROGRAM", "WezTerm".into()),
        ("FORCE_HYPERLINK", "1".into()),
        ("CLAUDE_CODE_NO_FLICKER", "0".into()),
        ("ANTHROPIC_BASE_URL", format!("http://127.0.0.1:{port}")),
        ("DISABLE_TELEMETRY", "1".into()),
        ("DISABLE_ERROR_REPORTING", "1".into()),
        ("DISABLE_AUTOUPDATER", "1".into()),
        ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1".into()),
    ] {
        cmd.env(k, v);
    }
    cmd.cwd(folder.path());
    let child = pair.slave.spawn_command(cmd).unwrap();
    drop(pair.slave);

    let writer = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
    let bytes = Arc::new(Mutex::new(Vec::<u8>::new()));
    let last = Arc::new(Mutex::new(Instant::now()));
    {
        let mut reader = pair.master.try_clone_reader().unwrap();
        let (writer, bytes, last) = (writer.clone(), bytes.clone(), last.clone());
        thread::spawn(move || {
            let mut buf = [0u8; 65536];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let chunk = &buf[..n];
                bytes.lock().unwrap().extend_from_slice(chunk);
                *last.lock().unwrap() = Instant::now();
                // Answer what a terminal answers: the device attributes and the cursor position.
                let has = |q: &[u8]| chunk.windows(q.len()).any(|w| w == q);
                let mut w = writer.lock().unwrap();
                if has(b"\x1b[c") || has(b"\x1b[0c") {
                    let _ = w.write_all(b"\x1b[?62;22c");
                }
                if has(b"\x1b[6n") {
                    let _ = w.write_all(b"\x1b[1;1R");
                }
            }
        });
    }
    Run {
        child: Mutex::new(child),
        writer,
        bytes,
        last,
        answered,
        _home: home,
        _folder: folder,
    }
}
