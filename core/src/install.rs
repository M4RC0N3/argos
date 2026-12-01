//! The installer's rules, with no IO. A package's window installs argosd on its first launch only when nothing is installed; a
//! newer package never replaces or restarts the argosd that runs, it only says so, and his act
//! does the rest. The phrases are the ones the Mac, Windows and Linux installers share.

use std::path::{Component, Path, PathBuf};

/// Said once, after the first launch installed argosd and its LaunchAgent.
pub const INSTALLED: &str = "O processo de fundo do Argos está instalado: as sessões vivem nele e seguem abertas quando a janela fecha.";

/// Said by a window that runs from the disk image, or from where Gatekeeper moved it before it
/// was dragged anywhere (App Translocation): a path that changes, which the plist cannot keep.
pub const DRAG: &str = "Arraste o Argos para a pasta Aplicativos e abra de lá.";

/// The line a window shows when its package carries another argosd than the one running: `open`
/// is how many sessions an update closes, counted by argosd at that moment.
pub fn newer(open: usize) -> String {
    let lead = "Há um processo de fundo novo neste Argos.";
    match open {
        0 => format!("{lead} Nenhuma sessão está aberta: atualizar não fecha nada."),
        1 => format!("{lead} Atualizar fecha a sessão aberta; ela volta fechada, com retomar."),
        n => format!(
            "{lead} Atualizar fecha as {n} sessões abertas; elas voltam fechadas, com retomar."
        ),
    }
}

/// The same line when argosd did not answer, so the count is not known: never "nenhuma".
pub fn newer_unknown() -> String {
    "Há um processo de fundo novo neste Argos. O processo de fundo não respondeu, então não sei quantas sessões estão abertas: atualizar fecha todas as que estiverem; elas voltam fechadas, com retomar.".into()
}

/// Said by a packaged window that finds an argosd running outside the full install (its binary
/// deleted, a broken link, a job of another folder): it holds sessions, and the window never
/// touches it.
pub const RUNNING: &str = "Um processo de fundo do Argos está rodando fora da instalação de sempre; nada foi mexido nele. Para instalar, feche-o antes, no Terminal.";

/// What removing Argos says before his ok: `state` is where the state stays, as the system
/// writes it (`~/.argos`, `%USERPROFILE%\.argos`).
pub fn remove(open: usize, state: &str) -> String {
    let stays = format!("O estado em {state} fica onde está.");
    match open {
        0 => format!("Nenhuma sessão está aberta. {stays}"),
        1 => format!("Remover fecha a sessão aberta. {stays}"),
        n => format!("Remover fecha as {n} sessões abertas. {stays}"),
    }
}

/// The same before his ok when argosd did not answer: never "nenhuma".
pub fn remove_unknown(state: &str) -> String {
    format!(
        "Remover fecha as sessões abertas, se houver alguma; o Argos não conseguiu contá-las agora. \
         O estado em {state} fica onde está."
    )
}

/// Where a window runs from, for installing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// `/Applications/Argos.app` or the user's own `~/Applications/Argos.app`: a path that stays,
    /// which becomes argosd's `ARGOS_WINDOW`.
    Installable,
    /// Anywhere else (the disk image, App Translocation, Downloads): [`DRAG`].
    Drag,
}

const PROGRAM: &str = "Argos.app/Contents/MacOS/argos";

/// An allowlist, never a list of bad places: the program, by its real path (the caller resolves
/// links and `..`), is `/Applications/Argos.app/Contents/MacOS/argos` or the same under
/// `<user_home>/Applications`. A `..` left in the path is refused.
pub fn place(program: &Path, user_home: &Path) -> Place {
    if program
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Place::Drag;
    }
    let allowed = [
        Path::new("/Applications").join(PROGRAM),
        user_home.join("Applications").join(PROGRAM),
    ];
    if allowed.iter().any(|a| a == program) {
        Place::Installable
    } else {
        Place::Drag
    }
}

/// The build id the window and argosd of one package share: the version and the commit put in
/// at build time (`ARGOS_COMMIT`). Not the binary's hash, which every signature changes. A build
/// with no commit is `dev`, and a window that carries no argosd never compares.
pub fn build_id(version: &str, commit: Option<&str>) -> String {
    match commit {
        Some(c) if !c.is_empty() => format!("{version}+{c}"),
        _ => format!("{version}+dev"),
    }
}

/// This program's build id: `ARGOS_COMMIT` read when it was compiled.
pub fn this_build() -> String {
    build_id(env!("CARGO_PKG_VERSION"), option_env!("ARGOS_COMMIT"))
}

/// What is there before the window does anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// `~/.argos/bin/argosd`.
    pub binary: bool,
    /// The LaunchAgent's plist.
    pub plist: bool,
    /// `launchctl print gui/<uid>/com.melo.argosd` answers.
    pub loaded: bool,
    /// An argosd runs: the job has a pid, or the socket answers. It holds sessions.
    pub running: bool,
}

/// What the window does on launch, before it connects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum First {
    /// The package carries no argosd (his `make install`): nothing.
    NotPackaged,
    /// Everything is there: nothing.
    Installed,
    /// The binary and the plist, not loaded (a `bootout` of his): `launchctl enable` and
    /// `bootstrap` of that plist, nothing written; a start with no session to close.
    Load,
    /// The binary, no plist (what `make uninstall` leaves): write the plist and load it; the
    /// binary is not touched. It writes `ARGOS_WINDOW`, so it checks the place first. A loaded
    /// job with no process is booted out first.
    WritePlist,
    /// No binary: copy argosd out, write the plist, `enable`, `bootstrap`, say [`INSTALLED`]. A
    /// loaded job with no process is booted out first.
    Install,
    /// Something to write, from a place the window cannot keep: say [`DRAG`].
    Drag,
    /// Something to do, with an argosd running: nothing is touched, say [`RUNNING`].
    Running,
}

/// `packaged` says whether the app carries an argosd (`Contents/MacOS/argosd`).
pub fn first_launch(packaged: bool, found: Found, place: Place) -> First {
    if !packaged {
        return First::NotPackaged;
    }
    if found.binary && found.plist && found.loaded {
        return First::Installed;
    }
    // Every other step loads, writes or boots out: never under an argosd that holds sessions.
    if found.running {
        return First::Running;
    }
    let writes = match found {
        Found {
            binary: true,
            plist: true,
            ..
        } => return First::Load,
        Found { binary: true, .. } => First::WritePlist,
        Found { binary: false, .. } => First::Install,
    };
    match place {
        Place::Installable => writes,
        Place::Drag => First::Drag,
    }
}

/// What the window says once connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Update {
    Same,
    /// The package carries another argosd: say [`newer`], and change nothing.
    Newer,
}

/// `bundled` is the window's own build id when its package carries an argosd, else None;
/// `running` is the build argosd sent after the hello (an argosd from before sent none).
pub fn update(bundled: Option<&str>, running: Option<&str>) -> Update {
    match bundled {
        Some(b) if running != Some(b) => Update::Newer,
        _ => Update::Same,
    }
}

/// The app menu's item that updates argosd, his act from the window: the only way the app
/// replaces the background process's binary.
pub const UPGRADE_ITEM: &str = "Atualizar o processo de fundo…";

/// The update item in the app menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A window that carries no argosd (his `make install`), or one that is not installed.
    Hidden,
    /// Installed, with the same argosd as the one that runs.
    Disabled,
    /// The package carries another argosd.
    Enabled,
}

/// `packaged` says whether the app carries an argosd; `place`, where it runs from.
pub fn upgrade_item(packaged: bool, place: Place, update: Update) -> Item {
    match (packaged, place, update) {
        (true, Place::Installable, Update::Newer) => Item::Enabled,
        (true, Place::Installable, Update::Same) => Item::Disabled,
        _ => Item::Hidden,
    }
}

/// The app menu's item that removes Argos, his act from the window.
pub const REMOVE_ITEM: &str = "Remover o Argos…";

/// The remove item: only in a package installed where it may stay, and then always on, since
/// removing needs no new build. His `make install` window has none (`make uninstall` is his way).
pub fn remove_item(packaged: bool, place: Place) -> Item {
    match (packaged, place) {
        (true, Place::Installable) => Item::Enabled,
        _ => Item::Hidden,
    }
}

/// The removal's dialog: what it closes, counted when he clicked, what stays, and the word.
pub fn remove_dialog(open: Option<usize>) -> String {
    let closes = match open {
        Some(n) => remove(n, "~/.argos"),
        None => remove_unknown("~/.argos"),
    };
    format!("{closes} Digite remover e clique em Remover.")
}

/// The removal went through: argosd stopped and left the login items, the app is in the Trash
/// (where "Put Back" returns it).
pub const REMOVED: &str =
    "O Argos foi para o Lixo, e o processo de fundo parou. O estado em ~/.argos fica onde está.";

/// The `bootout` did not end within its wait: it was sent, so argosd may have stopped and the
/// sessions closed, but the LaunchAgent and the app stay.
pub const REMOVE_STUCK: &str = "O processo de fundo não saiu em 10 s; ele pode ter parado e fechado as sessões, mas o início da sessão e o app ficaram.";

/// argosd stopped, but the LaunchAgent did not go: what failed, and the file to delete (a
/// `.dmg` install has no `make`).
pub fn plist_stays(error: &str, plist: &Path) -> String {
    format!(
        "O processo de fundo parou, mas o início da sessão não foi apagado ({error}): apague {}.",
        plist.display()
    )
}

/// argosd stopped and its LaunchAgent went, but the app could not go to the Trash.
pub const TRASH_REFUSED: &str = "O processo de fundo parou e saiu do início da sessão. Arraste o Argos para o Lixo para terminar.";

/// The word his update asks for, at the Terminal (`argosd upgrade`) and in the window's dialog:
/// exactly that, with only the line end a terminal or osascript leaves.
pub fn says_restart(typed: &str) -> bool {
    says("reiniciar", typed)
}

/// The word removing asks for, in the window's dialog: "remover", by the same rule.
pub fn says_remove(typed: &str) -> bool {
    says("remover", typed)
}

/// `typed` is exactly `word`, with only the line end a terminal or osascript leaves.
pub fn says(word: &str, typed: &str) -> bool {
    typed.trim_end_matches(['\n', '\r']) == word
}

/// The dialog's text: what the update closes, counted when he clicked, and the word.
pub fn upgrade_dialog(open: Option<usize>) -> String {
    let closes = match open {
        Some(n) => newer(n),
        None => newer_unknown(),
    };
    format!("{closes} Digite reiniciar e clique em Atualizar.")
}

/// What the dialog decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Restart,
    /// "Agora não", Enter, Esc, another word, or an osascript that failed: nothing happens.
    No,
}

/// `ended_well` is osascript's exit status; `printed`, what it printed. Only the text typed when
/// the verb was clicked, and only "reiniciar", updates: the window compares the text, never the
/// button.
pub fn dialog_answer(ended_well: bool, printed: &str) -> Answer {
    if ended_well && says_restart(printed) {
        Answer::Restart
    } else {
        Answer::No
    }
}

/// The removal's answer, by the same rule as [`dialog_answer`]: only "remover", typed when the
/// verb was clicked, removes.
pub fn remove_answer(ended_well: bool, printed: &str) -> bool {
    ended_well && says_remove(printed)
}

/// The confirm dialogs' one model: fixed text whose only variable is the verb, put in at
/// compile time.
macro_rules! ask_script {
    ($verb:literal) => {
        concat!(
            r#"on run argv
	set iconFile to missing value
	try
		set iconFile to (POSIX file (item 2 of argv)) as alias
	end try
	if iconFile is missing value then
		set answer to display dialog (item 1 of argv) default answer "" buttons {"Agora não", "#,
            "\"", $verb, "\"",
            r#"} default button "Agora não" cancel button "Agora não" with title "Argos" with icon caution
	else
		set answer to display dialog (item 1 of argv) default answer "" buttons {"Agora não", "#,
            "\"", $verb, "\"",
            r#"} default button "Agora não" cancel button "Agora não" with title "Argos" with icon iconFile
	end if
	if button returned of answer is "#,
            "\"", $verb, "\"",
            r#" then return text returned of answer
	return ""
end run
"#
        )
    };
}

/// The dialog, for `osascript -`: fixed text, with the words of the moment in `argv` (item 1, the
/// text of [`upgrade_dialog`]; item 2, the package's `.icns`), never put into the script. An icon
/// that is not there falls back to the system's caution icon. "Agora não" is the default and the
/// cancel button, so Enter and Esc end it with an error and nothing printed.
pub const UPGRADE_SCRIPT: &str = ask_script!("Atualizar");

/// The removal's dialog: the same model with "Remover", the words of [`remove_dialog`] and the
/// icon by `argv`.
pub const REMOVE_SCRIPT: &str = ask_script!("Remover");

/// The installed argosd is already this package's: the Terminal's `argosd upgrade` and the
/// window's item both say so and swap nothing.
pub const ALREADY: &str = "O processo de fundo já é o deste Argos; nada a trocar.";

/// `installed` and `ours` are the two binaries as read from disk; only two that read and are
/// equal are the same. Checked after his answer and before the swap: a dialog that waited may
/// find the Terminal already did it, and a second swap would close every session again.
pub fn already(installed: Option<&[u8]>, ours: Option<&[u8]>) -> bool {
    matches!((installed, ours), (Some(a), Some(b)) if a == b)
}

/// The `bootstrap` after a swap was refused: what failed, and the line that brings argosd back,
/// ready for the Terminal (the open window cannot load it again by itself).
pub fn not_back(error: &str, domain: &str, plist: &Path) -> String {
    let path = plist.to_string_lossy().replace('\'', "'\\''");
    format!(
        "O argosd não voltou ({error}). Para trazê-lo de volta, rode no Terminal: \
         launchctl bootstrap {domain} '{path}'"
    )
}

/// The update item's state as last set, so the shell asks the menu only for a change: every
/// argosd message passes by the item, and each set waits for AppKit's main thread. It starts
/// off, as the item is made.
#[derive(Debug, Default)]
pub struct ItemState(std::sync::atomic::AtomicBool);

impl ItemState {
    /// Records `on` and says whether it differs from the state before.
    pub fn changed(&self, on: bool) -> bool {
        self.0.swap(on, std::sync::atomic::Ordering::SeqCst) != on
    }
}

/// The update went through: argosd is the package's and is up.
pub const UPDATED: &str =
    "Processo de fundo atualizado e de pé. As sessões voltam fechadas, com retomar.";

/// What the update or the removal did, for `osascript -`: a dialog with one button, `argv`'s
/// item 1 (a phrase of the update or the removal) and item 2 (the `.icns`, or the system's note icon), fixed text like
/// [`UPGRADE_SCRIPT`].
pub const UPGRADE_RESULT_SCRIPT: &str = r#"on run argv
	set iconFile to missing value
	try
		set iconFile to (POSIX file (item 2 of argv)) as alias
	end try
	if iconFile is missing value then
		display dialog (item 1 of argv) buttons {"OK"} default button "OK" with title "Argos" with icon note
	else
		display dialog (item 1 of argv) buttons {"OK"} default button "OK" with title "Argos" with icon iconFile
	end if
end run
"#;

/// Where an installed Argos keeps argosd, its log and its LaunchAgent: the same as
/// `make install-daemon`, so a package installed over make finds make's and leaves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub home: PathBuf,
    pub argosd: PathBuf,
    /// Written first and renamed over `argosd`: a running argosd keeps its own file.
    pub staged: PathBuf,
    pub log: PathBuf,
    pub plist: PathBuf,
}

pub const LABEL: &str = "com.melo.argosd";

impl Layout {
    pub fn of(user_home: &Path) -> Layout {
        let home = user_home.join(".argos");
        Layout {
            argosd: home.join("bin/argosd"),
            staged: home.join("bin/argosd.new"),
            log: home.join("argosd.log"),
            plist: user_home.join(format!("Library/LaunchAgents/{LABEL}.plist")),
            home,
        }
    }
}

/// The values the LaunchAgent is filled with.
#[derive(Clone, Copy, Debug)]
pub struct Fill<'a> {
    pub argosd: &'a Path,
    pub log: &'a Path,
    pub lang: &'a str,
    /// The window's program, as installed: argosd's `ARGOS_WINDOW`.
    pub window: &'a Path,
}

const LANG_LINE: &str = "<string>@LANG@</string>";

/// `make install-daemon`'s template (`launchd/com.melo.argosd.plist.in`), filled the way its
/// `sed` fills it, plus `ARGOS_WINDOW` beside `LANG`: the window's path is the one it was
/// installed at, `/Applications` or not; the phone's `REMOTE_*` stay empty, so the phone is off.
/// A value with a control character, or a template without the entries this fills, is refused.
pub fn launch_agent(template: &str, fill: &Fill) -> Result<String, String> {
    for needed in ["@ARGOSD@", "@LOG@", LANG_LINE] {
        if !template.contains(needed) {
            return Err(format!("O modelo do LaunchAgent não tem {needed}."));
        }
    }
    let text = |p: &Path| p.to_str().map(str::to_owned);
    let (Some(argosd), Some(log), Some(window)) =
        (text(fill.argosd), text(fill.log), text(fill.window))
    else {
        return Err("Um caminho do LaunchAgent não é texto.".into());
    };
    for value in [argosd.as_str(), log.as_str(), fill.lang, window.as_str()] {
        if value.chars().any(char::is_control) {
            return Err("Um valor do LaunchAgent tem caractere de controle.".into());
        }
    }
    let lang = format!(
        "<string>{}</string>\n        <key>ARGOS_WINDOW</key>\n        <string>{}</string>",
        escape(fill.lang),
        escape(&window)
    );
    Ok(template
        .replace(LANG_LINE, &lang)
        .replace("@ARGOSD@", &escape(&argosd))
        .replace("@LOG@", &escape(&log))
        .replace("@LANG@", &escape(fill.lang))
        // His phone's passkey is his Mac's (make install-daemon's REMOTE_*): a package knows no
        // RP ID, and empty keeps the phone off (`remote::Config::of`).
        .replace("@REMOTE_RP_ID@", "")
        .replace("@REMOTE_ORIGIN@", ""))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The rail's install line, as a packaged window hears argosd: what its first launch said, then
/// the update line while another build runs. Each method that can change the line says the new
/// one (`Some(None)` takes it away), or `None` when it stays.
#[derive(Clone, Debug, Default)]
pub struct Heard {
    /// The window's own build, when its package carries an argosd.
    bundled: Option<String>,
    /// The build this connection's argosd sent; none yet, or an argosd from before the message.
    running: Option<String>,
    shown: Option<String>,
    /// The line shown is the update line (which a link down or the same build takes away), not
    /// what the first launch said.
    update_line: bool,
}

impl Heard {
    pub fn new(bundled: Option<String>, first: Option<String>) -> Heard {
        Heard {
            bundled,
            shown: first,
            ..Heard::default()
        }
    }

    pub fn shown(&self) -> Option<&str> {
        self.shown.as_deref()
    }

    /// Whether the app menu's [`UPGRADE_ITEM`] is on: while the update line is shown, so with a
    /// connected argosd of another build and its count of sessions.
    pub fn offers_update(&self) -> bool {
        self.update_line
    }

    /// A new connection: its argosd has said nothing yet.
    pub fn connected(&mut self) {
        self.running = None;
    }

    /// argosd's build message, which comes before the first list of a connection.
    pub fn build(&mut self, build: &str) {
        self.running = Some(build.to_string());
    }

    /// A list of sessions arrived; `open` is how many are open in it.
    pub fn sessions(&mut self, open: usize) -> Option<Option<String>> {
        match update(self.bundled.as_deref(), self.running.as_deref()) {
            Update::Newer => self.show(Some(newer(open)), true),
            Update::Same if self.update_line => self.show(None, false),
            Update::Same => None,
        }
    }

    /// The link is down: the update line goes (the rail says why), what the first launch said
    /// stays.
    pub fn disconnected(&mut self) -> Option<Option<String>> {
        if self.update_line {
            self.show(None, false)
        } else {
            None
        }
    }

    fn show(&mut self, line: Option<String>, update_line: bool) -> Option<Option<String>> {
        self.update_line = update_line && line.is_some();
        if line == self.shown {
            return None;
        }
        self.shown.clone_from(&line);
        Some(line)
    }
}

/// `argosd upgrade` from an Argos terminal: the `bootout` would end that terminal mid-swap, as
/// the guard of `make restart-daemon` says.
pub const FROM_AN_ARGOS_TERMINAL: &str = "Rode no Terminal do Mac: num terminal do Argos, o bootout fecha este terminal no meio da troca, e o argosd não volta.";
/// Its "reiniciar" did not come from his keys at a terminal (a pipe, a script).
pub const TYPED_BY_HIM: &str =
    "A atualização pede \"reiniciar\" digitado no Terminal; nada foi trocado.";
/// Run from `~/.argos/bin/argosd`, which has nothing newer to put in its own place.
pub const FROM_THE_PACKAGE: &str =
    "Rode o argosd de dentro do Argos novo: /Applications/Argos.app/Contents/MacOS/argosd upgrade";

/// Who asks for `argosd upgrade`.
#[derive(Clone, Copy, Debug)]
pub struct Asker {
    /// `ARGOS_SESSION` in its environment.
    pub argos_session: bool,
    /// `ARGOS_TERMINAL` in its environment.
    pub argos_terminal: bool,
    /// Its standard input is a terminal, where his "reiniciar" is typed.
    pub typed_at_a_terminal: bool,
    /// The program running is the installed `~/.argos/bin/argosd` itself.
    pub from_the_installed_binary: bool,
}

/// Why `argosd upgrade` refuses before it counts or closes anything, or None.
pub fn upgrade_refusal(asker: Asker) -> Option<&'static str> {
    if asker.argos_session || asker.argos_terminal {
        Some(FROM_AN_ARGOS_TERMINAL)
    } else if !asker.typed_at_a_terminal {
        Some(TYPED_BY_HIM)
    } else if asker.from_the_installed_binary {
        Some(FROM_THE_PACKAGE)
    } else {
        None
    }
}
