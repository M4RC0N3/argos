//! The Windows side of argosd's channel, run on a Windows runner: one argosd per home, a client
//! keeps only a pipe of its own account, only the window's program is the window, and the window
//! knows which program serves the pipe.
#![cfg(windows)]

use std::path::Path;

use argosd::peer::Peer;
use argosd::transport;

/// The account `NT AUTHORITY\SYSTEM`, which the runner's tests never run as.
const ANOTHER_ACCOUNT: &str = "S-1-5-18";

#[tokio::test]
async fn a_second_argosd_of_the_same_home_does_not_take_the_pipe() {
    let home = tempfile::tempdir().unwrap();
    let address = transport::address(home.path());
    let mut first = transport::listen(transport::bind(&address).unwrap()).unwrap();
    // The first answers, so a second refuses before it creates anything.
    let refused = transport::bind(&address)
        .err()
        .expect("a second argosd is refused");
    assert_eq!(refused.kind(), std::io::ErrorKind::AddrInUse);
    // And the name cannot be taken as a first instance while the first lives.
    let taken = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .create(&address);
    assert!(taken.is_err());
    drop(transport::accept(&mut first));
}

#[tokio::test]
async fn a_pipe_served_by_another_account_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let address = transport::address(home.path());
    let mut server = transport::listen(transport::bind(&address).unwrap()).unwrap();
    let accepting = tokio::spawn(async move {
        loop {
            if transport::accept(&mut server).await.is_err() {
                break;
            }
        }
    });
    let (mine, theirs) = tokio::task::spawn_blocking(move || {
        let mine = transport::connect(&address).map(|_| ());
        let theirs = transport::connect_expecting(&address, ANOTHER_ACCOUNT).map(|_| ());
        (mine, theirs)
    })
    .await
    .unwrap();
    mine.expect("a pipe of this account is kept");
    let refused = theirs.expect_err("a pipe of another account is refused");
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(refused.to_string(), transport::NOT_MINE);
    accepting.abort();
}

/// A pipe served by this account whose object another names as owner (the Administrators group,
/// which an elevated process may name; the runner's is): the server's account passes, so only
/// the owner check refuses it.
#[tokio::test]
async fn a_pipe_of_this_account_with_another_owner_is_refused() {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};

    let name = format!(r"\\.\pipe\argos-outro-dono-{}", std::process::id());
    let sddl: Vec<u16> = "O:BAD:P(A;;GA;;;WD)".encode_utf16().chain([0]).collect();
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: the string ends in a nul; the descriptor is freed below, after the pipe exists.
    let made = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            std::ptr::null_mut(),
        )
    };
    assert_ne!(made, 0, "{}", std::io::Error::last_os_error());
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    // SAFETY: `attributes` and the descriptor it points to live through the call.
    let server = unsafe {
        tokio::net::windows::named_pipe::ServerOptions::new()
            .first_pipe_instance(true)
            .create_with_security_attributes_raw(
                &name,
                (&mut attributes as *mut SECURITY_ATTRIBUTES).cast::<std::ffi::c_void>(),
            )
    };
    // SAFETY: built by ConvertStringSecurityDescriptorToSecurityDescriptorW, freed once.
    unsafe { LocalFree(descriptor) };
    let _server = server.expect("an elevated process names the Administrators as the owner");
    let address = std::path::PathBuf::from(&name);
    let theirs = tokio::task::spawn_blocking(move || transport::connect(&address).map(|_| ()))
        .await
        .unwrap();
    let refused = theirs.expect_err("a pipe of this account owned by another is refused");
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(refused.to_string(), transport::NOT_MINE);
}

#[tokio::test]
async fn a_process_that_is_not_the_window_is_not_the_window() {
    let home = tempfile::tempdir().unwrap();
    let address = transport::address(home.path());
    let mut server = transport::listen(transport::bind(&address).unwrap()).unwrap();
    let client_address = address.clone();
    let client = tokio::task::spawn_blocking(move || transport::connect(&client_address).unwrap());
    let stream = transport::accept(&mut server).await.unwrap();
    let _client = client.await.unwrap();
    // This test's program is on the other end: it is the window only when the window is it.
    let me = std::env::current_exe().unwrap();
    assert!(Peer::of(&stream, &me).is_some());
    assert!(Peer::of(&stream, Path::new(r"C:\Windows\System32\cmd.exe")).is_none());
    // Case and the long-path prefix do not make another program the window.
    let upper = Path::new(&me.to_string_lossy().to_uppercase()).to_path_buf();
    assert!(Peer::of(&stream, &upper).is_some());
}

#[tokio::test]
async fn the_window_knows_the_program_that_serves_the_pipe() {
    let home = tempfile::tempdir().unwrap();
    let address = transport::address(home.path());
    let mut server = transport::listen(transport::bind(&address).unwrap()).unwrap();
    let accepting = tokio::spawn(async move { transport::accept(&mut server).await.map(|_| ()) });
    let client = tokio::task::spawn_blocking(move || transport::connect(&address).unwrap())
        .await
        .unwrap();
    let me = std::env::current_exe().unwrap();
    assert!(client.served_by(&me));
    assert!(!client.served_by(Path::new(r"C:\Windows\System32\cmd.exe")));
    accepting.abort();
}

/// A pipe another local account serves, open to everyone, so only the client's own check can
/// refuse it. The Windows job creates the account and starts the server as it
/// (`.github/workflows/windows.yml`) and names the pipe in `ARGOS_OTHER_PIPE`.
#[test]
#[ignore = "needs a server of another account: the Windows job starts one"]
fn a_pipe_served_by_another_account_of_this_machine_is_refused() {
    let name = std::env::var("ARGOS_OTHER_PIPE").expect("ARGOS_OTHER_PIPE names the pipe");
    let pipe = Path::new(&name);
    // The pipe opens: nothing but the check below stands between this account and it. Its one
    // instance may be busy for a moment, between two clients of the server's loop.
    let mut opened = Err(std::io::Error::other("not tried"));
    for _ in 0..100 {
        opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(pipe);
        // ERROR_PIPE_BUSY
        if opened.as_ref().err().and_then(|e| e.raw_os_error()) != Some(231) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    opened.expect("the other account's pipe opens");
    let refused = transport::connect(pipe)
        .map(|_| ())
        .expect_err("a pipe of another account is refused");
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    assert_eq!(refused.to_string(), transport::NOT_MINE);
}

#[test]
fn reads_and_writes_on_one_pipe_do_not_wait_for_each_other() {
    use std::io::{Read, Write};
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let home = tempfile::tempdir().unwrap();
    let address = transport::address(home.path());
    let mut server =
        runtime.block_on(async { transport::listen(transport::bind(&address).unwrap()).unwrap() });
    let served = runtime.spawn(async move {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let stream = transport::accept(&mut server).await.unwrap();
        let (rd, mut wr) = tokio::io::split(stream);
        let mut line = String::new();
        BufReader::new(rd).read_line(&mut line).await.unwrap();
        wr.write_all(line.as_bytes()).await.unwrap();
        wr.flush().await.unwrap();
    });
    let client = transport::connect(&address).unwrap();
    let mut reader = client.try_clone().unwrap();
    // A reader blocked first, as the window's is, while the hello is written.
    let read = std::thread::spawn(move || {
        let mut buf = [0u8; 6];
        reader.read_exact(&mut buf).map(|()| buf)
    });
    std::thread::sleep(std::time::Duration::from_millis(200));
    (&client).write_all(b"hello\n").unwrap();
    assert_eq!(&read.join().unwrap().unwrap(), b"hello\n");
    runtime.block_on(served).unwrap();
}

#[test]
fn the_book_of_asks_appends_after_a_crash_without_gluing_lines() {
    use argos_core::asks::Entry;
    use std::io::Write;
    let entry = |id: &str, at: i64| Entry {
        id: id.into(),
        key: "k-loja".into(),
        conversation: "c-1".into(),
        text: "um".into(),
        cut: false,
        at,
        answer: None,
    };
    // 2026-11-26 12:00:00 UTC.
    let now = 1_795_694_400;
    let home = tempfile::tempdir().unwrap();
    argosd::asks_store::append_ask(home.path(), &entry("a1", now - 10), 0).unwrap();
    let day = std::fs::read_dir(home.path().join("asks"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut file = std::fs::OpenOptions::new().append(true).open(&day).unwrap();
    file.write_all(b"{\"op\":\"ask\",\"id\":\"cortada").unwrap();
    drop(file);
    argosd::asks_store::append_ask(home.path(), &entry("a2", now - 5), 0).unwrap();
    let ids: Vec<String> = argosd::asks_store::load(home.path(), 1, now, 0)
        .entries
        .into_iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, ["a1", "a2"]);
}
