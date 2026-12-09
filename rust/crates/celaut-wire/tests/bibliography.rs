//! nodo c2a61f6f fixtures: writer omission is valid, post-signature removal is not.
//! Sources: gen_node_vectors.py:bibliography_forms and gen_phase3_receipts.py.
use celaut_proto::celaut::{Signed, BalanceStatement, signed::Body};
use celaut_wire::{evidence, hash, receipt, signed, statement};
use prost::Message;

fn forms() -> serde_json::Value {
    serde_json::from_str(include_str!("data/node_bibliography.json")).unwrap()
}
fn read(case: &serde_json::Value) -> Signed {
    Signed::decode(hex::decode(case["bytes"].as_str().unwrap()).unwrap().as_slice()).unwrap()
}

#[test]
fn all_receipt_kinds_accept_writer_omission_but_refuse_stripping() {
    let v: serde_json::Value = serde_json::from_str(include_str!("data/node_receipt_bibliographies.json")).unwrap();
    for (kind, forms) in v.as_object().unwrap() {
        assert_ne!(forms["complete"]["digest"], forms["omitted"]["digest"], "{kind}");
        for form in ["complete", "omitted", "stripped"] {
            let case = &forms[form];
            let message = read(case);
            let body = Body::decode(message.body.as_slice()).unwrap();
            assert_eq!(body.bibliography.len() as u64, case["entries"].as_u64().unwrap());
            assert_eq!(signed::open(&message).is_ok(), case["opens"].as_bool().unwrap());
            if form == "stripped" {
                assert_eq!(receipt::receipt_digest(&message), Err(signed::SignedError::BadSignature));
                assert_eq!(signed::verified_body_digest(&message), Err(signed::SignedError::BadSignature));
                assert!(receipt::receipt_id(&message, &hash::Algorithm::Blake2b256.type_bytes()).is_none());
            } else {
                assert_eq!(receipt::receipt_digest(&message).unwrap(), case["digest"].as_str().unwrap());
                assert_eq!(signed::verified_body_digest(&message).unwrap(), case["digest"].as_str().unwrap());
            }
        }
    }
}

#[test]
fn statement_bibliographies_are_signed_and_movements_keep_the_nodo_hashes() {
    let v = forms();
    let golden: serde_json::Value = serde_json::from_str(include_str!("data/node_vectors.json")).unwrap();
    let peer = golden["peer_id"].as_str().unwrap();
    for form in ["complete", "omitted", "stripped"] {
        let message = read(&v[form]["statement"]);
        let body = Body::decode(message.body.as_slice()).unwrap();
        let page = BalanceStatement::decode(body.content.as_slice()).unwrap();
        let request = statement::StatementRequest {
            token: String::new(), instance_ref: String::new(),
            from_seq: 1, to_seq: page.head_seq, remaining_hops: 0,
        };
        let result = statement::verify(&request, peer, message.clone(), None, page.ts as i64);
        if form == "stripped" {
            assert!(result.is_err());
            assert_eq!(signed::verified_body_digest(&message), Err(signed::SignedError::BadSignature));
        } else {
            let verified = result.unwrap();
            assert_eq!(verified.signed, message);
            for (movement, expected) in page.movements.iter().zip(golden["statements"][0]["movement_hashes"].as_array().unwrap()) {
                assert_eq!(hash::value_hex(&statement::movement_hash(movement).unwrap()), expected.as_str().unwrap());
            }
        }
    }
}

#[test]
fn fault_evidence_needs_the_original_signed_bodies_and_exact_encoding() {
    let v = forms();
    for form in ["complete", "omitted", "stripped"] {
        let case = &v[form]["evidence"];
        let bytes = hex::decode(case["bytes"].as_str().unwrap()).unwrap();
        let result = evidence::read_evidence(&bytes);
        if form == "stripped" {
            assert!(matches!(result, Err(evidence::EvidenceError::NotVerifiable {
                source: signed::SignedError::BadSignature, ..
            })));
        } else {
            assert_eq!(result.unwrap().digest, case["digest"].as_str().unwrap());
        }
    }
    let mut bytes = hex::decode(v["complete"]["evidence"]["bytes"].as_str().unwrap()).unwrap();
    bytes.extend([0x10, 0x01]); // Unknown field 2: nodo would retain it, prost drops it.
    assert_eq!(evidence::read_evidence(&bytes), Err(evidence::EvidenceError::NotCanonical));
}
