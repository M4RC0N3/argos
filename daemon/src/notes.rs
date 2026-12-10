//! The notes the reading column draws itself, read from disk for the window's page (step 5 of the
//! accelerated order: the native document tab). The rules are the core's (`argos_core::document`
//! and `argos_core::note`): only a `.md` inside the session's reach, by the file a link leads to,
//! never under another profile's root fenced inside it, up to `DOCUMENT_MAX` of text. Here is only
//! the disk: the folders as they are on it, and the bytes. Nothing is asked of the network.
//!
//! It lives in the argosd library only so its tests run where the window's shell does not build;
//! the window's `document` command is its only caller. The argosd process never calls it: argosd
//! still hosts only the sessions and the column's shells, and opens no note.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;

use argos_core::document::{self, DOCUMENT_MAX, Reach, TOO_BIG, not_document};
use argos_core::link::missing;
use argos_core::note::Note;
use argos_core::profile::ProfileTable;
use argos_core::wiki::{self, WALK_MAX};

/// The real path of a folder or file, every link followed; none for one that is not there.
fn real(path: &str) -> Option<String> {
    fs::canonicalize(path).ok()?.to_str().map(str::to_string)
}

/// Where a session's notes may be, as the folders are on disk (`document::reach`).
#[cfg(unix)]
pub fn reach(
    cwd: &str,
    chosen: Option<&str>,
    folders: &[String],
    table: Option<&ProfileTable>,
) -> Reach {
    // SAFETY: getuid has no failure and touches no memory.
    let uid = unsafe { libc::getuid() };
    document::reach(cwd, chosen, folders, table, uid, real)
}

/// None on Windows yet, as for the pictures: the core's rule reads Unix paths only. A note there
/// goes where it went before (the duck-os page, or the editor).
#[cfg(windows)]
pub fn reach(
    _cwd: &str,
    _chosen: Option<&str>,
    _folders: &[String],
    _table: Option<&ProfileTable>,
) -> Reach {
    Reach::default()
}

/// The text of the note at `path`, when the column may show it: inside the reach by the file the
/// path leads to, a plain `.md`, within the cap, UTF-8 with no NUL. Else the phrase that says why
/// not, and nothing of the file.
pub fn load(path: &str, reach: &Reach) -> Result<String, String> {
    let real = real(path).ok_or_else(|| missing(path))?;
    // Decided before anything is opened: a file out of the reach is never read.
    document::allowed(&real, &reach.roots, &reach.fenced)?;
    // The last part is no link, since every link was followed above: one put there since then is
    // refused (O_NOFOLLOW). A pipe with a note's name never holds the window (O_NONBLOCK).
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        libc::O_NOFOLLOW | libc::O_NONBLOCK,
    );
    // Windows: FILE_FLAG_OPEN_REPARSE_POINT opens a link itself, never what it leads to.
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::custom_flags(&mut options, 0x0020_0000);
    let file = options.open(&real).map_err(|_| missing(path))?;
    // Asked of the file that was opened, not of its name again.
    let meta = file.metadata().map_err(|_| missing(path))?;
    if !meta.is_file() {
        return Err(not_document(&real));
    }
    if meta.len() > DOCUMENT_MAX {
        return Err(TOO_BIG.into());
    }
    // One byte past the cap, so a file that grew since it was measured is still refused.
    let mut bytes = Vec::new();
    file.take(DOCUMENT_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| missing(path))?;
    document::sound(&real, meta.len(), bytes)
}

/// The note at `path` for the page: its text read (`load`), its blocks (`note::read`) and where its
/// wikilinks lead (`wikis`); else the phrase that says why not.
pub fn open(path: &str, reach: &Reach) -> Result<Note, String> {
    let mut note = argos_core::note::read(&load(path, reach)?)?;
    wikis(path, &mut note, reach);
    Ok(note)
}

/// Where each wikilink of the note at `path` leads on disk, into `note.wikis` (`argos_core::wiki`):
/// in the note's vault, in the duck-os order; outside a vault, the note of that name beside it. A
/// note out of the reach or under a fenced root is none, as one that is not there. The vault is
/// walked once per note, up to `WALK_MAX` entries, never into a hidden folder or a fenced root and
/// never through a link; a name the walk did not reach is left out, not said missing.
pub fn wikis(path: &str, note: &mut Note, reach: &Reach) {
    wikis_within(path, note, reach, WALK_MAX);
}

fn wikis_within(path: &str, note: &mut Note, reach: &Reach, max: usize) {
    let names = wiki::names(note);
    if names.is_empty() {
        return;
    }
    let Some(folder) = real(path).and_then(|p| p.rfind('/').map(|i| p[..i.max(1)].to_string()))
    else {
        return;
    };
    let vault = wiki::vault_of(&folder, &reach.roots, |d| {
        fs::symlink_metadata(format!("{d}/{}", wiki::VAULT_MARK)).is_ok_and(|m| m.is_dir())
    });
    let index = vault.as_deref().map(|v| walk(v, &reach.fenced, max));
    for name in names {
        let Some(stem) = wiki::stem(&name) else {
            continue;
        };
        let target = match (&vault, &index) {
            (Some(vault), Some((found, whole))) => {
                let same = found.get(&wiki::file_name(&stem));
                match wiki::pick(&stem, same.map(Vec::as_slice).unwrap_or_default()) {
                    Some(rel) => Some(format!("{vault}/{rel}")),
                    // The walk stopped before it: not known to be missing.
                    None if !whole => continue,
                    None => None,
                }
            }
            _ => real(&format!("{folder}/{stem}.md")),
        };
        // Every note found passes the reach's rule, by the file it is, as a note opened is.
        let target = target.filter(|t| {
            document::allowed(t, &reach.roots, &reach.fenced).is_ok()
                && fs::symlink_metadata(t).is_ok_and(|m| m.is_file())
        });
        note.wikis.insert(name, target);
    }
}

/// The `.md` files of a vault by their file name, with their paths from the vault, and whether the
/// walk saw all of it.
fn walk(vault: &str, fenced: &[String], max: usize) -> (BTreeMap<String, Vec<String>>, bool) {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut seen = 0;
    let mut folders = vec![String::new()];
    while let Some(rel) = folders.pop() {
        let at = if rel.is_empty() {
            vault.to_string()
        } else {
            format!("{vault}/{rel}")
        };
        let Ok(entries) = fs::read_dir(&at) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > max {
                return (found, false);
            }
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            // The vault's own folder, the trash and every other hidden one are not notes of it.
            if name.starts_with('.') {
                continue;
            }
            // The kind of the entry itself: a link is neither, and is never followed.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if kind.is_dir() {
                let whole = format!("{vault}/{path}");
                if !fenced.iter().any(|f| f.trim_end_matches('/') == whole)
                    && !argos_core::picture::within(&whole, fenced)
                {
                    folders.push(path);
                }
            } else if kind.is_file() && name.ends_with(".md") {
                found.entry(name).or_default().push(path);
            }
        }
    }
    (found, true)
}

// Unix only: they read links, pipes and file modes, which the Windows rule has none of yet.
#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use argos_core::document::{OUTSIDE, not_text};

    use super::*;

    /// A profile's root with a session folder in it, a client's root fenced inside it, and a
    /// folder beside it, as they are on disk.
    struct Disk {
        _dir: tempfile::TempDir,
        root: String,
        session: String,
        client: String,
        beside: String,
    }

    impl Disk {
        fn new() -> Disk {
            let dir = tempfile::tempdir().unwrap();
            // The temporary folder may be reached through a link (`/tmp` on a Mac).
            let top = fs::canonicalize(dir.path()).unwrap();
            let root = top.join("oficina");
            let session = root.join("apps/loja");
            let client = root.join("negocios/cliente");
            let beside = top.join("fora");
            for folder in [&session, &client, &beside] {
                fs::create_dir_all(folder).unwrap();
            }
            let text = |p: &std::path::Path| p.to_str().unwrap().to_string();
            Disk {
                root: text(&root),
                session: text(&session),
                client: text(&client),
                beside: text(&beside),
                _dir: dir,
            }
        }

        fn table(&self) -> ProfileTable {
            ProfileTable::parse(&format!(
                "oficina\t{}\ncliente\t{}\npadrao\toficina\n",
                self.root, self.client
            ))
            .unwrap()
        }

        fn reach(&self) -> Reach {
            reach(&self.session, None, &[], Some(&self.table()))
        }
    }

    #[test]
    fn a_note_of_the_session_or_its_profile_comes_as_text() {
        let disk = Disk::new();
        fs::write(format!("{}/guia.md", disk.session), "# Guia\n").unwrap();
        fs::write(format!("{}/index.md", disk.root), "\u{feff}# Índice\n").unwrap();
        assert_eq!(
            load(&format!("{}/guia.md", disk.session), &disk.reach()),
            Ok("# Guia\n".into())
        );
        assert_eq!(
            load(&format!("{}/index.md", disk.root), &disk.reach()),
            Ok("# Índice\n".into())
        );
        // A link inside the reach to a note inside it comes, read through where it leads.
        // Mutation: the path asked opened instead of the real one -> the link is refused.
        let link = format!("{}/atalho.md", disk.session);
        symlink(format!("{}/index.md", disk.root), &link).unwrap();
        assert_eq!(load(&link, &disk.reach()), Ok("# Índice\n".into()));
    }

    #[test]
    fn a_note_out_of_the_reach_is_never_read() {
        let disk = Disk::new();
        let beside = format!("{}/plano.md", disk.beside);
        let client = format!("{}/ata.md", disk.client);
        fs::write(&beside, "fora").unwrap();
        fs::write(&client, "do cliente").unwrap();
        assert_eq!(load(&beside, &disk.reach()), Err(OUTSIDE.into()));
        // Mutation: the fence left out of the shell -> the client's notes open in the workspace.
        assert_eq!(load(&client, &disk.reach()), Err(OUTSIDE.into()));
        // A link inside the session to a note outside it counts by where it leads.
        let link = format!("{}/atalho.md", disk.session);
        symlink(&beside, &link).unwrap();
        assert_eq!(load(&link, &disk.reach()), Err(OUTSIDE.into()));
    }

    #[test]
    fn only_a_plain_text_note_within_the_cap_comes() {
        let disk = Disk::new();
        let at = |name: &str| format!("{}/{name}", disk.session);
        assert_eq!(
            load(&at("nada.md"), &disk.reach()),
            Err(missing(&at("nada.md")))
        );
        fs::write(at("tela.png"), "x").unwrap();
        assert_eq!(
            load(&at("tela.png"), &disk.reach()),
            Err(not_document(&at("tela.png")))
        );
        fs::write(at("binario.md"), b"a\0b").unwrap();
        assert_eq!(
            load(&at("binario.md"), &disk.reach()),
            Err(not_text(&at("binario.md")))
        );
        fs::write(at("grande.md"), vec![b'a'; DOCUMENT_MAX as usize + 1]).unwrap();
        assert_eq!(load(&at("grande.md"), &disk.reach()), Err(TOO_BIG.into()));
        fs::create_dir(at("pasta.md")).unwrap();
        assert_eq!(
            load(&at("pasta.md"), &disk.reach()),
            Err(not_document(&at("pasta.md")))
        );
    }

    /// A vault in the profile's root, the way a second brain is kept: notes in folders, linked by name.
    fn vault(disk: &Disk) {
        for folder in [".obsidian", "projetos", "mocs", "diario/2026", ".lixo"] {
            fs::create_dir_all(format!("{}/{folder}", disk.root)).unwrap();
        }
        for file in [
            "projetos/estufa.md",
            "projetos/canteiro.md",
            "mocs/hortas.md",
            "mocs/canteiro.md",
            "diario/2026/estufa.md",
            ".lixo/adubo.md",
            "projetos/foto.png",
        ] {
            fs::write(format!("{}/{file}", disk.root), "x").unwrap();
        }
    }

    fn wikis_of(disk: &Disk, path: &str, text: &str) -> BTreeMap<String, Option<String>> {
        fs::write(path, text).unwrap();
        let mut note = argos_core::note::parse(text);
        wikis(path, &mut note, &disk.reach());
        note.wikis
    }

    #[test]
    fn a_wikilink_in_a_vault_finds_its_note_by_name_anywhere_in_it() {
        let disk = Disk::new();
        vault(&disk);
        let at = |file: &str| Some(format!("{}/{file}", disk.root));
        let got = wikis_of(
            &disk,
            &format!("{}/mocs/hortas.md", disk.root),
            "[[estufa]], [[estufa#rega|a rega]], [[projetos/canteiro]], [[canteiro]], [[nada]], [[adubo]], [[foto]] e [[#Hortas]]\n",
        );
        // Mutation: beside the note only -> the note in another folder is not found.
        assert_eq!(got["estufa"], at("projetos/estufa.md"));
        assert_eq!(got["estufa#rega"], at("projetos/estufa.md"));
        // The name as a path from the vault first; else the fewest folders, then the shortest.
        assert_eq!(got["projetos/canteiro"], at("projetos/canteiro.md"));
        assert_eq!(got["canteiro"], at("mocs/canteiro.md"));
        // The note the window opens carries them.
        let opened = open(&format!("{}/mocs/hortas.md", disk.root), &disk.reach()).unwrap();
        assert_eq!(opened.wikis["estufa"], at("projetos/estufa.md"));
        // No note of that name, a hidden folder's, a picture's: none, for the page to dim.
        assert_eq!(got["nada"], None);
        // Mutation: hidden folders walked -> the trash's note opens.
        assert_eq!(got["adubo"], None);
        assert_eq!(got["foto"], None);
        // A heading of the same note is the page's to scroll to: not looked for.
        assert!(!got.contains_key("#Hortas"));
    }

    #[test]
    fn a_wikilink_outside_a_vault_leads_beside_the_note() {
        let disk = Disk::new();
        fs::write(format!("{}/guia.md", disk.session), "x").unwrap();
        fs::create_dir_all(format!("{}/pasta.md", disk.session)).unwrap();
        fs::create_dir_all(format!("{}/docs", disk.session)).unwrap();
        fs::write(format!("{}/docs/longe.md", disk.session), "x").unwrap();
        let got = wikis_of(
            &disk,
            &format!("{}/leia.md", disk.session),
            "[[guia]] e [[longe]] e [[docs/longe]] e [[pasta]]\n",
        );
        assert_eq!(got["guia"], Some(format!("{}/guia.md", disk.session)));
        // Mutation: no file check on what is found -> a folder with a note's name is the target.
        assert_eq!(got["pasta"], None);
        // Without a vault nothing is searched: only beside the note, by its path.
        assert_eq!(got["longe"], None);
        assert_eq!(
            got["docs/longe"],
            Some(format!("{}/docs/longe.md", disk.session))
        );
    }

    #[test]
    fn a_wikilink_never_leads_out_of_the_reach() {
        let disk = Disk::new();
        vault(&disk);
        // A client's root fenced inside the vault, a link in the vault to a note outside it, and a
        // folder beside the profile.
        fs::write(format!("{}/ata.md", disk.client), "x").unwrap();
        fs::write(format!("{}/fora.md", disk.beside), "x").unwrap();
        symlink(
            format!("{}/fora.md", disk.beside),
            format!("{}/projetos/atalho.md", disk.root),
        )
        .unwrap();
        symlink(&disk.beside, format!("{}/mocs/porta", disk.root)).unwrap();
        let got = wikis_of(
            &disk,
            &format!("{}/mocs/hortas.md", disk.root),
            "[[ata]] [[atalho]] [[fora]] [[../../fora/fora]]\n",
        );
        // Mutation: the fence left out of the walk -> the client's note opens from the workspace.
        assert_eq!(got["ata"], None);
        // Mutation: links followed -> a note outside the reach opens through the vault.
        assert_eq!(got["atalho"], None);
        assert_eq!(got["fora"], None);
        assert_eq!(got["../../fora/fora"], None);
        // Mutation: the walk goes into the fenced root -> the client's note, with fewer folders,
        // hides the vault's own note of that name, and the link says there is none.
        fs::write(format!("{}/sol.md", disk.client), "x").unwrap();
        fs::create_dir_all(format!("{}/diario/2026/11", disk.root)).unwrap();
        fs::write(format!("{}/diario/2026/11/sol.md", disk.root), "x").unwrap();
        let got = wikis_of(&disk, &format!("{}/mocs/hortas.md", disk.root), "[[sol]]\n");
        assert_eq!(
            got["sol"],
            Some(format!("{}/diario/2026/11/sol.md", disk.root))
        );
    }

    #[test]
    fn a_wikilink_outside_a_vault_never_leads_out_of_the_reach() {
        let disk = Disk::new();
        fs::write(format!("{}/ata.md", disk.client), "x").unwrap();
        fs::write(format!("{}/fora.md", disk.beside), "x").unwrap();
        // The session's folder has no vault: its links go by their path from the note.
        let got = wikis_of(
            &disk,
            &format!("{}/leia.md", disk.session),
            "[[../../negocios/cliente/ata]] [[../../../fora/fora]]\n",
        );
        // Mutation: no reach rule on what is found -> the client's note and one outside open.
        assert_eq!(got["../../negocios/cliente/ata"], None);
        assert_eq!(got["../../../fora/fora"], None);
    }

    #[test]
    fn the_walk_of_a_vault_is_bounded() {
        let disk = Disk::new();
        vault(&disk);
        // Past the cap the walk stops: a name it did not reach is left out, never said missing.
        let path = format!("{}/mocs/hortas.md", disk.root);
        fs::write(&path, "[[nada]]").unwrap();
        let mut note = argos_core::note::parse("[[nada]]");
        wikis_within(&path, &mut note, &disk.reach(), 3);
        assert!(!note.wikis.contains_key("nada"));
        // A vault the size of a second brain (900 notes in 60 folders, 3000 other files) is
        // walked well within the time of a click.
        for n in 0..60 {
            let folder = format!("{}/pasta-{n}", disk.root);
            fs::create_dir_all(&folder).unwrap();
            for m in 0..15 {
                fs::write(format!("{folder}/nota-{n}-{m}.md"), "x").unwrap();
            }
            for m in 0..50 {
                fs::write(format!("{folder}/anexo-{m}.png"), "x").unwrap();
            }
        }
        let text = (0..300)
            .map(|n| format!("[[nota-{}-{}]] ", n % 60, n % 15))
            .collect::<String>();
        let started = std::time::Instant::now();
        let got = wikis_of(&disk, &path, &text);
        assert!(started.elapsed() < std::time::Duration::from_millis(500));
        assert_eq!(
            got["nota-7-7"],
            Some(format!("{}/pasta-7/nota-7-7.md", disk.root))
        );
    }

    #[test]
    fn a_pipe_with_a_notes_name_never_holds_the_window() {
        let disk = Disk::new();
        let pipe = format!("{}/cano.md", disk.session);
        let name = std::ffi::CString::new(pipe.clone()).unwrap();
        // SAFETY: a valid C string and a mode; mkfifo touches nothing else.
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        assert_eq!(load(&pipe, &disk.reach()), Err(not_document(&pipe)));
    }
}
