//! What the window's page counts of itself every few minutes, for the memory measurement (plan
//! 2026-11-22-contagens-da-pagina): numbers only, never text. The shell writes them to
//! `<ARGOS_HOME>/page-stats.json`, and `scripts/memcheck.py` reads that file at each round.

use serde::{Deserialize, Serialize};

/// The file's name inside `ARGOS_HOME`.
pub const FILE: &str = "page-stats.json";

/// The page's counts. A field more, or one that is not a whole number, is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageStats {
    /// The page's elements (`document.getElementsByTagName('*').length`).
    pub dom_nodes: u32,
    /// The live xterms.
    pub live: u32,
    /// The other sessions' screens.
    pub screens: u32,
    /// The lines kept in the normal buffer of all of them.
    pub lines: u64,
    /// The pieces drawn in the live ones.
    pub pieces: u32,
    /// The tabs open in the column, of every session.
    pub tabs: u32,
    /// The old pages open in the band over the terminal, with their entries; 0 from a window
    /// before the band.
    #[serde(default)]
    pub pages: u32,
}

/// The file's text: the counts and `at`, the time they were written, in Unix seconds.
pub fn to_json(stats: &PageStats, at: i64) -> String {
    #[derive(Serialize)]
    struct File<'a> {
        #[serde(flatten)]
        stats: &'a PageStats,
        at: i64,
    }
    serde_json::to_string(&File { stats, at }).expect("numbers always serialize")
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATS: PageStats = PageStats {
        dom_nodes: 5120,
        live: 4,
        screens: 32,
        lines: 41_000,
        pieces: 18,
        tabs: 3,
        pages: 2,
    };

    #[test]
    fn the_file_is_the_counts_and_the_time_as_numbers() {
        let v: serde_json::Value = serde_json::from_str(&to_json(&STATS, 1_795_300_000)).unwrap();
        let map = v.as_object().unwrap();
        assert_eq!(map.len(), 8);
        assert_eq!(v["pages"], 2);
        assert!(map.values().all(|x| x.is_u64() || x.is_i64()), "{v}");
        assert_eq!(v["lines"], 41_000);
        assert_eq!(v["at"], 1_795_300_000_i64);
    }

    #[test]
    fn a_field_more_or_a_text_is_refused() {
        let good = r#"{"dom_nodes":1,"live":1,"screens":0,"lines":2,"pieces":0,"tabs":0}"#;
        assert!(serde_json::from_str::<PageStats>(good).is_ok());
        let more =
            r#"{"dom_nodes":1,"live":1,"screens":0,"lines":2,"pieces":0,"tabs":0,"title":"x"}"#;
        assert!(serde_json::from_str::<PageStats>(more).is_err());
        let text = r#"{"dom_nodes":"1","live":1,"screens":0,"lines":2,"pieces":0,"tabs":0}"#;
        assert!(serde_json::from_str::<PageStats>(text).is_err());
        let negative = r#"{"dom_nodes":-1,"live":1,"screens":0,"lines":2,"pieces":0,"tabs":0}"#;
        assert!(serde_json::from_str::<PageStats>(negative).is_err());
    }

    #[test]
    fn the_old_pages_open_are_counted_and_a_window_from_before_them_reads_as_none() {
        let with =
            r#"{"dom_nodes":1,"live":1,"screens":0,"lines":2,"pieces":0,"tabs":0,"pages":3}"#;
        assert_eq!(serde_json::from_str::<PageStats>(with).unwrap().pages, 3);
        let before = r#"{"dom_nodes":1,"live":1,"screens":0,"lines":2,"pieces":0,"tabs":0}"#;
        assert_eq!(serde_json::from_str::<PageStats>(before).unwrap().pages, 0);
        let text =
            r#"{"dom_nodes":1,"live":1,"screens":0,"lines":2,"pieces":0,"tabs":0,"pages":"3"}"#;
        assert!(serde_json::from_str::<PageStats>(text).is_err());
    }
}
