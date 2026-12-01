//! His phone answers a confirmation with a passkey. What a WebAuthn signature must say before a
//! sector changes, the keys file, the 6-digit code he compares, the single-use challenges and the
//! phone's own words. No IO, no network: argosd hands in the bytes, the clock and the randomness.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::confirm::Dialog;

/// Every remote operation but `remote_keys`, with no `ARGOS_REMOTE_RP_ID` or `ARGOS_REMOTE_ORIGIN`.
pub const NOT_CONFIGURED: &str = "O celular não está configurado no Argos.";
/// A yes whose signature does not check: the confirmation stays open until its time.
pub const BAD_SIGNATURE: &str = "A assinatura do celular não confere. Nada mudou.";
pub const NO_SIGNATURE: &str = "Um sim do celular precisa da assinatura. Nada mudou.";
pub const BUSY: &str = "Outro pedido do celular está aberto. Nada mudou; peça de novo depois.";
pub const TOO_MANY: &str = "Pedidos demais do celular; espere um minuto.";
pub const ONLY_POWER: &str = "Pelo celular, só ligar e desligar um setor.";
pub const KEY_BY_WINDOW: &str = "Só a janela do Argos cadastra um celular.";
/// `confirm_answer_remote` on a session's ask (the central's): it stays on his screen.
pub const NOT_PHONES: &str =
    "Esse pedido é da janela do Argos; o celular só responde aos pedidos dele.";
pub const KNOWN_KEY: &str = "Esse celular já está cadastrado.";
pub const NO_SUCH_KEY: &str = "Essa chave do celular não está cadastrada.";
pub const BAD_OFFER: &str = "O cadastro do celular não confere. Nada mudou.";
pub const NOT_P256: &str = "Só uma chave ES256 (P-256) cadastra um celular.";
/// A no through the phone's path: any client may send it, so it says where, not who.
pub const REFUSED_PHONE: &str = "O pedido foi recusado. Nada mudou.";
pub const KEY_SAVED: &str = "O celular foi cadastrado.";
pub const KEY_NOT_SAVED: &str = "A chave do celular não foi gravada.";
pub const REMOVE_BY_WINDOW: &str = "Só a janela do Argos tira uma chave do celular.";
pub const NO_RANDOM: &str = "O Argos não conseguiu um número aleatório. Nada mudou.";

/// How long a challenge lives, in seconds.
pub const CHALLENGE_SECS: i64 = 120;
/// The most challenges for a key waiting at once: a new one pushes the oldest out.
pub const CHALLENGES_MAX: usize = 16;
/// The most remote asks (a key offer or a sector) in `RATE_SECS`.
pub const RATE_MAX: usize = 3;
pub const RATE_SECS: i64 = 60;
/// The most of a key's label, in characters.
pub const LABEL_MAX: usize = 40;
/// Who asked, as the window shows a remote ask.
pub const BY_PHONE: &str = "celular";

/// The relying party argosd checks against: both from the LaunchAgent, or no phone at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub rp_id: String,
    pub origin: String,
}

impl Config {
    /// `ARGOS_REMOTE_RP_ID` and `ARGOS_REMOTE_ORIGIN`, both set and not blank.
    pub fn of(rp_id: Option<&str>, origin: Option<&str>) -> Option<Config> {
        let rp_id = rp_id.map(str::trim).filter(|v| !v.is_empty())?;
        let origin = origin.map(str::trim).filter(|v| !v.is_empty())?;
        Some(Config {
            rp_id: rp_id.into(),
            origin: origin.into(),
        })
    }

    /// The `user.id` the page registers with: the same for every call, from the RP ID.
    pub fn user(&self) -> String {
        let hash = Sha256::digest(format!("argos-remote-user:{}", self.rp_id).as_bytes());
        b64url(&hash[..16])
    }
}

/// base64url with no padding, WebAuthn's.
pub fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Bytes in base64url with no padding, as the contract has every field on the wire.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(text).ok()
}

/// A key on file, which keeps it in standard base64.
fn file_spki(text: &str) -> Option<Vec<u8>> {
    STANDARD.decode(text).ok()
}

/// The code he compares between the window and the phone: the first 4 bytes of the SHA-256 of
/// the key's DER, big-endian, modulo 1 000 000, with leading zeros.
pub fn code(spki: &[u8]) -> String {
    let hash = Sha256::digest(spki);
    let n = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]);
    format!("{:06}", n % 1_000_000)
}

/// A key's label as it is kept and shown: on one line, trimmed, at most `LABEL_MAX` characters.
pub fn label(text: &str) -> String {
    crate::confirm::reason(text)
        .chars()
        .take(LABEL_MAX)
        .collect()
}

/// What the phone hears when he answered neither on it nor in the window within `secs`.
pub fn expired(secs: u64) -> String {
    format!(
        "Ele não respondeu em {}. Nada mudou.",
        crate::confirm::span(secs)
    )
}

/// The challenge of a remote ask: the SHA-256 of what it asks and 32 random bytes, in base64url.
pub fn ask_challenge(ask: u64, sector: &str, on: bool, until: i64, random: &[u8; 32]) -> String {
    let mut hash = Sha256::new();
    hash.update(b"argos-remote-ask\0");
    hash.update(ask.to_be_bytes());
    hash.update(sector.as_bytes());
    hash.update([0, u8::from(on)]);
    hash.update(until.to_be_bytes());
    hash.update(random);
    b64url(&hash.finalize())
}

/// The window's dialog of a key offer.
pub fn key_dialog(label: &str) -> Dialog {
    let named = if label.is_empty() {
        "Este celular".to_string()
    } else {
        format!("O celular \"{label}\"")
    };
    Dialog {
        title: "Cadastrar este celular?".into(),
        what: format!(
            "{named} passa a ligar e desligar os setores com Face ID. Confira se ele mostra o mesmo código."
        ),
        verb: "Cadastrar".into(),
    }
}

/// The log line of a phone's ask: never its challenge.
pub fn log_asked(ask: u64, sector: &str, on: bool) -> String {
    let word = if on { "power-on" } else { "power-off" };
    format!("argosd: confirmação {ask} pedida {word} {sector} pelo celular")
}

/// The log line of a key offer: the first 8 characters of its id.
pub fn log_offered(ask: u64, id: &str) -> String {
    format!(
        "argosd: confirmação {ask} pedida key {} pelo celular",
        short(id)
    )
}

pub fn log_saved(id: &str) -> String {
    format!("argosd: chave do celular cadastrada {}", short(id))
}

pub fn log_removed(id: &str) -> String {
    format!("argosd: chave do celular tirada {}", short(id))
}

pub fn log_offer_refused(why: Refusal) -> String {
    format!("argosd: cadastro do celular recusado ({})", why.word())
}

pub fn log_refused(why: Refusal) -> String {
    format!("argosd: assinatura recusada ({})", why.word())
}

fn short(id: &str) -> String {
    id.chars().take(8).collect()
}

/// A key on file.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// The credential id, base64url with no padding.
    pub id: String,
    /// The P-256 public key, DER (SubjectPublicKeyInfo), standard base64.
    pub spki: String,
    pub sign_count: u32,
    /// When it was saved, unix seconds.
    pub added: i64,
    pub label: String,
}

/// A key as `remote_keys` shows it: never the key, never its count.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct KeyView {
    pub id: String,
    pub added: i64,
    pub label: String,
}

/// `~/.argos/remote-keys.json`.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Keys {
    pub keys: Vec<Key>,
}

impl Keys {
    /// The file, every key a P-256 one with an id that decodes, no id twice.
    pub fn from_json(text: &str) -> Result<Keys, String> {
        let keys: Keys = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for (i, key) in keys.keys.iter().enumerate() {
            let id = decode(&key.id).filter(|b| !b.is_empty()).ok_or("id")?;
            let spki = file_spki(&key.spki).ok_or("spki")?;
            VerifyingKey::from_public_key_der(&spki).map_err(|_| "spki")?;
            if keys.keys[..i]
                .iter()
                .any(|k| decode(&k.id).as_deref() == Some(&id[..]))
            {
                return Err("id repetido".into());
            }
        }
        Ok(keys)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("keys serialize")
    }

    pub fn views(&self) -> Vec<KeyView> {
        self.keys
            .iter()
            .map(|k| KeyView {
                id: k.id.clone(),
                added: k.added,
                label: k.label.clone(),
            })
            .collect()
    }

    /// Whether a key with `id`'s bytes is on file.
    pub fn has(&self, id: &str) -> bool {
        self.find(id).is_some()
    }

    /// The key whose id is `id`'s bytes, whatever base64 it came in.
    fn find(&self, id: &str) -> Option<usize> {
        let id = decode(id).filter(|b| !b.is_empty())?;
        self.keys
            .iter()
            .position(|k| decode(&k.id).as_deref() == Some(&id[..]))
    }

    /// A new key, refused when its id is on file.
    pub fn add(&mut self, key: Key) -> Result<(), String> {
        if self.find(&key.id).is_some() {
            return Err(KNOWN_KEY.into());
        }
        self.keys.push(key);
        Ok(())
    }

    /// Takes a key out; the id it had, as it was kept.
    pub fn remove(&mut self, id: &str) -> Result<String, String> {
        let i = self.find(id).ok_or(NO_SUCH_KEY)?;
        Ok(self.keys.remove(i).id)
    }
}

/// Why a signature or an offer was refused: a short fixed word for the log, and the same
/// sentence to the phone for any of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    UnknownKey,
    Encoding,
    Type,
    Challenge,
    Origin,
    CrossOrigin,
    RpId,
    NoPresence,
    NoVerification,
    Counter,
    Signature,
    Used,
    NotP256,
}

impl Refusal {
    pub fn word(self) -> &'static str {
        match self {
            Refusal::UnknownKey => "chave desconhecida",
            Refusal::Encoding => "formato",
            Refusal::Type => "tipo",
            Refusal::Challenge => "challenge",
            Refusal::Origin => "origem",
            Refusal::CrossOrigin => "outra origem",
            Refusal::RpId => "rp id",
            Refusal::NoPresence => "sem presença",
            Refusal::NoVerification => "sem verificação",
            Refusal::Counter => "contador",
            Refusal::Signature => "assinatura",
            Refusal::Used => "challenge usado",
            Refusal::NotP256 => "não é P-256",
        }
    }
}

/// What the phone signs to say yes: all four base64url with no padding.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Assertion {
    pub id: String,
    pub authenticator_data: String,
    pub client_data: String,
    pub signature: String,
}

/// Checks `client_data` (its raw bytes) says `kind`, the exact `challenge` and the origin, not
/// from another origin.
fn client_data(config: &Config, bytes: &[u8], kind: &str, challenge: &str) -> Result<(), Refusal> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| Refusal::Encoding)?;
    let field = |name: &str| value.get(name).and_then(serde_json::Value::as_str);
    if field("type") != Some(kind) {
        return Err(Refusal::Type);
    }
    if field("challenge") != Some(challenge) {
        return Err(Refusal::Challenge);
    }
    if field("origin") != Some(config.origin.as_str()) {
        return Err(Refusal::Origin);
    }
    match value.get("crossOrigin") {
        None | Some(serde_json::Value::Bool(false)) => Ok(()),
        Some(_) => Err(Refusal::CrossOrigin),
    }
}

/// His yes from the phone to the ask whose challenge is `challenge`: the key is on file, the
/// client data is a `webauthn.get` of this challenge from this origin, the authenticator data is
/// of this RP ID with him present and verified and a count that went up (or 0 on both sides, a
/// synced passkey), and the signature is the key's over both. On success the challenge is used
/// up and the key keeps the new count; a refusal changes nothing.
pub fn verify(
    config: &Config,
    challenge: &mut Option<String>,
    keys: &mut Keys,
    assertion: &Assertion,
) -> Result<(), Refusal> {
    let expected = challenge.as_deref().ok_or(Refusal::Used)?;
    let at = keys.find(&assertion.id).ok_or(Refusal::UnknownKey)?;
    let key = &keys.keys[at];
    let client = decode(&assertion.client_data).ok_or(Refusal::Encoding)?;
    client_data(config, &client, "webauthn.get", expected)?;
    let auth = decode(&assertion.authenticator_data).ok_or(Refusal::Encoding)?;
    if auth.len() < 37 {
        return Err(Refusal::Encoding);
    }
    if auth[..32] != Sha256::digest(config.rp_id.as_bytes())[..] {
        return Err(Refusal::RpId);
    }
    let flags = auth[32];
    if flags & 0x01 == 0 {
        return Err(Refusal::NoPresence);
    }
    if flags & 0x04 == 0 {
        return Err(Refusal::NoVerification);
    }
    let count = u32::from_be_bytes([auth[33], auth[34], auth[35], auth[36]]);
    if !(count > key.sign_count || (count == 0 && key.sign_count == 0)) {
        return Err(Refusal::Counter);
    }
    let spki = file_spki(&key.spki).ok_or(Refusal::Encoding)?;
    let public = VerifyingKey::from_public_key_der(&spki).map_err(|_| Refusal::NotP256)?;
    let der = decode(&assertion.signature).ok_or(Refusal::Encoding)?;
    let signature = Signature::from_der(&der).map_err(|_| Refusal::Signature)?;
    let mut signed = auth.clone();
    signed.extend_from_slice(&Sha256::digest(&client));
    public
        .verify(&signed, &signature)
        .map_err(|_| Refusal::Signature)?;
    keys.keys[at].sign_count = count;
    *challenge = None;
    Ok(())
}

/// A key the phone offers, checked: what the window's yes saves, and the code it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub key: Key,
    pub code: String,
}

/// A key offer: the client data is a `webauthn.create` of `challenge` from this origin, and the
/// key a P-256 one. The id is kept in base64url, the key in standard base64.
pub fn offer(
    config: &Config,
    challenge: &str,
    id: &str,
    spki: &str,
    client: &str,
    label_text: &str,
    now: i64,
) -> Result<Offered, Refusal> {
    let client = decode(client).ok_or(Refusal::Encoding)?;
    client_data(config, &client, "webauthn.create", challenge)?;
    let id = decode(id)
        .filter(|b| !b.is_empty() && b.len() <= 1023)
        .ok_or(Refusal::Encoding)?;
    let der = decode(spki).ok_or(Refusal::Encoding)?;
    VerifyingKey::from_public_key_der(&der).map_err(|_| Refusal::NotP256)?;
    Ok(Offered {
        code: code(&der),
        key: Key {
            id: b64url(&id),
            spki: STANDARD.encode(&der),
            sign_count: 0,
            added: now,
            label: label(label_text),
        },
    })
}

/// The challenges handed out for a key offer: each lives `CHALLENGE_SECS` and is used once.
#[derive(Debug, Default)]
pub struct Challenges {
    open: Vec<(String, i64)>,
}

impl Challenges {
    /// A new challenge from 32 random bytes; the oldest goes when `CHALLENGES_MAX` wait.
    pub fn issue(&mut self, random: &[u8; 32], now: i64) -> String {
        self.open.retain(|(_, until)| *until > now);
        if self.open.len() >= CHALLENGES_MAX {
            self.open.remove(0);
        }
        let challenge = b64url(random);
        self.open.push((challenge.clone(), now + CHALLENGE_SECS));
        challenge
    }

    /// Whether `challenge` was handed out, is alive and not used; it is used now either way.
    pub fn take(&mut self, challenge: &str, now: i64) -> bool {
        let found = self
            .open
            .iter()
            .position(|(c, until)| c == challenge && *until > now);
        self.open.retain(|(c, _)| c != challenge);
        found.is_some()
    }
}

/// The phone's own count of asks: `RATE_MAX` in `RATE_SECS`.
#[derive(Debug, Default)]
pub struct Rate {
    at: Vec<i64>,
}

impl Rate {
    /// Whether one more may go now, counting it when it may.
    pub fn allow(&mut self, now: i64) -> bool {
        self.at.retain(|t| now - *t < RATE_SECS);
        if self.at.len() >= RATE_MAX {
            return false;
        }
        self.at.push(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::signature::Signer;

    const RP: &str = "remoto.exemplo";
    const ORIGIN: &str = "https://remoto.exemplo";
    const CHALLENGE: &str = "Y2hhbGxlbmdlLWRvLXRlc3RlLWludmVudGFkby0zMmI";

    fn config() -> Config {
        Config::of(Some(RP), Some(ORIGIN)).unwrap()
    }

    /// The test's own P-256 key, from fixed bytes.
    fn signer(seed: u8) -> SigningKey {
        SigningKey::from_bytes(&p256::FieldBytes::clone_from_slice(&[seed; 32])).unwrap()
    }

    /// The key's SubjectPublicKeyInfo as `getPublicKey()` gives it: the fixed P-256 header, then
    /// the uncompressed point.
    fn spki(seed: u8) -> Vec<u8> {
        let mut der = vec![
            0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06,
            0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
        ];
        der.extend_from_slice(
            signer(seed)
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes(),
        );
        der
    }

    const ID: &[u8] = b"credencial-inventada";

    fn keys(count: u32) -> Keys {
        Keys {
            keys: vec![Key {
                id: b64url(ID),
                spki: STANDARD.encode(spki(7)),
                sign_count: count,
                added: 1_700_000_000,
                label: "iPhone de teste".into(),
            }],
        }
    }

    fn client_json(kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
        format!(r#"{{"type":"{kind}","challenge":"{challenge}","origin":"{origin}","crossOrigin":false}}"#)
            .into_bytes()
    }

    fn auth(rp: &str, flags: u8, count: u32) -> Vec<u8> {
        let mut out = Sha256::digest(rp.as_bytes()).to_vec();
        out.push(flags);
        out.extend_from_slice(&count.to_be_bytes());
        out
    }

    /// An assertion of `client` and `auth`, signed by the key of `seed` over `signed_client`.
    fn assertion_signed(seed: u8, client: &[u8], auth: &[u8], signed_client: &[u8]) -> Assertion {
        let mut signed = auth.to_vec();
        signed.extend_from_slice(&Sha256::digest(signed_client));
        let signature: Signature = signer(seed).sign(&signed);
        Assertion {
            id: b64url(ID),
            authenticator_data: b64url(auth),
            client_data: b64url(client),
            signature: b64url(signature.to_der().as_bytes()),
        }
    }

    fn assertion(client: &[u8], auth: &[u8]) -> Assertion {
        assertion_signed(7, client, auth, client)
    }

    fn good() -> Assertion {
        assertion(
            &client_json("webauthn.get", CHALLENGE, ORIGIN),
            &auth(RP, 0x05, 4),
        )
    }

    fn check(a: &Assertion, count: u32) -> Result<(), Refusal> {
        let mut challenge = Some(CHALLENGE.to_string());
        verify(&config(), &mut challenge, &mut keys(count), a)
    }

    #[test]
    fn a_valid_signature_checks_uses_the_challenge_and_keeps_the_count() {
        let mut challenge = Some(CHALLENGE.to_string());
        let mut on_file = keys(3);
        assert_eq!(
            verify(&config(), &mut challenge, &mut on_file, &good()),
            Ok(())
        );
        assert_eq!(challenge, None);
        assert_eq!(on_file.keys[0].sign_count, 4);
    }

    #[test]
    fn another_challenge_is_refused() {
        let a = assertion(
            &client_json("webauthn.get", "b3V0cm8tY2hhbGxlbmdl", ORIGIN),
            &auth(RP, 0x05, 4),
        );
        assert_eq!(check(&a, 0), Err(Refusal::Challenge));
        // The same challenge with padding is another text: compared as sent, never decoded.
        let padded = format!("{CHALLENGE}=");
        let a = assertion(
            &client_json("webauthn.get", &padded, ORIGIN),
            &auth(RP, 0x05, 4),
        );
        assert_eq!(check(&a, 0), Err(Refusal::Challenge));
    }

    #[test]
    fn another_origin_is_refused() {
        let a = assertion(
            &client_json("webauthn.get", CHALLENGE, "https://outro.exemplo"),
            &auth(RP, 0x05, 4),
        );
        assert_eq!(check(&a, 0), Err(Refusal::Origin));
        // A name that starts like his is another origin.
        for origin in [
            "https://remoto.exemplo.mal.exemplo",
            "https://remoto.exemplo.evil",
            "https://remoto.exemplo/",
        ] {
            let a = assertion(
                &client_json("webauthn.get", CHALLENGE, origin),
                &auth(RP, 0x05, 4),
            );
            assert_eq!(check(&a, 0), Err(Refusal::Origin), "{origin}");
        }
        let cross = format!(
            r#"{{"type":"webauthn.get","challenge":"{CHALLENGE}","origin":"{ORIGIN}","crossOrigin":true}}"#
        );
        let a = assertion(cross.as_bytes(), &auth(RP, 0x05, 4));
        assert_eq!(check(&a, 0), Err(Refusal::CrossOrigin));
    }

    #[test]
    fn another_rp_id_is_refused() {
        let a = assertion(
            &client_json("webauthn.get", CHALLENGE, ORIGIN),
            &auth("outro.exemplo", 0x05, 4),
        );
        assert_eq!(check(&a, 0), Err(Refusal::RpId));
    }

    #[test]
    fn a_creation_type_is_refused() {
        let a = assertion(
            &client_json("webauthn.create", CHALLENGE, ORIGIN),
            &auth(RP, 0x05, 4),
        );
        assert_eq!(check(&a, 0), Err(Refusal::Type));
    }

    #[test]
    fn without_user_verification_it_is_refused() {
        let a = assertion(
            &client_json("webauthn.get", CHALLENGE, ORIGIN),
            &auth(RP, 0x01, 4),
        );
        assert_eq!(check(&a, 0), Err(Refusal::NoVerification));
    }

    #[test]
    fn without_user_presence_it_is_refused() {
        let a = assertion(
            &client_json("webauthn.get", CHALLENGE, ORIGIN),
            &auth(RP, 0x04, 4),
        );
        assert_eq!(check(&a, 0), Err(Refusal::NoPresence));
    }

    #[test]
    fn a_count_that_goes_back_is_refused_and_zero_on_both_sides_is_a_synced_passkey() {
        let client = client_json("webauthn.get", CHALLENGE, ORIGIN);
        assert_eq!(
            check(&assertion(&client, &auth(RP, 0x05, 4)), 4),
            Err(Refusal::Counter)
        );
        assert_eq!(
            check(&assertion(&client, &auth(RP, 0x05, 3)), 4),
            Err(Refusal::Counter)
        );
        assert_eq!(
            check(&assertion(&client, &auth(RP, 0x05, 0)), 4),
            Err(Refusal::Counter)
        );
        assert_eq!(check(&assertion(&client, &auth(RP, 0x05, 0)), 0), Ok(()));
    }

    #[test]
    fn an_unknown_key_is_refused() {
        let mut a = good();
        a.id = b64url(b"outra-credencial");
        assert_eq!(check(&a, 0), Err(Refusal::UnknownKey));
        // Signed by another key under the known id.
        let client = client_json("webauthn.get", CHALLENGE, ORIGIN);
        let a = assertion_signed(9, &client, &auth(RP, 0x05, 4), &client);
        assert_eq!(check(&a, 0), Err(Refusal::Signature));
    }

    #[test]
    fn a_signature_of_another_client_data_is_refused() {
        let client = client_json("webauthn.get", CHALLENGE, ORIGIN);
        let other = client_json("webauthn.get", "b3V0cm8tY2hhbGxlbmdl", ORIGIN);
        let a = assertion_signed(7, &client, &auth(RP, 0x05, 4), &other);
        assert_eq!(check(&a, 0), Err(Refusal::Signature));
        // Bytes that are not a DER signature.
        let mut a = good();
        a.signature = b64url(b"nada");
        assert_eq!(check(&a, 0), Err(Refusal::Signature));
    }

    #[test]
    fn a_challenge_used_twice_is_refused_the_second_time() {
        let mut challenge = Some(CHALLENGE.to_string());
        let mut on_file = keys(0);
        let client = client_json("webauthn.get", CHALLENGE, ORIGIN);
        let a = assertion(&client, &auth(RP, 0x05, 0));
        assert_eq!(verify(&config(), &mut challenge, &mut on_file, &a), Ok(()));
        assert_eq!(
            verify(&config(), &mut challenge, &mut on_file, &a),
            Err(Refusal::Used)
        );
    }

    #[test]
    fn a_refusal_changes_neither_the_challenge_nor_the_count() {
        let mut challenge = Some(CHALLENGE.to_string());
        let mut on_file = keys(1);
        let client = client_json("webauthn.get", CHALLENGE, ORIGIN);
        let a = assertion_signed(9, &client, &auth(RP, 0x05, 8), &client);
        assert!(verify(&config(), &mut challenge, &mut on_file, &a).is_err());
        assert_eq!(challenge.as_deref(), Some(CHALLENGE));
        assert_eq!(on_file.keys[0].sign_count, 1);
    }

    #[test]
    fn a_short_or_broken_authenticator_data_is_refused() {
        let mut a = good();
        a.authenticator_data = b64url(&[0; 36]);
        assert_eq!(check(&a, 0), Err(Refusal::Encoding));
        a.authenticator_data = "@@@".into();
        assert_eq!(check(&a, 0), Err(Refusal::Encoding));
    }

    #[test]
    fn an_offer_takes_a_p256_key_and_says_its_code() {
        let der = spki(7);
        let client = client_json("webauthn.create", CHALLENGE, ORIGIN);
        let offered = offer(
            &config(),
            CHALLENGE,
            &b64url(ID),
            &b64url(&der),
            &b64url(&client),
            "iPhone\nde teste",
            1_700_000_100,
        )
        .unwrap();
        assert_eq!(offered.code, code(&der));
        assert_eq!(offered.key.id, b64url(ID));
        assert_eq!(offered.key.spki, STANDARD.encode(&der));
        assert_eq!(offered.key.sign_count, 0);
        assert_eq!(offered.key.added, 1_700_000_100);
        assert_eq!(offered.key.label, "iPhone de teste");
        // Only base64url with no padding, as the contract says: standard base64 is refused.
        let standard = offer(
            &config(),
            CHALLENGE,
            &b64url(ID),
            &STANDARD.encode(&der),
            &b64url(&client),
            "",
            0,
        );
        assert_eq!(standard.map(|_| ()), Err(Refusal::Encoding));
    }

    #[test]
    fn an_offer_is_refused_for_a_get_another_challenge_or_origin_or_a_key_that_is_not_p256() {
        let der = b64url(&spki(7));
        let id = b64url(ID);
        let try_with = |client: &[u8], spki: &str| {
            offer(&config(), CHALLENGE, &id, spki, &b64url(client), "", 0).map(|_| ())
        };
        assert_eq!(
            try_with(&client_json("webauthn.get", CHALLENGE, ORIGIN), &der),
            Err(Refusal::Type)
        );
        assert_eq!(
            try_with(&client_json("webauthn.create", "b3V0cm8", ORIGIN), &der),
            Err(Refusal::Challenge)
        );
        assert_eq!(
            try_with(
                &client_json("webauthn.create", CHALLENGE, "http://remoto.exemplo"),
                &der
            ),
            Err(Refusal::Origin)
        );
        // An Ed25519 SubjectPublicKeyInfo (RFC 8410's example key).
        let ed25519 = "MCowBQYDK2VwAyEAGb9ECWmEzf6FQbrBZ9w7lshQhqowtrbLDFw4rXAxZuE";
        assert_eq!(
            try_with(&client_json("webauthn.create", CHALLENGE, ORIGIN), ed25519),
            Err(Refusal::NotP256)
        );
    }

    #[test]
    fn the_code_is_six_digits_from_the_keys_hash() {
        // SHA-256("") starts e3 b0 c4 42: 0xe3b0c442 = 3820012610, modulo 1 000 000.
        assert_eq!(code(b""), "012610");
        let c = code(&spki(7));
        assert_eq!(c.len(), 6);
        assert!(c.chars().all(|d| d.is_ascii_digit()));
    }

    #[test]
    fn a_challenge_for_a_key_is_used_once_and_lives_120_s() {
        let mut open = Challenges::default();
        let a = open.issue(&[1; 32], 1000);
        assert_eq!(a, b64url(&[1; 32]));
        assert!(open.take(&a, 1050));
        assert!(!open.take(&a, 1051));
        let b = open.issue(&[2; 32], 1000);
        assert!(!open.take(&b, 1120));
        assert!(!open.take("nunca-dado", 1000));
        // The 17th pushes the first out.
        let first = open.issue(&[3; 32], 2000);
        for i in 0..CHALLENGES_MAX {
            open.issue(&[10 + u8::try_from(i).unwrap(); 32], 2000);
        }
        assert!(!open.take(&first, 2001));
    }

    #[test]
    fn the_phone_asks_at_most_3_times_a_minute() {
        let mut rate = Rate::default();
        assert!(rate.allow(100));
        assert!(rate.allow(110));
        assert!(rate.allow(120));
        assert!(!rate.allow(159));
        assert!(rate.allow(160));
    }

    #[test]
    fn the_configuration_needs_both_variables() {
        assert_eq!(Config::of(Some(RP), None), None);
        assert_eq!(Config::of(None, Some(ORIGIN)), None);
        assert_eq!(Config::of(Some(" "), Some(ORIGIN)), None);
        let c = config();
        assert_eq!(c.user(), Config::of(Some(RP), Some(ORIGIN)).unwrap().user());
        assert_eq!(decode(&c.user()).unwrap().len(), 16);
    }

    #[test]
    fn the_keys_file_reads_back_and_refuses_a_key_that_is_not_p256_or_an_id_twice() {
        let on_file = keys(2);
        assert_eq!(Keys::from_json(&on_file.to_json()), Ok(on_file.clone()));
        let mut twice = on_file.clone();
        twice.keys.push(on_file.keys[0].clone());
        assert!(Keys::from_json(&twice.to_json()).is_err());
        let mut bad = on_file.clone();
        bad.keys[0].spki = "MCowBQYDK2VwAyEAGb9ECWmEzf6FQbrBZ9w7lshQhqowtrbLDFw4rXAxZuE=".into();
        assert!(Keys::from_json(&bad.to_json()).is_err());
        assert!(Keys::from_json(r#"{"keys":[],"mais":1}"#).is_err());
        // The view never carries the key or its count.
        let view = serde_json::to_string(&on_file.views()).unwrap();
        assert!(
            !view.contains("spki") && !view.contains("sign_count"),
            "{view}"
        );
    }

    #[test]
    fn a_key_is_added_once_and_removed_by_its_id() {
        let mut on_file = keys(0);
        assert_eq!(on_file.add(keys(5).keys[0].clone()), Err(KNOWN_KEY.into()));
        assert_eq!(on_file.remove(&b64url(ID)), Ok(b64url(ID)));
        assert!(on_file.keys.is_empty());
        assert_eq!(on_file.remove(&b64url(ID)), Err(NO_SUCH_KEY.into()));
    }

    #[test]
    fn the_ask_challenge_is_base64url_and_changes_with_what_is_asked() {
        let a = ask_challenge(1, "horta", true, 1000, &[5; 32]);
        assert_eq!(decode(&a).unwrap().len(), 32);
        assert!(!a.contains('=') && !a.contains('+') && !a.contains('/'));
        assert_ne!(a, ask_challenge(1, "horta", false, 1000, &[5; 32]));
        assert_ne!(a, ask_challenge(1, "horta", true, 1000, &[6; 32]));
    }

    #[test]
    fn the_log_never_carries_the_challenge_and_cuts_the_id_at_8() {
        assert_eq!(
            log_asked(3, "horta", true),
            "argosd: confirmação 3 pedida power-on horta pelo celular"
        );
        assert_eq!(
            log_saved("abcdefghijklmnop"),
            "argosd: chave do celular cadastrada abcdefgh"
        );
        assert_eq!(
            log_refused(Refusal::Counter),
            "argosd: assinatura recusada (contador)"
        );
    }

    #[test]
    fn the_phone_hears_its_own_sentences() {
        assert_eq!(expired(120), "Ele não respondeu em 2 minutos. Nada mudou.");
        assert_eq!(REFUSED_PHONE, "O pedido foi recusado. Nada mudou.");
        assert_eq!(
            BAD_SIGNATURE,
            "A assinatura do celular não confere. Nada mudou."
        );
        assert_eq!(NOT_CONFIGURED, "O celular não está configurado no Argos.");
        assert_eq!(
            NOT_PHONES,
            "Esse pedido é da janela do Argos; o celular só responde aos pedidos dele."
        );
    }

    #[test]
    fn the_window_asks_to_register_this_phone() {
        let d = key_dialog("iPhone");
        assert_eq!(d.title, "Cadastrar este celular?");
        assert_eq!(d.verb, "Cadastrar");
        assert!(d.what.starts_with("O celular \"iPhone\""), "{}", d.what);
        assert!(key_dialog("").what.starts_with("Este celular"));
    }
}
