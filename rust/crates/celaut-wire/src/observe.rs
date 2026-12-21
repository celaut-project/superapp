//! The observation of an instance: an optional protocol (`extensions/observe.proto` of nodo,
//! package `celaut.observe`), a normal gRPC service of the node, `celaut.observe.Observe`, with no
//! bee-rpc. The instance token in the request is the credential. A node that does not serve it
//! answers `UNIMPLEMENTED`.
//!
//! `Watch` takes an `ObserveRequest` and returns a stream of `ObserveEvent`. If the observation
//! starts, the first event is a session event; if not, the stream has one notice that tells why.
//! When the request has `include_receipts`, the node also sends checkpoints as events of the kind
//! `receipt`, each a `Signed` `ObserveCheckpoint`: the receipt of this protocol, as
//! `TunnelCheckpoint` is for a tunnel ([`crate::receipt`]).

use std::str::FromStr;

use celaut_proto::celaut::observe::{ObserveCheckpoint, ObserveEvent, ObserveRequest};
use celaut_proto::celaut::{Hash, Signed};
use tonic::codegen::http::uri::PathAndQuery;
use tonic::transport::Channel;

use crate::receipt::Execution;
use crate::signed::{self, SignedError};
use crate::WireError;

/// The full name of the type of a checkpoint, as the context of its `Signed` gives it.
pub const CHECKPOINT_TYPE: &str = "celaut.observe.ObserveCheckpoint";

/// The coverage of a checkpoint that counts the packets that the capture got.
pub const COVERAGE_TAP: &str = "instance-tap";
/// The coverage of a checkpoint that has only counts and lengths.
pub const COVERAGE_COUNTERS: &str = "counters-only";

/// `Watch`: start the observation of the instance with `token`. The stream ends when the instance
/// stops. Drop it to cancel.
pub async fn watch(
    channel: Channel,
    token: &str,
    include_packets: bool,
    include_receipts: bool,
) -> Result<tonic::Streaming<ObserveEvent>, WireError> {
    let request = ObserveRequest {
        instance_id: token.to_string(),
        include_packets,
        include_receipts,
    };
    let path = PathAndQuery::from_str("/celaut.observe.Observe/Watch")
        .map_err(|e| WireError::Call(e.to_string()))?;
    let mut client = tonic::client::Grpc::new(channel);
    client
        .ready()
        .await
        .map_err(|e| WireError::Connect(e.to_string()))?;
    let codec = tonic_prost::ProstCodec::<ObserveRequest, ObserveEvent>::default();
    let answer = client
        .server_streaming(tonic::Request::new(request), path, codec)
        .await
        .map_err(|e| {
            if e.code() == tonic::Code::Unimplemented {
                WireError::Call("Unimplemented: the node does not serve observe".to_string())
            } else {
                WireError::Call(format!("{:?}: {}", e.code(), e.message()))
            }
        })?;
    Ok(answer.into_inner())
}

/// A checkpoint of an observation that the node signed, with the `Signed` as the node sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct SignedCheckpoint {
    /// The checkpoint.
    pub checkpoint: ObserveCheckpoint,
    /// The `Signed` that held it: the evidence that the client keeps.
    pub signed: Signed,
}

/// Why a checkpoint is not valid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CheckpointError {
    /// The `Signed` is not valid.
    #[error(transparent)]
    Signed(#[from] SignedError),
    /// The name of the execution is not a hash, or it is not the name that the caller expects.
    #[error("{0}")]
    Name(String),
    /// The shape of the checkpoint is not valid.
    #[error("{0}")]
    Shape(String),
}

/// The checkpoint in the event `event`, if it is one (kind `receipt`): its `Signed`, as the node
/// sent it. It has not been checked: use [`read_checkpoint`].
pub fn receipt_of(event: &ObserveEvent) -> Option<&Signed> {
    match &event.payload {
        Some(celaut_proto::celaut::observe::observe_event::Payload::Receipt(signed)) => Some(signed),
        _ => None,
    }
}

/// Read the checkpoint in `signed` and check it: signed by `peer_id`, a name that is the name of
/// `execution` (if given), a `session`, `seq` of 1 or more, two chains with a head that is a hash,
/// and a coverage that is `instance-tap` or `counters-only`.
pub fn read_checkpoint(
    signed: Signed,
    peer_id: &str,
    execution: Option<Execution<'_>>,
) -> Result<SignedCheckpoint, CheckpointError> {
    let read = signed::verify::<ObserveCheckpoint>(&signed, CHECKPOINT_TYPE, Some(peer_id))?;
    let c = &read.message;
    let Some(name) = c.execution_name.as_ref().filter(|h| crate::hash::is_well_formed(h)) else {
        return Err(CheckpointError::Name("execution_name is not a hash".into()));
    };
    if let Some(execution) = execution {
        let expected: Option<Hash> = execution.name(&read.signer, &name.r#type);
        if expected.as_ref() != Some(name) {
            return Err(CheckpointError::Name(
                "execution_name is not the name of this execution on this node".into(),
            ));
        }
    }
    if c.session.is_empty() || c.seq < 1 {
        return Err(CheckpointError::Shape(
            "a checkpoint needs a session and seq >= 1".into(),
        ));
    }
    for (field, chain) in [("into_instance", &c.into_instance), ("from_instance", &c.from_instance)] {
        if !chain
            .as_ref()
            .and_then(|c| c.head.as_ref())
            .is_some_and(crate::hash::is_well_formed)
        {
            return Err(CheckpointError::Shape(format!(
                "{field} has no head that is a hash"
            )));
        }
    }
    if c.coverage != COVERAGE_TAP && c.coverage != COVERAGE_COUNTERS {
        return Err(CheckpointError::Shape(format!(
            "coverage {:?} is not {COVERAGE_TAP} or {COVERAGE_COUNTERS}",
            c.coverage
        )));
    }
    if c.coverage == COVERAGE_TAP && c.capture_mode != "pcap" {
        return Err(CheckpointError::Shape(format!(
            "coverage {COVERAGE_TAP} needs capture_mode pcap"
        )));
    }
    Ok(SignedCheckpoint {
        checkpoint: read.message,
        signed,
    })
}

/// Sign an `ObserveCheckpoint` with the Ed25519 key of `seed`. For tests and tools.
pub fn sign_checkpoint(c: &ObserveCheckpoint, seed: &[u8; 32]) -> Result<(Signed, String), String> {
    signed::sign_with_seed(c, CHECKPOINT_TYPE, vec![], seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::{self, Algorithm};
    use crate::receipt::{self, Chain};
    use celaut_proto::celaut::observe::observe_event::Payload;

    const SEED: [u8; 32] = [11; 32];

    fn checkpoint(peer: &str, token: &str) -> ObserveCheckpoint {
        let chain = Chain::default().to_proto();
        ObserveCheckpoint {
            ts: 5,
            execution_name: receipt::execution_name(token, peer, &Algorithm::Blake2b256.type_bytes()),
            session: vec![1, 2],
            seq: 1,
            close: false,
            into_instance: Some(chain.clone()),
            from_instance: Some(chain),
            coverage: COVERAGE_TAP.into(),
            capture_mode: "pcap".into(),
            degraded_reason: String::new(),
        }
    }

    fn peer() -> String {
        hash_peer()
    }

    fn hash_peer() -> String {
        crate::signed::sign_with_seed(&celaut_proto::celaut::Amount::default(), "celaut.Amount", vec![], &SEED)
            .unwrap()
            .1
    }

    #[test]
    fn a_checkpoint_of_the_node_for_the_token_reads() {
        let p = peer();
        let (signed, _) = sign_checkpoint(&checkpoint(&p, "tok"), &SEED).unwrap();
        let read = read_checkpoint(signed, &p, Some(Execution::Token("tok"))).unwrap();
        assert_eq!(read.checkpoint.seq, 1);
    }

    #[test]
    fn a_checkpoint_for_another_token_is_refused() {
        let p = peer();
        let (signed, _) = sign_checkpoint(&checkpoint(&p, "tok"), &SEED).unwrap();
        assert!(matches!(
            read_checkpoint(signed, &p, Some(Execution::Token("other"))),
            Err(CheckpointError::Name(_))
        ));
    }

    #[test]
    fn a_checkpoint_of_a_tap_needs_the_pcap_mode() {
        let p = peer();
        let mut c = checkpoint(&p, "tok");
        c.capture_mode = "conntrack".into();
        let (signed, _) = sign_checkpoint(&c, &SEED).unwrap();
        assert!(matches!(
            read_checkpoint(signed, &p, None),
            Err(CheckpointError::Shape(_))
        ));
        c.coverage = COVERAGE_COUNTERS.into();
        let (signed, _) = sign_checkpoint(&c, &SEED).unwrap();
        assert!(read_checkpoint(signed, &p, None).is_ok());
    }

    #[test]
    fn the_receipt_of_an_event_is_its_signed() {
        let p = peer();
        let (signed, _) = sign_checkpoint(&checkpoint(&p, "tok"), &SEED).unwrap();
        let event = ObserveEvent {
            kind: "receipt".into(),
            payload: Some(Payload::Receipt(signed.clone())),
            ..Default::default()
        };
        assert_eq!(receipt_of(&event), Some(&signed));
        assert_eq!(receipt_of(&ObserveEvent::default()), None);
        let _ = hash::blake2b_256(b"");
    }
}
