//! The check of a signed Peer (nodo c2a61f6f `manager.open_peer`): only a `Signed` Peer of
//! the node of the connection is accepted. There is no fallback: an unsigned Peer, a Peer in
//! the old form (its own key and signature), another type or a changed body is refused.

mod common;

use celaut_client::peer::{check_ts, content_digest, open_peer, PeerError};
use celaut_client::Seen;
use celaut_proto::celaut::signed::Body;
use celaut_proto::celaut::{Peer, Signed, Uri};
use celaut_wire::gateway::PEER_TYPE;
use celaut_wire::signed::sign_with_seed;
use prost::Message;

const KEY: [u8; 32] = [7u8; 32];

fn peer() -> Peer {
    Peer {
        ts: 1_800_000_000,
        uri: vec![Uri {
            ip: "203.0.113.7".into(),
            port: 8090,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The `Signed` Peer of the node of `KEY`, and the id of that node.
fn signed(p: &Peer) -> (Signed, String) {
    sign_with_seed(p, PEER_TYPE, vec![], &KEY).unwrap()
}

fn body(s: &Signed) -> Body {
    Body::decode(s.body.as_slice()).unwrap()
}

#[test]
fn a_signed_peer_of_the_node_is_accepted() {
    let (s, id) = signed(&peer());
    let opened = open_peer(s.clone(), &id).unwrap();
    assert_eq!(opened.peer, peer());
    assert_eq!(opened.signer, id);
    assert_eq!(opened.signed, s);
}

#[test]
fn a_peer_of_another_node_is_refused() {
    let (s, id) = signed(&peer());
    let other = "1".repeat(64);
    assert_eq!(
        open_peer(s, &other),
        Err(PeerError::KeyMismatch {
            certificate: other.clone(),
            advertised: id,
        })
    );
}

#[test]
fn an_unsigned_peer_is_refused() {
    let (mut s, id) = signed(&peer());
    s.signature.clear();
    assert_eq!(open_peer(s, &id), Err(PeerError::Unsigned));
    // The bytes of a bare Peer, with no signature.
    let bare = Signed {
        body: peer().encode_to_vec(),
        signature: Vec::new(),
    };
    assert_eq!(open_peer(bare, &id), Err(PeerError::Unsigned));
}

#[test]
fn a_peer_in_the_old_form_is_refused() {
    // A Peer of the old form (`node_identity.canonical_peer_payload`, signed in the Peer
    // itself), from the old vectors, put where a Signed body goes, with its own signature.
    let v = common::vectors();
    let old = &v.peers[0];
    let s = Signed {
        body: hex::decode(&old.peer_hex).unwrap(),
        signature: old.signature.clone().into_bytes(),
    };
    assert!(open_peer(s, &v.public_key).is_err());
}

#[test]
fn a_changed_body_breaks_the_signature() {
    let (mut s, id) = signed(&peer());
    let mut b = body(&s);
    b.content = Peer {
        ts: peer().ts + 1,
        ..peer()
    }
    .encode_to_vec();
    s.body = b.encode_to_vec();
    assert_eq!(open_peer(s, &id), Err(PeerError::BadSignature));
}

#[test]
fn another_type_is_not_a_peer() {
    let (s, id) = sign_with_seed(&peer(), "celaut.EstimatedCost", vec![], &KEY).unwrap();
    assert!(matches!(open_peer(s, &id), Err(PeerError::NotAPeer(_))));
}

#[test]
fn a_scheme_that_is_not_ed25519_is_refused() {
    let (mut s, id) = signed(&peer());
    let mut b = body(&s);
    b.scheme.as_mut().unwrap().parts = celaut_balancer::flat::from_authoring(b"name=other");
    s.body = b.encode_to_vec();
    assert_eq!(open_peer(s, &id), Err(PeerError::UnsupportedScheme));
    let (mut s, id) = signed(&peer());
    let mut b = body(&s);
    b.scheme = None;
    s.body = b.encode_to_vec();
    assert_eq!(open_peer(s, &id), Err(PeerError::UnsupportedScheme));
}

#[test]
fn the_digest_is_of_the_signed_bytes() {
    let (a, _) = signed(&peer());
    let (b, _) = signed(&peer());
    assert_eq!(content_digest(&a), content_digest(&b));
    assert_eq!(content_digest(&a).len(), 64);
    let (c, _) = signed(&Peer {
        ts: peer().ts + 1,
        ..peer()
    });
    assert_ne!(content_digest(&a), content_digest(&c));
}

#[test]
fn ts_rules() {
    let seen = |ts, digest: &str| Seen {
        ts,
        digest: digest.into(),
    };
    assert_eq!(check_ts(None, 5, "a"), Ok(()));
    assert_eq!(check_ts(Some(&seen(4, "z")), 5, "a"), Ok(()));
    // The same message again (the node serves it for up to 60 s).
    assert_eq!(check_ts(Some(&seen(5, "a")), 5, "a"), Ok(()));
    // Same ts, other content, or older ts: refused.
    assert_eq!(
        check_ts(Some(&seen(5, "z")), 5, "a"),
        Err(PeerError::StaleTs { ts: 5, last: 5 })
    );
    assert_eq!(
        check_ts(Some(&seen(6, "a")), 5, "a"),
        Err(PeerError::StaleTs { ts: 5, last: 6 })
    );
    assert_eq!(
        check_ts(Some(&seen(i64::MAX, "a")), i64::MIN, "a"),
        Err(PeerError::StaleTs {
            ts: i64::MIN,
            last: i64::MAX
        })
    );
}

/// A payment contract with a reference in the formal of its ledger: the entry that it names is in the bibliography
/// of the `Signed`. The protocol of nodo names its class by a reference, so it has one on the wire.
#[test]
fn a_payment_contract_keeps_its_wire_form_for_the_payment_and_reads_flat() {
    use celaut_balancer::flat;
    use celaut_client::deposit::ErgPayment;
    use celaut_client::payment_descriptors::{ERGO_P2PK, LEDGERS};
    use celaut_proto::celaut::{descriptor::part::Part, BytesKeyValue, Contract, ContractRate, Descriptor, descriptor::Part as FormalPart};
    let part = |part| FormalPart { part: Some(part) };
    let first = celaut_wire::signed::schema_bibliography_len(PEER_TYPE).unwrap() as u32;
    let leaf = Descriptor { parts: vec![part(Part::Text(b"leaf".to_vec()))] };
    // The ledger file of Ergo mainnet, and a protocol with a reference.
    let ledger = Descriptor { parts: flat::from_authoring(LEDGERS[4].1.as_bytes()) };
    let protocol = Descriptor { parts: vec![part(Part::Text(b"name=ergo-p2pk\nnote=".to_vec())), part(Part::Ref(first))] };
    let rate = ContractRate {
        contract: Some(Contract {
            ledger: Some(ledger),
            protocol: Some(protocol),
            xattrs: vec![
                BytesKeyValue { key: "token_id".into(), value: Some(b"ERG".to_vec()) },
                BytesKeyValue { key: "script".into(), value: Some(vec![0, 8, 0xcd]) },
            ],
            ..Default::default()
        }),
        mu_per_unit: Some(celaut_proto::celaut::Amount { n: "1000".into() }),
    };
    let peer = Peer { ts: 1, payment_contracts: vec![rate], ..Default::default() };
    let (s, id) = sign_with_seed(&peer, PEER_TYPE, vec![leaf], &KEY).unwrap();
    let opened = open_peer(s, &id).unwrap();
    // The peer is flat: the text of the leaf is not a reference any more, and its id is in the text.
    let flat_protocol = &opened.peer.payment_contracts[0].contract.as_ref().unwrap().protocol.as_ref().unwrap().parts;
    let text = String::from_utf8(flat::authoring(flat_protocol).unwrap()).unwrap();
    assert!(text.starts_with("name=ergo-p2pk\nnote=") && text.len() > 40, "{text}");
    // The wire form has the reference and the one entry that it names.
    let wire = opened.payment_wire.contract(0).unwrap();
    assert_eq!(wire.bibliography.len(), 1);
    assert!(matches!(wire.contract.protocol.as_ref().unwrap().parts[1].part, Some(Part::Ref(0))));
    // The payment sends the wire form back. The protocol here is not nodo's, so the payment is made from
    // the contract of nodo, with the wire form of this `Signed`.
    assert!(ErgPayment::of(&opened.peer).is_err());
    let mut flat_peer = opened.peer.clone();
    flat_peer.payment_contracts[0].contract.as_mut().unwrap().protocol =
        Some(Descriptor { parts: flat::from_authoring(ERGO_P2PK.as_bytes()) });
    let mut payment = ErgPayment::of(&flat_peer).unwrap();
    payment.wire = opened.payment_wire.contract(payment.rate_index);
    let sent = payment.payment("token-1", 5).unwrap();
    assert_eq!(sent.bibliography, wire.bibliography);
    assert_eq!(sent.contract.as_ref(), Some(&wire.contract));
}

/// A real ledger of nodo names documents of many megabytes: the closure of the Ergo contract of nodo ad575e89 is
/// 23.6 MB, and the one of the Bitcoin contract is 30 MB. Each network of a node has its own entry.
#[test]
fn a_peer_with_contracts_of_the_size_of_the_ones_of_nodo_is_accepted() {
    use celaut_proto::celaut::{descriptor::part::Part, Contract, ContractRate, Descriptor, descriptor::Part as FormalPart};
    const ERGO: usize = 23_592_178;
    const BITCOIN: usize = 30_044_724;
    let part = |part| FormalPart { part: Some(part) };
    let first = celaut_wire::signed::schema_bibliography_len(PEER_TYPE).unwrap() as u32;
    let document = |size| Descriptor { parts: vec![part(Part::Text(vec![b'd'; size]))], ..Default::default() };
    let rate = |entry: u32| ContractRate {
        contract: Some(Contract {
            ledger: Some(Descriptor { parts: vec![part(Part::Ref(first + entry))], ..Default::default() }),
            ..Default::default()
        }),
        ..Default::default()
    };
    // Ergo, and three Bitcoin networks that name the same documents.
    let payment_contracts = vec![rate(0), rate(1), rate(1), rate(1)];
    let peer = Peer { ts: 1, payment_contracts, ..Default::default() };
    let (s, id) = sign_with_seed(&peer, PEER_TYPE, vec![document(ERGO), document(BITCOIN)], &KEY).unwrap();
    let opened = open_peer(s, &id).unwrap();
    for (index, size) in [ERGO, BITCOIN, BITCOIN, BITCOIN].into_iter().enumerate() {
        let wire = opened.payment_wire.contract(index).unwrap();
        assert_eq!(wire.bibliography, vec![document(size)]);
    }
    assert_eq!(opened.payment_wire.contract(4), None);
}
