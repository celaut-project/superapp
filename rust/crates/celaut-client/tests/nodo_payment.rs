//! The payment contracts as the real Python code of nodo advertises them
//! (`ledger_descriptors.ergo_payment_ledger`, `ergo_payment_protocol`,
//! `bitcoin_payment_ledger`, `bitcoin_payment_protocol`; vectors made by
//! `tests/vectors/generate_payment.py`). The client must read the declaration and the
//! `Contract.protocol` of nodo: the network, the binding of the deposit token and the script.

use celaut_client::deposit::{declared_min_confirmations, BtcPayment, DepositError, ErgPayment};
use celaut_proto::celaut::{BytesKeyValue, Contract, ContractRate, Peer};
use prost::Message;
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors/payment_vectors.json")).unwrap()
}

fn rate(v: &Value, key: &str) -> ContractRate {
    ContractRate::decode(hex::decode(v["contracts"][key].as_str().unwrap()).unwrap().as_slice())
        .unwrap()
}

#[test]
fn the_ergo_contract_of_nodo_is_read() {
    let v = vectors();
    let peer = Peer {
        payment_contracts: vec![rate(&v, "ergo_mainnet_erg")],
        ..Default::default()
    };
    let payment = ErgPayment::of(&peer).unwrap();
    assert_eq!(hex::encode(&payment.script), v["contracts"]["ergo_script"].as_str().unwrap());
    // 0008cd + the compressed key: the P2PK ErgoTree.
    assert!(payment.script.starts_with(&[0x00, 0x08, 0xcd]) && payment.script.len() == 36);
    assert_eq!(payment.mu_for(7).unwrap(), 7000);
}

#[test]
fn the_bitcoin_contract_of_nodo_is_read() {
    let v = vectors();
    let peer = Peer {
        payment_contracts: vec![rate(&v, "bitcoin_mainnet_btc")],
        ..Default::default()
    };
    assert_eq!(BtcPayment::networks(&peer), vec!["mainnet".to_string()]);
    let payment = BtcPayment::of(&peer, "mainnet").unwrap();
    assert_eq!(hex::encode(&payment.script), v["contracts"]["bitcoin_script"].as_str().unwrap());
    assert_eq!(payment.mu_per_sat, 5_000_000);
    assert_eq!(payment.network, "mainnet");
    // nodo says how many confirmations it wants, in the min_confirmations xattr
    // (`contract_xattrs.set_min_confirmations`), not in a line of the formal.
    assert_eq!(payment.min_confirmations, Some(1));
    let contract = rate(&v, "bitcoin_mainnet_btc").contract.unwrap();
    let formal = |d: &Option<celaut_proto::celaut::Descriptor>| d.as_ref().unwrap().formal.clone();
    for f in [formal(&contract.ledger), formal(&contract.protocol)] {
        let text = String::from_utf8_lossy(&celaut_wire::formal_stub::text_bytes(&f)).into_owned();
        let line = |l: &str| l.starts_with("payment.min_confirmations=");
        assert!(!text.lines().any(line));
    }
    // Another network is refused, not paid.
    assert!(BtcPayment::of(&peer, "regtest").is_err());
}

/// Each value of the `min_confirmations` xattr is read as nodo reads it
/// (`ledger_descriptors.declared_min_confirmations`): the same number, nothing when absent,
/// or refused. nodo also reads digits of other scripts; the app reads only ASCII.
#[test]
fn the_min_confirmations_of_nodo_are_read_as_nodo_reads_them() {
    let v = vectors();
    let cases = v["min_confirmations"].as_array().unwrap();
    assert!(cases.len() > 20);
    for case in cases {
        let entries: Vec<Vec<u8>> = match &case["repeated"] {
            Value::Array(values) => values
                .iter()
                .map(|x| x.as_str().unwrap().as_bytes().to_vec())
                .collect(),
            _ if case["absent"] == true => vec![],
            _ => vec![hex::decode(case["value_hex"].as_str().unwrap()).unwrap()],
        };
        let contract = Contract {
            xattrs: entries
                .iter()
                .map(|value| BytesKeyValue {
                    key: "min_confirmations".into(),
                    value: Some(value.clone()),
                })
                .collect(),
            ..Default::default()
        };
        let ours = declared_min_confirmations(&contract);
        let non_ascii = entries.iter().any(|e| !e.is_ascii());
        match (&case["number"], &case["error"]) {
            (Value::Number(n), _) if non_ascii => {
                assert!(n.as_u64().is_some());
                assert!(ours.is_err(), "{case}: only ASCII is read");
            }
            (Value::Number(n), _) => {
                assert_eq!(ours.unwrap(), Some(n.as_u64().unwrap() as u32), "{case}")
            }
            (Value::Null, Value::Null) => assert_eq!(ours.unwrap(), None, "{case}"),
            _ => assert!(ours.is_err(), "{case}"),
        }
    }
}

/// nodo takes a payment contract only when its ledger and its protocol are the bytes of its
/// own files (`manager._accept_contract`): another protocol on a ledger of nodo is refused,
/// and a changed ledger is not taken for nodo's.
#[test]
fn only_the_ledger_and_protocol_of_nodo_are_taken_as_nodo_s() {
    let v = vectors();
    for key in ["ergo_mainnet_erg", "bitcoin_mainnet_btc"] {
        let mut r = rate(&v, key);
        let contract = r.contract.as_mut().unwrap();
        let formal = &mut contract.protocol.as_mut().unwrap().formal;
        let mut text = celaut_wire::formal_stub::text_bytes(formal);
        text.push(b'x');
        *formal = celaut_wire::formal_stub::from_text(&text);
        let peer = Peer {
            payment_contracts: vec![r],
            ..Default::default()
        };
        let err = match key {
            "ergo_mainnet_erg" => ErgPayment::of(&peer).unwrap_err(),
            _ => BtcPayment::of(&peer, "mainnet").unwrap_err(),
        };
        let unknown = matches!(err, DepositError::UnknownBinding(_));
        assert!(unknown, "{key}: {err}");
        let mut r = rate(&v, key);
        let contract = r.contract.as_mut().unwrap();
        let formal = &mut contract.ledger.as_mut().unwrap().formal;
        let mut text = celaut_wire::formal_stub::text_bytes(formal);
        text.push(b'x');
        *formal = celaut_wire::formal_stub::from_text(&text);
        let peer = Peer {
            payment_contracts: vec![r],
            ..Default::default()
        };
        match key {
            "ergo_mainnet_erg" => assert!(matches!(
                ErgPayment::of(&peer),
                Err(DepositError::NotMainnet(_))
            )),
            _ => assert!(BtcPayment::networks(&peer).is_empty()),
        }
    }
}
