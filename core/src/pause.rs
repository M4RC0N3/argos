//! Pausing every session at once, and taking them back where they stopped (his words, 27/11:
//! "um botão de pause que pausa todas as sessões instantaneamente, liberando completamente a
//! maquina do argos para outros fins, e podendo retomar exatamente de onde pausar"; his choice of
//! the path, 28/11: "vamos com o caminho C no botão de pausa"). A row with something under way is
//! frozen (SIGSTOP down its process tree) and thawed in the reverse order; a row at rest closes by
//! the sleep path, losing nothing, and comes back through the waves. The rules live here, with no
//! IO.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::janus::Activity;
use crate::sleep::Row;

/// What an operation that would type into a paused row hears.
pub const PAUSED: &str = "A sessão está pausada.";

/// What a restart of argosd hears while a pause holds: a stopped tree left behind would die when
/// continued (its SIGHUP was only pending), losing what it did.
pub const RESTART_REFUSED: &str =
    "As sessões estão pausadas. Retome antes de reiniciar o processo de fundo.";

/// What removing Argos from the window hears while a pause holds, for the same reason.
pub const REMOVE_REFUSED: &str = "As sessões estão pausadas. Retome antes de remover o Argos.";

/// What any client but the window hears when it asks to pause or resume.
pub const ONLY_WINDOW: &str = "Só a janela do Argos pausa e retoma as sessões.";

/// What a pause hears when `paused.json` cannot be written: a process stopped with no record of it
/// would stay stopped after a fall, so nothing stops.
pub const NOT_KEPT: &str = "A pausa não foi gravada no disco; nada ficou pausado.";

/// What a pause hears when the table of processes cannot be read (`ps` did not answer, as with
/// the Mac in swap): no tree is known, so nothing stops, and nothing counts as frozen.
pub const NO_PROCESSES: &str =
    "A pausa não leu os processos (o ps não respondeu); nada ficou pausado.";

/// What a pause hears when it failed after rows at rest were told `/exit`: those close as he
/// closed them, not paused, and come back by "Retomar todas".
pub const NOT_HELD: &str =
    "A pausa não valeu: as sessões que estavam paradas fecharam e voltam pelo \"Retomar todas\".";

/// What a pause that failed says: `why`, unless `told_exit` rows at rest were already told `/exit`
/// and close (`NOT_HELD`), when "nada ficou pausado" would not be the whole truth.
pub fn not_held(told_exit: usize, why: &'static str) -> &'static str {
    if told_exit > 0 { NOT_HELD } else { why }
}

/// What a pause hears where a process cannot be stopped by a signal (Windows).
pub const UNAVAILABLE: &str = "A pausa ainda não existe neste sistema.";

/// The version of `paused.json` this argosd writes and reads whole.
pub const VERSION: u32 = 1;

/// The pid a signal may go to: above 1 and within a `pid_t`. Every signal goes through here, so a
/// pid read from a file never becomes `kill(0)` (the caller's process group), `kill(1)` or a
/// negative pid (`kill(-1)`: every process of the user).
pub fn signalable(pid: u32) -> Option<i32> {
    i32::try_from(pid).ok().filter(|p| *p > 1)
}

/// What becomes of an open row when he pauses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// At rest: it closes by the sleep path, with its conversation, and loses nothing.
    Close,
    /// Something under way, or a row that never closes: its process tree stops where it is.
    Freeze,
}

/// The fate of an open row. Only a row at rest with an empty box closes; the exceptions of sleep
/// (a post, `espera: ele`, a busy column terminal, the three hours) do not hold here, because
/// closing it loses nothing and he asked for the machine. The central never closes, and a forked
/// row's `/exit` would only detach its window, so both freeze.
pub fn fate(r: &Row) -> Fate {
    if r.activity == Some(Activity::Idle) && r.box_empty && !r.central && !r.forked {
        Fate::Close
    } else {
        Fate::Freeze
    }
}

/// Whether a frozen row is told, when it comes back, how long it stood still: only one at work,
/// whose command or answer met a clock outside it.
pub fn noted(r: &Row) -> bool {
    matches!(r.activity, Some(Activity::Working | Activity::Background))
}

/// Every process, as `ps` gives it: pid → (parent pid, command).
pub type Table = HashMap<u32, (u32, String)>;

/// The command `caffeinate`, which Claude Code keeps to hold the Mac awake: freezing it would let
/// the Mac sleep mid-pause, and it holds no work.
fn is_caffeinate(command: &str) -> bool {
    command.rsplit('/').next() == Some("caffeinate")
}

/// `root` and what runs below it, parents before children, in the order to stop them: the shell
/// first, so it never sees its child stop and takes the terminal back. A process in `outside`
/// (the Claude Code daemon and its workers) or a `caffeinate` stays running, with all below it.
pub fn freeze_order(root: u32, table: &Table, outside: &HashSet<u32>) -> Vec<u32> {
    let skip = |pid: u32| {
        signalable(pid).is_none()
            || outside.contains(&pid)
            || table.get(&pid).is_some_and(|(_, c)| is_caffeinate(c))
    };
    if !table.contains_key(&root) || skip(root) {
        return Vec::new();
    }
    let mut below: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&pid, &(parent, _)) in table {
        if pid != parent {
            below.entry(parent).or_default().push(pid);
        }
    }
    for kids in below.values_mut() {
        kids.sort_unstable();
    }
    let mut order = Vec::new();
    let mut seen = HashSet::from([root]);
    let mut next = VecDeque::from([root]);
    while let Some(pid) = next.pop_front() {
        order.push(pid);
        for &kid in below.get(&pid).into_iter().flatten() {
            if !skip(kid) && seen.insert(kid) {
                next.push_back(kid);
            }
        }
    }
    order
}

/// What becomes of a row the pause told `/exit` (at `typed_at`) that is still open: `before` is his
/// last key when it was typed, `last_key` his last key now, each as precise as the caller keeps it.
/// Any key of his since spares it (it freezes instead); so does work again. Otherwise it is ended
/// `sleep::EXIT_WITHIN` after, as a row going to sleep.
pub fn late<T: PartialEq>(
    typed_at: i64,
    now: i64,
    before: Option<T>,
    last_key: Option<T>,
    working: bool,
) -> crate::sleep::Late {
    if working || last_key != before {
        crate::sleep::Late::Spare
    } else {
        crate::sleep::late(typed_at, now, None, false)
    }
}

/// The order to continue what `freeze_order` stopped: children first, the shell last.
pub fn thaw_order(frozen: &[u32]) -> Vec<u32> {
    frozen.iter().rev().copied().collect()
}

/// A frozen row, as `paused.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frozen {
    pub key: String,
    /// It is told, on the way back, how long it stood still (`noted`).
    pub note: bool,
    /// Each stopped process, in the order it was stopped, with its start time (Unix seconds), so a
    /// pid another process took after a fall is never continued.
    pub procs: Vec<(u32, i64)>,
}

/// A pause that holds: `~/.argos/paused.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Paused {
    /// The file's version (`VERSION`): a file of another one reads only by `lenient`.
    pub v: u32,
    /// When he paused (Unix seconds).
    pub at: i64,
    pub frozen: Vec<Frozen>,
    /// The rows the pause closed, which come back through the waves.
    pub closed: Vec<String>,
}

impl Paused {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("a pause serializes")
    }

    /// The file whole, of this version, with nothing more and nothing missing.
    pub fn from_json(text: &str) -> Result<Paused, String> {
        let p: Paused = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if p.v != VERSION {
            return Err(format!("versão {}", p.v));
        }
        Ok(p)
    }
}

/// What can still be read of a file that does not read whole (another version, a field missing or
/// of the wrong type): every stopped process it names, so none stays stopped for good, and the
/// rows it closed. A part of the wrong shape is left out, and the rest kept; a pause with no time
/// takes `now`. None only when the text is no JSON object at all.
pub fn lenient(text: &str, now: i64) -> Option<Paused> {
    use serde_json::Value;
    let file: Value = serde_json::from_str(text).ok()?;
    let file = file.as_object()?;
    let list = |name: &str| {
        file.get(name)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let process = |p: &Value| -> Option<(u32, i64)> {
        match p.as_array()?.as_slice() {
            [pid, at] => Some((u32::try_from(pid.as_u64()?).ok()?, at.as_i64()?)),
            _ => None,
        }
    };
    let frozen = list("frozen")
        .iter()
        .filter_map(Value::as_object)
        .map(|f| Frozen {
            key: f
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            note: f.get("note").and_then(Value::as_bool).unwrap_or(false),
            procs: f
                .get("procs")
                .and_then(Value::as_array)
                .map(|ps| ps.iter().filter_map(process).collect())
                .unwrap_or_default(),
        })
        .collect();
    let closed = list("closed")
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    Some(Paused {
        v: VERSION,
        at: file.get("at").and_then(Value::as_i64).unwrap_or(now),
        frozen,
        closed,
    })
}

/// What argosd continues when it comes up with a pause on disk and its tree survived it: each
/// process whose start time is still the one kept, children first.
pub fn survivors(p: &Paused, started: impl Fn(u32) -> Option<i64>) -> Vec<u32> {
    let same: Vec<u32> = p
        .frozen
        .iter()
        .flat_map(|f| f.procs.iter())
        .filter(|&&(pid, at)| signalable(pid).is_some() && started(pid) == Some(at))
        .map(|&(pid, _)| pid)
        .collect();
    thaw_order(&same)
}

fn counted(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn joined(head: &str, parts: Vec<String>) -> String {
    if parts.is_empty() {
        format!("{head}.")
    } else {
        format!("{head}{}.", parts.join(", "))
    }
}

/// The band at the top of the window while a pause holds.
pub fn band(at_hhmm: &str, frozen: usize, closed: usize) -> String {
    let mut parts = Vec::new();
    if frozen > 0 {
        parts.push(counted(frozen, "congelada", "congeladas"));
    }
    if closed > 0 {
        parts.push(counted(closed, "fechada sem perda", "fechadas sem perda"));
    }
    let head = format!("Pausado desde {at_hhmm}");
    if parts.is_empty() {
        joined(&head, parts)
    } else {
        joined(&format!("{head}. "), parts)
    }
}

/// What the window says once he resumes: `back` thawed now, `queued` into the waves.
pub fn resuming(back: usize, queued: usize) -> String {
    let mut parts = Vec::new();
    if back > 0 {
        parts.push(counted(back, "voltou", "voltaram"));
    }
    if queued > 0 {
        parts.push(format!("{queued} na fila das ondas"));
    }
    if parts.is_empty() {
        "Retomando.".to_string()
    } else {
        joined("Retomando: ", parts)
    }
}

fn took(secs: i64) -> String {
    let minutes = secs.max(0) / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => "menos de 1 min".to_string(),
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// The note a frozen row at work reads on its way back, typed by the mail queue. `offset` is the
/// local time's distance from UTC, in seconds; a pause over a local midnight names the days.
pub fn back_note(from: i64, to: i64, offset: i64) -> String {
    let (a, b) = (
        crate::front::stamp(from, offset),
        crate::front::stamp(to, offset),
    );
    let ((day_a, hour_a), (day_b, hour_b)) = (a.split_at(5), b.split_at(5));
    let span = if day_a == day_b {
        format!("das {} às {}", hour_a.trim(), hour_b.trim())
    } else {
        format!(
            "das {} de {day_a} às {} de {day_b}",
            hour_a.trim(),
            hour_b.trim()
        )
    };
    format!(
        "O Argos pausou esta sessão {span} ({}), a pedido dele. O que estava em andamento ficou parado esse tempo: um comando que passou do prazo foi para o fundo do Claude Code, onde termina sozinho, e uma execução em outra máquina pode ter caído. Confira o que ficou antes de repetir.",
        took(to - from)
    )
}

/// What a SendMessage to a paused row ends with, once argosd kept the message.
pub fn kept(name: &str) -> String {
    format!(
        "A sessão {name} está pausada no Argos. O Argos guardou o recado e o entrega quando ele retomar. Não mande de novo."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::janus::Activity;
    use crate::sleep::Row;
    use std::collections::{HashMap, HashSet};

    fn row(activity: Option<Activity>) -> Row {
        Row {
            central: false,
            post: false,
            activity,
            since: Some(0),
            last_input: None,
            born: Some(0),
            waits_on_him: false,
            forked: false,
            terminal_busy: false,
            box_empty: true,
        }
    }

    #[test]
    fn a_row_at_rest_closes_whatever_keeps_it_from_sleeping() {
        assert_eq!(fate(&row(Some(Activity::Idle))), Fate::Close);
        for r in [
            Row {
                post: true,
                ..row(Some(Activity::Idle))
            },
            Row {
                waits_on_him: true,
                ..row(Some(Activity::Idle))
            },
            Row {
                terminal_busy: true,
                ..row(Some(Activity::Idle))
            },
            Row {
                since: None,
                born: None,
                last_input: Some(10),
                ..row(Some(Activity::Idle))
            },
        ] {
            assert_eq!(fate(&r), Fate::Close, "{r:?}");
        }
    }

    #[test]
    fn the_central_a_forked_row_and_a_row_with_something_under_way_freeze() {
        assert_eq!(
            fate(&Row {
                central: true,
                ..row(Some(Activity::Idle))
            }),
            Fate::Freeze
        );
        assert_eq!(
            fate(&Row {
                forked: true,
                ..row(Some(Activity::Idle))
            }),
            Fate::Freeze
        );
        assert_eq!(
            fate(&Row {
                box_empty: false,
                ..row(Some(Activity::Idle))
            }),
            Fate::Freeze
        );
        for a in [
            Some(Activity::Working),
            Some(Activity::Waiting),
            Some(Activity::Background),
            Some(Activity::Starting),
            Some(Activity::Unknown),
            None,
        ] {
            assert_eq!(fate(&row(a)), Fate::Freeze, "{a:?}");
        }
    }

    #[test]
    fn only_a_row_at_work_hears_where_it_was_on_the_way_back() {
        assert!(noted(&row(Some(Activity::Working))));
        assert!(noted(&row(Some(Activity::Background))));
        for a in [
            Some(Activity::Idle),
            Some(Activity::Waiting),
            Some(Activity::Starting),
            None,
        ] {
            assert!(!noted(&row(a)), "{a:?}");
        }
    }

    /// 11 zsh → 12 claude → {13 node (MCP), 14 caffeinate, 15 bash → 16 sleep, 17 claude (daemon) → 18 claude (worker)}
    fn session() -> Table {
        HashMap::from([
            (11, (100, "zsh".to_string())),
            (12, (11, "claude".to_string())),
            (13, (12, "node".to_string())),
            (14, (12, "/usr/bin/caffeinate".to_string())),
            (15, (12, "bash".to_string())),
            (16, (15, "sleep".to_string())),
            (17, (12, "claude".to_string())),
            (18, (17, "claude".to_string())),
            (19, (100, "zsh".to_string())),
        ])
    }

    #[test]
    fn the_tree_freezes_parents_first_without_caffeinate_or_what_is_outside() {
        assert_eq!(
            freeze_order(11, &session(), &HashSet::from([17, 18])),
            vec![11, 12, 13, 15, 16]
        );
        // The daemon's worker under `17` leaves with it, even when only `17` is named.
        assert_eq!(
            freeze_order(11, &session(), &HashSet::from([17])),
            vec![11, 12, 13, 15, 16]
        );
    }

    #[test]
    fn with_nothing_outside_the_whole_tree_freezes_but_caffeinate() {
        let order = freeze_order(11, &session(), &HashSet::new());
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(sorted, vec![11, 12, 13, 15, 16, 17, 18]);
        let at = |p: u32| order.iter().position(|&q| q == p).unwrap();
        for (child, parent) in [(12, 11), (13, 12), (15, 12), (16, 15), (17, 12), (18, 17)] {
            assert!(at(parent) < at(child), "{order:?}");
        }
    }

    #[test]
    fn caffeinate_never_freezes_whatever_its_pid() {
        let mut t = session();
        t.insert(40, (16, "caffeinate".to_string()));
        t.insert(41, (40, "sleep".to_string()));
        assert_eq!(
            freeze_order(11, &t, &HashSet::from([17])),
            vec![11, 12, 13, 15, 16]
        );
    }

    #[test]
    fn a_pid_not_in_the_table_freezes_nothing_and_a_cycle_ends() {
        assert!(freeze_order(77, &session(), &HashSet::new()).is_empty());
        let t: Table = HashMap::from([
            (11, (11, "zsh".to_string())),
            (12, (13, "a".to_string())),
            (13, (12, "b".to_string())),
            (14, (11, "c".to_string())),
        ]);
        assert_eq!(freeze_order(11, &t, &HashSet::new()), vec![11, 14]);
        assert_eq!(freeze_order(12, &t, &HashSet::new()), vec![12, 13]);
    }

    #[test]
    fn a_row_told_exit_is_spared_only_by_a_key_after_it() {
        use crate::sleep::Late;
        // His last key is the one before the pause typed `/exit`: nothing spares it.
        assert_eq!(late(100, 101, Some(100), Some(100), false), Late::Wait);
        assert_eq!(late(100, 110, Some(100), Some(100), false), Late::End);
        // Another key after it spares it.
        assert_eq!(late(100, 101, Some(99), Some(100), false), Late::Spare);
        assert_eq!(late(100, 101, None, Some(100), false), Late::Spare);
        // At work again: spared.
        assert_eq!(late::<i64>(100, 101, None, None, true), Late::Spare);
        assert_eq!(late::<i64>(100, 109, None, None, false), Late::Wait);
        assert_eq!(late::<i64>(100, 110, None, None, false), Late::End);
    }

    #[test]
    fn a_pause_that_fails_after_rows_closed_says_they_come_back_by_retomar_todas() {
        assert_eq!(
            NOT_HELD,
            "A pausa não valeu: as sessões que estavam paradas fecharam e voltam pelo \"Retomar todas\"."
        );
        assert_eq!(not_held(2, NO_PROCESSES), NOT_HELD);
        assert_eq!(not_held(1, NOT_KEPT), NOT_HELD);
        // With no row told `/exit`, nothing changed, and the reason says so.
        assert_eq!(not_held(0, NO_PROCESSES), NO_PROCESSES);
        assert_eq!(not_held(0, NOT_KEPT), NOT_KEPT);
    }

    #[test]
    fn thawing_goes_children_first() {
        assert_eq!(thaw_order(&[1, 2, 3, 5, 6]), vec![6, 5, 3, 2, 1]);
    }

    fn paused() -> Paused {
        Paused {
            v: VERSION,
            at: 1_764_280_000,
            frozen: vec![
                Frozen {
                    key: "a1".into(),
                    note: true,
                    procs: vec![(10, 500), (11, 501)],
                },
                Frozen {
                    key: "b2".into(),
                    note: false,
                    procs: vec![(20, 600)],
                },
            ],
            closed: vec!["c3".into(), "d4".into()],
        }
    }

    #[test]
    fn the_file_goes_and_comes_back() {
        assert_eq!(Paused::from_json(&paused().to_json()).unwrap(), paused());
    }

    #[test]
    fn a_file_out_of_the_rule_does_not_read() {
        let mut v: serde_json::Value = serde_json::from_str(&paused().to_json()).unwrap();
        v["more"] = serde_json::json!(1);
        assert!(Paused::from_json(&v.to_string()).is_err());
        let mut v: serde_json::Value = serde_json::from_str(&paused().to_json()).unwrap();
        v.as_object_mut().unwrap().remove("at");
        assert!(Paused::from_json(&v.to_string()).is_err());
        assert!(Paused::from_json("nada").is_err());
    }

    #[test]
    fn an_empty_pause_goes_and_comes_back() {
        let empty = Paused {
            v: VERSION,
            at: 5,
            frozen: vec![Frozen {
                key: "a1".into(),
                note: false,
                procs: vec![],
            }],
            closed: vec![],
        };
        assert_eq!(Paused::from_json(&empty.to_json()).unwrap(), empty);
        let none = Paused {
            frozen: vec![],
            ..empty
        };
        assert_eq!(Paused::from_json(&none.to_json()).unwrap(), none);
    }

    #[test]
    fn a_file_of_another_version_does_not_read_but_what_it_froze_is_salvaged() {
        // A newer argosd's file: another version and a field this one does not know.
        let mut v: serde_json::Value = serde_json::from_str(&paused().to_json()).unwrap();
        v["v"] = serde_json::json!(VERSION + 1);
        v["more"] = serde_json::json!({"x": 1});
        let text = v.to_string();
        assert!(Paused::from_json(&text).is_err());
        let back = lenient(&text, 9).expect("its processes are salvaged");
        assert_eq!(back.at, paused().at);
        assert_eq!(back.frozen, paused().frozen);
        assert_eq!(back.closed, paused().closed);
        // The same version with no `v` at all does not read strictly either.
        v.as_object_mut().unwrap().remove("v");
        assert!(Paused::from_json(&v.to_string()).is_err());
    }

    #[test]
    fn a_frozen_row_missing_a_field_keeps_its_processes() {
        let mut v: serde_json::Value = serde_json::from_str(&paused().to_json()).unwrap();
        v["frozen"][0].as_object_mut().unwrap().remove("note");
        v["frozen"][1].as_object_mut().unwrap().remove("key");
        v.as_object_mut().unwrap().remove("at");
        let text = v.to_string();
        assert!(Paused::from_json(&text).is_err());
        let back = lenient(&text, 77).unwrap();
        assert_eq!(back.at, 77, "no time kept: the one given");
        assert_eq!(back.frozen[0].key, "a1");
        assert!(!back.frozen[0].note);
        assert_eq!(back.frozen[0].procs, vec![(10, 500), (11, 501)]);
        // A row with no key still has its processes thawed.
        assert_eq!(back.frozen[1].key, "");
        assert_eq!(back.frozen[1].procs, vec![(20, 600)]);
    }

    #[test]
    fn a_process_of_the_wrong_shape_is_left_out_and_the_rest_salvaged() {
        let text = r#"{"v":1,"at":3,"frozen":[{"key":"a1","note":true,
            "procs":[[10,500],["11",501],[12],[13,"x"],{"pid":14},[15,502],[-1,503],[4294967296,1]]}],
            "closed":["c3",4,null,"d4"]}"#;
        assert!(Paused::from_json(text).is_err());
        let back = lenient(text, 0).unwrap();
        assert_eq!(back.frozen[0].procs, vec![(10, 500), (15, 502)]);
        assert!(back.frozen[0].note);
        assert_eq!(back.closed, vec!["c3".to_string(), "d4".to_string()]);
        assert!(lenient("nada", 0).is_none());
        assert!(lenient("[1,2]", 0).is_none());
        let bare = lenient("{}", 4).unwrap();
        assert!(bare.frozen.is_empty() && bare.closed.is_empty() && bare.at == 4);
    }

    #[test]
    fn only_a_pid_above_1_that_fits_a_pid_t_is_signalled() {
        assert_eq!(signalable(0), None);
        assert_eq!(signalable(1), None);
        assert_eq!(signalable(2), Some(2));
        assert_eq!(signalable(i32::MAX as u32), Some(i32::MAX));
        assert_eq!(signalable(i32::MAX as u32 + 1), None);
        assert_eq!(signalable(u32::MAX), None);
    }

    #[test]
    fn pid_0_and_pid_1_never_freeze_nor_thaw() {
        let t: Table = HashMap::from([
            (0, (0, "kernel_task".to_string())),
            (1, (0, "launchd".to_string())),
            (2, (1, "zsh".to_string())),
            (3, (2, "claude".to_string())),
            (u32::MAX, (3, "x".to_string())),
        ]);
        assert!(freeze_order(0, &t, &HashSet::new()).is_empty());
        assert!(freeze_order(1, &t, &HashSet::new()).is_empty());
        assert_eq!(freeze_order(2, &t, &HashSet::new()), vec![2, 3]);
        let p = Paused {
            v: VERSION,
            at: 0,
            frozen: vec![Frozen {
                key: "a1".into(),
                note: false,
                procs: vec![(0, 7), (1, 7), (2, 7), (u32::MAX, 7)],
            }],
            closed: vec![],
        };
        assert_eq!(survivors(&p, |_| Some(7)), vec![2]);
    }

    #[test]
    fn a_root_that_is_caffeinate_freezes_nothing() {
        assert!(freeze_order(14, &session(), &HashSet::new()).is_empty());
    }

    #[test]
    fn after_a_fall_only_the_same_processes_are_continued_children_first() {
        // 11 is another process now (pid reused), 20 is gone.
        let started = |pid: u32| match pid {
            10 => Some(500),
            11 => Some(999),
            _ => None,
        };
        assert_eq!(survivors(&paused(), started), vec![10]);
        let all = |pid: u32| {
            Some(match pid {
                10 => 500,
                11 => 501,
                _ => 600,
            })
        };
        assert_eq!(survivors(&paused(), all), vec![20, 11, 10]);
    }

    #[test]
    fn the_band_counts_each_side() {
        assert_eq!(
            band("21:02", 12, 27),
            "Pausado desde 21:02. 12 congeladas, 27 fechadas sem perda."
        );
        assert_eq!(
            band("21:02", 1, 1),
            "Pausado desde 21:02. 1 congelada, 1 fechada sem perda."
        );
        assert_eq!(
            band("21:02", 0, 27),
            "Pausado desde 21:02. 27 fechadas sem perda."
        );
        assert_eq!(band("21:02", 3, 0), "Pausado desde 21:02. 3 congeladas.");
        assert_eq!(band("21:02", 0, 0), "Pausado desde 21:02.");
    }

    #[test]
    fn resuming_counts_each_side() {
        assert_eq!(
            resuming(12, 27),
            "Retomando: 12 voltaram, 27 na fila das ondas."
        );
        assert_eq!(resuming(1, 1), "Retomando: 1 voltou, 1 na fila das ondas.");
        assert_eq!(resuming(0, 4), "Retomando: 4 na fila das ondas.");
        assert_eq!(resuming(5, 0), "Retomando: 5 voltaram.");
    }

    // 28/11/2026 00:00 at UTC-3.
    const OFFSET: i64 = -3 * 3600;
    const MIDNIGHT: i64 = 1_764_298_800;

    fn at(h: i64, m: i64) -> i64 {
        MIDNIGHT + h * 3600 + m * 60
    }

    const REST: &str = ", a pedido dele. O que estava em andamento ficou parado esse tempo: um comando que passou do prazo foi para o fundo do Claude Code, onde termina sozinho, e uma execução em outra máquina pode ter caído. Confira o que ficou antes de repetir.";

    #[test]
    fn the_note_on_the_way_back_says_how_long() {
        let note = |from, to| back_note(from, to, OFFSET);
        assert_eq!(
            note(at(21, 2), at(23, 40)),
            format!("O Argos pausou esta sessão das 21:02 às 23:40 (2 h 38 min){REST}")
        );
        assert!(note(at(9, 0), at(9, 45)).contains("das 09:00 às 09:45 (45 min),"));
        assert!(note(at(9, 0), at(12, 0)).contains("(3 h),"));
        assert!(note(at(9, 0), at(9, 0) + 40).contains("(menos de 1 min),"));
        // A clock that went back never says a negative time.
        assert!(note(at(9, 0), at(8, 0)).contains("(menos de 1 min),"));
    }

    #[test]
    fn a_pause_over_midnight_says_the_days() {
        let note = back_note(at(-1, 10), at(8, 5), OFFSET);
        assert!(
            note.contains("das 23:10 de 27/11 às 08:05 de 28/11 (8 h 55 min),"),
            "{note}"
        );
    }

    #[test]
    fn the_phrases() {
        assert_eq!(
            kept("estufa"),
            "A sessão estufa está pausada no Argos. O Argos guardou o recado e o entrega quando ele retomar. Não mande de novo."
        );
        assert_eq!(PAUSED, "A sessão está pausada.");
        assert_eq!(
            RESTART_REFUSED,
            "As sessões estão pausadas. Retome antes de reiniciar o processo de fundo."
        );
        assert_eq!(
            REMOVE_REFUSED,
            "As sessões estão pausadas. Retome antes de remover o Argos."
        );
        assert_eq!(
            ONLY_WINDOW,
            "Só a janela do Argos pausa e retoma as sessões."
        );
        assert_eq!(
            NOT_KEPT,
            "A pausa não foi gravada no disco; nada ficou pausado."
        );
        assert_eq!(UNAVAILABLE, "A pausa ainda não existe neste sistema.");
        assert_eq!(
            NO_PROCESSES,
            "A pausa não leu os processos (o ps não respondeu); nada ficou pausado."
        );
    }
}
