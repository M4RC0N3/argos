use argos_core::plugin_contract::parse_manifest;

const CADERNO: &str = r#"{"id":"caderno","name":"Caderno","version":"0.1.0","contract":0,
 "command":{"macos":["bin/caderno"]},"offers":{"tools":true,"lenses":[{"id":"dia","name":"Dia"}]},
 "permissions":[]}"#;

#[test]
fn manifest_v0_needs_no_duckos() {
    let manifest = parse_manifest(CADERNO, "macos").unwrap();
    assert_eq!(manifest.id, "caderno");
    assert_eq!(manifest.contract, 0);
    assert_eq!(manifest.version, "0.1.0");
    assert_eq!(manifest.command.unwrap(), ["bin/caderno"]);
    assert!(manifest.offers.tools);
    assert_eq!(manifest.offers.lenses[0].id, "dia");
    assert!(manifest.requested_permissions.is_empty());
}

use argos_core::plugin_contract::{Event, Permission};
use serde_json::{Value, json};

fn example() -> Value {
    serde_json::from_str(CADERNO).unwrap()
}

fn refusal(value: &Value) -> String {
    parse_manifest(&value.to_string(), "macos").unwrap_err()
}

#[test]
fn plain_mcp_needs_no_lens_or_custom_method() {
    let mut value = example();
    value["offers"] = json!({"tools":true});
    value["command"]["macos"] = json!(["bin/colecao", "an argument with spaces", "$literal"]);
    let m = parse_manifest(&value.to_string(), "macos").unwrap();
    assert!(m.offers.tools);
    assert!(m.offers.lenses.is_empty());
    assert_eq!(
        m.command.unwrap(),
        ["bin/colecao", "an argument with spaces", "$literal"]
    );
}

#[test]
fn declarative_text_needs_no_command_or_permission() {
    let mut value = example();
    value.as_object_mut().unwrap().remove("command");
    value.as_object_mut().unwrap().remove("permissions");
    value["offers"] = json!({"centralRole":"Revise a pauta.","vocabulary":"Dia é uma lente."});
    let m = parse_manifest(&value.to_string(), "linux").unwrap();
    assert!(m.command.is_none());
    assert_eq!(m.offers.central_role.as_deref(), Some("Revise a pauta."));
    assert_eq!(m.offers.vocabulary.as_deref(), Some("Dia é uma lente."));
    assert!(m.requested_permissions.is_empty());
}

#[test]
fn events_and_pending_do_not_request_turn_text() {
    let mut value = example();
    value["offers"] = json!({"pending":true,"events":["session.opened","session.closed","session.stateChanged","pending.added","pending.removed"]});
    let m = parse_manifest(&value.to_string(), "macos").unwrap();
    assert!(m.offers.pending);
    assert_eq!(
        m.offers.events,
        [
            Event::SessionOpened,
            Event::SessionClosed,
            Event::StateChanged,
            Event::PendingAdded,
            Event::PendingRemoved
        ]
    );
    assert!(m.requested_permissions.is_empty());
    value["permissions"] = json!(["turnText"]);
    let m = parse_manifest(&value.to_string(), "macos").unwrap();
    assert_eq!(m.requested_permissions, [Permission::TurnText]);
}

#[test]
fn unsupported_contract() {
    let mut value = example();
    value["contract"] = json!(1);
    assert_eq!(refusal(&value), "O Argos só lê o contrato 0.");
}

#[test]
fn invalid_package_and_local_ids() {
    for bad in ["", "Fora", "s/l", "ação", &"x".repeat(41)] {
        let mut value = example();
        value["id"] = json!(bad);
        assert_eq!(refusal(&value), "O id do pacote está fora da regra.");
        let mut value = example();
        value["offers"]["lenses"][0]["id"] = json!(bad);
        assert_eq!(refusal(&value), "O id da lente está fora da regra.");
    }
}

#[test]
fn process_offers_need_a_command_for_this_platform() {
    for offer in [
        json!({"tools":true}),
        json!({"pending":true}),
        json!({"events":["session.opened"]}),
        json!({"lenses":[{"id":"dia","name":"Dia"}]}),
    ] {
        let mut value = example();
        value["offers"] = offer;
        assert_eq!(
            parse_manifest(&value.to_string(), "linux").unwrap_err(),
            "Falta o comando do plugin para esta plataforma."
        );
    }
    let mut value = example();
    value["offers"] = json!({});
    value["permissions"] = json!(["turnText"]);
    assert_eq!(
        parse_manifest(&value.to_string(), "linux").unwrap_err(),
        "Falta o comando do plugin para esta plataforma."
    );
}

#[test]
fn permissions_outside_v0_are_refused() {
    let mut value = example();
    value["permissions"] = json!(["removeItems"]);
    assert_eq!(refusal(&value), "O plugin pede uma permissão desconhecida.");
}

#[test]
fn lenses_have_unique_ids() {
    let mut value = example();
    value["offers"]["lenses"] = json!([{"id":"dia","name":"Dia"},{"id":"dia","name":"Outro"}]);
    assert_eq!(refusal(&value), "O id da lente se repete.");
}

#[test]
fn every_command_names_a_program_inside_the_package() {
    for cmd in [
        json!([]),
        json!([""]),
        json!(["."]),
        json!(["../bin/tool"]),
        json!(["/bin/tool"]),
        json!(["bin/../../tool"]),
        json!(["bin/tool", "a\u{0}b"]),
        json!("bin/tool --flag"),
    ] {
        let mut value = example();
        value["command"]["linux"] = cmd;
        assert!(parse_manifest(&value.to_string(), "macos").is_err());
    }
}

#[test]
fn unknown_offers_events_and_oversized_prompt_text_are_refused() {
    for offer in [
        json!({"views":true}),
        json!({"events":["turnText"]}),
        json!({"centralRole":"é".repeat(1025)}),
        json!({"vocabulary":"é".repeat(1025)}),
    ] {
        let mut value = example();
        value["offers"] = offer;
        assert!(parse_manifest(&value.to_string(), "macos").is_err());
    }
}
