//! The window says, before the click, that a path is a picture the column may show ("ver"), and
//! the shell decides and reads it: both by the list of pictures. One list in the core
//! (`picture::PICTURES`) and its copy in the window (`PICTURES` in `src/lib/picture.ts`) say the same.

use std::fs;
use std::path::Path;

use argos_core::picture::PICTURES;

#[test]
fn the_windows_pictures_are_the_cores() {
    // Mutation: a kind in one list only -> the button says "ver" and the shell refuses the file,
    // or the page names a kind the first bytes were never checked for.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/picture.ts");
    let text = fs::read_to_string(&source).unwrap();
    let list = text
        .split("export const PICTURES: Record<string, string> = {")
        .nth(1)
        .and_then(|rest| rest.split("};").next())
        .expect("PICTURES in picture.ts is an object of extension: 'kind'");
    let mut window: Vec<(String, String)> = list
        .lines()
        .filter_map(|line| line.trim().trim_end_matches(',').split_once(": "))
        .map(|(extension, kind)| (extension.to_string(), kind.trim_matches('\'').to_string()))
        .collect();
    let mut core: Vec<(String, String)> = PICTURES
        .iter()
        .map(|(extension, kind)| (extension.to_string(), kind.to_string()))
        .collect();
    window.sort_unstable();
    core.sort_unstable();
    assert_eq!(window, core);
    assert!(!core.is_empty());
}
