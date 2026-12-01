//! The messages for a sleeping session (his "sim, monta uma fila", 25/11 ~16:30). Written before
//! the code. They wait in the order they came, from any sender, and each is typed once, when the
//! row is awake and at rest.

use argos_core::mail::{
    AWAKE, CLOSED, CROSSES, EMPTY, FAR, MAIL_MAX, Mailbox, NO_DAY, NOT_INSIDE, PAST, REMIND_MAX,
    RESEND_AFTER, SOON, TOO_LONG, TOO_LONG_TO_OPEN, WAKE_AGAIN, WHEN, Way, accepts, due_ok, fits,
    home_of, kept, left_with, may_reach, open_folder, opening, ready, remind_at, remind_pair,
    same_client, set_for, typed, wakes, way,
};

/// Later than every message of these tests: what came is due.
const NOW: i64 = 1_000;

#[test]
fn two_senders_three_messages_keep_their_order_and_count() {
    let mut m = Mailbox::default();
    let a = m.push("dorme", "central", "primeiro", 10).unwrap();
    let b = m.push("dorme", "chefe", "segundo", 11).unwrap();
    m.push("outra", "central", "de outra", 11).unwrap();
    let c = m.push("dorme", "central", "terceiro", 12).unwrap();
    assert_eq!(m.count_for("dorme", NOW), 3);
    let mut seen = Vec::new();
    while let Some(l) = m.first_for("dorme", NOW).cloned() {
        seen.push((l.from.clone(), l.text.clone()));
        assert!(m.delivered(l.id));
    }
    assert_eq!(
        seen,
        [
            ("central".to_string(), "primeiro".to_string()),
            ("chefe".to_string(), "segundo".to_string()),
            ("central".to_string(), "terceiro".to_string()),
        ]
    );
    assert!(a < b && b < c);
    assert_eq!(m.count_for("dorme", NOW), 0);
    assert_eq!(m.count_for("outra", NOW), 1);
}

#[test]
fn a_message_delivered_never_comes_again() {
    let mut m = Mailbox::default();
    let id = m.push("dorme", "central", "uma vez", 10).unwrap();
    assert!(m.delivered(id));
    assert!(!m.delivered(id));
    assert!(m.first_for("dorme", NOW).is_none());
}

#[test]
fn a_message_not_typed_stays_first() {
    // The box was not empty: nothing was delivered, and the same one is next.
    let mut m = Mailbox::default();
    m.push("dorme", "central", "primeiro", 10).unwrap();
    m.push("dorme", "central", "segundo", 11).unwrap();
    let first = m.first_for("dorme", NOW).unwrap().id;
    assert_eq!(m.first_for("dorme", NOW).unwrap().id, first);
    assert_eq!(m.count_for("dorme", NOW), 2);
}

#[test]
fn the_queue_survives_a_restart_with_the_ids_going_on() {
    let mut m = Mailbox::default();
    m.push("dorme", "central", "primeiro", 10).unwrap();
    let id = m.push("dorme", "chefe", "segundo", 11).unwrap();
    let back = Mailbox::from_json(&m.to_json()).unwrap();
    assert_eq!(back.count_for("dorme", NOW), 2);
    assert_eq!(back.first_for("dorme", NOW).unwrap().text, "primeiro");
    let mut back = back;
    let next = back.push("dorme", "central", "terceiro", 12).unwrap();
    assert!(next > id, "an id is never reused");
}

#[test]
fn an_empty_or_huge_message_is_refused() {
    let mut m = Mailbox::default();
    assert_eq!(m.push("dorme", "central", "  \n ", 10), Err(EMPTY));
    let huge = "x".repeat(MAIL_MAX + 1);
    assert_eq!(m.push("dorme", "central", &huge, 10), Err(TOO_LONG));
    assert_eq!(m.count_for("dorme", NOW), 0);
    assert_eq!(AWAKE, "Ela está acordada: use SendMessage.");
}

#[test]
fn a_row_that_left_the_rail_takes_its_messages_and_says_how_many() {
    let mut m = Mailbox::default();
    m.push("dorme", "central", "a", 10).unwrap();
    m.push("dorme", "central", "b", 10).unwrap();
    m.push("outra", "central", "c", 10).unwrap();
    assert_eq!(m.forget("dorme"), 2);
    assert_eq!(m.count_for("dorme", NOW), 0);
    assert_eq!(m.count_for("outra", NOW), 1);
}

#[test]
fn what_is_typed_names_the_sender_and_carries_no_control_sequence() {
    let mut m = Mailbox::default();
    m.push(
        "dorme",
        "central",
        "linha um\nlinha dois\r\x1b[201~\x1b]0;título\x07fim",
        10,
    )
    .unwrap();
    let t = typed(m.first_for("dorme", NOW).unwrap());
    // One bracketed paste: the lines go as one message, and Enter is typed apart.
    assert!(t.starts_with("\x1b[200~"));
    assert!(t.ends_with("\x1b[201~"));
    let inner = &t["\x1b[200~".len()..t.len() - "\x1b[201~".len()];
    assert!(inner.starts_with("Recado de central, guardado pelo Argos até você voltar: "));
    assert!(inner.contains("linha um\nlinha dois"));
    assert!(inner.ends_with("fim"));
    assert!(!inner.contains('\x1b') && !inner.contains('\r') && !inner.contains('\x07'));
}

#[test]
fn the_first_message_goes_once_the_row_rests() {
    assert!(ready(true, Some(100), None, 100));
    assert!(!ready(false, Some(100), None, 100));
}

#[test]
fn the_next_waits_for_a_turn_to_end_after_the_last_one() {
    // Typed at 200: a rest that began at 200 or before is the old one.
    assert!(!ready(true, Some(200), Some(200), 201));
    assert!(ready(true, Some(201), Some(200), 201));
    // No new state at all for a while (a turn that ended in the same second): it goes anyway.
    assert!(!ready(true, Some(150), Some(200), 200 + RESEND_AFTER - 1));
    assert!(ready(true, Some(150), Some(200), 200 + RESEND_AFTER));
}

#[test]
fn a_row_asleep_waking_or_with_messages_waiting_takes_the_next_through_the_queue() {
    // (open, asleep, queued, messages waiting)
    assert_eq!(accepts(false, true, false, 0), Ok(()));
    assert_eq!(accepts(false, true, true, 0), Ok(()));
    // Woken by the first message: the next ones keep the order, behind it.
    assert_eq!(accepts(true, false, false, 2), Ok(()));
    assert_eq!(accepts(false, false, true, 1), Ok(()));
    // Awake with nothing waiting: SendMessage reaches it.
    assert_eq!(accepts(true, false, false, 0), Err(AWAKE));
    // Closed by him, not asleep: nothing would wake it.
    assert_eq!(accepts(false, false, false, 0), Err(CLOSED));
}

#[test]
fn a_stopped_send_message_says_where_the_message_went() {
    // What the model reads when the plugin stops its SendMessage to a sleeping session.
    assert_eq!(
        kept("dorme"),
        "A sessão dorme estava dormindo no Argos. O Argos guardou o recado e o entrega quando ela \
         acordar (na fila agora). Não mande de novo."
    );
}

#[test]
fn a_message_or_a_wake_reaches_only_a_row_of_the_senders_profile() {
    // Review of #145: the sender is a session of Argos, read from the rail, never from the request.
    assert_eq!(may_reach("workspace", "workspace"), Ok(()));
    // Another profile's row is, from here, one that is not on the rail.
    assert_eq!(
        may_reach("workspace", "estudio"),
        Err("Essa sessão não existe mais.")
    );
    assert_eq!(
        NOT_INSIDE,
        "Só uma sessão do Argos manda recado ou acorda outra, e de dentro dela."
    );
}

#[test]
fn a_sleeping_row_with_a_message_is_always_on_its_way_to_the_waves() {
    // Review of #145: after a restart the queue of the waves is empty, and nothing put the row
    // back in it. The rule is asked at every turn of the watch, whatever took the row out.
    assert!(wakes(true, false, None, 1_000, WAKE_AGAIN));
    // Already in the queue, or awake: nothing to do.
    assert!(!wakes(true, true, None, 1_000, WAKE_AGAIN));
    assert!(!wakes(false, false, None, 1_000, WAKE_AGAIN));
    // A wake that did not open it (its folder is gone): tried again, but not at every turn.
    assert!(!wakes(
        true,
        false,
        Some(1_000),
        1_000 + WAKE_AGAIN - 1,
        WAKE_AGAIN
    ));
    assert!(wakes(
        true,
        false,
        Some(1_000),
        1_000 + WAKE_AGAIN,
        WAKE_AGAIN
    ));
    assert_eq!(WAKE_AGAIN, 600);
}

#[test]
fn a_row_taken_off_the_rail_says_the_messages_that_left_with_it() {
    // What argosd end and argos_end add: nothing leaves unseen.
    assert_eq!(left_with(0), None);
    assert_eq!(
        left_with(1).as_deref(),
        Some("1 recado que esperava por ela saiu com a linha.")
    );
    assert_eq!(
        left_with(3).as_deref(),
        Some("3 recados que esperavam por ela saíram com a linha.")
    );
}

#[test]
fn a_message_from_a_sender_waits_until_it_is_delivered() {
    let mut m = Mailbox::default();
    assert_eq!(m.waiting_since("k1", "vigia do Argos"), None);
    let id = m
        .push("k1", "vigia do Argos", "Vigia · 1 exceção", 7)
        .unwrap();
    m.push("k1", "vigia do Argos", "Vigia · 2 exceções", 9)
        .unwrap();
    m.push("k2", "outra", "oi", 2).unwrap();
    assert_eq!(m.waiting_since("k1", "vigia do Argos"), Some(7));
    assert_eq!(m.waiting_since("k2", "vigia do Argos"), None);
    assert_eq!(m.waiting_since("k1", "outra"), None);
    m.delivered(id);
    assert_eq!(m.waiting_since("k1", "vigia do Argos"), Some(9));
}

// ── The reminder: a message with a time (the agent's reminder, which the duck-os kept until now) ──

#[test]
fn a_reminder_counts_only_from_its_time_and_a_due_one_keeps_the_order_of_arrival() {
    let mut m = Mailbox::default();
    let later = m
        .remind("linha", "central", "depois", 10, 500, "/w/apps/x")
        .unwrap();
    assert!(m.first_for("linha", 499).is_none(), "not due yet");
    assert!(m.rows(499).is_empty());
    let now = m.push("linha", "chefe", "agora", 20).unwrap();
    // A plain message is due at once, and goes first while the reminder waits.
    assert_eq!(m.first_for("linha", 499).unwrap().id, now);
    assert_eq!(m.rows(499), ["linha"]);
    // At its time the reminder came first, so it is typed first.
    assert_eq!(m.first_for("linha", 500).unwrap().id, later);
    assert_eq!(m.count_for("linha", NOW), 2);
}

#[test]
fn a_row_that_leaves_the_rail_takes_its_messages_but_never_a_reminder() {
    let mut m = Mailbox::default();
    m.push("linha", "central", "recado", 10).unwrap();
    m.remind("linha", "central", "lembrete", 10, 500, "/w/apps/x")
        .unwrap();
    assert_eq!(m.forget("linha"), 1);
    let left = m.first_for("linha", 500).unwrap();
    assert_eq!(
        (left.text.as_str(), left.due, left.folder.as_deref()),
        ("lembrete", Some(500), Some("/w/apps/x"))
    );
}

#[test]
fn a_reminder_is_typed_into_an_open_row_wakes_a_sleeping_one_and_opens_a_new_one_otherwise() {
    assert_eq!(way(true, true, false, false), Way::Type);
    assert_eq!(way(true, false, true, false), Way::Wake);
    assert_eq!(way(true, false, false, false), Way::Open);
    // A row in the queue of the waves (a "Retomar todas", a restart) comes back by itself: it gets
    // the reminder typed then, never a second session beside it.
    assert_eq!(way(true, false, false, true), Way::Wake);
    // Off the rail: nothing to type into nor to wake.
    assert_eq!(way(false, false, false, false), Way::Open);
}

#[test]
fn a_reminder_goes_from_a_minute_ahead_up_to_thirty_days() {
    assert_eq!(due_ok(NOW, NOW), Err(PAST));
    assert_eq!(due_ok(NOW - 60, NOW), Err(PAST));
    // From a minute ahead: a time closer than that is no reminder.
    assert_eq!(due_ok(NOW + 1, NOW), Err(SOON));
    assert_eq!(due_ok(NOW + 59, NOW), Err(SOON));
    assert_eq!(due_ok(NOW + 60, NOW), Ok(()));
    assert_eq!(due_ok(NOW + REMIND_MAX, NOW), Ok(()));
    assert_eq!(due_ok(NOW + REMIND_MAX + 1, NOW), Err(FAR));
    assert_eq!(REMIND_MAX, 30 * 86_400);
}

#[test]
fn a_reminder_never_crosses_clients() {
    let a = "/u/workspace/negocios/clientes/acme-inventada/app";
    let b = "/u/workspace/negocios/clientes/outra-inventada";
    let mine = "/u/workspace/apps/argos";
    assert_eq!(
        remind_pair(a, "/u/workspace/negocios/clientes/acme-inventada"),
        Ok(())
    );
    assert_eq!(remind_pair(mine, "/u/workspace/apps/outro"), Ok(()));
    assert_eq!(remind_pair(a, b), Err(CROSSES));
    assert_eq!(remind_pair(mine, b), Err(CROSSES));
    assert_eq!(remind_pair(a, mine), Err(CROSSES));
}

#[test]
fn the_reminder_says_it_is_one_typed_or_as_the_first_words_of_a_new_session() {
    let mut m = Mailbox::default();
    m.remind("linha", "obra", "rodar a suíte\x1b[2J", 10, 500, "/w/x")
        .unwrap();
    let l = m.first_for("linha", 500).unwrap();
    assert_eq!(
        typed(l),
        "\x1b[200~Lembrete de obra, guardado pelo Argos para agora: rodar a suíte[2J\x1b[201~"
    );
    assert_eq!(
        opening(l),
        "Lembrete de obra, guardado pelo Argos para agora: rodar a suíte[2J"
    );
}

#[test]
fn a_mailbox_of_before_reads_its_letters_with_no_time() {
    let old = r#"{"next":1,"letters":[{"id":1,"to":"k","from":"c","text":"t","at":5}]}"#;
    let m = Mailbox::from_json(old).unwrap();
    let l = m.first_for("k", 5).unwrap();
    assert_eq!((l.due, l.folder.clone()), (None, None));
    // And a letter with no time writes as before, so an argosd of before reads this one.
    assert_eq!(m.to_json(), old);
}

#[test]
fn the_reminders_due_are_the_timed_ones_whose_time_came_in_the_order_they_came() {
    let mut m = Mailbox::default();
    m.push("a", "c", "recado", 10).unwrap();
    let first = m.remind("b", "c", "um", 10, 400, "/w/b").unwrap();
    m.remind("a", "c", "depois", 11, 900, "/w/a").unwrap();
    let second = m.remind("a", "c", "dois", 12, 300, "/w/a").unwrap();
    let due: Vec<u64> = m.reminders_due(500).iter().map(|l| l.id).collect();
    assert_eq!(due, [first, second]);
}

/// 30/11/2026 21:00 on his clock (UTC-3).
const EVENING: i64 = 1_796_083_200;
const SALVADOR: i64 = -3 * 3600;

#[test]
fn a_reminder_is_set_with_a_day_and_an_hour_or_an_hour_alone_on_his_clock() {
    // An hour alone: the next time his clock shows it, today or tomorrow.
    assert_eq!(remind_at("22:15", EVENING, SALVADOR), Ok(1_796_087_700));
    assert_eq!(remind_at("20:00", EVENING, SALVADOR), Ok(1_796_166_000));
    assert_eq!(remind_at("21:00", EVENING, SALVADOR), Ok(EVENING + 86_400));
    // A day and an hour, the year turning when that day already went.
    assert_eq!(
        remind_at("01/12 09:00", EVENING, SALVADOR),
        Ok(1_796_126_400)
    );
    assert_eq!(
        remind_at("05/01 08:30", EVENING, SALVADOR),
        Ok(1_799_148_600)
    );
    // A day that went, near enough to be this year's, is past: due_ok says so.
    let yesterday = remind_at("29/11 10:00", EVENING, SALVADOR).unwrap();
    assert_eq!(due_ok(yesterday, EVENING), Err(PAST));
    // A day alone, or anything else, asks for the hour.
    for wrong in ["01/12", "amanhã", "25:00", "9h", "9:5", "", "01/12 09:00 x"] {
        assert_eq!(remind_at(wrong, EVENING, SALVADOR), Err(WHEN), "{wrong}");
    }
}

#[test]
fn the_answer_says_the_day_and_the_hour_on_his_clock() {
    assert_eq!(set_for(1_796_126_400, SALVADOR), "01/12 às 09:00");
    assert_eq!(set_for(1_799_148_600, SALVADOR), "05/01 às 08:30");
}

#[test]
fn a_reminder_opens_in_the_nearest_folder_still_there_never_out_of_its_client_nor_above_home() {
    let home = "/u";
    let there = |set: &'static [&'static str]| move |p: &str| set.contains(&p);
    // The folder itself, or the nearest one above it that is there.
    let all = there(&[
        "/u/workspace/apps/x",
        "/u/workspace/apps",
        "/u/workspace",
        "/u",
    ]);
    assert_eq!(
        open_folder("/u/workspace/apps/x", home, &all).as_deref(),
        Some("/u/workspace/apps/x")
    );
    assert_eq!(
        open_folder("/u/workspace/apps/x/sumiu", home, &all).as_deref(),
        Some("/u/workspace/apps/x")
    );
    // A client's folder climbs only within that client: never to the folder of them all, nor out.
    let c = "/u/workspace/negocios/clientes/acme-inventada";
    let gone = there(&[
        "/u/workspace/negocios/clientes",
        "/u/workspace/negocios",
        "/u/workspace",
        "/u",
    ]);
    assert_eq!(open_folder(&format!("{c}/app"), home, &gone), None);
    let client = there(&[
        "/u/workspace/negocios/clientes/acme-inventada",
        "/u/workspace",
    ]);
    assert_eq!(
        open_folder(&format!("{c}/app/sumiu"), home, &client).as_deref(),
        Some(c)
    );
    // A folder of no client never climbs into one, and never above his home.
    assert_eq!(
        open_folder("/outro/lugar", home, &there(&["/outro", "/"])),
        None
    );
    assert_eq!(
        open_folder("/u/sumiu", home, &there(&["/u"])).as_deref(),
        Some("/u")
    );
}

// ── review of #249: proofs ──

#[test]
fn review249_a_dotdot_folder_never_climbs_to_the_folder_of_all_clients() {
    // The row's folder, as kept, names "acme" before a `..`: its real client is "beta". With beta
    // gone, the climb must not stop at ".../acme/..", which is the folder of all clients.
    let is_dir = |p: &str| p == "/u/workspace/negocios/clientes/acme/..";
    assert_eq!(
        open_folder(
            "/u/workspace/negocios/clientes/acme/../beta/sub",
            "/u",
            &is_dir
        ),
        None
    );
}

#[test]
fn a_dotdot_folder_climbs_from_where_it_really_is() {
    let is_dir = |p: &str| p == "/u/workspace/apps";
    assert_eq!(
        open_folder("/u/workspace/apps/x/../y/./z", "/u", &is_dir).as_deref(),
        Some("/u/workspace/apps")
    );
}

#[test]
fn two_folders_are_of_the_same_client_by_their_real_paths() {
    // What the argosd compares after reading each folder's real path (a link resolved).
    let acme = "/u/workspace/negocios/clientes/acme-inventada";
    assert!(same_client(acme, &format!("{acme}/app")));
    assert!(same_client("/u/workspace/apps/x", "/u/atalho"));
    assert!(!same_client(acme, "/u/workspace/apps/x"));
    assert!(!same_client(acme, "/u/workspace/negocios/clientes"));
}

#[test]
fn a_reminder_not_due_is_not_counted_as_a_message_waiting() {
    let mut m = Mailbox::default();
    m.remind("k", "c", "amanhã", 10, 5_000, "/w/k").unwrap();
    assert_eq!(m.count_for("k", NOW), 0);
    // So an awake row with only that says AWAKE, and a closed one CLOSED, as with nothing kept.
    assert_eq!(
        accepts(true, false, false, m.count_for("k", NOW)),
        Err(AWAKE)
    );
    assert_eq!(
        accepts(false, false, false, m.count_for("k", NOW)),
        Err(CLOSED)
    );
    m.push("k", "c", "agora", 20).unwrap();
    assert_eq!(m.count_for("k", NOW), 1);
    assert_eq!(m.count_for("k", 5_000), 2);
}

#[test]
fn a_reminder_whose_words_would_not_open_a_session_is_refused_when_set() {
    let limit = argos_core::launch::PROMPT_MAX;
    let head = "Lembrete de obra, guardado pelo Argos para agora: "
        .chars()
        .count();
    assert_eq!(fits("obra", &"x".repeat(limit - head)), Ok(()));
    assert_eq!(
        fits("obra", &"x".repeat(limit - head + 1)),
        Err(TOO_LONG_TO_OPEN)
    );
    assert_eq!(
        TOO_LONG_TO_OPEN,
        "O lembrete passa do teto do pedido que abre uma sessão (8000 caracteres, com o nome de quem marcou)."
    );
}

#[test]
fn a_day_that_does_not_exist_in_the_year_says_so() {
    // 30/11/2026: 29/02/2027 does not exist, nor 31/04 in any year.
    assert_eq!(remind_at("29/02 10:00", EVENING, SALVADOR), Err(NO_DAY));
    assert_eq!(remind_at("31/04 10:00", EVENING, SALVADOR), Err(NO_DAY));
    assert_eq!(
        remind_at("31/12 10:00", EVENING, SALVADOR).map(|_| ()),
        Ok(())
    );
}

#[test]
fn the_home_a_reminder_climbs_under_is_the_one_its_folder_is_written_under() {
    // On macOS the temporary home is /var/…, a link to /private/var/…: a folder kept by its real
    // path climbs under the real home, one written as typed under the home as typed.
    let (home, real) = ("/var/h", Some("/private/var/h"));
    assert_eq!(home_of("/private/var/h/work", home, real), "/private/var/h");
    assert_eq!(home_of("/var/h/work", home, real), "/var/h");
    assert_eq!(home_of("/outro/lugar", home, real), "/var/h");
    assert_eq!(home_of("/var/h/work", home, None), "/var/h");
}
