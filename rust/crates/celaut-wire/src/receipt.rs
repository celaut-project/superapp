//! Execution receipts: what a node signs about one execution that it runs. The client keeps
//! them as evidence against the node, never for it.
//!
//! There are two receipts, and each travels as a `Signed` ([`crate::signed`]):
//!
//! - `StartReceipt`, for each process of an instance: in the answer of `StartService`
//!   (`ServiceInstance.receipt`), and one more for each wake (`BalanceStatement.receipts`). It
//!   names the service, a salted digest of the environment variables that the service got and
//!   what the start charged.
//! - `TunnelCheckpoint`, on a `ServiceTunnel` stream, from time to time when the `TunnelRequest`
//!   asks for receipts. It gives the counters and the two hash chains of the stream: the messages
//!   into the instance and the messages out of it. The last one of a stream has `close` set. A
//!   stream that the caller cancels gets no last checkpoint, and that is not a fault.
//!
//! An optional protocol can define its own checkpoint (for example `celaut.observe`).
//!
//! # What the contract gives and what it does not
//!
//! The comments of `celaut.proto` give the name of an execution (the hash of the token followed by
//! the bytes of the signer, [`execution_name`]) and the fields of each receipt. They leave to the
//! `celaut-gateway` layer, which nodo has not written yet, how to calculate the canonical text of
//! the environment variables ([`canonical_envs`]) and the hash chains of a stream ([`Chain`]).
//! Until that layer exists this module uses the rules that nodo has today
//! (`nodo:src/identity/transport_stack.py`, `receipt.envs_digest` and `receipt.chain`), with the
//! algorithm of the `type` of each `Hash` that the node sends. The chains are calculated with
//! Blake2b-256 only: a checkpoint whose chain head has another type is not checked against the
//! messages of the stream (that is not a fault; the signature is still checked).

use std::collections::{BTreeMap, BTreeSet};

use celaut_proto::celaut::{
    Amount, BytesKeyValue, EventChain, Hash, Signed, StartReceipt, TunnelCheckpoint,
};

use crate::hash::{self, compute, id as hash_id, is_well_formed, Algorithm};
use crate::signed::{self, SignedError};

pub use crate::hash::blake2b_256_hex;

/// The full name of the type of a `StartReceipt`, as the context of the `Signed` gives it.
pub const START_TYPE: &str = "celaut.StartReceipt";
/// The full name of the type of a `TunnelCheckpoint`.
pub const CHECKPOINT_TYPE: &str = "celaut.TunnelCheckpoint";

/// The chain of the messages into the instance (from the caller to the service).
pub const DIRECTION_IN: &str = "in";
/// The chain of the messages out of the instance (from the service to the caller).
pub const DIRECTION_OUT: &str = "out";

/// The name that the node takes out of the environment variables before it starts the
/// service. It names the instance; it is not a variable of the service.
pub const RESERVED_ENV: &str = "__nodo_instance_name";

/// The length of `ServiceInstance.envs_salt`. A verifier refuses another length: nothing
/// separates the salt from the canonical text.
pub const ENVS_SALT_BYTES: usize = 16;

/// The lowercase hex of the UTF-8 of `text`; empty for an empty text.
fn hex_text(text: &str) -> String {
    hex::encode(text.as_bytes())
}

/// `normalize_public_key_hex`: the one spelling of a public key (64 lowercase hex
/// digits), or `None` if `text` is not a key.
pub fn normalize_key(text: &str) -> Option<String> {
    let key = text.trim().to_ascii_lowercase();
    (key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit())).then_some(key)
}

// ─── The parts of a receipt ───────────────────────────────────────────────

/// The name of an execution: the hash, with the algorithm of `type_bytes`, of the UTF-8 bytes of
/// `token` followed by the 32 raw bytes of the signer (`Signed.Body.signer`; nodo
/// `execution_receipt.execution_name`: `token.encode || bytes.fromhex(peer_id)`). `None` if
/// the algorithm is not known, or `peer_id` is not 64 lowercase hex digits.
pub fn execution_name(token: &str, peer_id: &str, type_bytes: &[u8]) -> Option<Hash> {
    let signer = hex::decode(normalize_key(peer_id)?).ok()?;
    let mut data = token.as_bytes().to_vec();
    data.extend_from_slice(&signer);
    compute(type_bytes, &data)
}

/// The prefix of the name of an execution that a caller knows by an `instance_ref`.
pub const EXECUTION_REF_PREFIX: &str = "celaut-execution-ref:";

/// The name of an execution in a tunnel to a descendant: the hash, with the algorithm of
/// `type_bytes`, of the UTF-8 bytes of `"celaut-execution-ref:"` and the lowercase hex of the
/// value of `instance_ref`, followed by the bytes of the signer. The caller has the `instance_ref`
/// and not the token of the descendant. The prefix keeps this name apart from
/// [`execution_name`].
pub fn execution_name_by_ref(
    instance_ref: &Hash,
    peer_id: &str,
    type_bytes: &[u8],
) -> Option<Hash> {
    let signer = hex::decode(normalize_key(peer_id)?).ok()?;
    let mut data =
        format!("{EXECUTION_REF_PREFIX}{}", hex::encode(&instance_ref.value)).into_bytes();
    data.extend_from_slice(&signer);
    compute(type_bytes, &data)
}

/// How the caller of a stream knows the execution: it decides the name that a receipt must carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Execution<'a> {
    /// The token of the instance ([`execution_name`]).
    Token(&'a str),
    /// The `instance_ref` of a descendant ([`execution_name_by_ref`]).
    InstanceRef(&'a Hash),
}

impl Execution<'_> {
    /// The name that a receipt of the node `peer_id` must carry, with the algorithm of
    /// `type_bytes`.
    pub fn name(&self, peer_id: &str, type_bytes: &[u8]) -> Option<Hash> {
        match self {
            Execution::Token(token) => execution_name(token, peer_id, type_bytes),
            Execution::InstanceRef(instance_ref) => {
                execution_name_by_ref(instance_ref, peer_id, type_bytes)
            }
        }
    }
}

/// Where an environment variable came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The caller sent it. Today every variable is this.
    Client,
    /// The node added it.
    Node,
}

impl Origin {
    fn text(self) -> &'static str {
        match self {
            Origin::Client => "client",
            Origin::Node => "node",
        }
    }
}

/// The environment variables that the service gets from these entries of
/// `Configuration.environment_variables`, as the node reads them (`keyvalue.to_dict`):
/// the last entry of a name wins, an entry with no value has the empty value, and the
/// reserved instance name is not a variable.
pub fn service_envs(entries: &[BytesKeyValue]) -> BTreeMap<String, Vec<u8>> {
    let mut envs: BTreeMap<String, Vec<u8>> = entries
        .iter()
        .map(|e| (e.key.clone(), e.value.clone().unwrap_or_default()))
        .collect();
    envs.remove(RESERVED_ENV);
    envs
}

/// The canonical text of an environment-variable map: one entry per variable,
/// `origin "~" hex(UTF-8(name)) "~" hex(value)`, sorted by the UTF-8 of the name,
/// joined by `/`. `value` is the raw bytes, never a decoded text. Every variable has
/// the origin [`Origin::Client`] unless `origins` gives another one.
pub fn canonical_envs(
    envs: &BTreeMap<String, Vec<u8>>,
    origins: &BTreeMap<String, Origin>,
) -> String {
    // A BTreeMap of String is in the order of the UTF-8 bytes.
    envs.iter()
        .map(|(name, value)| {
            let origin = origins.get(name).copied().unwrap_or(Origin::Client);
            format!(
                "{}~{}~{}",
                origin.text(),
                hex_text(name),
                hex::encode(value)
            )
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The hash, with the algorithm of `type_bytes`, of `salt` followed by the UTF-8 of
/// [`canonical_envs`] (`StartReceipt.envs_digest`).
///
/// The salt is always [`ENVS_SALT_BYTES`] long, and a verifier must refuse another
/// length ([`envs_match`]): nothing separates the salt from the text, so a longer salt
/// could hold the first entries of the map and open the digest with fewer.
pub fn envs_digest(
    envs: &BTreeMap<String, Vec<u8>>,
    salt: &[u8],
    origins: &BTreeMap<String, Origin>,
    type_bytes: &[u8],
) -> Option<Hash> {
    let mut data = salt.to_vec();
    data.extend_from_slice(canonical_envs(envs, origins).as_bytes());
    compute(type_bytes, &data)
}

/// Whether `envs` is the map that the start receipt `r` names. `salt` is the
/// `ServiceInstance.envs_salt` of the start (a wake has the same salt as the first start). A
/// salt of another length than [`ENVS_SALT_BYTES`] never matches. This only compares the
/// digest: check the signature with [`check_start`].
pub fn envs_match(
    r: &StartReceipt,
    envs: &BTreeMap<String, Vec<u8>>,
    origins: &BTreeMap<String, Origin>,
    salt: &[u8],
) -> bool {
    let Some(named) = r.envs_digest.as_ref() else {
        return false;
    };
    salt.len() == ENVS_SALT_BYTES
        && envs_digest(envs, salt, origins, &named.r#type).as_ref() == Some(named)
}

/// The head of a chain with no event: `digest_len` zero bytes.
pub fn chain_genesis(digest_len: usize) -> Vec<u8> {
    vec![0; digest_len]
}

/// The head of a chain after one more event, with Blake2b-256:
/// `H(hex(prev) "|" seq "|" direction "|" length "|" hex(H(payload)))`. `seq` counts the events of
/// that chain from 1.
pub fn chain_link(
    prev: &[u8],
    seq: u64,
    direction: &str,
    length: u64,
    payload_digest: &[u8],
) -> Vec<u8> {
    Algorithm::Blake2b256.digest(
        format!(
            "{}|{seq}|{direction}|{length}|{}",
            hex::encode(prev),
            hex::encode(payload_digest)
        )
        .as_bytes(),
    )
}

/// One hash chain of a stream, with Blake2b-256: the count of events, their bytes and the head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub events: u64,
    pub bytes: u64,
    /// The value of the head (32 bytes).
    pub head: Vec<u8>,
}

impl Default for Chain {
    fn default() -> Self {
        Chain {
            events: 0,
            bytes: 0,
            head: chain_genesis(32),
        }
    }
}

impl Chain {
    /// Add one message of `direction`.
    pub fn push(&mut self, direction: &str, payload: &[u8]) {
        let length = payload.len() as u64;
        self.events += 1;
        self.bytes += length;
        self.head = chain_link(
            &self.head,
            self.events,
            direction,
            length,
            &Algorithm::Blake2b256.digest(payload),
        );
    }

    /// The head as a `Hash` with the type Blake2b-256.
    pub fn head_hash(&self) -> Hash {
        Hash {
            r#type: Algorithm::Blake2b256.type_bytes(),
            value: self.head.clone(),
        }
    }

    /// The chain as the `EventChain` that a node signs.
    pub fn to_proto(&self) -> EventChain {
        EventChain {
            events: self.events,
            bytes: self.bytes,
            head: Some(self.head_hash()),
        }
    }
}

/// `replay_chain`: the chain of `direction` over these payloads, in their order.
pub fn replay_chain<'a>(payloads: impl IntoIterator<Item = &'a [u8]>, direction: &str) -> Chain {
    let mut chain = Chain::default();
    for payload in payloads {
        chain.push(direction, payload);
    }
    chain
}

// ─── Verification ─────────────────────────────────────────────────────────

/// A receipt whose signature verified and whose fields are in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked<M> {
    /// The receipt.
    pub message: M,
    /// The `peer_id` of the node that signed it.
    pub signer: String,
}

fn amount_ok(a: &Option<Amount>) -> bool {
    a.as_ref().is_some_and(|a| {
        !a.n.is_empty()
            && a.n.bytes().all(|b| b.is_ascii_digit())
            && (a.n == "0" || !a.n.starts_with('0'))
    })
}

fn signed_problem(e: &SignedError) -> String {
    e.to_string()
}

/// The common checks of the name of an execution: a hash, signed by the node that the caller
/// expects, and equal to the name that the caller knows.
fn check_name(
    name: &Option<Hash>,
    signer: &str,
    execution: Option<Execution<'_>>,
    found: &mut Vec<String>,
) {
    let Some(name) = name.as_ref().filter(|h| is_well_formed(h)) else {
        found.push("execution_name is not a hash".into());
        return;
    };
    if let Some(execution) = execution {
        match execution.name(signer, &name.r#type) {
            None => found.push(
                "the hash type of execution_name is not one that this code calculates".into(),
            ),
            Some(expected) if &expected != name => found.push(match execution {
                Execution::Token(_) => {
                    "execution_name is not the name of this token on this node".into()
                }
                Execution::InstanceRef(_) => {
                    "execution_name is not the name of this descendant on this node".into()
                }
            }),
            Some(_) => {}
        }
    }
}

fn open_as<M: prost::Message + Default>(
    signed: &Signed,
    type_name: &str,
    peer_id: Option<&str>,
) -> Result<signed::Verified<M>, Vec<String>> {
    signed::verify::<M>(signed, type_name, peer_id).map_err(|e| vec![signed_problem(&e)])
}

/// Check a `Signed` `StartReceipt`: the signature (of `peer_id`, if given), the context, the
/// name of the execution (against `execution`, if given), and that the fields that a start needs
/// are there: `service_id`, `envs_digest`, `execution_name` (all hashes) and `initial_mu`. Gives
/// the problems if there is one.
pub fn check_start(
    signed: &Signed,
    peer_id: Option<&str>,
    execution: Option<Execution<'_>>,
) -> Result<Checked<StartReceipt>, Vec<String>> {
    let read = open_as::<StartReceipt>(signed, START_TYPE, peer_id)?;
    let r = &read.message;
    let mut found = Vec::new();
    check_name(&r.execution_name, &read.signer, execution, &mut found);
    for (field, h) in [
        ("service_id", &r.service_id),
        ("envs_digest", &r.envs_digest),
    ] {
        if !h.as_ref().is_some_and(is_well_formed) {
            found.push(format!("{field} is not a hash"));
        }
    }
    if !amount_ok(&r.initial_mu) {
        found.push("initial_mu is not a decimal integer".into());
    }
    if found.is_empty() {
        Ok(Checked {
            message: read.message,
            signer: read.signer,
        })
    } else {
        Err(found)
    }
}

/// Check a `Signed` `TunnelCheckpoint`: the signature, the context, the name of the execution,
/// and the shape of the checkpoint: a `session`, `seq` of 1 or more, `slot` that is a port, two
/// chains with a head that is a hash, and `mu_charged`.
pub fn check_checkpoint(
    signed: &Signed,
    peer_id: Option<&str>,
    execution: Option<Execution<'_>>,
) -> Result<Checked<TunnelCheckpoint>, Vec<String>> {
    let read = open_as::<TunnelCheckpoint>(signed, CHECKPOINT_TYPE, peer_id)?;
    let c = &read.message;
    let mut found = Vec::new();
    check_name(&c.execution_name, &read.signer, execution, &mut found);
    if c.session.is_empty() {
        found.push("a checkpoint needs a session".into());
    }
    if c.seq < 1 {
        found.push("a checkpoint needs seq >= 1".into());
    }
    if c.port > u32::from(u16::MAX) {
        found.push("slot is not a port".into());
    }
    for (field, chain) in [
        ("into_instance", &c.into_instance),
        ("from_instance", &c.from_instance),
    ] {
        match chain {
            Some(chain) if chain.head.as_ref().is_some_and(is_well_formed) => {}
            _ => found.push(format!("{field} has no head that is a hash")),
        }
    }
    if !amount_ok(&c.mu_charged) {
        found.push("mu_charged is not a decimal integer".into());
    }
    if found.is_empty() {
        Ok(Checked {
            message: read.message,
            signer: read.signer,
        })
    } else {
        Err(found)
    }
}

// ─── A set of receipts ────────────────────────────────────────────────────

/// One stream in a [`SequenceReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamSummary {
    pub slot: u32,
    pub last_seq: u64,
    pub closed: bool,
    pub in_events: u64,
    pub in_bytes: u64,
    pub out_events: u64,
    pub out_bytes: u64,
    pub mu_charged: String,
}

/// What [`check_sequence`] finds in a set of receipts of one execution.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SequenceReport {
    /// The problems of each receipt, in the order of the set.
    pub receipts: Vec<Vec<String>>,
    /// Two valid checkpoints for the same `seq` of one stream with different content: the node
    /// signed two stories.
    pub contradictions: Vec<String>,
    /// What a valid set cannot have.
    pub errors: Vec<String>,
    /// Missing `seq` ranges, `(session hex, from, to)`. Not an error.
    pub gaps: Vec<(String, u64, u64)>,
    /// Per stream (by the hex of its session): its last seq, and whether a last checkpoint came.
    pub streams: BTreeMap<String, StreamSummary>,
    pub valid: bool,
}

fn mu(a: &Option<Amount>) -> u128 {
    a.as_ref().and_then(|a| a.n.parse().ok()).unwrap_or(0)
}

fn chain_of(c: &Option<EventChain>) -> (u64, u64, String) {
    c.as_ref().map_or((0, 0, String::new()), |c| {
        (
            c.events,
            c.bytes,
            c.head.as_ref().map(hash_id).unwrap_or_default(),
        )
    })
}

/// `check_sequence`: check a set of `Signed` `TunnelCheckpoint` of one execution, as a client
/// keeps them. A receipt of another type is a problem of that receipt. A `StartReceipt` is not
/// part of a stream: check it with [`check_start`].
pub fn check_sequence(
    receipts: &[Signed],
    peer_id: Option<&str>,
    execution: Option<Execution<'_>>,
) -> SequenceReport {
    let mut report = SequenceReport::default();
    let mut valid: Vec<Checked<TunnelCheckpoint>> = Vec::new();
    for signed in receipts {
        match check_checkpoint(signed, peer_id, execution) {
            Ok(checked) => {
                valid.push(checked);
                report.receipts.push(vec![]);
            }
            Err(found) => report.receipts.push(found),
        }
    }
    if valid
        .iter()
        .map(|r| &r.signer)
        .collect::<BTreeSet<_>>()
        .len()
        > 1
    {
        report
            .errors
            .push("the receipts are signed by more than one node".into());
    }
    if valid
        .iter()
        .map(|r| r.message.execution_name.as_ref().map(hash_id))
        .collect::<BTreeSet<_>>()
        .len()
        > 1
    {
        report
            .errors
            .push("the receipts name more than one execution".into());
    }

    let mut seen: BTreeMap<(Vec<u8>, u64), &TunnelCheckpoint> = BTreeMap::new();
    for r in &valid {
        let c = &r.message;
        match seen.get(&(c.session.clone(), c.seq)) {
            Some(first) if *first != c => report.contradictions.push(format!(
                "two checkpoints for session {} seq {} with different content",
                hex::encode(&c.session),
                c.seq
            )),
            Some(_) => {}
            None => {
                seen.insert((c.session.clone(), c.seq), c);
            }
        }
    }

    let mut sessions: BTreeMap<Vec<u8>, Vec<&TunnelCheckpoint>> = BTreeMap::new();
    for r in &valid {
        sessions
            .entry(r.message.session.clone())
            .or_default()
            .push(&r.message);
    }
    for (session, mut items) in sessions {
        let name = hex::encode(&session);
        items.sort_by_key(|c| c.seq);
        let Some(last) = items.last().copied() else {
            continue;
        };
        let close = items.iter().find(|c| c.close);
        if close.is_some_and(|c| c.seq != last.seq) {
            report
                .errors
                .push(format!("stream {name}: a checkpoint after its close"));
        }
        if items.iter().map(|c| c.port).collect::<BTreeSet<_>>().len() > 1 {
            report
                .errors
                .push(format!("stream {name}: the slot changes"));
        }
        let mut expected = 1u64;
        let mut previous: Option<&TunnelCheckpoint> = None;
        for c in &items {
            if c.seq > expected {
                report.gaps.push((name.clone(), expected, c.seq - 1));
            }
            expected = c.seq + 1;
            if let Some(p) = previous {
                if p.seq != c.seq {
                    let (ie, ib, ih) = chain_of(&c.into_instance);
                    let (oe, ob, oh) = chain_of(&c.from_instance);
                    let (pie, pib, pih) = chain_of(&p.into_instance);
                    let (poe, pob, poh) = chain_of(&p.from_instance);
                    if ie < pie || ib < pib || oe < poe || ob < pob {
                        report.errors.push(format!(
                            "stream {name}: a counter goes down at seq {}",
                            c.seq
                        ));
                    }
                    if mu(&c.mu_charged) < mu(&p.mu_charged) {
                        report.errors.push(format!(
                            "stream {name}: the charge goes down at seq {}",
                            c.seq
                        ));
                    }
                    if (ie == pie && ih != pih) || (oe == poe && oh != poh) {
                        report.errors.push(format!(
                            "stream {name}: a head changes with no new event at seq {}",
                            c.seq
                        ));
                    }
                }
            }
            previous = Some(c);
        }
        let (ie, ib, _) = chain_of(&last.into_instance);
        let (oe, ob, _) = chain_of(&last.from_instance);
        report.streams.insert(
            name,
            StreamSummary {
                slot: last.port,
                last_seq: last.seq,
                closed: close.is_some(),
                in_events: ie,
                in_bytes: ib,
                out_events: oe,
                out_bytes: ob,
                mu_charged: last
                    .mu_charged
                    .as_ref()
                    .map(|a| a.n.clone())
                    .unwrap_or_default(),
            },
        );
    }
    report.valid = !receipts.is_empty()
        && report.receipts.iter().all(Vec::is_empty)
        && report.errors.is_empty()
        && report.contradictions.is_empty();
    report
}

/// Sign a `StartReceipt` with the Ed25519 key of `seed`. For tests and tools: the app never signs
/// a receipt.
pub fn sign_start(r: &StartReceipt, seed: &[u8; 32]) -> Result<(Signed, String), String> {
    signed::sign_with_seed(r, START_TYPE, vec![], seed)
}

/// Sign a `TunnelCheckpoint` with the Ed25519 key of `seed`. For tests and tools.
pub fn sign_checkpoint(c: &TunnelCheckpoint, seed: &[u8; 32]) -> Result<(Signed, String), String> {
    signed::sign_with_seed(c, CHECKPOINT_TYPE, vec![], seed)
}

/// nodo src/identity/execution_receipt.py:receipt_digest, after authenticating the
/// exact body. Complete and writer-omitted bibliographies both verify; a stripped body
/// returns a typed SignedError and is never reported as a verified digest.
pub fn receipt_digest(receipt: &Signed) -> Result<String, SignedError> {
    let opened = signed::open(receipt)?;
    let context = opened.body.context.as_ref();
    if ![START_TYPE, CHECKPOINT_TYPE, crate::observe::CHECKPOINT_TYPE].iter()
        .any(|name| context.is_some_and(|c| signed::context_is(c, name))) {
        return Err(SignedError::WrongContext { expected: "an execution receipt".into() });
    }
    Ok(hash::blake2b_256_hex(&receipt.body))
}

/// Compatibility id for callers that need a celaut.Hash id. Nodo uses only Blake2b-256
/// for receipt causes; callers needing a typed refusal use receipt_digest.
pub fn receipt_id(receipt: &Signed, type_bytes: &[u8]) -> Option<String> {
    if type_bytes != hash::Algorithm::Blake2b256.type_bytes() { return None; }
    let digest = receipt_digest(receipt).ok()?;
    Some(format!("{}:{digest}", hex::encode(type_bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use celaut_proto::celaut::Amount;

    const SEED: [u8; 32] = [5; 32];

    fn b2() -> Vec<u8> {
        Algorithm::Blake2b256.type_bytes()
    }

    fn peer() -> String {
        sign_start(&StartReceipt::default(), &SEED).unwrap().1
    }

    fn start(token: &str) -> StartReceipt {
        StartReceipt {
            ts: 10,
            execution_name: execution_name(token, &peer(), &b2()),
            service_id: Some(hash::blake2b_256(b"service")),
            envs_digest: envs_digest(&BTreeMap::new(), &[0; 16], &BTreeMap::new(), &b2()),
            initial_mu: Some(Amount { n: "7".into() }),
            ..Default::default()
        }
    }

    fn checkpoint(
        token: &str,
        seq: u64,
        close: bool,
        sent: &Chain,
        got: &Chain,
    ) -> TunnelCheckpoint {
        TunnelCheckpoint {
            ts: 10 + seq,
            execution_name: execution_name(token, &peer(), &b2()),
            session: vec![9; 8],
            port: 8080,
            seq,
            close,
            into_instance: Some(sent.to_proto()),
            from_instance: Some(got.to_proto()),
            mu_charged: Some(Amount {
                n: (seq * 3).to_string(),
            }),
        }
    }

    #[test]
    fn the_name_of_an_execution_is_the_hash_of_the_token_and_the_signer() {
        let name = execution_name("tok", &peer(), &b2()).unwrap();
        let mut data = b"tok".to_vec();
        data.extend_from_slice(&hex::decode(peer()).unwrap());
        assert_eq!(name.value, Algorithm::Blake2b256.digest(&data));
        assert_ne!(
            Some(name),
            execution_name_by_ref(&hash::blake2b_256(b"x"), &peer(), &b2())
        );
        assert_eq!(execution_name("tok", &peer(), &[1, 2]), None);
    }

    #[test]
    fn a_start_receipt_checks() {
        let (signed, signer) = sign_start(&start("tok"), &SEED).unwrap();
        let ok = check_start(&signed, Some(&signer), Some(Execution::Token("tok"))).unwrap();
        assert_eq!(ok.message, start("tok"));
        let wrong =
            check_start(&signed, Some(&signer), Some(Execution::Token("other"))).unwrap_err();
        assert!(wrong[0].contains("not the name of this token"), "{wrong:?}");
        let other = "2".repeat(64);
        assert!(check_start(&signed, Some(&other), None).is_err());
    }

    #[test]
    fn a_start_receipt_needs_its_fields() {
        let mut r = start("tok");
        r.service_id = None;
        r.initial_mu = Some(Amount { n: "007".into() });
        let (signed, _) = sign_start(&r, &SEED).unwrap();
        let found = check_start(&signed, None, None).unwrap_err();
        assert!(found.iter().any(|p| p.contains("service_id")));
        assert!(found.iter().any(|p| p.contains("initial_mu")));
    }

    #[test]
    fn the_envs_digest_opens_with_the_same_envs_and_salt_only() {
        let envs = service_envs(&[
            BytesKeyValue {
                key: "A".into(),
                value: Some(b"1".to_vec()),
            },
            BytesKeyValue {
                key: RESERVED_ENV.into(),
                value: Some(b"x".to_vec()),
            },
        ]);
        assert_eq!(envs.len(), 1);
        let salt = [3u8; ENVS_SALT_BYTES];
        let mut r = start("tok");
        r.envs_digest = envs_digest(&envs, &salt, &BTreeMap::new(), &b2());
        assert!(envs_match(&r, &envs, &BTreeMap::new(), &salt));
        assert!(!envs_match(
            &r,
            &envs,
            &BTreeMap::new(),
            &[4u8; ENVS_SALT_BYTES]
        ));
        assert!(!envs_match(&r, &envs, &BTreeMap::new(), &salt[..8]));
        let mut other = envs.clone();
        other.insert("B".into(), vec![]);
        assert!(!envs_match(&r, &other, &BTreeMap::new(), &salt));
    }

    #[test]
    fn a_chain_replays() {
        let a = replay_chain([b"x".as_slice(), b"yz".as_slice()], DIRECTION_IN);
        let mut b = Chain::default();
        b.push(DIRECTION_IN, b"x");
        b.push(DIRECTION_IN, b"yz");
        assert_eq!(a, b);
        assert_eq!((a.events, a.bytes), (2, 3));
        assert_ne!(
            a,
            replay_chain([b"x".as_slice(), b"yz".as_slice()], DIRECTION_OUT)
        );
    }

    #[test]
    fn a_checkpoint_checks_and_a_set_is_valid() {
        let mut sent = Chain::default();
        let mut got = Chain::default();
        let c1 = checkpoint("tok", 1, false, &sent, &got);
        sent.push(DIRECTION_IN, b"hello");
        got.push(DIRECTION_OUT, b"world");
        let c2 = checkpoint("tok", 2, true, &sent, &got);
        let set: Vec<Signed> = [&c1, &c2]
            .iter()
            .map(|c| sign_checkpoint(c, &SEED).unwrap().0)
            .collect();
        let report = check_sequence(&set, Some(&peer()), Some(Execution::Token("tok")));
        assert!(report.valid, "{report:?}");
        let stream = report.streams.values().next().unwrap();
        assert!(stream.closed);
        assert_eq!(
            (stream.last_seq, stream.in_events, stream.out_bytes),
            (2, 1, 5)
        );
    }

    #[test]
    fn a_set_with_a_head_that_changes_with_no_event_is_not_valid() {
        let mut sent = Chain::default();
        let got = Chain::default();
        let c1 = checkpoint("tok", 1, false, &sent, &got);
        sent.head = vec![1; 32];
        let c2 = checkpoint("tok", 2, false, &sent, &got);
        let set: Vec<Signed> = [&c1, &c2]
            .iter()
            .map(|c| sign_checkpoint(c, &SEED).unwrap().0)
            .collect();
        let report = check_sequence(&set, None, None);
        assert!(!report.valid);
        assert!(report.errors.iter().any(|e| e.contains("a head changes")));
    }

    #[test]
    fn two_checkpoints_for_one_seq_with_different_content_contradict() {
        let sent = Chain::default();
        let got = Chain::default();
        let c1 = checkpoint("tok", 1, false, &sent, &got);
        let mut c1b = c1.clone();
        c1b.mu_charged = Some(Amount { n: "99".into() });
        let set: Vec<Signed> = [&c1, &c1b]
            .iter()
            .map(|c| sign_checkpoint(c, &SEED).unwrap().0)
            .collect();
        let report = check_sequence(&set, None, None);
        assert_eq!(report.contradictions.len(), 1);
    }

    #[test]
    fn a_start_receipt_is_not_a_checkpoint() {
        let (signed, _) = sign_start(&start("tok"), &SEED).unwrap();
        let report = check_sequence(&[signed], None, None);
        assert!(!report.valid);
        assert!(report.receipts[0][0].contains("celaut.TunnelCheckpoint"));
    }

    #[test]
    fn a_receipt_has_an_id_that_a_movement_can_name() {
        let (signed, _) = sign_start(&start("tok"), &SEED).unwrap();
        let id = receipt_id(&signed, &b2()).unwrap();
        assert_eq!(hash::parse_id(&id).unwrap().r#type, b2());
        assert_eq!(receipt_id(&signed, &[1]), None);
    }
}
