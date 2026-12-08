//! Authentication and exact-byte digest of FaultEvidence, not judgement of its reason.
//! nodo src/reputation_system/fault_proofs.py:digest and check; signed.py:verify.
use celaut_proto::celaut::FaultEvidence;
use prost::Message;
use crate::{hash, signed};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum EvidenceError {
    #[error("the fault evidence cannot be parsed")]
    NotParsed,
    #[error("the fault evidence has unknown fields or a noncanonical encoding; its digest cannot be verified")]
    NotCanonical,
    #[error("signed evidence {index} cannot be verified: {source}")]
    NotVerifiable { index: usize, source: signed::SignedError },
}

/// Canonical evidence and its authenticated digest. A valid signature is not by itself
/// proof that the named fault occurred; the reason's rules must be evaluated separately.
#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedEvidence {
    pub evidence: FaultEvidence,
    pub digest: String,
}

/// Read without losing unknown fields in a hash. Each Signed is verified on its original
/// body; never rebuild a bibliography, sort it, or borrow the outer proof's bibliography.
/// Writer-omitted bibliographies are valid; stripped ones yield NotVerifiable.
pub fn read_evidence(bytes: &[u8]) -> Result<VerifiedEvidence, EvidenceError> {
    let evidence = FaultEvidence::decode(bytes).map_err(|_| EvidenceError::NotParsed)?;
    // nodo fault_proofs.digest hashes canonical protobuf bytes; prost drops unknowns.
    if evidence.encode_to_vec() != bytes { return Err(EvidenceError::NotCanonical); }
    for (index, message) in evidence.evidence.iter().enumerate() {
        signed::open(message).map_err(|source| EvidenceError::NotVerifiable { index, source })?;
    }
    Ok(VerifiedEvidence { evidence, digest: hash::blake2b_256_hex(bytes) })
}
