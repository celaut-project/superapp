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
//! ed25519.descriptor` of nodo). Nodes compare a scheme by the structure of its formal, never by
//! its tags: a scheme in `Body.scheme` has reference parts, and the bibliography of the body holds
//! the descriptors that they name. This code rebuilds the authoring text of the scheme from the
//! bibliography and compares it with the formal of the file ([`ed25519_formal`]). Each id in the
//! text is the id of the bytes of the entry that it names, so a scheme that has the same text has
//! the same structure down to the last document. nodo `src/identity/signed.py` (`wrap_with`,
//! `verify`) writes `Body.signer` as the 32 raw public-key bytes and `Signed.signature` as the 64
//! raw signature bytes. The `peer_id` of the signer is the lowercase hex of those 32 bytes. A
//! message with another scheme is read as not signed.
//!
//! # The context (`Body.context`)
//!
//! The context must be the schema of the type that the caller needs, by structure
//! ([`crate::schema::is_schema_of`], nodo `src/identity/schemas.py:is_schema_of`); tags and prose
//! never decide its type.
//!
//! # The bibliography
//!
//! `Body.bibliography` holds the descriptors that the reference parts of the context, of the
//! scheme and of each `Descriptor` in the content name. A reader checks it before it uses the
//! body (normal form, each reference in range, no cycle). [`sign_with_seed`] writes the bibliography
//! as nodo does: the closure of the context and of the scheme, children first
//! ([`crate::catalog::Catalog::bibliography`]).

use celaut_proto::celaut::signed::Body;
use celaut_proto::celaut::{Descriptor, Hash, Signed};
use prost::Message;
use ring::signature::{Ed25519KeyPair, KeyPair, UnparsedPublicKey, ED25519};

use crate::catalog::Catalog;
use crate::formal::Bibliography;
use crate::hash;

/// The file of the scheme `ed25519` below `contract/descriptors/`.
const ED25519_FILE: &str = "signatures/schemes/ed25519.descriptor";

/// The formal of the scheme `ed25519`, as authoring text: the bytes of the descriptor of nodo after
/// the line `=== formal` (without the last newline). Each id in it is the id of a descriptor that
/// a bibliography holds. The text is empty if this crate lacks the file (a test checks it).
pub fn ed25519_formal() -> &'static [u8] {
    let catalog = Catalog::embedded();
    catalog
        .index_of_rel(ED25519_FILE)
        .and_then(|i| catalog.files().get(i))
        .map_or(&[][..], |file| &file.formal)
}

/// The length of the public key of the scheme, as nodo writes it in `Body.signer`.
const KEY_LEN: usize = 32;
/// The length of the signature of the scheme, as nodo writes it in `Signed.signature`.
const SIGNATURE_LEN: usize = 64;

/// The descriptor of the scheme `ed25519` in catalog form, as nodo writes it in `Body.scheme`
/// before it makes the bibliography: its references index [`Catalog::embedded`].
pub fn ed25519_scheme() -> Option<Descriptor> {
    Catalog::embedded().descriptor(ED25519_FILE)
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
    /// The bibliography of the body breaks a rule of the contract: a formal is not in normal form,
    /// a reference is out of range, or the references have a cycle.
    #[error("the bibliography of the body is not valid: {0}")]
    BadBibliography(String),
    /// The signer is not 32 raw public-key bytes (nodo `signed.verify`).
    #[error("the signer is not a public key")]
    BadSigner,
    /// The signature cannot verify over the bytes present. A body that has references and no
    /// bibliography is refused with this error, also if the writer signed it so: a reference needs
    /// its entry. If the bibliography was removed after the signing, the whole original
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

/// Check the body of `signed` and its signature, and give the bibliography of the body, checked.
/// `body` must be the decoded `signed.body`.
fn open_body<'a>(signed: &Signed, body: &'a Body) -> Result<Bibliography<'a>, SignedError> {
    let scheme = body.scheme.as_ref().ok_or(SignedError::EmptyScheme)?;
    if scheme.parts.is_empty() {
        return Err(SignedError::EmptyScheme);
    }
    let bibliography =
        Bibliography::new(&body.bibliography).map_err(|e| SignedError::BadBibliography(e.to_string()))?;
    // A reference of the scheme that no entry answers: the bibliography that the body needs is not
    // there. If it was taken out after the signing, the signature did not cover these bytes.
    if matches!(bibliography.check_place(&scheme.parts), Err(crate::formal::FormalError::OutOfRange { .. })) {
        return Err(SignedError::BadSignature);
    }
    let is_ed25519 = crate::schema::known_scheme().is_some_and(|known| known.is_equal(&bibliography, &scheme.parts));
    if !is_ed25519 {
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
    Ok(bibliography)
}

fn decode_body(signed: &Signed) -> Result<Body, SignedError> {
    if signed.signature.is_empty() {
        return Err(SignedError::NotSigned);
    }
    Body::decode(signed.body.as_slice()).map_err(|e| SignedError::BadBody(e.to_string()))
}

/// Check the signature of `signed` and give its body and its signer. It does not check the
/// context: use [`verify`] for that.
///
/// nodo `src/identity/signed.py`: `verify`: `Body.signer` is 32 raw bytes and
/// `Signed.signature` is 64 raw bytes. The `peer_id` is the lowercase hex of the signer.
pub fn open(signed: &Signed) -> Result<Opened, SignedError> {
    let body = decode_body(signed)?;
    open_body(signed, &body)?;
    Ok(Opened {
        signer: hex::encode(&body.signer),
        body,
    })
}

/// True if `context`, in the bibliography `bibliography` of its artifact, is the schema of
/// `type_name` (nodo `src/identity/schemas.py:is_schema_of`): the structure.
pub fn context_is(context: &Descriptor, bibliography: &[Descriptor], type_name: &str) -> bool {
    Bibliography::new(bibliography)
        .is_ok_and(|bibliography| crate::schema::is_schema_of(Some(context), &bibliography, type_name))
}

/// [`open`], then check that the context is `type_name` and read the content as `M`.
/// `expected_signer`, if given, is the `peer_id` that must have signed.
///
/// Difference from nodo `open_signed` (`src/identity/signed.py`): nodo also validates each descriptor
/// in the content (for example `Peer.rates`) with `formal_parts.validate`, and refuses the whole
/// message if one has a reference out of range or is not in normal form. This function checks the
/// bibliography, the context and the scheme only. This is a decision: the content has many types,
/// and a reader here uses a descriptor only through `local_hash`, which fails on a bad descriptor
/// (the reader then skips the entry). The test `a_bad_descriptor_in_the_content_is_skipped_not_refused`
/// records this.
pub fn verify<M: Message + Default>(
    signed: &Signed,
    type_name: &str,
    expected_signer: Option<&str>,
) -> Result<Verified<M>, SignedError> {
    let mut body = decode_body(signed)?;
    let bibliography = open_body(signed, &body)?;
    let signer = hex::encode(&body.signer);
    if let Some(expected) = expected_signer {
        if expected != signer {
            return Err(SignedError::WrongSigner);
        }
    }
    let context = body.context.clone().unwrap_or_default();
    if !crate::schema::is_schema_of(Some(&context), &bibliography, type_name) {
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
        bibliography: std::mem::take(&mut body.bibliography),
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
    let context = body.context?;
    let bibliography = Bibliography::new(&body.bibliography).ok()?;
    // A schema names its types in the line `type=`; the first one is the root of its component.
    let text = bibliography.authoring(&context.parts).ok()?;
    let name = crate::schema::formal_value(&text, "type")?.split(',').next()?;
    crate::schema::is_schema_of(Some(&context), &bibliography, name).then(|| name.to_string())
}

/// The id of a signed message: the hash of the bytes of its `Signed`, with the algorithm of
/// `type_bytes`. A balance movement names the receipt of a start with it
/// (`<type hex>:<value hex>`, [`hash::id`]).
pub fn signed_hash(signed: &Signed, type_bytes: &[u8]) -> Option<Hash> {
    hash::compute(type_bytes, &signed.encode_to_vec())
}

/// Sign `message` as the type `type_name` with the Ed25519 key of this `seed`, as a node
/// does. Gives the `Signed` and the `peer_id` of the key. The app signs only the binding of a
/// client to a peer; the rest is for tests and tools.
///
/// The body holds the context (the schema of the type), the scheme and the bibliography that
/// they need: the same bytes that nodo `signed.wrap_with` writes for the same message and key.
/// `content_bibliography` is for the descriptors in the content: its entries go after the entries
/// of the context and of the scheme, in the order that you give. A reference in the content
/// is an index into the whole bibliography, so the first of these entries is at the index
/// [`schema_bibliography_len`] of the type. Give `vec![]` for a content with no reference.
pub fn sign_with_seed<M: Message>(
    message: &M,
    type_name: &str,
    content_bibliography: Vec<Descriptor>,
    seed: &[u8; 32],
) -> Result<(Signed, String), String> {
    sign_bytes_with_seed(message.encode_to_vec(), type_name, content_bibliography, seed)
}

/// [`sign_with_seed`] for a content that is already bytes: a test can sign bytes that have a field that this
/// code does not know.
pub fn sign_bytes_with_seed(
    content: Vec<u8>,
    type_name: &str,
    content_bibliography: Vec<Descriptor>,
    seed: &[u8; 32],
) -> Result<(Signed, String), String> {
    let pair = Ed25519KeyPair::from_seed_unchecked(seed).map_err(|e| e.to_string())?;
    let peer_id = hex::encode(pair.public_key().as_ref());
    let (context, scheme, mut bibliography) = context_and_scheme(type_name)?;
    bibliography.extend(content_bibliography);
    let body = Body {
        context: Some(context),
        signer: pair.public_key().as_ref().to_vec(),
        scheme: Some(scheme),
        content,
        bibliography,
    }
    .encode_to_vec();
    let signature = pair.sign(&body).as_ref().to_vec();
    Ok((Signed { body, signature }, peer_id))
}

/// The context, the scheme and the bibliography of a body of `type_name`, as nodo writes them.
fn context_and_scheme(type_name: &str) -> Result<(Descriptor, Descriptor, Vec<Descriptor>), String> {
    let catalog = Catalog::embedded();
    let (context, scheme, bibliography) = body_parts(catalog, type_name, Vec::new())?;
    Ok((context, scheme, bibliography))
}

/// The context, the scheme and the bibliography of a body of `type_name`, with the descriptors of the
/// content that `places` gives, in catalog form: the bibliography holds what the context, the scheme and these
/// places reach, once each, children first (nodo `signed.body_for`). The references of the places become
/// indexes into the bibliography.
fn body_parts(
    catalog: &Catalog,
    type_name: &str,
    places: Vec<&mut Vec<celaut_proto::celaut::descriptor::Part>>,
) -> Result<(Descriptor, Descriptor, Vec<Descriptor>), String> {
    let form = crate::schema::schema_in(catalog, type_name).ok_or("unknown schema type")?;
    let mut context = form.context;
    let mut scheme = catalog.descriptor(ED25519_FILE).ok_or("no scheme ed25519")?;
    let bibliography = {
        let mut all: Vec<&mut Vec<celaut_proto::celaut::descriptor::Part>> = Vec::new();
        all.push(&mut context.parts);
        all.push(&mut scheme.parts);
        for place in places {
            all.push(place);
        }
        catalog.bibliography(&mut all, &form.extras).map_err(|e| e.to_string())?
    };
    Ok((context, scheme, bibliography))
}

/// Sign a message whose content holds descriptors, as nodo `signed.wrap_with` does. `catalog` has the files
/// that the descriptors name ([`Catalog::with_directories`]). `places` gives the formal of each descriptor of
/// the message, in catalog form (a reference is the index of a file of `catalog`): this function writes the
/// indexes of the bibliography into them, then it encodes the message. For tests and tools.
pub fn sign_with_places<M: Message>(
    catalog: &Catalog,
    message: &mut M,
    places: fn(&mut M) -> Vec<&mut Vec<celaut_proto::celaut::descriptor::Part>>,
    type_name: &str,
    seed: &[u8; 32],
) -> Result<(Signed, String), String> {
    let pair = Ed25519KeyPair::from_seed_unchecked(seed).map_err(|e| e.to_string())?;
    let (context, scheme, bibliography) = body_parts(catalog, type_name, places(message))?;
    let body = Body {
        context: Some(context),
        signer: pair.public_key().as_ref().to_vec(),
        scheme: Some(scheme),
        content: message.encode_to_vec(),
        bibliography,
    }
    .encode_to_vec();
    let signature = pair.sign(&body).as_ref().to_vec();
    Ok((Signed { body, signature }, hex::encode(pair.public_key().as_ref())))
}

/// The number of entries that the bibliography of a body of `type_name` has before the entries of
/// the content ([`sign_with_seed`]).
pub fn schema_bibliography_len(type_name: &str) -> Option<usize> {
    context_and_scheme(type_name).ok().map(|(_, _, bibliography)| bibliography.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use celaut_proto::celaut::Amount;

    const SEED: [u8; 32] = [7; 32];
    const TYPE: &str = "celaut.Amount";

    fn amount() -> Amount {
        Amount { n: "5".into() }
    }

    fn sign(seed: &[u8; 32]) -> (Signed, String) {
        sign_with_seed(&amount(), TYPE, vec![], seed).unwrap()
    }

    #[test]
    fn the_formal_of_the_scheme_is_the_file_of_nodo() {
        // The id that `descriptor_file.file_id` of nodo ad575e89 gives to
        // `signatures/schemes/ed25519.descriptor`.
        assert_eq!(
            crate::formal::authoring_id(ed25519_formal()),
            "0e5751c026e543b2e8ab2eb06099daa1d1e5df47778f7787faab45cdf12fe3a8:663c2b95028dd326cfb14ffa9e6194b28b858e7bbc0ee5671a1587d64bdf79cc"
        );
    }

    #[test]
    fn a_bad_descriptor_in_the_content_is_skipped_not_refused() {
        use celaut_proto::celaut::{descriptor::part::Part, descriptor::Part as FormalPart, Peer, Rate};
        // A rate whose formal names an entry that the bibliography does not have.
        let bad = Descriptor {
            parts: vec![FormalPart { part: Some(Part::Ref(9999)) }],
            ..Default::default()
        };
        let rate = Rate { descriptor: Some(bad.clone()), ..Default::default() };
        let peer = Peer { rates: vec![rate], ..Default::default() };
        let (signed, id) = sign_with_seed(&peer, "celaut.Peer", vec![], &SEED).unwrap();
        // Nodo refuses this Peer. This code reads it, and the descriptor cannot give a hash.
        let read = verify::<Peer>(&signed, "celaut.Peer", Some(&id)).unwrap();
        let bibliography = Bibliography::new(&read.bibliography).unwrap();
        assert!(bibliography.local_hash(&bad.parts).is_err());
    }

    #[test]
    fn a_signed_message_verifies_and_reads() {
        let (signed, peer_id) = sign(&SEED);
        let read = verify::<Amount>(&signed, TYPE, Some(&peer_id)).unwrap();
        assert_eq!(read.message, amount());
        assert_eq!(read.signer, peer_id);
        assert_eq!(context_type(&signed).as_deref(), Some(TYPE));
        assert!(context_is(&read.context, &read.bibliography, TYPE));
        assert!(!context_is(&read.context, &read.bibliography, "celaut.Peer"));
        // The bibliography is the closure of the context and of the scheme.
        assert_eq!(Some(read.bibliography.len()), schema_bibliography_len(TYPE));
        assert!(Bibliography::new(&read.bibliography).is_ok());
    }

    #[test]
    fn the_scheme_has_the_structure_of_the_file_in_any_order_of_the_bibliography() {
        // A writer chooses the order of the bibliography: the same descriptors in the reverse
        // order are the same scheme, and the check reads them. The bytes are not the signed ones, so
        // only the structure is tested here.
        let (signed, _) = sign(&SEED);
        let mut body = Body::decode(signed.body.as_slice()).unwrap();
        let last = u32::try_from(body.bibliography.len() - 1).unwrap();
        let remap = |parts: &mut Vec<celaut_proto::celaut::descriptor::Part>| {
            for part in parts {
                if let Some(celaut_proto::celaut::descriptor::part::Part::Ref(r)) = &mut part.part {
                    *r = last - *r;
                }
            }
        };
        body.bibliography.reverse();
        for entry in &mut body.bibliography {
            remap(&mut entry.parts);
        }
        remap(&mut body.scheme.as_mut().unwrap().parts);
        remap(&mut body.context.as_mut().unwrap().parts);
        let bibliography = Bibliography::new(&body.bibliography).unwrap();
        let scheme = crate::schema::known_scheme().unwrap();
        assert!(scheme.is_equal(&bibliography, &body.scheme.as_ref().unwrap().parts));
        assert!(crate::schema::is_schema_of(body.context.as_ref(), &bibliography, TYPE));
    }

    #[test]
    fn a_message_with_no_signature_is_not_signed() {
        let (mut signed, _) = sign(&SEED);
        signed.signature.clear();
        assert_eq!(open(&signed), Err(SignedError::NotSigned));
    }

    #[test]
    fn a_changed_byte_of_the_body_breaks_the_signature() {
        let (mut signed, _) = sign(&SEED);
        let last = signed.body.len() - 1;
        signed.body[last] ^= 1;
        assert!(matches!(
            open(&signed),
            Err(SignedError::BadSignature
                | SignedError::BadBody(_)
                | SignedError::BadSigner
                | SignedError::UnknownScheme
                | SignedError::BadBibliography(_))
        ));
    }

    #[test]
    fn the_signature_is_over_the_bytes_that_came() {
        // The same body with its fields in another order is the same message, but it is not
        // the bytes that were signed: the signature does not cover it.
        let (signed, _) = sign(&SEED);
        let body = Body::decode(signed.body.as_slice()).unwrap();
        let mut reordered = Vec::new();
        // Field 4 (content) first, then the rest.
        prost::encoding::bytes::encode(4, &body.content, &mut reordered);
        prost::encoding::message::encode(1, body.context.as_ref().unwrap(), &mut reordered);
        prost::encoding::bytes::encode(2, &body.signer, &mut reordered);
        prost::encoding::message::encode(3, body.scheme.as_ref().unwrap(), &mut reordered);
        prost::encoding::message::encode_repeated(5, &body.bibliography, &mut reordered);
        assert_ne!(reordered, signed.body);
        let forged = Signed {
            body: reordered,
            signature: signed.signature.clone(),
        };
        assert_eq!(open(&forged), Err(SignedError::BadSignature));
    }

    #[test]
    fn another_signer_is_refused() {
        let (signed, _) = sign(&SEED);
        let other = hex::encode(
            Ed25519KeyPair::from_seed_unchecked(&[9; 32])
                .unwrap()
                .public_key()
                .as_ref(),
        );
        assert_eq!(
            verify::<Amount>(&signed, TYPE, Some(&other)).unwrap_err(),
            SignedError::WrongSigner
        );
    }

    #[test]
    fn another_type_of_context_is_refused() {
        let (signed, _) = sign(&SEED);
        assert!(matches!(
            verify::<Amount>(&signed, "celaut.Peer", None),
            Err(SignedError::WrongContext { .. })
        ));
    }

    #[test]
    fn a_context_with_the_text_of_the_schema_and_no_structure_is_refused() {
        // The authoring text of the schema as one text part has the ids as text. It is the same
        // text and not the same structure (`FormalPart`: text and reference are not equal).
        let (signed, _) = sign(&SEED);
        let mut body = Body::decode(signed.body.as_slice()).unwrap();
        let bibliography = Bibliography::new(&body.bibliography).unwrap();
        let text = bibliography.authoring(&body.context.as_ref().unwrap().parts).unwrap();
        body.context = Some(Descriptor {
            parts: crate::formal::normalize([crate::formal::text(&text)]),
        });
        let body_bytes = body.encode_to_vec();
        let pair = Ed25519KeyPair::from_seed_unchecked(&SEED).unwrap();
        let resigned = Signed { signature: pair.sign(&body_bytes).as_ref().to_vec(), body: body_bytes };
        assert!(matches!(
            verify::<Amount>(&resigned, TYPE, None),
            Err(SignedError::WrongContext { .. })
        ));
    }

    #[test]
    fn a_scheme_that_this_code_does_not_verify_is_refused() {
        let (signed, _) = sign(&SEED);
        let mut body = Body::decode(signed.body.as_slice()).unwrap();
        body.scheme = Some(Descriptor {
            parts: crate::formal::normalize([crate::formal::text(b"name=other")]),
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
    fn a_bibliography_that_breaks_a_rule_is_refused() {
        let (signed, _) = sign(&SEED);
        let mut body = Body::decode(signed.body.as_slice()).unwrap();
        // A cycle: the last entry names itself.
        let last = u32::try_from(body.bibliography.len() - 1).unwrap();
        body.bibliography.push(Descriptor {
            parts: vec![crate::formal::text(b"x="), crate::formal::reference(last + 1)],
            ..Default::default()
        });
        let forged = Signed { body: body.encode_to_vec(), signature: signed.signature.clone() };
        assert!(matches!(open(&forged), Err(SignedError::BadBibliography(_))));
        // A reference out of range, in an entry.
        body.bibliography.pop();
        body.bibliography.push(Descriptor {
            parts: vec![crate::formal::reference(1000)],
            ..Default::default()
        });
        let forged = Signed { body: body.encode_to_vec(), signature: signed.signature };
        assert!(matches!(open(&forged), Err(SignedError::BadBibliography(_))));
    }

    #[test]
    fn the_hash_of_a_signed_is_of_its_bytes() {
        let (signed, _) = sign(&SEED);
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
        let (signed, peer_id) = sign(&SEED);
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
