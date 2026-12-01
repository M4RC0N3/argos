//! The parity of the Pendências: what the Argos would read from the answers the argosd keeps,
//! against the requests the duck-os holds for the same conversations. Invented data only.

use argos_core::parity::{self, File, Theirs};
use argos_core::pending::Kind;

const A: &str = "11111111-1111-4111-8111-111111111111";
const B: &str = "22222222-2222-4222-8222-222222222222";
const C: &str = "33333333-3333-4333-8333-333333333333";

fn theirs(
    id: &str,
    conversation: &str,
    kind: Kind,
    title: &str,
    commands: &[&str],
    at: i64,
) -> Theirs {
    Theirs {
        id: id.to_string(),
        conversation: conversation.to_string(),
        kind,
        title: title.to_string(),
        commands: commands.iter().map(|c| c.to_string()).collect(),
        asked_at: Some(at),
    }
}

#[test]
fn duckos_id_is_the_duckos_job_id() {
    // sha256("a\0b\00")[:16], as the duck-os's `job_id` hashes it.
    assert_eq!(parity::duckos_id("a", "b", 0), "182b27f897ef4c86");
}

#[test]
fn parity_sorts_what_each_side_has() {
    let one = "Feito.\n\n> **Para você:** Rodar o roteiro.\n>\n> `bash /tmp/x/um.sh`\n";
    let two = "> **Decisão sua:** Trocar agora ou depois?\n> Recomendo depois.\n\n> **Para você:** Ler a página.\n";
    let three = "> **Para você:** Olhar o painel.\n";
    let four = "> **Para você:** Abrir o arquivo.\n";
    let files = vec![
        File {
            conversation: A.to_string(),
            start: 1_000,
            answers: vec![(1_010, one.to_string()), (1_100, two.to_string())],
        },
        File {
            conversation: B.to_string(),
            start: 2_000,
            answers: vec![(2_010, three.to_string()), (2_020, four.to_string())],
        },
    ];
    let one_id = parity::duckos_id(A, one, 0);
    let decision_id = parity::duckos_id(A, two, 0);
    let read_id = parity::duckos_id(A, two, 1);
    let three_id = parity::duckos_id(B, three, 0);
    let four_id = parity::duckos_id(B, four, 0);
    let held = vec![
        // the same request, the same id
        theirs(
            &one_id,
            A,
            Kind::Task,
            "Rodar o roteiro",
            &["bash /tmp/x/um.sh"],
            1_011,
        ),
        // the same id, another title
        theirs(
            &decision_id,
            A,
            Kind::Decision,
            "Trocar já ou depois?",
            &[],
            1_101,
        ),
        // the same id, other commands
        theirs(&read_id, A, Kind::Task, "Ler a página", &["open x"], 1_101),
        // not the same id (the text the duck-os got differs), the same conversation, kind and title
        theirs(
            "aaaaaaaaaaaaaaaa",
            B,
            Kind::Task,
            "Olhar o painel",
            &[],
            2_011,
        ),
        // only the duck-os has it, inside the window
        theirs(
            "bbbbbbbbbbbbbbbb",
            B,
            Kind::Decision,
            "Outra coisa?",
            &[],
            2_100,
        ),
        // asked before the file's first page: out of the count
        theirs("cccccccccccccccc", B, Kind::Task, "Antiga", &[], 1_500),
        // a conversation with no file
        theirs("dddddddddddddddd", C, Kind::Task, "Fora", &[], 2_500),
    ];

    let report = parity::compare(&files, &held, &[]);

    assert_eq!(report.conversations, 2);
    assert_eq!(report.answers, 4);
    assert_eq!(report.asked, 5);
    assert_eq!(report.same, vec![one_id.clone()]);
    assert_eq!(report.title_differs, vec![decision_id.clone()]);
    assert_eq!(report.commands_differ, vec![read_id.clone()]);
    assert_eq!(
        report.by_title,
        vec![(three_id.clone(), "aaaaaaaaaaaaaaaa".to_string())]
    );
    assert_eq!(report.only_argos, vec![four_id.clone()]);
    assert_eq!(report.only_duckos, vec!["bbbbbbbbbbbbbbbb".to_string()]);
    assert_eq!(report.before_pages, 1);
    assert_eq!(report.other_conversations, 1);
    assert_eq!(
        parity::expected(&files),
        vec![one_id, decision_id, read_id, three_id, four_id]
    );
}

#[test]
fn the_report_says_counts_and_ids_never_a_title() {
    let text = "> **Para você:** Segredo do título.\n";
    let files = vec![File {
        conversation: A.to_string(),
        start: 0,
        answers: vec![(1, text.to_string())],
    }];
    let report = parity::compare(&files, &[], &[]);
    let shown = report.text();
    assert!(!shown.contains("Segredo"));
    assert!(shown.contains(&parity::duckos_id(A, text, 0)));
}

#[test]
fn theirs_come_from_the_page_and_its_repeats() {
    let page = r#"{"here":[{"id":"1111111111111111","sessionId":"s1","kind":"task","title":"Um",
        "commands":["ls"],"askedAt":"2026-11-28T20:30:00+00:00",
        "repeats":[{"id":"2222222222222222","sessionId":"s2","kind":"task","title":"Um","commands":[],
        "askedAt":"2026-11-28T20:31:00Z","repeats":[]}]}],
        "elsewhere":[],"done":[],"cleared":[{"id":"3333333333333333","sessionId":"s1","kind":"decision",
        "title":"Dois?","commands":[],"askedAt":"2026-11-28T20:32:00Z","repeats":[]}]}"#;
    let got = parity::theirs_of_page(page).unwrap().theirs;
    let ids: Vec<&str> = got.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["1111111111111111", "2222222222222222", "3333333333333333"]
    );
    assert_eq!(got[0].asked_at, Some(1_795_897_800));
    assert_eq!(got[2].kind, Kind::Decision);
    let copy = r#"{"job":{"id":"4444444444444444","sessionId":"s1","kind":"task","title":"Três",
        "commands":[],"askedAt":"2026-11-28T20:33:00Z","repeats":[]},"blocks":[],"leftAt":"x"}"#;
    assert_eq!(parity::theirs_of_copy(copy).unwrap().id, "4444444444444444");
    assert!(parity::theirs_of_page("{}").is_err());
}

fn file(conversation: &str, start: i64, answers: &[&str]) -> File {
    File {
        conversation: conversation.to_string(),
        start,
        answers: answers
            .iter()
            .map(|a| (start + 10, a.to_string()))
            .collect(),
    }
}

#[test]
fn a_pair_by_id_of_another_kind_is_its_own_line() {
    let text = "> **Para você:** Rodar um.\n";
    let id = parity::duckos_id(A, text, 0);
    let held = [theirs(&id, A, Kind::Decision, "Rodar um", &[], 1_011)];
    let report = parity::compare(&[file(A, 1_000, &[text])], &held, &[]);
    assert_eq!(report.kind_differs, vec![id]);
    assert!(report.same.is_empty());
}

#[test]
fn a_pair_by_title_needs_the_same_kind() {
    let text = "> **Para você:** Rodar um.\n";
    let held = [theirs(
        "aaaaaaaaaaaaaaaa",
        A,
        Kind::Decision,
        "Rodar um",
        &[],
        1_100,
    )];
    let report = parity::compare(&[file(A, 1_000, &[text])], &held, &[]);
    assert!(report.by_title.is_empty(), "{report:?}");
    assert_eq!(report.only_argos, vec![parity::duckos_id(A, text, 0)]);
    assert_eq!(report.only_duckos, vec!["aaaaaaaaaaaaaaaa".to_string()]);
}

#[test]
fn an_unpaired_request_stamped_within_the_slack_of_the_first_page_is_history() {
    // The duck-os reads a resumed conversation's older answers at once, stamped the second it
    // first sees it, which is the second of the first page here. A request of the first page's
    // own answer pairs by id; one left unpaired that near the first page is that history.
    let text = "> **Para você:** Rodar um.\n";
    let id = parity::duckos_id(A, text, 0);
    let held = [
        theirs(&id, A, Kind::Task, "Rodar um", &[], 1_000),
        theirs(
            "aaaaaaaaaaaaaaaa",
            A,
            Kind::Task,
            "No mesmo segundo",
            &[],
            1_000,
        ),
        theirs(
            "bbbbbbbbbbbbbbbb",
            A,
            Kind::Task,
            "Logo antes",
            &[],
            1_000 - 30,
        ),
        theirs(
            "cccccccccccccccc",
            A,
            Kind::Task,
            "Na beira",
            &[],
            1_000 + parity::SLACK,
        ),
        theirs(
            "dddddddddddddddd",
            A,
            Kind::Task,
            "Depois da folga",
            &[],
            1_000 + parity::SLACK + 1,
        ),
    ];
    let report = parity::compare(&[file(A, 1_000, &[text])], &held, &[]);
    assert_eq!(report.same, vec![id]);
    assert_eq!(report.before_pages, 3);
    assert_eq!(report.only_duckos, vec!["dddddddddddddddd".to_string()]);
}

#[test]
fn the_same_answer_kept_twice_is_one_request() {
    let text = "> **Para você:** Rodar um.\n";
    let id = parity::duckos_id(A, text, 0);
    let files = [file(A, 1_000, &[text, text])];
    let held = [theirs(&id, A, Kind::Task, "Rodar um", &[], 1_011)];
    let report = parity::compare(&files, &held, &[]);
    assert_eq!(report.asked, 1);
    assert_eq!(report.same, vec![id.clone()]);
    assert!(report.only_argos.is_empty(), "{report:?}");
    assert_eq!(parity::expected(&files), vec![id]);
}

#[test]
fn a_final_period_on_one_side_only_is_the_same_title() {
    let one = "> **Para você:** Rodar um.\n";
    let two = "> **Para você:** Rodar dois.\n";
    let id = parity::duckos_id(A, one, 0);
    let held = [
        theirs(&id, A, Kind::Task, "Rodar um.", &[], 1_011),
        theirs("aaaaaaaaaaaaaaaa", A, Kind::Task, "Rodar dois.", &[], 1_011),
    ];
    let report = parity::compare(&[file(A, 1_000, &[one, two])], &held, &[]);
    assert_eq!(report.same, vec![id]);
    assert_eq!(
        report.by_title,
        vec![(parity::duckos_id(A, two, 0), "aaaaaaaaaaaaaaaa".to_string())]
    );
}

#[test]
fn commands_that_differ_only_in_spaces_are_the_same() {
    let text = "> **Para você:** Rodar um.\n>\n> `bash /tmp/x/um.sh`\n";
    let id = parity::duckos_id(A, text, 0);
    let held = [theirs(
        &id,
        A,
        Kind::Task,
        "Rodar um",
        &["bash  /tmp/x/um.sh "],
        1_011,
    )];
    let report = parity::compare(&[file(A, 1_000, &[text])], &held, &[]);
    assert_eq!(report.same, vec![id]);
}

#[test]
fn an_id_not_looked_up_is_out_of_the_count() {
    let one = "> **Para você:** Rodar um.\n";
    let two = "> **Para você:** Rodar dois.\n";
    let left = parity::duckos_id(A, one, 0);
    let report = parity::compare(
        &[file(A, 1_000, &[one, two])],
        &[],
        std::slice::from_ref(&left),
    );
    assert_eq!(report.unchecked, vec![left.clone()]);
    assert_eq!(report.only_argos, vec![parity::duckos_id(A, two, 0)]);
    assert!(
        report
            .text()
            .contains(&format!("fora da conta: 1 · {left}"))
    );
}

#[test]
fn a_kind_not_read_is_counted_and_the_rest_reads() {
    let page = r#"{"here":[{"id":"1111111111111111","sessionId":"s1","kind":"other","title":"Um",
        "commands":[],"askedAt":"2026-11-28T20:30:00Z","repeats":[{"id":"2222222222222222",
        "sessionId":"s1","kind":"task","title":"Um","commands":[],"askedAt":"2026-11-28T20:31:00Z",
        "repeats":[]}]}],"elsewhere":[],"done":[],"cleared":[]}"#;
    let read = parity::theirs_of_page(page).unwrap();
    assert_eq!(read.unknown_kind, 1);
    assert_eq!(read.theirs.len(), 1);
    assert_eq!(read.theirs[0].id, "2222222222222222");
}

#[test]
fn a_request_paired_by_id_never_pairs_again_by_title() {
    // The same Para você in two answers of one conversation, and the duck-os holds only the first.
    let first = "Primeiro.\n\n> **Para você:** Rodar um.\n";
    let second = "Segundo.\n\n> **Para você:** Rodar um.\n";
    let id = parity::duckos_id(A, first, 0);
    let held = [theirs(&id, A, Kind::Task, "Rodar um", &[], 1_011)];
    let report = parity::compare(&[file(A, 1_000, &[first, second])], &held, &[]);
    assert_eq!(report.same, vec![id]);
    assert!(report.by_title.is_empty(), "{report:?}");
    assert_eq!(report.only_argos, vec![parity::duckos_id(A, second, 0)]);
}
