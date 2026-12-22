//! The balance statements of `GetBalanceStatement`, with `instance_ref`.
//!
//! The rules are in `docs/celaut/descendants.md` and in the comments of `BalanceStatement` and
//! `BalanceMovement` in `celaut.proto`. This module builds the request, and checks the answer:
//! the `Signed` (the signature of the node of the connection and the context), the
//! `instance_ref`, the hash chain and the head.
//!
//! # Hashes
//!
//! Every hash of an account is a `celaut.Hash`: its `type` says the algorithm. All the hashes of
//! one account have the type of `BalanceStatement.account_ref`, which the node chooses. This
//! module writes a hash in the typed layer as its id, `<type hex>:<value hex>`
//! ([`crate::hash::id`]); an empty text is no hash. The functions that make a hash for a token
//! ([`instance_ref`], [`account_ref`]) use Blake2b-256 and have a `_like` form that takes the type
//! of another hash.
//!
//! # Cost
//!
//! A read costs MU and writes a `statement_query` movement on the node. This module never
//! reads by itself. The caller passes a `max_mu` budget to
//! [`crate::gateway::get_balance_statement`], and the call sends nothing when
//! [`StatementRequest::max_mu_needed`] is more than `max_mu`. The caller must get the
//! confirmation of the user for each read, and show the maximum MU to the user.
//!
//! # What this module refuses
//!
//! - An answer that is not a `Signed` `BalanceStatement` signed by the node of the connection.
//! - An answer whose `instance_ref` is not the one of the request. A node that does not know the
//!   field gives an empty one: that is [`StatementError::NoDescendants`].
//! - An answer whose `from_seq` or `to_seq` is not the one of the request.
//! - A chain that is broken, a head that does not match, or a head that does not agree
//!   with a head that the caller kept.

use std::collections::BTreeMap;

use celaut_proto::celaut::{
    Amount, BalanceMovement, BalanceStatement, BalanceStatementRequest, Descriptor, Hash, Peer,
    Policy, Signed,
};

use crate::formal::{self, Bibliography};
use crate::hash::{blake2b_256, compute, id as hash_id, is_well_formed, parse_id, Algorithm};
use crate::integer_text::integer_of;
use crate::signed::{self, SignedError};
use crate::WireError;
use prost::Message;

/// The full name of the type of the content, as the context of the `Signed` gives it.
pub const TYPE_NAME: &str = "celaut.BalanceStatement";

/// The prefix of the hash of a movement.
pub const MOVEMENT_PREFIX: &str = "celaut-balance-movement:";
/// The prefix of the genesis hash of an account.
pub const GENESIS_PREFIX: &str = "celaut-balance-genesis:";
/// The prefix of the `account_ref` of a client id or an instance token.
pub const ACCOUNT_PREFIX: &str = "celaut-ledger-account:";
/// The prefix of the `instance_ref` of an instance token.
pub const INSTANCE_PREFIX: &str = "celaut-ledger-instance:";

pub use crate::descriptors::{RATE_STATEMENT_QUERY, RATE_STATEMENT_ROW};

/// The most movements that a node gives in one answer (`ledger.MAX_STATEMENT_ROWS`, the
/// default of nodo). An operator can set a lower limit, so this is the most that a read
/// can cost.
pub const MAX_STATEMENT_ROWS: u64 = 1000;

/// How far the clock of a node can be from the clock of the app, in seconds
/// (`statement_check.CLOCK_SKEW_SECONDS`). A statement dated further away is refused, so a
/// node cannot give an old signed statement as a new one.
pub const CLOCK_SKEW_SECONDS: u64 = 120;

/// The kind of the movement that moves nothing and links a child.
pub const KIND_CHILD_BOUND: &str = "child_bound";
/// The kind of the last movement of an account.
pub const KIND_STOP: &str = "stop";

fn is_lower_hex(text: &str) -> bool {
    !text.is_empty()
        && text.len().is_multiple_of(2)
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The id of an optional hash; empty if there is none.
fn opt_id(hash: &Option<Hash>) -> String {
    hash.as_ref().map(hash_id).unwrap_or_default()
}

// ─── The hashes ───────────────────────────────────────────────────────────

/// The `instance_ref` of an instance token, as the hash of `"celaut-ledger-instance:" token` with
/// the algorithm of `type_bytes`. `None` if this crate does not know that algorithm.
pub fn instance_ref_with(token: &str, type_bytes: &[u8]) -> Option<Hash> {
    compute(type_bytes, format!("{INSTANCE_PREFIX}{token}").as_bytes())
}

/// The `instance_ref` of an instance token, with Blake2b-256, as an id. A descendant that the
/// caller finds in a `child_bound` movement comes with its own `instance_ref`: use that.
pub fn instance_ref(token: &str) -> String {
    hash_id(&blake2b_256(format!("{INSTANCE_PREFIX}{token}").as_bytes()))
}

/// The `account_ref` of a client id or an instance token, with the algorithm of `type_bytes`.
pub fn account_ref_with(account: &str, type_bytes: &[u8]) -> Option<Hash> {
    compute(type_bytes, format!("{ACCOUNT_PREFIX}{account}").as_bytes())
}

/// The `account_ref` of a client id or an instance token, with Blake2b-256, as an id.
pub fn account_ref(account: &str) -> String {
    hash_id(&blake2b_256(format!("{ACCOUNT_PREFIX}{account}").as_bytes()))
}

/// nodo src/database/ledger.py:genesis_hash_of_ref always uses Blake2b-256.
pub fn genesis_hash(account_ref: &Hash) -> Option<Hash> {
    Some(blake2b_256(format!("{GENESIS_PREFIX}{}", hex::encode(&account_ref.value)).as_bytes()))
}

/// nodo src/manager/statement_check.py compares ledger.hex_of, not the type labels.
fn same_hash_value(a: &str, b: &str) -> bool {
    match (crate::hash::parse_id(a), crate::hash::parse_id(b)) {
        (Some(a), Some(b)) => a.value == b.value,
        _ => false,
    }
}

fn amount_text(amount: &Option<Amount>) -> &str {
    amount.as_ref().map_or("", |a| a.n.as_str())
}

/// The hash of a movement (nodo `src/database/ledger.py`: `message_hash`): blake2b-256 of
/// `"celaut-balance-movement:"` and the canonical encoding of the movement, with its
/// `prev_hash`. The type of the hash is blake2b-256 (`ledger.hash_type`). `None` if the
/// movement has no `prev_hash`, or if its kind cannot be read in `bibliography`.
///
/// The references of the descriptor of the kind index the bibliography of the artifact that holds the
/// movement, and the writer chooses its order. So nodo does not hash the descriptor as it stands: it
/// hashes the local hash of its structure ([`Bibliography::local_hash`]) as the text of the only part
/// of the descriptor, with no tags and no prose. The hash of a movement is then the same in every
/// bibliography. `bibliography` is the one of the artifact that holds the movement.
///
/// nodo hashes the encoding of the movement that it parsed, with the fields that it does not
/// know; prost drops them. So [`verify`] refuses a movement with such a field
/// ([`exact_movements`]).
pub fn movement_hash(m: &BalanceMovement, bibliography: &Bibliography<'_>) -> Option<Hash> {
    m.prev_hash.as_ref()?;
    let kind = m.kind.clone().unwrap_or_default();
    let digest = bibliography.local_hash(&kind.descriptor.unwrap_or_default().formal).ok()?;
    let mut canonical = m.clone();
    canonical.kind = Some(Policy {
        descriptor: Some(Descriptor {
            formal: vec![formal::text(digest.as_bytes())],
            ..Default::default()
        }),
        value: kind.value,
    });
    let mut data = MOVEMENT_PREFIX.as_bytes().to_vec();
    data.extend(canonical.encode_to_vec());
    Some(blake2b_256(&data))
}

/// The movements of a `BalanceStatement` (field 8) as the bytes that came, one per movement.
#[derive(Clone, PartialEq, Message)]
struct RawMovements {
    #[prost(bytes = "vec", repeated, tag = "8")]
    movements: Vec<Vec<u8>>,
}

/// Refuse a statement in `signed` with a movement whose bytes are not exactly the encoding of
/// the movement read from them (as service-library `statement::exact_movements` and
/// `signing::decode_exact`): nodo would hash the fields that prost drops (`ledger.message_hash`).
fn exact_movements(signed: &Signed) -> Result<(), StatementError> {
    let content = celaut_proto::celaut::signed::Body::decode(signed.body.as_slice())
        .map(|body| body.content)
        .or_else(|_| invalid("the answer is not a Signed BalanceStatement"))?;
    let raw = RawMovements::decode(content.as_slice())
        .or_else(|_| invalid("the answer is not a Signed BalanceStatement"))?;
    for (i, bytes) in raw.movements.iter().enumerate() {
        let exact = BalanceMovement::decode(bytes.as_slice())
            .is_ok_and(|m| m.encoded_len() == bytes.len() && m.encode_to_vec() == *bytes);
        if !exact {
            return invalid(format!(
                "movement {i}: its bytes are not the canonical encoding of a BalanceMovement"
            ));
        }
    }
    Ok(())
}

/// Read the statement in `signed`, and check that `peer_id` signed it. This is the whole check
/// of the signature of a statement: [`verify`] does it first.
pub fn read_signed(signed: &Signed, peer_id: &str) -> Result<BalanceStatement, SignedError> {
    Ok(read_signed_with_bibliography(signed, peer_id)?.message)
}

/// [`read_signed`], with the bibliography of the body: the movements read their kinds in it.
pub fn read_signed_with_bibliography(
    signed: &Signed,
    peer_id: &str,
) -> Result<signed::Verified<BalanceStatement>, SignedError> {
    signed::verify::<BalanceStatement>(signed, TYPE_NAME, Some(peer_id))
}

/// Sign `s` with the Ed25519 key of this `seed`, as a node does, and give the `Signed` and the
/// peer id of the key. The app never signs a statement: this is for tests and tools.
pub fn sign_with_seed(s: &BalanceStatement, seed: &[u8; 32]) -> Result<(Signed, String), String> {
    signed::sign_with_seed(s, TYPE_NAME, vec![], seed)
}

// ─── The request and its cost ─────────────────────────────────────────────

/// The rates of a node for a statement, in MU (the rates `statement-query` and `statement-row` of
/// its `Peer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rates {
    /// The fixed part of the price of a read.
    pub query_mu: u128,
    /// The part for each movement that the answer holds.
    pub row_mu: u128,
}

/// The general rate (the one with no scope) of the `Peer` whose rate is the descriptor with the authoring
/// text `rate` (for example [`RATE_STATEMENT_QUERY`]), in MU. A rate is a `Descriptor`: nodes compare it by
/// the structure of its formal, never by its tags. The ids of all the files of the contract are Blake2b-256,
/// so the authoring text of a formal is the same for the same structure ([`Bibliography::authoring`]).
/// `bibliography` is the one of the `Signed` that held the `Peer`. A formal that is flat (one text part, see
/// [`crate::flat`]) needs none. `None` if the `Peer` does not announce the rate, or not as an integer (rule
/// 5.2: no leading zero), or the bibliography is not valid: then the app does not know the cost.
pub fn peer_rate(peer: &Peer, bibliography: &[Descriptor], rate: &str) -> Option<u128> {
    let bibliography = Bibliography::new(bibliography).ok()?;
    let entry = peer.rates.iter().find(|e| {
        e.scope.is_empty()
            && e.descriptor
                .as_ref()
                .is_some_and(|d| bibliography.is_authoring(&d.formal, rate.as_bytes()))
    })?;
    integer_of(&entry.value.as_ref()?.n)
}

impl Rates {
    /// The rates that the `Peer` announces in `rates`, read through `bibliography` (the one of the
    /// `Signed` that held the `Peer`). `None` if it announces one of them not at all, or not as a
    /// decimal integer: then the app does not know the cost and must not read.
    pub fn from_peer(peer: &Peer, bibliography: &[Descriptor]) -> Option<Rates> {
        Some(Rates {
            query_mu: peer_rate(peer, bibliography, RATE_STATEMENT_QUERY)?,
            row_mu: peer_rate(peer, bibliography, RATE_STATEMENT_ROW)?,
        })
    }

    /// The price of an answer with `rows` movements (`statement_price_mu`).
    pub fn price(&self, rows: u64) -> u128 {
        self.query_mu
            .saturating_add(self.row_mu.saturating_mul(u128::from(rows)))
    }
}

/// What to read: the arguments of `BalanceStatementRequest`. The `Debug` text hides the
/// token, which is a bearer secret.
#[derive(Clone, PartialEq, Eq)]
pub struct StatementRequest {
    /// The token of an instance that the caller holds: the ancestor. Empty reads the
    /// account of the client.
    pub token: String,
    /// The descendant to read, by its `instance_ref` as an id (`<type hex>:<value hex>`). Empty
    /// reads the account that `token` names.
    pub instance_ref: String,
    /// The first movement. 0 asks for no movement, only the head.
    pub from_seq: u64,
    /// The last movement, included. 0 asks up to the head.
    pub to_seq: u64,
    /// The hop budget. The app always sets it: a node that gets none uses its own
    /// maximum, and the cost then depends on a value that the node chooses.
    pub remaining_hops: u32,
}

impl std::fmt::Debug for StatementRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StatementRequest")
            .field("token", &"<hidden>")
            .field("instance_ref", &self.instance_ref)
            .field("from_seq", &self.from_seq)
            .field("to_seq", &self.to_seq)
            .field("remaining_hops", &self.remaining_hops)
            .finish()
    }
}

impl StatementRequest {
    /// Why the request cannot be sent, if it cannot.
    pub fn check(&self) -> Result<(), StatementError> {
        if !self.instance_ref.is_empty() && parse_id(&self.instance_ref).is_none() {
            return Err(StatementError::BadRequest(
                "instance_ref is not a hash id (<type hex>:<value hex>)".into(),
            ));
        }
        if self.remaining_hops == 0 {
            return Err(StatementError::BadRequest(
                "remaining_hops is 0: a node refuses it".into(),
            ));
        }
        if self.to_seq != 0 && self.to_seq < self.from_seq {
            return Err(StatementError::BadRequest(
                "to_seq is less than from_seq".into(),
            ));
        }
        Ok(())
    }

    /// The message to send.
    pub fn to_proto(&self) -> BalanceStatementRequest {
        let mut policies = vec![remaining_hops(self.remaining_hops)];
        let bibliography = policy_bibliography(&mut policies);
        BalanceStatementRequest {
            token: self.token.clone(),
            from_seq: self.from_seq,
            to_seq: self.to_seq,
            instance_ref: parse_id(&self.instance_ref),
            policies,
            bibliography,
        }
    }

    /// The most movements that the answer can hold.
    pub fn most_rows(&self) -> u64 {
        if self.from_seq == 0 {
            0
        } else if self.to_seq >= self.from_seq {
            (self.to_seq - self.from_seq + 1).min(MAX_STATEMENT_ROWS)
        } else {
            MAX_STATEMENT_ROWS
        }
    }

    /// The most MU that the read can cost: `max(1, remaining_hops - 1)` reads, each with
    /// the fixed price and the price of the most rows (`docs/celaut/descendants.md`,
    /// section 8). Show this value to the user before the read.
    pub fn max_mu_needed(&self, rates: &Rates) -> u128 {
        let reads = u128::from(self.remaining_hops.saturating_sub(1).max(1));
        reads.saturating_mul(rates.price(self.most_rows()))
    }
}

// ─── Errors ───────────────────────────────────────────────────────────────

/// Why a read of a statement failed.
#[derive(Debug, thiserror::Error)]
pub enum StatementError {
    /// The maximum cost of the read is more than the budget. Nothing was sent.
    #[error("the read can cost {needed} MU, and the budget is {max} MU")]
    OverBudget {
        /// The most MU that the read can cost.
        needed: u128,
        /// The budget that the caller gave.
        max: u128,
    },
    /// The request is not correct. Nothing was sent.
    #[error("bad request: {0}")]
    BadRequest(String),
    /// The node ignored `instance_ref`: it answered with a statement that has no
    /// `instance_ref`. The node did charge the read.
    #[error("node does not support descendants")]
    NoDescendants,
    /// The answer is not valid. The node did charge the read.
    #[error("invalid statement: {0}")]
    Invalid(String),
    /// The call failed.
    #[error(transparent)]
    Wire(#[from] WireError),
}

impl StatementError {
    /// True if the request went out and the answer was refused, so the node may have
    /// charged the read. The caller must tell the user.
    pub fn may_have_charged(&self) -> bool {
        matches!(
            self,
            StatementError::NoDescendants | StatementError::Invalid(_)
        )
    }
}

fn invalid<T>(text: impl Into<String>) -> Result<T, StatementError> {
    Err(StatementError::Invalid(text.into()))
}

/// The setting `remaining-hops` with the value `hops` (nodo `src/utils/policies.py`:
/// `hops_policy`). nodo `make` also copies the prose of the file; a node compares only the
/// formal (`policies.check_list`). TODO(phase3): carry the prose of the file as `make` does.
///
/// The formal is flat. The message that holds the policy writes it with [`policy_bibliography`].
pub fn remaining_hops(hops: u32) -> Policy {
    Policy {
        descriptor: Some(Descriptor {
            tags: vec!["remaining-hops".to_string(), "hops".to_string()],
            prose: String::new(),
            formal: vec![crate::formal::text(crate::descriptors::REMAINING_HOPS.as_bytes())],
        }),
        value: hops.to_string().into_bytes(),
    }
}

/// Write the flat formals of the settings of a message in the wire form, and give the `bibliography` of that
/// message ([`crate::flat::write_bibliography`]). The settings of this crate are always flat; a formal that is
/// not flat is not changed, and the bibliography is then empty, so the node refuses the message.
pub(crate) fn policy_bibliography(policies: &mut [Policy]) -> Vec<Descriptor> {
    let mut places: Vec<_> = policies.iter_mut().filter_map(|p| p.descriptor.as_mut()).map(|d| &mut d.formal).collect();
    crate::flat::write_bibliography(&mut places).unwrap_or_default()
}

// ─── The movements, typed ─────────────────────────────────────────────────

/// The detail of a `child_bound` movement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildBound {
    /// The `seq` of the `child_start` that this movement completes.
    pub starts_seq: Option<u64>,
    /// The value of the content hash of the service of the child, in lowercase hex. Old rows do
    /// not have it.
    pub service_id: Option<String>,
}

/// The detail of a `stop` movement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    /// The death reason of the instance.
    pub reason: String,
    /// The MU that the `refund` took out. 0 if the movement says none.
    pub leftover: u128,
    /// The price of the maintenance tick that the instance could not pay. Only for the
    /// reason `out_of_balance`.
    pub tick: Option<String>,
}

/// What a movement is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Deposit,
    Credit,
    Debit,
    Start,
    Build,
    Maintenance,
    ChildStart,
    /// The child of a `child_start` exists. It moves nothing.
    ChildBound(ChildBound),
    TopUp,
    Withdrawal,
    Refund,
    Tunnel,
    ResourceChange,
    /// The last movement of an account. It moves nothing.
    Stop(Stop),
    StatementQuery,
    /// A kind that this code does not know. A reader treats it as a charge that it did
    /// not cause.
    Unknown(String),
}

/// One movement of a statement that passed the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Movement {
    pub seq: u64,
    /// When the node wrote it, in unix seconds, on the clock of the node.
    pub ts: i64,
    /// The change of the balance, in MU. A charge is negative.
    pub amount: i128,
    /// The balance after the movement, in MU.
    pub balance_after: i128,
    pub kind: Kind,
    /// The instance that the movement concerns, as an `instance_ref` id. Empty if none.
    pub instance_ref: String,
    /// The value of the kind, as the node wrote it: lines `key=value` (nodo `ledger.py`:
    /// `kind_value`). Empty if none.
    pub detail: String,
    /// The hash of the movement before, as an id.
    pub prev_hash: String,
    /// The hash of this movement, as an id.
    pub hash: String,
}

/// A canonical decimal integer with an optional minus sign: the text of the number that
/// `str(int(n))` gives in nodo (`statement_check._canonical`). So `007`, `-0` and `+5` are
/// refused.
fn parse_amount(what: &str, amount: &Option<Amount>) -> Result<i128, StatementError> {
    let text = amount_text(amount);
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return invalid(format!("{what} is not a decimal integer"));
    }
    let value: i128 = text
        .parse()
        .or_else(|_| invalid(format!("{what} is too large")))?;
    if value.to_string() != text {
        return invalid(format!("{what} is not a canonical integer"));
    }
    Ok(value)
}

/// The keys of the value of a kind (nodo `src/database/ledger.py`: `parse_kind_value`): a
/// line with no `=` is left out, and the last line of a key wins.
fn parse_kind_value(value: &[u8]) -> BTreeMap<String, String> {
    String::from_utf8_lossy(value)
        .split('\n')
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// The stem of the file of `balance_movements/` whose descriptor is the descriptor of `kind` (nodo
/// `src/database/ledger.py`: `kind_of`, `_stems_by_hash`): they have the same local hash. `None` for a
/// formal that this code does not know, or that cannot be read in `bibliography`.
fn stem_of(kind: &Option<Policy>, bibliography: &Bibliography<'_>) -> Option<&'static str> {
    let hash = bibliography.local_hash(&kind.as_ref()?.descriptor.as_ref()?.formal).ok()?;
    crate::descriptors::MOVEMENT_KIND_HASHES
        .iter()
        .find(|(_, known)| *known == hash)
        .map(|(stem, _)| *stem)
}

/// The kind of a movement (nodo `src/database/ledger.py`: `kind_of`), with the checks of the
/// kinds that move nothing. `hibernate` and `wake` are a `resource_change` with an `action`.
fn parse_kind(m: &BalanceMovement, amount: i128, bibliography: &Bibliography<'_>) -> Result<Kind, StatementError> {
    let detail = parse_kind_value(m.kind.as_ref().map_or(&[][..], |k| k.value.as_slice()));
    Ok(match stem_of(&m.kind, bibliography) {
        Some("deposit") => Kind::Deposit,
        Some("credit") => Kind::Credit,
        Some("debit") => Kind::Debit,
        Some("start") => Kind::Start,
        Some("build") => Kind::Build,
        Some("maintenance") => Kind::Maintenance,
        Some("child-start") => Kind::ChildStart,
        Some("child-bound") => {
            if amount != 0 {
                return invalid(format!("child_bound {} moves MU", m.seq));
            }
            if !m.instance_ref.as_ref().is_some_and(is_well_formed) {
                return invalid(format!("child_bound {} has no instance_ref", m.seq));
            }
            // nodo `statement_check._detail_int`.
            let starts_seq = match detail.get("starts_seq") {
                None => None,
                Some(t) => match integer_of(t).map(u64::try_from) {
                    Some(Ok(n)) => Some(n),
                    Some(Err(_)) => return invalid("starts_seq is too large"),
                    None => return invalid("starts_seq is not a decimal number"),
                },
            };
            let service_id = detail.get("service_id").cloned();
            if service_id.as_deref().is_some_and(|s| !is_lower_hex(s)) {
                return invalid(format!("service_id of child_bound {} is not hex", m.seq));
            }
            Kind::ChildBound(ChildBound {
                starts_seq,
                service_id,
            })
        }
        Some("top-up") => Kind::TopUp,
        Some("withdrawal") => Kind::Withdrawal,
        Some("refund") => Kind::Refund,
        Some("tunnel") => Kind::Tunnel,
        Some("resource-change") | Some("hibernate") | Some("wake") => Kind::ResourceChange,
        Some("stop") => {
            if amount != 0 {
                return invalid(format!("stop {} moves MU", m.seq));
            }
            let leftover = match detail.get("leftover") {
                None => 0,
                Some(t) => match integer_of(t) {
                    Some(n) => n,
                    None => return invalid("leftover is not a decimal number"),
                },
            };
            Kind::Stop(Stop {
                reason: detail.get("reason").cloned().unwrap_or_default(),
                leftover,
                tick: detail.get("tick").cloned(),
            })
        }
        Some("statement-query") => Kind::StatementQuery,
        // A formal that this code does not know reads as "" (`ledger.kind_of`).
        _ => Kind::Unknown(String::new()),
    })
}

// ─── The check of an answer ───────────────────────────────────────────────

/// A head of an account that the caller kept from an earlier statement of the same node
/// and descendant. A new statement must agree with it (`head_conflict`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptHead {
    pub seq: u64,
    /// The hash of the head, as an id.
    pub hash: String,
}

/// A statement that passed the checks.
#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedStatement {
    /// The statement as the node gave it.
    pub statement: BalanceStatement,
    /// The `Signed` that held it, as the node sent it: the evidence of what the node signed.
    pub signed: Signed,
    /// The node that signed it. It is the node of the connection.
    pub peer_id: String,
    /// The movements, typed.
    pub movements: Vec<Movement>,
    /// The balance at the head, in MU.
    pub balance: i128,
    /// True if the node that signed did not write the movements: it read them from the
    /// next node and signed them again.
    pub relayed: bool,
    /// The service of the descendant, as an id of its content hash. Empty if the node did not say.
    pub service_id: String,
    /// The head to keep for the next read of this descendant on this node.
    pub head: KeptHead,
    /// The first `from_seq` to ask for the rest of the range, if the node gave fewer
    /// movements than the range holds (its limit or its retention).
    pub next_from_seq: Option<u64>,
    /// True if the first movement is after `from_seq`: the node says that it deleted the
    /// movements before it (its retention). The app cannot check this. Children or a
    /// `child_bound` movement can be in the movements that are gone. A `stop` cannot: a
    /// movement after it would not be valid.
    pub gap: bool,
}

impl VerifiedStatement {
    /// The children that the movements link: `(instance_ref id, ChildBound)`.
    pub fn children(&self) -> impl Iterator<Item = (&str, &ChildBound)> {
        self.movements.iter().filter_map(|m| match &m.kind {
            Kind::ChildBound(bound) => Some((m.instance_ref.as_str(), bound)),
            _ => None,
        })
    }

    /// The `stop` movement, if the account ended.
    pub fn stop(&self) -> Option<&Stop> {
        self.movements.iter().find_map(|m| match &m.kind {
            Kind::Stop(stop) => Some(stop),
            _ => None,
        })
    }
}

fn signed_problem(e: SignedError) -> StatementError {
    StatementError::Invalid(match e {
        SignedError::NotSigned => "the statement has no signature".to_string(),
        SignedError::WrongSigner | SignedError::BadSignature => {
            "the signature is not valid for the node of the connection".to_string()
        }
        other => other.to_string(),
    })
}

/// Check an answer to `request` from the node `peer_id` (the identity that the TLS
/// connection proved), and type its movements. `answer` is the `Signed` that the node sent.
/// `kept` is the head that the caller kept from an earlier read, if any. `now` is the time of
/// the app in Unix seconds: the statement must be dated within [`CLOCK_SKEW_SECONDS`] of it.
///
/// The order is: the `Signed` (signature, signer, context), the `instance_ref`, the range, the
/// account, the date, the chain and the head.
///
/// The account of the answer is checked only for a read with no `instance_ref`: it must be
/// `account_ref(request.token)`, with the algorithm of the type that the node chose. A read of
/// a descendant has an account that the app does not know by token, so the signed `instance_ref`
/// stands in its place. A read of the account of the client (empty token) is checked by
/// [`crate::gateway::get_balance_statement`], which knows the `client_id`.
pub fn verify(
    request: &StatementRequest,
    peer_id: &str,
    answer: Signed,
    kept: Option<&KeptHead>,
    now: i64,
) -> Result<VerifiedStatement, StatementError> {
    let read = read_signed_with_bibliography(&answer, peer_id).map_err(signed_problem)?;
    let statement = read.message;
    let bibliography = Bibliography::new(&read.bibliography)
        .map_err(|e| StatementError::Invalid(format!("the bibliography is not valid: {e}")))?;
    exact_movements(&answer)?;
    let answer_ref = opt_id(&statement.instance_ref);
    // A node that ignores instance_ref answers with its own account and no instance_ref.
    if answer_ref != request.instance_ref {
        if !request.instance_ref.is_empty() && answer_ref.is_empty() {
            return Err(StatementError::NoDescendants);
        }
        return invalid("the instance_ref of the answer is not the one of the request");
    }
    if statement.from_seq != request.from_seq || statement.to_seq != request.to_seq {
        return invalid("the range of the answer is not the range of the request");
    }
    let Some(account) = statement.account_ref.as_ref().filter(|h| is_well_formed(h)) else {
        return invalid("account_ref is not a hash");
    };
    if Algorithm::from_type(&account.r#type).is_none() {
        return invalid("the hash type of the account is not one that this code calculates");
    }
    if request.instance_ref.is_empty()
        && !request.token.is_empty()
        && account_ref_with(&request.token, &account.r#type).as_ref() != Some(account)
    {
        return invalid("the account of the answer is not the account that was asked for");
    }
    if statement.service_id.as_ref().is_some_and(|h| !is_well_formed(h)) {
        return invalid("service_id is not a hash");
    }
    if statement.ts.abs_diff(u64::try_from(now).unwrap_or(0)) > CLOCK_SKEW_SECONDS {
        return invalid(format!(
            "the statement is dated {}, and the time of the app is {now}",
            statement.ts
        ));
    }
    let balance = parse_amount("the balance", &statement.balance)?;
    let movements = check_chain(request, &statement, account, &bibliography)?;
    check_head(&statement, account, &movements, balance, kept)?;
    let gap = movements
        .first()
        .is_some_and(|first| first.seq > request.from_seq);

    let last = movements.last().map(|m| m.seq);
    let next_from_seq = match last {
        Some(seq) if seq < statement.head_seq && (request.to_seq == 0 || seq < request.to_seq) => {
            Some(seq + 1)
        }
        _ => None,
    };
    Ok(VerifiedStatement {
        peer_id: peer_id.to_string(),
        balance,
        relayed: statement.relayed,
        service_id: opt_id(&statement.service_id),
        head: KeptHead {
            seq: statement.head_seq,
            hash: opt_id(&statement.head_hash),
        },
        next_from_seq,
        gap,
        movements,
        statement,
        signed: answer,
    })
}

/// The chain of the movements (`statement_check.verify_chain`): ascending seqs with no
/// gap, each `prev_hash` the hash of the movement before, each balance the one before plus
/// the amount, no movement dated after the statement, the genesis hash and a balance from
/// 0 at seq 1, a first movement that the node does not skip, and a stop that ends the
/// account. Nodo compares hash values; movement and genesis hashes use Blake2b-256.
fn check_chain(
    request: &StatementRequest,
    s: &BalanceStatement,
    account: &Hash,
    bibliography: &Bibliography<'_>,
) -> Result<Vec<Movement>, StatementError> {
    if request.from_seq == 0 && !s.movements.is_empty() {
        return invalid("the answer holds movements, and the request asked for none");
    }
    if u64::try_from(s.movements.len()).map_or(true, |n| n > request.most_rows()) {
        return invalid("the answer holds more movements than the read can pay for");
    }
    let Some(genesis) = genesis_hash(account) else {
        return invalid("the hash type of the account is not one that this code calculates");
    };
    let mut out: Vec<Movement> = Vec::with_capacity(s.movements.len());
    for m in &s.movements {
        let amount = parse_amount("an amount", &m.amount)?;
        let balance_after = parse_amount("a balance_after", &m.balance_after)?;
        if m.instance_ref.as_ref().is_some_and(|h| !is_well_formed(h)) {
            return invalid(format!(
                "the instance_ref of movement {} is not a hash",
                m.seq
            ));
        }
        let kind = parse_kind(m, amount, bibliography)?;
        if m.ts > s.ts {
            return invalid(format!("movement {} is dated after the statement", m.seq));
        }
        let Some(prev) = m.prev_hash.as_ref().filter(|h| is_well_formed(h)) else {
            return invalid(format!("prev_hash of movement {} is not a hash", m.seq));
        };
        let expected_prev = match out.last() {
            None if m.seq == 1 => {
                if amount != balance_after {
                    return invalid("the first movement does not start from 0");
                }
                Some(hash_id(&genesis))
            }
            None => None,
            Some(before) => {
                if before.seq.checked_add(1) != Some(m.seq) {
                    return invalid(format!("movement {} does not follow {}", m.seq, before.seq));
                }
                if matches!(before.kind, Kind::Stop(_)) {
                    return invalid(format!("movement {} comes after a stop", m.seq));
                }
                if before.balance_after.checked_add(amount) != Some(balance_after) {
                    return invalid(format!("movement {} does not add up", m.seq));
                }
                Some(before.hash.clone())
            }
        };
        if let Some(expected) = expected_prev {
            if !same_hash_value(&hash_id(prev), &expected) {
                return invalid(format!(
                    "movement {} does not hang from the one before",
                    m.seq
                ));
            }
        }
        let Some(hash) = movement_hash(m, bibliography) else {
            return invalid(format!("movement {} has a kind that cannot be read, or no prev_hash", m.seq));
        };
        out.push(Movement {
            seq: m.seq,
            ts: i64::try_from(m.ts).unwrap_or(i64::MAX),
            amount,
            balance_after,
            kind,
            instance_ref: opt_id(&m.instance_ref),
            detail: String::from_utf8_lossy(
                m.kind.as_ref().map_or(&[][..], |k| k.value.as_slice()),
            )
            .into_owned(),
            prev_hash: hash_id(prev),
            hash: hash_id(&hash),
        });
    }
    if let Some(first) = out.first() {
        // The node gives the movements from `from_seq`, or from the first one that it
        // holds if that is later. It never skips some of what it holds.
        let expected = request.from_seq.max(s.oldest_seq);
        if first.seq < expected {
            return invalid("the first movement is outside the range");
        }
        if first.seq != expected {
            return invalid(format!(
                "movements {expected} to {} are held and not shown",
                first.seq.saturating_sub(1)
            ));
        }
    }
    if let Some(last) = out.last() {
        if request.to_seq != 0 && last.seq > request.to_seq {
            return invalid("a movement is after to_seq");
        }
    }
    Ok(out)
}

/// The head: its hash, the balance, and the head that the caller kept.
fn check_head(
    s: &BalanceStatement,
    account: &Hash,
    movements: &[Movement],
    balance: i128,
    kept: Option<&KeptHead>,
) -> Result<(), StatementError> {
    let Some(head) = s.head_hash.as_ref().filter(|h| is_well_formed(h)) else {
        return invalid("head_hash is not a hash");
    };
    let head_id = hash_id(head);
    match movements.last() {
        Some(last) if last.seq > s.head_seq => {
            return invalid("a movement is after the head");
        }
        Some(last) if last.seq == s.head_seq => {
            if !same_hash_value(&last.hash, &head_id) {
                return invalid("head_hash is not the hash of the last movement");
            }
            if last.balance_after != balance {
                return invalid("the balance is not the balance after the last movement");
            }
        }
        // The range ends before the head: the node can hold fewer rows than the range.
        Some(_) => {}
        None => {
            if s.head_seq == 0 && genesis_hash(account).is_none_or(|g| g.value != head.value) {
                return invalid("head_hash is not the genesis hash of an empty account");
            }
            // A range that the head covers must hold movements.
            if s.from_seq > 0
                && s.head_seq >= s.from_seq
                && (s.to_seq == 0 || s.to_seq >= s.from_seq)
                && s.oldest_seq <= s.head_seq
            {
                return invalid("the answer holds no movement of the range");
            }
        }
    }
    if let Some(kept) = kept {
        // An account with no movement at all (retention) is not a conflict.
        if s.head_seq != 0 {
            check_kept(s, &head_id, movements, kept)?;
        }
    }
    Ok(())
}

/// The head only grows: it never goes back, a seq keeps its hash, and the movement after
/// the kept head hangs from it.
fn check_kept(
    s: &BalanceStatement,
    head_id: &str,
    movements: &[Movement],
    kept: &KeptHead,
) -> Result<(), StatementError> {
    if s.head_seq < kept.seq {
        return invalid(format!(
            "head {} is below the head {} that the node signed before",
            s.head_seq, kept.seq
        ));
    }
    if s.head_seq == kept.seq && !same_hash_value(head_id, &kept.hash) {
        return invalid(format!("head {} has another hash", kept.seq));
    }
    for m in movements {
        if m.seq == kept.seq && !same_hash_value(&m.hash, &kept.hash) {
            return invalid(format!("movement {} has another hash", kept.seq));
        }
        if m.seq == kept.seq + 1 && !same_hash_value(&m.prev_hash, &kept.hash) {
            return invalid(format!(
                "movement {} does not follow the head {}",
                m.seq, kept.seq
            ));
        }
    }
    Ok(())
}
