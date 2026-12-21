//! The bibliography of a `Signed`: the body holds the descriptors that its context, its scheme and its content name
//! by reference. A body with its whole bibliography verifies. A writer that leaves the bibliography out, or a body
//! from which the bibliography was taken after the signing, has references that no entry answers: it is not read.
//! The bytes of the messages are the ones that nodo writes (`signed_contract.rs`, `statement.rs`, `nodo_chat.rs`).
mod common;

use celaut_proto::celaut::{
    observe::ObserveCheckpoint, signed::Body, BalanceStatement, Descriptor, FaultEvidence, Signed, StartReceipt, TunnelCheckpoint,
};
use celaut_wire::{evidence, hash, receipt, signed, statement};
use prost::Message;
use ring::signature::{Ed25519KeyPair, KeyPair};

const SEED: [u8; 32] = [5; 32];

/// `complete` in the other two forms: `omitted` (the writer leaves the bibliography out and signs that body) and
/// `stripped` (the bibliography is taken out of a signed body and the signature stays).
fn omitted(complete: &Signed) -> Signed {
    let mut body = Body::decode(complete.body.as_slice()).unwrap();
    body.bibliography.clear();
    let data = body.encode_to_vec();
    let pair = Ed25519KeyPair::from_seed_unchecked(&SEED).unwrap();
    assert_eq!(body.signer, pair.public_key().as_ref());
    Signed { signature: pair.sign(&data).as_ref().to_vec(), body: data }
}

fn stripped(complete: &Signed) -> Signed {
    let mut body = Body::decode(complete.body.as_slice()).unwrap();
    body.bibliography.clear();
    Signed { body: body.encode_to_vec(), signature: complete.signature.clone() }
}

fn receipts() -> Vec<(&'static str, Signed)> {
    vec![
        ("start", receipt::sign_start(&StartReceipt::default(), &SEED).unwrap().0),
        ("tunnel_checkpoint", receipt::sign_checkpoint(&TunnelCheckpoint::default(), &SEED).unwrap().0),
        (
            "observe_checkpoint",
            celaut_wire::observe::sign_checkpoint(&ObserveCheckpoint::default(), &SEED).unwrap().0,
        ),
    ]
}

#[test]
fn a_receipt_with_its_bibliography_verifies_and_without_it_is_refused() {
    for (kind, complete) in receipts() {
        let body = Body::decode(complete.body.as_slice()).unwrap();
        assert!(!body.bibliography.is_empty(), "{kind}");
        assert!(signed::open(&complete).is_ok(), "{kind}");
        let digest = receipt::receipt_digest(&complete).unwrap();
        assert_eq!(digest, hash::blake2b_256_hex(&complete.body), "{kind}");
        assert_eq!(signed::verified_body_digest(&complete).unwrap(), digest, "{kind}");
        for message in [omitted(&complete), stripped(&complete)] {
            assert!(signed::open(&message).is_err(), "{kind}");
            assert_eq!(receipt::receipt_digest(&message), Err(signed::SignedError::BadSignature), "{kind}");
            assert_eq!(signed::verified_body_digest(&message), Err(signed::SignedError::BadSignature), "{kind}");
            assert!(receipt::receipt_id(&message, &hash::Algorithm::Blake2b256.type_bytes()).is_none(), "{kind}");
        }
    }
}

#[test]
fn the_digests_of_two_kinds_of_receipt_differ() {
    let all = receipts();
    let digests: Vec<_> = all.iter().map(|(_, s)| receipt::receipt_digest(s).unwrap()).collect();
    assert_ne!(digests[0], digests[1]);
    assert_ne!(digests[1], digests[2]);
}

#[test]
fn a_statement_with_its_bibliography_is_verified_and_without_it_is_refused() {
    let page = BalanceStatement { ts: 1_800_000_000, ..Default::default() };
    let (complete, peer) = common::sign_statement_with(&page, &SEED);
    let request = statement::StatementRequest {
        token: String::new(),
        instance_ref: String::new(),
        from_seq: 0,
        to_seq: 0,
        remaining_hops: 1,
    };
    // An empty page that asks for nothing: no account to check.
    let result = statement::verify(&request, &peer, complete.clone(), None, page.ts as i64);
    assert!(!matches!(&result, Err(statement::StatementError::Invalid(text)) if text.contains("signature")), "{result:?}");
    for message in [omitted(&complete), stripped(&complete)] {
        let result = statement::verify(&request, &peer, message.clone(), None, page.ts as i64);
        assert!(result.is_err());
        assert_eq!(signed::verified_body_digest(&message), Err(signed::SignedError::BadSignature));
    }
}

#[test]
fn fault_evidence_needs_the_original_signed_bodies_and_exact_encoding() {
    let (inner, _) = receipt::sign_checkpoint(&TunnelCheckpoint::default(), &SEED).unwrap();
    let make = |messages: Vec<Signed>| {
        FaultEvidence { reason: Some(Descriptor::default()), evidence: messages }.encode_to_vec()
    };
    let bytes = make(vec![inner.clone()]);
    assert_eq!(evidence::read_evidence(&bytes).unwrap().digest, hash::blake2b_256_hex(&bytes));
    for message in [omitted(&inner), stripped(&inner)] {
        let result = evidence::read_evidence(&make(vec![message]));
        assert!(matches!(result, Err(evidence::EvidenceError::NotVerifiable { index: 0, .. })), "{result:?}");
    }
    let mut unknown = bytes;
    unknown.extend([0x10, 0x01]); // Unknown field 2: nodo would retain it, prost drops it.
    assert_eq!(evidence::read_evidence(&unknown), Err(evidence::EvidenceError::NotCanonical));
}
