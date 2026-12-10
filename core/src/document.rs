//! A note an answer names, read and drawn by the window in a tab of the reading column, with no
//! frame and nothing asked of the duck-os (step 5 of the accelerated order of the plugin slice).
//! Only a `.md`, only a plain file, only inside the session's folders (its own and the ones it was
//! given beyond it), the roots of the session's profile in the table (where the brain and the
//! plans live) and Claude Code's temporary folder, by the file a link leads to, never under the
//! root of another profile that lies inside them, and up to `DOCUMENT_MAX`. Anything else goes where it went before (`link::target`): the duck-os page in
//! the column, or the editor, until the native tab replaces it. The rules live here; the shell
//! reads the disk and hands the text to the page.

use crate::link::{Link, OnDisk, has_scheme, reader_path, resolve};
use crate::picture::{temp_folder, within};
use crate::profile::ProfileTable;

/// The most bytes of a note the shell hands to the page: the duck-os's own cap for a page.
pub const DOCUMENT_MAX: u64 = 2 * 1024 * 1024;

/// The note is in no folder of the session, of its profile, nor in Claude Code's temporary one.
pub const OUTSIDE: &str = "O documento está fora das pastas desta sessão.";

/// The file has more than `DOCUMENT_MAX` bytes.
pub const TOO_BIG: &str = "O documento passa de 2 MB.";

/// A file whose bytes are not text: not UTF-8, or with a NUL in it.
pub fn not_text(path: &str) -> String {
    format!("O arquivo não é texto: {path}")
}

/// A file the column does not show as a note: not a `.md`, or not a plain file.
pub fn not_document(path: &str) -> String {
    format!("A coluna não mostra este arquivo como documento: {path}")
}

/// Whether a path names a note, by the extension of its last part, in lower case, with a name
/// before the dot.
pub fn is_markdown(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    name.rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && extension.eq_ignore_ascii_case("md"))
}

/// The folders a session's notes may be in, as they were asked: its own, the ones it was given
/// beyond it, the roots of its profile and Claude Code's temporary one. Only whole paths, and never
/// the disk's root.
pub fn folders(cwd: &str, extra: &[String], profile_roots: &[String], uid: u32) -> Vec<String> {
    let temp = temp_folder(uid);
    std::iter::once(cwd)
        .chain(extra.iter().map(String::as_str))
        .chain(profile_roots.iter().map(String::as_str))
        .chain(std::iter::once(temp.as_str()))
        .filter(|folder| folder.starts_with('/') && !folder.trim_end_matches('/').is_empty())
        .map(str::to_string)
        .collect()
}

/// Where a session's notes may be, by real paths: the folders (`folders`) and the roots of other
/// profiles fenced inside them (`ProfileTable::fenced_from`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reach {
    pub roots: Vec<String>,
    pub fenced: Vec<String>,
}

/// The reach of a session, from its folder, its extra folders and the profile table, every path
/// by the real one `real` gives (a folder that does not resolve is none). The profile is the one
/// of the session's folder, or the one it was opened in (`chosen`) where several share the
/// folder's root; with no table, there are no profile roots and nothing to fence.
pub fn reach(
    cwd: &str,
    chosen: Option<&str>,
    extra: &[String],
    table: Option<&ProfileTable>,
    uid: u32,
    real: impl Fn(&str) -> Option<String>,
) -> Reach {
    // The profile of the session's real folder, by the table read by real paths; a folder gone
    // since is asked of the table as written, by the path as written, as the launcher did when the
    // session was born. Never the raw path against the resolved table: a link in a root would
    // make a client's session the default's and widen its reach.
    let profile = table.map(|t| match real(cwd) {
        Some(here) => t.resolved(&real).of_chosen(&here, chosen).to_string(),
        None => t.of_chosen(cwd, chosen).to_string(),
    });
    let table = table.map(|t| t.resolved(&real));
    let profile_roots = match (&table, &profile) {
        (Some(t), Some(id)) => t.roots_of(id),
        _ => Vec::new(),
    };
    let mut roots: Vec<String> = Vec::new();
    for folder in folders(cwd, extra, &profile_roots, uid) {
        // A folder that leads to the disk's root is no folder of notes, nor one already there.
        let resolved = real(&folder).filter(|f| !f.trim_end_matches('/').is_empty());
        if let Some(folder) = resolved.filter(|f| !roots.contains(f)) {
            roots.push(folder);
        }
    }
    let fenced = match (&table, &profile) {
        (Some(t), Some(id)) => t.fenced_from(id, &roots),
        _ => Vec::new(),
    };
    Reach { roots, fenced }
}

/// The note a link opens natively, by the file it leads to; none for anything the native tab does
/// not take, which goes on to `link::target` as before. A Cmd+click on a path, the `open` of an
/// answer and a link to the duck-os's reader (`/wiki/open?path=`) are read the same way; no other
/// page of the duck-os is the native tab's.
pub fn shown(
    link: &Link,
    cwd: &str,
    home: &str,
    roots: &[String],
    fenced: &[String],
    look: impl Fn(&str) -> Option<OnDisk>,
) -> Option<String> {
    let raw = match link {
        Link::Path { path, .. } => path.clone(),
        Link::Open { target } if !has_scheme(target) => target.clone(),
        Link::Url { url } => reader_path(url)?,
        Link::Open { .. } | Link::Reveal { .. } | Link::Picture { .. } => return None,
    };
    let disk = look(&resolve(&raw, cwd, home))?;
    (!disk.folder && allowed(&disk.real, roots, fenced).is_ok()).then_some(disk.real)
}

/// Before the file is opened: whether the column may show it. `fenced` are the roots of other
/// profiles inside the folders (`ProfileTable::fenced_from`, given the same folders).
pub fn allowed(real: &str, roots: &[String], fenced: &[String]) -> Result<(), String> {
    if !is_markdown(real) {
        return Err(not_document(real));
    }
    // A root of another profile inside one of these is that profile's (a client's folder inside
    // the workspace): what is under it is never this session's to read.
    if within(real, roots) && !within(real, fenced) {
        Ok(())
    } else {
        Err(OUTSIDE.into())
    }
}

/// After the file is read: its size and its bytes are a note's, as the text the page draws (a
/// byte-order mark at the start is no part of it).
pub fn sound(real: &str, len: u64, bytes: Vec<u8>) -> Result<String, String> {
    if len > DOCUMENT_MAX || bytes.len() as u64 > DOCUMENT_MAX {
        return Err(TOO_BIG.into());
    }
    if bytes.contains(&0) {
        return Err(not_text(real));
    }
    let text = String::from_utf8(bytes).map_err(|_| not_text(real))?;
    Ok(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_string(),
        None => text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::missing;

    const HOME: &str = "/Users/vm";
    const CWD: &str = "/Users/vm/oficina/apps/loja";
    const ROOT: &str = "/Users/vm/oficina";
    const TEMP: &str = "/private/tmp/claude-501";

    fn roots() -> Vec<String> {
        vec![
            CWD.into(),
            "/Users/vm/outra".into(),
            ROOT.into(),
            TEMP.into(),
        ]
    }

    /// A plain file at the path asked, with no link in it.
    fn file(p: &str) -> Option<OnDisk> {
        Some(OnDisk {
            folder: false,
            executable: false,
            real: p.into(),
        })
    }

    fn path(p: &str) -> Link {
        Link::Path {
            path: p.into(),
            line: None,
        }
    }

    #[test]
    fn a_markdown_file_in_the_sessions_folders_opens_natively() {
        let roots = roots();
        assert_eq!(
            shown(&path("docs/guia.md"), CWD, HOME, &roots, &[], file),
            Some(format!("{CWD}/docs/guia.md"))
        );
        // A folder it was given beyond its own.
        assert_eq!(
            shown(
                &path("/Users/vm/outra/notas.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            Some("/Users/vm/outra/notas.md".into())
        );
        // The profile's root: the brain and the plans of any session of it.
        assert_eq!(
            shown(
                &path("~/oficina/cerebro/index.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            Some("/Users/vm/oficina/cerebro/index.md".into())
        );
        // Claude Code's temporary folder, where samples are written.
        assert_eq!(
            shown(
                &path("/private/tmp/claude-501/amostra.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            Some("/private/tmp/claude-501/amostra.md".into())
        );
        // The line of a Cmd+click does not change which note opens.
        let at_line = Link::Path {
            path: "docs/guia.md".into(),
            line: Some(12),
        };
        assert_eq!(
            shown(&at_line, CWD, HOME, &roots, &[], file),
            Some(format!("{CWD}/docs/guia.md"))
        );
    }

    #[test]
    fn a_note_is_known_by_the_extension_of_its_last_part() {
        assert!(is_markdown("/a/plano.md"));
        assert!(is_markdown("/a/PLANO.MD"));
        assert!(!is_markdown("/a/plano.markdown.txt"));
        assert!(!is_markdown("/a/plano"));
        // Mutation: the extension read anywhere in the path -> a folder's name makes a note.
        assert!(!is_markdown("/a/notas.md/leia"));
        assert!(!is_markdown("/a/.md"));
        assert!(!is_markdown("/a/tela.png"));
    }

    #[test]
    fn the_folders_are_the_sessions_its_profiles_and_claude_codes_temporary_one() {
        assert_eq!(
            folders(CWD, &["/Users/vm/outra".into()], &[ROOT.into()], 501),
            [CWD, "/Users/vm/outra", ROOT, "/tmp/claude-501"]
        );
        // Mutation: any folder taken as asked -> a relative one, or the disk's root, opens it all.
        assert_eq!(
            folders(
                "/",
                &["notas".into(), String::new()],
                &["/".into(), "rel".into()],
                7
            ),
            ["/tmp/claude-7"]
        );
        // With no profile table there are no roots of a profile, and the rest still holds.
        assert_eq!(folders(CWD, &[], &[], 501), [CWD, "/tmp/claude-501"]);
    }

    #[test]
    fn a_note_outside_the_folders_goes_where_it_went_before() {
        let roots = roots();
        // Outside: the duck-os page in the column, or the editor with no table (`link::target`).
        assert_eq!(
            shown(
                &path("/Users/vm/estudio/plano.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            None
        );
        // Mutation: a prefix of the text, not of the path -> a folder beside it with a longer name.
        assert_eq!(
            shown(
                &path("/Users/vm/oficina-2/plano.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            None
        );
        // `..` is folded before the folders are asked.
        assert_eq!(
            shown(
                &path("../../../estudio/plano.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            None
        );
        // The disk's root is never a folder of notes.
        assert_eq!(
            shown(&path("/plano.md"), "/", HOME, &["/".into()], &[], file),
            None
        );
    }

    #[test]
    fn a_note_under_another_profiles_root_is_not_this_ones() {
        let fenced = vec!["/Users/vm/oficina/negocios/cliente".to_string()];
        let roots = roots();
        assert_eq!(
            allowed("/Users/vm/oficina/negocios/cliente/ata.md", &roots, &fenced),
            Err(OUTSIDE.into())
        );
        assert_eq!(
            allowed("/Users/vm/oficina/negocios/proposta.md", &roots, &fenced),
            Ok(())
        );
        // Mutation: the fence read by the text -> a folder beside it with a longer name is fenced.
        assert_eq!(
            allowed(
                "/Users/vm/oficina/negocios/cliente-2/ata.md",
                &roots,
                &fenced
            ),
            Ok(())
        );
        let look = |p: &str| file(p);
        assert_eq!(
            shown(
                &path("~/oficina/negocios/cliente/ata.md"),
                CWD,
                HOME,
                &roots,
                &fenced,
                look
            ),
            None
        );
    }

    #[test]
    fn a_link_counts_by_the_file_it_leads_to() {
        let roots = roots();
        // A link inside the folder to a note outside it.
        let out = |_: &str| file("/Users/vm/estudio/segredo.md");
        assert_eq!(
            shown(&path("docs/atalho.md"), CWD, HOME, &roots, &[], out),
            None
        );
        // A link outside the folders to a note inside them.
        let inside = |_: &str| file("/Users/vm/oficina/cerebro/index.md");
        assert_eq!(
            shown(&path("/Users/vm/atalho.md"), CWD, HOME, &roots, &[], inside),
            Some("/Users/vm/oficina/cerebro/index.md".into())
        );
        // A note's name that leads to something else is no note.
        let picture = |_: &str| file(&format!("{CWD}/tela.png"));
        assert_eq!(
            shown(&path("docs/tela.md"), CWD, HOME, &roots, &[], picture),
            None
        );
    }

    #[test]
    fn only_a_plain_markdown_file_opens_natively() {
        let roots = roots();
        let folder = |p: &str| {
            Some(OnDisk {
                folder: true,
                executable: true,
                real: p.into(),
            })
        };
        assert_eq!(
            shown(&path("docs/pasta.md"), CWD, HOME, &roots, &[], folder),
            None
        );
        assert_eq!(
            shown(&path("docs/guia.txt"), CWD, HOME, &roots, &[], file),
            None
        );
        assert_eq!(
            shown(&path("docs/nada.md"), CWD, HOME, &roots, &[], |_| None),
            None
        );
        // Showing in the Finder and a picture are never the note's to take.
        let reveal = Link::Reveal {
            path: "docs/guia.md".into(),
        };
        assert_eq!(shown(&reveal, CWD, HOME, &roots, &[], file), None);
        let picture = Link::Picture {
            path: "docs/guia.md".into(),
        };
        assert_eq!(shown(&picture, CWD, HOME, &roots, &[], file), None);
    }

    #[test]
    fn the_open_of_a_note_in_an_answer_opens_natively() {
        let roots = roots();
        let open = |t: &str| Link::Open { target: t.into() };
        assert_eq!(
            shown(
                &open("~/oficina/docs/plano.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            Some("/Users/vm/oficina/docs/plano.md".into())
        );
        assert_eq!(
            shown(
                &open("/Users/vm/estudio/plano.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            None
        );
        // A web address is the browser's, even one that ends in `.md`.
        assert_eq!(
            shown(
                &open("https://exemplo.com/plano.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            None
        );
    }

    #[test]
    fn a_link_to_the_duck_os_reader_opens_natively_without_asking_it() {
        let roots = roots();
        let url = |u: &str| Link::Url { url: u.into() };
        assert_eq!(
            shown(
                &url("http://localhost:3200/wiki/open?path=/Users/vm/oficina/docs/meu%20plano.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            Some("/Users/vm/oficina/docs/meu plano.md".into())
        );
        // Folded before the folders are asked.
        assert_eq!(
            shown(
                &url("http://localhost:3200/wiki/open?path=/Users/vm/oficina/../estudio/a.md"),
                CWD,
                HOME,
                &roots,
                &[],
                file
            ),
            None
        );
        // Any other page of the duck-os stays its own, in the column, until part 7.
        for page in [
            "http://localhost:3200/wiki/cerebro/index",
            "http://localhost:3200/embed/wiki/open?path=/Users/vm/oficina/a.md",
            "http://localhost:3200/wiki/open?other=/Users/vm/oficina/a.md",
            "https://exemplo.com/wiki/open?path=/Users/vm/oficina/a.md",
        ] {
            assert_eq!(
                shown(&url(page), CWD, HOME, &roots, &[], file),
                None,
                "{page}"
            );
        }
    }

    #[test]
    fn the_shell_asks_again_before_it_opens_the_file() {
        let roots = roots();
        assert_eq!(allowed(&format!("{CWD}/docs/guia.md"), &roots, &[]), Ok(()));
        assert_eq!(
            allowed("/Users/vm/estudio/plano.md", &roots, &[]),
            Err(OUTSIDE.into())
        );
        assert_eq!(
            allowed(&format!("{CWD}/tela.png"), &roots, &[]),
            Err(not_document(&format!("{CWD}/tela.png")))
        );
    }

    #[test]
    fn a_note_is_text_within_the_cap() {
        let real = "/Users/vm/oficina/docs/guia.md";
        assert_eq!(
            sound(real, 9, b"# Guia\n\nok".to_vec()),
            Ok("# Guia\n\nok".into())
        );
        // A byte-order mark is no part of the text.
        assert_eq!(
            sound(real, 9, b"\xef\xbb\xbf# Guia".to_vec()),
            Ok("# Guia".into())
        );
        assert_eq!(sound(real, 0, Vec::new()), Ok(String::new()));
        // The cap, by the file as it was measured and by the bytes read.
        assert_eq!(sound(real, DOCUMENT_MAX, b"a".to_vec()), Ok("a".into()));
        assert_eq!(
            sound(real, DOCUMENT_MAX + 1, b"a".to_vec()),
            Err(TOO_BIG.into())
        );
        let grown = vec![b'a'; DOCUMENT_MAX as usize + 1];
        assert_eq!(sound(real, 1, grown), Err(TOO_BIG.into()));
        // Not UTF-8, or a NUL inside: no note.
        assert_eq!(sound(real, 2, b"\xff\xfe".to_vec()), Err(not_text(real)));
        assert_eq!(sound(real, 3, b"a\0b".to_vec()), Err(not_text(real)));
    }

    #[test]
    fn the_phrases_are_the_plans() {
        assert_eq!(OUTSIDE, "O documento está fora das pastas desta sessão.");
        assert_eq!(TOO_BIG, "O documento passa de 2 MB.");
        assert_eq!(not_text("/a/b.md"), "O arquivo não é texto: /a/b.md");
        assert_eq!(
            not_document("/a/b.png"),
            "A coluna não mostra este arquivo como documento: /a/b.png"
        );
        assert_eq!(missing("/a/b.md"), "O arquivo não existe: /a/b.md");
    }

    #[test]
    fn a_sessions_reach_is_its_folders_and_its_profiles_roots_by_real_path() {
        // `/var` leads to `/private/var`, as on a Mac; a folder that is not there resolves to none.
        let real = |p: &str| {
            if p.contains("sumiu") {
                return None;
            }
            Some(match p.strip_prefix("/var") {
                Some(rest) => format!("/private/var{rest}"),
                None => p.trim_end_matches('/').to_string(),
            })
        };
        let table = ProfileTable::parse(
            "oficina\t/var/h/oficina\ncliente\t/var/h/oficina/negocios/cliente\n\
             longe\t/var/h/longe\npadrao\toficina\n",
        )
        .unwrap();
        let cwd = "/var/h/oficina/apps/loja";
        assert_eq!(
            reach(cwd, None, &["/var/h/sumiu".into()], Some(&table), 501, real),
            Reach {
                roots: vec![
                    "/private/var/h/oficina/apps/loja".into(),
                    "/private/var/h/oficina".into(),
                    "/tmp/claude-501".into(),
                ],
                fenced: vec!["/private/var/h/oficina/negocios/cliente".into()],
            }
        );
        // A session born outside every root is the default's: the others' roots in its folder
        // are fenced, by real path too.
        let home = reach("/var/h", None, &[], Some(&table), 501, real);
        assert_eq!(
            home.fenced,
            [
                "/private/var/h/oficina/negocios/cliente",
                "/private/var/h/longe"
            ]
        );
        // The client's session has its own root and fences nothing.
        let client = reach(
            "/var/h/oficina/negocios/cliente/ata",
            None,
            &[],
            Some(&table),
            501,
            real,
        );
        assert_eq!(
            client.roots,
            [
                "/private/var/h/oficina/negocios/cliente/ata",
                "/private/var/h/oficina/negocios/cliente",
                "/tmp/claude-501"
            ]
        );
        assert!(client.fenced.is_empty());
        // No table: the session's folders and the temporary one, nothing fenced.
        assert_eq!(
            reach(cwd, None, &[], None, 501, real),
            Reach {
                roots: vec![
                    "/private/var/h/oficina/apps/loja".into(),
                    "/tmp/claude-501".into()
                ],
                fenced: vec![],
            }
        );
    }

    #[test]
    fn a_vanished_folder_never_widens_the_reach() {
        let real = |p: &str| {
            if p.contains("sumiu") {
                return None;
            }
            if p == "/var/h/raiz" {
                return Some("/".to_string());
            }
            Some(match p.strip_prefix("/var") {
                Some(rest) => format!("/private/var{rest}"),
                None => p.trim_end_matches('/').to_string(),
            })
        };
        let table = ProfileTable::parse(
            "oficina\t/var/h/oficina\ncliente\t/var/h/oficina/negocios/cliente\npadrao\toficina\n",
        )
        .unwrap();
        // The client's session whose folder is gone is still the client's, by the table as written:
        // it never falls to the default and reaches the workspace's root.
        // Mutation: the raw folder asked of the resolved table -> the default profile's root.
        let gone = reach(
            "/var/h/oficina/negocios/cliente/sumiu",
            None,
            &[],
            Some(&table),
            501,
            real,
        );
        assert_eq!(
            gone.roots,
            ["/private/var/h/oficina/negocios/cliente", "/tmp/claude-501"]
        );
        assert!(gone.fenced.is_empty());
        // A folder that leads to the disk's root is no folder of notes.
        let root = reach(
            "/var/h/oficina/apps",
            None,
            &["/var/h/raiz".into()],
            Some(&table),
            501,
            real,
        );
        assert!(!root.roots.iter().any(|r| r == "/"), "{:?}", root.roots);
        // A folder that is another one once resolved counts once.
        // Mutation: no repeat left out -> the session's folder twice.
        let twice = reach(
            "/var/h/oficina/apps",
            None,
            &["/private/var/h/oficina/apps".into()],
            Some(&table),
            501,
            real,
        );
        assert_eq!(
            twice.roots,
            [
                "/private/var/h/oficina/apps",
                "/private/var/h/oficina",
                "/tmp/claude-501"
            ]
        );
    }
}
