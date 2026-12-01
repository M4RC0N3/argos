//! The private channel between argosd and its clients: on Unix the socket `~/.argos/argosd.sock`
//! with `0600`; on Windows a named pipe of the user's.
//!
//! The pipe is created as the first instance of its name (a second argosd of the same home, or a
//! program that took the name before, makes argosd refuse to start), refuses clients from another
//! machine and carries an ACL with one entry, the user who runs argosd. Who the window is stays
//! the job of `peer.rs`.

use std::io;
use std::path::{Path, PathBuf};

pub use imp::*;

/// The address of argosd's channel for `home`: `home/argosd.sock` on Unix; on Windows a pipe
/// named by the home's path (`\\.\pipe\argosd-<FNV-1a of the path, lowercase>`), so the
/// development home and the installed one never meet, and two users never share one.
pub fn address(home: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        home.join("argosd.sock")
    }
    #[cfg(windows)]
    {
        PathBuf::from(format!(
            r"\\.\pipe\argosd-{}",
            argos_core::windows::pipe_mark(&home.to_string_lossy())
        ))
    }
}

/// Whether an argosd answers at `address` now.
pub fn answers(address: &Path) -> bool {
    connect(address).is_ok()
}

#[cfg(unix)]
mod imp {
    use super::*;
    use std::fs;

    pub type StdListener = std::os::unix::net::UnixListener;
    pub type Listener = tokio::net::UnixListener;
    pub type Stream = tokio::net::UnixStream;
    pub type ClientStream = std::os::unix::net::UnixStream;

    /// Binds a fresh socket with `0600`; refuses when another argosd answers on it.
    pub fn bind(address: &Path) -> io::Result<StdListener> {
        if answers(address) {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "argosd já está rodando",
            ));
        }
        match fs::remove_file(address) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = StdListener::bind(address)?;
        crate::platform::set_mode(address, 0o600)?;
        Ok(listener)
    }

    /// The listener on the runtime.
    pub fn listen(listener: StdListener) -> io::Result<Listener> {
        listener.set_nonblocking(true)?;
        Listener::from_std(listener)
    }

    pub async fn accept(listener: &mut Listener) -> io::Result<Stream> {
        listener.accept().await.map(|(stream, _)| stream)
    }

    pub fn connect(address: &Path) -> io::Result<ClientStream> {
        ClientStream::connect(address)
    }

    /// The socket goes with the process.
    pub fn unbind(address: &Path) {
        let _ = fs::remove_file(address);
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::time::Duration;

    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY,
        TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// The pipe's name and the security it is created with, before the runtime runs.
    pub struct StdListener {
        name: PathBuf,
        security: Security,
    }

    pub struct Listener {
        name: PathBuf,
        security: Security,
        /// The instance the next client connects to.
        next: NamedPipeServer,
    }

    pub type Stream = NamedPipeServer;

    /// The security descriptor of the pipe: one entry, the user who runs argosd, all access.
    struct Security(PSECURITY_DESCRIPTOR);

    // SAFETY: the descriptor is read-only memory of this process once built.
    unsafe impl Send for Security {}
    unsafe impl Sync for Security {}

    impl Drop for Security {
        fn drop(&mut self) {
            // SAFETY: built by ConvertStringSecurityDescriptorToSecurityDescriptorW, freed once.
            unsafe { LocalFree(self.0) };
        }
    }

    /// The string SID of the user this process runs as.
    fn user_sid() -> io::Result<String> {
        // SAFETY: the pseudo handle of this process needs no closing.
        sid_of(unsafe { GetCurrentProcess() })
    }

    /// The string SID of the user `process` runs as, read from its token.
    fn sid_of(process: HANDLE) -> io::Result<String> {
        // SAFETY: the token handle is closed below; the buffer holds what the second call writes.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
            let mut buf = vec![0u8; len as usize];
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
            CloseHandle(token);
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            sid_text(user.User.Sid)
        }
    }

    /// A SID as its string (`S-1-5-…`).
    ///
    /// SAFETY: `sid` points to a valid SID for the call.
    unsafe fn sid_text(sid: PSID) -> io::Result<String> {
        // SAFETY: the caller's; the string is freed once, below.
        unsafe {
            let mut text: *mut u16 = std::ptr::null_mut();
            if ConvertSidToStringSidW(sid, &mut text) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut n = 0;
            while *text.add(n) != 0 {
                n += 1;
            }
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            LocalFree(text.cast());
            Ok(sid)
        }
    }

    fn security() -> io::Result<Security> {
        let sddl = argos_core::windows::pipe_sddl(&user_sid()?);
        let wide: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: the string ends in a nul; the descriptor is freed by `Security`'s drop.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Security(sd))
    }

    fn create(name: &Path, security: &Security, first: bool) -> io::Result<NamedPipeServer> {
        let mut attrs = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: security.0,
            bInheritHandle: 0,
        };
        // SAFETY: `attrs` and the descriptor it points to live through the call.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(
                    name,
                    (&mut attrs as *mut SECURITY_ATTRIBUTES).cast::<c_void>(),
                )
        }
    }

    /// Refuses when an argosd answers on the pipe; the first instance itself is created by
    /// `listen`, on the runtime, as the first of its name.
    pub fn bind(address: &Path) -> io::Result<StdListener> {
        if answers(address) {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "argosd já está rodando",
            ));
        }
        Ok(StdListener {
            name: address.to_path_buf(),
            security: security()?,
        })
    }

    pub fn listen(listener: StdListener) -> io::Result<Listener> {
        let next = create(&listener.name, &listener.security, true).map_err(|e| {
            if e.raw_os_error() == Some(5) {
                io::Error::new(io::ErrorKind::AddrInUse, "argosd já está rodando")
            } else {
                e
            }
        })?;
        Ok(Listener {
            name: listener.name,
            security: listener.security,
            next,
        })
    }

    /// The instance a client connected to; a fresh one waits for the next.
    pub async fn accept(listener: &mut Listener) -> io::Result<Stream> {
        listener.next.connect().await?;
        let fresh = create(&listener.name, &listener.security, false)?;
        Ok(std::mem::replace(&mut listener.next, fresh))
    }

    /// A client's end: the pipe opened for overlapped I/O. A pipe opened plainly serializes its
    /// reads and writes, so the window's reader, blocked waiting for argosd, would hold its own
    /// `hello` back; each read and write here waits on an event of its own instead.
    pub struct ClientStream(File);

    const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
    const ERROR_IO_PENDING: i32 = 997;
    const ERROR_BROKEN_PIPE: i32 = 109;
    const ERROR_PIPE_BUSY: i32 = 231;
    /// `SECURITY_IDENTIFICATION` of `CreateFileW`'s flags (`SecurityIdentification << 16`).
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;

    /// What a client hears when the pipe is not served by its own account.
    pub const NOT_MINE: &str = "O processo de fundo não é desta conta.";

    /// The pipe's name is known to anyone, so another account or a service could create it before
    /// argosd and be handed the keys and the turns: a client only keeps a pipe served by a process
    /// of its own account. And it lets the server identify it, never act as it
    /// (`SECURITY_IDENTIFICATION`).
    pub fn connect(address: &Path) -> io::Result<ClientStream> {
        connect_expecting(address, &user_sid()?)
    }

    /// `connect`, keeping the pipe only when its server runs as `sid`: the tests ask for another
    /// account's, which this process's argosd is not.
    #[doc(hidden)]
    pub fn connect_expecting(address: &Path, sid: &str) -> io::Result<ClientStream> {
        use std::os::windows::fs::OpenOptionsExt;
        let mut tries = 0;
        let file = loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(FILE_FLAG_OVERLAPPED)
                .security_qos_flags(SECURITY_IDENTIFICATION)
                .open(address)
            {
                Ok(file) => break file,
                // Every instance is taken this instant.
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && tries < 20 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e),
            }
        };
        let stream = ClientStream(file);
        // The process that serves it, and the pipe object's owner, which argosd names outright
        // (`argos_core::windows::pipe_sddl`): both this account.
        if stream.server_sid().as_deref() != Some(sid) || stream.owner_sid().as_deref() != Some(sid)
        {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, NOT_MINE));
        }
        Ok(stream)
    }

    impl ClientStream {
        /// The account of the process that serves the pipe; `None` when it cannot be read (a
        /// process of another account, which this one may not open, among them).
        fn server_sid(&self) -> Option<String> {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
            let mut pid = 0u32;
            // SAFETY: the handle is the pipe's, open for the call; `pid` is ours.
            let ok = unsafe { GetNamedPipeServerProcessId(self.0.as_raw_handle(), &mut pid) };
            if ok == 0 || pid == 0 {
                return None;
            }
            let process = crate::platform::win::open(pid)?;
            sid_of(process.0).ok()
        }

        /// The owner of the pipe object, as its security descriptor names it.
        fn owner_sid(&self) -> Option<String> {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
            use windows_sys::Win32::Security::OWNER_SECURITY_INFORMATION;
            let mut owner: PSID = std::ptr::null_mut();
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            // SAFETY: the handle is the pipe's, open for the call; `owner` points into `sd`, which
            // is freed below, after the SID is read.
            unsafe {
                let status = GetSecurityInfo(
                    self.0.as_raw_handle(),
                    SE_KERNEL_OBJECT,
                    OWNER_SECURITY_INFORMATION,
                    &mut owner,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    &mut sd,
                );
                if status != 0 || owner.is_null() {
                    if !sd.is_null() {
                        LocalFree(sd);
                    }
                    return None;
                }
                let sid = sid_text(owner).ok();
                LocalFree(sd);
                sid
            }
        }
    }

    /// One read or write, overlapped, waited for to the end.
    fn overlapped(file: &File, buf: *mut u8, len: usize, write: bool) -> io::Result<usize> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
        use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
        use windows_sys::Win32::System::Threading::CreateEventW;
        let handle = file.as_raw_handle() as HANDLE;
        let len = u32::try_from(len).unwrap_or(u32::MAX);
        // SAFETY: a manual-reset event, closed below.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a zeroed OVERLAPPED with its event; `buf` holds `len` bytes and outlives the
        // wait below, which ends before this function returns.
        let result = unsafe {
            let mut over: OVERLAPPED = std::mem::zeroed();
            over.hEvent = event;
            let mut done = 0u32;
            let started = if write {
                WriteFile(handle, buf, len, std::ptr::null_mut(), &mut over)
            } else {
                ReadFile(handle, buf, len, std::ptr::null_mut(), &mut over)
            };
            let pending =
                started == 0 && io::Error::last_os_error().raw_os_error() == Some(ERROR_IO_PENDING);
            if (started == 0 && !pending) || GetOverlappedResult(handle, &over, &mut done, 1) == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(done as usize)
            }
        };
        // SAFETY: the event was created above.
        unsafe { CloseHandle(event) };
        match result {
            // argosd closed its end: the end of the stream.
            Err(e) if !write && e.raw_os_error() == Some(ERROR_BROKEN_PIPE) => Ok(0),
            other => other,
        }
    }

    impl ClientStream {
        /// Whether the process that serves the pipe runs `program` (`same_image`): a program that
        /// took the pipe's name before argosd would otherwise get the window's keys.
        pub fn served_by(&self, program: &Path) -> bool {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
            use windows_sys::Win32::System::Threading::{
                PROCESS_NAME_WIN32, QueryFullProcessImageNameW,
            };
            let mut pid = 0u32;
            // SAFETY: the handle is the pipe's, open; `pid` is ours.
            let ok =
                unsafe { GetNamedPipeServerProcessId(self.0.as_raw_handle() as HANDLE, &mut pid) };
            if ok == 0 || pid == 0 {
                return false;
            }
            let Some(process) = crate::platform::win::open(pid) else {
                return false;
            };
            let mut buf = vec![0u16; 32_768];
            let mut len = buf.len() as u32;
            // SAFETY: the handle is open; `buf` holds `len` wide characters.
            let ok = unsafe {
                QueryFullProcessImageNameW(
                    process.0,
                    PROCESS_NAME_WIN32,
                    buf.as_mut_ptr(),
                    &mut len,
                )
            } != 0;
            let image = String::from_utf16_lossy(&buf[..len as usize]);
            let canonical =
                |p: &Path| std::fs::canonicalize(p).map(|p| p.to_string_lossy().into_owned());
            match (ok, canonical(Path::new(&image)), canonical(program)) {
                (true, Ok(served), Ok(expected)) => {
                    argos_core::windows::same_image(&served, &expected)
                }
                _ => false,
            }
        }

        pub fn try_clone(&self) -> io::Result<ClientStream> {
            self.0.try_clone().map(ClientStream)
        }

        /// A request waits for its answer: no read timeout on the pipe.
        pub fn set_read_timeout(&self, _within: Option<Duration>) -> io::Result<()> {
            Ok(())
        }

        /// Nor a write timeout.
        pub fn set_write_timeout(&self, _within: Option<Duration>) -> io::Result<()> {
            Ok(())
        }

        /// Cancels what any thread waits for on the pipe, so a reader blocked on it returns.
        pub fn shutdown(&self, _how: std::net::Shutdown) -> io::Result<()> {
            use std::os::windows::io::AsRawHandle;
            // SAFETY: the handle is the file's, open; a null OVERLAPPED cancels every request.
            unsafe {
                windows_sys::Win32::System::IO::CancelIoEx(
                    self.0.as_raw_handle() as HANDLE,
                    std::ptr::null(),
                )
            };
            Ok(())
        }
    }

    impl Read for ClientStream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            (&*self).read(buf)
        }
    }

    impl Write for ClientStream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            (&*self).write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Read for &ClientStream {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            overlapped(&self.0, buf.as_mut_ptr(), buf.len(), false)
        }
    }

    impl Write for &ClientStream {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            overlapped(&self.0, buf.as_ptr().cast_mut(), buf.len(), true)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A pipe goes with its last instance.
    pub fn unbind(_address: &Path) {}
}
