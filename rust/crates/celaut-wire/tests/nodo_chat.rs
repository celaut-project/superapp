//! nodo src/identity/chat_signature.py:open_entry golden acceptance/refusal vectors (nodo ad575e89).
//!
//! `tests/data/node_chat.json` is written by `gen_vectors.py`. A case is a content, the type of its context
//! and a key. The test signs it, checks that the body is the body that nodo signed, and checks the verdict.
use celaut_proto::celaut::{signed::Body, Signed};
use celaut_wire::chat;
use celaut_wire::formal::digest_hex;
use celaut_wire::signed::sign_bytes_with_seed;
use prost::Message;

fn hex_of(value: &serde_json::Value) -> Vec<u8> {
    hex::decode(value.as_str().unwrap()).unwrap()
}

/// The `Signed` of a case, as nodo wrote it.
fn signed_of(case: &serde_json::Value) -> Signed {
    let seed: [u8; 32] = hex_of(&case["seed"]).try_into().unwrap();
    let (mut signed, _) =
        sign_bytes_with_seed(hex_of(&case["content"]), case["type"].as_str().unwrap(), vec![], &seed).unwrap();
    assert_eq!(digest_hex(&signed.body), case["body_blake2b"].as_str().unwrap(), "{}", case["name"]);
    if case["flip_signature"].as_bool().unwrap() {
        signed.signature[0] ^= 1;
    }
    assert_eq!(hex::encode(&signed.signature), case["signature"].as_str().unwrap(), "{}", case["name"]);
    signed
}

#[test]
fn every_entry_check_matches_nodo_including_client_and_schema() {
    let v: serde_json::Value = serde_json::from_str(include_str!("data/node_chat.json")).unwrap();
    for case in v["cases"].as_array().unwrap() {
        let signed = signed_of(case);
        let read = chat::open_entry(signed.clone(), v["client_ref"].as_str().unwrap(), v["peer_id"].as_str().unwrap());
        assert_eq!(read.is_ok(), case["opens"].as_bool().unwrap(), "{}", case["name"]);
        if let Ok(read) = read {
            assert_eq!(read.signed, signed); // Unknown fields stay in the signed bytes.
            assert_eq!(read.entry.sequence, case["sequence"].as_u64().unwrap());
            assert_eq!(read.entry.body, case["body"].as_str().unwrap());
        }
    }
}

#[test]
fn the_unknown_field_of_a_signed_entry_stays_in_the_signed_body() {
    let v: serde_json::Value = serde_json::from_str(include_str!("data/node_chat.json")).unwrap();
    let case = v["cases"].as_array().unwrap().iter().find(|c| c["name"] == "unknown_field").unwrap();
    let signed = signed_of(case);
    let body = Body::decode(signed.body.as_slice()).unwrap();
    assert_eq!(body.content, hex_of(&case["content"]));
}

#[test]
fn a_thread_of_two_good_entries_opens() {
    let v: serde_json::Value = serde_json::from_str(include_str!("data/node_chat.json")).unwrap();
    let cases = v["cases"].as_array().unwrap();
    for name in ["first", "answer"] {
        let case = cases.iter().find(|c| c["name"] == name).unwrap();
        chat::open_entry(signed_of(case), v["client_ref"].as_str().unwrap(), v["peer_id"].as_str().unwrap()).unwrap();
    }
}
