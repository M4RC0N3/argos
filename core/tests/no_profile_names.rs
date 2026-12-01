//! No program names a profile (spec perfis §2 and §13): the profiles are the ids of the perfis
//! table, and a third one made up tomorrow needs no line of code.
//!
//! The ids come from the table at run time, never from this file, so the repository names none of
//! them: `ARGOS_PROFILE_IDS` (ids separated by commas; in CI, the repository secret of that name),
//! else the first field of each line of `~/.config/perfis/raizes.tsv`. With neither, in CI the test
//! fails and says so, because checking only the default's id would pass a leak green; a pull
//! request from a fork, which GitHub gives no secret, and a clone with no table outside CI skip it,
//! with a line saying why. The rule itself is tested below on a made-up id.

use std::fs;
use std::path::Path;

/// The default profile's id, the one every table has.
const DEFAULT: &str = "workspace";

/// First fields of the table's lines that are no profile.
const NOT_A_PROFILE: [&str; 3] = ["padrao", "claude", "codex"];

/// The one fallback allowed to name a profile: the default's id for a line from a process older
/// than the profiles, and for a home with no perfis table, where the shell opens all in the default.
/// Also the default folder of `ARGOS_WORKSPACE`, which is a folder, not a profile.
const FALLBACKS: [&str; 3] = [
    "const WORKSPACE: &str",
    "export const DEFAULT_PROFILE =",
    "\"ARGOS_WORKSPACE\"",
];

/// The profile ids to look for, the default's first: from the variable when it says anything, else
/// from the table. `None` when neither is there (an unset CI secret arrives as an empty variable).
fn listed(var: Option<String>, table: Option<String>) -> Option<Vec<String>> {
    let text = match var.filter(|v| !v.trim().is_empty()) {
        Some(var) => var,
        None => table?
            .lines()
            .filter_map(|l| l.split('\t').next())
            .collect::<Vec<_>>()
            .join(","),
    };
    let mut ids = vec![DEFAULT.to_string()];
    for id in text.split(',').map(str::trim) {
        if !id.is_empty() && !NOT_A_PROFILE.contains(&id) && !ids.iter().any(|i| i == id) {
            ids.push(id.to_string());
        }
    }
    Some(ids)
}

/// A GitHub run for a pull request whose branch lives in another repository (a fork).
fn fork_pull_request(event_name: Option<String>, event: Option<String>) -> bool {
    if event_name.as_deref() != Some("pull_request") {
        return false;
    }
    let Some(event) = event.and_then(|e| serde_json::from_str::<serde_json::Value>(&e).ok()) else {
        return false;
    };
    let repo = |side: &str| {
        event["pull_request"][side]["repo"]["full_name"]
            .as_str()
            .map(str::to_owned)
    };
    repo("base").is_some() && repo("head") != repo("base")
}

/// What a run with no ids does: in CI it fails, so a missing secret never passes green; a pull
/// request from a fork (no secret to have) and a clone outside CI (no table to have) skip, saying so.
fn without_ids(ci: Option<String>, fork: bool) -> Result<&'static str, String> {
    if fork {
        return Ok("skipped: a pull request from a fork has no ARGOS_PROFILE_IDS secret");
    }
    if ci.is_some_and(|ci| !ci.is_empty() && ci != "false" && ci != "0") {
        return Err(format!(
            "no profile ids to look for: set ARGOS_PROFILE_IDS (ids separated by commas; in CI, the \
             repository secret of that name) or keep ~/.config/perfis/raizes.tsv. Checking only \
             `{DEFAULT}` would pass a leak green."
        ));
    }
    Ok(
        "skipped: no ARGOS_PROFILE_IDS and no ~/.config/perfis/raizes.tsv, so no profile ids to look \
        for here; in CI this fails",
    )
}

/// A name as the failure prints it: the first letter and the length, so a CI log never shows it.
fn masked(form: &str, ids: &[String]) -> String {
    ids.iter().fold(form.to_string(), |form, id| {
        let first = id.chars().next().unwrap_or('?');
        form.replace(id.as_str(), &format!("{first}…({})", id.chars().count()))
    })
}

/// How code would quote a profile id. The default's id is a folder name too, so only its quoted
/// forms count.
fn quoted(id: &str) -> Vec<String> {
    let mut forms = vec![format!("\"{id}\""), format!("'{id}'")];
    if id != DEFAULT {
        forms.extend([format!("~/{id}"), format!("/{id}\""), format!("{id}: '")]);
    }
    forms
}

/// The names a program's text carries, its own tests and serde aliases left out.
fn named_in(text: &str, ids: &[String]) -> Vec<String> {
    // A Rust file's own tests may make up a profile; the rule is about the program.
    let program = text.split("#[cfg(test)]").next().unwrap_or("");
    // A serde alias is an old wire's word, read so the window can go before the daemon.
    let program: String = program
        .lines()
        .filter(|l| !l.contains("alias =") && !FALLBACKS.iter().any(|f| l.contains(f)))
        .collect::<Vec<_>>()
        .join("\n");
    ids.iter()
        .flat_map(|id| quoted(id))
        .filter(|form| program.contains(form.as_str()))
        .collect()
}

fn sources(dir: &Path, ids: &[String], found: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, ids, found);
        } else if path
            .extension()
            .is_some_and(|e| ["rs", "ts", "svelte"].contains(&e.to_str().unwrap_or("")))
        {
            let text = fs::read_to_string(&path).unwrap();
            for name in named_in(&text, ids) {
                found.push((path.display().to_string(), name));
            }
        }
    }
}

#[test]
fn no_program_names_a_profile() {
    let table = std::env::var("HOME").ok().and_then(|home| {
        fs::read_to_string(Path::new(&home).join(".config/perfis/raizes.tsv")).ok()
    });
    let Some(ids) = listed(std::env::var("ARGOS_PROFILE_IDS").ok(), table) else {
        let fork = fork_pull_request(
            std::env::var("GITHUB_EVENT_NAME").ok(),
            std::env::var("GITHUB_EVENT_PATH")
                .ok()
                .and_then(|p| fs::read_to_string(p).ok()),
        );
        match without_ids(std::env::var("CI").ok(), fork) {
            Ok(skipped) => {
                println!("{skipped}");
                return;
            }
            Err(why) => panic!("{why}"),
        }
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for dir in ["core/src", "daemon/src", "src-tauri/src", "src/lib"] {
        sources(&root.join(dir), &ids, &mut found);
    }
    let found: Vec<_> = found
        .into_iter()
        .map(|(path, form)| (path, masked(&form, &ids)))
        .collect();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_ids_come_from_the_variable_else_the_table_and_never_from_nothing() {
    let s = |v: &str| Some(v.to_string());
    let both = |ids: &[&str]| Some(ids.iter().map(|i| i.to_string()).collect::<Vec<_>>());
    assert_eq!(
        listed(s("estudio, oficina"), s("outro\t/x")),
        both(&["workspace", "estudio", "oficina"])
    );
    assert_eq!(
        listed(None, s("padrao\t-\nestudio\t/h/e\nworkspace\t/h/w")),
        both(&["workspace", "estudio"])
    );
    // An unset secret is an empty variable: the table answers, and with no table nobody does.
    assert_eq!(
        listed(s(" "), s("estudio\t/h/e")),
        both(&["workspace", "estudio"])
    );
    assert_eq!(listed(s(""), None), None);
    assert_eq!(listed(None, None), None);
    // Saying only the default is a choice made out loud, not a missing list.
    assert_eq!(listed(s("workspace"), None), both(&["workspace"]));
}

#[test]
fn only_a_pull_request_from_a_fork_goes_without_the_ids() {
    let event = |head: &str| {
        Some(format!(
            r#"{{"pull_request":{{"head":{{"repo":{{"full_name":"{head}"}}}},"base":{{"repo":{{"full_name":"dono/app"}}}}}}}}"#
        ))
    };
    let pr = Some("pull_request".to_string());
    assert!(fork_pull_request(pr.clone(), event("outra/app")));
    assert!(!fork_pull_request(pr.clone(), event("dono/app")));
    assert!(!fork_pull_request(
        Some("push".to_string()),
        event("outra/app")
    ));
    assert!(!fork_pull_request(pr.clone(), None));
    assert!(!fork_pull_request(None, None));
    // A fork that was deleted leaves no head repository.
    let gone =
        r#"{"pull_request":{"head":{"repo":null},"base":{"repo":{"full_name":"dono/app"}}}}"#;
    assert!(fork_pull_request(pr, Some(gone.to_string())));
}

#[test]
fn with_no_ids_ci_fails_and_a_fork_or_a_clone_outside_ci_skips() {
    let s = |v: &str| Some(v.to_string());
    assert!(without_ids(s("true"), false).is_err());
    assert!(without_ids(s("1"), false).is_err());
    assert!(without_ids(s("true"), true).unwrap().contains("fork"));
    assert!(
        without_ids(None, false)
            .unwrap()
            .contains("in CI this fails")
    );
    assert!(without_ids(s(""), false).is_ok());
    assert!(without_ids(s("false"), false).is_ok());
}

#[test]
fn a_failure_prints_a_name_masked() {
    let ids = vec![DEFAULT.to_string(), "estudio".to_string()];
    assert_eq!(masked("~/estudio", &ids), "~/e…(7)");
    assert_eq!(masked("'workspace'", &ids), "'w…(9)'");
}

#[test]
fn the_rule_finds_a_made_up_profile_in_a_program_and_not_in_its_tests() {
    let ids = vec![DEFAULT.to_string(), "estudio".to_string()];
    let program = "fn open() { let home = \"~/estudio/app\"; }\n#[cfg(test)]\nmod t { const P: &str = \"estudio\"; }";
    assert_eq!(named_in(program, &ids), ["~/estudio"]);
    assert_eq!(named_in("let p = \"estudio\";", &ids), ["\"estudio\""]);
    assert!(named_in("#[serde(alias = \"estudio\")]", &ids).is_empty());
    assert!(named_in("let folder = \"/h/workspace/apps\";", &ids).is_empty());
    assert_eq!(named_in("let p = 'workspace';", &ids), ["'workspace'"]);
}
