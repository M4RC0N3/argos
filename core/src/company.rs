//! The company of a profile: its sectors, each with a chief and its fixed posts, and the services
//! every sector uses. A post's occupant is the rail row with the post's name, open or closed; a
//! task is a session opened for one job, hung on the post that looks after it (`post`), and every
//! other open session is the bench. The structure comes from `~/.config/perfis/empresa.json`,
//! which the perfis writes; nothing here names a profile. No IO.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::front::{last_state, same};
use crate::janus::Activity;
use crate::name::validate_name;

/// How old a state line may be, in a session not at work, before the map says it went quiet.
pub const STALE_SECS: i64 = 2 * 3600;

/// The cargo of a sector's chief.
pub const CHIEF: &str = "chefe";

/// One fixed post.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Post {
    /// The occupant's session name.
    pub name: String,
    /// `chefe`, `codigo`, `crescimento`, `loja`, `conteudo`; a service's is `servico`.
    pub role: String,
    /// What the rail and the map call it: the file's `rotulo`, else the cargo.
    pub label: String,
}

/// One sector: a product, its folders and its posts, the chief among them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sector {
    pub id: String,
    pub label: String,
    pub folders: Vec<String>,
    pub posts: Vec<Post>,
}

/// A profile's company.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Company {
    pub sectors: Vec<Sector>,
    pub services: Vec<Post>,
}

/// The company of `profile` in the perfis file's text: none when the file has no such profile.
/// Unknown keys (the perfis' `cargos` and `regras`) are left to whoever reads them.
pub fn from_json(text: &str, profile: &str) -> Result<Option<Company>, String> {
    #[derive(Deserialize)]
    struct FilePost {
        nome: String,
        cargo: Option<String>,
        rotulo: Option<String>,
    }
    #[derive(Deserialize)]
    struct FileSector {
        id: String,
        rotulo: Option<String>,
        #[serde(default)]
        pastas: Vec<String>,
        #[serde(default)]
        postos: Vec<FilePost>,
    }
    #[derive(Deserialize)]
    struct FileProfile {
        #[serde(default)]
        setores: Vec<FileSector>,
        #[serde(default)]
        servicos: Vec<FilePost>,
    }
    let mut file: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(text).map_err(|e| format!("A empresa não lê: {e}"))?;
    let Some(value) = file.remove(profile) else {
        return Ok(None);
    };
    let file: FileProfile =
        serde_json::from_value(value).map_err(|e| format!("A empresa não lê: {e}"))?;
    let mut names = BTreeSet::new();
    let mut post = |p: FilePost, service: bool| -> Result<Post, String> {
        validate_name(&p.nome).map_err(|_| format!("Posto com nome fora da regra: {}", p.nome))?;
        if !names.insert(p.nome.clone()) {
            return Err(format!("Posto repetido: {}", p.nome));
        }
        let role = if service {
            "servico".to_string()
        } else {
            p.cargo.unwrap_or_default()
        };
        let label = p.rotulo.unwrap_or_else(|| role.clone());
        Ok(Post {
            name: p.nome,
            role,
            label,
        })
    };
    let mut sectors = Vec::new();
    for s in file.setores {
        let posts = s
            .postos
            .into_iter()
            .map(|p| post(p, false))
            .collect::<Result<Vec<_>, _>>()?;
        if posts.iter().filter(|p| p.role == CHIEF).count() != 1 {
            return Err(format!("O setor {} pede um chefe, e só um.", s.id));
        }
        sectors.push(Sector {
            label: s.rotulo.unwrap_or_else(|| s.id.clone()),
            id: s.id,
            folders: s.pastas,
            posts,
        });
    }
    let services = file
        .servicos
        .into_iter()
        .map(|p| post(p, true))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(Company { sectors, services }))
}

/// The model and effort a role's session is born with, from the perfis `cargos` key. Either one
/// outside its rule is left out, and the session takes the profile's.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cargo {
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// The efforts Claude Code takes with `--effort`.
const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

/// The `cargos` entry of `role` in the company file of `profile`.
pub fn cargo(text: &str, profile: &str, role: &str) -> Cargo {
    let Ok(file) = serde_json::from_str::<serde_json::Value>(text) else {
        return Cargo::default();
    };
    let entry = &file[profile]["cargos"][role];
    let model = entry["modelo"].as_str().filter(|m| {
        !m.is_empty()
            && m.len() <= 80
            && m.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-._[]".contains(c))
    });
    let effort = entry["esforco"].as_str().filter(|e| EFFORTS.contains(e));
    Cargo {
        model: model.map(str::to_string),
        effort: effort.map(str::to_string),
    }
}

/// Each sector's chief with the folder it opens in, the sector's first: every sector with a
/// folder, or with `on`, only the sectors named there.
pub fn chiefs<'a>(
    company: &'a Company,
    on: Option<&BTreeSet<String>>,
) -> Vec<(&'a Sector, &'a Post, String)> {
    company
        .sectors
        .iter()
        .filter(|s| on.is_none_or(|on| on.contains(&s.id)))
        .filter_map(|s| {
            let chief = s.posts.iter().find(|p| p.role == CHIEF)?;
            Some((s, chief, s.folders.first()?.clone()))
        })
        .collect()
}

/// Where a post's occupant opens with a new conversation (the morning, the Ligar of its sector):
/// its row's folder `row` when it is one of the sector's `folders` or inside one, else the
/// sector's first folder, because the perfis post hook loads the role only inside the sector's
/// folders. Compared by the real path (`real`: links and `..`; None for a folder that is not
/// there, which holds nothing). A sector without folders leaves the row where it is. A resume
/// never moves: the conversation lives under the folder it began in.
pub fn post_folder<'a>(
    row: &'a str,
    folders: &'a [String],
    real: impl Fn(&str) -> Option<String>,
) -> &'a str {
    let Some(first) = folders.first() else {
        return row;
    };
    let Some(at) = real(row) else {
        return first;
    };
    let inside = folders.iter().filter_map(|f| real(f)).any(|f| {
        let base = f.trim_end_matches('/');
        at == f || at.starts_with(&format!("{base}/"))
    });
    if inside { row } else { first }
}

/// The first message a chief is born with, when the company opens it and every morning.
pub fn wake_chief(sector: &str) -> String {
    format!(
        "A empresa do setor {sector} está ligada. Faça o despertar do seu papel: os Fatos do dia e \
         a mesa do setor, as Pendências de cada posto e a linha de Estado de cada posto e tarefa. \
         Depois escreva na mesa a ordem do dia."
    )
}

/// What a chief is told when its sector is turned off. A model cannot type `/exit` to itself:
/// the argosd does, once the chief rests after this turn.
pub const CLOSE_CHIEF: &str = "A empresa vai desligar. Escreva na mesa o estado de cada frente do \
    setor (o posto, a frente, o próximo passo, quem espera). O Argos fecha esta sessão quando você \
    terminar.";

/// The first message of a post's occupant reborn in the morning (a chief gets `wake_chief`).
pub const WAKE_POST: &str =
    "Novo dia: faça o despertar do seu cargo, e então siga a frente do seu posto.";

/// A session's last state line, the fields the map shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// andando, esperando, feito or livre: an `igual` line is not a line here.
    pub word: String,
    pub front: Option<String>,
    pub next: Option<String>,
    /// What `espera:` says: `ele`, `central`, a session, `fora: …`.
    pub wait: Option<String>,
    /// When the answer that carried it arrived, in Unix seconds.
    pub at: i64,
    /// The conversation of the turn that carried it: a done line answers only that conversation's
    /// asks (the Panorama), whatever the row's conversation is now. None when no turn said it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// What `prazo:` says, as written (`dd/mm` or `dd/mm hh:mm`, his clock): the watcher reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// What `prova:` says: its first word is the kind (rodei, vi, inferi, nada).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
    /// What `segue:` says: what goes on while it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goes_on: Option<String>,
}

/// The last state line of an answer that arrived at `at`. An `igual` line says nothing changed,
/// so it is none, and the line before it stays (as in `front.rs`).
pub fn line(text: &str, at: i64) -> Option<Line> {
    let rest = last_state(text)?;
    let mut parts = rest.split('·').map(str::trim);
    let word = parts.next().unwrap_or("").to_string();
    if word == "igual" {
        return None;
    }
    let mut fields: BTreeMap<&str, String> = BTreeMap::new();
    for part in parts {
        if let Some((k, v)) = part.split_once(':') {
            let v = v.trim();
            if !v.is_empty() {
                fields.entry(k.trim()).or_insert_with(|| v.to_string());
            }
        }
    }
    Some(Line {
        word,
        front: fields.remove("frente"),
        next: fields.remove("próximo"),
        wait: fields.remove("espera"),
        at,
        conversation: None,
        due: fields.remove("prazo"),
        proof: fields.remove("prova"),
        goes_on: fields.remove("segue"),
    })
}

/// Apply a complete accepted turn of `conversation` without refreshing the timestamp of an
/// unchanged state: an `igual` keeps the line before, with its time and its conversation.
pub fn update_line(current: &mut Option<Line>, text: &str, at: i64, conversation: &str) {
    if let Some(next) = line(text, at) {
        *current = Some(Line {
            conversation: Some(conversation.to_string()),
            ..next
        });
    }
}

/// One rail row, as far as the company goes.
#[derive(Debug, Clone)]
pub struct Row<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub open: bool,
    /// The post whose task this session is, as the registry keeps it.
    pub post: Option<&'a str>,
    pub activity: Option<Activity>,
    /// Its last turn ended in a failure (`fell`): it waits, with nothing in the middle.
    pub fell: bool,
    pub line: Option<&'a Line>,
    /// His open requests in this row.
    pub pending: u32,
    /// When the session's process started in this life of argosd (Unix seconds); none when not
    /// known.
    pub born: Option<i64>,
}

/// A post on the map: its occupant's key, if a row has its name, and the open tasks hung on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostView {
    pub name: String,
    pub role: String,
    pub label: String,
    pub holder: Option<String>,
    pub tasks: Vec<String>,
}

/// A sector on the map, with its counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectorView {
    pub id: String,
    pub label: String,
    pub posts: Vec<PostView>,
    /// Its open sessions: occupants and tasks.
    pub sessions: u32,
    pub waiting: u32,
    pub stuck: u32,
    /// Posts no row has the name of.
    pub to_hire: u32,
}

/// The whole map, with the keys of the open sessions that wait on him, are stuck or are done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanyView {
    pub sectors: Vec<SectorView>,
    pub services: Vec<PostView>,
    pub bench: Vec<String>,
    pub waiting: Vec<String>,
    pub stuck: Vec<String>,
    pub done: Vec<String>,
}

/// Whether a session waits on him: its last state line says `espera: ele`. A request of his open
/// in the Pendências do Argos is a number on the row and no more (his answer of 23/11): the list
/// is only emptied by him, so nearly every session had one open, and gold said nothing.
pub fn waits_on_him(row: &Row) -> bool {
    row.line
        .and_then(|l| l.wait.as_deref())
        .is_some_and(|w| w.trim() == "ele")
}

/// Whether a session's last turn ended in a failure: the state comes as waiting, as a question
/// or a permission does, and only the reason tells them apart.
pub fn fell(activity: Option<Activity>, reason: Option<&str>) -> bool {
    activity == Some(Activity::Waiting) && reason == Some("failed")
}

/// Whether a session is stuck on its own: stopped with no state line more than `STALE_SECS`
/// after its process started, waiting without saying on whom, or a line older than `STALE_SECS`
/// in a session not at work (unless it waits on him with a request open). A `feito` or `livre`
/// line is never stuck. A session in the middle of a turn (opening, at work, at a question or a
/// permission) with no line yet has not had its say; one whose turn fell is in the middle of
/// nothing, however young. With no birth known, a stopped session with no line is stuck.
pub fn stuck_alone(row: &Row, now: i64) -> bool {
    let Some(line) = row.line else {
        if row.fell {
            return true;
        }
        let amid = matches!(
            row.activity,
            Some(Activity::Starting | Activity::Working | Activity::Waiting)
        );
        let young = row.born.is_some_and(|born| now - born <= STALE_SECS);
        return !amid && !young;
    };
    if matches!(line.word.as_str(), "feito" | "livre") {
        return false;
    }
    if line.word == "esperando" && line.wait.is_none() {
        return true;
    }
    let quiet = now - line.at > STALE_SECS && row.activity != Some(Activity::Working);
    quiet && !(waits_on_him(row) && row.pending > 0)
}

/// The map: every post, its occupant and tasks, the bench, and who waits, is stuck or is done.
/// Two open sessions of one sector with the same front (`front::same`) are both stuck.
pub fn view(company: &Company, rows: &[Row], now: i64) -> CompanyView {
    let holder = |name: &str| {
        rows.iter()
            .find(|r| r.name == name)
            .map(|r| r.key.to_string())
    };
    let open = |key: &str| rows.iter().any(|r| r.key == key && r.open);
    let post_view = |p: &Post| PostView {
        name: p.name.clone(),
        role: p.role.clone(),
        label: p.label.clone(),
        holder: holder(&p.name),
        tasks: rows
            .iter()
            .filter(|r| r.open && r.post == Some(p.name.as_str()) && r.name != p.name)
            .map(|r| r.key.to_string())
            .collect(),
    };
    let mut placed: BTreeSet<String> = BTreeSet::new();
    let mut stuck: BTreeSet<String> = rows
        .iter()
        .filter(|r| r.open && stuck_alone(r, now))
        .map(|r| r.key.to_string())
        .collect();
    let waiting: BTreeSet<String> = rows
        .iter()
        .filter(|r| r.open && waits_on_him(r))
        .map(|r| r.key.to_string())
        .collect();
    let mut sectors = Vec::new();
    for s in &company.sectors {
        let posts: Vec<PostView> = s.posts.iter().map(post_view).collect();
        let members: Vec<String> = posts
            .iter()
            .flat_map(|p| p.holder.iter().filter(|k| open(k)).chain(p.tasks.iter()))
            .cloned()
            .collect();
        // The same front twice in one sector: both are stuck, for the chief to join or part.
        let mut fronts: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for r in rows.iter().filter(|r| members.iter().any(|k| k == r.key)) {
            let front = r
                .line
                .filter(|l| !matches!(l.word.as_str(), "feito" | "livre"))
                .and_then(|l| l.front.as_deref())
                .map(same)
                .filter(|f| !f.is_empty());
            if let Some(front) = front {
                fronts.entry(front).or_default().push(r.key);
            }
        }
        for keys in fronts.values().filter(|k| k.len() > 1) {
            stuck.extend(keys.iter().map(|k| k.to_string()));
        }
        let count =
            |set: &BTreeSet<String>| members.iter().filter(|k| set.contains(*k)).count() as u32;
        sectors.push(SectorView {
            id: s.id.clone(),
            label: s.label.clone(),
            sessions: members.len() as u32,
            waiting: count(&waiting),
            stuck: count(&stuck),
            to_hire: posts.iter().filter(|p| p.holder.is_none()).count() as u32,
            posts,
        });
        placed.extend(members);
    }
    let services: Vec<PostView> = company.services.iter().map(post_view).collect();
    for p in &services {
        placed.extend(p.holder.iter().filter(|k| open(k)).cloned());
        placed.extend(p.tasks.iter().cloned());
    }
    let in_order = |set: &BTreeSet<String>| -> Vec<String> {
        rows.iter()
            .filter(|r| set.contains(r.key))
            .map(|r| r.key.to_string())
            .collect()
    };
    CompanyView {
        sectors,
        services,
        bench: rows
            .iter()
            .filter(|r| r.open && !placed.contains(r.key))
            .map(|r| r.key.to_string())
            .collect(),
        waiting: in_order(&waiting),
        stuck: in_order(&stuck),
        done: rows
            .iter()
            .filter(|r| r.open && r.line.is_some_and(|l| l.word == "feito"))
            .map(|r| r.key.to_string())
            .collect(),
    }
}

/// Whoever asks, through the MCP, to change the company of its own profile: the profile's central,
/// or a session by its name, which makes it a sector's chief when it holds that sector's `chefe`
/// post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asker<'a> {
    pub central: bool,
    pub name: &'a str,
}

/// Where a session is in the company now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place<'a> {
    /// The profile's central.
    Central,
    /// The occupant of this post: the row with the post's name.
    Holder(&'a str),
    /// A task hung on this post.
    Task(&'a str),
    /// None of the above, a `post` the company no longer has included.
    Bench,
}

/// A session that is neither the central nor a sector's chief asked to change the company.
pub const ONLY_CENTRAL_AND_CHIEF: &str =
    "Só a central e o chefe do setor mudam a empresa deste perfil.";

/// A chief asked for a session or a post outside its sector.
pub fn only_own_sector(sector: &str) -> String {
    format!("Um chefe só mexe nos postos do setor dele: {sector}.")
}

/// Where the session `name`, hung on `post` in the registry, is in `company`.
pub fn place_of<'a>(
    company: &'a Company,
    central: bool,
    name: &str,
    post: Option<&str>,
) -> Place<'a> {
    if central {
        return Place::Central;
    }
    let find = |wanted: &str| {
        company
            .sectors
            .iter()
            .flat_map(|s| s.posts.iter())
            .chain(company.services.iter())
            .find(|p| p.name == wanted)
            .map(|p| p.name.as_str())
    };
    if let Some(held) = find(name) {
        return Place::Holder(held);
    }
    post.and_then(find).map_or(Place::Bench, Place::Task)
}

/// The sector whose chief `name` is.
/// The sector whose `chefe` post is `name`'s, in `company`.
pub fn chief_of<'a>(company: &'a Company, name: &str) -> Option<&'a Sector> {
    company
        .sectors
        .iter()
        .find(|s| s.posts.iter().any(|p| p.role == CHIEF && p.name == name))
}

/// Whether `asker` may hang the session at `from` on the post `to`, or release it to the bench
/// (`to: None`). The central moves anyone to any post of its company; a sector's chief moves a
/// bench session or a task of its sector onto a post of its sector, or a task of its sector to the
/// bench, and nothing else; every other session only reads. The post `to` is known to exist.
pub fn may_assign(
    company: &Company,
    asker: &Asker<'_>,
    from: &Place<'_>,
    to: Option<&str>,
) -> Result<(), String> {
    if asker.central {
        return Ok(());
    }
    let sector = chief_of(company, asker.name).ok_or(ONLY_CENTRAL_AND_CHIEF)?;
    let ours = |post: &str| sector.posts.iter().any(|p| p.name == post);
    let from_ok = match from {
        Place::Bench => true,
        Place::Task(post) => ours(post),
        Place::Central | Place::Holder(_) => false,
    };
    if from_ok && to.is_none_or(ours) {
        Ok(())
    } else {
        Err(only_own_sector(&sector.id))
    }
}

/// The id of the sector whose chief `name` is, in the company of `profile` in the perfis file's
/// `text`: a session with that name is taught the board (`ARGOS_CHIEF`). None for any other name,
/// a profile with no company or a file that does not read.
pub fn chief_sector(text: &str, profile: &str, name: &str) -> Option<String> {
    let company = from_json(text, profile).ok().flatten()?;
    chief_of(&company, name).map(|s| s.id.clone())
}

/// Whether `name` is a post's, in a sector or a service: a session with that name is its
/// occupant, so `argos_open` never opens one.
pub fn is_post(view: &CompanyView, name: &str) -> bool {
    view.sectors
        .iter()
        .flat_map(|s| s.posts.iter())
        .chain(view.services.iter())
        .any(|p| p.name == name)
}

/// Whether `name` is a post's in the company of any profile of the perfis file's `text`: a
/// session name is one on the whole rail, every profile's, so a row with that name in another
/// profile's folder would still be the one `open_post` finds. A profile whose company does not
/// read says nothing.
pub fn is_post_anywhere(text: &str, name: &str) -> bool {
    let Ok(serde_json::Value::Object(profiles)) = serde_json::from_str(text) else {
        return false;
    };
    profiles.keys().any(|profile| {
        from_json(text, profile).is_ok_and(|c| {
            c.is_some_and(|c| {
                c.sectors
                    .iter()
                    .flat_map(|s| s.posts.iter())
                    .chain(c.services.iter())
                    .any(|p| p.name == name)
            })
        })
    })
}

/// Whether the perfis file's `text` reads: an object whose every profile's company reads. Only
/// such a text is kept as the last good one (`may_take_name`).
pub fn reads_well(text: &str) -> bool {
    let Ok(serde_json::Value::Object(profiles)) = serde_json::from_str(text) else {
        return false;
    };
    profiles
        .keys()
        .all(|profile| from_json(text, profile).is_ok())
}

/// What `argos_open` says to a name that is a post's.
pub fn post_name_refused(name: &str) -> String {
    format!(
        "O nome {name} é de um posto da empresa: o ocupante de um posto abre com o ok dele, pela janela do Argos."
    )
}

/// What `argos_open` says to a post's name (slice 4): hiring goes through the central and his ok.
pub fn ask_central_to_hire(name: &str) -> String {
    format!(
        "O nome {name} é de um posto da empresa: peça à central o argos_company_hire, que pede o ok dele."
    )
}

/// The map as `argos_company` says it to an agent: each sector, on or off, with its posts, their
/// occupant or "a contratar" and their tasks, then the services and the bench, each session by
/// its name (`names`, by key) and marked when it waits on him, is stuck or is done.
pub fn text(view: &CompanyView, on: &[String], names: &BTreeMap<String, String>) -> String {
    let name = |key: &String| {
        let shown = names.get(key).unwrap_or(key);
        let mark = if view.waiting.contains(key) {
            " (espera por ele)"
        } else if view.stuck.contains(key) {
            " (travada)"
        } else if view.done.contains(key) {
            " (feito)"
        } else {
            ""
        };
        format!("{shown}{mark}")
    };
    let post = |p: &PostView| {
        let holder = p.holder.as_ref().map_or_else(
            || "a contratar".to_string(),
            |k| format!("ocupado por {}", name(k)),
        );
        let tasks = if p.tasks.is_empty() {
            String::new()
        } else {
            let all: Vec<String> = p.tasks.iter().map(name).collect();
            format!("; tarefas: {}", all.join(", "))
        };
        format!("- posto {} ({}): {holder}{tasks}", p.name, p.label)
    };
    let mut out = Vec::new();
    for s in &view.sectors {
        let state = if on.contains(&s.id) {
            "ligado"
        } else {
            "desligado"
        };
        out.push(format!("Setor {} ({}), {state}:", s.label, s.id));
        out.extend(s.posts.iter().map(post));
    }
    if !view.services.is_empty() {
        out.push("Serviços:".into());
        out.extend(view.services.iter().map(post));
    }
    let bench: Vec<String> = view.bench.iter().map(name).collect();
    out.push(if bench.is_empty() {
        "Bancada: ninguém.".to_string()
    } else {
        format!("Bancada: {}.", bench.join(", "))
    });
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"{
      "perfil-inventado": {
        "setores": [
          {"id": "loja", "rotulo": "A loja", "pastas": ["/r/apps/loja"], "regras": "/r/setores/loja.md",
           "postos": [
             {"nome": "loja-chefe", "cargo": "chefe"},
             {"nome": "loja-codigo", "cargo": "codigo"},
             {"nome": "loja-vendas", "cargo": "crescimento", "rotulo": "vendas"}
           ]},
          {"id": "base", "pastas": ["/r/infra"],
           "postos": [
             {"nome": "base-chefe", "cargo": "chefe"},
             {"nome": "base-infra", "cargo": "codigo", "rotulo": "infra"}
           ]}
        ],
        "servicos": [{"nome": "balcao-inventado", "rotulo": "balcão"}],
        "cargos": {"chefe": {"modelo": "x", "arquivos": ["/r/chefe.md"]}}
      }
    }"#;

    fn company() -> Company {
        from_json(FILE, "perfil-inventado").unwrap().unwrap()
    }

    #[test]
    fn chief_sector_names_only_a_chief() {
        assert_eq!(
            chief_sector(FILE, "perfil-inventado", "loja-chefe").as_deref(),
            Some("loja")
        );
        assert_eq!(
            chief_sector(FILE, "perfil-inventado", "base-chefe").as_deref(),
            Some("base")
        );
        for name in ["loja-codigo", "balcao-inventado", "central", "outra"] {
            assert_eq!(chief_sector(FILE, "perfil-inventado", name), None, "{name}");
        }
        assert_eq!(chief_sector(FILE, "outro-perfil", "loja-chefe"), None);
        assert_eq!(chief_sector("{", "perfil-inventado", "loja-chefe"), None);
    }

    fn ln(word: &str, front: Option<&str>, wait: Option<&str>, at: i64) -> Line {
        Line {
            word: word.into(),
            front: front.map(Into::into),
            next: None,
            wait: wait.map(Into::into),
            at,
            conversation: None,
            ..Line::default()
        }
    }

    fn row<'a>(
        key: &'a str,
        name: &'a str,
        post: Option<&'a str>,
        line: Option<&'a Line>,
    ) -> Row<'a> {
        Row {
            key,
            name,
            open: true,
            post,
            activity: Some(Activity::Idle),
            fell: false,
            line,
            pending: 0,
            born: None,
        }
    }

    const NOW: i64 = 1_000_000;

    #[test]
    fn the_file_gives_the_sectors_posts_and_services_and_ignores_the_perfis_keys() {
        let c = company();
        assert_eq!(c.sectors.len(), 2);
        assert_eq!(c.sectors[0].label, "A loja");
        assert_eq!(c.sectors[1].label, "base");
        assert_eq!(c.sectors[0].posts[2].label, "vendas");
        assert_eq!(c.sectors[0].posts[1].label, "codigo");
        assert_eq!(
            c.services[0],
            Post {
                name: "balcao-inventado".into(),
                role: "servico".into(),
                label: "balcão".into()
            }
        );
        assert_eq!(from_json(FILE, "outro").unwrap(), None);
    }

    #[test]
    fn a_bad_name_central_a_repeated_post_or_a_sector_without_a_chief_is_refused() {
        let with = |posts: &str, services: &str| {
            format!(
                r#"{{"p": {{"setores": [{{"id": "s", "postos": [{posts}]}}], "servicos": [{services}]}}}}"#
            )
        };
        let chief = r#"{"nome": "s-chefe", "cargo": "chefe"}"#;
        assert!(from_json(&with(chief, ""), "p").unwrap().is_some());
        assert!(
            from_json(
                &with(
                    &format!(r#"{chief}, {{"nome": "Maiuscula", "cargo": "codigo"}}"#),
                    ""
                ),
                "p"
            )
            .is_err()
        );
        assert!(
            from_json(
                &with(
                    &format!(r#"{chief}, {{"nome": "central", "cargo": "codigo"}}"#),
                    ""
                ),
                "p"
            )
            .is_err()
        );
        assert!(from_json(&with(chief, r#"{"nome": "s-chefe"}"#), "p").is_err());
        assert!(from_json(&with(r#"{"nome": "s-codigo", "cargo": "codigo"}"#, ""), "p").is_err());
        assert!(from_json(&with(&format!("{chief}, {chief}"), ""), "p").is_err());
    }

    #[test]
    fn a_state_line_gives_its_fields_and_the_time() {
        let text = "Feito.\n\n> **Estado:** esperando · frente: a vitrine · próximo: o ok dele · espera: ele · prova: vi\n";
        assert_eq!(
            line(text, 42),
            Some(Line {
                word: "esperando".into(),
                front: Some("a vitrine".into()),
                next: Some("o ok dele".into()),
                wait: Some("ele".into()),
                at: 42,
                conversation: None,
                proof: Some("vi".into()),
                ..Line::default()
            })
        );
        assert_eq!(line("Sem linha.", 42), None);
        assert_eq!(line("Nada.\n\n> **Estado:** igual\n", 42), None);
    }

    #[test]
    fn a_state_line_keeps_its_due_its_proof_and_what_goes_on() {
        let waits = "> **Estado:** esperando · frente: a vitrine · próximo: o ok dele · espera: ele · segue: o passo 3 · prazo: 02/12 14:00\n";
        let l = line(waits, 42).unwrap();
        assert_eq!(l.due.as_deref(), Some("02/12 14:00"));
        assert_eq!(l.goes_on.as_deref(), Some("o passo 3"));
        assert_eq!(l.proof, None);
        let done = "> **Estado:** feito · frente: a vitrine · prova: inferi, nenhum vigia avisou\n";
        let l = line(done, 42).unwrap();
        assert_eq!(l.proof.as_deref(), Some("inferi, nenhum vigia avisou"));
        assert_eq!((l.due, l.goes_on), (None, None));
        // A line kept before these fields still reads, without them.
        let old: Line = serde_json::from_str(
            r#"{"word":"andando","front":null,"next":null,"wait":null,"at":1}"#,
        )
        .unwrap();
        assert_eq!((old.due, old.proof, old.goes_on), (None, None, None));
    }

    #[test]
    fn a_line_keeps_the_conversation_of_the_turn_that_said_it() {
        // Review of #156: after a /resume, the row's conversation now is not the one its line was
        // said in, and a done line must answer only the asks of its own conversation.
        let answer = |rest: &str| format!("Texto.\n\n> **Estado:** {rest}\n");
        let mut state = None;
        update_line(
            &mut state,
            &answer("feito · frente: a vitrine · prova: vi"),
            NOW - 60,
            "c-velha",
        );
        update_line(&mut state, &answer("igual"), NOW, "c-nova");
        let kept = state.clone().expect("the line before igual");
        assert_eq!(
            (kept.word.as_str(), kept.conversation.as_deref()),
            ("feito", Some("c-velha"))
        );
        update_line(
            &mut state,
            &answer("andando · frente: as fotos · prova: vi"),
            NOW,
            "c-nova",
        );
        assert_eq!(
            state.and_then(|l| l.conversation).as_deref(),
            Some("c-nova")
        );
        // a line read with no turn behind it says no conversation
        assert_eq!(
            line(&answer("feito · prova: vi"), NOW).and_then(|l| l.conversation),
            None
        );
    }

    #[test]
    fn an_igual_line_after_another_leaves_the_other_as_the_line() {
        let answer = |rest: &str| format!("Texto.\n\n> **Estado:** {rest}\n");
        let done = answer("feito · frente: a vitrine · prova: vi");
        let waits =
            answer("esperando · frente: a vitrine · próximo: o ok · espera: ele · prova: vi");
        let same = answer("igual");
        let at = NOW - 3 * 3600;
        let picked = |first: &str| {
            let mut state = None;
            update_line(&mut state, first, at, "c1");
            update_line(&mut state, &same, NOW - 60, "c1");
            state.expect("the line before igual")
        };

        let feito = picked(&done);
        assert_eq!((feito.word.as_str(), feito.at), ("feito", at));
        let c = company();
        let v = view(
            &c,
            &[row("k1", "t1", Some("loja-codigo"), Some(&feito))],
            NOW,
        );
        assert_eq!(
            (v.done.clone(), v.stuck.clone()),
            (vec!["k1".to_string()], vec![])
        );

        let waiting = picked(&waits);
        assert_eq!(waiting.wait.as_deref(), Some("ele"));
        let v = view(
            &c,
            &[row("k1", "t1", Some("loja-codigo"), Some(&waiting))],
            NOW,
        );
        assert_eq!(v.waiting, ["k1"]);

        assert_eq!(waiting.front.as_deref(), Some("a vitrine"));
        let twin = ln("andando", Some("A vitrine"), None, NOW);
        let v = view(
            &c,
            &[
                row("k1", "t1", Some("loja-codigo"), Some(&waiting)),
                row("k2", "t2", Some("loja-vendas"), Some(&twin)),
            ],
            NOW,
        );
        assert_eq!(v.stuck, ["k1", "k2"]);

        let mut state = None;
        update_line(&mut state, &same, NOW, "c1");
        assert_eq!(state, None);
    }

    #[test]
    fn the_occupant_has_the_posts_name_open_or_closed_and_a_post_without_one_is_to_hire() {
        let c = company();
        let mut closed = row("k1", "loja-codigo", None, None);
        closed.open = false;
        let v = view(&c, &[closed], NOW);
        let loja = &v.sectors[0];
        assert_eq!(loja.posts[1].holder.as_deref(), Some("k1"));
        assert_eq!(loja.posts[0].holder, None);
        assert_eq!(loja.to_hire, 2);
        assert_eq!(loja.sessions, 0, "a closed occupant is not an open session");
    }

    #[test]
    fn a_task_hangs_on_its_post_and_every_other_open_session_is_the_bench() {
        let c = company();
        let l = ln("andando", Some("x"), None, NOW);
        let rows = [
            row("k1", "loja-codigo", None, Some(&l)),
            row("k2", "uma-tarefa", Some("loja-codigo"), Some(&l)),
            row("k3", "solta", None, Some(&l)),
            row("k4", "de-posto-que-nao-existe", Some("sumiu"), Some(&l)),
        ];
        let v = view(&c, &rows, NOW);
        assert_eq!(v.sectors[0].posts[1].tasks, ["k2"]);
        assert_eq!(v.sectors[0].sessions, 2);
        assert_eq!(v.bench, ["k3", "k4"]);
    }

    #[test]
    fn waiting_on_him_is_what_the_last_state_line_says() {
        let ele = ln("esperando", Some("x"), Some("ele"), NOW);
        let central = ln("esperando", Some("x"), Some("central"), NOW);
        assert!(waits_on_him(&row("k", "n", None, Some(&ele))));
        assert!(!waits_on_him(&row("k", "n", None, Some(&central))));
        // His answer of 23/11: a request open in the Pendências do Argos is a number on the row,
        // not gold. Measured that night on his rail: 16 of 21 sessions had one open (918 in all,
        // since nobody takes them off the list), and 4 said `espera: ele`.
        let mut asked = row("k", "n", None, Some(&central));
        asked.pending = 3;
        assert!(!waits_on_him(&asked));
        let mut silent = row("k", "n", None, None);
        silent.pending = 3;
        assert!(!waits_on_him(&silent));
    }

    #[test]
    fn a_session_in_the_middle_of_a_turn_is_not_stuck_for_having_no_line() {
        // Seen with his rail on 23/11: a session opened minutes before, still on its first answer,
        // was drawn as stuck, "sem linha de Estado". It has not had the chance to say where it stands.
        for activity in [Activity::Starting, Activity::Working, Activity::Waiting] {
            let mut young = row("k", "n", None, None);
            young.activity = Some(activity);
            assert!(!stuck_alone(&young, NOW), "{activity:?}");
        }
        // Mutation: no line never stuck -> a session that stopped without a word is not seen.
        for activity in [Activity::Idle, Activity::Background, Activity::Unknown] {
            let mut stopped = row("k", "n", None, None);
            stopped.activity = Some(activity);
            assert!(stuck_alone(&stopped, NOW), "{activity:?}");
        }
    }

    #[test]
    fn a_stopped_session_with_no_line_gets_two_hours_from_its_birth() {
        // Seen after the restart of 25/11 at 11:33: the 12 sessions the Retomar todas brought back
        // at 11:36 had no line yet (the lines live in memory and the restart forgot them), rested
        // without a turn, and the map drew all 12 as stuck. A session gets the same two hours a
        // line gets before it is called quiet.
        let mut resumed = row("k", "n", None, None);
        resumed.born = Some(NOW - 60);
        // Mutation: the birth not read -> every session brought back by a restart is stuck.
        assert!(!stuck_alone(&resumed, NOW));
        resumed.born = Some(NOW - STALE_SECS);
        assert!(!stuck_alone(&resumed, NOW));
        // Mutation: the birth spares a session forever -> one that never said a word is not seen.
        resumed.born = Some(NOW - STALE_SECS - 1);
        assert!(stuck_alone(&resumed, NOW));
        // With no birth known, today's rule: stopped with no line is stuck.
        resumed.born = None;
        assert!(stuck_alone(&resumed, NOW));
        // A session that fell is in the middle of nothing, however young.
        let mut fallen = row("k", "n", None, None);
        fallen.activity = Some(Activity::Waiting);
        fallen.fell = true;
        fallen.born = Some(NOW - 60);
        // Mutation: the birth read before the fall -> a turn that fell on its first answer waits
        // two hours to be seen.
        assert!(stuck_alone(&fallen, NOW));
        // A young session with an old line is read by its line, not its birth.
        let old = ln("andando", Some("x"), None, NOW - STALE_SECS - 1);
        let mut lined = row("k", "n", None, Some(&old));
        lined.born = Some(NOW - 60);
        assert!(stuck_alone(&lined, NOW));
    }

    #[test]
    fn a_session_that_fell_with_no_line_is_stuck() {
        // A turn that ended in a failure comes as waiting too, with the reason `failed`: nothing
        // is in the middle, and the session never said where it stands.
        assert!(fell(Some(Activity::Waiting), Some("failed")));
        for why in [Some("question"), Some("permission"), None] {
            assert!(!fell(Some(Activity::Waiting), why), "{why:?}");
        }
        // The reason of an older state is not read under another one.
        assert!(!fell(Some(Activity::Idle), Some("failed")));
        assert!(!fell(None, Some("failed")));

        let mut fallen = row("k", "n", None, None);
        fallen.activity = Some(Activity::Waiting);
        fallen.fell = true;
        // Mutation: every waiting read as the middle of a turn -> a session that fell on its first
        // answer is drawn as if it were still answering.
        assert!(stuck_alone(&fallen, NOW));
    }

    #[test]
    fn each_way_of_being_stuck() {
        // no state line
        assert!(stuck_alone(&row("k", "n", None, None), NOW));
        // waiting without saying on whom
        let nobody = ln("esperando", Some("x"), None, NOW);
        assert!(stuck_alone(&row("k", "n", None, Some(&nobody)), NOW));
        // a line older than 2 h in a session not at work
        let old = ln("andando", Some("x"), None, NOW - STALE_SECS - 1);
        assert!(stuck_alone(&row("k", "n", None, Some(&old)), NOW));
        // the same old line in a session at work is not
        let mut working = row("k", "n", None, Some(&old));
        working.activity = Some(Activity::Working);
        assert!(!stuck_alone(&working, NOW));
        // an old wait on him with a request open is not
        let waits = ln("esperando", Some("x"), Some("ele"), NOW - STALE_SECS - 1);
        let mut asked = row("k", "n", None, Some(&waits));
        asked.pending = 1;
        assert!(!stuck_alone(&asked, NOW));
        // Mutation: any old line that waits on him spared -> a session he already answered, parked
        // for hours, is never seen.
        assert!(stuck_alone(&row("k", "n", None, Some(&waits)), NOW));
        // Mutation: any old line with a request open spared -> on his rail of 23/11, with a request
        // open in 16 of 21 sessions, nearly nothing parked would ever be stuck.
        let other = ln(
            "esperando",
            Some("x"),
            Some("central"),
            NOW - STALE_SECS - 1,
        );
        let mut listed = row("k", "n", None, Some(&other));
        listed.pending = 1;
        assert!(stuck_alone(&listed, NOW));
        // done or free is never stuck, however old
        let done = ln("feito", Some("x"), None, NOW - 10 * STALE_SECS);
        assert!(!stuck_alone(&row("k", "n", None, Some(&done)), NOW));
        // a fresh line going on is not
        let fresh = ln("andando", Some("x"), None, NOW - 60);
        assert!(!stuck_alone(&row("k", "n", None, Some(&fresh)), NOW));
    }

    #[test]
    fn two_sessions_of_one_sector_on_the_same_front_are_stuck_even_on_two_posts() {
        let c = company();
        let a = ln("andando", Some("A vitrine nova"), None, NOW);
        let b = ln("esperando", Some("a vitrine-nova"), Some("ele"), NOW);
        let other = ln("andando", Some("A vitrine nova"), None, NOW);
        let rows = [
            row("k1", "loja-codigo", None, Some(&a)),
            row("k2", "tarefa", Some("loja-vendas"), Some(&b)),
            row("k3", "base-infra", None, Some(&other)),
        ];
        let v = view(&c, &rows, NOW);
        assert_eq!(
            v.stuck,
            ["k1", "k2"],
            "another sector's same front is not this sector's"
        );
        assert_eq!(v.sectors[0].stuck, 2);
        assert_eq!(v.sectors[1].stuck, 0);
        assert_eq!(v.waiting, ["k2"]);
        assert_eq!(v.sectors[0].waiting, 1);
    }

    #[test]
    fn a_done_task_is_done_and_never_stuck() {
        let c = company();
        let done = ln("feito", Some("x"), None, NOW - 10 * STALE_SECS);
        let v = view(
            &c,
            &[row("k2", "tarefa", Some("loja-codigo"), Some(&done))],
            NOW,
        );
        assert_eq!(v.done, ["k2"]);
        assert!(v.stuck.is_empty());
    }
    #[test]
    fn a_role_gives_its_model_and_effort_from_the_perfis_cargos() {
        let file = r#"{"p": {"setores": [], "cargos": {
            "chefe": {"modelo": "modelo-inventado-1", "esforco": "high", "arquivos": ["/r/chefe.md"]},
            "codigo": {"esforco": "xhigh"},
            "loja": {"modelo": "um modelo; rm -rf /", "esforco": "demais"}}}}"#;
        assert_eq!(
            cargo(file, "p", "chefe"),
            Cargo {
                model: Some("modelo-inventado-1".into()),
                effort: Some("high".into())
            }
        );
        assert_eq!(
            cargo(file, "p", "codigo"),
            Cargo {
                model: None,
                effort: Some("xhigh".into())
            }
        );
        // a model or an effort outside the rule is left out, and the session takes the profile's
        assert_eq!(cargo(file, "p", "loja"), Cargo::default());
        assert_eq!(cargo(file, "p", "conteudo"), Cargo::default());
        assert_eq!(cargo(file, "outro", "chefe"), Cargo::default());
        assert_eq!(cargo("não é json", "p", "chefe"), Cargo::default());
    }

    #[test]
    fn the_chiefs_are_the_chief_post_of_each_sector_in_its_first_folder() {
        let c = company();
        let all: Vec<_> = chiefs(&c, None)
            .into_iter()
            .map(|(s, p, f)| (s.id.clone(), p.name.clone(), f))
            .collect();
        assert_eq!(
            all,
            [
                (
                    "loja".to_string(),
                    "loja-chefe".to_string(),
                    "/r/apps/loja".to_string()
                ),
                (
                    "base".to_string(),
                    "base-chefe".to_string(),
                    "/r/infra".to_string()
                ),
            ]
        );
        let on = BTreeSet::from(["base".to_string()]);
        let some: Vec<_> = chiefs(&c, Some(&on))
            .into_iter()
            .map(|(_, p, _)| p.name.clone())
            .collect();
        assert_eq!(some, ["base-chefe"]);
    }

    #[test]
    fn a_chief_wakes_to_its_sector_and_is_told_to_write_the_desk_before_closing() {
        let wake = wake_chief("A loja");
        assert!(
            wake.starts_with("A empresa do setor A loja está ligada."),
            "{wake}"
        );
        assert!(wake.contains("escreva na mesa a ordem do dia"), "{wake}");
        assert!(
            CLOSE_CHIEF.contains("Escreva na mesa o estado de cada frente"),
            "{CLOSE_CHIEF}"
        );
        assert!(CLOSE_CHIEF.ends_with("O Argos fecha esta sessão quando você terminar."));
        for text in [wake.as_str(), CLOSE_CHIEF, WAKE_POST] {
            assert!(!text.contains('\n') && !text.contains("  "), "{text}");
        }
    }

    #[test]
    fn a_session_is_the_central_a_posts_occupant_a_task_or_on_the_bench() {
        let c = company();
        assert_eq!(place_of(&c, true, "central", None), Place::Central);
        assert_eq!(
            place_of(&c, false, "loja-codigo", None),
            Place::Holder("loja-codigo")
        );
        assert_eq!(
            place_of(&c, false, "tarefa-um", Some("loja-codigo")),
            Place::Task("loja-codigo")
        );
        assert_eq!(
            place_of(&c, false, "tarefa-um", Some("posto-que-saiu")),
            Place::Bench
        );
        assert_eq!(place_of(&c, false, "tarefa-um", None), Place::Bench);
    }

    #[test]
    fn the_central_hangs_and_releases_anyone_on_any_post_of_its_company() {
        let c = company();
        let central = Asker {
            central: true,
            name: "central",
        };
        for (from, to) in [
            (Place::Bench, Some("base-infra")),
            (Place::Task("loja-codigo"), None),
            (Place::Task("loja-codigo"), Some("balcao-inventado")),
            (Place::Holder("loja-vendas"), Some("loja-codigo")),
        ] {
            assert_eq!(
                may_assign(&c, &central, &from, to),
                Ok(()),
                "{from:?} {to:?}"
            );
        }
    }

    #[test]
    fn a_chief_moves_only_the_bench_and_the_tasks_of_its_own_sector() {
        let c = company();
        let chief = Asker {
            central: false,
            name: "loja-chefe",
        };
        for (from, to) in [
            (Place::Bench, Some("loja-codigo")),
            (Place::Task("loja-vendas"), Some("loja-codigo")),
            (Place::Task("loja-codigo"), None),
            (Place::Task("loja-chefe"), Some("loja-vendas")),
        ] {
            assert_eq!(may_assign(&c, &chief, &from, to), Ok(()), "{from:?} {to:?}");
        }
        let outside = Err("Um chefe só mexe nos postos do setor dele: loja.".to_string());
        for (from, to) in [
            (Place::Bench, Some("base-infra")),
            (Place::Bench, Some("balcao-inventado")),
            (Place::Task("base-infra"), Some("loja-codigo")),
            (Place::Task("base-infra"), None),
            (Place::Task("balcao-inventado"), None),
            (Place::Holder("loja-codigo"), Some("loja-vendas")),
            (Place::Holder("base-chefe"), None),
            (Place::Central, Some("loja-codigo")),
        ] {
            assert_eq!(
                may_assign(&c, &chief, &from, to),
                outside,
                "{from:?} {to:?}"
            );
        }
    }

    #[test]
    fn an_occupant_a_task_or_a_bench_session_only_reads() {
        let c = company();
        for name in ["loja-codigo", "balcao-inventado", "tarefa-um"] {
            let asker = Asker {
                central: false,
                name,
            };
            assert_eq!(
                may_assign(&c, &asker, &Place::Bench, Some("loja-codigo")),
                Err(ONLY_CENTRAL_AND_CHIEF.to_string()),
                "{name}"
            );
        }
        assert_eq!(
            ONLY_CENTRAL_AND_CHIEF,
            "Só a central e o chefe do setor mudam a empresa deste perfil."
        );
    }

    #[test]
    fn the_map_for_an_agent_names_each_session_and_marks_who_waits_is_stuck_or_done() {
        let c = company();
        let rows = [
            row("k1", "loja-codigo", None, None),
            row("k2", "tarefa-um", Some("loja-codigo"), None),
            row("k3", "solta", None, None),
        ];
        let mut view = view(&c, &rows, NOW);
        view.waiting = vec!["k2".into()];
        view.stuck = vec!["k1".into()];
        view.done = vec!["k3".into()];
        let names = BTreeMap::from([
            ("k1".to_string(), "loja-codigo".to_string()),
            ("k2".to_string(), "tarefa-um".to_string()),
            ("k3".to_string(), "solta".to_string()),
        ]);
        let said = text(&view, &["loja".to_string()], &names);
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines[0], "Setor A loja (loja), ligado:");
        assert_eq!(lines[1], "- posto loja-chefe (chefe): a contratar");
        assert_eq!(
            lines[2],
            "- posto loja-codigo (codigo): ocupado por loja-codigo (travada); tarefas: tarefa-um (espera por ele)"
        );
        assert!(lines.contains(&"Setor base (base), desligado:"), "{said}");
        assert!(lines.contains(&"Serviços:"), "{said}");
        assert!(
            lines.contains(&"- posto balcao-inventado (balcão): a contratar"),
            "{said}"
        );
        assert_eq!(lines.last(), Some(&"Bancada: solta (feito)."));
    }

    #[test]
    fn a_name_is_a_posts_when_a_sector_or_a_service_has_it() {
        let c = company();
        let v = view(&c, &[], NOW);
        for name in ["loja-chefe", "base-infra", "balcao-inventado"] {
            assert!(is_post(&v, name), "{name}");
        }
        for name in ["loja-chefe-2", "tarefa-um", "central"] {
            assert!(!is_post(&v, name), "{name}");
        }
        assert_eq!(
            post_name_refused("loja-chefe"),
            "O nome loja-chefe é de um posto da empresa: o ocupante de um posto abre com o ok dele, pela janela do Argos."
        );
        // What `argos_open` says, from slice 4: where hiring goes.
        assert_eq!(
            ask_central_to_hire("loja-codigo"),
            "O nome loja-codigo é de um posto da empresa: peça à central o argos_company_hire, que pede o ok dele."
        );
    }

    #[test]
    fn a_name_is_a_posts_in_the_company_of_any_profile() {
        let two = r#"{
          "um": {"setores": [{"id": "s", "postos": [{"nome": "s-chefe", "cargo": "chefe"}]}]},
          "dois": {"setores": [], "servicos": [{"nome": "balcao-dois"}]}
        }"#;
        assert!(is_post_anywhere(two, "s-chefe"));
        assert!(is_post_anywhere(two, "balcao-dois"));
        assert!(is_post_anywhere(FILE, "loja-vendas"));
        assert!(!is_post_anywhere(two, "tarefa-um"));
        assert!(!is_post_anywhere("not json", "s-chefe"));
    }

    #[test]
    fn a_file_reads_well_only_when_every_profile_of_it_does() {
        assert!(reads_well(FILE));
        assert!(reads_well("{}"));
        assert!(!reads_well("{"));
        assert!(!reads_well("[]"));
        assert!(!reads_well(
            r#"{"um": {"setores": [{"id": "s", "postos": [{"nome": "Maiuscula", "cargo": "chefe"}]}]}}"#
        ));
    }

    /// A stand-in for the file system: `/h/atalho` a link to `/r/apps/loja`, and `/h/sumiu` gone.
    fn real(path: &str) -> Option<String> {
        if path.starts_with("/h/sumiu") {
            return None;
        }
        Some(match path.strip_prefix("/h/atalho") {
            Some(rest) => format!("/r/apps/loja{rest}"),
            None => path.trim_end_matches('/').to_string(),
        })
    }

    fn sector() -> Vec<String> {
        vec!["/r/apps/loja".to_string(), "/r/apps/loja-site".to_string()]
    }

    #[test]
    fn a_post_reborn_inside_a_sector_folder_keeps_its_folder() {
        let s = sector();
        assert_eq!(post_folder("/r/apps/loja", &s, real), "/r/apps/loja");
        assert_eq!(
            post_folder("/r/apps/loja/web", &s, real),
            "/r/apps/loja/web"
        );
        assert_eq!(
            post_folder("/r/apps/loja-site", &s, real),
            "/r/apps/loja-site"
        );
        assert_eq!(post_folder("/r/apps/loja/", &s, real), "/r/apps/loja/");
    }

    #[test]
    fn a_post_reborn_outside_its_sector_folders_opens_in_the_first() {
        let s = sector();
        assert_eq!(post_folder("/r", &s, real), "/r/apps/loja");
        assert_eq!(post_folder("/r/apps", &s, real), "/r/apps/loja");
        assert_eq!(post_folder("/r/apps/loja-velha", &s, real), "/r/apps/loja");
        assert_eq!(post_folder("/h/sumiu/loja", &s, real), "/r/apps/loja");
    }

    #[test]
    fn a_post_folder_is_compared_by_its_real_path() {
        let s = sector();
        assert_eq!(post_folder("/h/atalho/web", &s, real), "/h/atalho/web");
        let by_link = vec!["/h/atalho".to_string()];
        assert_eq!(
            post_folder("/r/apps/loja/web", &by_link, real),
            "/r/apps/loja/web"
        );
        let gone = vec!["/h/sumiu".to_string(), "/r/apps/loja".to_string()];
        assert_eq!(
            post_folder("/r/apps/loja/web", &gone, real),
            "/r/apps/loja/web"
        );
        assert_eq!(post_folder("/h/sumiu/web", &gone, real), "/h/sumiu");
    }

    #[test]
    fn a_post_of_a_sector_without_folders_keeps_its_folder() {
        assert_eq!(post_folder("/r/outra", &[], real), "/r/outra");
    }
}
