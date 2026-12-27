//! The M3 deposit parts: the ERG contract of a node, the `Payment`, the deposit token,
//! the deposit box on the explorer, and the two calls on fixed bee-rpc streams.

mod common;

use celaut_client::deposit::{
    check_deposit_token, find_deposit_box, unspent_boxes_url, DepositBox, DepositError, ErgPayment,
    NODO_DEFAULT_EXPLORER,
};
use celaut_client::payment_descriptors::{ERGO_P2PK, LEDGERS};
use celaut_client::{ClientError, MemoryPeerStore, NodeSession};
use celaut_proto::celaut::{
    Amount, BytesKeyValue, Client, Contract, ContractRate, Descriptor, Payment, Peer, TokenMessage,
};
use celaut_wire::WireError;
use common::{stream_of, FixedStreams};
use prost::Message;

const TOKEN: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca427";
/// A P2PK ErgoTree: `0008cd` and a compressed public key.
const SCRIPT_HEX: &str = "0008cd03a0f4d3b1c2e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f";

/// The declaration of the ledger file `ledgers/<name>` of nodo; any other name is a ledger that nodo lacks.
fn ledger(name: &str) -> Descriptor {
    let formal = LEDGERS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or_else(|| format!("name={name}"), |(_, f)| f.to_string());
    descriptor(formal.as_bytes())
}

fn descriptor(formal: &[u8]) -> Descriptor {
    Descriptor { parts: celaut_balancer::flat::from_authoring(formal) }
}

fn kv(key: &str, value: &[u8]) -> BytesKeyValue {
    BytesKeyValue {
        key: key.into(),
        value: Some(value.to_vec()),
    }
}

fn contract(name: &str, token_id: &str, script: Option<&[u8]>) -> Contract {
    let mut xattrs = vec![
        kv("token_id", token_id.as_bytes()),
    ];
    if let Some(s) = script {
        xattrs.push(kv("script", s));
    }
    Contract {
        ledger: Some(ledger(name)),
        protocol: Some(descriptor(ERGO_P2PK.as_bytes())),
        xattrs,
    }
}

fn rate(contract: Contract, mu_per_unit: &str) -> ContractRate {
    ContractRate {
        contract: Some(contract),
        mu_per_unit: Some(Amount {
            n: mu_per_unit.into(),
        }),
    }
}

fn script() -> Vec<u8> {
    hex::decode(SCRIPT_HEX).unwrap()
}

fn erg_contract() -> Contract {
    contract("ergo-mainnet", "ERG", Some(&script()))
}

fn peer_with(rates: Vec<ContractRate>) -> Peer {
    Peer {
        payment_contracts: rates,
        ..Default::default()
    }
}

#[test]
fn the_erg_contract_is_kept_without_a_change() {
    let token_contract = contract(
        "ergo-mainnet",
        "03faf2cb329f2e90d6d23b58d91bbb6c046aa143261cc21f52fbe2824bfcbf04",
        Some(&script()),
    );
    let peer = peer_with(vec![
        rate(
            contract("bitcoin-mainnet", "BTC", Some(b"\x00\x14")),
            "1400000",
        ),
        rate(token_contract, "5"),
        rate(erg_contract(), "0"),
        rate(erg_contract(), "3"),
    ]);
    let payment = ErgPayment::of(&peer).unwrap();
    // The first ERG contract with a rate more than 0, as the balancer selects it.
    assert_eq!(payment.mu_per_nano_erg, 3);
    assert_eq!(payment.script, script());
    let advertised = peer.payment_contracts[3].contract.as_ref().unwrap();
    assert_eq!(payment.contract.encode_to_vec(), advertised.encode_to_vec());
}

#[test]
fn a_node_without_a_usable_erg_contract_is_refused() {
    assert_eq!(
        ErgPayment::of(&peer_with(vec![])).unwrap_err(),
        DepositError::NoErgContract
    );
    let no_script = contract("ergo-mainnet", "ERG", None);
    assert_eq!(
        ErgPayment::of(&peer_with(vec![rate(no_script, "1")])).unwrap_err(),
        DepositError::NoScript
    );
    let empty_script = contract("ergo-mainnet", "ERG", Some(b""));
    assert_eq!(
        ErgPayment::of(&peer_with(vec![rate(empty_script, "1")])).unwrap_err(),
        DepositError::NoScript
    );
    let bad_rate = rate(erg_contract(), "lots");
    assert_eq!(
        ErgPayment::of(&peer_with(vec![bad_rate])).unwrap_err(),
        DepositError::NoErgContract
    );
}

#[test]
fn only_the_ledger_of_ergo_mainnet_is_paid() {
    // A ledger is known by the bytes of nodo's file, not by a line of its formal.
    for name in ["ergo-testnet", "bitcoin-mainnet"] {
        let c = contract(name, "ERG", Some(&script()));
        assert_eq!(
            ErgPayment::of(&peer_with(vec![rate(c, "1")])).unwrap_err(),
            DepositError::NoErgContract
        );
    }
    let mut changed = erg_contract();
    let mut text = celaut_balancer::flat::text_bytes(&ledger("ergo-mainnet").parts);
    text.push(b'x');
    changed.ledger = Some(descriptor(&text));
    assert_eq!(
        ErgPayment::of(&peer_with(vec![rate(changed, "1")])).unwrap_err(),
        DepositError::NoErgContract
    );
}

#[test]
fn the_payment_buys_the_mu_of_the_amount() {
    let peer = peer_with(vec![rate(erg_contract(), "1")]);
    let erg = ErgPayment::of(&peer).unwrap();
    assert_eq!(erg.mu_for(10_000_000).unwrap(), 10_000_000);
    let payment = erg.payment(TOKEN, 10_000_000).unwrap();
    assert_eq!(payment.deposit_token, TOKEN);
    assert_eq!(payment.amount.unwrap().n, "10000000");
    assert_eq!(
        payment.contract.unwrap().encode_to_vec(),
        erg_contract().encode_to_vec()
    );

    let three = ErgPayment::of(&peer_with(vec![rate(erg_contract(), "3")])).unwrap();
    assert_eq!(three.mu_for(7).unwrap(), 21);
    assert!(matches!(three.mu_for(0), Err(DepositError::BadAmount(_))));
    let huge = ErgPayment::of(&peer_with(vec![rate(
        erg_contract(),
        &(u128::MAX / 2).to_string(),
    )]))
    .unwrap();
    assert!(matches!(
        huge.mu_for(u64::MAX),
        Err(DepositError::BadAmount(_))
    ));
    assert!(matches!(
        erg.payment("has space", 1),
        Err(DepositError::BadToken(_))
    ));
}

#[test]
fn deposit_tokens_are_short_printable_ascii() {
    assert!(check_deposit_token(TOKEN).is_ok());
    assert!(check_deposit_token(&"a".repeat(64)).is_ok());
    for bad in ["", "two words", "tab\there", "ünïcode", &"a".repeat(65)] {
        assert!(
            matches!(check_deposit_token(bad), Err(DepositError::BadToken(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn the_explorer_url_is_the_one_of_the_node() {
    assert_eq!(
        unspent_boxes_url(NODO_DEFAULT_EXPLORER, "9fRAWh"),
        "https://api.ergoplatform.com/api/v1/boxes/unspent/unconfirmed/byAddress/9fRAWh"
    );
    assert_eq!(
        unspent_boxes_url(" https://explorer.example/ ", "9f"),
        "https://explorer.example/api/v1/boxes/unspent/unconfirmed/byAddress/9f"
    );
}

/// An explorer box in the shape of `api.ergoplatform.com` (registers as on box
/// `6ceec77d…69bdd1` of mainnet).
fn explorer_box(id: &str, value: u64, r4: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "boxId": id,
        "transactionId": "aa",
        "value": value,
        "index": 0,
        "assets": [],
        "additionalRegisters": { "R4": r4 },
    })
}

fn coll_byte(text: &str) -> serde_json::Value {
    let hex = hex::encode(text);
    serde_json::json!({
        "serializedValue": format!("0e{:02x}{hex}", text.len()),
        "sigmaType": "Coll[SByte]",
        "renderedValue": hex,
    })
}

#[test]
fn the_first_box_with_the_token_in_r4_is_the_deposit() {
    let other_int = serde_json::json!({
        "serializedValue": "0402", "sigmaType": "SInt", "renderedValue": "1"
    });
    let not_utf8 = serde_json::json!({
        "serializedValue": "0e02ff00", "sigmaType": "Coll[SByte]", "renderedValue": "ff00"
    });
    let boxes = serde_json::json!([
        { "boxId": "plain", "value": 5, "additionalRegisters": {} },
        explorer_box("int", 7, other_int),
        explorer_box("bytes", 7, not_utf8),
        explorer_box("name", 1_000_000, coll_byte("Celaut Node")),
        explorer_box("deposit", 10_000_000, coll_byte(TOKEN)),
        explorer_box("later", 99_000_000, coll_byte(TOKEN)),
    ]);
    assert_eq!(
        find_deposit_box(&boxes, TOKEN),
        Some(DepositBox {
            box_id: "deposit".into(),
            value: 10_000_000
        })
    );
    assert_eq!(find_deposit_box(&boxes, "1b4e28ba"), None);
    assert_eq!(
        find_deposit_box(&serde_json::json!({"items": []}), TOKEN),
        None
    );
    assert_eq!(find_deposit_box(&serde_json::json!([]), TOKEN), None);
}

/// A session with an ERG contract at rate 1; `more` are the answers after the opening.
async fn session(more: Vec<Vec<bee_rpc::buffer::Buffer>>) -> NodeSession<FixedStreams> {
    let peer = Peer {
        ts: 1_800_000_000,
        payment_contracts: vec![rate(erg_contract(), "1")],
        ..Default::default()
    };
    let (peer, peer_id) = celaut_wire::signed::sign_with_seed(
        &peer,
        celaut_wire::gateway::PEER_TYPE,
        vec![],
        &[7; 32],
    )
    .unwrap();
    let mut answers = vec![
        stream_of(
            1,
            &Client {
                client_id: "c11e47000000400080000000000000aa".into(),
                ..Default::default()
            },
        ),
        stream_of(1, &peer),
    ];
    answers.extend(more);
    NodeSession::open(
        FixedStreams::new(answers),
        &peer_id,
        &MemoryPeerStore::new(),
    )
    .await
    .expect("open")
}

fn token_answer(token: &str) -> Vec<bee_rpc::buffer::Buffer> {
    stream_of(
        1,
        &TokenMessage {
            token: token.into(),
        },
    )
}

#[tokio::test]
async fn the_deposit_token_comes_from_the_client() {
    let s = session(vec![token_answer(TOKEN)]).await;
    assert_eq!(s.erg_payment().unwrap().mu_per_nano_erg, 1);
    assert_eq!(s.deposit_token().await.unwrap(), TOKEN);
    let (method, parts) = s.transport().request(2);
    assert_eq!(method, "GenerateDepositToken");
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].index, 1);
    let client = Client::decode(parts[0].data.as_slice()).unwrap();
    assert_eq!(client.client_id, s.client_id());
}

#[tokio::test]
async fn a_bad_deposit_token_is_refused() {
    // An empty TokenMessage has no bytes, so the stream carries nothing.
    let s = session(vec![Vec::new(), token_answer("not a token")]).await;
    assert!(matches!(
        s.deposit_token().await,
        Err(ClientError::Wire(WireError::Protocol(_)))
    ));
    assert!(matches!(
        s.deposit_token().await,
        Err(ClientError::Deposit(DepositError::BadToken(_)))
    ));
}

#[tokio::test]
async fn payable_sends_the_payment_and_the_client() {
    let s = session(vec![Vec::new()]).await;
    let payment = s.erg_payment().unwrap().payment(TOKEN, 10_000_000).unwrap();
    s.payable(&payment).await.unwrap();
    let (method, parts) = s.transport().request(2);
    assert_eq!(method, "Payable");
    assert_eq!(
        parts.iter().map(|p| p.index).collect::<Vec<_>>(),
        vec![1, 2]
    );
    let sent = Payment::decode(parts[0].data.as_slice()).unwrap();
    assert_eq!(sent, payment);
    // The contract goes back byte for byte.
    assert_eq!(
        sent.contract.unwrap().encode_to_vec(),
        erg_contract().encode_to_vec()
    );
    let client = Client::decode(parts[1].data.as_slice()).unwrap();
    assert_eq!(client.client_id, s.client_id());
}

#[tokio::test]
async fn a_refused_payment_is_an_error() {
    // No more fixed answers: the transport gives an error, as a non-OK status does.
    let s = session(vec![]).await;
    let payment = s.erg_payment().unwrap().payment(TOKEN, 1_000_000).unwrap();
    assert!(matches!(
        s.payable(&payment).await,
        Err(ClientError::Wire(WireError::Call(_)))
    ));
}

#[test]
fn the_binding_of_the_protocol_is_checked() {
    let mut bad = erg_contract();
    bad.protocol = Some(descriptor(b"payment.deposit_token=R5 of that box"));
    assert!(matches!(
        ErgPayment::of(&peer_with(vec![rate(bad, "1")])).unwrap_err(),
        DepositError::UnknownBinding(_)
    ));
}
