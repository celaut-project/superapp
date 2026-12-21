//! Transport of the Celaut Gateway for a client.
//!
//! - [`identity`]: reads the identity extension of a node certificate
//!   (`docs/celaut/wire.md`, section 1) and checks it. The check is a rustls
//!   `ServerCertVerifier`.
//! - [`channel`]: a TCP and TLS 1.3 connection that uses that verifier, and the tonic
//!   channel on it. It gives the `peer_id` of the node.
//! - [`blocks`]: the documents that the app holds, as the block store of the calls whose messages carry
//!   blocks (`GetPeerInfo`, `GenerateClient`, `Payable`). The node does not send them.
//! - [`transport`]: the [`Transport`] trait. One method sends bee-rpc parts to one
//!   Gateway method and returns the parts of the answer. A test can replace it.
//! - [`flat`]: the flat form of a formal, one text part with the authoring text. The client takes a message
//!   in through it, and the balancer reads it.
//! - [`gateway`]: the typed calls of the `Gateway`. What a node signs comes back as a `Signed`
//!   and is checked against the `peer_id` of the connection.
//! - [`relay`]: the call that gives a service to a node, and stops when the node
//!   answers before the end (it already has the service).
//! - [`tunnel`]: `ServiceTunnel`, a byte stream to one port of an instance, with its
//!   `TunnelRequest` and the `TunnelCheckpoint` receipts.
//! - [`hash`]: `celaut.Hash`, a hash that has its algorithm in its `type`.
//! - [`signed`]: `celaut.Signed`, the one form of every message that a party signs (scheme
//!   `ed25519`). The modules below read their messages through it.
//! - [`statement`]: the balance statements of `GetBalanceStatement`: the request, its
//!   maximum cost, and the check of the `Signed`, the chain and the `instance_ref`.
//! - [`receipt`]: the execution receipts that a node signs (`StartReceipt`, `TunnelCheckpoint`),
//!   and their check.
//! - [`offer`]: the signed price offer (`EstimatedCost`).
//! - [`reputation`]: the off-chain `ReputationProof`: work and signature, and the evidence of a
//!   fault.
//! - [`chat`]: the optional chat of a node (`celaut.chat`, a gRPC service of the node). It is not
//!   the chat interface of the services (`docs/celaut/chat.proto`).
//! - [`observe`]: the optional observation of an instance (`celaut.observe`).
//!
//! The crate follows `contract/celaut.proto` of nodo (the pin is in `contract.lock`). Where the
//! proto leaves a rule to the `celaut-gateway` layer, which nodo has not written yet (the bee-rpc
//! indices, the canonical text of the environment variables, the hash chains of a stream, the
//! work of a reputation proof), the modules say which rule they use in the meantime.
//!
//! Input from a peer must never make this crate panic.
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod blocks;
pub mod catalog;
pub mod catalog_files;
pub mod channel;
pub mod chat;
pub mod descriptors;
pub mod error;
pub mod flat;
pub mod formal;
pub mod gateway;
pub mod hash;
pub mod identity;
pub mod integer_text;
pub mod observe;
pub mod offer;
pub mod receipt;
pub mod reputation;
pub mod relay;
pub mod evidence;
pub mod schema;
pub mod signed;
pub mod skips;
pub mod statement;
pub mod transport;
pub mod tunnel;

pub use channel::{ConnectOptions, Connection};
pub use error::{IdentityError, WireError};
pub use skips::Skips;
pub use transport::{Buffers, RawAnswer, SendCounter, Skipper, Transport};
pub use tunnel::{ReceiptEvent, ReceiptSink, StreamReceipt, Tunnel, TunnelOpener};
