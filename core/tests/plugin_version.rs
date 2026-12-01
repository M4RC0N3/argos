//! The argos-session plugin says its version twice: in its manifest and in the marketplace of
//! the folder it is installed from. `claude plugin update` reads the marketplace's, so a version
//! raised in one only is never installed (25/11: the manifest said 0.2.0, the marketplace 0.1.0,
//! and the update after #145 did nothing).

fn version(text: &str, path: &[&str]) -> String {
    let mut v: serde_json::Value = serde_json::from_str(text).unwrap();
    for key in path {
        v = match key.parse::<usize>() {
            Ok(i) => v[i].take(),
            Err(_) => v[*key].take(),
        };
    }
    v.as_str().unwrap().to_string()
}

#[test]
fn the_plugin_and_its_marketplace_say_the_same_version() {
    let manifest = include_str!("../../plugin/argos-session/.claude-plugin/plugin.json");
    let marketplace = include_str!("../../plugin/argos-session/.claude-plugin/marketplace.json");
    assert_eq!(
        version(marketplace, &["plugins", "0", "version"]),
        version(manifest, &["version"])
    );
}
