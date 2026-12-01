//! The turns the duck-os mirrored of a conversation (`GET /api/terminal/sessions/<id>/entries`),
//! for `argos_read`, and the window's other reads of the duck-os (`get`: the Panorama's): one
//! request on the loopback, as the window's probe (`src-tauri/src/duckos.rs`).
//! A client, never a listener: the background process still opens no TCP port.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// Where the duck-os listens, unless `ARGOS_DUCKOS_ADDR` says otherwise (the tests).
pub const DUCKOS_ADDR: &str = "127.0.0.1:3200";

/// The duck-os address from `ARGOS_DUCKOS_ADDR`: unset or empty is the default, and `off` is none,
/// so `argos_read` asks no mirror and opens no connection (plan 2026-11-26, PR 6a).
pub fn addr(env: Option<String>) -> Option<String> {
    match env.as_deref().map(str::trim) {
        Some("off") => None,
        Some(a) if !a.is_empty() => Some(a.to_string()),
        // A standalone build asks no duck-os unless told where one is.
        _ if cfg!(feature = "standalone") => None,
        _ => Some(DUCKOS_ADDR.to_string()),
    }
}

const DOWN: &str = "o duck-os não respondeu";
/// The most of an answer read: the whole mirror of a long conversation is about 1 MB.
const MAX_ANSWER: usize = 32 * 1024 * 1024;

/// The body of the entries of conversation `id`, or why not, in a sentence. `timeout` bounds the
/// whole of it, connecting included.
pub fn entries(addr: &str, id: &str, timeout: Duration) -> Result<String, String> {
    entries_capped(addr, id, timeout, MAX_ANSWER)
}

/// `entries`, reading at most `cap` bytes of answer.
fn entries_capped(addr: &str, id: &str, timeout: Duration, cap: usize) -> Result<String, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("a conversa tem um id que não é de conversa".into());
    }
    match get_capped(
        addr,
        &format!("/api/terminal/sessions/{id}/entries"),
        timeout,
        cap,
    ) {
        Err(Fail::Status(404)) => Err("o duck-os não tem esta conversa espelhada".into()),
        Err(Fail::TooBig) => Err("a conversa espelhada é grande demais para ler aqui".into()),
        other => other.map_err(Fail::sentence),
    }
}

/// Why a GET gave no body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// Nothing answered, or not in time, or not in HTTP.
    Down,
    /// An answer past the cap.
    TooBig,
    /// A status other than 200.
    Status(u16),
    /// A path that is not one (`/` first, no space nor line break).
    Path,
}

impl Fail {
    pub fn sentence(self) -> String {
        match self {
            Fail::Down => DOWN.into(),
            Fail::TooBig => "a resposta do duck-os é grande demais para ler aqui".into(),
            Fail::Status(code) => format!("o duck-os respondeu {code}"),
            Fail::Path => "o caminho pedido ao duck-os não é um caminho".into(),
        }
    }
}

/// The body of `GET <path>` at `addr`, a loopback client like the window's probe. `timeout`
/// bounds the whole of it; at most `MAX_ANSWER` bytes are read.
pub fn get(addr: &str, path: &str, timeout: Duration) -> Result<String, Fail> {
    get_capped(addr, path, timeout, MAX_ANSWER)
}

fn get_capped(addr: &str, path: &str, timeout: Duration, cap: usize) -> Result<String, Fail> {
    let deadline = Instant::now() + timeout;
    if !path.starts_with('/') || path.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Fail::Path);
    }
    let addr: SocketAddr = addr
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .ok_or(Fail::Down)?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|_| Fail::Down)?;
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|()| stream.set_write_timeout(Some(timeout)))
        .map_err(|_| Fail::Down)?;
    let ask = format!(
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(ask.as_bytes()).map_err(|_| Fail::Down)?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Fail::Down);
        }
        stream
            .set_read_timeout(Some(left))
            .map_err(|_| Fail::Down)?;
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => raw.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Fail::Down),
        }
        if raw.len() > cap {
            return Err(Fail::TooBig);
        }
    }
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or(Fail::Down)?;
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let body = &raw[split + 4..];
    let status = head.split_whitespace().nth(1).unwrap_or_default();
    if status != "200" {
        return Err(Fail::Status(status.parse().unwrap_or(0)));
    }
    let body = if head.contains("transfer-encoding: chunked") {
        unchunk(body).ok_or(Fail::Down)?
    } else {
        body.to_vec()
    };
    String::from_utf8(body).map_err(|_| Fail::Down)
}

/// A chunked body put back together.
fn unchunk(mut rest: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line_end = rest.windows(2).position(|w| w == b"\r\n")?;
        let size_text = std::str::from_utf8(&rest[..line_end]).ok()?;
        let size = usize::from_str_radix(size_text.split(';').next()?.trim(), 16).ok()?;
        rest = &rest[line_end + 2..];
        if size == 0 {
            return Some(out);
        }
        out.extend_from_slice(rest.get(..size)?);
        rest = rest.get(size + 2..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    const ID: &str = "c0ffee00-1111-2222-3333-444455556666";

    /// A server that answers one request with `answer` and hands back the request line.
    fn serve_once(answer: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap();
            stream.write_all(answer.as_bytes()).unwrap();
            String::from_utf8_lossy(&buf[..n])
                .lines()
                .next()
                .unwrap()
                .to_string()
        });
        (addr, handle)
    }

    #[test]
    fn entries_reads_a_body_with_a_length() {
        let (addr, server) = serve_once(
            "HTTP/1.1 200 OK\r\ncontent-length: 11\r\ncontent-type: application/json\r\n\r\n{\"ok\":true}",
        );
        let body = entries(&addr, ID, Duration::from_secs(5)).unwrap();
        assert_eq!(body, "{\"ok\":true}");
        assert_eq!(
            server.join().unwrap(),
            format!("GET /api/terminal/sessions/{ID}/entries HTTP/1.1")
        );
    }

    #[test]
    fn get_asks_for_its_own_path_and_refuses_one_that_is_not_a_path() {
        let (addr, server) = serve_once("HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}");
        assert_eq!(
            get(&addr, "/api/panorama?profile=um", Duration::from_secs(5)).unwrap(),
            "{}"
        );
        assert_eq!(
            server.join().unwrap(),
            "GET /api/panorama?profile=um HTTP/1.1"
        );
        for bad in ["api/panorama", "/a b", "/a\r\nHost: x", ""] {
            assert_eq!(
                get(&addr, bad, Duration::from_secs(1)).unwrap_err(),
                Fail::Path,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn get_says_the_status_of_an_answer_that_is_not_200() {
        let (addr, _server) = serve_once("HTTP/1.1 403 Forbidden\r\ncontent-length: 2\r\n\r\n{}");
        assert_eq!(
            get(&addr, "/api/central/table", Duration::from_secs(5)).unwrap_err(),
            Fail::Status(403)
        );
        assert_eq!(Fail::Status(403).sentence(), "o duck-os respondeu 403");
    }

    #[test]
    fn entries_reads_a_chunked_body() {
        let (addr, _server) = serve_once(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{\"ok\"\r\n6\r\n:true}\r\n0\r\n\r\n",
        );
        assert_eq!(
            entries(&addr, ID, Duration::from_secs(5)).unwrap(),
            "{\"ok\":true}"
        );
    }

    #[test]
    fn entries_says_when_the_mirror_does_not_have_it() {
        let (addr, _server) = serve_once("HTTP/1.1 404 Not Found\r\ncontent-length: 2\r\n\r\n{}");
        assert_eq!(
            entries(&addr, ID, Duration::from_secs(5)).unwrap_err(),
            "o duck-os não tem esta conversa espelhada"
        );
    }

    #[test]
    fn entries_says_when_the_duckos_is_down() {
        // A port nothing listens on: bound, then let go.
        let addr = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .to_string();
        assert_eq!(
            entries(&addr, ID, Duration::from_secs(2)).unwrap_err(),
            "o duck-os não respondeu"
        );
    }

    #[test]
    fn entries_gives_up_on_a_body_that_trickles_past_the_deadline() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\n");
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(200));
                if stream.write_all(b"x").is_err() {
                    break;
                }
            }
        });
        let started = std::time::Instant::now();
        assert_eq!(
            entries(&addr, ID, Duration::from_secs(1)).unwrap_err(),
            "o duck-os não respondeu"
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn entries_refuses_a_body_past_the_cap() {
        let (addr, _server) = serve_once(
            "HTTP/1.1 200 OK\r\ncontent-length: 64\r\n\r\n0123456789012345678901234567890123456789012345678901234567890123",
        );
        assert_eq!(
            entries_capped(&addr, ID, Duration::from_secs(5), 32).unwrap_err(),
            "a conversa espelhada é grande demais para ler aqui"
        );
    }

    #[test]
    fn entries_refuses_an_id_that_is_not_one() {
        assert_eq!(
            entries("127.0.0.1:9", "../../wiki", Duration::from_secs(1)).unwrap_err(),
            "a conversa tem um id que não é de conversa"
        );
    }

    #[test]
    fn off_means_no_duckos() {
        assert_eq!(addr(Some("off".into())), None);
        assert_eq!(addr(None).as_deref(), Some(DUCKOS_ADDR));
        assert_eq!(addr(Some(String::new())).as_deref(), Some(DUCKOS_ADDR));
        assert_eq!(
            addr(Some("127.0.0.1:9".into())).as_deref(),
            Some("127.0.0.1:9")
        );
    }
}
