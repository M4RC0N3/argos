//! Whether the duck-os answers, for the reading column to say so in a line when it does not. The
//! probe carries nothing of a session: one `GET /health`.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

/// Where the duck-os listens.
pub const DUCKOS_ADDR: &str = "127.0.0.1:3200";

/// `GET /health` answers `200` within `timeout`, all of it: connecting, asking and the status
/// line.
pub fn duckos_up(addr: SocketAddr, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    // A zero timeout is refused by the socket calls: at least a millisecond.
    let left = || {
        deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1))
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, timeout) else {
        return false;
    };
    let ask = format!("GET /health HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    if stream.set_write_timeout(Some(left())).is_err() || stream.write_all(ask.as_bytes()).is_err()
    {
        return false;
    }
    // "HTTP/1.1 200" is all it takes.
    let mut head = Vec::with_capacity(16);
    let mut buf = [0u8; 64];
    while head.len() < 12 {
        if Instant::now() >= deadline || stream.set_read_timeout(Some(left())).is_err() {
            return false;
        }
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => return false,
            Ok(n) => head.extend_from_slice(&buf[..n]),
        }
    }
    is_ok_status(&head)
}

/// `HTTP/1.x 200` at the start of an answer.
fn is_ok_status(head: &[u8]) -> bool {
    head.starts_with(b"HTTP/1.") && head.get(8) == Some(&b' ') && head.get(9..12) == Some(b"200")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_200_is_up() {
        assert!(is_ok_status(b"HTTP/1.1 200 OK\r\n"));
        assert!(is_ok_status(b"HTTP/1.0 200 OK\r\n"));
        assert!(!is_ok_status(b"HTTP/1.1 20"));
        assert!(!is_ok_status(b"HTTP/1.1 503 Service Unavailable\r\n"));
        assert!(!is_ok_status(b"HTTP/1.1 302 Found\r\n"));
        assert!(!is_ok_status(b"SSH-2.0-OpenSSH_9.9\r\n"));
    }

    #[test]
    fn the_duckos_address_parses() {
        assert!(DUCKOS_ADDR.parse::<SocketAddr>().is_ok());
    }
}
