//! The window says, before the click, whether an `open` in an answer opens its target or only shows
//! it in the Finder, and the shell decides: both by the list of documents. One list in the core
//! (`link::DOCUMENTS`) and its copy in the window (`DOCUMENTS` in `src/lib/shell.ts`) say the same.

use std::fs;
use std::path::Path;

use argos_core::link::DOCUMENTS;

#[test]
fn the_windows_documents_are_the_cores() {
    // Mutation: an extension in one list only -> the button says "abrir" and the file is only
    // shown, or says "Finder" and the file opens.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/shell.ts");
    let text = fs::read_to_string(&source).unwrap();
    let list = text
        .split("export const DOCUMENTS = new Set(")
        .nth(1)
        .and_then(|rest| rest.split(".split(' ')").next())
        .expect("DOCUMENTS in shell.ts is a Set of a string split by spaces");
    let mut window: Vec<&str> = list
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut core = DOCUMENTS.to_vec();
    window.sort_unstable();
    core.sort_unstable();
    assert_eq!(window, core);
}
