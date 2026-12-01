//! Who is on the other end of the socket: the window is known by the program the peer runs, never
//! by anything it says.
//!
//! The lock of the column terminal checks three things, before anything else of each of its four
//! operations and in this order (`the_window` in `terminal.rs`): the peer ran the window's program
//! when the connection was accepted, read once before any byte of it and kept (`Peer::of`); the
//! request carries the connection's nonce, which only the reply to that connection's `hello`
//! gives, and only to the window; and the process on the other end is still the one kept
//! (`Peer::same`).
//!
//! Why all three: macOS names the peer at the time of the question, by the last process that used
//! the other end of the socket, not by the one that connected. A program that connects, queues
//! its requests and then turns into the window's program (the same pid, the descriptor inherited)
//! is read as the window at accept, but what it queued has no nonce: the nonce is born in the
//! reply to `hello`. Whoever reads that reply to learn it becomes the last process on the socket,
//! so the token the kernel gives is no longer the one kept. The window's own program never reads a
//! descriptor it inherited.
//!
//! What the lock does not hold: code that runs inside the window's process once the app is signed
//! again without the hardened runtime. `make install` signs it ad-hoc with the runtime, which, with
//! SIP on, keeps out a library injected through `DYLD_INSERT_LIBRARIES` and a debugger or another
//! process of his attaching to the window; but the signature has no identity and the app is his
//! user's, so any program of his can sign it again without the runtime, and its path stays the
//! window's. Nor the `make dev` window, never signed so; the app's binary replaced in
//! `/Applications`; the LaunchAgent's `ARGOS_WINDOW` edited. The tests prove each check on its
//! own, and `daemon/tests/swap.rs` re-enacts the change of program against a test argosd: what
//! was queued before the change is refused on both systems, and the process that kept the
//! descriptor and learned the nonce is refused on macOS alone, the one system where the peer is
//! the last process that used the socket.

#[cfg(unix)]
use std::os::fd::{AsRawFd, RawFd};

use crate::platform::AsConn;
use std::path::{Path, PathBuf};

/// The process on the other end of a connection as it was when the connection was accepted, kept
/// only when it ran the window's program.
pub struct Peer {
    id: Identity,
}

/// The process on the other end of any connection, as the kernel named it when the connection
/// was accepted: a turn is taken only from inside its session (`pending_turn`).
pub struct Origin {
    id: Identity,
}

impl Origin {
    pub fn of(stream: &impl AsConn) -> Option<Origin> {
        identity_of(stream).map(|id| Origin { id })
    }

    pub fn pid(&self) -> u32 {
        self.id.pid()
    }

    /// Whether the process on the other end of `stream` is still the one read at accept.
    pub fn same(&self, stream: &impl AsConn) -> bool {
        identity_of(stream).is_some_and(|now| self.id.same_as(&now))
    }
}

impl Peer {
    /// The peer of `stream` when the process on the other end runs the program at `window` (the
    /// two paths, canonical, the same); `None` for any other, and on any error on the way (not a
    /// socket, a peer gone, a path that does not resolve). Read once, when the connection is
    /// accepted and before any byte of it is read.
    pub fn of(stream: &impl AsConn, window: &Path) -> Option<Peer> {
        let window = std::fs::canonicalize(window).ok()?;
        let id = identity_of(stream)?;
        let exe = std::fs::canonicalize(program(&id)?).ok()?;
        same_program(&exe, &window).then_some(Peer { id })
    }

    /// Whether the process on the other end of `stream` is still the one kept, asked of the
    /// kernel again now. Any error on the way is `false`.
    pub fn same(&self, stream: &impl AsConn) -> bool {
        identity_of(stream).is_some_and(|now| self.id.same_as(&now))
    }

    /// This peer as another life of its pid: what the kernel would name a process that took the
    /// pid after it.
    #[cfg(test)]
    pub(crate) fn another_life(&self) -> Peer {
        Peer {
            id: self.id.another_life(),
        }
    }
}

/// The identity of the process on the other end of `stream`, asked now.
#[cfg(unix)]
fn identity_of(stream: &impl AsConn) -> Option<Identity> {
    identity(crate::platform::conn(stream).as_raw_fd())
}

/// Two programs are the same by their canonical paths: byte for byte on Unix; on Windows without
/// case, as its file systems compare names (`argos_core::windows::same_image`).
fn same_program(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        a == b
    }
    #[cfg(windows)]
    {
        argos_core::windows::same_image(&a.to_string_lossy(), &b.to_string_lossy())
    }
}

/// macOS: the peer's audit token (`audit_token_t`, `<mach/message.h>`), which names a process by
/// its pid and the version of that pid: a process that takes the pid later has another version.
#[cfg(target_os = "macos")]
#[repr(C)]
#[derive(Clone, Copy)]
struct Identity {
    val: [u32; 8],
}

#[cfg(target_os = "macos")]
impl Identity {
    /// Where the token keeps the pid and its version (`audit_token_to_pid` and
    /// `audit_token_to_pidversion`, `<bsm/libbsm.h>`).
    const PID: usize = 5;
    const PID_VERSION: usize = 7;

    fn pid(&self) -> u32 {
        self.val[Self::PID]
    }

    fn same_as(&self, now: &Identity) -> bool {
        self.val[Self::PID] == now.val[Self::PID]
            && self.val[Self::PID_VERSION] == now.val[Self::PID_VERSION]
    }

    #[cfg(test)]
    fn another_life(&self) -> Identity {
        let mut val = self.val;
        val[Self::PID_VERSION] = val[Self::PID_VERSION].wrapping_add(1);
        Identity { val }
    }
}

/// The audit token of the process on the other end, as the kernel names it at the time of the
/// question: the last process that used the peer's end of the socket.
#[cfg(target_os = "macos")]
fn identity(fd: RawFd) -> Option<Identity> {
    let mut token = Identity { val: [0; 8] };
    let mut len = size_of::<Identity>() as libc::socklen_t;
    // SAFETY: `token` and `len` are live locals, and `len` is the size of `token`.
    let got = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_LOCAL,
            libc::LOCAL_PEERTOKEN,
            (&raw mut token).cast(),
            &mut len,
        )
    };
    (got == 0 && len as usize == size_of::<Identity>()).then_some(token)
}

/// The program of the process the token names: of exactly that process, never of another that
/// took its pid since.
#[cfg(target_os = "macos")]
fn program(id: &Identity) -> Option<PathBuf> {
    use std::ffi::{OsStr, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;

    unsafe extern "C" {
        /// libproc (`<libproc.h>`, macOS 11): the path of the process the token names.
        fn proc_pidpath_audittoken(token: *mut Identity, buffer: *mut c_void, size: u32) -> c_int;
    }

    let mut token = *id;
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: `token` is a live local; `buf` holds `buf.len()` writable bytes.
    let n = unsafe {
        proc_pidpath_audittoken(&raw mut token, buf.as_mut_ptr().cast(), buf.len() as u32)
    };
    if n <= 0 {
        return None;
    }
    buf.truncate(n as usize);
    Some(PathBuf::from(OsStr::from_bytes(&buf)))
}

/// Linux: the pid the kernel recorded when the peer connected (`SO_PEERCRED`, fixed for the life of
/// the connection, unlike the Mac's last user of the socket), when that process started, and its
/// program (`/proc/<pid>/exe`). A process that takes the pid later starts later; one that turns
/// into another program (`exec`) keeps its start and changes its program, so it is no longer the
/// one kept. What Linux does not have is the Mac's hardened runtime: a program of the account can
/// start the window with `LD_PRELOAD`, or trace a window it started itself, and run code inside it.
/// The lock holds the easy way there, as on Windows.
#[cfg(target_os = "linux")]
#[derive(Clone)]
struct Identity {
    pid: libc::pid_t,
    /// After boot, in clock ticks: field 22 of `/proc/<pid>/stat`.
    start: u64,
    /// Canonical.
    exe: PathBuf,
}

#[cfg(target_os = "linux")]
impl Identity {
    fn pid(&self) -> u32 {
        self.pid.unsigned_abs()
    }

    fn same_as(&self, now: &Identity) -> bool {
        self.pid == now.pid && self.start == now.start && self.exe == now.exe
    }

    #[cfg(test)]
    fn another_life(&self) -> Identity {
        Identity {
            start: self.start + 1,
            ..self.clone()
        }
    }
}

#[cfg(target_os = "linux")]
fn identity(fd: RawFd) -> Option<Identity> {
    /// The field of `/proc/<pid>/stat` that says when the process started.
    const START: usize = 22;
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `cred` and `len` are live locals, and `len` is the size of `cred`.
    let got = unsafe {
        libc::getsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &mut len,
        )
    };
    if got != 0 || len as usize != size_of::<libc::ucred>() || cred.pid <= 0 {
        return None;
    }
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", cred.pid)).ok()?;
    // The name, field 2, is in parentheses and may hold spaces and parentheses itself: the
    // fields after the last `)` start at field 3.
    let (_, rest) = stat.rsplit_once(')')?;
    let start = rest.split_whitespace().nth(START - 3)?.parse().ok()?;
    let exe = std::fs::canonicalize(format!("/proc/{}/exe", cred.pid)).ok()?;
    Some(Identity {
        pid: cred.pid,
        start,
        exe,
    })
}

#[cfg(target_os = "linux")]
fn program(id: &Identity) -> Option<PathBuf> {
    Some(id.exe.clone())
}

/// Anywhere else nobody is the window.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
enum Identity {}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
impl Identity {
    fn pid(&self) -> u32 {
        match *self {}
    }

    fn same_as(&self, _now: &Identity) -> bool {
        match *self {}
    }

    #[cfg(test)]
    fn another_life(&self) -> Identity {
        match *self {}
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn identity(_fd: RawFd) -> Option<Identity> {
    None
}

/// Windows: the client process of the pipe, as the kernel recorded it when the client opened its
/// end (it never changes on a connection), named by its pid and its creation time, and held open:
/// while the handle lives, Windows gives the pid to no other process.
#[cfg(windows)]
struct Identity {
    pid: u32,
    created: u64,
    process: crate::platform::win::Process,
}

#[cfg(windows)]
impl Identity {
    fn pid(&self) -> u32 {
        self.pid
    }

    fn same_as(&self, now: &Identity) -> bool {
        self.pid == now.pid && self.created == now.created
    }
}

#[cfg(windows)]
fn identity_of(stream: &impl AsConn) -> Option<Identity> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;
    let handle = crate::platform::conn(stream).as_raw_handle();
    let mut pid = 0u32;
    // SAFETY: the handle is the pipe's, open for the call; `pid` is ours.
    if unsafe { GetNamedPipeClientProcessId(handle, &mut pid) } == 0 || pid == 0 {
        return None;
    }
    let process = crate::platform::win::open(pid)?;
    let created = crate::platform::win::created(&process)?;
    Some(Identity {
        pid,
        created,
        process,
    })
}

#[cfg(windows)]
fn program(id: &Identity) -> Option<PathBuf> {
    use windows_sys::Win32::System::Threading::{PROCESS_NAME_WIN32, QueryFullProcessImageNameW};
    let mut buf = vec![0u16; 32_768];
    let mut len = buf.len() as u32;
    // SAFETY: the handle is open; `buf` holds `len` wide characters.
    let ok = unsafe {
        QueryFullProcessImageNameW(id.process.0, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
    } != 0;
    ok.then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn program(id: &Identity) -> Option<PathBuf> {
    match *id {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    fn me() -> PathBuf {
        std::env::current_exe().unwrap()
    }

    /// `name` on the PATH, canonical.
    fn on_path(name: &str) -> PathBuf {
        let path = std::env::var_os("PATH").expect("a PATH");
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
            .and_then(|p| std::fs::canonicalize(p).ok())
            .unwrap_or_else(|| panic!("{name} on the PATH"))
    }

    /// The first connection to `listener`, or a panic after ten seconds.
    fn accept(listener: &UnixListener) -> UnixStream {
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match listener.accept() {
                Ok((stream, _)) => return stream,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    assert!(Instant::now() < deadline, "nobody connected");
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => panic!("accept: {e}"),
            }
        }
    }

    /// A child that is killed however the test ends.
    struct Killed(Child);

    impl Drop for Killed {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// `nc -U sock`, connected until killed: its stdin stays open.
    fn nc_on(nc: &Path, sock: &Path) -> Killed {
        Killed(
            Command::new(nc)
                .arg("-U")
                .arg(sock)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        )
    }

    #[test]
    fn a_peer_is_the_window_only_when_it_runs_the_program_of_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("peer.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let _client = UnixStream::connect(&sock).unwrap();
        let accepted = accept(&listener);
        assert!(Peer::of(&accepted, &me()).is_some());
        assert!(Peer::of(&accepted, Path::new("/bin/sh")).is_none());
        assert!(Peer::of(&accepted, &dir.path().join("no-such-program")).is_none());
        // What is not a socket has nobody on the other end.
        let file = std::fs::File::open(me()).unwrap();
        assert!(Peer::of(&file, &me()).is_none());
    }

    #[test]
    fn a_peer_that_runs_another_program_is_not_the_window() {
        let nc = on_path("nc");
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("peer.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let _child = nc_on(&nc, &sock);
        let accepted = accept(&listener);
        assert!(Peer::of(&accepted, &me()).is_none());
        assert!(Peer::of(&accepted, &dir.path().join("no-such-program")).is_none());
        // The check reads the peer's own program, not just "not this process".
        assert!(Peer::of(&accepted, &nc).is_some());
    }

    /// A peer that connects, is kept as the window and then turns into another program by
    /// `exec`, the connection inherited: the same pid and the same start, another program. On
    /// Linux the kernel keeps naming the process that connected, so the program is what tells.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_kept_peer_that_turns_into_another_program_is_no_longer_the_same() {
        use std::io::{Read, Write};
        let python = on_path("python3");
        let sleep = on_path("sleep");
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("peer.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        // Connects, says one byte, waits for one, then becomes `sleep` with the socket kept open.
        let script = format!(
            "import os, socket, sys\n\
             s = socket.socket(socket.AF_UNIX)\n\
             s.connect(sys.argv[1])\n\
             s.sendall(b'a')\n\
             s.recv(1)\n\
             os.set_inheritable(s.fileno(), True)\n\
             os.execv({sleep:?}, ['sleep', '30'])\n",
            sleep = sleep.to_str().unwrap()
        );
        let _child = Killed(
            Command::new(&python)
                .arg("-c")
                .arg(script)
                .arg(&sock)
                .stdin(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let mut accepted = accept(&listener);
        accepted.set_nonblocking(false).unwrap();
        let mut byte = [0u8; 1];
        accepted.read_exact(&mut byte).unwrap();
        let kept = Peer::of(&accepted, &python).expect("the peer runs python3 now");
        assert!(kept.same(&accepted));
        accepted.write_all(b"b").unwrap();
        // Until the exec is done the peer still runs python3; after it, sleep.
        let deadline = Instant::now() + Duration::from_secs(10);
        while Peer::of(&accepted, &sleep).is_none() {
            assert!(
                Instant::now() < deadline,
                "the peer never turned into sleep"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!kept.same(&accepted));
        assert!(Peer::of(&accepted, &python).is_none());
    }

    #[test]
    fn the_kept_peer_is_the_same_only_while_the_kernel_names_the_same_process() {
        let nc = on_path("nc");
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("peer.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let _client = UnixStream::connect(&sock).unwrap();
        let accepted = accept(&listener);
        let kept = Peer::of(&accepted, &me()).expect("this test program is the window here");
        // Asked again, and again: the process on the other end is the one kept.
        assert!(kept.same(&accepted));
        assert!(kept.same(&accepted));
        // A peer kept as another life of the same pid is not the one the kernel names now.
        assert!(!kept.another_life().same(&accepted));
        // Nor is the process on the other end of another connection.
        let _child = nc_on(&nc, &sock);
        let theirs = accept(&listener);
        assert!(!kept.same(&theirs));
        // Nor is anything on what is not a socket.
        let file = std::fs::File::open(me()).unwrap();
        assert!(!kept.same(&file));
    }
}
