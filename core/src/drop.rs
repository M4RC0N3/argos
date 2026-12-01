//! What a file dropped on the window becomes before it is pasted. A file the system only staged for
//! the drag, as the screenshot thumbnail does in `TemporaryItems`, may be gone by the time Claude
//! Code reads it: the window copies it to `~/.argos/drops/` and pastes the copy. Copies older than
//! a week go when the window opens.

use std::path::{Component, Path};

/// The folder under the argos home where dropped copies live.
pub const DROPS: &str = "drops";
/// The diagnostic line of each drag goes here, beside the copies: kinds and counts, never a name.
pub const DROP_LOG: &str = "drops.log";
/// Past this size the log starts over: it serves the last drags, not a history.
pub const DROP_LOG_MAX: u64 = 64 * 1024;
/// A copy older than this is removed when the window opens.
pub const KEEP_SECS: u64 = 7 * 24 * 60 * 60;

/// Whether `path` is a file the system staged for a drag and may take back: anything in the user's
/// temporary folder, or under a `TemporaryItems` folder anywhere.
pub fn is_staged(path: &Path, temp_dir: &Path) -> bool {
    let staged_folder = path
        .components()
        .any(|c| matches!(c, Component::Normal(name) if name == "TemporaryItems"));
    let private = Path::new("/private").join(temp_dir.strip_prefix("/").unwrap_or(temp_dir));
    let in_temp = !temp_dir.as_os_str().is_empty()
        && (path.starts_with(temp_dir) || path.starts_with(&private));
    staged_folder || in_temp
}

/// The name of the copy: the original name after a stamp, so two drops of the same name never
/// meet and Claude Code still sees the extension.
pub fn copy_name(file_name: &str, stamp_ms: u128) -> String {
    format!("{stamp_ms}-{file_name}")
}

/// Whether a copy last changed at `modified` is past keeping at `now` (both in seconds).
pub fn expired(modified: u64, now: u64) -> bool {
    now.saturating_sub(modified) > KEEP_SECS
}

/// How a drop ended in the shell, counted: the files it brought, how many were staged, how many of
/// those were copied, and how many were already gone.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Received {
    pub files: usize,
    pub staged: usize,
    pub copied: usize,
    pub missing: usize,
}

/// One line of the drop log.
pub fn log_line(now: u64, event: &str, received: Option<Received>) -> String {
    match received {
        Some(r) => format!(
            "{now} {event} files={} staged={} copied={} missing={}\n",
            r.files, r.staged, r.copied, r.missing
        ),
        None => format!("{now} {event}\n"),
    }
}

/// What the page may say happened to a drop, in the log: anything else is refused.
pub fn page_outcome(what: &str) -> Option<&'static str> {
    ["pasted", "refused", "blocked", "empty"]
        .into_iter()
        .find(|w| *w == what)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMP: &str = "/var/folders/yy/jp01z9wn1zl6d_qzyyb5z5v40000gn/T/";

    #[test]
    fn the_screenshot_thumbnail_is_staged() {
        let shot = Path::new(
            "/var/folders/yy/jp01z9wn1zl6d_qzyyb5z5v40000gn/T/TemporaryItems/NSIRD_screencaptureui_pni4tt/Screenshot 2026-11-02 at 11.39.08.png",
        );
        assert!(is_staged(shot, Path::new(TEMP)));
    }

    #[test]
    fn the_same_folder_by_its_private_name_is_staged() {
        let shot = Path::new("/private/var/folders/yy/jp01z9wn1zl6d_qzyyb5z5v40000gn/T/x.png");
        assert!(is_staged(shot, Path::new(TEMP)));
    }

    #[test]
    fn a_temporary_items_folder_is_staged_even_out_of_the_known_temp() {
        let shot = Path::new("/private/var/folders/aa/bb/T/TemporaryItems/NSIRD_x/a.png");
        assert!(is_staged(shot, Path::new("")));
    }

    #[test]
    fn a_file_of_his_is_not_staged() {
        assert!(!is_staged(
            Path::new("/Users/v/Desktop/a.png"),
            Path::new(TEMP)
        ));
        assert!(!is_staged(
            Path::new("/Users/v/TemporaryItemsX/a.png"),
            Path::new(TEMP)
        ));
    }

    #[test]
    fn a_sibling_of_the_temp_folder_is_not_staged() {
        let sibling = Path::new("/var/folders/yy/jp01z9wn1zl6d_qzyyb5z5v40000gn/C/a.png");
        assert!(!is_staged(sibling, Path::new(TEMP)));
    }

    #[test]
    fn an_empty_temp_folder_stages_nothing_by_itself() {
        assert!(!is_staged(Path::new("/Users/v/a.png"), Path::new("")));
    }

    #[test]
    fn the_copy_keeps_the_name_after_a_stamp() {
        assert_eq!(copy_name("Screenshot 1.png", 42), "42-Screenshot 1.png");
    }

    #[test]
    fn a_copy_is_kept_for_a_week() {
        assert!(!expired(100, 100 + KEEP_SECS));
        assert!(expired(100, 101 + KEEP_SECS));
        assert!(!expired(200, 100));
    }

    #[test]
    fn the_log_says_counts_and_never_a_name() {
        let r = Received {
            files: 1,
            staged: 1,
            copied: 1,
            missing: 0,
        };
        assert_eq!(
            log_line(7, "drop", Some(r)),
            "7 drop files=1 staged=1 copied=1 missing=0\n"
        );
        assert_eq!(log_line(8, "enter", None), "8 enter\n");
    }

    #[test]
    fn the_page_says_only_known_outcomes() {
        assert_eq!(page_outcome("pasted"), Some("pasted"));
        assert_eq!(page_outcome("../etc"), None);
    }
}
