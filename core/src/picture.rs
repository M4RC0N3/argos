//! A picture an answer names, drawn by the window in a tab of the reading column (his idea of
//! 23/11: "quão dificil é renderizar a imagem direto aqui no terminal?"; his yes to the first slice
//! fixed the scope). Only a file on disk, never an address: the page's own rule (`img-src 'self'
//! data:`) asks the network for no image, and nothing here yields a picture for a link that is not
//! a path. Only inside the session's folders (its own and the ones it was given beyond it) and
//! Claude Code's temporary folder, by the file a link leads to. Only the kinds listed, by the
//! extension and by the first bytes, and up to `PICTURE_MAX`. A drawing (`svg`) is out on purpose.
//! The rules live here; the shell reads the disk and hands the bytes to the page.

use crate::link::{Link, OnDisk, missing, resolve};

/// The pictures the column shows, by the extension in lower case, and what each is to the page.
/// The window knows the same list before the click (`PICTURES` in `src/lib/picture.ts`, held equal
/// by `core/tests/pictures.rs`).
pub const PICTURES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
];

/// The most bytes of a picture the shell hands to the page.
pub const PICTURE_MAX: u64 = 10 * 1024 * 1024;

/// The picture is in no folder of the session, nor in Claude Code's temporary one.
pub const OUTSIDE: &str = "A imagem está fora das pastas desta sessão.";

/// The file has more than `PICTURE_MAX` bytes.
pub const TOO_BIG: &str = "A imagem passa de 10 MB.";

/// The most pixels of a picture the column shows: what weighs on the window is the picture open,
/// four bytes a pixel, not the file (a flat PNG of 12,000 × 12,000 is under 1 MB on disk and 576 MB
/// open). An 8K screen capture is 33 million.
pub const PIXELS_MAX: u64 = 40_000_000;

/// A picture whose header says more than `PIXELS_MAX` pixels.
pub fn too_many_pixels(width: u32, height: u32) -> String {
    format!("A imagem tem pixels demais para a coluna: {width} × {height}.")
}

/// The width and the height a picture's header says, by its kind, read without opening the
/// picture; none for a header cut short, one that is not its kind's, or one that says no size.
pub fn pixels(mime: &str, bytes: &[u8]) -> Option<(u32, u32)> {
    let (width, height) = match mime {
        "image/png" => png_pixels(bytes),
        "image/jpeg" => jpeg_pixels(bytes),
        "image/gif" => gif_pixels(bytes),
        "image/webp" => webp_pixels(bytes),
        _ => None,
    }?;
    (width > 0 && height > 0).then_some((width, height))
}

/// `count` bytes at `at`, most significant first (`big`) or last, as a number; none past the end.
fn number(bytes: &[u8], at: usize, count: usize, big: bool) -> Option<u32> {
    let part = bytes.get(at..at.checked_add(count)?)?;
    let fold = |n: u32, byte: &u8| (n << 8) | u32::from(*byte);
    Some(if big {
        part.iter().fold(0, fold)
    } else {
        part.iter().rev().fold(0, fold)
    })
}

/// A PNG's first chunk is its header, 13 bytes long, and opens with the width and the height.
fn png_pixels(bytes: &[u8]) -> Option<(u32, u32)> {
    (bytes.get(8..16)? == b"\0\0\0\rIHDR").then_some(())?;
    Some((number(bytes, 16, 4, true)?, number(bytes, 20, 4, true)?))
}

/// A JPEG says its size in its frame, after any number of other segments: the first frame is the
/// one a reader takes. Data that begins before a frame said a size is no picture to measure.
fn jpeg_pixels(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        match *bytes.get(at + 1)? {
            // A fill byte before a marker.
            0xff => at += 1,
            // Markers with nothing after them.
            0x01 | 0xd0..=0xd8 => at += 2,
            // The data, or the end, with no frame before it.
            0xd9 | 0xda => return None,
            // A stuffed byte and the reserved codes are no segments: nothing after them is a
            // length to skip by, and a frame could hide inside it.
            0x00 | 0x02..=0xbf => return None,
            // A frame, of any kind of coding. 0xc4, 0xc8 and 0xcc are tables, not frames.
            kind @ 0xc0..=0xcf if !matches!(kind, 0xc4 | 0xc8 | 0xcc) => {
                return Some((
                    number(bytes, at + 7, 2, true)?,
                    number(bytes, at + 5, 2, true)?,
                ));
            }
            // Any other segment says its own length, the two bytes of the length included.
            _ => {
                let length = number(bytes, at + 2, 2, true)? as usize;
                if length < 2 {
                    return None;
                }
                at += 2 + length;
            }
        }
    }
}

/// A GIF says a screen, and a reader grows the screen to the file's first picture when that one is
/// larger: both are read, past the color table and any extension, and the larger of each counts.
fn gif_pixels(bytes: &[u8]) -> Option<(u32, u32)> {
    let screen = (number(bytes, 6, 2, false)?, number(bytes, 8, 2, false)?);
    let flags = *bytes.get(10)?;
    let table = if flags & 0x80 == 0 {
        0
    } else {
        3usize << ((flags & 7) + 1)
    };
    let mut at = 13 + table;
    loop {
        match *bytes.get(at)? {
            // The first picture: its place (4 bytes), then its width and its height.
            0x2c => {
                let first = (
                    number(bytes, at + 5, 2, false)?,
                    number(bytes, at + 7, 2, false)?,
                );
                return Some((screen.0.max(first.0), screen.1.max(first.1)));
            }
            // An extension: its label, then blocks that each say their length, to an empty one.
            0x21 => {
                at += 2;
                loop {
                    let length = *bytes.get(at)? as usize;
                    at += 1 + length;
                    if length == 0 {
                        break;
                    }
                }
            }
            // The end with no picture, or anything else.
            _ => return None,
        }
    }
}

/// A WebP says its size in its first chunk, in one of three ways: the canvas of the extended
/// header (24 bits each, less one), the frame of the lossy kind (14 bits each, after its start
/// code) or the packed sizes of the lossless kind (14 bits each, less one, after its mark).
fn webp_pixels(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.get(12..16)? {
        b"VP8X" => Some((
            number(bytes, 24, 3, false)? + 1,
            number(bytes, 27, 3, false)? + 1,
        )),
        b"VP8 " => {
            (bytes.get(23..26)? == b"\x9d\x01\x2a").then_some(())?;
            Some((
                number(bytes, 26, 2, false)? & 0x3fff,
                number(bytes, 28, 2, false)? & 0x3fff,
            ))
        }
        b"VP8L" => {
            (*bytes.get(20)? == 0x2f).then_some(())?;
            let packed = number(bytes, 21, 4, false)?;
            Some(((packed & 0x3fff) + 1, ((packed >> 14) & 0x3fff) + 1))
        }
        _ => None,
    }
}

/// A file of no kind the column shows, or no file at all.
pub fn not_picture(path: &str) -> String {
    format!("A coluna não mostra este arquivo como imagem: {path}")
}

/// A file whose first bytes are not of the kind its name says.
pub fn not_its_kind(path: &str) -> String {
    format!("O arquivo não é a imagem que o nome diz: {path}")
}

/// What a picture is to the page, by the extension of the path's last part; none for anything else.
pub fn mime(path: &str) -> Option<&'static str> {
    let name = path.rsplit('/').next().unwrap_or_default();
    let (stem, extension) = name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    PICTURES
        .iter()
        .find(|(known, _)| !stem.is_empty() && *known == extension)
        .map(|(_, kind)| *kind)
}

/// Where Claude Code keeps what its sessions write aside, for the user of this `uid`.
pub fn temp_folder(uid: u32) -> String {
    format!("/tmp/claude-{uid}")
}

/// The folders a session's pictures may be in, as they were asked: its own, the ones it was given
/// beyond it and Claude Code's temporary one. Only whole paths, and never the disk's root.
pub fn folders(cwd: &str, extra: &[String], uid: u32) -> Vec<String> {
    let temp = temp_folder(uid);
    std::iter::once(cwd)
        .chain(extra.iter().map(String::as_str))
        .chain(std::iter::once(temp.as_str()))
        .filter(|folder| folder.starts_with('/') && !folder.trim_end_matches('/').is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether a file is inside one of the folders. Both sides as they are on disk, every link
/// followed: the shell's to give.
pub fn within(real: &str, roots: &[String]) -> bool {
    roots.iter().any(|root| {
        let root = root.trim_end_matches('/');
        // By the path's parts, not by its text: a folder beside it with a longer name is another.
        !root.is_empty()
            && real
                .strip_prefix(root)
                .is_some_and(|rest| rest.len() > 1 && rest.starts_with('/'))
    })
}

/// Whether a file's first bytes are of the kind `mime` names.
pub fn is(mime: &str, head: &[u8]) -> bool {
    match mime {
        "image/png" => head.starts_with(b"\x89PNG\r\n\x1a\n"),
        "image/jpeg" => head.starts_with(b"\xff\xd8\xff"),
        "image/gif" => head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a"),
        "image/webp" => head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP".as_slice()),
        _ => false,
    }
}

/// The picture a link shows in the column, by the file it leads to: `Ok` with that file, or the
/// phrase that says why not. None for a link that is not a picture's: where it goes is
/// `link::target`'s to say. A Cmd+click on a path (`Link::Path`) only takes a picture inside the
/// folders, and anything else goes where it went before; the "ver" of a picture alone on its row
/// (`Link::Picture`) always answers.
pub fn shown(
    link: &Link,
    cwd: &str,
    home: &str,
    roots: &[String],
    look: impl Fn(&str) -> Option<OnDisk>,
) -> Option<Result<String, String>> {
    match link {
        Link::Path { path: raw, .. } => {
            let disk = look(&resolve(raw, cwd, home))?;
            (!disk.folder && allowed(&disk.real, roots).is_ok()).then_some(Ok(disk.real))
        }
        Link::Picture { path: raw } => Some(match look(&resolve(raw, cwd, home)) {
            None => Err(missing(raw)),
            Some(disk) if disk.folder || mime(&disk.real).is_none() => Err(not_picture(raw)),
            Some(disk) => allowed(&disk.real, roots).map(|_| disk.real),
        }),
        Link::Url { .. } | Link::Reveal { .. } | Link::Open { .. } => None,
    }
}

/// Before the file is opened: what it is to the page, when the column may show it.
pub fn allowed(real: &str, roots: &[String]) -> Result<&'static str, String> {
    let kind = mime(real).ok_or_else(|| not_picture(real))?;
    if within(real, roots) {
        Ok(kind)
    } else {
        Err(OUTSIDE.into())
    }
}

/// After the file is read: its size, its first bytes and the pixels its header says are a
/// picture's of the kind its name says, one the window can hold open. A header that says no size
/// (cut short, or not its kind's) is no picture of that kind.
pub fn sound(mime: &str, real: &str, len: u64, bytes: &[u8]) -> Result<(), String> {
    if len > PICTURE_MAX {
        return Err(TOO_BIG.into());
    }
    if !is(mime, bytes) {
        return Err(not_its_kind(real));
    }
    let (width, height) = pixels(mime, bytes).ok_or_else(|| not_its_kind(real))?;
    // In 64 bits: the largest sizes a header can say never wrap around to a small number.
    if u64::from(width) * u64::from(height) > PIXELS_MAX {
        return Err(too_many_pixels(width, height));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "/Users/vm";
    const CWD: &str = "/Users/vm/workspace/apps/loja";

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    /// The start of a PNG that says this size: the signature and the header chunk.
    fn png(width: u32, height: u32) -> Vec<u8> {
        [
            PNG,
            &width.to_be_bytes(),
            &height.to_be_bytes(),
            &[8, 6, 0, 0, 0],
        ]
        .concat()
    }

    /// The start of a JPEG that says this size: an application segment, then the frame (`kind`:
    /// 0xc0 baseline, 0xc2 progressive).
    fn jpeg(kind: u8, width: u16, height: u16) -> Vec<u8> {
        [
            b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0".as_slice(),
            &[0xff, kind, 0, 17, 8],
            &height.to_be_bytes(),
            &width.to_be_bytes(),
            &[3],
        ]
        .concat()
    }

    /// The start of a GIF: the screen it says, an extension, and its first picture.
    fn gif(screen: (u16, u16), first: (u16, u16)) -> Vec<u8> {
        [
            b"GIF89a".as_slice(),
            &screen.0.to_le_bytes(),
            &screen.1.to_le_bytes(),
            &[0, 0, 0],
            &[0x21, 0xf9, 4, 0, 0, 0, 0, 0],
            &[0x2c, 0, 0, 0, 0],
            &first.0.to_le_bytes(),
            &first.1.to_le_bytes(),
            &[0],
        ]
        .concat()
    }

    /// The start of a WebP with the extended header, which says the canvas.
    fn webp(width: u32, height: u32) -> Vec<u8> {
        [
            b"RIFF\x1e\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".as_slice(),
            &(width - 1).to_le_bytes()[..3],
            &(height - 1).to_le_bytes()[..3],
        ]
        .concat()
    }
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF";
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0";
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 ";

    fn roots() -> Vec<String> {
        vec![CWD.into(), "/private/tmp/claude-501".into()]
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

    fn picture(p: &str) -> Link {
        Link::Picture { path: p.into() }
    }

    #[test]
    fn a_picture_is_known_by_the_extension_of_its_last_part() {
        assert_eq!(mime("/a/tela.png"), Some("image/png"));
        assert_eq!(mime("/a/foto.jpg"), Some("image/jpeg"));
        assert_eq!(mime("/a/foto.jpeg"), Some("image/jpeg"));
        assert_eq!(mime("/a/anim.gif"), Some("image/gif"));
        assert_eq!(mime("/a/arte.webp"), Some("image/webp"));
        assert_eq!(mime("/a/TELA.PNG"), Some("image/png"));
        // His yes left the drawing out: it may carry what runs.
        assert_eq!(mime("/a/logo.svg"), None);
        assert_eq!(mime("/a/relatorio.pdf"), None);
        assert_eq!(mime("/a/tela"), None);
        // Mutation: the extension read anywhere in the path -> a folder's name makes a picture.
        assert_eq!(mime("/a/fotos.png/leia"), None);
        assert_eq!(mime("/a/.png"), None);
    }

    #[test]
    fn the_folders_are_the_sessions_and_claude_codes_temporary_one() {
        assert_eq!(temp_folder(501), "/tmp/claude-501");
        assert_eq!(
            folders(CWD, &["/Users/vm/outra".into()], 501),
            [CWD, "/Users/vm/outra", "/tmp/claude-501"]
        );
        // Mutation: any folder taken as asked -> a relative one, or the disk's root, opens it all.
        assert_eq!(
            folders("/", &["fotos".into(), String::new()], 7),
            ["/tmp/claude-7"]
        );
    }

    #[test]
    fn a_file_is_within_a_folder_only_under_it() {
        let roots = roots();
        assert!(within(&format!("{CWD}/docs/tela.png"), &roots));
        assert!(within("/private/tmp/claude-501/amostra.png", &roots));
        assert!(within(
            "/a/b/c.png",
            &["/x".to_string(), "/a/b/".to_string()]
        ));
        // Mutation: a prefix of the text, not of the path -> a folder beside it with a longer name.
        assert!(!within("/Users/vm/workspace/apps/loja-2/tela.png", &roots));
        assert!(!within("/Users/vm/Pictures/tela.png", &roots));
        assert!(!within("/private/tmp/claude-502/amostra.png", &roots));
        assert!(!within(CWD, &roots));
        assert!(!within(&format!("{CWD}/tela.png"), &[]));
        // The disk's root is never a folder of pictures.
        assert!(!within("/etc/tela.png", &["/".to_string()]));
    }

    #[test]
    fn the_first_bytes_say_the_kind() {
        assert!(is("image/png", PNG));
        assert!(is("image/jpeg", JPEG));
        assert!(is("image/gif", GIF));
        assert!(is("image/gif", b"GIF87a\x01\0"));
        assert!(is("image/webp", WEBP));
        // Mutation: any picture's bytes for any name -> a JPEG named .png goes as a PNG.
        assert!(!is("image/png", JPEG));
        assert!(!is("image/jpeg", PNG));
        assert!(!is("image/png", b"#!/bin/sh\nrm -rf ~\n"));
        assert!(!is("image/png", b"\x89PNG"));
        assert!(!is("image/png", b""));
        // A RIFF that is a sound, not a picture.
        assert!(!is("image/webp", b"RIFF\x24\0\0\0WAVEfmt "));
        assert!(!is("image/svg+xml", b"<svg xmlns"));
    }

    #[test]
    fn a_cmd_click_on_a_picture_of_the_session_goes_to_the_column() {
        let roots = roots();
        assert_eq!(
            shown(&path("docs/tela.png"), CWD, HOME, &roots, file),
            Some(Ok(format!("{CWD}/docs/tela.png")))
        );
        assert_eq!(
            shown(
                &path("/private/tmp/claude-501/amostra.png"),
                CWD,
                HOME,
                &roots,
                file
            ),
            Some(Ok("/private/tmp/claude-501/amostra.png".into()))
        );
    }

    #[test]
    fn a_cmd_click_on_anything_else_goes_where_it_went_before() {
        let roots = roots();
        // Outside the folders: the editor's, as before.
        assert_eq!(
            shown(&path("~/Pictures/tela.png"), CWD, HOME, &roots, file),
            None
        );
        assert_eq!(shown(&path("src/app.rs"), CWD, HOME, &roots, file), None);
        assert_eq!(shown(&path("logo.svg"), CWD, HOME, &roots, file), None);
        // Nothing on disk: `link::target` says so.
        assert_eq!(shown(&path("tela.png"), CWD, HOME, &roots, |_| None), None);
        // A folder with a picture's name.
        let folder = |p: &str| {
            Some(OnDisk {
                folder: true,
                executable: false,
                real: p.into(),
            })
        };
        assert_eq!(shown(&path("tela.png"), CWD, HOME, &roots, folder), None);
    }

    #[test]
    fn the_file_a_link_leads_to_decides_not_the_name_asked() {
        let roots = roots();
        let leads_to = |real: &'static str| {
            move |_: &str| {
                Some(OnDisk {
                    folder: false,
                    executable: false,
                    real: real.into(),
                })
            }
        };
        // Mutation: the asked path checked against the folders -> a link inside the session's
        // folder shows a file from anywhere on the disk.
        let outside = leads_to("/Users/vm/Pictures/privada.png");
        assert_eq!(shown(&path("atalho.png"), CWD, HOME, &roots, outside), None);
        assert_eq!(
            shown(&picture("atalho.png"), CWD, HOME, &roots, outside),
            Some(Err(OUTSIDE.into()))
        );
        // A link named as a picture that leads to something else.
        let other = leads_to("/Users/vm/workspace/apps/loja/senhas.txt");
        assert_eq!(shown(&path("atalho.png"), CWD, HOME, &roots, other), None);
        assert_eq!(
            shown(&picture("atalho.png"), CWD, HOME, &roots, other),
            Some(Err(not_picture("atalho.png")))
        );
        // And the file it leads to is the one the column gets.
        let inside = leads_to("/private/tmp/claude-501/amostra.png");
        assert_eq!(
            shown(
                &picture("/tmp/claude-501/amostra.png"),
                CWD,
                HOME,
                &roots,
                inside
            ),
            Some(Ok("/private/tmp/claude-501/amostra.png".into()))
        );
    }

    #[test]
    fn the_ver_of_a_picture_always_answers() {
        let roots = roots();
        assert_eq!(
            shown(&picture("docs/tela.png"), CWD, HOME, &roots, file),
            Some(Ok(format!("{CWD}/docs/tela.png")))
        );
        assert_eq!(
            shown(&picture("~/Pictures/tela.png"), CWD, HOME, &roots, file),
            Some(Err(OUTSIDE.into()))
        );
        assert_eq!(
            shown(&picture("docs/nada.png"), CWD, HOME, &roots, |_| None),
            Some(Err(missing("docs/nada.png")))
        );
        assert_eq!(
            shown(&picture("docs/logo.svg"), CWD, HOME, &roots, file),
            Some(Err(not_picture("docs/logo.svg")))
        );
        // With no folder known, nothing is inside.
        assert_eq!(
            shown(&picture("docs/tela.png"), CWD, HOME, &[], file),
            Some(Err(OUTSIDE.into()))
        );
    }

    #[test]
    fn no_address_is_ever_a_picture() {
        let roots = roots();
        // Mutation: an address read as a path -> the page is told to show what only the network has.
        for link in [
            Link::Url {
                url: "https://exemplo.test/tela.png".into(),
            },
            Link::Url {
                url: "file:///private/tmp/claude-501/amostra.png".into(),
            },
            Link::Open {
                target: "/private/tmp/claude-501/amostra.png".into(),
            },
            Link::Reveal {
                path: "/private/tmp/claude-501/amostra.png".into(),
            },
        ] {
            assert_eq!(shown(&link, CWD, HOME, &roots, file), None, "{link:?}");
        }
        // A "ver" of an address is a path nobody has on disk.
        assert_eq!(
            shown(
                &picture("https://exemplo.test/tela.png"),
                CWD,
                HOME,
                &roots,
                |_| None
            ),
            Some(Err(missing("https://exemplo.test/tela.png")))
        );
    }

    #[test]
    fn before_it_is_opened_a_file_is_a_picture_of_the_folders() {
        let roots = roots();
        assert_eq!(
            allowed("/private/tmp/claude-501/amostra.png", &roots),
            Ok("image/png")
        );
        assert_eq!(
            allowed("/private/tmp/claude-501/notas.txt", &roots),
            Err(not_picture("/private/tmp/claude-501/notas.txt"))
        );
        assert_eq!(
            allowed("/Users/vm/Pictures/tela.png", &roots),
            Err(OUTSIDE.into())
        );
    }

    #[test]
    fn the_header_says_how_many_pixels_a_picture_has() {
        assert_eq!(pixels("image/png", &png(5120, 2880)), Some((5120, 2880)));
        assert_eq!(
            pixels("image/jpeg", &jpeg(0xc0, 4032, 3024)),
            Some((4032, 3024))
        );
        assert_eq!(
            pixels("image/jpeg", &jpeg(0xc2, 4032, 3024)),
            Some((4032, 3024))
        );
        assert_eq!(
            pixels("image/gif", &gif((640, 480), (640, 480))),
            Some((640, 480))
        );
        assert_eq!(pixels("image/webp", &webp(1920, 1080)), Some((1920, 1080)));
        // The two older kinds of WebP: lossy, then lossless (14 bits each, less one).
        assert_eq!(
            pixels(
                "image/webp",
                b"RIFF\x1e\0\0\0WEBPVP8 \x0a\0\0\0\0\0\0\x9d\x01\x2a\x80\x07\x38\x04"
            ),
            Some((1920, 1080))
        );
        let bits: u32 = (1920 - 1) | ((1080 - 1) << 14);
        let lossless = [
            b"RIFF\x1e\0\0\0WEBPVP8L\x0a\0\0\0\x2f".as_slice(),
            &bits.to_le_bytes(),
        ]
        .concat();
        assert_eq!(pixels("image/webp", &lossless), Some((1920, 1080)));
    }

    #[test]
    fn a_header_cut_short_says_no_size() {
        // Mutation: a missing byte read as zero -> a cut file says a small size and opens.
        // Each with the bytes up to the last one of its sizes: exactly those say the size.
        for (kind, whole, sized) in [
            ("image/png", png(800, 600), 24),
            ("image/jpeg", jpeg(0xc0, 800, 600), 29),
            ("image/webp", webp(800, 600), 30),
        ] {
            assert_eq!(pixels(kind, &whole[..sized]), Some((800, 600)), "{kind}");
            for cut in [sized - 1, sized / 2, 4, 0] {
                assert_eq!(pixels(kind, &whole[..cut]), None, "{kind} cut at {cut}");
            }
        }
        // A GIF says its size only with its first picture: its last byte is past the sizes.
        let whole = gif((800, 600), (800, 600));
        for cut in [whole.len() - 2, 12, 6, 0] {
            assert_eq!(pixels("image/gif", &whole[..cut]), None, "gif cut at {cut}");
        }
        // A JPEG whose data begins before any frame said a size.
        assert_eq!(
            pixels("image/jpeg", b"\xff\xd8\xff\xda\0\x08\x01\x01\0\0\x3f\0"),
            None
        );
    }

    #[test]
    fn a_header_that_lies_is_not_believed() {
        // A PNG whose first chunk is not the header chunk: the size a reader takes is elsewhere.
        let mut other = png(10, 10);
        other[12..16].copy_from_slice(b"tEXt");
        assert_eq!(pixels("image/png", &other), None);
        // No picture has no pixels.
        assert_eq!(pixels("image/png", &png(0, 600)), None);
        assert_eq!(pixels("image/jpeg", &jpeg(0xc0, 800, 0)), None);
        // Mutation: the screen a GIF says taken alone -> its first picture, which a reader grows
        // the screen to, opens at any size.
        assert_eq!(
            pixels("image/gif", &gif((1, 1), (12000, 12000))),
            Some((12000, 12000))
        );
        assert_eq!(
            pixels("image/gif", &gif((640, 480), (10, 10))),
            Some((640, 480))
        );
        // One kind's header under another kind's name.
        assert_eq!(pixels("image/png", &jpeg(0xc0, 10, 10)), None);
        assert_eq!(pixels("image/jpeg", &png(10, 10)), None);
        // A JPEG's table that only looks like a frame (0xc4) says no size.
        assert_eq!(pixels("image/jpeg", &jpeg(0xc4, 800, 600)), None);
    }

    #[test]
    fn a_jpeg_code_that_is_no_segment_hides_no_frame() {
        // The review of #101. A stuffed byte (`FF 00`) and the reserved codes (`FF 02` to
        // `FF BF`) are no segments with a length. Mutation: any code skipped by the length after
        // it -> a large frame sits inside that length, a small one after it is the one measured,
        // and a reader that goes on looking for a marker meets the large one first.
        let frame = |width: u16, height: u16| jpeg(0xc0, width, height)[20..].to_vec();
        let hidden = |code: u8| {
            [
                b"\xff\xd8".as_slice(),
                &[0xff, code, 0, 12],
                &frame(20000, 20000),
                &frame(100, 100),
            ]
            .concat()
        };
        for code in [0x00, 0x02, 0x4f, 0xbf] {
            assert_eq!(pixels("image/jpeg", &hidden(code)), None, "FF {code:02X}");
        }
        // A comment is a segment: what is inside it is its text, and the frame after it counts.
        assert_eq!(pixels("image/jpeg", &hidden(0xfe)), Some((100, 100)));
    }

    #[test]
    fn a_picture_with_too_many_pixels_shows_nothing() {
        let real = "/private/tmp/claude-501/amostra.png";
        // Mutation: only the file's bytes measured -> a flat picture of under 1 MB opens with
        // 576 MB in the window.
        assert_eq!(
            sound("image/png", real, 17_582, &png(12000, 12000)),
            Err("A imagem tem pixels demais para a coluna: 12000 × 12000.".into())
        );
        // A 5K and an 8K screen capture are pictures of every day.
        assert_eq!(sound("image/png", real, 4096, &png(5120, 2880)), Ok(()));
        assert_eq!(sound("image/png", real, 4096, &png(7680, 4320)), Ok(()));
        // To the pixel.
        assert_eq!(sound("image/png", real, 4096, &png(40_000_000, 1)), Ok(()));
        assert_eq!(
            sound("image/png", real, 4096, &png(40_000_001, 1)),
            Err(too_many_pixels(40_000_001, 1))
        );
        // Mutation: the product in 32 bits -> the largest sizes wrap around to a small number.
        assert_eq!(
            sound("image/png", real, 4096, &png(u32::MAX, u32::MAX)),
            Err(too_many_pixels(u32::MAX, u32::MAX))
        );
        assert_eq!(
            sound("image/png", real, 4096, &png(65_536, 65_536)),
            Err(too_many_pixels(65_536, 65_536))
        );
        // Each kind by its own header.
        assert_eq!(
            sound("image/jpeg", real, 4096, &jpeg(0xc0, 12000, 12000)),
            Err(too_many_pixels(12000, 12000))
        );
        assert_eq!(
            sound("image/gif", real, 4096, &gif((1, 1), (12000, 12000))),
            Err(too_many_pixels(12000, 12000))
        );
        assert_eq!(
            sound("image/webp", real, 4096, &webp(12000, 12000)),
            Err(too_many_pixels(12000, 12000))
        );
        // A header that says no size, cut or lying, is no picture of its kind.
        assert_eq!(
            sound("image/png", real, 4096, &png(800, 600)[..20]),
            Err(not_its_kind(real))
        );
        assert_eq!(sound("image/png", real, 4096, PNG), Err(not_its_kind(real)));
    }

    #[test]
    fn once_read_a_picture_has_its_size_and_its_first_bytes() {
        let real = "/private/tmp/claude-501/amostra.png";
        assert_eq!(sound("image/png", real, 4096, &png(800, 600)), Ok(()));
        assert_eq!(
            sound("image/png", real, PICTURE_MAX, &png(800, 600)),
            Ok(())
        );
        assert_eq!(
            sound("image/png", real, PICTURE_MAX + 1, &png(800, 600)),
            Err(TOO_BIG.into())
        );
        // A file with a picture's extension that is no picture.
        assert_eq!(
            sound("image/png", real, 19, b"#!/bin/sh\nrm -rf ~\n"),
            Err(not_its_kind(real))
        );
        assert_eq!(sound("image/png", real, 0, b""), Err(not_its_kind(real)));
    }

    #[test]
    fn the_window_asks_for_a_picture_by_its_own_kind_of_link() {
        let link: Link =
            serde_json::from_str(r#"{"kind":"picture","path":"docs/tela.png"}"#).unwrap();
        assert_eq!(link, picture("docs/tela.png"));
    }
}
