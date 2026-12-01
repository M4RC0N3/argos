//! "Retomar todas" in waves, on the argosd binary's code. The fake Claude Code writes no Janus
//! record, so a resumed session counts as starting for `waves_settle_ms`; the memory gate is off in
//! tests.

mod support;

use std::time::Duration;

use argos_core::proto::Request;
use argos_core::registry::Registry;
use argos_core::waves::MAX_STARTING;
use support::{Opts, TIMEOUT, TestClient, TestDaemon, comes_true_within, reply_error, view};

/// Made-up conversation ids, one per row.
fn conversation(n: usize) -> String {
    format!("{n:08x}-1b3d-4f6e-9a8c-2d4b6f8e0a17")
}

/// `n` closed rows (`onda-0`, `onda-1`…), each with a conversation, in the work folder.
fn closed_rows(n: usize) -> (String, Vec<String>) {
    let mut before = Registry::default();
    let mut names = Vec::new();
    for i in 0..n {
        let name = format!("onda-{i}");
        before
            .add(name.clone(), &name, "{root}/work", 10 + i as i64)
            .unwrap();
        before.link(&name, &conversation(i));
        names.push(name);
    }
    (before.to_json(), names)
}

fn start(rows: usize, settle: Option<i64>) -> (TestDaemon, Vec<String>) {
    start_with(rows, settle, None)
}

fn start_with(
    rows: usize,
    settle: Option<i64>,
    awake_max: Option<usize>,
) -> (TestDaemon, Vec<String>) {
    let (json, names) = closed_rows(rows);
    let d = TestDaemon::start(Opts {
        sessions_json: Some(json),
        waves_settle_ms: settle,
        waves_awake_max: awake_max,
        ..Opts::default()
    });
    (d, names)
}

fn open_count(d: &TestDaemon) -> usize {
    TestClient::current(&d.socket())
        .iter()
        .filter(|v| v.open)
        .count()
}

#[test]
fn resume_all_never_starts_more_than_three_at_once() {
    let (d, names) = start(7, Some(1_000));
    let mut c = d.client();
    assert_eq!(reply_error(&c.request(Request::ResumeAll)), None);
    // The first wave starts before the answer; the rest wait in the queue.
    let now = TestClient::current(&d.socket());
    assert_eq!(now.iter().filter(|v| v.open).count(), MAX_STARTING);
    assert_eq!(now.iter().filter(|v| v.queued).count(), 7 - MAX_STARTING);
    assert!(now.iter().all(|v| !(v.open && v.queued)));
    // Never more than three a second after: the next wave waits for the first to settle.
    std::thread::sleep(Duration::from_millis(500));
    assert!(open_count(&d) <= MAX_STARTING);
    // All seven come back, in three waves.
    c.next_sessions_within(Duration::from_secs(10), |s| {
        s.iter().filter(|v| v.open).count() == 7 && s.iter().all(|v| !v.queued)
    });
    // Open in the list comes before the fake Claude Code writes its arguments: wait for each.
    for name in &names {
        let argv = d.work().join(format!("argv-{name}.bin"));
        assert!(comes_true_within(TIMEOUT, || argv.exists()), "{name}");
    }
}

#[test]
fn resume_of_a_queued_row_opens_it_at_once() {
    // With the real 30 s, the queue holds for the whole test: only his click moves a row.
    let (d, _) = start(5, None);
    let mut c = d.client();
    assert_eq!(reply_error(&c.request(Request::ResumeAll)), None);
    let queued: Vec<String> = TestClient::current(&d.socket())
        .iter()
        .filter(|v| v.queued)
        .map(|v| v.key.clone())
        .collect();
    assert_eq!(queued.len(), 2);
    let clicked = queued[1].clone();
    let reply = c.request(Request::Resume {
        key: clicked.clone(),
    });
    assert_eq!(reply_error(&reply), None);
    let now = TestClient::current(&d.socket());
    let v = view(&now, &clicked);
    assert!(v.open && !v.queued);
    assert!(view(&now, &queued[0]).queued);
}

#[test]
fn a_row_taken_off_the_rail_while_queued_never_opens() {
    let (d, _) = start(4, Some(1_000));
    let mut c = d.client();
    assert_eq!(reply_error(&c.request(Request::ResumeAll)), None);
    let gone = TestClient::current(&d.socket())
        .into_iter()
        .find(|v| v.queued)
        .expect("the fourth row waits");
    let reply = c.request(Request::Dismiss {
        key: gone.key.clone(),
        force: false,
    });
    assert_eq!(reply_error(&reply), None);
    std::thread::sleep(Duration::from_millis(2500));
    let now = TestClient::current(&d.socket());
    assert!(now.iter().all(|v| v.key != gone.key));
    assert_eq!(now.iter().filter(|v| v.open).count(), 3);
    assert!(!d.work().join(format!("argv-{}.bin", gone.name)).exists());
}

#[test]
fn queued_rows_say_so_in_the_list_in_the_rail_order() {
    let (d, names) = start(4, None);
    let mut c = d.client();
    assert_eq!(reply_error(&c.request(Request::ResumeAll)), None);
    let now = TestClient::current(&d.socket());
    // Same kind and no known life: the rail's order, so the last row is the one that waits.
    let queued: Vec<&str> = now
        .iter()
        .filter(|v| v.queued)
        .map(|v| v.name.as_str())
        .collect();
    assert_eq!(queued, [names[3].as_str()]);
    let v = view(&now, &names[3]);
    assert!(!v.open && v.closed_at.is_some());
}

#[test]
fn past_the_awake_ceiling_a_row_sleeps_in_the_queue() {
    // The design's 20 awake, made 4 here: the fifth and sixth stay "na fila" once four are up,
    // however long they settle.
    let (d, _) = start_with(6, Some(300), Some(4));
    let mut c = d.client();
    assert_eq!(reply_error(&c.request(Request::ResumeAll)), None);
    c.next_sessions_within(Duration::from_secs(10), |s| {
        s.iter().filter(|v| v.open).count() == 4
    });
    std::thread::sleep(Duration::from_millis(1_500));
    let now = TestClient::current(&d.socket());
    assert_eq!(now.iter().filter(|v| v.open).count(), 4, "{now:?}");
    assert_eq!(now.iter().filter(|v| v.queued).count(), 2, "{now:?}");
}
