//! Where a link opens: a web address in the browser, a folder in the Finder, a `.md` the duck-os
//! may read and a link to its reader (`/wiki/open`) in the reading column, anything else in VS Code,
//! at its line. With no perfis table nothing goes to the duck-os, and a `.md` opens in the editor.
//! A path asked to be shown is selected in the Finder, whatever it is, and never opened.
//! The one target of an `open` command clicked in an answer opens only when it is a web address, a
//! folder or a document of a known kind; anything the system might run is selected in the Finder.

use serde::Deserialize;

use crate::reading::Reading;

pub const DUCKOS_URL: &str = "http://localhost:3200";

/// What the window found under the click (`src/lib/links.ts`).
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Link {
    Url {
        url: String,
    },
    Path {
        path: String,
        line: Option<u32>,
    },
    /// A path to show where it is, not to open (the "Finder" button of a file alone on its row).
    Reveal {
        path: String,
    },
    /// The one target of an `open` command in an answer (its "abrir" button): a web address or
    /// a path, as it was written. The command's text is never run.
    Open {
        target: String,
    },
    /// A picture's path to show in the reading column (the "ver" of a picture alone on its row).
    /// Whether the column may show it is `picture::shown`'s to say, with the session's folders.
    Picture {
        path: String,
    },
}

/// What the shell found on disk at a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnDisk {
    pub folder: bool,
    /// A file somebody may run: an execute bit is set.
    pub executable: bool,
    /// The path with every link in it followed: what `open` would really reach.
    pub real: String,
}

/// The files an `open` clicked in an answer opens in their app: documents to read, by their
/// extension, in lower case. Any other file is only shown in the Finder: a script, an installer, a
/// disk image, a shortcut to an address, a file with no extension or one nobody listed here. A
/// page (`html`) is in the list by his decision of 10/11: the reports agents write are pages, and
/// the browser holds a local page as it holds a web address, which a click already opens. Out of
/// the list on purpose, for what they may carry that runs when opened: a drawing (`svg`, scripts
/// in the browser), the old Office formats (`doc`, `xls`, `ppt`, macros) and `htm`, which he was
/// not asked about. The window says which before the click by the same list (`DOCUMENTS` in
/// `src/lib/shell.ts`, held equal by `core/tests/open_documents.rs`).
pub const DOCUMENTS: &[&str] = &[
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "heic", "tiff", "bmp", "txt", "md", "markdown",
    "csv", "tsv", "json", "log", "rtf", "docx", "xlsx", "pptx", "pages", "numbers", "key", "odt",
    "ods", "odp", "epub", "mp3", "m4a", "wav", "mp4", "mov", "m4v", "html",
];

/// Whether a file is a document `open` may hand to its app, by the extension of its last part.
fn is_document(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => {
            DOCUMENTS.contains(&extension.to_ascii_lowercase().as_str())
        }
        _ => false,
    }
}

/// Whether a target names its own scheme (`file:`, `vscode:`, `javascript:`), as an address does.
pub(crate) fn has_scheme(target: &str) -> bool {
    let Some((scheme, _)) = target.split_once(':') else {
        return false;
    };
    let mut bytes = scheme.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
        && bytes.all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
}

/// Where a link goes: the reading column, with the file it shows, or `open` with these arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Reader(String),
    Open(Vec<String>),
}

pub fn missing(path: &str) -> String {
    format!("O arquivo não existe: {path}")
}

pub fn not_web(url: &str) -> String {
    format!("Só endereços http e https abrem daqui: {url}")
}

/// A path as it is on disk: `~` from the home, a relative one from the session's folder, with `.`
/// and `..` folded and no trailing slash.
pub fn resolve(raw: &str, cwd: &str, home: &str) -> String {
    let joined = if raw == "~" {
        home.to_string()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else if raw.starts_with('/') {
        raw.to_string()
    } else {
        format!("{cwd}/{raw}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    format!("/{}", parts.join("/"))
}

/// Percent-encoding for a path inside a URL; `/` stays.
fn encode(path: &str) -> String {
    let mut out = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~/".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The inverse of `encode`, as a query string is read: `+` is a space, and a `%` with no two hex
/// digits after it stays.
pub(crate) fn decode(text: &str) -> String {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let pair = (bytes[i] == b'%')
            .then(|| Some(hex(*bytes.get(i + 1)?)? << 4 | hex(*bytes.get(i + 2)?)?))
            .flatten();
        match (pair, bytes[i]) {
            (Some(byte), _) => {
                out.push(byte);
                i += 3;
            }
            (None, b'+') => {
                out.push(b' ');
                i += 1;
            }
            (None, byte) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file a link to the duck-os's reader points at, as written in it.
pub(crate) fn reader_path(url: &str) -> Option<String> {
    let query = url.strip_prefix(DUCKOS_URL)?.strip_prefix("/wiki/open?")?;
    let query = query.split('#').next()?;
    let raw = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("path="))?;
    (!raw.is_empty()).then(|| decode(raw))
}

/// A page of the duck-os at the address the column frames it by: the app's own convention, the
/// page of `/<route>` embedded at `/embed/<route>` (`embed-host.ts` in the duck-os). Any page of
/// it, today's and the ones to come, so a link to it never leaves the window; one with no
/// embedded page says so in the column. The API (`/api/…`) is data, not a page, and stays out.
fn duckos_page(url: &str) -> Option<String> {
    let rest = url.strip_prefix(DUCKOS_URL)?;
    if !(rest.is_empty() || rest.starts_with(['/', '?', '#'])) {
        return None;
    }
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    // The API answers data, not a page (review of #122): it stays in the browser.
    if rest.split(['/', '?', '#']).next() == Some("api") {
        return None;
    }
    if rest == "embed" || rest.starts_with("embed/") || rest.starts_with("embed?") {
        return Some(format!("{DUCKOS_URL}/{rest}"));
    }
    let tail = if rest.is_empty() || rest.starts_with(['?', '#']) {
        rest.to_string()
    } else {
        format!("/{rest}")
    };
    Some(format!("{DUCKOS_URL}/embed{tail}"))
}

const EDITOR: &str = "vscode://file";

fn editor(path: &str, line: Option<u32>) -> Target {
    let at = line.map(|l| format!(":{l}")).unwrap_or_default();
    Target::Open(vec![format!("{EDITOR}{}{at}", encode(path))])
}

/// What to `open` when these arguments failed: when they were the editor's (a Mac with no VS Code
/// has no app for `vscode://`), the file as text in the default text editor (`open -t`). Never its
/// default app: for a `.command`, an `.app` or a `.terminal` that runs it, and the path may come
/// from any terminal's output. Only an absolute path, so nothing reaches `open` as an option.
/// Nothing else has a second way.
pub fn fallback(args: &[String]) -> Option<Vec<String>> {
    let [only] = args else {
        return None;
    };
    let rest = only.strip_prefix(EDITOR)?;
    let path = match rest.rsplit_once(':') {
        Some((path, line)) if !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit()) => path,
        _ => rest,
    };
    let path = decode(path);
    path.starts_with('/').then(|| vec!["-t".to_string(), path])
}

/// What runs on Linux for the arguments `target` and `fallback` decide in the Mac's `open` terms:
/// the ways to try, in order, each a program
/// and its arguments, the first that ends well being the one. The same safety rule as the Mac's:
/// - an address or an absolute path `open` would hand to its app goes to `xdg-open` (a web address,
///   the editor's, a folder, a document of a known kind: `target` already sent everything else to
///   `-R`);
/// - `-R` (show, never open) asks the file manager to select it (`org.freedesktop.FileManager1`,
///   `ShowItems`, which Nautilus, Dolphin, Nemo and Thunar serve), and with no file manager on the
///   bus opens the folder it is in: `xdg-open` only ever gets a folder there, never the file;
/// - `-t` (the Mac's text editor, when VS Code is missing) is shown the same way: Linux has no
///   "open as text" that never runs, and `xdg-open` on the file could run an AppImage or a script;
/// - anything else runs nothing.
///
/// The file's address is percent-encoded with `/` kept, so no comma splits `dbus-send`'s array.
pub fn on_linux(args: &[String]) -> Vec<Vec<String>> {
    let owned = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let opens = |one: &str| {
        one.starts_with('/')
            || ["http://", "https://", "vscode://file/"]
                .iter()
                .any(|scheme| one.starts_with(scheme))
    };
    match args {
        [one] if opens(one) => vec![owned(&["xdg-open", one])],
        [flag, path] if (flag == "-R" || flag == "-t") && path.starts_with('/') => {
            let parent = match path.rsplit_once('/') {
                Some(("", _)) | None => "/",
                Some((parent, _)) => parent,
            };
            vec![
                owned(&[
                    "dbus-send",
                    "--session",
                    "--print-reply",
                    "--reply-timeout=10000",
                    "--type=method_call",
                    "--dest=org.freedesktop.FileManager1",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                    &format!("array:string:file://{}", encode(path)),
                    "string:",
                ]),
                owned(&["xdg-open", parent]),
            ]
        }
        _ => Vec::new(),
    }
}

/// A file for the reading column, unless the session's reading stays in the terminal. The column's
/// page says what it cannot show, and offers the editor.
fn document(path: String, line: Option<u32>, reading: Reading) -> Target {
    if reading == Reading::Duckos {
        Target::Reader(path)
    } else {
        editor(&path, line)
    }
}

/// A folder whose last part has an extension, the way macOS marks a bundle.
fn is_bundle(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .and_then(|last| last.rfind('.'))
        .is_some_and(|dot| dot > 0)
}

/// Where a link goes, or the phrase that says why nothing opens. `look` says what is on disk at a
/// resolved path, or `None` for nothing. A link to the
/// reader does not ask: the column's page says what it cannot show.
pub fn target(
    link: &Link,
    cwd: &str,
    home: &str,
    reading: Reading,
    look: impl Fn(&str) -> Option<OnDisk>,
) -> Result<Target, String> {
    match link {
        Link::Url { url } => {
            if let Some(raw) = reader_path(url) {
                // Folded first: the reader gets the path as it is on disk.
                Ok(document(resolve(&raw, cwd, home), None, reading))
            } else if let Some(page) = duckos_page(url).filter(|_| reading == Reading::Duckos) {
                Ok(Target::Reader(page))
            } else if ["http://", "https://", "vscode://file/"]
                .iter()
                .any(|scheme| url.starts_with(scheme))
            {
                Ok(Target::Open(vec![url.clone()]))
            } else {
                Err(not_web(url))
            }
        }
        Link::Path { path: raw, line } => {
            let path = resolve(raw, cwd, home);
            match look(&path) {
                None => Err(missing(raw)),
                // A folder with an extension may be a bundle (`.app`, `.workflow`, `.prefPane`),
                // which `open` would launch: the Finder only shows it.
                Some(disk) if disk.folder && is_bundle(&path) => {
                    Ok(Target::Open(vec!["-R".into(), path]))
                }
                Some(disk) if disk.folder => Ok(Target::Open(vec![path])),
                Some(_) if path.ends_with(".md") => Ok(document(path, *line, reading)),
                Some(_) => Ok(editor(&path, *line)),
            }
        }
        Link::Reveal { path: raw } => {
            // `open -R` selects it in the Finder and launches nothing, a bundle or a script too.
            // The path is folded to an absolute one first, so it never reads as an option.
            let path = resolve(raw, cwd, home);
            match look(&path) {
                None => Err(missing(raw)),
                Some(_) => Ok(Target::Open(vec!["-R".into(), path])),
            }
        }
        Link::Open { target: raw } => {
            let raw = raw.trim();
            // A web address goes where a click on it goes: the browser, or the column for a link
            // to the reader. No other scheme opens: `file:`, an app's own, a script's.
            if raw.starts_with("http://") || raw.starts_with("https://") {
                return target(&Link::Url { url: raw.into() }, cwd, home, reading, look);
            }
            if has_scheme(raw) {
                return Err(not_web(raw));
            }
            let disk = look(&resolve(raw, cwd, home)).ok_or_else(|| missing(raw))?;
            // Decided by the file a link leads to, and `open` gets that path: absolute, so it
            // never reads as an option.
            let real = disk.real;
            let shown = |real: String| Target::Open(vec!["-R".into(), real]);
            if disk.folder {
                return Ok(if is_bundle(&real) {
                    shown(real)
                } else {
                    Target::Open(vec![real])
                });
            }
            if disk.executable || !is_document(&real) {
                return Ok(shown(real));
            }
            if real.ends_with(".md") {
                return Ok(match document(real.clone(), None, reading) {
                    reader @ Target::Reader(_) => reader,
                    // With no table the column takes nothing: the file opens in its app.
                    Target::Open(_) => Target::Open(vec![real]),
                });
            }
            Ok(Target::Open(vec![real]))
        }
        // The column shows a picture only inside the session's folders, which `picture::shown`
        // knows and this does not: asked here, there is none.
        Link::Picture { .. } => Err(crate::picture::OUTSIDE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_editor_the_file_opens_as_text() {
        // Mutation: no fallback -> on a Mac with no VS Code a Cmd+click on a .md does nothing.
        let Target::Open(args) = editor("/h/notas/meu plano.md", Some(12)) else {
            panic!("the editor is an open");
        };
        assert_eq!(
            fallback(&args),
            Some(vec!["-t".to_string(), "/h/notas/meu plano.md".to_string()])
        );
        let Target::Open(args) = editor("/h/a:b.md", None) else {
            panic!("the editor is an open");
        };
        assert_eq!(
            fallback(&args),
            Some(vec!["-t".to_string(), "/h/a:b.md".to_string()])
        );
        // Only the editor has a second way: a reveal or a web address that fails is said as it is.
        assert_eq!(fallback(&["-R".into(), "/h/x.app".into()]), None);
        assert_eq!(fallback(&["https://exemplo.com/a.md".into()]), None);
    }

    #[test]
    fn the_fallback_never_runs_a_file_and_never_reads_as_an_option() {
        // Mutation: the default app -> a path to a .command printed in a terminal runs it in
        // Terminal on a Cmd+click, where the editor only showed its text.
        let Target::Open(args) = editor("/h/baixados/instalar.command", None) else {
            panic!("the editor is an open");
        };
        assert_eq!(fallback(&args).unwrap()[0], "-t");
        // Mutation: no leading slash asked -> a crafted address reaches open as `-a <app>`.
        assert_eq!(fallback(&["vscode://file-a%20Terminal".into()]), None);
        assert_eq!(fallback(&["vscode://file".into()]), None);
    }

    const HOME: &str = "/Users/vm";
    const CWD: &str = "/Users/vm/workspace/apps/argos";

    fn path(p: &str, line: Option<u32>) -> Link {
        Link::Path {
            path: p.into(),
            line,
        }
    }

    /// A plain file at the path asked, with no link in it.
    fn file(p: &str) -> Option<OnDisk> {
        Some(OnDisk {
            folder: false,
            executable: false,
            real: p.into(),
        })
    }

    /// A folder at the path asked.
    fn folder(p: &str) -> Option<OnDisk> {
        Some(OnDisk {
            folder: true,
            executable: false,
            real: p.into(),
        })
    }

    /// The arguments of `open`, for a link that leaves the window.
    fn open_args(
        link: &Link,
        cwd: &str,
        home: &str,
        reading: Reading,
        look: impl Fn(&str) -> Option<OnDisk>,
    ) -> Result<Vec<String>, String> {
        match target(link, cwd, home, reading, look)? {
            Target::Open(args) => Ok(args),
            Target::Reader(path) => panic!("the column took {path}"),
        }
    }

    fn url(url: &str) -> Link {
        Link::Url { url: url.into() }
    }

    #[test]
    fn a_web_address_opens_as_is_and_nothing_else_does() {
        let url = Link::Url {
            url: "https://code.claude.com/docs".into(),
        };
        assert_eq!(
            open_args(&url, CWD, HOME, Reading::Duckos, file),
            Ok(vec!["https://code.claude.com/docs".into()])
        );
        let other = Link::Url {
            url: "file:///etc/passwd".into(),
        };
        assert_eq!(
            open_args(&other, CWD, HOME, Reading::Duckos, file),
            Err(not_web("file:///etc/passwd"))
        );
    }

    #[test]
    fn a_relative_path_is_from_the_session_folder_and_the_home_is_expanded() {
        assert_eq!(
            resolve("src/lib/links.ts", CWD, HOME),
            "/Users/vm/workspace/apps/argos/src/lib/links.ts"
        );
        assert_eq!(
            resolve("../duck-os/./README.md", CWD, HOME),
            "/Users/vm/workspace/apps/duck-os/README.md"
        );
        assert_eq!(
            resolve("~/workspace/cerebro/", CWD, HOME),
            "/Users/vm/workspace/cerebro"
        );
        assert_eq!(resolve("/tmp/x", CWD, HOME), "/tmp/x");
    }

    #[test]
    fn a_folder_opens_in_the_finder() {
        assert_eq!(
            open_args(
                &path("~/workspace/apps/", None),
                CWD,
                HOME,
                Reading::Duckos,
                folder
            ),
            Ok(vec!["/Users/vm/workspace/apps".into()])
        );
    }

    #[test]
    fn a_bundle_is_shown_in_the_finder_never_opened() {
        // An `.app` is a folder, and `open` on it launches the program.
        let app = path("/Applications/Calculator.app", None);
        assert_eq!(
            open_args(&app, CWD, HOME, Reading::Duckos, folder),
            Ok(vec!["-R".into(), "/Applications/Calculator.app".into()])
        );
        let workflow = path("~/Library/Services/x.workflow/", None);
        assert_eq!(
            open_args(&workflow, CWD, HOME, Reading::Duckos, folder),
            Ok(vec![
                "-R".into(),
                "/Users/vm/Library/Services/x.workflow".into()
            ])
        );
    }

    fn shown(p: &str) -> Link {
        Link::Reveal { path: p.into() }
    }

    #[test]
    fn a_path_asked_to_be_shown_is_selected_in_the_finder_never_opened() {
        // Mutation: where a click on it would go -> a .command asked to be shown opens, and a
        // folder opens instead of showing where it is.
        for (raw, on_disk) in [
            (
                "~/entrega/relatorio-final.pdf",
                "/Users/vm/entrega/relatorio-final.pdf",
            ),
            (
                "docs/guia.md",
                "/Users/vm/workspace/apps/argos/docs/guia.md",
            ),
            ("/tmp/instalar.command", "/tmp/instalar.command"),
            (
                "/Applications/Calculator.app",
                "/Applications/Calculator.app",
            ),
        ] {
            for reading in [Reading::Duckos, Reading::Unknown] {
                assert_eq!(
                    open_args(&shown(raw), CWD, HOME, reading, file),
                    Ok(vec!["-R".into(), on_disk.into()]),
                    "{raw}"
                );
            }
        }
        assert_eq!(
            open_args(&shown("~/entrega/"), CWD, HOME, Reading::Duckos, folder),
            Ok(vec!["-R".into(), "/Users/vm/entrega".into()])
        );
    }

    #[test]
    fn a_path_to_show_never_reads_as_an_option_of_open() {
        // Mutation: the path as written -> `-a Terminal` reaches open as an option.
        let args = open_args(&shown("-a Terminal"), CWD, HOME, Reading::Duckos, file).unwrap();
        assert_eq!(
            args,
            vec![
                "-R".to_string(),
                "/Users/vm/workspace/apps/argos/-a Terminal".to_string()
            ]
        );
    }

    #[test]
    fn a_path_to_show_with_nothing_on_disk_says_so_as_written() {
        let nothing = |_: &str| None;
        assert_eq!(
            open_args(
                &shown("~/entrega/nada.pdf"),
                CWD,
                HOME,
                Reading::Duckos,
                nothing
            ),
            Err(missing("~/entrega/nada.pdf"))
        );
    }

    #[test]
    fn the_window_says_a_path_to_show_by_its_kind() {
        let link: Link =
            serde_json::from_str(r#"{"kind":"reveal","path":"~/entrega/x.pdf"}"#).unwrap();
        assert_eq!(link, shown("~/entrega/x.pdf"));
    }

    fn opened(t: &str) -> Link {
        Link::Open { target: t.into() }
    }

    #[test]
    fn open_of_a_web_address_goes_where_a_click_on_it_goes_and_no_other_scheme_opens() {
        assert_eq!(
            open_args(
                &opened("https://exemplo.com/entrar?a=1&b=2"),
                CWD,
                HOME,
                Reading::Duckos,
                file
            ),
            Ok(vec!["https://exemplo.com/entrar?a=1&b=2".into()])
        );
        // A link to the duck-os's reader is the column's, as on a click.
        assert_eq!(
            target(
                &opened("http://localhost:3200/wiki/open?path=/Users/vm/workspace/plano.md"),
                CWD,
                HOME,
                Reading::Duckos,
                file
            ),
            Ok(Target::Reader("/Users/vm/workspace/plano.md".into()))
        );
        // Mutation: any address -> an answer's `open` reaches an app's own scheme, or a script.
        for other in [
            "file:///Users/vm/baixados/instalar.command",
            "vscode://file/Users/vm/x.md",
            "x-apple.systempreferences:com.apple.preference.security",
            "javascript:alert(1)",
            "ssh://forja",
        ] {
            assert_eq!(
                open_args(&opened(other), CWD, HOME, Reading::Duckos, file),
                Err(not_web(other)),
                "{other}"
            );
        }
    }

    #[test]
    fn open_of_a_document_opens_it_in_its_app() {
        for (raw, on_disk) in [
            (
                "~/entrega/relatorio-final.pdf",
                "/Users/vm/entrega/relatorio-final.pdf",
            ),
            (
                "docs/captura.PNG",
                "/Users/vm/workspace/apps/argos/docs/captura.PNG",
            ),
            ("/tmp/leitura/notas.txt", "/tmp/leitura/notas.txt"),
            ("/tmp/dados.csv", "/tmp/dados.csv"),
            ("/tmp/proposta final.docx", "/tmp/proposta final.docx"),
            // A page an agent wrote as a report opens in the browser (his decision of 10/11).
            ("/tmp/leitura/pagina.html", "/tmp/leitura/pagina.html"),
            ("/tmp/leitura/Relatorio.HTML", "/tmp/leitura/Relatorio.HTML"),
        ] {
            assert_eq!(
                open_args(&opened(raw), CWD, HOME, Reading::Unknown, file),
                Ok(vec![on_disk.into()]),
                "{raw}"
            );
        }
    }

    #[test]
    fn open_of_a_markdown_file_is_the_columns_as_on_a_click() {
        assert_eq!(
            target(
                &opened("~/notas/plano.md"),
                CWD,
                HOME,
                Reading::Duckos,
                file
            ),
            Ok(Target::Reader("/Users/vm/notas/plano.md".into()))
        );
        // With no table nothing goes to the duck-os: it opens in its app.
        assert_eq!(
            open_args(
                &opened("~/notas/plano.md"),
                CWD,
                HOME,
                Reading::Unknown,
                file
            ),
            Ok(vec!["/Users/vm/notas/plano.md".into()])
        );
    }

    #[test]
    fn open_of_what_the_system_would_run_or_does_not_know_only_shows_it() {
        // Mutation: the default app for every file -> a click on an answer's `open` runs a
        // `.command` in Terminal, mounts an image or starts an installer.
        for raw in [
            "/tmp/instalar.command",
            "/tmp/instalar.sh",
            "/tmp/roda.py",
            "/tmp/pacote.pkg",
            "/tmp/imagem.dmg",
            "/tmp/atalho.webloc",
            "/tmp/perfil.mobileconfig",
            "/tmp/arquivo.zip",
            // What may carry something that runs when opened, and he did not ask for: a macro,
            // a drawing's scripts, a page by the extension nobody writes.
            "/tmp/leitura/pagina.htm",
            "/tmp/desenho.svg",
            "/tmp/carta.doc",
            "/tmp/planilha.xls",
            "/tmp/slides.ppt",
            "/tmp/sem-extensao",
            "/tmp/.oculto",
            "/tmp/coisa.desconhecida",
        ] {
            assert_eq!(
                open_args(&opened(raw), CWD, HOME, Reading::Duckos, file),
                Ok(vec!["-R".into(), raw.into()]),
                "{raw}"
            );
        }
        // A document anyone may run is shown too.
        let runnable = |p: &str| {
            Some(OnDisk {
                folder: false,
                executable: true,
                real: p.into(),
            })
        };
        assert_eq!(
            open_args(
                &opened("/tmp/relatorio.pdf"),
                CWD,
                HOME,
                Reading::Duckos,
                runnable
            ),
            Ok(vec!["-R".into(), "/tmp/relatorio.pdf".into()])
        );
    }

    #[test]
    fn open_decides_by_the_file_a_link_leads_to() {
        // Mutation: decided by the name asked -> a link named relatorio.pdf to a .command runs it.
        let linked = |_: &str| {
            Some(OnDisk {
                folder: false,
                executable: false,
                real: "/Users/vm/baixados/instalar.command".into(),
            })
        };
        assert_eq!(
            open_args(
                &opened("~/entrega/relatorio.pdf"),
                CWD,
                HOME,
                Reading::Duckos,
                linked
            ),
            Ok(vec![
                "-R".into(),
                "/Users/vm/baixados/instalar.command".into()
            ])
        );
    }

    #[test]
    fn open_of_a_folder_opens_it_in_the_finder_and_a_bundle_is_only_shown() {
        assert_eq!(
            open_args(&opened("~/entrega/"), CWD, HOME, Reading::Duckos, folder),
            Ok(vec!["/Users/vm/entrega".into()])
        );
        assert_eq!(
            open_args(
                &opened("/Applications/Calculator.app"),
                CWD,
                HOME,
                Reading::Duckos,
                folder
            ),
            Ok(vec!["-R".into(), "/Applications/Calculator.app".into()])
        );
    }

    #[test]
    fn open_of_nothing_on_disk_says_so_and_a_target_never_reads_as_an_option() {
        let nothing = |_: &str| None;
        assert_eq!(
            open_args(
                &opened("~/entrega/nada.pdf"),
                CWD,
                HOME,
                Reading::Duckos,
                nothing
            ),
            Err(missing("~/entrega/nada.pdf"))
        );
        // Mutation: the target as written -> `-a Terminal.pdf` reaches open as an option.
        assert_eq!(
            open_args(&opened("-a Terminal.pdf"), CWD, HOME, Reading::Duckos, file),
            Ok(vec![
                "/Users/vm/workspace/apps/argos/-a Terminal.pdf".into()
            ])
        );
    }

    #[test]
    fn the_window_says_an_open_by_its_kind() {
        let link: Link =
            serde_json::from_str(r#"{"kind":"open","target":"~/entrega/x.pdf"}"#).unwrap();
        assert_eq!(link, opened("~/entrega/x.pdf"));
    }

    #[test]
    fn a_markdown_file_opens_in_the_reading_column() {
        assert_eq!(
            target(&path("AGENTS.md", None), CWD, HOME, Reading::Duckos, file),
            Ok(Target::Reader(
                "/Users/vm/workspace/apps/argos/AGENTS.md".into()
            ))
        );
    }

    #[test]
    fn a_reader_link_opens_in_the_reading_column_with_its_path_decoded() {
        let link =
            "http://localhost:3200/wiki/open?path=/Users/vm/workspace/docs/meu%20plano%C3%A1.md";
        assert_eq!(
            target(&url(link), CWD, HOME, Reading::Duckos, file),
            Ok(Target::Reader(
                "/Users/vm/workspace/docs/meu planoá.md".into()
            ))
        );
        let with_more = "http://localhost:3200/wiki/open?from=x&path=%2FUsers%2Fvm%2Fa.md#fatia";
        assert_eq!(
            target(&url(with_more), CWD, HOME, Reading::Duckos, file),
            Ok(Target::Reader("/Users/vm/a.md".into()))
        );
    }

    #[test]
    fn a_reader_link_never_asks_the_disk_the_page_says_what_it_cannot_show() {
        let nothing = |_: &str| None;
        let link = "http://localhost:3200/wiki/open?path=/Users/vm/workspace/nada.md";
        assert_eq!(
            target(&url(link), CWD, HOME, Reading::Duckos, nothing),
            Ok(Target::Reader("/Users/vm/workspace/nada.md".into()))
        );
    }

    #[test]
    fn a_reader_link_anywhere_goes_to_the_column() {
        // Spec perfis §11: no folder keeps its files off the duck-os; the column's page says what it
        // cannot show, and offers the editor (`/wiki/open`, "Abrir no VS Code").
        for file_path in [
            "/Users/vm/estudio/plano.md",
            "/Users/vm/workspace/diario/notas.md",
        ] {
            let link = format!("http://localhost:3200/wiki/open?path={file_path}");
            assert_eq!(
                target(&url(&link), CWD, HOME, Reading::Duckos, file),
                Ok(Target::Reader(file_path.into()))
            );
        }
    }

    #[test]
    fn a_reader_link_is_folded_before_it_goes() {
        let link = "http://localhost:3200/wiki/open?path=/Users/vm/workspace/../estudio/plano.md";
        assert_eq!(
            target(&url(link), CWD, HOME, Reading::Duckos, file),
            Ok(Target::Reader("/Users/vm/estudio/plano.md".into()))
        );
    }

    #[test]
    fn an_editor_link_from_a_page_in_the_column_opens_in_the_editor() {
        // No frame can open one; `vscode://` with anything but a file stays refused.
        let link = "vscode://file/Users/vm/workspace/cerebro/plano.md";
        assert_eq!(
            target(&url(link), CWD, HOME, Reading::Duckos, file),
            Ok(Target::Open(vec![link.into()]))
        );
        let other = "vscode://settings/x";
        assert_eq!(
            target(&url(other), CWD, HOME, Reading::Duckos, file),
            Err(not_web(other))
        );
    }

    #[test]
    fn a_duck_os_page_opens_in_a_column_tab_at_its_embedded_address() {
        for (link, page) in [
            (
                "http://localhost:3200/today",
                "http://localhost:3200/embed/today",
            ),
            (
                "http://localhost:3200/panorama?x=1#fim",
                "http://localhost:3200/embed/panorama?x=1#fim",
            ),
            (
                "http://localhost:3200/wiki/cerebro/index",
                "http://localhost:3200/embed/wiki/cerebro/index",
            ),
            (
                "http://localhost:3200/embed/board",
                "http://localhost:3200/embed/board",
            ),
            ("http://localhost:3200/", "http://localhost:3200/embed"),
            ("http://localhost:3200", "http://localhost:3200/embed"),
            // a link to the reader with no file is a page like any other: it says what it lacks
            (
                "http://localhost:3200/wiki/open",
                "http://localhost:3200/embed/wiki/open",
            ),
            (
                "http://localhost:3200/wiki/open?other=/a.md",
                "http://localhost:3200/embed/wiki/open?other=/a.md",
            ),
        ] {
            assert_eq!(
                target(&url(link), CWD, HOME, Reading::Duckos, file),
                Ok(Target::Reader(page.into())),
                "{link}"
            );
        }
    }

    #[test]
    fn every_other_address_stays_in_the_browser() {
        for link in [
            "https://exemplo.com/wiki/open?path=/a.md",
            "http://localhost:32001/today",
            "http://localhost:3200.exemplo.com/today",
            "https://localhost:3200/today",
            // the duck-os's API answers data, not a page: the browser shows it
            "http://localhost:3200/api/terminal/sessions",
            "http://localhost:3200/api",
            "http://localhost:3200/api#parte",
        ] {
            assert_eq!(
                target(&url(link), CWD, HOME, Reading::Duckos, file),
                Ok(Target::Open(vec![link.into()])),
                "{link}"
            );
        }
        // with the reading in the terminal (no table), a duck-os page goes to the browser too
        let today = "http://localhost:3200/today";
        assert_eq!(
            target(&url(today), CWD, HOME, Reading::Unknown, file),
            Ok(Target::Open(vec![today.into()]))
        );
    }

    #[test]
    fn a_markdown_file_anywhere_goes_to_the_column() {
        assert_eq!(
            target(
                &path("/Users/vm/estudio/plano.md", None),
                CWD,
                HOME,
                Reading::Duckos,
                file
            ),
            Ok(Target::Reader("/Users/vm/estudio/plano.md".into()))
        );
    }

    #[test]
    fn with_no_table_a_markdown_file_opens_in_the_editor() {
        // No perfis table: nothing goes to the duck-os, as the mod sends nothing (spec perfis §4).
        assert_eq!(
            open_args(
                &path("AGENTS.md", Some(3)),
                CWD,
                HOME,
                Reading::Unknown,
                file
            ),
            Ok(vec![
                "vscode://file/Users/vm/workspace/apps/argos/AGENTS.md:3".into()
            ])
        );
        let link = "http://localhost:3200/wiki/open?path=/Users/vm/workspace/a.md";
        assert_eq!(
            open_args(&url(link), CWD, HOME, Reading::Unknown, file),
            Ok(vec!["vscode://file/Users/vm/workspace/a.md".into()])
        );
    }

    #[test]
    fn any_other_file_opens_in_the_editor_at_its_line_with_the_path_encoded() {
        assert_eq!(
            open_args(
                &path("daemon/src/cli.rs", Some(42)),
                CWD,
                HOME,
                Reading::Duckos,
                file
            ),
            Ok(vec![
                "vscode://file/Users/vm/workspace/apps/argos/daemon/src/cli.rs:42".into()
            ])
        );
        assert_eq!(
            open_args(
                &path("/tmp/meu arquivo.txt", None),
                CWD,
                HOME,
                Reading::Duckos,
                file
            ),
            Ok(vec!["vscode://file/tmp/meu%20arquivo.txt".into()])
        );
    }

    #[test]
    fn a_path_with_nothing_on_disk_says_so_as_written() {
        let nothing = |_: &str| None;
        assert_eq!(
            open_args(
                &path("src/nada.ts", None),
                CWD,
                HOME,
                Reading::Duckos,
                nothing
            ),
            Err(missing("src/nada.ts"))
        );
    }

    fn argv(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn revealed(uri: &str, parent: &str) -> Vec<Vec<String>> {
        vec![
            argv(&[
                "dbus-send",
                "--session",
                "--print-reply",
                "--reply-timeout=10000",
                "--type=method_call",
                "--dest=org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ]),
            argv(&["xdg-open", parent]),
        ]
    }

    #[test]
    fn on_linux_an_address_and_a_path_go_to_xdg_open() {
        for one in [
            "https://example.com/a?b=c",
            "http://localhost:5185",
            "vscode://file/h/a.rs:3",
            "/home/u/entrega",
            "/home/u/relatorio.pdf",
        ] {
            assert_eq!(on_linux(&argv(&[one])), vec![argv(&["xdg-open", one])]);
        }
    }

    #[test]
    fn on_linux_a_reveal_asks_the_file_manager_then_opens_the_folder() {
        // Mutation: xdg-open on the file itself -> a script or an AppImage would run.
        assert_eq!(
            on_linux(&argv(&["-R", "/home/u/a b,c.sh"])),
            revealed("file:///home/u/a%20b%2Cc.sh", "/home/u")
        );
        assert_eq!(
            on_linux(&argv(&["-R", "/x.AppImage"])),
            revealed("file:///x.AppImage", "/")
        );
    }

    #[test]
    fn on_linux_as_text_is_only_revealed() {
        // Linux has no `open -t`: a file the editor could not take is shown, never handed to its app.
        assert_eq!(
            on_linux(&argv(&["-t", "/home/u/notas/plano.md"])),
            revealed("file:///home/u/notas/plano.md", "/home/u/notas")
        );
    }

    #[test]
    fn on_linux_anything_else_runs_nothing() {
        for odd in [
            vec![],
            argv(&["notas.md"]),
            argv(&["--help"]),
            argv(&["file:///etc/passwd"]),
            argv(&["javascript:alert(1)"]),
            argv(&["-R"]),
            argv(&["-R", "relativo.sh"]),
            argv(&["-t", "-x"]),
            argv(&["-x", "/a"]),
            argv(&["/a", "/b"]),
        ] {
            assert_eq!(on_linux(&odd), Vec::<Vec<String>>::new(), "{odd:?}");
        }
    }
}
