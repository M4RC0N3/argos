//! The pictures the reading column shows, read from disk for the page (his idea of 23/11). The
//! rules are the core's (`argos_core::picture`): only a file inside the session's folders or
//! Claude Code's temporary one, by the file a link leads to, of a kind listed, by its extension and
//! its first bytes, up to `PICTURE_MAX`. Here is only the disk: the folders as they are on it, and
//! the bytes. Nothing is ever asked of the network, and the page has no other way to a file.

use std::fs;
use std::io::Read;

use argos_core::link::missing;
use argos_core::picture::{self, PICTURE_MAX, TOO_BIG, not_picture};

/// The folders a session's pictures may be in, as they are on disk, every link followed: its own,
/// the ones it was given beyond it and Claude Code's temporary one. One that is not there is none.
#[cfg(unix)]
pub fn roots(cwd: &str, folders: &[String]) -> Vec<String> {
    // SAFETY: getuid has no failure and touches no memory.
    let uid = unsafe { libc::getuid() };
    on_disk(&picture::folders(cwd, folders, uid))
}

/// None on Windows yet: the core's rule reads Unix paths only, and its temporary folder,
/// `/tmp/claude-<uid>`, would be `C:\tmp\claude-0`, which any account may create at the root of
/// the disk. W1 gives the rule Windows paths and the user's own temporary folder.
#[cfg(windows)]
pub fn roots(_cwd: &str, _folders: &[String]) -> Vec<String> {
    Vec::new()
}

/// The folders asked, as they are on disk.
#[cfg(unix)]
fn on_disk(asked: &[String]) -> Vec<String> {
    asked
        .iter()
        .filter_map(|folder| fs::canonicalize(folder).ok()?.to_str().map(str::to_string))
        .collect()
}

/// The bytes of the picture at `path`, when the column may show it: inside `roots` by the file the
/// path leads to, a plain file of a kind listed, within the size, with the first bytes its name
/// says. Else the phrase that says why not, and nothing of the file.
pub fn load(path: &str, roots: &[String]) -> Result<Vec<u8>, String> {
    let real = fs::canonicalize(path)
        .ok()
        .and_then(|real| real.to_str().map(str::to_string))
        .ok_or_else(|| missing(path))?;
    // Decided before anything is opened: a file out of the folders is never read.
    let kind = picture::allowed(&real, roots)?;
    // The last part is no link, since every link was followed above: one put there since then is
    // refused (O_NOFOLLOW). A pipe with a picture's name never holds the window (O_NONBLOCK).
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
        return Err(not_picture(&real));
    }
    if meta.len() > PICTURE_MAX {
        return Err(TOO_BIG.into());
    }
    // One byte past the size, so a file that grew since it was measured is still refused.
    let mut bytes = Vec::new();
    file.take(PICTURE_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| missing(path))?;
    picture::sound(kind, &real, bytes.len() as u64, &bytes)?;
    Ok(bytes)
}

// Unix only: they read file modes and the uid, which a Windows file has not.
#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::path::Path;

    use argos_core::picture::{OUTSIDE, not_its_kind, too_many_pixels};

    use super::*;

    /// The smallest file that starts as a PNG does; the shell never reads past the first bytes.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";

    /// Two pictures of one color, whole and valid, made by a few lines of Python (zlib): the one
    /// that weighs 576 MB open and is under 18 KB on disk, and one the size of a 5K screen.
    const FLAT_12000: &[u8] = include_bytes!("../tests/fixtures/flat-12000x12000.png");
    const FLAT_5K: &[u8] = include_bytes!("../tests/fixtures/flat-5120x2880.png");

    /// A session's folder and a folder beside it, as they are on disk.
    struct Disk {
        _dir: tempfile::TempDir,
        session: String,
        beside: String,
    }

    impl Disk {
        fn new() -> Disk {
            let dir = tempfile::tempdir().unwrap();
            // The temporary folder may be reached through a link (`/tmp` on a Mac).
            let root = fs::canonicalize(dir.path()).unwrap();
            let session = root.join("sessao");
            let beside = root.join("fora");
            fs::create_dir(&session).unwrap();
            fs::create_dir(&beside).unwrap();
            Disk {
                _dir: dir,
                session: session.to_str().unwrap().into(),
                beside: beside.to_str().unwrap().into(),
            }
        }

        fn roots(&self) -> Vec<String> {
            vec![self.session.clone()]
        }

        fn inside(&self, name: &str) -> String {
            format!("{}/{name}", self.session)
        }

        fn outside(&self, name: &str) -> String {
            format!("{}/{name}", self.beside)
        }
    }

    #[test]
    fn a_picture_of_the_sessions_folder_comes_whole() {
        let disk = Disk::new();
        fs::write(disk.inside("tela.png"), PNG).unwrap();
        assert_eq!(
            load(&disk.inside("tela.png"), &disk.roots()),
            Ok(PNG.to_vec())
        );
    }

    #[test]
    fn a_link_that_leads_out_of_the_folders_shows_nothing() {
        let disk = Disk::new();
        fs::write(disk.outside("privada.png"), PNG).unwrap();
        symlink(disk.outside("privada.png"), disk.inside("atalho.png")).unwrap();
        // Mutation: the path asked checked against the folders, not the file it leads to -> the
        // link inside the session's folder hands over a picture from anywhere on the disk.
        assert_eq!(
            load(&disk.inside("atalho.png"), &disk.roots()),
            Err(OUTSIDE.into())
        );
        // A folder that is a link out of the session's, too.
        symlink(&disk.beside, disk.inside("pasta")).unwrap();
        assert_eq!(
            load(&disk.inside("pasta/privada.png"), &disk.roots()),
            Err(OUTSIDE.into())
        );
        // And `..` never climbs out.
        assert_eq!(
            load(&disk.inside("../fora/privada.png"), &disk.roots()),
            Err(OUTSIDE.into())
        );
        // The same file is a picture for a session that has that folder.
        assert_eq!(
            load(
                &disk.inside("atalho.png"),
                std::slice::from_ref(&disk.beside)
            ),
            Ok(PNG.to_vec())
        );
    }

    #[test]
    fn a_file_with_a_pictures_name_that_is_no_picture_shows_nothing() {
        let disk = Disk::new();
        fs::write(disk.inside("falsa.png"), b"#!/bin/sh\necho segredo\n").unwrap();
        assert_eq!(
            load(&disk.inside("falsa.png"), &disk.roots()),
            Err(not_its_kind(&disk.inside("falsa.png")))
        );
        // A JPEG named as a PNG is not the picture its name says.
        fs::write(disk.inside("trocada.png"), b"\xff\xd8\xff\xe0\0\x10JFIF").unwrap();
        assert_eq!(
            load(&disk.inside("trocada.png"), &disk.roots()),
            Err(not_its_kind(&disk.inside("trocada.png")))
        );
        fs::write(disk.inside("vazia.png"), b"").unwrap();
        assert_eq!(
            load(&disk.inside("vazia.png"), &disk.roots()),
            Err(not_its_kind(&disk.inside("vazia.png")))
        );
    }

    #[test]
    fn a_file_of_another_kind_is_never_opened() {
        let disk = Disk::new();
        fs::write(disk.inside("notas.txt"), PNG).unwrap();
        assert_eq!(
            load(&disk.inside("notas.txt"), &disk.roots()),
            Err(not_picture(&disk.inside("notas.txt")))
        );
        fs::write(
            disk.inside("logo.svg"),
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        )
        .unwrap();
        assert_eq!(
            load(&disk.inside("logo.svg"), &disk.roots()),
            Err(not_picture(&disk.inside("logo.svg")))
        );
        // A link named as a picture that leads to another kind of file.
        symlink(disk.inside("notas.txt"), disk.inside("atalho.png")).unwrap();
        assert_eq!(
            load(&disk.inside("atalho.png"), &disk.roots()),
            Err(not_picture(&disk.inside("notas.txt")))
        );
    }

    #[test]
    fn what_is_not_a_plain_file_shows_nothing() {
        let disk = Disk::new();
        assert_eq!(
            load(&disk.inside("nada.png"), &disk.roots()),
            Err(missing(&disk.inside("nada.png")))
        );
        fs::create_dir(disk.inside("pasta.png")).unwrap();
        assert_eq!(
            load(&disk.inside("pasta.png"), &disk.roots()),
            Err(not_picture(&disk.inside("pasta.png")))
        );
        // A pipe with a picture's name never holds the window waiting for a writer.
        let pipe = std::ffi::CString::new(disk.inside("cano.png")).unwrap();
        // SAFETY: a valid C string, and a mode.
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        assert_eq!(
            load(&disk.inside("cano.png"), &disk.roots()),
            Err(not_picture(&disk.inside("cano.png")))
        );
    }

    #[test]
    fn a_picture_past_the_size_shows_nothing() {
        let disk = Disk::new();
        let big = fs::File::create(disk.inside("enorme.png")).unwrap();
        // A hole to the size: nothing of it is written, and nothing of it is read.
        big.set_len(PICTURE_MAX + 1).unwrap();
        assert_eq!(
            load(&disk.inside("enorme.png"), &disk.roots()),
            Err(TOO_BIG.into())
        );
        // At the size it still comes.
        let mut whole = PNG.to_vec();
        whole.resize(PICTURE_MAX as usize, 0);
        fs::write(disk.inside("limite.png"), &whole).unwrap();
        assert_eq!(
            load(&disk.inside("limite.png"), &disk.roots()).map(|bytes| bytes.len() as u64),
            Ok(PICTURE_MAX)
        );
    }

    #[test]
    fn a_small_file_with_too_many_pixels_shows_nothing() {
        let disk = Disk::new();
        // Mutation: only the file's bytes measured -> under 1 MB on disk, 576 MB in the window.
        assert!(FLAT_12000.len() < 1024 * 1024);
        fs::write(disk.inside("lisa.png"), FLAT_12000).unwrap();
        assert_eq!(
            load(&disk.inside("lisa.png"), &disk.roots()),
            Err(too_many_pixels(12000, 12000))
        );
        // A picture the size of a 5K screen comes whole.
        fs::write(disk.inside("tela-5k.png"), FLAT_5K).unwrap();
        assert_eq!(
            load(&disk.inside("tela-5k.png"), &disk.roots()),
            Ok(FLAT_5K.to_vec())
        );
        // A header cut before it says the size, and one that says none.
        fs::write(disk.inside("cortada.png"), &FLAT_5K[..20]).unwrap();
        assert_eq!(
            load(&disk.inside("cortada.png"), &disk.roots()),
            Err(not_its_kind(&disk.inside("cortada.png")))
        );
        let mut lying = FLAT_5K.to_vec();
        lying[16..24].fill(0);
        fs::write(disk.inside("mentira.png"), &lying).unwrap();
        assert_eq!(
            load(&disk.inside("mentira.png"), &disk.roots()),
            Err(not_its_kind(&disk.inside("mentira.png")))
        );
    }

    #[test]
    fn the_folders_are_taken_as_they_are_on_disk() {
        let disk = Disk::new();
        symlink(&disk.session, disk.outside("atalho")).unwrap();
        // Mutation: the folders as asked -> a session opened through a link has no folder at all,
        // since every file is checked by where it really is.
        assert_eq!(
            on_disk(&[disk.outside("atalho"), disk.outside("nao-existe")]),
            std::slice::from_ref(&disk.session)
        );
        // Claude Code's temporary folder is always asked for, there or not.
        let all = roots(&disk.session, std::slice::from_ref(&disk.beside));
        assert_eq!(all[..2], [disk.session.clone(), disk.beside.clone()]);
        assert!(all.len() <= 3, "{all:?}");
        assert!(all.iter().all(|folder| Path::new(folder).is_absolute()));
    }
}
