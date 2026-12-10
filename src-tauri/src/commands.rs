//! The commands the interface calls, and the hub that hands the supervisor's events to the page.
//! The page asks; the shell passes it on to the background process and decides nothing.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use argos_core::janus::line_of;
use argos_core::launch::is_session_id;
use argos_core::link::{Link, OnDisk, Target, fallback, target};
use argos_core::outbox::Outbox;
use argos_core::profile::ProfileTable;
use argos_core::proto::{Message, Request};
use argos_core::reading::Reading;
use serde_json::{Value, json};
use tauri::State;

use crate::client::Supervisor;
use crate::duckos::{DUCKOS_ADDR, duckos_up as probe};

/// A command while the window has no connection.
pub const NOT_CONNECTED: &str = "A janela ainda não se ligou ao processo de fundo.";
/// A body the page sent that is not a request of the protocol.
pub const BAD_BODY: &str = "A janela mandou um pedido que o protocolo não tem.";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Output handed to the page and not yet written by its terminals (base64 characters) past which
/// the page is behind: the shell lets the next output go instead of piling it up.
pub const BEHIND_ABOVE: usize = 2 << 20;
/// Written down to this, the page has caught up: the terminals that missed output redraw.
pub const CAUGHT_UP_AT: usize = 256 << 10;

/// Where an event goes: the page's outbox; false once the page is gone.
pub type Sink = Box<dyn Fn(Value) -> bool + Send>;

/// How long the page's `events` waits for one, at most, before it answers none.
pub const EVENTS_WAIT: Duration = Duration::from_secs(25);

/// The events the page has not taken yet, and the wake-up of the `events` that waits for them.
#[derive(Default)]
struct Pages {
    outbox: Mutex<Outbox<Value>>,
    ready: tokio::sync::Notify,
}

/// Before a row's key, the name its column terminal (the zsh of the row) goes by among the
/// terminals that missed output: the row's session goes by the key alone, and the two never stand
/// for each other.
const TERMINAL: &str = "terminal:";

/// The name of the row `key`'s column terminal in `missed`.
fn terminal_key(key: &str) -> String {
    format!("{TERMINAL}{key}")
}

#[derive(Default)]
struct HubState {
    sink: Option<Sink>,
    /// The last `connected` or `disconnected`.
    link: Option<Value>,
    /// The last `sessions`.
    sessions: Option<Value>,
    /// The last `install`: the rail's install line (`argos_core::install::Heard`), which a page
    /// reloaded hears again.
    install: Option<Value>,
    /// The last `pause` of this connection: argosd says it only after a `hello`, so a page
    /// reloaded with a pause held hears it from here, or it has no band and no way to resume.
    /// The link going drops it, and the next connection's `hello` brings it anew.
    pause: Option<Value>,
    /// A `show` no page took: the app `argosd show` opened connects before its page subscribes.
    show: Option<Value>,
    /// Output handed to the page that its terminals have not written yet (base64 characters),
    /// the sessions' and the column terminals' in one count.
    unwritten: usize,
    /// The terminals whose output was let go while the page was behind (a session by its key, a
    /// row's column terminal by `terminal:<key>`), each with whether it was asked to redraw; until
    /// its new screen passes, its output is let go too.
    missed: BTreeMap<String, bool>,
}

impl HubState {
    fn send(&mut self, event: Value) {
        if let Some(sink) = &self.sink
            && !sink(event)
        {
            self.sink = None;
        }
    }

    /// Output for the terminal `missed` knows as `key`, counted as handed to the page; false when
    /// it is let go instead: the page is behind, or that terminal missed some and waits for its
    /// new screen.
    fn counted(&mut self, key: String, event: &Value) -> bool {
        if self.unwritten > BEHIND_ABOVE || self.missed.contains_key(&key) {
            self.missed.entry(key).or_insert(false);
            return false;
        }
        self.unwritten += event
            .get("data")
            .and_then(Value::as_str)
            .map_or(0, str::len);
        true
    }
}

/// Between the supervisor and the page. A page that subscribes (the first one, or one reloaded)
/// is told at once where the link stands, the last rail and a `show` no page took, then every
/// event; screens and output before it subscribed are not kept: its terminals attach and get the
/// screen.
///
/// The page says how much output its terminals wrote (`written`). Past `BEHIND_ABOVE` unwritten,
/// output is let go here, so a flood (`yes`, a 20 MB `cat`) piles up neither in the shell nor in
/// the webview, and the other sessions keep their keys and clicks; once the page is down to
/// `CAUGHT_UP_AT`, the terminals that missed some are asked to attach again (`redraw`), and the
/// screen argosd sends them replaces what they missed.
///
/// A row's column terminal is a stream of its own (`terminal_screen`, `terminal_output`), passed
/// on under its own kind so no byte of it reaches a session's terminal, and counted with the
/// sessions' output: a flood in a column terminal is let go the same way, and that terminal is
/// named in the `terminals` of the `redraw`, never in its row's session's `keys`. Redrawing it is
/// a new `terminal_open`, and a `terminal_open` makes a NEW zsh be born when the row's has exited:
/// so the component must look at the row's `terminal.open` in the list before it calls
/// `shellOpen` on a redraw or a reconnect.
#[derive(Default)]
pub struct Hub {
    state: Mutex<HubState>,
    pages: Arc<Pages>,
}

impl Hub {
    // The output of a session and of a column terminal read alike, one arm each (the runner's
    // newer clippy would fold the second into its guard).
    #[allow(clippy::collapsible_match)]
    pub fn emit(&self, event: Value) {
        let mut state = lock(&self.state);
        let key = || event.get("key").and_then(Value::as_str).map(str::to_string);
        match event.get("kind").and_then(Value::as_str) {
            Some("connected") => state.link = Some(event.clone()),
            Some("disconnected") => {
                state.link = Some(event.clone());
                state.pause = None;
            }
            Some("pause") => state.pause = Some(event.clone()),
            Some("sessions") => state.sessions = Some(event.clone()),
            Some("install") => state.install = Some(event.clone()),
            Some("show") => {
                state.send(event.clone());
                if state.sink.is_none() {
                    state.show = Some(event);
                }
                return;
            }
            Some("screen") => {
                if let Some(key) = key() {
                    state.missed.remove(&key);
                }
            }
            Some("terminal_screen") => {
                if let Some(key) = key() {
                    state.missed.remove(&terminal_key(&key));
                }
            }
            Some("output") if state.sink.is_some() => {
                if !state.counted(key().unwrap_or_default(), &event) {
                    return;
                }
            }
            Some("terminal_output") if state.sink.is_some() => {
                if !state.counted(terminal_key(&key().unwrap_or_default()), &event) {
                    return;
                }
            }
            _ => {}
        }
        state.send(event);
    }

    /// The page wrote `chars` of the output it was handed (base64 characters).
    pub fn written(&self, chars: usize) {
        let mut state = lock(&self.state);
        state.unwritten = state.unwritten.saturating_sub(chars);
        if state.unwritten > CAUGHT_UP_AT {
            return;
        }
        let mut keys: Vec<String> = Vec::new();
        let mut terminals: Vec<String> = Vec::new();
        for (key, asked) in state.missed.iter_mut().filter(|(_, asked)| !**asked) {
            *asked = true;
            match key.strip_prefix(TERMINAL) {
                Some(row) => terminals.push(row.to_string()),
                None => keys.push(key.clone()),
            }
        }
        if !keys.is_empty() || !terminals.is_empty() {
            state.send(json!({"kind": "redraw", "keys": keys, "terminals": terminals}));
        }
    }

    /// A page subscribes: its number, for `take`. Its events wait in the outbox, where the page
    /// takes them as a command's answer, which WebKit gets as data: a channel handed each one to
    /// the page as JavaScript to run, and WebKit kept every script's source (18/11, 0.7 to 1.2 GB
    /// an hour).
    pub fn open_page(&self) -> u64 {
        let page = lock(&self.pages.outbox).open();
        let pages = Arc::clone(&self.pages);
        self.subscribe(Box::new(move |event| {
            let kept = lock(&pages.outbox).put(page, event);
            if kept {
                // Every waiting `events`: an old page's, left by a reload, must not take the
                // wake-up the new page's waits for.
                pages.ready.notify_waiters();
            }
            kept
        }));
        page
    }

    /// What `page` takes: the events that wait, or the next ones within `wait` (none when none
    /// came); `None` when another page subscribed since, or this one stopped taking.
    pub async fn take(&self, page: u64, wait: Duration) -> Option<Vec<Value>> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            // Waiting before looking: an event put between the look and the wait still wakes it
            // (`notify_waiters` keeps no wake-up for a wait that has not begun).
            let mut ready = std::pin::pin!(self.pages.ready.notified());
            ready.as_mut().enable();
            match lock(&self.pages.outbox).take(page) {
                None => return None,
                Some(events) if !events.is_empty() => return Some(events),
                Some(_) => {}
            }
            if tokio::time::timeout_at(deadline, ready).await.is_err() {
                return Some(Vec::new());
            }
        }
    }

    pub fn subscribe(&self, sink: Sink) {
        let mut state = lock(&self.state);
        let show = state.show.take();
        for event in [
            &state.link,
            &state.sessions,
            &state.install,
            &state.pause,
            &show,
        ]
        .into_iter()
        .flatten()
        {
            if !sink(event.clone()) {
                return;
            }
        }
        // A new page has written nothing of the old one's output, and its terminals attach anew.
        state.unwritten = 0;
        state.missed.clear();
        state.sink = Some(sink);
    }
}

/// A page subscribes to the events of the background process: its number, for `events`.
#[tauri::command]
pub fn subscribe(hub: State<'_, Arc<Hub>>) -> u64 {
    hub.open_page()
}

/// The events page `page` takes, as this command's answer (data, never JavaScript to run): those
/// that wait, or the next ones within `EVENTS_WAIT`; `null` when another page subscribed since.
#[tauri::command]
pub async fn events(page: u64, hub: State<'_, Arc<Hub>>) -> Result<Option<Vec<Value>>, String> {
    let hub = Arc::clone(&hub);
    Ok(hub.take(page, EVENTS_WAIT).await)
}

/// A request that waits for its reply (up to 10 s); the reply as JSON
/// (`{"kind":"reply","id":…,"error":…,"key":…}`).
#[tauri::command]
pub async fn request(body: Value, supervisor: State<'_, Supervisor>) -> Result<Value, String> {
    let request: Request = serde_json::from_value(body).map_err(|_| BAD_BODY.to_string())?;
    let client = supervisor.client().ok_or(NOT_CONNECTED)?;
    let reply: Message = tauri::async_runtime::spawn_blocking(move || client.request(request))
        .await
        .map_err(|e| e.to_string())??;
    serde_json::to_value(&reply).map_err(|e| e.to_string())
}

/// A request that gets no reply (`input`, `resize`). The page sends them one after another,
/// so they reach the session in the order typed. The write may wait on a full socket (up to
/// 10 s), so it runs off the runtime's threads, as `request` does.
#[tauri::command]
pub async fn send(body: Value, supervisor: State<'_, Supervisor>) -> Result<(), String> {
    let request: Request = serde_json::from_value(body).map_err(|_| BAD_BODY.to_string())?;
    let client = supervisor.client().ok_or(NOT_CONNECTED)?;
    tauri::async_runtime::spawn_blocking(move || client.send(request))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| crate::client::CLOSED.to_string())
}

/// How much of the output it was handed the page's terminals wrote (base64 characters, in
/// batches): the shell's measure of how far behind the page is.
#[tauri::command]
pub fn written(chars: usize, hub: State<'_, Arc<Hub>>) {
    hub.written(chars);
}

/// A link clicked in a terminal or in the reading column, where `argos_core::link` sends it: the
/// file the column takes, nothing once `open` took it, or the phrase that says why nothing opened.
#[tauri::command]
pub async fn open_link(
    link: Link,
    cwd: String,
    folders: Option<Vec<String>>,
    argos: State<'_, DropHome>,
) -> Result<Option<String>, String> {
    let argos_home = argos.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let home = std::env::var("HOME").unwrap_or_default();
        // A picture inside the session's folders is the column's, drawn by the window itself
        // (`argos_core::picture`): asked first, and with no duck-os in the way.
        let roots = crate::picture::roots(&cwd, &folders.unwrap_or_default());
        if let Some(picture) = argos_core::picture::shown(&link, &cwd, &home, &roots, on_disk) {
            return picture.map(Some);
        }
        // No profile table, no profile known: nothing goes to the duck-os (spec perfis §4).
        let table = profile_table(&argos_home, &home);
        let reading = Reading::of(table.as_ref());
        let args = match target(&link, &cwd, &home, reading, on_disk)? {
            Target::Reader(path) => return Ok(Some(path)),
            Target::Open(args) => args,
        };
        #[cfg(not(target_os = "linux"))]
        let open = |args: &[String]| {
            std::process::Command::new("/usr/bin/open")
                .args(args)
                .status()
                .is_ok_and(|status| status.success())
        };
        // Linux: the same decision, run by `xdg-open` or the file manager (`argos_core::link::on_linux`),
        // the first way that ends well being the one. Its output is nobody's.
        // What the AppImage's runtime set for this window (its libraries, its GTK modules) never
        // reaches the app that opens the link (`argos_core::linux::from_the_mount`).
        #[cfg(target_os = "linux")]
        let vars: std::collections::BTreeMap<String, String> = std::env::vars().collect();
        #[cfg(target_os = "linux")]
        let (gone, path) = (
            argos_core::linux::from_the_mount(&vars),
            argos_core::linux::path_without_mount(&vars),
        );
        #[cfg(target_os = "linux")]
        let open = |args: &[String]| {
            argos_core::link::on_linux(args).iter().any(|way| {
                let mut command = std::process::Command::new(&way[0]);
                for key in &gone {
                    command.env_remove(key);
                }
                if let Some(path) = &path {
                    command.env("PATH", path);
                }
                command
                    .args(&way[1..])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|status| status.success())
            })
        };
        // With no app for the editor's address (no VS Code), the file opens as text (open -t);
        // on Linux, it is shown in its folder.
        if open(&args) || fallback(&args).is_some_and(|other| open(&other)) {
            Ok(None)
        } else {
            Err(format!("Não consegui abrir: {}", args.join(" ")))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The bytes of a picture for a tab of the reading column, or the phrase that says why not
/// (`crate::picture::load`): only a picture inside the folders of the session whose tab it is.
/// The page asks again for each tab it draws; nothing of the file stays in the shell.
#[tauri::command]
pub async fn picture(
    path: String,
    cwd: String,
    folders: Vec<String>,
) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::picture::load(&path, &crate::picture::roots(&cwd, &folders))
            .map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A note for a tab of the reading column, as typed blocks (`argos_core::note`), or the phrase
/// that says why not (`argosd::notes::open`): only a `.md` inside the reach of the session whose
/// tab it is, its profile's roots included (`profile`: the one the session is of, where its
/// folder's root is of several), with where its wikilinks lead. The page asks again for each tab it draws; nothing of
/// the file stays in the shell.
#[tauri::command]
pub async fn document(
    path: String,
    cwd: String,
    folders: Vec<String>,
    profile: Option<String>,
    argos: State<'_, DropHome>,
) -> Result<argos_core::note::Note, String> {
    let argos_home = argos.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let home = std::env::var("HOME").unwrap_or_default();
        let table = profile_table(&argos_home, &home);
        let reach = argosd::notes::reach(&cwd, profile.as_deref(), &folders, table.as_ref());
        argosd::notes::open(&path, &reach)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The profile table, the Argos's own first, then the perfis one, as argosd reads them; none
/// without either.
fn profile_table(argos_home: &Path, home: &str) -> Option<ProfileTable> {
    let now = crate::drops::seconds(std::time::SystemTime::now()) as i64;
    argosd::profiles::read(argos_home, Path::new(home), now)
        .table
        .and_then(|text| ProfileTable::parse(&text))
}

/// What is on disk at a path, with every link in it followed; nothing for a path that leads nowhere.
fn on_disk(path: &str) -> Option<OnDisk> {
    let real = std::fs::canonicalize(path).ok()?;
    let meta = std::fs::metadata(&real).ok()?;
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    };
    // Windows has no execute bit: what runs is told by the extension, which the core's list of
    // documents already leaves out.
    #[cfg(windows)]
    let executable = false;
    Some(OnDisk {
        folder: meta.is_dir(),
        executable,
        real: real.to_str()?.to_string(),
    })
}

/// How long the Panorama's read of his asks may take (`READ_WITHIN_SECS`: a duck-os from before
/// #239 answers the whole page, and the read must not count it as down).
const PANORAMA_WITHIN: Duration = Duration::from_secs(argos_core::panorama::READ_WITHIN_SECS);

/// The Panorama lens: the cards come
/// from the rail, and his asks, the one read of the duck-os, go into them, built by
/// `argos_core::panorama`; the page only draws them. A duck-os that does not answer gives the cards
/// from the Argos alone, and a read that fails otherwise is a sentence the lens says, with why.
/// `rail` is the rail as the page knows it: each row's name, its conversation now and its last
/// Estado line (`argos_core::panorama::Rail`). `argos`, a row of a profile whose Pendências are
/// the Argos's (its account says `pendencias = "argos"`, `ProfileView.pending`): his asks are then
/// the argosd's list of that profile (`argosd::cli::profile_pending`, `panorama::from_argos`), and
/// the duck-os is not read.
#[tauri::command]
pub async fn panorama(
    profile: Option<String>,
    rail: Option<argos_core::panorama::Rail>,
    argos: Option<String>,
    home: State<'_, DropHome>,
) -> Result<Value, String> {
    use argos_core::panorama::{DOWN, Read, argos_only, build, from_argos, path};
    use argosd::mirror::{Fail, get};
    let argos_home = home.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let now = crate::drops::seconds(std::time::SystemTime::now()) as i64;
        let rail = rail.unwrap_or_default();
        if let Some(key) = argos {
            let listed = argosd::cli::profile_pending(&argos_home, &key).map(|i| from_argos(&i));
            let body: Read = match &listed {
                Ok(b) => Ok(b.as_str()),
                Err(why) => Err(why.trim_end_matches('.').to_string()),
            };
            let day = build(now, argosd::utc_offset(now), body, &rail);
            return serde_json::to_value(day).unwrap_or_else(|_| json!({ "down": DOWN }));
        }
        let got = get(DUCKOS_ADDR, &path(profile.as_deref()), PANORAMA_WITHIN);
        if matches!(got, Err(Fail::Down)) {
            // the duck-os down: the lens shows what the Argos knows
            let day = argos_only(now, argosd::utc_offset(now), &rail);
            return serde_json::to_value(day).unwrap_or_else(|_| json!({ "down": DOWN }));
        }
        let body: Read = match &got {
            Ok(b) => Ok(b.as_str()),
            Err(f) => Err(f.clone().sentence()),
        };
        let day = build(now, argosd::utc_offset(now), body, &rail);
        serde_json::to_value(day).unwrap_or_else(|_| json!({ "down": DOWN }))
    })
    .await
    .map_err(|e| e.to_string())
}

/// Whether the duck-os answers on 3200, within a second.
#[tauri::command]
pub async fn duckos_up() -> bool {
    // A standalone build never looks for the duck-os: its column is the Argos's own.
    if cfg!(feature = "standalone") {
        return false;
    }
    let Ok(addr) = DUCKOS_ADDR.parse() else {
        return false;
    };
    tauri::async_runtime::spawn_blocking(move || probe(addr, Duration::from_secs(1)))
        .await
        .unwrap_or(false)
}

/// What this build leaves out: with the cargo
/// feature `standalone`, the central, the Panorama, the profiles and the duck-os.
#[tauri::command]
pub fn edition() -> Value {
    serde_json::json!({ "standalone": cfg!(feature = "standalone") })
}

/// The last line of each session, from the file that already says its state. An id out of shape
/// is passed over: it names a file, and nothing outside this folder is read.
fn read_lines(dir: &Path, ids: &[String]) -> HashMap<String, String> {
    ids.iter()
        .filter(|id| is_session_id(id))
        .filter_map(|id| {
            let file = dir.join(format!("claude-code-{id}.json"));
            let json = std::fs::read_to_string(file).ok()?;
            Some((id.clone(), line_of(&json)?))
        })
        .collect()
}

/// Where the Janus emitter writes, as the background process finds it.
fn janus_dir() -> Option<PathBuf> {
    let set = std::env::var_os("ARGOS_JANUS_DIR").filter(|d| !d.is_empty());
    set.map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".janus/sessions")))
}

/// The line of each card of Ver todas.
#[tauri::command]
pub async fn session_lines(ids: Vec<String>) -> HashMap<String, String> {
    let Some(dir) = janus_dir() else {
        return HashMap::new();
    };
    tauri::async_runtime::spawn_blocking(move || read_lines(&dir, &ids))
        .await
        .unwrap_or_default()
}

/// The argos home, where dropped copies and their log live.
pub struct DropHome(pub PathBuf);

/// What the page did with a drop, as one more line of the drop log; an unknown word is dropped.
#[tauri::command]
pub fn note_drop(what: String, home: State<'_, DropHome>) {
    if let Some(what) = argos_core::drop::page_outcome(&what) {
        let now = crate::drops::seconds(std::time::SystemTime::now());
        crate::drops::note(&home.0, &argos_core::drop::log_line(now, what, None));
    }
}

/// One bounce of the Dock, for his ok that came with the window behind another app:
/// the dialog is up where he does not look, and the ask would run
/// out unseen. Informational: once, never until he comes.
#[tauri::command]
pub fn attention(window: tauri::WebviewWindow) {
    let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
}

/// How the page draws its terminals, read once when it opens (`argos_core::renderer`).
#[tauri::command]
pub fn renderer(home: State<'_, DropHome>) -> &'static str {
    argos_core::renderer::read(&home.0).name()
}

/// The page's counts of itself, every few minutes (`argos_core::page_stats`): numbers only, in
/// `<ARGOS_HOME>/page-stats.json`, which the memory measurement reads.
#[tauri::command]
pub fn page_stats(
    home: State<'_, DropHome>,
    stats: argos_core::page_stats::PageStats,
) -> Result<(), String> {
    let now = crate::drops::seconds(std::time::SystemTime::now()) as i64;
    write_page_stats(&home.0, &stats, now).map_err(|e| e.to_string())
}

/// Writes the counts with `0600`, by a temporary file renamed over the old one.
fn write_page_stats(
    home: &Path,
    stats: &argos_core::page_stats::PageStats,
    at: i64,
) -> io::Result<()> {
    use argosd::platform::PrivateMode;
    let file = home.join(argos_core::page_stats::FILE);
    let temp = home.join(format!("{}.tmp", argos_core::page_stats::FILE));
    let mut out = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .private_mode(0o600)
        .open(&temp)?;
    out.write_all(argos_core::page_stats::to_json(stats, at).as_bytes())?;
    out.sync_all()?;
    fs::rename(&temp, &file)
}

// Unix only: they read file modes and the uid, which a Windows file has not.
#[cfg(all(test, unix))]
mod tests {
    use std::sync::mpsc;

    use serde_json::json;

    use super::*;

    /// What a page takes from the hub within `wait`.
    fn take(hub: &Hub, page: u64, wait: Duration) -> Option<Vec<Value>> {
        tauri::async_runtime::block_on(hub.take(page, wait))
    }

    #[test]
    fn a_page_takes_the_events_as_data_in_order() {
        // 18/11: each event handed to the page by a channel was JavaScript run in the page, and
        // WebKit kept every script's source. A page now takes them as a command's answer.
        let hub = Hub::default();
        hub.emit(json!({"kind": "connected"}));
        hub.emit(json!({"kind": "sessions", "sessions": [{"key": "a"}]}));
        let page = hub.open_page();
        hub.emit(json!({"kind": "output", "key": "a", "data": "YQ=="}));
        assert_eq!(
            take(&hub, page, Duration::from_millis(50)),
            Some(vec![
                json!({"kind": "connected"}),
                json!({"kind": "sessions", "sessions": [{"key": "a"}]}),
                json!({"kind": "output", "key": "a", "data": "YQ=="}),
            ])
        );
    }

    #[test]
    fn a_take_waits_for_the_next_event_and_comes_back_empty_at_its_deadline() {
        let hub = Arc::new(Hub::default());
        let page = hub.open_page();
        assert_eq!(take(&hub, page, Duration::from_millis(30)), Some(vec![]));
        let later = Arc::clone(&hub);
        let emitter = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            later.emit(json!({"kind": "show", "key": "a"}));
        });
        let began = std::time::Instant::now();
        assert_eq!(
            take(&hub, page, Duration::from_secs(5)),
            Some(vec![json!({"kind": "show", "key": "a"})])
        );
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "{:?}",
            began.elapsed()
        );
        emitter.join().unwrap();
    }

    #[test]
    fn a_new_page_is_woken_by_the_next_event_while_the_old_page_still_waits() {
        // A reloaded page leaves its last `events` waiting: the next event must not wake only that
        // one, or the new page waits out its deadline.
        let hub = Arc::new(Hub::default());
        let old = hub.open_page();
        let first = Arc::clone(&hub);
        let old_take = std::thread::spawn(move || take(&first, old, Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(100));
        let new = hub.open_page();
        let second = Arc::clone(&hub);
        let new_take = std::thread::spawn(move || {
            let began = std::time::Instant::now();
            (take(&second, new, Duration::from_secs(5)), began.elapsed())
        });
        std::thread::sleep(Duration::from_millis(100));
        hub.emit(json!({"kind": "show", "key": "a"}));
        let (events, waited) = new_take.join().unwrap();
        assert_eq!(events, Some(vec![json!({"kind": "show", "key": "a"})]));
        assert!(waited < Duration::from_secs(2), "{waited:?}");
        assert_eq!(old_take.join().unwrap(), None);
    }

    #[test]
    fn an_old_page_takes_nothing_once_a_new_one_subscribed() {
        let hub = Hub::default();
        hub.emit(json!({"kind": "connected"}));
        let old = hub.open_page();
        let new = hub.open_page();
        assert_eq!(take(&hub, old, Duration::from_millis(10)), None);
        assert_eq!(
            take(&hub, new, Duration::from_millis(10)),
            Some(vec![json!({"kind": "connected"})])
        );
    }

    const ID: &str = "f2a9c4e7-1b3d-4f6e-9a8c-2d4b6f8e0a17";
    const OTHER: &str = "0bd7e3a2-1111-4222-8333-444455556666";

    fn record(line: &str) -> String {
        format!(
            r#"{{"harness":"claude-code","session_id":"s","state":"working","last_line":"{line}"}}"#
        )
    }

    #[test]
    fn what_is_on_disk_follows_every_link_and_says_what_may_run() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        // Mutation: the path as asked -> a link named relatorio.pdf to a script is taken for a
        // document, and an `open` clicked in an answer runs the script.
        let dir = tempfile::tempdir().unwrap();
        // The temporary folder is itself behind a link on macOS (/var to /private/var).
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let at = |name: &str| root.join(name).to_str().unwrap().to_string();
        std::fs::write(at("relatorio.pdf"), "pdf").unwrap();
        std::fs::write(at("instalar.command"), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(
            at("instalar.command"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        std::fs::create_dir(at("entrega")).unwrap();
        symlink(at("instalar.command"), at("atalho.pdf")).unwrap();
        symlink(at("nada"), at("solto.pdf")).unwrap();

        let plain = on_disk(&at("relatorio.pdf")).unwrap();
        assert_eq!(
            (plain.folder, plain.executable, plain.real.as_str()),
            (false, false, at("relatorio.pdf").as_str())
        );
        let script = on_disk(&at("instalar.command")).unwrap();
        assert!(script.executable && !script.folder);
        // A folder is searchable, which is no execute bit of a file.
        let folder = on_disk(&at("entrega")).unwrap();
        assert!(folder.folder && !folder.executable);
        let linked = on_disk(&at("atalho.pdf")).unwrap();
        assert_eq!(
            (linked.executable, linked.real.as_str()),
            (true, at("instalar.command").as_str())
        );
        assert_eq!(on_disk(&at("solto.pdf")), None);
        assert_eq!(on_disk(&at("nada")), None);

        // And the whole way: the link named as a document is only shown, by the file it leads to.
        let link = Link::Open {
            target: at("atalho.pdf"),
        };
        assert_eq!(
            target(&link, "/", "/", Reading::Unknown, on_disk),
            Ok(Target::Open(vec!["-R".into(), at("instalar.command")]))
        );
        let document = Link::Open {
            target: at("relatorio.pdf"),
        };
        assert_eq!(
            target(&document, "/", "/", Reading::Unknown, on_disk),
            Ok(Target::Open(vec![at("relatorio.pdf")]))
        );
    }

    #[test]
    fn a_cmd_click_on_a_picture_goes_to_the_column_by_the_file_on_disk() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let at = |name: &str| root.join(name).to_str().unwrap().to_string();
        std::fs::create_dir(at("sessao")).unwrap();
        std::fs::create_dir(at("fora")).unwrap();
        std::fs::write(at("sessao/tela.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        std::fs::write(at("fora/privada.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        symlink(at("fora/privada.png"), at("sessao/atalho.png")).unwrap();
        let roots = crate::picture::roots(&at("sessao"), &[]);
        let shown =
            |link: &Link| argos_core::picture::shown(link, &at("sessao"), "/", &roots, on_disk);
        let path = |p: &str| Link::Path {
            path: p.into(),
            line: None,
        };
        assert_eq!(shown(&path("tela.png")), Some(Ok(at("sessao/tela.png"))));
        // A link out of the session's folder is not the column's: the Cmd+click goes on as before,
        // and the "ver" says why.
        assert_eq!(shown(&path("atalho.png")), None);
        assert_eq!(
            shown(&Link::Picture {
                path: "atalho.png".into()
            }),
            Some(Err(argos_core::picture::OUTSIDE.into()))
        );
        assert_eq!(shown(&path(&at("fora/privada.png"))), None);
    }

    #[test]
    fn the_lines_come_from_the_janus_records() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(format!("claude-code-{ID}.json")),
            record("Auditoria"),
        )
        .unwrap();
        let lines = read_lines(dir.path(), &[ID.to_string(), OTHER.to_string()]);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[ID], "Auditoria");
    }

    #[test]
    fn an_id_out_of_shape_never_leaves_the_folder() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("sessions");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(root.path().join("claude-code-x.json"), record("segredo")).unwrap();
        std::fs::write(dir.join("claude-code-.json"), record("sem id")).unwrap();
        let lines = read_lines(&dir, &["../claude-code-x".to_string(), String::new()]);
        assert!(lines.is_empty(), "{lines:?}");
    }

    fn page() -> (Sink, mpsc::Receiver<Value>) {
        let (tx, rx) = mpsc::channel();
        (Box::new(move |v| tx.send(v).is_ok()), rx)
    }

    #[test]
    fn a_page_that_arrives_late_gets_the_link_and_the_rail() {
        let hub = Hub::default();
        hub.emit(json!({"kind": "connected"}));
        hub.emit(json!({"kind": "sessions", "sessions": [{"key": "a"}]}));
        hub.emit(json!({"kind": "output", "key": "a", "data": "YQ=="}));
        hub.emit(json!({"kind": "sessions", "sessions": [{"key": "b"}]}));
        let (sink, rx) = page();
        hub.subscribe(sink);
        hub.emit(json!({"kind": "output", "key": "b", "data": "Yg=="}));
        let got: Vec<Value> = rx.try_iter().collect();
        assert_eq!(
            got,
            [
                json!({"kind": "connected"}),
                json!({"kind": "sessions", "sessions": [{"key": "b"}]}),
                json!({"kind": "output", "key": "b", "data": "Yg=="}),
            ]
        );
    }

    #[test]
    fn a_show_before_the_page_subscribes_reaches_it_after_the_rail_once() {
        // `argosd show` with the app closed: the app connects, the show comes, and only then
        // does the page subscribe.
        let hub = Hub::default();
        hub.emit(json!({"kind": "connected"}));
        hub.emit(json!({"kind": "sessions", "sessions": [{"key": "a"}]}));
        hub.emit(json!({"kind": "show", "key": "a"}));
        let (sink, rx) = page();
        hub.subscribe(sink);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [
                json!({"kind": "connected"}),
                json!({"kind": "sessions", "sessions": [{"key": "a"}]}),
                json!({"kind": "show", "key": "a"}),
            ]
        );
        // Taken: a page reloaded later does not choose it again.
        let (again, again_rx) = page();
        hub.subscribe(again);
        assert_eq!(again_rx.try_iter().count(), 2);
    }

    #[test]
    fn a_reloaded_page_hears_the_pause_of_this_connection_and_none_after_the_link_went() {
        // argosd says the pause only after a hello: a page reloaded with one held hears it here.
        let hub = Hub::default();
        hub.emit(json!({"kind": "connected"}));
        hub.emit(json!({"kind": "sessions", "sessions": [{"key": "a"}]}));
        hub.emit(json!({"kind": "pause", "since": 100, "available": true, "said": "Pausado."}));
        let (sink, rx) = page();
        hub.subscribe(sink);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [
                json!({"kind": "connected"}),
                json!({"kind": "sessions", "sessions": [{"key": "a"}]}),
                json!({"kind": "pause", "since": 100, "available": true, "said": "Pausado."}),
            ]
        );
        // The link went: a page reloaded now hears no pause of an argosd that may have none.
        hub.emit(json!({"kind": "disconnected"}));
        let (again, again_rx) = page();
        hub.subscribe(again);
        assert_eq!(
            again_rx.try_iter().collect::<Vec<_>>(),
            [
                json!({"kind": "disconnected"}),
                json!({"kind": "sessions", "sessions": [{"key": "a"}]}),
            ]
        );
    }

    #[test]
    fn a_reloaded_page_takes_the_place_of_the_old_one() {
        let hub = Hub::default();
        let (old, old_rx) = page();
        hub.subscribe(old);
        hub.emit(json!({"kind": "disconnected"}));
        let (new, new_rx) = page();
        hub.subscribe(new);
        hub.emit(json!({"kind": "connected"}));
        assert_eq!(old_rx.try_iter().count(), 1);
        assert_eq!(
            new_rx.try_iter().collect::<Vec<_>>(),
            [
                json!({"kind": "disconnected"}),
                json!({"kind": "connected"})
            ]
        );
    }

    fn output(key: &str, data: &str) -> Value {
        json!({"kind": "output", "key": key, "data": data})
    }

    /// A row's column terminal's output, under the row's key, which is its session's too.
    fn terminal_output(key: &str, data: &str) -> Value {
        json!({"kind": "terminal_output", "key": key, "data": data})
    }

    fn terminal_screen(key: &str, data: &str) -> Value {
        json!({"kind": "terminal_screen", "key": key, "data": data})
    }

    /// Output made of `chunk` handed to a page that writes none of it, until it is past
    /// `BEHIND_ABOVE`; how much.
    fn fall_behind_by(hub: &Hub, chunk: &str, made: impl Fn(&str) -> Value) -> usize {
        let mut handed = 0;
        while handed <= BEHIND_ABOVE {
            hub.emit(made(chunk));
            handed += chunk.len();
        }
        handed
    }

    fn fall_behind(hub: &Hub, key: &str, chunk: &str) -> usize {
        fall_behind_by(hub, chunk, |data| output(key, data))
    }

    #[test]
    fn a_column_terminal_s_bytes_reach_the_page_as_its_own_and_a_session_s_as_the_session_s() {
        // The row and its session go by the same key: only the kind tells the page's two streams
        // apart, so it passes as it came, each way.
        let hub = Hub::default();
        let (sink, rx) = page();
        hub.subscribe(sink);
        let sent = [
            terminal_screen("a", "JCA="),
            output("a", "YQ=="),
            terminal_output("a", "bHM="),
            json!({"kind": "screen", "key": "a", "data": "c2NyZWVu"}),
        ];
        for event in &sent {
            hub.emit(event.clone());
        }
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), sent);
    }

    #[test]
    fn a_flood_in_a_column_terminal_is_let_go_and_redraws_it_not_its_session() {
        let hub = Hub::default();
        let (sink, rx) = page();
        hub.subscribe(sink);
        let chunk = "x".repeat(64 << 10);
        let handed = fall_behind_by(&hub, &chunk, |data| terminal_output("a", data));
        assert_eq!(rx.try_iter().count(), handed / chunk.len());
        // Behind: the flood stops here, before the page.
        hub.emit(terminal_output("a", &chunk));
        assert_eq!(rx.try_iter().count(), 0);
        // Caught up: the row's column terminal is named for a redraw, and no session is.
        hub.written(handed - CAUGHT_UP_AT);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [json!({"kind": "redraw", "keys": [], "terminals": ["a"]})]
        );
        hub.written(CAUGHT_UP_AT);
        assert_eq!(rx.try_iter().count(), 0);
        // Until its new screen, the column terminal gets none of its output; the row's session's
        // flows, and a session's screen is not the column terminal's.
        let screen = json!({"kind": "screen", "key": "a", "data": "c2NyZWVu"});
        hub.emit(terminal_output("a", "YQ=="));
        hub.emit(screen.clone());
        hub.emit(output("a", "YQ=="));
        hub.emit(terminal_output("a", "YQ=="));
        hub.emit(terminal_screen("a", "JCA="));
        hub.emit(terminal_output("a", "Yg=="));
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [
                screen,
                output("a", "YQ=="),
                terminal_screen("a", "JCA="),
                terminal_output("a", "Yg=="),
            ]
        );
    }

    #[test]
    fn a_column_terminal_and_the_sessions_are_one_count_and_each_redraws_by_its_own_name() {
        let hub = Hub::default();
        let (sink, rx) = page();
        hub.subscribe(sink);
        let chunk = "x".repeat(64 << 10);
        // A session's flood holds the column terminal's output back too, the page being one.
        let handed = fall_behind(&hub, "a", &chunk);
        assert_eq!(rx.try_iter().count(), handed / chunk.len());
        hub.emit(terminal_output("a", "YQ=="));
        hub.emit(output("b", "Yg=="));
        assert_eq!(rx.try_iter().count(), 0);
        hub.written(handed - CAUGHT_UP_AT);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [json!({"kind": "redraw", "keys": ["b"], "terminals": ["a"]})]
        );
        // And what the column terminal's xterm writes is counted as written, as a session's is.
        hub.emit(terminal_screen("a", "JCA="));
        let rounds = 3 * BEHIND_ABOVE / chunk.len();
        for _ in 0..rounds {
            hub.emit(terminal_output("a", &chunk));
            hub.written(chunk.len());
        }
        let got: Vec<Value> = rx.try_iter().collect();
        assert_eq!(got.len(), 1 + rounds);
        assert!(got[1..].iter().all(|e| e["kind"] == "terminal_output"));
    }

    #[test]
    fn a_placement_is_waited_for_longer_than_argosd_may_take_with_it() {
        // argosd answers a `terminal_place` after up to 5 s for a new zsh's first prompt
        // (`FIRST_PROMPT`) and up to 3.5 s for its write thread (`PLACE_ANSWER`): a shorter wait
        // here would call "no answer" a placement that is still on its way.
        assert!(crate::client::REPLY_WITHIN > Duration::from_millis(5_000 + 3_500));
    }

    #[test]
    fn a_page_that_falls_behind_misses_output_and_redraws_once_caught_up() {
        let hub = Hub::default();
        let (sink, rx) = page();
        hub.subscribe(sink);
        let chunk = "x".repeat(64 << 10);
        let handed = fall_behind(&hub, "a", &chunk);
        assert_eq!(rx.try_iter().count(), handed / chunk.len());
        // Behind: the flood goes no further than the shell, for any session.
        hub.emit(output("a", &chunk));
        hub.emit(output("b", "Yg=="));
        assert_eq!(rx.try_iter().count(), 0);
        // Not caught up yet: nothing asked.
        hub.written(handed - CAUGHT_UP_AT - 1);
        assert_eq!(rx.try_iter().count(), 0);
        // Caught up: one redraw for both, and not again.
        hub.written(1);
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [json!({"kind": "redraw", "keys": ["a", "b"], "terminals": []})]
        );
        hub.written(CAUGHT_UP_AT);
        assert_eq!(rx.try_iter().count(), 0);
        // Until its new screen, a terminal that missed output gets none: it would land on the old
        // screen. The screen resets it, and its output flows again.
        hub.emit(output("a", "YQ=="));
        assert_eq!(rx.try_iter().count(), 0);
        let screen = json!({"kind": "screen", "key": "a", "data": "c2NyZWVu"});
        hub.emit(screen.clone());
        hub.emit(output("a", "YQ=="));
        assert_eq!(
            rx.try_iter().collect::<Vec<_>>(),
            [screen, output("a", "YQ==")]
        );
    }

    #[test]
    fn output_flows_while_the_page_keeps_up() {
        let hub = Hub::default();
        let (sink, rx) = page();
        hub.subscribe(sink);
        let chunk = "x".repeat(64 << 10);
        let rounds = 3 * BEHIND_ABOVE / chunk.len();
        for _ in 0..rounds {
            hub.emit(output("a", &chunk));
            hub.written(chunk.len());
        }
        let got: Vec<Value> = rx.try_iter().collect();
        assert_eq!(got.len(), rounds);
        assert!(got.iter().all(|e| e["kind"] == "output"));
    }

    #[test]
    fn a_reloaded_page_starts_caught_up() {
        let hub = Hub::default();
        let (old, _old_rx) = page();
        hub.subscribe(old);
        fall_behind(&hub, "a", &"x".repeat(64 << 10));
        hub.emit(output("a", "YQ=="));
        // A new page writes nothing of the old one's output, and its terminals attach anew.
        let (new, new_rx) = page();
        hub.subscribe(new);
        hub.emit(output("a", "Yg=="));
        assert_eq!(new_rx.try_iter().collect::<Vec<_>>(), [output("a", "Yg==")]);
    }

    #[test]
    fn a_page_that_is_gone_is_let_go() {
        let hub = Hub::default();
        let (sink, rx) = page();
        hub.subscribe(sink);
        drop(rx);
        hub.emit(json!({"kind": "connected"}));
        assert!(lock(&hub.state).sink.is_none());
    }

    #[test]
    fn the_page_counts_are_written_alone_with_0600() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let stats = argos_core::page_stats::PageStats {
            dom_nodes: 10,
            live: 4,
            screens: 30,
            lines: 900,
            pieces: 2,
            tabs: 1,
            pages: 0,
        };
        write_page_stats(home.path(), &stats, 1_795_300_000).unwrap();
        write_page_stats(home.path(), &stats, 1_795_300_300).unwrap();
        let file = home.path().join("page-stats.json");
        let v: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["at"], 1_795_300_300_i64);
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let names: Vec<_> = fs::read_dir(home.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["page-stats.json"]);
    }
}
