//! `celaut.Signed`: the one form of every message that a party signs.
//!
//! A `Peer`, an offer (`EstimatedCost`), a `BalanceStatement`, an execution receipt
//! (`StartReceipt`, `TunnelCheckpoint`), a `ReputationProof`, an entry of the chat of a node and
//! the binding of a client to a peer all travel as a `Signed`: `body` (a serialized
//! `Signed.Body`: the exact bytes that the signer signed) and `signature`. Nothing else is
//! signed in this contract. Before the redesign of `celaut.proto` each message had its own
//! canonical text and its own digest; none of that exists now.
//!
//! # What this module checks
//!
//! [`open`] decodes the body, checks that the scheme is one that this code verifies, and
//! verifies the signature on the bytes of `body` **as they came**, never on a second
//! serialization of them. [`verify`] also reads the content as the message that the caller
//! needs, and refuses a `context` that is not that type.
//!
//! # The scheme
//!
//! The only scheme that this code verifies is `ed25519` (`descriptors/signatures/schemes/
//! ed25519.descriptor` of nodo): nodes compare a scheme by the exact bytes of its `formal`
//! ([`ED25519_FORMAL`]). nodo `src/identity/signed.py` (`wrap_with`, `verify`) writes
//! `Body.signer` as the 32 raw public-key bytes and `Signed.signature` as the 64 raw
//! signature bytes. The `peer_id` of the signer is the lowercase hex of those 32 bytes.
//! A message with another scheme is read as not signed.
//!
//! # The context (`Body.context`)
//!
//! The context must match the exact schema formal calculated by nodo
//! src/identity/schemas.py:is_schema_of; tags and prose never decide its type.

use celaut_proto::celaut::signed::Body;
use celaut_proto::celaut::{Descriptor, Hash, Signed};
use prost::Message;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};

use crate::hash;

/// The `formal` of the scheme `ed25519`, the bytes of the descriptor of nodo after the line
/// `=== formal` (without the last newline). Its id, with Blake2b-256, is
/// `3acd227dd3bc61fc3040bb7d7b83a1e5423c7d47840f1bef4be197ef0438636f`.
pub const ED25519_FORMAL: &str = "algorithm=eddsa\nclass=0e5751c026e543b2e8ab2eb06099daa1d1e5df47778f7787faab45cdf12fe3a8:121c3e44a07cef79838e8b6282c385d2474dae7238022e9eff63f6f2e419db9d\ncontext=none\ncurve=edwards25519\nmessage=as-given\nname=ed25519\nprehash=none\nprivate_key_bytes=32\npublic_key_bytes=32\npublic_key_encoding=hex-lowercase\nsignature_bytes=64\nsignature_encoding=hex-lowercase\nsignature_layout=R||S\nspec=RFC8032\nvariant=pure\nverification=RFC8032-5.1.7";

/// The length of the public key of the scheme, as nodo writes it in `Body.signer`.
const KEY_LEN: usize = 32;
/// The length of the signature of the scheme, as nodo writes it in `Signed.signature`.
const SIGNATURE_LEN: usize = 64;

/// The descriptor of the scheme `ed25519`, as a signer writes it in `Body.scheme` (no prose).
pub fn ed25519_scheme() -> Descriptor {
    Descriptor {
        tags: vec!["ed25519".to_string()],
        prose: String::new(),
        formal: crate::formal_stub::from_text(ED25519_FORMAL.as_bytes()),
    }
}

/// Why a `Signed` is not a valid signed message.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignedError {
    /// The signature is empty: the message is not signed.
    #[error("the message is not signed (empty signature)")]
    NotSigned,
    /// The `body` does not decode as a `Signed.Body`.
    #[error("the body does not decode: {0}")]
    BadBody(String),
    /// The scheme has an empty formal.
    #[error("the scheme has an empty formal")]
    EmptyScheme,
    /// The scheme is not one that this code verifies.
    #[error("the signature scheme is not the ed25519 scheme that this code verifies")]
    UnknownScheme,
    /// The signer is not 32 raw public-key bytes (nodo `signed.verify`).
    #[error("the signer is not a public key")]
    BadSigner,
    /// The signature cannot verify over the bytes present. A bibliography omitted by
    /// the writer before signing is valid. If removed afterwards, the whole original
    /// bibliography is required; without it neither the signed body nor its hash verifies.
    #[error("the signature does not verify over this body; if its bibliography was removed after signing, the whole original bibliography is required")]
    BadSignature,
    /// The context is not the type that the place needs.
    #[error("the context is not {expected}")]
    WrongContext {
        /// The full name of the type that was needed.
        expected: String,
    },
    /// The content does not decode as the type of the context.
    #[error("the content does not decode as {type_name}: {reason}")]
    BadContent {
        /// The full name of the type.
        type_name: String,
        /// Why.
        reason: String,
    },
    /// The signer is not the node that was expected.
    #[error("the signer is not the expected node")]
    WrongSigner,
}

/// A `Signed` whose signature verified.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    /// The body that the signer signed.
    pub body: Body,
    /// The `peer_id` of the signer: 64 lowercase hex characters.
    pub signer: String,
}

/// A signed message that was read as the type that the caller needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Verified<M> {
    /// The content.
    pub message: M,
    /// The `peer_id` of the signer.
    pub signer: String,
    /// The context of the body, as the signer wrote it.
    pub context: Descriptor,
    /// The bibliography of the body: descriptors that the formals of the context, of the scheme
    /// and of the content name by their ids.
    pub bibliography: Vec<Descriptor>,
}

/// Check the signature of `signed` and give its body and its signer. It does not check the
/// context: use [`verify`] for that.
///
/// nodo `src/identity/signed.py`: `verify`: `Body.signer` is 32 raw bytes and
/// `Signed.signature` is 64 raw bytes. The `peer_id` is the lowercase hex of the signer.
pub fn open(signed: &Signed) -> Result<Opened, SignedError> {
    if signed.signature.is_empty() {
        return Err(SignedError::NotSigned);
    }
    let body =
        Body::decode(signed.body.as_slice()).map_err(|e| SignedError::BadBody(e.to_string()))?;
    let scheme = body.scheme.as_ref().ok_or(SignedError::EmptyScheme)?;
    if scheme.formal.is_empty() {
        return Err(SignedError::EmptyScheme);
    }
    if crate::formal_stub::text_bytes(&scheme.formal) != ED25519_FORMAL.as_bytes() {
        return Err(SignedError::UnknownScheme);
    }
    if body.signer.len() != KEY_LEN {
        return Err(SignedError::BadSigner);
    }
    if signed.signature.len() != SIGNATURE_LEN {
        return Err(SignedError::BadSignature);
    }
    // The signature is over the bytes of `body` as they came.
    UnparsedPublicKey::new(&ED25519, &body.signer)
        .verify(&signed.body, &signed.signature)
        .map_err(|_| SignedError::BadSignature)?;
    Ok(Opened {
        body: body.clone(),
        signer: hex::encode(&body.signer),
    })
}

/// nodo src/identity/schemas.py:is_schema_of: compare the exact formal, not tags.
pub fn context_is(context: &Descriptor, type_name: &str) -> bool {
    crate::schema::is_schema_of(Some(context), type_name)
}

/// [`open`], then check that the context is `type_name` and read the content as `M`.
/// `expected_signer`, if given, is the `peer_id` that must have signed.
pub fn verify<M: Message + Default>(
    signed: &Signed,
    type_name: &str,
    expected_signer: Option<&str>,
) -> Result<Verified<M>, SignedError> {
    let Opened { body, signer } = open(signed)?;
    if let Some(expected) = expected_signer {
        if expected != signer {
            return Err(SignedError::WrongSigner);
        }
    }
    let context = body.context.clone().unwrap_or_default();
    if !context_is(&context, type_name) {
        return Err(SignedError::WrongContext {
            expected: type_name.to_string(),
        });
    }
    let message = M::decode(body.content.as_slice()).map_err(|e| SignedError::BadContent {
        type_name: type_name.to_string(),
        reason: e.to_string(),
    })?;
    Ok(Verified {
        message,
        signer,
        context,
        bibliography: body.bibliography,
    })
}

/// Hash only an authenticated body, preserving all bytes including its bibliography.
/// nodo src/identity/execution_receipt.py:receipt_digest hashes Signed.body with Blake2b-256.
/// The typed BadSignature outcome also covers a bibliography stripped after signing;
/// there is no reliable way to distinguish that from other missing or altered body bytes.
pub fn verified_body_digest(signed: &Signed) -> Result<String, SignedError> {
    open(signed)?;
    Ok(hash::blake2b_256_hex(&signed.body))
}

/// The type name in the context of `signed`, if its body decodes. It does not check the
/// signature: a reader of a message of unknown type (for example the evidence of a fault) uses
/// it to choose what to read, and then calls [`verify`].
pub fn context_type(signed: &Signed) -> Option<String> {
    let body = Body::decode(signed.body.as_slice()).ok()?;
    body.context?
        .tags
        .into_iter()
        .find(|t| t.starts_with("celaut"))
}

/// The id of a signed message: the hash of the bytes of its `Signed`, with the algorithm of
/// `type_bytes`. A balance movement names the receipt of a start with it
/// (`<type hex>:<value hex>`, [`hash::id`]).
pub fn signed_hash(signed: &Signed, type_bytes: &[u8]) -> Option<Hash> {
    hash::compute(type_bytes, &signed.encode_to_vec())
}

/// Sign `message` as the type `type_name` with the Ed25519 key of this `seed`, as a node
/// does. Gives the `Signed` and the `peer_id` of the key. The app never signs a message of a
/// node: this is for tests and tools. `bibliography` goes in the body.
pub fn sign_with_seed<M: Message>(
    message: &M,
    type_name: &str,
    bibliography: Vec<Descriptor>,
    seed: &[u8; 32],
) -> Result<(Signed, String), String> {
    let pair = Ed25519KeyPair::from_seed_unchecked(seed).map_err(|e| e.to_string())?;
    let peer_id = hex::encode(pair.public_key().as_ref());
    let body = Body {
        context: Some(crate::schema::schema(type_name).ok_or("unknown schema type")?),
        signer: pair.public_key().as_ref().to_vec(),
        scheme: Some(ed25519_scheme()),
        content: message.encode_to_vec(),
        bibliography,
    }
    .encode_to_vec();
    let signature = pair.sign(&body).as_ref().to_vec();
    Ok((Signed { body, signature }, peer_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use celaut_proto::celaut::Ack;

    const SEED: [u8; 32] = [7; 32];

    fn ack() -> Ack {
        Ack {
            accepted: true,
            reason: "ok".into(),
        }
    }

    #[test]
    fn the_formal_has_the_id_of_the_descriptor_of_nodo() {
        assert_eq!(
            hex::encode(hash::Algorithm::Blake2b256.digest(ED25519_FORMAL.as_bytes())),
            "3acd227dd3bc61fc3040bb7d7b83a1e5423c7d47840f1bef4be197ef0438636f"
        );
    }

    #[test]
    fn a_signed_message_verifies_and_reads() {
        let (signed, peer_id) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        let read = verify::<Ack>(&signed, "celaut.Ack", Some(&peer_id)).unwrap();
        assert_eq!(read.message, ack());
        assert_eq!(read.signer, peer_id);
        assert_eq!(context_type(&signed).as_deref(), Some("celaut.Ack"));
    }

    #[test]
    fn a_message_with_no_signature_is_not_signed() {
        let (mut signed, _) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        signed.signature.clear();
        assert_eq!(open(&signed), Err(SignedError::NotSigned));
    }

    #[test]
    fn a_changed_byte_of_the_body_breaks_the_signature() {
        let (mut signed, _) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        let last = signed.body.len() - 1;
        signed.body[last] ^= 1;
        assert!(matches!(
            open(&signed),
            Err(SignedError::BadSignature | SignedError::BadBody(_) | SignedError::BadSigner)
        ));
    }

    #[test]
    fn the_signature_is_over_the_bytes_that_came() {
        // The same body with its fields in another order is the same message, but it is not
        // the bytes that were signed: the signature does not cover it.
        let (signed, _) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        let body = Body::decode(signed.body.as_slice()).unwrap();
        let mut reordered = Vec::new();
        // Field 4 (content) first, then the rest.
        prost::encoding::bytes::encode(4, &body.content, &mut reordered);
        prost::encoding::message::encode(1, body.context.as_ref().unwrap(), &mut reordered);
        prost::encoding::bytes::encode(2, &body.signer, &mut reordered);
        prost::encoding::message::encode(3, body.scheme.as_ref().unwrap(), &mut reordered);
        assert_ne!(reordered, signed.body);
        let forged = Signed {
            body: reordered,
            signature: signed.signature.clone(),
        };
        assert_eq!(open(&forged), Err(SignedError::BadSignature));
    }

    #[test]
    fn another_signer_is_refused() {
        let (signed, _) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        let other = hex::encode(
            Ed25519KeyPair::from_seed_unchecked(&[9; 32])
                .unwrap()
                .public_key()
                .as_ref(),
        );
        assert_eq!(
            verify::<Ack>(&signed, "celaut.Ack", Some(&other)).unwrap_err(),
            SignedError::WrongSigner
        );
    }

    #[test]
    fn another_type_of_context_is_refused() {
        let (signed, _) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        assert!(matches!(
            verify::<Ack>(&signed, "celaut.Peer", None),
            Err(SignedError::WrongContext { .. })
        ));
    }

    #[test]
    fn a_scheme_that_this_code_does_not_verify_is_refused() {
        let (signed, _) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        let mut body = Body::decode(signed.body.as_slice()).unwrap();
        body.scheme = Some(Descriptor {
            tags: vec!["ed25519".into()],
            prose: String::new(),
            formal: crate::formal_stub::from_text(b"name=other"),
        });
        let forged = Signed {
            body: body.encode_to_vec(),
            signature: signed.signature.clone(),
        };
        assert_eq!(open(&forged), Err(SignedError::UnknownScheme));
        body.scheme = Some(Descriptor::default());
        let forged = Signed {
            body: body.encode_to_vec(),
            signature: signed.signature,
        };
        assert_eq!(open(&forged), Err(SignedError::EmptyScheme));
    }

    #[test]
    fn the_hash_of_a_signed_is_of_its_bytes() {
        let (signed, _) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        let t = hash::Algorithm::Blake2b256.type_bytes();
        let h = signed_hash(&signed, &t).unwrap();
        assert_eq!(
            h.value,
            hash::Algorithm::Blake2b256.digest(&signed.encode_to_vec())
        );
        assert_eq!(signed_hash(&signed, &[1]), None);
    }

    #[test]
    fn nodo_writes_raw_signer_and_signature() {
        // nodo `signed.wrap_with` / `verify`: 32 raw + 64 raw. Hex in those fields is refused.
        let (signed, peer_id) = sign_with_seed(&ack(), "celaut.Ack", vec![], &SEED).unwrap();
        let body = Body::decode(signed.body.as_slice()).unwrap();
        assert_eq!(body.signer.len(), 32);
        assert_eq!(signed.signature.len(), 64);
        assert_eq!(hex::encode(&body.signer), peer_id);
        let hexed = Signed {
            body: signed.body.clone(),
            signature: hex::encode(&signed.signature).into_bytes(),
        };
        assert_eq!(open(&hexed), Err(SignedError::BadSignature));
        let mut hex_signer = body.clone();
        hex_signer.signer = peer_id.clone().into_bytes();
        let hexed = Signed {
            body: hex_signer.encode_to_vec(),
            signature: signed.signature.clone(),
        };
        assert_eq!(open(&hexed), Err(SignedError::BadSigner));
    }
}
