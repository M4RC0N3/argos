//! Where the reading of a session lives: the duck-os, or only the terminal when there is no perfis
//! table, because then no profile is known and the mod sends nothing (spec perfis §4). Every profile
//! goes whole to the Leitura since 02/11/2026 (spec perfis §8), and there is no protected folder.

use serde::{Deserialize, Serialize};

use crate::profile::ProfileTable;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// `protected` is what a daemon from before 02/11 still says: the window goes first.
    #[serde(alias = "protected")]
    Duckos,
    Unknown,
}

impl Reading {
    /// The reading of every session: the duck-os with a table, only the terminal without one.
    pub fn of(table: Option<&ProfileTable>) -> Reading {
        if table.is_some() {
            Reading::Duckos
        } else {
            Reading::Unknown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_table_is_an_unknown_reading() {
        // Without the table no profile is known, and the mod sends nothing (spec perfis §4).
        assert_eq!(Reading::of(None), Reading::Unknown);
        let table = ProfileTable::parse("oficina\t/h/oficina\npadrao\tw\n").unwrap();
        assert_eq!(Reading::of(Some(&table)), Reading::Duckos);
        assert_eq!(
            serde_json::to_string(&Reading::Unknown).unwrap(),
            "\"unknown\""
        );
    }

    #[test]
    fn an_old_daemon_saying_protected_reads_as_the_duckos() {
        // The window goes in before the daemon (spec 2026-11-02-pasta-protegida §7.3): the one
        // running still says `protected`, and a session list it cannot read would empty the rail.
        assert_eq!(
            serde_json::from_str::<Reading>("\"protected\"").unwrap(),
            Reading::Duckos
        );
        assert_eq!(
            serde_json::to_string(&Reading::Duckos).unwrap(),
            "\"duckos\""
        );
    }
}
