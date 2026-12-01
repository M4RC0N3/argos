//! Native plugin manifests describe contributions and permission requests, never grants.

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub contract: u64,
    /// Package-relative program followed by literal arguments for the selected platform.
    pub command: Option<Vec<String>>,
    pub offers: Offers,
    pub requested_permissions: Vec<Permission>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    id: String,
    name: String,
    version: String,
    contract: u64,
    #[serde(default)]
    command: BTreeMap<String, Vec<String>>,
    offers: Offers,
    #[serde(default)]
    permissions: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Offers {
    pub tools: bool,
    pub lenses: Vec<Lens>,
    pub pending: bool,
    pub events: Vec<Event>,
    pub central_role: Option<String>,
    pub vocabulary: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lens {
    pub id: String,
    pub name: String,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub enum Event {
    #[serde(rename = "session.opened")]
    SessionOpened,
    #[serde(rename = "session.closed")]
    SessionClosed,
    #[serde(rename = "session.stateChanged")]
    StateChanged,
    #[serde(rename = "pending.added")]
    PendingAdded,
    #[serde(rename = "pending.removed")]
    PendingRemoved,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Permission {
    TurnText,
}

fn valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Require an explicit relative path with ordinary components, independent of the host OS.
/// An eventual installer must also check the resolved path (including links) on disk.
fn valid_command(argv: &[String]) -> bool {
    let Some(program) = argv.first() else {
        return false;
    };
    !program.contains(['\\', ':'])
        && program
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."))
        && !argv.iter().any(|arg| arg.contains('\0'))
}

/// Read a v0 declaration without consulting the filesystem, a profile or a running host.
pub fn parse_manifest(text: &str, platform: &str) -> Result<Manifest, String> {
    let mut file: File =
        serde_json::from_str(text).map_err(|_| "O manifesto não tem o formato esperado.")?;
    if file.contract != 0 {
        return Err("O Argos só lê o contrato 0.".into());
    }
    if !valid_id(&file.id) {
        return Err("O id do pacote está fora da regra.".into());
    }
    if file.name.trim().is_empty() || file.version.trim().is_empty() {
        return Err("O pacote precisa de nome e versão.".into());
    }
    let offers = file.offers;
    let mut ids = HashSet::new();
    for lens in &offers.lenses {
        if !valid_id(&lens.id) {
            return Err("O id da lente está fora da regra.".into());
        }
        if !ids.insert(&lens.id) {
            return Err("O id da lente se repete.".into());
        }
        if lens.name.trim().is_empty() {
            return Err("A lente precisa de nome.".into());
        }
    }
    if [&offers.central_role, &offers.vocabulary]
        .into_iter()
        .flatten()
        .any(|s| s.len() > 2048)
    {
        return Err("O texto para o prompt passa de 2 KiB.".into());
    }
    let requested_permissions = file
        .permissions
        .iter()
        .map(|p| match p.as_str() {
            "turnText" => Ok(Permission::TurnText),
            _ => Err("O plugin pede uma permissão desconhecida."),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if file.command.values().any(|argv| !valid_command(argv)) {
        return Err(
            "O comando precisa de um programa dentro do pacote e argumentos válidos.".into(),
        );
    }
    let command = file.command.remove(platform);
    let needs_process = offers.tools
        || offers.pending
        || !offers.events.is_empty()
        || !offers.lenses.is_empty()
        || !requested_permissions.is_empty();
    if command.is_none() && needs_process {
        return Err("Falta o comando do plugin para esta plataforma.".into());
    }
    Ok(Manifest {
        id: file.id,
        name: file.name,
        version: file.version,
        contract: file.contract,
        command,
        offers,
        requested_permissions,
    })
}
