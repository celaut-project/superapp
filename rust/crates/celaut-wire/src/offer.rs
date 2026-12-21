//! The signed price offer of a node (`EstimatedCost`).
//!
//! The answer of `GetServiceEstimatedCost` is a `Signed` `EstimatedCost`: the node that
//! answers sets the offer and signs it. The same `Signed` goes back to the node in
//! `Configuration.offer` when the caller wants the price and the terms of the offer at the
//! start. This module reads the `Signed` ([`crate::signed`]); it has no digest of its own: the
//! signature covers the bytes of the body.
//!
//! The terms of the offer are two lists of `Policy`: `conditions` bind the caller and `promises`
//! bind the node. This crate does not interpret them: it keeps them for the caller.

use celaut_proto::celaut::{EstimatedCost, Signed};

use crate::formal::Bibliography;
use crate::signed::{self, SignedError};

/// The full name of the type of the content, as the context of the `Signed` gives it.
pub const TYPE_NAME: &str = "celaut.EstimatedCost";

/// Read the offer in `signed`, and check that `peer_id` signed it. `peer_id` is the node of
/// the connection: 64 lowercase hex digits. An offer with no signature is never valid.
pub fn verify(signed: &Signed, peer_id: &str) -> Result<EstimatedCost, SignedError> {
    Ok(signed::verify::<EstimatedCost>(signed, TYPE_NAME, Some(peer_id))?.message)
}

/// [`verify`], with the formals of the terms in the flat form ([`crate::flat`]). The formals are read
/// through the bibliography of the `Signed`. An offer that breaks a rule of the contract is refused.
pub fn verify_flat(signed: &Signed, peer_id: &str) -> Result<EstimatedCost, SignedError> {
    let read = signed::verify::<EstimatedCost>(signed, TYPE_NAME, Some(peer_id))?;
    let bibliography =
        Bibliography::new(&read.bibliography).map_err(|e| SignedError::BadBibliography(e.to_string()))?;
    let mut offer = read.message;
    crate::flat::quote(&mut offer, &bibliography).map_err(|e| SignedError::BadBibliography(e.to_string()))?;
    Ok(offer)
}

/// `committed_until`: the time until which `peer_id` keeps the price of the offer, in unix
/// seconds, or 0. 0 when the offer promises nothing (`valid_until` is 0), and also when it
/// names a time but has no valid signature of `peer_id`.
pub fn committed_until(signed: &Signed, peer_id: &str) -> u64 {
    verify(signed, peer_id).map_or(0, |offer| offer.valid_until)
}

/// Sign `offer` with the Ed25519 key of this `seed`. Gives the `Signed` and the peer id of the
/// key. The app never signs an offer: this is for tests and tools.
pub fn sign_with_seed(offer: &EstimatedCost, seed: &[u8; 32]) -> Result<(Signed, String), String> {
    signed::sign_with_seed(offer, TYPE_NAME, vec![], seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use celaut_proto::celaut::Amount;

    fn offer(valid_until: u64) -> EstimatedCost {
        EstimatedCost {
            cost: Some(Amount { n: "100".into() }),
            valid_until,
            ..Default::default()
        }
    }

    #[test]
    fn a_signed_offer_verifies() {
        let (signed, peer) = sign_with_seed(&offer(500), &[1; 32]).unwrap();
        assert_eq!(verify(&signed, &peer).unwrap(), offer(500));
        assert_eq!(committed_until(&signed, &peer), 500);
    }

    #[test]
    fn the_time_of_an_offer_of_another_node_is_not_a_promise() {
        let (signed, _) = sign_with_seed(&offer(500), &[1; 32]).unwrap();
        let other = "0".repeat(64);
        assert_eq!(committed_until(&signed, &other), 0);
    }

    #[test]
    fn an_offer_with_no_signature_is_never_valid() {
        let (mut signed, peer) = sign_with_seed(&offer(500), &[1; 32]).unwrap();
        signed.signature.clear();
        assert_eq!(verify(&signed, &peer), Err(SignedError::NotSigned));
        assert_eq!(committed_until(&signed, &peer), 0);
    }

    #[test]
    fn an_offer_that_promises_nothing_has_no_time() {
        let (signed, peer) = sign_with_seed(&offer(0), &[1; 32]).unwrap();
        assert_eq!(committed_until(&signed, &peer), 0);
    }
}
