//! Where a wikilink of a note leads, as Obsidian and the duck-os find it (`app/wiki/links.py`,
//! `wikilink`): inside the note's vault, the name as a path from the vault first, then any note of
//! that name, the one with the fewest folders first. A note outside a vault has only the note of
//! that name beside it. The vault is the nearest folder at or above the note, inside the session's
//! reach, marked by Obsidian's own folder. Here is only the rule: the disk is the shell's.

use std::collections::BTreeSet;

use crate::note::{Block, LinkTo, Note, Span};
use crate::picture;

/// The folder Obsidian keeps in the root of a vault.
pub const VAULT_MARK: &str = ".obsidian";

/// The most entries (files and folders) a vault is walked for: a vault of a few thousand notes is
/// read whole, and a walk past it stops, with the names it did not reach left unresolved.
pub const WALK_MAX: usize = 50_000;

/// The most distinct wikilinks of a note that are looked for.
pub const WIKIS_MAX: usize = 2_000;

/// The note a wikilink names, as a path without `.md`: the heading and the extension left out.
/// None for a link to a heading of the same note (`[[#seção]]`) or an empty one.
pub fn stem(name: &str) -> Option<String> {
    let bare = name.split('#').next().unwrap_or("").trim();
    let bare = match bare.len().checked_sub(3) {
        Some(cut) if bare.is_char_boundary(cut) && bare[cut..].eq_ignore_ascii_case(".md") => {
            &bare[..cut]
        }
        _ => bare,
    };
    (!bare.is_empty()).then(|| bare.to_string())
}

/// The vault of a note in `folder`: the nearest folder at or above it, never leaving the reach,
/// that `marked` says has the vault's mark. Both sides as they are on disk.
pub fn vault_of(folder: &str, roots: &[String], marked: impl Fn(&str) -> bool) -> Option<String> {
    let mut at = folder.trim_end_matches('/');
    while !at.is_empty() && inside(at, roots) {
        if marked(at) {
            return Some(at.to_string());
        }
        at = &at[..at.rfind('/')?];
    }
    None
}

/// The note a wikilink leads to among the vault's notes with its file name (`found`, by their path
/// from the vault): the name as a path from the vault, else the one with the fewest folders, then
/// the shortest path, then by its text (Obsidian's "shortest path").
pub fn pick(stem: &str, found: &[String]) -> Option<String> {
    let exact = format!("{stem}.md");
    if let Some(path) = found.iter().find(|p| **p == exact) {
        return Some(path.clone());
    }
    let name = file_name(stem);
    found
        .iter()
        .filter(|p| p.rsplit('/').next() == Some(name.as_str()))
        .min_by_key(|p| (p.matches('/').count(), p.len(), p.as_str()))
        .cloned()
}

/// The file name a wikilink's note has in the vault: the last part of its stem, with `.md`.
pub fn file_name(stem: &str) -> String {
    format!("{}.md", stem.rsplit('/').next().unwrap_or(stem))
}

/// The distinct wikilinks of a note, in the order they first appear, up to `WIKIS_MAX`.
pub fn names(note: &Note) -> Vec<String> {
    let mut out = Names::default();
    walk_blocks(&note.blocks, &mut out);
    out.list
}

/// The names found so far, and the same ones as a set, for a note with many links to a few notes.
#[derive(Default)]
struct Names {
    list: Vec<String>,
    seen: BTreeSet<String>,
}

/// Whether a folder is one of the roots or inside one, by path component.
fn inside(folder: &str, roots: &[String]) -> bool {
    roots
        .iter()
        .any(|root| root.trim_end_matches('/') == folder)
        || picture::within(folder, roots)
}

fn walk_blocks(blocks: &[Block], out: &mut Names) {
    for block in blocks {
        match block {
            Block::Heading { spans, .. } | Block::Paragraph { spans } => walk_spans(spans, out),
            Block::List { items, .. } => {
                for item in items {
                    walk_blocks(&item.blocks, out);
                }
            }
            Block::Quote { blocks } | Block::Callout { blocks, .. } => walk_blocks(blocks, out),
            Block::Table { head, rows, .. } => {
                for cell in head.iter().chain(rows.iter().flatten()) {
                    walk_spans(cell, out);
                }
            }
            Block::Code { .. } | Block::Rule => {}
        }
    }
}

fn walk_spans(spans: &[Span], out: &mut Names) {
    for span in spans {
        match span {
            Span::Link { to, spans } => {
                if let LinkTo::Wiki { name } = to
                    && out.list.len() < WIKIS_MAX
                    && out.seen.insert(name.clone())
                {
                    out.list.push(name.clone());
                }
                walk_spans(spans, out);
            }
            Span::Strong { spans } | Span::Emphasis { spans } | Span::Strike { spans } => {
                walk_spans(spans, out)
            }
            Span::Text { .. } | Span::Code { .. } | Span::Break => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note::parse;

    const VAULT: &str = "/Users/v/oficina/caderno";

    fn roots() -> Vec<String> {
        vec!["/Users/v/oficina".into()]
    }

    #[test]
    fn a_wikilink_names_a_note_without_its_heading_or_extension() {
        assert_eq!(stem("canteiro"), Some("canteiro".into()));
        assert_eq!(stem(" canteiro.md "), Some("canteiro".into()));
        assert_eq!(stem("Canteiro.MD"), Some("Canteiro".into()));
        assert_eq!(stem("canteiro#rega"), Some("canteiro".into()));
        assert_eq!(stem("mocs/apps"), Some("mocs/apps".into()));
        // A heading of the same note, or nothing: no note to look for.
        assert_eq!(stem("#rega"), None);
        assert_eq!(stem("  "), None);
        assert_eq!(file_name("mocs/apps"), "apps.md");
        assert_eq!(file_name("canteiro"), "canteiro.md");
    }

    #[test]
    fn the_vault_is_the_nearest_marked_folder_inside_the_reach() {
        let marked = |d: &str| d == VAULT;
        assert_eq!(
            vault_of(&format!("{VAULT}/projetos/horta"), &roots(), marked),
            Some(VAULT.into())
        );
        assert_eq!(vault_of(VAULT, &roots(), marked), Some(VAULT.into()));
        // The nearest one wins: a vault inside a vault is its own.
        let inner = format!("{VAULT}/arquivo");
        let both = |d: &str| d == VAULT || d == inner;
        assert_eq!(
            vault_of(&format!("{inner}/velhas"), &roots(), both),
            Some(inner.clone())
        );
        // Mutation: the walk up leaves the reach -> a vault above the session's folders counts.
        let above = |d: &str| d == "/Users/v";
        assert_eq!(
            vault_of(&format!("{VAULT}/projetos"), &roots(), above),
            None
        );
        // A root itself may be the vault; no mark at all is no vault.
        assert_eq!(
            vault_of(&format!("{VAULT}/x"), &roots(), |d| d == "/Users/v/oficina"),
            Some("/Users/v/oficina".into())
        );
        assert_eq!(vault_of(&format!("{VAULT}/x"), &roots(), |_| false), None);
        // A root beside with a longer name is another folder.
        assert_eq!(
            vault_of("/Users/v/oficina-velha/notas", &roots(), |_| true),
            None
        );
    }

    #[test]
    fn a_wikilink_leads_as_the_duck_os_finds_it() {
        let found = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // The name as a path from the vault comes first, even when deeper.
        assert_eq!(
            pick("mocs/apps", &found(&["apps.md", "mocs/apps.md"])),
            Some("mocs/apps.md".into())
        );
        // Else the fewest folders, then the shortest path, then by text.
        assert_eq!(
            pick("argos", &found(&["projetos/argos.md", "a/b/argos.md"])),
            Some("projetos/argos.md".into())
        );
        assert_eq!(
            pick("argos", &found(&["projetos/argos.md", "mocs/argos.md"])),
            Some("mocs/argos.md".into())
        );
        assert_eq!(
            pick("argos", &found(&["zz/argos.md", "aa/argos.md"])),
            Some("aa/argos.md".into())
        );
        // A path in the name that is not there still finds the note by its name.
        assert_eq!(
            pick("../mocs/apps", &found(&["mocs/apps.md"])),
            Some("mocs/apps.md".into())
        );
        // Mutation: any note with the name -> another file name counts.
        assert_eq!(pick("argos", &found(&["projetos/argos-velho.md"])), None);
        assert_eq!(pick("argos", &[]), None);
    }

    #[test]
    fn a_note_lists_its_wikilinks_once_in_order() {
        let note = parse(
            "# Horta\n\n[[canteiro]] e [[rega#manhã|a rega]].\n\n- [[canteiro]]\n- > [[adubo]]\n\n| a |\n|---|\n| [[sol]] |\n\n[[#Horta]] e [site](https://exemplo.com)\n",
        );
        assert_eq!(
            names(&note),
            // `[[#Horta]]` is a heading of this note, not a wikilink.
            vec!["canteiro", "rega#manhã", "adubo", "sol"]
        );
        let many = (0..WIKIS_MAX + 10)
            .map(|n| format!("[[nota-{n}]] "))
            .collect::<String>();
        assert_eq!(names(&parse(&many)).len(), WIKIS_MAX);
    }
}
