//! Every request of the socket is named in the window's client (`src-tauri/src/client.rs`), whose
//! `sealed` matches on `Request` with no wildcard, so a variant it does not name stops the window
//! from compiling. The shell does not build where the core and the argosd are tested (no glib),
//! so this reads the two files as text and says which variant the window would miss.

use std::fs;
use std::path::Path;

/// The variants of `pub enum Request`, in order: each line at the enum's own depth that opens with
/// a capital letter, its doc comments and attributes left out.
fn variants(proto: &str) -> Vec<String> {
    let start = proto
        .find("pub enum Request {")
        .expect("core/src/proto.rs has pub enum Request");
    let mut depth = 0usize;
    let mut found = Vec::new();
    for line in proto[start..].lines() {
        let trimmed = line.trim_start();
        if depth == 1 && trimmed.starts_with(|c: char| c.is_ascii_uppercase()) {
            let name: String = trimmed
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            found.push(name);
        }
        for c in line.chars() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
        }
        if depth == 0 && !found.is_empty() {
            break;
        }
    }
    found
}

/// The variants the client never names as `Request::<Variant>`, whole (`Request::PendingCheck`
/// does not name `PendingCheckAll`).
fn unnamed(variants: &[String], client: &str) -> Vec<String> {
    variants
        .iter()
        .filter(|v| {
            let needle = format!("Request::{v}");
            !client.match_indices(&needle).any(|(at, _)| {
                !client[at + needle.len()..]
                    .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            })
        })
        .cloned()
        .collect()
}

#[test]
fn the_window_s_client_names_every_request_of_the_socket() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let proto = fs::read_to_string(root.join("core/src/proto.rs")).expect("proto.rs");
    let client = fs::read_to_string(root.join("src-tauri/src/client.rs")).expect("client.rs");
    let all = variants(&proto);
    assert!(all.len() > 10, "read too few variants: {all:?}");
    assert_eq!(
        unnamed(&all, &client),
        Vec::<String>::new(),
        "src-tauri/src/client.rs does not name these requests, and the window would not compile"
    );
}

#[test]
fn the_reading_finds_struct_unit_and_empty_variants_and_whole_names() {
    let proto = "pub enum Thing {}\n\
        pub enum Request {\n    /// A doc.\n    #[serde(rename = \"x\")]\n    Alpha {\n        \
        key: String,\n        inner: Vec<Option<String>>,\n    },\n    Beta,\n    Gamma {},\n    \
        GammaTwo { key: String },\n}\n\npub enum Reply {\n    Ok,\n}\n";
    assert_eq!(variants(proto), ["Alpha", "Beta", "Gamma", "GammaTwo"]);
    let client = "Request::Alpha { .. } | Request::Beta | Request::GammaTwo { .. }";
    assert_eq!(
        unnamed(&variants(proto), client),
        ["Gamma"],
        "GammaTwo does not name Gamma"
    );
}
