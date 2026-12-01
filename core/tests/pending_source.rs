//! Where an account's sessions take his Pendências from, read from the account's settings.

use argos_core::profile::{PendingSource, pending_source};

const ON: &str = r#""enabledPlugins": { "argos-session@argos-session-plugin": true }"#;

fn settings(body: &str) -> String {
    format!("{{ {body} }}")
}

#[test]
fn the_option_as_written_with_the_plugin_on() {
    let argos = settings(&format!(
        r#"{ON}, "pluginConfigs": {{ "argos-session@argos-session-plugin": {{ "options": {{ "pendencias": "argos" }} }} }}"#
    ));
    let duckos = settings(&format!(
        r#"{ON}, "pluginConfigs": {{ "argos-session@argos-session-plugin": {{ "options": {{ "pendencias": "duck-os" }} }} }}"#
    ));
    assert_eq!(pending_source(&argos), Some(PendingSource::Argos));
    assert_eq!(pending_source(&duckos), Some(PendingSource::DuckOs));
}

#[test]
fn with_no_option_or_one_outside_the_list_it_is_the_plugin_s_default_the_argos() {
    // the engine reads a value outside the field's options as unset, and fills the default
    assert_eq!(pending_source(&settings(ON)), Some(PendingSource::Argos));
    let other = settings(&format!(
        r#"{ON}, "pluginConfigs": {{ "argos-session@argos-session-plugin": {{ "options": {{ "pendencias": "outro" }} }} }}"#
    ));
    assert_eq!(pending_source(&other), Some(PendingSource::Argos));
}

#[test]
fn with_the_plugin_off_or_absent_nothing_is_known() {
    let off = settings(
        r#""enabledPlugins": { "argos-session@argos-session-plugin": false }, "pluginConfigs": { "argos-session@argos-session-plugin": { "options": { "pendencias": "argos" } } }"#,
    );
    assert_eq!(pending_source(&off), None);
    assert_eq!(pending_source(&settings(r#""enabledPlugins": {}"#)), None);
    assert_eq!(pending_source("{}"), None);
}

#[test]
fn a_file_that_does_not_read_says_nothing() {
    assert_eq!(pending_source(""), None);
    assert_eq!(pending_source("{ not json"), None);
    assert_eq!(pending_source("[]"), None);
}

#[test]
fn it_goes_to_the_window_as_the_plugin_names_it() {
    assert_eq!(
        serde_json::to_string(&PendingSource::Argos).unwrap(),
        r#""argos""#
    );
    assert_eq!(
        serde_json::to_string(&PendingSource::DuckOs).unwrap(),
        r#""duck-os""#
    );
}
