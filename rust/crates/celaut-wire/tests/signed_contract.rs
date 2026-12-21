//! A `Signed` as nodo ad575e89 writes it (`Signed.Body.bibliography`): the vectors of
//! `tests/data/signed_vectors.json` (`gen_signed_vectors.py`, run in the python of nodo).
//!
//! The same content and the same key must give the same bytes. A body is the context, the scheme,
//! and the bibliography that they need, in the order of nodo.

use celaut_proto::celaut::signed::Body;
use celaut_proto::celaut::{
    Amount, BalanceStatement, Client, EstimatedCost, Peer, ReputationProof, StartReceipt, TunnelCheckpoint,
};
use celaut_proto::celaut::{chat::ChatEntry, observe::ObserveCheckpoint};
use celaut_wire::formal::{self, Bibliography};
use celaut_wire::signed::{self, sign_with_seed};
use prost::Message;
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("data/signed_vectors.json")).unwrap()
}

fn seed() -> [u8; 32] {
    hex::decode(vectors()["seed"].as_str().unwrap()).unwrap().try_into().unwrap()
}

fn blake2b(data: &[u8]) -> String {
    formal::digest_hex(data)
}

/// Sign the content `hex` of the type `name` with the key of the vector.
fn sign(name: &str, content: &[u8]) -> celaut_proto::celaut::Signed {
    fn go<M: Message + Default>(name: &str, content: &[u8]) -> celaut_proto::celaut::Signed {
        let message = M::decode(content).unwrap();
        sign_with_seed(&message, name, vec![], &seed()).unwrap().0
    }
    match name {
        "celaut.Amount" => go::<Amount>(name, content),
        "celaut.BalanceStatement" => go::<BalanceStatement>(name, content),
        "celaut.Client" => go::<Client>(name, content),
        "celaut.EstimatedCost" => go::<EstimatedCost>(name, content),
        "celaut.Peer" => go::<Peer>(name, content),
        "celaut.ReputationProof" => go::<ReputationProof>(name, content),
        "celaut.StartReceipt" => go::<StartReceipt>(name, content),
        "celaut.TunnelCheckpoint" => go::<TunnelCheckpoint>(name, content),
        "celaut.chat.ChatEntry" => go::<ChatEntry>(name, content),
        "celaut.observe.ObserveCheckpoint" => go::<ObserveCheckpoint>(name, content),
        other => panic!("no type {other} in this test"),
    }
}

#[test]
fn every_type_gives_the_bytes_of_nodo() {
    let v = vectors();
    let types = v["types"].as_object().unwrap();
    assert!(types.len() >= 10);
    for (name, case) in types {
        let content = hex::decode(case["content"].as_str().unwrap()).unwrap();
        let signed = sign(name, &content);
        let body = Body::decode(signed.body.as_slice()).unwrap();
        assert_eq!(body.bibliography.len() as u64, case["entries"].as_u64().unwrap(), "{name}: entries");
        assert_eq!(blake2b(&signed.body), case["body_blake2b"], "{name}: body");
        assert_eq!(hex::encode(&signed.signature), case["signature"].as_str().unwrap(), "{name}: signature");
        assert_eq!(blake2b(&signed.encode_to_vec()), case["signed_blake2b"], "{name}: signed");
    }
}

#[test]
fn the_local_hash_and_the_id_of_the_context_are_the_ones_of_nodo() {
    let v = vectors();
    for (name, case) in v["types"].as_object().unwrap() {
        let content = hex::decode(case["content"].as_str().unwrap()).unwrap();
        let signed = sign(name, &content);
        let body = Body::decode(signed.body.as_slice()).unwrap();
        let bibliography = Bibliography::new(&body.bibliography).unwrap();
        let context = &body.context.as_ref().unwrap().formal;
        let scheme = &body.scheme.as_ref().unwrap().formal;
        assert_eq!(bibliography.local_hash(context).unwrap(), case["context_hash"].as_str().unwrap(), "{name}");
        assert_eq!(bibliography.local_hash(scheme).unwrap(), case["scheme_hash"].as_str().unwrap(), "{name}");
        assert_eq!(bibliography.id(context).unwrap(), case["context_id"].as_str().unwrap(), "{name}");
        assert_eq!(bibliography.id(scheme).unwrap(), v["scheme_id"].as_str().unwrap(), "{name}");
    }
}

#[test]
fn a_signed_of_nodo_verifies_as_its_type_and_not_as_another() {
    let v = vectors();
    for (name, case) in v["types"].as_object().unwrap() {
        let content = hex::decode(case["content"].as_str().unwrap()).unwrap();
        let signed = sign(name, &content);
        assert!(signed::open(&signed).is_ok(), "{name}");
        assert_eq!(signed::context_type(&signed).as_deref(), Some(name.as_str()));
        let body = Body::decode(signed.body.as_slice()).unwrap();
        let context = body.context.as_ref().unwrap();
        for other in v["types"].as_object().unwrap().keys() {
            assert_eq!(
                signed::context_is(context, &body.bibliography, other),
                other == name,
                "{name} as {other}"
            );
        }
    }
}
