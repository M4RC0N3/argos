//! His phone turns a sector on or off with a passkey: the key enters only with his yes in the
//! window, after the code he compares; the phone's ask opens in its own turn and changes a sector
//! only with a signature that checks. The test plays the phone with a P-256 key of its own.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use argos_core::proto::{CompanyAction, Message, Request};
use argos_core::remote::{self, Assertion};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde_json::json;
use sha2::{Digest, Sha256};
use support::{McpCall, Opts, TestClient, TestDaemon, reply_error};

const PROFILE: &str = "perfil-teste";
const RP: &str = "remoto.exemplo";
const ORIGIN: &str = "https://remoto.exemplo";
const CREDENTIAL: &[u8] = b"credencial-do-teste";

/// An invented company: `loja`, whose chief opens in the test sessions' folder.
const COMPANY: &str = r#"{
  "perfil-teste": {
    "setores": [
      {"id": "loja", "rotulo": "A loja", "pastas": ["{root}/work"],
       "postos": [{"nome": "loja-chefe", "cargo": "chefe"}, {"nome": "loja-codigo", "cargo": "codigo"}]},
      {"id": "base", "pastas": ["{root}/work"],
       "postos": [{"nome": "base-chefe", "cargo": "chefe"}]}
    ]
  }
}"#;

fn opts() -> Opts {
    Opts {
        central: true,
        table: Some(format!("{PROFILE}\t{{root}}/work\npadrao\t{PROFILE}\n")),
        company_json: Some(COMPANY.into()),
        remote: Some((RP, ORIGIN)),
        ..Opts::default()
    }
}

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn signer() -> SigningKey {
    SigningKey::from_bytes(&p256::FieldBytes::clone_from_slice(&[7; 32])).unwrap()
}

/// The phone key's SubjectPublicKeyInfo, as `getPublicKey()` gives it.
fn spki() -> Vec<u8> {
    let mut der = vec![
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    der.extend_from_slice(signer().verifying_key().to_encoded_point(false).as_bytes());
    der
}

fn client_data(kind: &str, challenge: &str) -> Vec<u8> {
    format!(
        r#"{{"type":"{kind}","challenge":"{challenge}","origin":"{ORIGIN}","crossOrigin":false}}"#
    )
    .into_bytes()
}

/// What the phone signs to say yes to `challenge`, with the count `count`.
fn assertion(challenge: &str, count: u32) -> Assertion {
    let client = client_data("webauthn.get", challenge);
    let mut auth = Sha256::digest(RP.as_bytes()).to_vec();
    auth.push(0x05);
    auth.extend_from_slice(&count.to_be_bytes());
    let mut signed = auth.clone();
    signed.extend_from_slice(&Sha256::digest(&client));
    let signature: Signature = signer().sign(&signed);
    Assertion {
        id: b64(CREDENTIAL),
        authenticator_data: b64(&auth),
        client_data: b64(&client),
        signature: b64(signature.to_der().as_bytes()),
    }
}

/// The window that shows confirmations.
fn window(d: &TestDaemon) -> TestClient {
    let mut c = d.client();
    let reply = c.request(Request::ConfirmListen {
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
    c
}

fn shown(c: &mut TestClient) -> Message {
    c.next_matching(
        |m| matches!(m, Message::Confirm { .. }),
        Duration::from_secs(10),
    )
}

fn reply_to(c: &mut TestClient, id: u64) -> Option<String> {
    reply_error(&c.next_matching(
        |m| matches!(m, Message::Reply { id: i, .. } if *i == id),
        Duration::from_secs(15),
    ))
}

fn challenge(phone: &mut TestClient) -> String {
    let id = phone.send(Request::RemoteKeyChallenge {});
    let m = phone.next_matching(
        |m| matches!(m, Message::RemoteChallenge { .. }),
        Duration::from_secs(10),
    );
    assert_eq!(reply_to(phone, id), None);
    let Message::RemoteChallenge {
        challenge,
        rp_id,
        user,
    } = m
    else {
        unreachable!()
    };
    assert_eq!(rp_id, RP);
    assert_eq!(remote::decode(&user).unwrap().len(), 16);
    challenge
}

/// The phone offers its key; the id the reply will come on.
fn offer(phone: &mut TestClient) -> u64 {
    let challenge = challenge(phone);
    phone.send(Request::RemoteKeyOffer {
        credential: b64(CREDENTIAL),
        spki: b64(&spki()),
        client_data: b64(&client_data("webauthn.create", &challenge)),
        label: "iPhone do teste".into(),
        challenge,
    })
}

/// The phone's key, on file through the window's yes.
fn register(d: &TestDaemon, w: &mut TestClient) {
    let mut phone = d.client();
    let id = offer(&mut phone);
    let Message::Confirm { ask, .. } = shown(w) else {
        unreachable!()
    };
    let reply = w.request(Request::ConfirmAnswer {
        ask,
        yes: true,
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
    assert_eq!(reply_to(&mut phone, id), None);
}

/// The phone asks to turn `sector` on: its ask's number, the challenge, and the id the final
/// reply comes on.
fn ask_on(phone: &mut TestClient, sector: &str) -> (u64, String, u64) {
    let id = phone.send(Request::CompanyAskRemote {
        profile: PROFILE.into(),
        ask: CompanyAction::Power {
            sector: sector.into(),
            on: true,
        },
    });
    let m = phone.next_matching(
        |m| matches!(m, Message::RemoteAsk { .. } | Message::Reply { .. }),
        Duration::from_secs(10),
    );
    let Message::RemoteAsk { ask, challenge, .. } = m else {
        panic!("no remote_ask: {m:?}");
    };
    (ask, challenge, id)
}

fn ask_refused(phone: &mut TestClient, sector: &str) -> Option<String> {
    reply_error(&phone.request(Request::CompanyAskRemote {
        profile: PROFILE.into(),
        ask: CompanyAction::Power {
            sector: sector.into(),
            on: true,
        },
    }))
}

fn answer(phone: &mut TestClient, ask: u64, yes: bool, a: Option<Assertion>) -> Option<String> {
    reply_error(&phone.request(Request::ConfirmAnswerRemote {
        ask,
        yes,
        assertion: a,
    }))
}

fn powered(d: &TestDaemon) -> String {
    std::fs::read_to_string(d.paths.home.join("empresa.json")).unwrap_or_default()
}

fn keys_file(d: &TestDaemon) -> std::path::PathBuf {
    d.paths.home.join("remote-keys.json")
}

#[test]
fn with_no_configuration_every_remote_op_refuses_but_the_list_says_so() {
    let d = TestDaemon::start(Opts {
        remote: None,
        ..opts()
    });
    let mut c = d.client();
    let id = c.send(Request::RemoteKeys {});
    let m = c.next_matching(
        |m| matches!(m, Message::RemoteKeys { .. }),
        Duration::from_secs(10),
    );
    assert_eq!(
        m,
        Message::RemoteKeys {
            configured: false,
            keys: vec![]
        }
    );
    assert_eq!(reply_to(&mut c, id), None);
    let not = Some(remote::NOT_CONFIGURED.to_string());
    assert_eq!(reply_error(&c.request(Request::RemoteKeyChallenge {})), not);
    assert_eq!(ask_refused(&mut c, "loja"), not);
    assert_eq!(answer(&mut c, 1, false, None), not);
}

#[test]
fn the_window_saves_the_phones_key_after_he_compares_the_code() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    let mut phone = d.client();
    let id = offer(&mut phone);
    let m = shown(&mut w);
    let Message::Confirm {
        ask,
        title,
        verb,
        by,
        action,
        code,
        ..
    } = m
    else {
        unreachable!()
    };
    assert_eq!(title, "Cadastrar este celular?");
    assert_eq!(verb, "Cadastrar");
    assert_eq!(by, "celular");
    assert_eq!(action, "key");
    assert_eq!(code, Some(remote::code(&spki())));
    assert!(!keys_file(&d).exists(), "nothing before his yes");
    // The phone never says yes to its own key.
    assert_eq!(
        answer(&mut phone, ask, true, Some(assertion("x", 1))).as_deref(),
        Some(remote::KEY_BY_WINDOW)
    );
    assert_eq!(
        reply_error(&w.request(Request::ConfirmAnswer {
            ask,
            yes: true,
            nonce: String::new()
        })),
        None
    );
    assert_eq!(reply_to(&mut phone, id), None);
    let mode = std::fs::metadata(keys_file(&d))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let id = phone.send(Request::RemoteKeys {});
    let m = phone.next_matching(
        |m| matches!(m, Message::RemoteKeys { .. }),
        Duration::from_secs(10),
    );
    let Message::RemoteKeys { configured, keys } = m else {
        unreachable!()
    };
    assert!(configured);
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].id, b64(CREDENTIAL));
    assert_eq!(keys[0].label, "iPhone do teste");
    assert_eq!(reply_to(&mut phone, id), None);
    // The same key again is refused.
    let again = offer(&mut phone);
    assert_eq!(
        reply_to(&mut phone, again).as_deref(),
        Some(remote::KNOWN_KEY)
    );
}

#[test]
fn a_challenge_is_used_once_offers_count_toward_the_limit_and_a_refused_one_saves_nothing() {
    let d = TestDaemon::start(opts());
    let _w = window(&d);
    let mut phone = d.client();
    let used = challenge(&mut phone);
    let make = |challenge: &str, kind: &str| Request::RemoteKeyOffer {
        challenge: challenge.into(),
        credential: b64(CREDENTIAL),
        spki: b64(&spki()),
        client_data: b64(&client_data(kind, challenge)),
        label: String::new(),
    };
    // A get where a create belongs: refused, and the challenge is gone.
    assert_eq!(
        reply_error(&phone.request(make(&used, "webauthn.get"))).as_deref(),
        Some(remote::BAD_OFFER)
    );
    assert_eq!(
        reply_error(&phone.request(make(&used, "webauthn.create"))).as_deref(),
        Some(remote::BAD_OFFER)
    );
    assert_eq!(
        reply_error(&phone.request(make("nunca-dado", "webauthn.create"))).as_deref(),
        Some(remote::BAD_OFFER)
    );
    // Three offers in the minute: the fourth is one too many, a good challenge or not.
    let fresh = challenge(&mut phone);
    assert_eq!(
        reply_error(&phone.request(make(&fresh, "webauthn.create"))).as_deref(),
        Some(remote::TOO_MANY)
    );
    assert!(!keys_file(&d).exists());
}

#[test]
fn the_phones_signed_yes_turns_the_sector_on_and_a_bad_one_changes_nothing() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    register(&d, &mut w);
    let mut phone = d.client();
    let (ask, challenge, id) = ask_on(&mut phone, "loja");
    let Message::Confirm {
        ask: on_screen,
        by,
        title,
        action,
        ..
    } = shown(&mut w)
    else {
        unreachable!()
    };
    assert_eq!(
        (on_screen, by.as_str(), title.as_str(), action.as_str()),
        (ask, "celular", "Ligar o setor A loja?", "power")
    );
    assert!(!powered(&d).contains("loja"), "opening changes nothing");
    // A yes with no signature, or one over another challenge, is refused and the ask stays.
    assert_eq!(
        answer(&mut phone, ask, true, None).as_deref(),
        Some(remote::NO_SIGNATURE)
    );
    assert_eq!(
        answer(&mut phone, ask, true, Some(assertion("b3V0cm8", 1))).as_deref(),
        Some(remote::BAD_SIGNATURE)
    );
    assert!(!powered(&d).contains("loja"));
    assert_eq!(
        answer(&mut phone, ask, true, Some(assertion(&challenge, 1))),
        None
    );
    assert_eq!(reply_to(&mut phone, id), None);
    assert!(powered(&d).contains("loja"));
    w.next_matching(
        |m| matches!(m, Message::ConfirmGone { ask: a } if *a == ask),
        Duration::from_secs(10),
    );
    // The count went up on file; the same signature never counts again.
    let file = std::fs::read_to_string(keys_file(&d)).unwrap();
    assert!(file.contains("\"sign_count\": 1"), "{file}");
    assert_eq!(
        answer(&mut phone, ask, true, Some(assertion(&challenge, 2))).as_deref(),
        Some(argos_core::confirm::GONE)
    );
}

#[test]
fn the_phones_no_needs_no_signature_and_says_where_he_refused() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    register(&d, &mut w);
    let mut phone = d.client();
    let (ask, _, id) = ask_on(&mut phone, "loja");
    assert_eq!(answer(&mut phone, ask, false, None), None);
    assert_eq!(
        reply_to(&mut phone, id).as_deref(),
        Some(remote::REFUSED_PHONE)
    );
    assert!(!powered(&d).contains("loja"));
}

#[test]
fn the_window_may_answer_the_phones_ask_and_the_first_answer_counts() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    register(&d, &mut w);
    let mut phone = d.client();
    let (ask, challenge, id) = ask_on(&mut phone, "loja");
    shown(&mut w);
    let reply = w.request(Request::ConfirmAnswer {
        ask,
        yes: true,
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
    assert_eq!(reply_to(&mut phone, id), None);
    assert!(powered(&d).contains("loja"));
    assert_eq!(
        answer(&mut phone, ask, true, Some(assertion(&challenge, 1))).as_deref(),
        Some(argos_core::confirm::GONE)
    );
}

#[test]
fn the_phone_has_its_own_turn_and_its_own_limit() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    let sessions = w.next_sessions(|s| s.iter().any(|v| v.central && v.open));
    let central = sessions.iter().find(|v| v.central).unwrap().key.clone();
    w.attach(&central, 80, 24);
    // The central's ask is on his screen.
    let call: McpCall = support::mcp_inside(
        &d,
        &mut w,
        &central,
        "argos_company_power",
        json!({"sector": "base", "on": true, "reason": "Um motivo inventado."}),
        None,
    );
    let Message::Confirm {
        ask: central_ask, ..
    } = shown(&mut w)
    else {
        unreachable!()
    };
    let mut phone = d.client();
    // The phone opens its own all the same, and a second one waits for the first.
    let (ask, _, id) = ask_on(&mut phone, "loja");
    let mut other = d.client();
    assert_eq!(
        ask_refused(&mut other, "loja").as_deref(),
        Some(remote::BUSY)
    );
    // The phone answers only its own ask, never the central's: a no without a signature to it
    // is refused, and the central's ask stays on his screen.
    assert_eq!(
        answer(&mut phone, ask - 1, false, None).as_deref(),
        Some(remote::NOT_PHONES)
    );
    assert_eq!(
        answer(&mut phone, ask - 1, true, Some(assertion("x", 1))).as_deref(),
        Some(remote::NOT_PHONES)
    );
    assert_eq!(answer(&mut phone, ask, false, None), None);
    assert_eq!(
        reply_to(&mut phone, id).as_deref(),
        Some(remote::REFUSED_PHONE)
    );
    // Three asks a minute: the busy one and this one counted, the fourth is one too many.
    let (ask, _, _) = ask_on(&mut phone, "loja");
    assert_eq!(answer(&mut phone, ask, false, None), None);
    assert_eq!(
        ask_refused(&mut other, "loja").as_deref(),
        Some(remote::TOO_MANY)
    );
    // The central's ask was never touched: the window still answers it.
    let reply = w.request(Request::ConfirmAnswer {
        ask: central_ask,
        yes: false,
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
    assert_eq!(
        support::mcp_result(&call, Duration::from_secs(15)).0,
        "Ele recusou na janela do Argos. Nada mudou."
    );
}

/// The central, attached by the window, asks to turn `sector` on through the MCP.
fn central_asks(d: &TestDaemon, w: &mut TestClient, sector: &str) -> McpCall {
    let sessions = w.next_sessions(|s| s.iter().any(|v| v.central && v.open));
    let central = sessions.iter().find(|v| v.central).unwrap().key.clone();
    w.attach(&central, 80, 24);
    support::mcp_inside(
        d,
        w,
        &central,
        "argos_company_power",
        json!({"sector": sector, "on": true, "reason": "Um motivo inventado."}),
        None,
    )
}

#[test]
fn the_phones_open_ask_never_holds_the_centrals_turn() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    let mut phone = d.client();
    let (phone_ask, _, _) = ask_on(&mut phone, "loja");
    let Message::Confirm { ask, .. } = shown(&mut w) else {
        unreachable!()
    };
    assert_eq!(ask, phone_ask);
    // With the phone's ask on, the central's still opens, is shown and is answered.
    let call = central_asks(&d, &mut w, "base");
    let Message::Confirm { ask, by, .. } = shown(&mut w) else {
        unreachable!()
    };
    assert_eq!(by, "central");
    let reply = w.request(Request::ConfirmAnswer {
        ask,
        yes: false,
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
    assert_eq!(
        support::mcp_result(&call, Duration::from_secs(15)).0,
        "Ele recusou na janela do Argos. Nada mudou."
    );
}

#[test]
fn the_phones_sector_ask_outlives_the_window_and_his_signed_yes_still_counts() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    register(&d, &mut w);
    let mut phone = d.client();
    let (ask, challenge, id) = ask_on(&mut phone, "loja");
    shown(&mut w);
    w.close();
    // Past the window's leaving the ask is still open, and the phone's signed yes turns it on.
    std::thread::sleep(Duration::from_millis(300));
    assert!(!powered(&d).contains("loja"));
    assert_eq!(
        answer(&mut phone, ask, true, Some(assertion(&challenge, 1))),
        None
    );
    assert_eq!(reply_to(&mut phone, id), None);
    assert!(powered(&d).contains("loja"));
}

#[test]
fn a_key_offer_ends_when_the_window_leaves() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    let mut phone = d.client();
    let id = offer(&mut phone);
    shown(&mut w);
    w.close();
    assert_eq!(
        reply_to(&mut phone, id).as_deref(),
        Some(argos_core::confirm::WINDOW_CLOSED)
    );
    assert!(!keys_file(&d).exists());
}

#[test]
fn a_key_offer_with_no_listening_window_is_refused_at_once_and_uses_its_challenge() {
    let d = TestDaemon::start(opts());
    let mut phone = d.client();
    let used = challenge(&mut phone);
    let make = || Request::RemoteKeyOffer {
        challenge: used.clone(),
        credential: b64(CREDENTIAL),
        spki: b64(&spki()),
        client_data: b64(&client_data("webauthn.create", &used)),
        label: String::new(),
    };
    // The test's client runs the window's program, so it reads as a window that does not listen.
    assert_eq!(
        reply_error(&phone.request(make())).as_deref(),
        Some(argos_core::confirm::OLD_WINDOW)
    );
    let _w = window(&d);
    assert_eq!(
        reply_error(&phone.request(make())).as_deref(),
        Some(remote::BAD_OFFER)
    );
    assert!(!keys_file(&d).exists());
}

#[test]
fn only_a_sector_goes_by_the_phone() {
    let d = TestDaemon::start(opts());
    let mut phone = d.client();
    let reply = phone.request(Request::CompanyAskRemote {
        profile: PROFILE.into(),
        ask: CompanyAction::Hire {
            post: "loja-codigo".into(),
        },
    });
    assert_eq!(reply_error(&reply).as_deref(), Some(remote::ONLY_POWER));
}

#[test]
fn the_phones_ask_opens_with_the_window_closed_and_expires_in_its_own_words() {
    let d = TestDaemon::start(Opts {
        confirm_secs: Some(2),
        ..opts()
    });
    let mut phone = d.client();
    let (_, _, id) = ask_on(&mut phone, "loja");
    assert_eq!(
        reply_to(&mut phone, id).as_deref(),
        Some("Ele não respondeu em 2 s. Nada mudou.")
    );
    assert!(!powered(&d).contains("loja"));
}

#[test]
fn a_key_is_taken_out_only_by_the_window() {
    let d = TestDaemon::start(opts());
    let mut w = window(&d);
    register(&d, &mut w);
    let reply = w.request_as_is(Request::RemoteKeyRemove {
        credential: b64(CREDENTIAL),
        nonce: "inventado".into(),
    });
    assert_eq!(
        reply_error(&reply).as_deref(),
        Some(remote::REMOVE_BY_WINDOW)
    );
    let reply = w.request(Request::RemoteKeyRemove {
        credential: b64(CREDENTIAL),
        nonce: String::new(),
    });
    assert_eq!(reply_error(&reply), None);
    let file = std::fs::read_to_string(keys_file(&d)).unwrap();
    assert!(!file.contains(&b64(CREDENTIAL)), "{file}");
}

#[test]
fn a_keys_file_that_does_not_read_goes_aside() {
    let d = TestDaemon::start(Opts {
        remote_keys_json: Some("{ isto não é json".into()),
        ..opts()
    });
    let mut c = d.client();
    let id = c.send(Request::RemoteKeys {});
    let m = c.next_matching(
        |m| matches!(m, Message::RemoteKeys { .. }),
        Duration::from_secs(10),
    );
    assert_eq!(
        m,
        Message::RemoteKeys {
            configured: true,
            keys: vec![]
        }
    );
    assert_eq!(reply_to(&mut c, id), None);
    let aside = std::fs::read_dir(&d.paths.home)
        .unwrap()
        .filter_map(Result::ok)
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("remote-keys.json.bad-")
        });
    assert!(aside);
    assert!(!keys_file(&d).exists());
}
