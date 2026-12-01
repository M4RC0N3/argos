//! AGENTS.md stays a small core that points to topic files read on demand.
//!
//! Every session and subagent opened in this repository loads AGENTS.md whole, on every request.
//! The core keeps what every task here needs; each topic file under `docs/agentes/` holds the rules
//! of one area, named by one pointer line in the core ("Leia `docs/agentes/<topic>.md` antes de
//! mexer em ..."). The pointer is plain text, never an `@` import: an import would load the topic
//! file with the core and undo the cut.

use std::fs;
use std::path::{Path, PathBuf};

/// The core's ceiling, in characters (not bytes: the rules are in Portuguese).
const CORE_MAX_CHARS: usize = 25_000;

/// Where a pointer's path starts, inside the backticks.
const TOPICS_DIR: &str = "docs/agentes/";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn core() -> String {
    fs::read_to_string(root().join("AGENTS.md")).expect("AGENTS.md at the repository's root")
}

/// Each topic file as (`docs/agentes/<name>.md`, text), by name.
fn topics() -> Vec<(String, String)> {
    let dir = root().join(TOPICS_DIR);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, String)> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (
                format!("{TOPICS_DIR}{name}"),
                fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    found.sort();
    found
}

/// The topic paths the core names in backticks, `docs/agentes/<name>.md`.
fn pointers(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let needle = format!("`{TOPICS_DIR}");
    let mut rest = text;
    while let Some(at) = rest.find(&needle) {
        let after = &rest[at + 1..];
        let end = after.find('`').unwrap_or(after.len());
        found.push(after[..end].to_string());
        rest = &after[end..];
    }
    found.sort();
    found.dedup();
    found
}

#[test]
fn every_pointer_resolves_and_every_topic_is_named() {
    let core = core();
    // A pointer line ("Leia `<path>` antes de ...") sends a rule only to a file right under
    // docs/agentes/: the gate that tells agent instructions apart counts that folder and no other.
    let astray: Vec<&str> = core
        .lines()
        .filter_map(|l| {
            l.trim_start_matches("- ")
                .strip_prefix("Leia `")
                .and_then(|r| r.split('`').next())
        })
        .filter(|p| {
            let name = p.strip_prefix(TOPICS_DIR).unwrap_or("");
            name.strip_suffix(".md").is_none_or(|n| {
                n.is_empty()
                    || !n
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            })
        })
        .collect();
    assert!(
        astray.is_empty(),
        "pointers to a file outside docs/agentes/<topic>.md: {astray:?}"
    );
    let named = pointers(&core);
    assert!(!named.is_empty(), "AGENTS.md names no topic file");
    let missing: Vec<&String> = named
        .iter()
        .filter(|p| !root().join(p.as_str()).is_file())
        .collect();
    assert!(
        missing.is_empty(),
        "AGENTS.md points to topic files that do not exist: {missing:?}"
    );
    let unnamed: Vec<String> = topics()
        .into_iter()
        .map(|(n, _)| n)
        .filter(|n| !named.contains(n))
        .collect();
    assert!(
        unnamed.is_empty(),
        "topic files no pointer in AGENTS.md names: {unnamed:?}"
    );
    // Relative, ./, ~ or absolute: an `@` before the path would load the topic with the core.
    let imports: Vec<&str> = core
        .lines()
        .filter(|l| {
            l.split_whitespace()
                .any(|w| w.trim_start_matches('`').starts_with('@') && w.contains(TOPICS_DIR))
        })
        .collect();
    assert!(
        imports.is_empty(),
        "an @ import loads the topic file with the core: {imports:?}"
    );
}

#[test]
fn the_core_stays_small() {
    let size = core().chars().count();
    assert!(
        size < CORE_MAX_CHARS,
        "AGENTS.md has {size} chars (limit {CORE_MAX_CHARS}): move the rules of one area to a \
         topic file under docs/agentes/ and leave a pointer line"
    );
}
