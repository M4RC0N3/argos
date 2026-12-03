//! Groups of the rail: a label in a profile, with the folder its "+" opens a session in. A session
//! is in the group he put it in: born by the group's "+", or moved there from the window. That
//! is kept in the session's record (`registry::Record::group`), so a session opened in the same
//! folder some other way stays out of it, and two groups may share a folder. Taking a group away
//! closes nothing: its sessions go on, in no group.

use serde::{Deserialize, Serialize};

/// The version of `groups.json`; a file of another version is not read.
pub const FILE_VERSION: u32 = 1;

/// The longest label, in characters.
pub const LABEL_MAX: usize = 40;

pub const BAD_LABEL: &str = "O nome do grupo vai de 1 a 40 caracteres, numa linha só.";
pub const GONE: &str = "Esse grupo não existe mais.";
pub const OTHER_PROFILE: &str = "Esse grupo é de outro perfil.";
pub const NOT_THE_CENTRAL: &str = "A central não entra em grupo.";

/// A group as `groups.json` keeps it and the window gets it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    /// The perfis id of its folder, when it was made.
    pub profile: String,
    pub label: String,
    /// Its folder, by its real path: where a session of its "+" is born.
    pub folder: String,
    /// The folders its sessions also work in (`--add-dir`), by their real paths, as a session's
    /// own (`launch::extra_folders`, up to `FOLDERS_MAX`). Written only when there is one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    groups: Vec<Group>,
}

/// Every group, in the order they were made.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Groups {
    pub groups: Vec<Group>,
}

/// The label as kept: without the spaces at the ends, from 1 to `LABEL_MAX` characters, with no
/// control character (a new line would break the rail's row).
pub fn check_label(label: &str) -> Result<String, String> {
    let label = label.trim();
    let count = label.chars().count();
    if count == 0 || count > LABEL_MAX || label.chars().any(char::is_control) {
        return Err(BAD_LABEL.to_string());
    }
    Ok(label.to_string())
}

/// The label a new group proposes: its folder's last name, cut to `LABEL_MAX`.
pub fn default_label(folder: &str) -> String {
    let last = folder
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    last.chars().take(LABEL_MAX).collect()
}

impl Groups {
    pub fn from_json(text: &str) -> Result<Groups, String> {
        let file: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if file.v != FILE_VERSION {
            return Err(format!("versão {} de groups.json", file.v));
        }
        Ok(Groups {
            groups: file.groups,
        })
    }

    pub fn to_json(&self) -> String {
        let file = File {
            v: FILE_VERSION,
            groups: self.groups.clone(),
        };
        serde_json::to_string_pretty(&file).expect("groups serialize")
    }

    /// The group `id` for a session of `profile`: refused when it is gone or of another profile.
    pub fn for_session(&self, id: &str, profile: &str) -> Result<&Group, String> {
        let group = self.get(id).ok_or_else(|| GONE.to_string())?;
        if group.profile != profile {
            return Err(OTHER_PROFILE.to_string());
        }
        Ok(group)
    }

    /// A new group. `folder` is already by its real path and of `profile`: the caller checked it.
    /// Two groups may have the same folder: what is in each is what he put there.
    pub fn add(
        &mut self,
        id: &str,
        profile: &str,
        label: &str,
        folder: &str,
        folders: &[String],
    ) -> Result<(), String> {
        let label = check_label(label)?;
        let folder = folder.trim_end_matches('/');
        self.groups.push(Group {
            id: id.to_string(),
            profile: profile.to_string(),
            label,
            folder: folder.to_string(),
            folders: folders.to_vec(),
        });
        Ok(())
    }

    /// "Editar grupo": its label and the folders beyond its own (already checked and by their
    /// real paths, as in `add`). Its folder stays.
    pub fn edit(&mut self, id: &str, label: &str, folders: &[String]) -> Result<(), String> {
        let label = check_label(label)?;
        let group = self
            .groups
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or_else(|| GONE.to_string())?;
        group.label = label;
        group.folders = folders.to_vec();
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// Takes the group away; the caller takes its sessions out of it (`Registry::leave_group`).
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let before = self.groups.len();
        self.groups.retain(|g| g.id != id);
        if self.groups.len() == before {
            return Err(GONE.to_string());
        }
        Ok(())
    }

    /// The groups of one profile, as the rail shows them.
    pub fn of_profile<'a>(&'a self, profile: &'a str) -> impl Iterator<Item = &'a Group> + 'a {
        self.groups.iter().filter(move |g| g.profile == profile)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two() -> Groups {
        let mut g = Groups::default();
        g.add("a", "rumo", "Rumo", "/w/rumo", &[]).unwrap();
        g.add("b", "rumo", "garcomia-core", "/w/rumo/garcomia-core/", &[])
            .unwrap();
        g
    }

    #[test]
    fn a_group_takes_a_session_of_its_profile_only() {
        let g = two();
        assert_eq!(g.for_session("a", "rumo").unwrap().id, "a");
        assert_eq!(g.for_session("a", "pessoal"), Err(OTHER_PROFILE.into()));
        assert_eq!(g.for_session("x", "rumo"), Err(GONE.into()));
    }

    #[test]
    fn two_groups_may_have_the_same_folder() {
        let mut g = two();
        assert_eq!(g.add("c", "rumo", "outro", "/w/rumo/", &[]), Ok(()));
        assert_eq!(g.groups[2].folder, "/w/rumo");
    }

    #[test]
    fn a_label_has_one_to_forty_characters_on_one_line() {
        assert_eq!(check_label("  Garçom IA  "), Ok("Garçom IA".into()));
        assert_eq!(check_label("   "), Err(BAD_LABEL.into()));
        assert_eq!(check_label("a\nb"), Err(BAD_LABEL.into()));
        assert!(check_label(&"é".repeat(40)).is_ok());
        assert_eq!(check_label(&"é".repeat(41)), Err(BAD_LABEL.into()));
    }

    #[test]
    fn a_new_group_proposes_its_folder_name() {
        assert_eq!(default_label("/w/rumo/garcomia-core/"), "garcomia-core");
        assert_eq!(default_label("/"), "");
    }

    #[test]
    fn edit_and_remove_find_the_group_by_id() {
        let mut g = two();
        g.edit("b", "Garçom", &["/w/rumo/argos".into()]).unwrap();
        assert_eq!(g.groups[1].label, "Garçom");
        assert_eq!(g.groups[1].folders, ["/w/rumo/argos"]);
        // Its own folder stays.
        assert_eq!(g.groups[1].folder, "/w/rumo/garcomia-core");
        assert_eq!(g.edit("x", "y", &[]), Err(GONE.into()));
        g.remove("b").unwrap();
        assert_eq!(g.remove("b"), Err(GONE.into()));
    }

    #[test]
    fn the_file_reads_back_and_another_version_is_refused() {
        let mut g = two();
        assert!(!g.to_json().contains("\"folders\""));
        g.edit("a", "Rumo", &["/w/outra".into()]).unwrap();
        assert!(g.to_json().contains("\"folders\""));
        assert_eq!(Groups::from_json(&g.to_json()), Ok(g));
        assert!(Groups::from_json(r#"{"v":2,"groups":[]}"#).is_err());
        assert!(Groups::from_json("{").is_err());
    }
}
