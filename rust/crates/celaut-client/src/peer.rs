//! The check of a signed `Peer` (`docs/celaut/wire.md`, section 3).
//!
//! nodo c2a61f6f `manager.open_peer`: a `Peer` is read only from a `Signed` whose signature
//! verifies, whose scheme is ed25519, whose context is the schema of `celaut.Peer` and whose
//! content decodes (`signed.open_signed`). The signer is the id of the node, and it must be
//! the node of the TLS certificate. There is no fallback: a `Peer` that is not in such a
//! `Signed` (an unsigned one, or one in the old form) is refused.

use bee_rpc::frame::Part;
use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use celaut_proto::celaut::{Client, Contract, Descriptor, Peer, Signed};
use celaut_wire::formal::Bibliography;
use celaut_wire::gateway::PEER_TYPE;
use celaut_wire::signed::{self, SignedError};
use celaut_wire::{Transport, WireError};
use prost::Message;

use crate::store::Seen;
use crate::ClientError;

/// A `Peer` that the client does not accept.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PeerError {
    /// The `Signed` has no signature.
    #[error("the node advertisement is not signed")]
    Unsigned,
    /// The signature scheme is not Ed25519 as nodo defines it.
    #[error("the node signs with a scheme that this app does not support")]
    UnsupportedScheme,
    /// The signer is not a public key in canonical form.
    #[error("the node advertised a public key that is not in canonical form")]
    NonCanonicalKey,
    /// The signer is not the identity that the TLS certificate proved.
    #[error(
        "the advertisement is for node {advertised}, but the connection reached node {certificate}"
    )]
    KeyMismatch {
        /// The peer_id of the certificate.
        certificate: String,
        /// The signer of the `Signed`.
        advertised: String,
    },
    /// The signature does not match the advertisement.
    #[error("the signature of the advertisement is not valid")]
    BadSignature,
    /// The body, its context or its content is not a `Peer` (nodo `open_signed`).
    #[error("the advertisement is not a signed Peer: {0}")]
    NotAPeer(String),
    /// The `ts` is older than the last advertisement that this app accepted.
    #[error("the advertisement is older than one that was accepted before (ts {ts}, last {last})")]
    StaleTs {
        /// The `ts` of the new message.
        ts: i64,
        /// The `ts` of the last accepted message.
        last: i64,
    },
}

/// The digest that the store keeps for an accepted advertisement: blake2b-256 of the exact
/// bytes of `Signed.body`, in lowercase hex. It is local (no node computes it): the same
/// signed message gives the same bytes (nodo signs `Signed.body` as it sends it).
pub fn content_digest(signed: &Signed) -> String {
    let mut hasher = Blake2b::<U32>::new();
    hasher.update(&signed.body);
    hex::encode(hasher.finalize())
}

/// Accept `ts` against the last advertisement that was accepted.
///
/// nodo `manager._passes_anti_replay` accepts only a `ts` greater than the last one. A node
/// serves the same signed message again for up to 60 seconds (`_SIGNED_PEER_TTL_S` in
/// `nodo:src/gateway/utils.py`), so a second request gives the same `ts`. An equal `ts`
/// with the same digest is accepted: it is the same message and it changes nothing. An
/// equal `ts` with another digest is not.
pub fn check_ts(last: Option<&Seen>, ts: i64, digest: &str) -> Result<(), PeerError> {
    match last {
        Some(last) if ts < last.ts || (ts == last.ts && digest != last.digest) => {
            Err(PeerError::StaleTs { ts, last: last.ts })
        }
        _ => Ok(()),
    }
}

/// A payment contract of a `Peer` in the wire form, with the bibliography that its formals need. A `Payment`
/// holds both: the node compares the structure of the formals of the contract it gets, and it reads no
/// reference in its own files (`Payment.bibliography`).
#[derive(Debug, Clone, PartialEq)]
pub struct WireContract {
    /// The contract as the node advertised it, with the references renumbered for `bibliography`.
    pub contract: Contract,
    /// The descriptors that the formals of the contract name, at any depth, and nothing else.
    pub bibliography: Vec<Descriptor>,
}

/// The wire form of the payment contracts of a `Peer`, and the bibliography of the `Signed` that held it. A real
/// ledger of nodo names documents of many megabytes, so the bibliography of each contract is built only when a
/// `Payment` needs it ([`PaymentWire::contract`]). The app keeps one copy of each entry, for any number of
/// contracts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PaymentWire {
    contracts: Vec<Option<Contract>>,
    bibliography: Vec<Descriptor>,
}

impl PaymentWire {
    /// The contract of the entry `index` of `peer.payment_contracts`, with its own bibliography. `None` if the
    /// entry has no contract.
    pub fn contract(&self, index: usize) -> Option<WireContract> {
        let contract = self.contracts.get(index)?.as_ref()?;
        // [`open_peer`] checked the bibliography and each formal, so these do not fail.
        let bibliography = Bibliography::new(&self.bibliography).ok()?;
        let (contract, bibliography) = celaut_wire::flat::contract_closure(&bibliography, contract).ok()?;
        Some(WireContract { contract, bibliography })
    }
}

/// A `Peer` that its node signed, after the checks of [`open_peer`].
#[derive(Debug, Clone, PartialEq)]
pub struct OpenedPeer {
    /// The announcement, with each formal in the flat form (`celaut_wire::flat`).
    pub peer: Peer,
    /// The `Signed` that held it: what the node signed.
    pub signed: Signed,
    /// The `peer_id` of the signer.
    pub signer: String,
    /// The wire form of the contracts of `peer.payment_contracts`, to send one back in a `Payment`.
    pub payment_wire: PaymentWire,
}

/// nodo `manager.open_peer`: the `Peer` of `signed`, checked with
/// `celaut_wire::signed::verify` (nodo `signed.open_signed`), whose signer must be
/// `certificate_peer_id`. Every other form is refused.
/// nodo src/identity/signed.py:open_signed accepts a writer-omitted bibliography.
/// Its exact bytes remain signed: removal after signing fails with BadSignature.
/// The context is compared by its schema formal, never by the bibliography or tags.
pub fn open_peer(signed: Signed, certificate_peer_id: &str) -> Result<OpenedPeer, PeerError> {
    let read = signed::verify::<Peer>(&signed, PEER_TYPE, None).map_err(|e| match e {
        SignedError::NotSigned => PeerError::Unsigned,
        SignedError::EmptyScheme | SignedError::UnknownScheme => PeerError::UnsupportedScheme,
        SignedError::BadSigner => PeerError::NonCanonicalKey,
        SignedError::BadSignature => PeerError::BadSignature,
        other => PeerError::NotAPeer(other.to_string()),
    })?;
    if read.signer != certificate_peer_id {
        return Err(PeerError::KeyMismatch {
            certificate: certificate_peer_id.to_string(),
            advertised: read.signer,
        });
    }
    // Each formal is read one time through the bibliography of the Signed. The rest of the client reads the
    // flat form (`celaut_wire::flat`). The bytes that the node signed stay in `signed`.
    let mut peer = read.message;
    let bibliography = Bibliography::new(&read.bibliography).map_err(|e| PeerError::NotAPeer(e.to_string()))?;
    let contracts = peer.payment_contracts.iter().map(|rate| rate.contract.clone()).collect();
    celaut_wire::flat::peer(&mut peer, &bibliography).map_err(|e| PeerError::NotAPeer(e.to_string()))?;
    let payment_wire = PaymentWire { contracts, bibliography: read.bibliography };
    Ok(OpenedPeer {
        payment_wire,
        peer,
        signed,
        signer: read.signer,
    })
}

/// `GetPeerInfo` (as `celaut_wire::gateway::get_peer_info`), with the refusal of
/// [`open_peer`] as a [`PeerError`].
pub async fn get_signed_peer<T: Transport>(
    transport: &T,
    certificate_peer_id: &str,
    client_id: &str,
) -> Result<OpenedPeer, ClientError> {
    let client = Client {
        client_id: client_id.to_string(),
        ..Default::default()
    };
    let parts = vec![Part::new(1, client.encode_to_vec())];
    let answer = transport.call("GetPeerInfo", parts, &[1]).await?;
    let Some(part) = answer.iter().find(|p| p.index == 1) else {
        return Err(WireError::Protocol("GetPeerInfo gave no Peer".to_string()).into());
    };
    let signed = Signed::decode(part.data.as_slice())
        .map_err(|e| WireError::Protocol(format!("the Signed Peer does not decode: {e}")))?;
    Ok(open_peer(signed, certificate_peer_id)?)
}
