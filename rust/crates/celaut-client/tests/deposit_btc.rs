//! The BTC payment contract of a node (issue #92), as nodo advertises it
//! (`nodo:src/utils/ledger_descriptors.py`, `contracts/bitcoin/interface.py`).

use celaut_client::payment_descriptors::{BITCOIN_P2WPKH, LEDGERS};
use celaut_client::deposit::{
    is_p2wpkh, BtcPayment, DepositError, DEFAULT_BTC_CONFIRMATIONS, MAX_BTC_CONFIRMATIONS,
};
use celaut_proto::celaut::{Amount, BytesKeyValue, Contract, ContractRate, Descriptor, Peer};

const TOKEN: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca427";
/// The P2WPKH scriptPubKey of bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu.
const SCRIPT_HEX: &str = "0014c0cebcd6c3d3ca8c75dc5ec62ebe55330ef910e2";

fn descriptor(formal: &[u8]) -> Descriptor {
    Descriptor { parts: celaut_balancer::flat::from_authoring(formal) }
}

/// The declaration of nodo's ledger file of Bitcoin `network`; any other is a ledger that nodo lacks.
fn bitcoin_ledger(network: &str) -> Vec<u8> {
    let name = format!("bitcoin-{network}");
    LEDGERS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or_else(|| format!("name={name}"), |(_, f)| f.to_string())
        .into_bytes()
}

fn kv(key: &str, value: &[u8]) -> BytesKeyValue {
    BytesKeyValue {
        key: key.into(),
        value: Some(value.to_vec()),
    }
}

fn btc_contract(ledger: Vec<u8>, kind: &[u8], script: &[u8]) -> Contract {
    let protocol = match kind {
        b"p2wpkh" => BITCOIN_P2WPKH.as_bytes().to_vec(),
        other => [b"name=bitcoin-", other].concat(),
    };
    Contract {
        ledger: Some(descriptor(&ledger)),
        protocol: Some(descriptor(&protocol)),
        xattrs: vec![
            kv("script", script),
            kv("address", b"bc1q..."),
            kv("token_id", b"BTC"),
        ],
    }
}

fn peer(contracts: Vec<(Contract, &str)>) -> Peer {
    Peer {
        payment_contracts: contracts
            .into_iter()
            .map(|(c, mu)| ContractRate {
                contract: Some(c),
                mu_per_unit: Some(Amount { n: mu.into() }),
            })
            .collect(),
        ..Default::default()
    }
}

fn script() -> Vec<u8> {
    hex::decode(SCRIPT_HEX).unwrap()
}

#[test]
fn the_contract_of_the_wallet_network() {
    let p = peer(vec![
        (btc_contract(bitcoin_ledger("mainnet"), b"p2wpkh", &script()), "1400000"),
        (btc_contract(bitcoin_ledger("signet"), b"p2wpkh", &script()), "7"),
    ]);
    assert_eq!(BtcPayment::networks(&p), vec!["mainnet", "signet"]);
    let pay = BtcPayment::of(&p, "signet").unwrap();
    assert_eq!(pay.network, "signet");
    assert_eq!(pay.mu_per_sat, 7);
    assert_eq!(pay.script, script());
    assert_eq!(pay.confirmations(), DEFAULT_BTC_CONFIRMATIONS);

    let payment = pay.payment(TOKEN, 50_000).unwrap();
    assert_eq!(payment.deposit_token, TOKEN);
    assert_eq!(payment.amount.unwrap().n, "350000");
    // The contract goes back without a change.
    assert_eq!(payment.contract.as_ref(), Some(&pay.contract));
}

#[test]
fn another_network_is_refused() {
    let p = peer(vec![(
        btc_contract(bitcoin_ledger("mainnet"), b"p2wpkh", &script()),
        "1400000",
    )]);
    assert_eq!(
        BtcPayment::of(&p, "signet"),
        Err(DepositError::OtherNetwork {
            node: "mainnet".into(),
            wallet: "signet".into()
        })
    );
    // A ledger that is not a file of nodo has no network.
    let p = peer(vec![(btc_contract(bitcoin_ledger("x"), b"p2wpkh", &script()), "1")]);
    assert_eq!(BtcPayment::of(&p, "mainnet"), Err(DepositError::NoBtcContract));
    assert!(BtcPayment::networks(&p).is_empty());
}

#[test]
fn no_btc_contract() {
    assert_eq!(BtcPayment::of(&peer(vec![]), "mainnet"), Err(DepositError::NoBtcContract));
    // A rate of 0 is not an offer.
    let p = peer(vec![(btc_contract(bitcoin_ledger("mainnet"), b"p2wpkh", &script()), "0")]);
    assert_eq!(BtcPayment::of(&p, "mainnet"), Err(DepositError::NoBtcContract));
    assert!(BtcPayment::networks(&p).is_empty());
}

#[test]
fn only_p2wpkh_is_paid() {
    let mut taproot = vec![0x51, 0x20];
    taproot.extend([7u8; 32]);
    let p = peer(vec![(btc_contract(bitcoin_ledger("mainnet"), b"p2wpkh", &taproot), "1")]);
    assert!(matches!(BtcPayment::of(&p, "mainnet"), Err(DepositError::NotP2wpkh(_))));
    assert!(is_p2wpkh(&script()));
    assert!(!is_p2wpkh(&taproot));
}

#[test]
fn another_binding_is_refused() {
    let p = peer(vec![(btc_contract(bitcoin_ledger("mainnet"), b"p2tr", &script()), "1")]);
    assert!(matches!(
        BtcPayment::of(&p, "mainnet"),
        Err(DepositError::UnknownBinding(_))
    ));
}

#[test]
fn the_node_can_say_its_confirmations() {
    // The min_confirmations xattr of the contract (nodo #626, contract_xattrs.py).
    let make = |n: &[u8]| {
        let mut c = btc_contract(bitcoin_ledger("regtest"), b"p2wpkh", &script());
        c.xattrs.push(kv("min_confirmations", n));
        BtcPayment::of(&peer(vec![(c, "1")]), "regtest").map(|p| p.confirmations())
    };
    assert_eq!(make(b"2").unwrap(), 2);
    assert_eq!(make(b"36").unwrap(), MAX_BTC_CONFIRMATIONS);
    assert_eq!(make(b"").unwrap(), DEFAULT_BTC_CONFIRMATIONS);
    // nodo does not pay a payee with an unusable value (manager._accept_contract).
    for bad in [&b"0"[..], b"many", b"1000", b"-3"] {
        let refused = matches!(make(bad), Err(DepositError::BadMinConfirmations(_)));
        assert!(refused);
    }
    // Without the xattr the app waits for its own number.
    let c = btc_contract(bitcoin_ledger("regtest"), b"p2wpkh", &script());
    let pay = BtcPayment::of(&peer(vec![(c, "1")]), "regtest").unwrap();
    assert_eq!(pay.min_confirmations, None);
    assert_eq!(pay.confirmations(), DEFAULT_BTC_CONFIRMATIONS);
}

#[test]
fn another_contract_is_used_when_one_has_unusable_confirmations() {
    let mut bad = btc_contract(bitcoin_ledger("regtest"), b"p2wpkh", &script());
    bad.xattrs.push(kv("min_confirmations", b"37"));
    let mut good = btc_contract(bitcoin_ledger("regtest"), b"p2wpkh", &script());
    good.xattrs.push(kv("min_confirmations", b"4"));
    let p = peer(vec![(bad, "1"), (good, "1")]);
    assert_eq!(BtcPayment::of(&p, "regtest").unwrap().confirmations(), 4);
}

#[test]
fn amounts() {
    let p = peer(vec![(btc_contract(bitcoin_ledger("mainnet"), b"p2wpkh", &script()), "1400000")]);
    let pay = BtcPayment::of(&p, "mainnet").unwrap();
    assert!(matches!(pay.mu_for(0), Err(DepositError::BadAmount(_))));
    assert_eq!(pay.mu_for(546).unwrap(), 764_400_000);
    assert!(matches!(pay.payment("bad token", 1000), Err(DepositError::BadToken(_))));
}
