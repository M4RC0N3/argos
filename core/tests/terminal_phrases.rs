//! The phrases the window compares with what argosd answers, or says as argosd says them (the
//! plan's fixed phrases: `BUSY`, `STARTING`, `NOT_THE_WINDOW`, `RUNNING`), have a copy in the window,
//! in `src/lib/shell.ts`, each written as `export const <NAME> = '<phrase>';` under the window's name
//! for it: `TERMINAL_BUSY` for `BUSY`, `TERMINAL_STARTING` for `STARTING`, the core's name for the
//! other two. Each copy says what the core says: a phrase changed on one side only makes the
//! window take argosd's refusal for some other one. The ceiling of a command the window takes to
//! the column terminal is a copy too, written `const PLACE_MAX = <n>;`, and it is the core's
//! `PLACE_MAX`.

use std::fs;
use std::path::Path;

use argos_core::terminal::{BUSY, NOT_THE_WINDOW, PLACE_MAX, RUNNING, STARTING};

/// The window's name for each phrase, and the core's phrase.
const PHRASES: &[(&str, &str)] = &[
    ("RUNNING", RUNNING),
    ("TERMINAL_BUSY", BUSY),
    ("TERMINAL_STARTING", STARTING),
    ("NOT_THE_WINDOW", NOT_THE_WINDOW),
];

/// `src/lib/shell.ts`, as the window has it.
fn shell_ts() -> String {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/shell.ts");
    fs::read_to_string(&source).unwrap()
}

/// The phrase `shell.ts` gives `name`.
fn windows(text: &str, name: &str) -> String {
    let start = format!("export const {name} = '");
    let rest = text
        .split(start.as_str())
        .nth(1)
        .unwrap_or_else(|| panic!("{name} in shell.ts is `export const {name} = '…';`"));
    rest.split("';").next().unwrap_or_default().to_string()
}

#[test]
fn the_windows_phrases_are_the_cores() {
    // Mutation: a phrase reworded on one side. RUNNING -> Tirar do trilho shows argosd's refusal
    // under the row and never asks him whether to stop the command. NOT_THE_WINDOW -> the pane
    // shows argosd's refusal instead of telling him to reopen the window, and each key of his asks
    // again. TERMINAL_BUSY -> a second take of a row says what argosd never says for a shell that
    // is not at its prompt. TERMINAL_STARTING -> a card says "recusado" for a shell that is only
    // still opening, where a later click would place the line.
    let text = shell_ts();
    for (name, core) in PHRASES {
        assert_eq!(windows(&text, name), *core, "{name}");
    }
}

#[test]
fn the_windows_ceiling_is_the_cores() {
    // Mutation: the ceiling changed on one side -> the window offers a command argosd refuses as
    // too long, or hides the button for one argosd would place. The `;` keeps 2000 from matching
    // 20000.
    let line = format!("const PLACE_MAX = {PLACE_MAX};");
    assert!(shell_ts().contains(&line), "shell.ts has `{line}`");
}
