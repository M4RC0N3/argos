//! Whether Claude Code wrote a conversation down: `<account>/projects/<folder>/<id>.jsonl`.
//! Claude Code writes that file at the first message, so a session closed before any has an id
//! (the one argos gave it at birth, or the Janus's) and nothing to resume: `claude --resume <id>`
//! answers "No conversation found" and closes again.

use std::path::Path;

/// The folder of an account where Claude Code keeps one folder of conversations per project.
pub const PROJECTS: &str = "projects";

/// `Some(true)` when one of `accounts` holds `<id>.jsonl` in any of its project folders (the
/// folder is not worked out from the session's, so a renamed or linked path still finds it),
/// `Some(false)` when at least one account has a `projects` folder and none holds it, `None` when
/// no account has one: nothing to read there, and the caller does as before.
pub fn written(accounts: &[impl AsRef<Path>], id: &str) -> Option<bool> {
    let file = format!("{id}.jsonl");
    let mut looked = false;
    for account in accounts {
        let Ok(folders) = std::fs::read_dir(account.as_ref().join(PROJECTS)) else {
            continue;
        };
        looked = true;
        if folders
            .flatten()
            .any(|folder| folder.path().join(&file).is_file())
        {
            return Some(true);
        }
    }
    looked.then_some(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const ID: &str = "f2a9c4e7-1b3d-4f6e-9a8c-2d4b6f8e0a17";

    fn account(root: &Path, name: &str) -> std::path::PathBuf {
        let account = root.join(name);
        fs::create_dir_all(account.join(PROJECTS).join("-h-loja")).unwrap();
        account
    }

    #[test]
    fn a_conversation_is_written_in_any_project_folder_of_any_account() {
        let root = tempfile::tempdir().unwrap();
        let one = account(root.path(), ".claude");
        let two = account(root.path(), ".claude-estudio");
        assert_eq!(written(&[&one, &two], ID), Some(false));
        fs::create_dir_all(two.join(PROJECTS).join("-h-outra")).unwrap();
        fs::write(
            two.join(PROJECTS)
                .join("-h-outra")
                .join(format!("{ID}.jsonl")),
            "{}\n",
        )
        .unwrap();
        assert_eq!(written(&[&one, &two], ID), Some(true));
        // Mutation: the bare id, with no `.jsonl`, is not a conversation.
        assert_eq!(written(&[&one, &two], &ID[..8]), Some(false));
    }

    #[test]
    fn with_no_projects_folder_it_cannot_tell() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(written(&[root.path().join(".claude")], ID), None);
        let none: [&Path; 0] = [];
        assert_eq!(written(&none, ID), None);
    }
}
