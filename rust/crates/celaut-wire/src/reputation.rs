//! The off-chain reputation proof of a node (`ReputationProof`).
//!
//! A reputation proof is a `Signed` `ReputationProof`: the opinions of a node, signed with its
//! identity key. The signer is the publisher, and its `peer_id` is the id of the proof. It is
//! the off-chain form of a reputation proof on a ledger; nothing joins the two. A receiver
//! keeps only the newest proof of each publisher (`ts`).
//!
//! The work of the proof is the number of leading zero bits of a hash of the signed bytes, and
//! the signature covers the nonce (`pow_nonce`). The hash is given by the `celaut-gateway`
//! layer, which is not written yet in nodo: until it is, this code uses the Blake2b-256 of
//! `Signed.body` ([`pow_hash`]).
//!
//! The app does not weigh the opinions of a proof: this module only checks that a proof is the
//! one that its publisher signed, and reads the evidence of a fault opinion.

use celaut_proto::celaut::{Contract, FaultEvidence, ReputationOpinion, ReputationProof, Signed};
use prost::Message;

use crate::formal::Bibliography;
use crate::hash::{leading_zero_bits, Algorithm};
use crate::signed::{self, SignedError, Verified};

/// The full name of the type of the content, as the context of the `Signed` gives it.
pub const TYPE_NAME: &str = "celaut.ReputationProof";

/// A text key of a payment `Contract`, to compare contracts: the local hash of the formal of the
/// ledger, the local hash of the formal of the protocol, and the xattrs by key (the last entry of a
/// repeated key wins). The formal is read through `bibliography`, the one of the artifact that holds
/// the contract. The local hash is the same for equal descriptors in any bibliography
/// ([`crate::formal::Bibliography::local_hash`]); the bytes of the parts are not, because a reference
/// is an index. The tags and the prose are not part of it: nodes compare a descriptor by its
/// structure. It is a local key and it is never signed or sent. `None` if a formal cannot be read in
/// `bibliography`.
pub fn canonical_contract_message(contract: &Contract, bibliography: &Bibliography<'_>) -> Option<String> {
    let ledger = contract.ledger.clone().unwrap_or_default();
    let protocol = contract.protocol.clone().unwrap_or_default();
    let xattrs = contract
        .xattrs
        .iter()
        .map(|e| {
            (
                e.key.as_str(),
                hex::encode(e.value.as_deref().unwrap_or_default()),
            )
        })
        .collect::<std::collections::BTreeMap<_, _>>()
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(";");
    Some(
        [
            bibliography.local_hash(&ledger.formal).ok()?,
            bibliography.local_hash(&protocol.formal).ok()?,
            xattrs,
        ]
        .join("~"),
    )
}

/// The hash of the signed bytes that gives the work of the proof: Blake2b-256 of `Signed.body`.
pub fn pow_hash(signed: &Signed) -> Vec<u8> {
    Algorithm::Blake2b256.digest(&signed.body)
}

/// The work of the proof: the leading zero bits of [`pow_hash`].
pub fn pow_bits(signed: &Signed) -> u32 {
    leading_zero_bits(&pow_hash(signed))
}

/// Read the proof in `signed`, and check its signature. The signer is the publisher.
pub fn verify(signed: &Signed) -> Result<Verified<ReputationProof>, SignedError> {
    signed::verify(signed, TYPE_NAME, None)
}

/// The evidence of a fault opinion: the `content` of an opinion of the type
/// `celaut-node-fault` is a serialized `FaultEvidence`. Its messages are `Signed` of the accused
/// node; a receiver checks each with the public key of that node only ([`verify_evidence`]).
pub fn fault_evidence(opinion: &ReputationOpinion) -> Result<FaultEvidence, prost::DecodeError> {
    FaultEvidence::decode(opinion.content.as_slice())
}

/// Check the messages of `evidence` against the public key of the accused node: each one must be
/// signed by `accused` (a `peer_id`). Gives the type name of the context of each valid message,
/// and the error of each one that is not valid, in the order of the evidence. A message of the
/// evidence is never trusted for coming from the publisher.
pub fn verify_evidence(
    evidence: &FaultEvidence,
    accused: &str,
) -> Vec<Result<String, SignedError>> {
    evidence
        .evidence
        .iter()
        .map(|signed| {
            let opened = signed::open(signed)?;
            if opened.signer != accused {
                return Err(SignedError::WrongSigner);
            }
            Ok(signed::context_type(signed).unwrap_or_default())
        })
        .collect()
}

/// Sign `proof` with the Ed25519 key of this `seed`. Gives the `Signed` and the `peer_id` of the
/// publisher. Set `pow_nonce` first: the signature covers it. For tests and tools.
pub fn sign_with_seed(
    proof: &ReputationProof,
    seed: &[u8; 32],
) -> Result<(Signed, String), String> {
    signed::sign_with_seed(proof, TYPE_NAME, vec![], seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use celaut_proto::celaut::{BytesKeyValue, Descriptor};

    fn proof(nonce: u64) -> ReputationProof {
        ReputationProof {
            ts: 1000,
            pow_nonce: nonce,
            opinions: vec![ReputationOpinion {
                amount: 5,
                positive: true,
                object: vec![1, 2, 3],
                ..Default::default()
            }],
        }
    }

    #[test]
    fn a_signed_proof_verifies_and_names_its_publisher() {
        let (signed, publisher) = sign_with_seed(&proof(0), &[3; 32]).unwrap();
        let read = verify(&signed).unwrap();
        assert_eq!(read.signer, publisher);
        assert_eq!(read.message, proof(0));
    }

    #[test]
    fn the_nonce_changes_the_work_and_the_signature_covers_it() {
        let (a, _) = sign_with_seed(&proof(1), &[3; 32]).unwrap();
        let (b, _) = sign_with_seed(&proof(2), &[3; 32]).unwrap();
        assert_ne!(pow_hash(&a), pow_hash(&b));
        // The body of `a` with the signature of `b` does not verify.
        let forged = Signed {
            body: a.body.clone(),
            signature: b.signature.clone(),
        };
        assert!(verify(&forged).is_err());
    }

    #[test]
    fn the_work_is_the_zero_bits_of_the_hash() {
        // Find a nonce that gives at least 8 bits: about 256 tries.
        let mut found = None;
        for nonce in 0..20_000u64 {
            let (s, _) = sign_with_seed(&proof(nonce), &[3; 32]).unwrap();
            if pow_bits(&s) >= 8 {
                found = Some(s);
                break;
            }
        }
        let signed = found.unwrap();
        assert_eq!(pow_hash(&signed)[0], 0);
    }

    #[test]
    fn the_evidence_of_a_fault_must_be_signed_by_the_accused_node() {
        let (inner, accused) = crate::offer::sign_with_seed(&Default::default(), &[4; 32]).unwrap();
        let evidence = FaultEvidence {
            reason: Some(Descriptor::default()),
            evidence: vec![inner.clone()],
        };
        let opinion = ReputationOpinion {
            content: evidence.encode_to_vec(),
            ..Default::default()
        };
        let read = fault_evidence(&opinion).unwrap();
        assert_eq!(
            verify_evidence(&read, &accused),
            vec![Ok("celaut.EstimatedCost".to_string())]
        );
        let other = "1".repeat(64);
        assert_eq!(
            verify_evidence(&read, &other),
            vec![Err(SignedError::WrongSigner)]
        );
    }

    #[test]
    fn a_contract_key_ignores_tags_prose_and_the_order_of_the_bibliography() {
        let entry = |tag: &str, formal: &[u8]| Descriptor {
            tags: vec![tag.into()],
            prose: tag.into(),
            formal: crate::formal::normalize([crate::formal::text(formal)]),
        };
        let contract = |tag: &str, ledger: u32, protocol: u32| Contract {
            ledger: Some(Descriptor {
                tags: vec![tag.into()],
                prose: tag.into(),
                formal: vec![crate::formal::reference(ledger)],
            }),
            protocol: Some(Descriptor {
                formal: vec![crate::formal::text(b"p="), crate::formal::reference(protocol)],
                ..Default::default()
            }),
            xattrs: vec![BytesKeyValue {
                key: "k".into(),
                value: Some(vec![1]),
            }],
        };
        let a = vec![entry("x", b"ledger"), entry("y", b"protocol")];
        let b = vec![entry("z", b"protocol"), entry("w", b"ledger")];
        let (ba, bb) = (Bibliography::new(&a).unwrap(), Bibliography::new(&b).unwrap());
        let key_a = canonical_contract_message(&contract("a", 0, 1), &ba).unwrap();
        assert_eq!(key_a, canonical_contract_message(&contract("b", 1, 0), &bb).unwrap());
        // Another ledger is another key, and a reference out of range has no key.
        assert_ne!(key_a, canonical_contract_message(&contract("a", 1, 1), &ba).unwrap());
        assert_eq!(canonical_contract_message(&contract("a", 7, 1), &ba), None);
    }
}
