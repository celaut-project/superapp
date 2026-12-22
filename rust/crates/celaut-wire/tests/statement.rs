//! Balance statements with `instance_ref`, as a `Signed` `BalanceStatement`.
//!
//! Golden values come from `tests/data/gen_vectors.py` running nodo ad575e89 `ledger.message_hash` and
//! `signed.wrap_with` (statement_vectors.json).
//!
//! The kind of a movement is a descriptor with references. A test writes it in catalog form (a reference is the index of
//! a file of `tests/common`), and the helpers there make the bibliography of the `Signed` as nodo does.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use bee_rpc::frame::Part;
use celaut_proto::celaut::{
    Amount, BalanceMovement, BalanceStatement, BalanceStatementRequest, Hash, Peer,
    Policy, Rate, Signed,
};
use celaut_wire::descriptors;
use celaut_wire::flat::flatten;
use celaut_wire::formal::Bibliography;
use celaut_wire::gateway::get_balance_statement;
use celaut_wire::hash::{self, id as hash_id, Algorithm};
use celaut_wire::statement::{
    self, account_ref, account_ref_with, genesis_hash, instance_ref, instance_ref_with, KeptHead,
    Kind, Rates, StatementError, StatementRequest, RATE_STATEMENT_QUERY, RATE_STATEMENT_ROW,
};
use common::movement_hash;
use celaut_wire::{Transport, WireError};
use prost::Message;

const SEED: [u8; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31,
];
const NOW: u64 = 1700001001;

fn b2() -> Vec<u8> {
    Algorithm::Blake2b256.type_bytes()
}

fn peer_id() -> String {
    statement::sign_with_seed(&BalanceStatement::default(), &SEED)
        .unwrap()
        .1
}

fn child() -> Hash {
    instance_ref_with("child-token-1", &b2()).unwrap()
}

fn account() -> Hash {
    account_ref_with("parent-token-1", &b2()).unwrap()
}

fn genesis() -> Hash {
    genesis_hash(&account()).unwrap()
}

fn service() -> Hash {
    hash::blake2b_256(b"service")
}

fn amount(n: &str) -> Option<Amount> {
    Some(Amount { n: n.into() })
}

fn movement(
    seq: u64,
    ts: u64,
    amt: &str,
    bal: &str,
    kind: &str,
    iref: Option<Hash>,
    detail: &str,
) -> BalanceMovement {
    BalanceMovement {
        seq,
        ts,
        amount: amount(amt),
        balance_after: amount(bal),
        kind: kind_policy(kind, detail),
        instance_ref: iref,
        prev_hash: None,
    }
}

/// The kind of a movement: the formal of `balance_movements/<stem>` (with `_` for `-`), or
/// `kind` itself as a formal that nodo does not know, and the value of `detail` (a JSON
/// object) as nodo writes it: lines `key=value` sorted by key (`ledger.kind_value`).
fn kind_policy(kind: &str, detail: &str) -> Option<Policy> {
    let stem = kind.replace('_', "-");
    let formal = descriptors::MOVEMENT_KINDS
        .iter()
        .find(|(s, _)| *s == stem)
        .map_or(kind, |(_, f)| f);
    let value = match serde_json::from_str::<serde_json::Value>(detail) {
        Ok(serde_json::Value::Object(object)) => {
            let mut keys: Vec<_> = object.iter().collect();
            keys.sort_by(|a, b| a.0.cmp(b.0));
            keys.iter()
                .map(|(k, v)| match v {
                    serde_json::Value::String(t) => format!("{k}={t}\n"),
                    other => format!("{k}={other}\n"),
                })
                .collect::<String>()
        }
        _ => detail.to_string(),
    };
    Some(Policy {
        descriptor: Some(common::descriptor_of(formal)),
        value: value.into_bytes(),
    })
}

/// Chain `list` from `genesis`, and give the hash of the last one.
fn chain(list: &mut [BalanceMovement], genesis: &Hash) -> Hash {
    let mut prev = genesis.clone();
    for m in list.iter_mut() {
        m.prev_hash = Some(prev);
        prev = movement_hash(m).unwrap();
    }
    prev
}

fn base_movements() -> Vec<BalanceMovement> {
    let mut list = vec![
        movement(1, 1700000000, "995000", "995000", "credit", None, ""),
        movement(
            2,
            1700000001,
            "0",
            "995000",
            "child_bound",
            Some(child()),
            &format!(
                r#"{{"service_id":"{}","starts_seq":"1"}}"#,
                hash::value_hex(&service())
            ),
        ),
        movement(
            3,
            1700000900,
            "-30",
            "994970",
            "statement_query",
            None,
            r#"{"from_seq":"0","rows":"0","to_seq":"0"}"#,
        ),
        movement(
            4,
            1700001000,
            "0",
            "994970",
            "stop",
            None,
            r#"{"leftover":"0","reason":"stopped"}"#,
        ),
    ];
    chain(&mut list, &genesis());
    list
}

/// The hash of movement `i` (0 to 3) of the valid chain.
fn h(i: usize) -> Hash {
    movement_hash(&base_movements()[i]).unwrap()
}

/// A statement that passes every check, not signed.
fn unsigned() -> BalanceStatement {
    BalanceStatement {
        ts: NOW,
        relayed: false,
        account_ref: Some(account()),
        service_id: Some(service()),
        instance_ref: Some(child()),
        from_seq: 1,
        to_seq: 4,
        movements: base_movements(),
        balance: amount("994970"),
        head_seq: 4,
        head_hash: Some(h(3)),
        oldest_seq: 1,
        retention_days: 0,
        receipts: vec![],
    }
}

/// `s` with its movements chained again from the genesis hash, and the head set to the last one.
fn rechain(mut s: BalanceStatement) -> BalanceStatement {
    let head = chain(&mut s.movements, &genesis());
    s.head_hash = Some(head);
    s
}

fn signed(s: BalanceStatement) -> Signed {
    let (signed, id) = common::sign_statement(&s, &SEED);
    assert_eq!(id, peer_id());
    signed
}

fn request() -> StatementRequest {
    StatementRequest {
        token: "parent-token-1".into(),
        instance_ref: hash_id(&child()),
        from_seq: 1,
        to_seq: 4,
        remaining_hops: 16,
    }
}

fn verify(s: BalanceStatement) -> Result<statement::VerifiedStatement, StatementError> {
    statement::verify(&request(), &peer_id(), signed(s), None, NOW as i64)
}

fn invalid(result: Result<statement::VerifiedStatement, StatementError>) -> String {
    match result {
        Err(StatementError::Invalid(text)) => text,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

// ─── The hashes ───────────────────────────────────────────────────────────

#[test]
fn the_refs_are_the_hashes_of_the_texts_of_the_contract() {
    let expected = |text: &str| hash::blake2b_256(text.as_bytes());
    assert_eq!(
        hash::parse_id(&instance_ref("t")).unwrap(),
        expected("celaut-ledger-instance:t")
    );
    assert_eq!(
        hash::parse_id(&account_ref("t")).unwrap(),
        expected("celaut-ledger-account:t")
    );
    assert_eq!(
        genesis_hash(&account()).unwrap(),
        expected(&format!(
            "celaut-balance-genesis:{}",
            hex::encode(&account().value)
        ))
    );
}

#[test]
fn a_ref_has_the_algorithm_that_its_type_names() {
    let sha3 = Algorithm::Sha3_256.type_bytes();
    let a = account_ref_with("t", &sha3).unwrap();
    assert_eq!(a.r#type, sha3);
    assert_eq!(a.value, Algorithm::Sha3_256.digest(b"celaut-ledger-account:t"));
    assert_eq!(account_ref_with("t", &[1, 2, 3]), None);
    // The genesis hash of an account has the type of the account.
    assert_eq!(genesis_hash(&a).unwrap().r#type, b2());
}

/// The statement of a vector: the movements are built from the rows of nodo, with the kind in catalog form.
fn vector_statement(vector: &serde_json::Value) -> BalanceStatement {
    let account = hash::parse_id(&format!("{}:{}", hex::encode(b2()), vector["account_ref"].as_str().unwrap())).unwrap();
    let text = |v: &serde_json::Value| v.as_str().unwrap().to_string();
    let movements = vector["movements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            let stem = text(&m["stem"]);
            // nodo writes the kind with the tags and the prose of its file.
            let descriptor = common::catalog().descriptor(&format!("balance_movements/{stem}.descriptor")).unwrap();
            let id = |hex_text: &str| {
                (!hex_text.is_empty()).then(|| Hash { r#type: b2(), value: hex::decode(hex_text).unwrap() })
            };
            BalanceMovement {
                seq: m["seq"].as_u64().unwrap(),
                ts: m["ts"].as_u64().unwrap(),
                amount: amount(&text(&m["amount"])),
                balance_after: amount(&text(&m["balance_after"])),
                kind: Some(Policy {
                    descriptor: Some(descriptor),
                    value: hex::decode(text(&m["value"])).unwrap(),
                }),
                instance_ref: id(&text(&m["instance_ref"])),
                prev_hash: id(&text(&m["prev_hash"])),
            }
        })
        .collect::<Vec<_>>();
    BalanceStatement {
        ts: 1798329600,
        account_ref: Some(account),
        from_seq: u64::from(!movements.is_empty()),
        to_seq: movements.len() as u64,
        head_seq: movements.len() as u64,
        head_hash: Some(Hash { r#type: b2(), value: hex::decode(vector["head_hash"].as_str().unwrap()).unwrap() }),
        balance: amount(&vector["balance"].to_string()),
        movements,
        ..Default::default()
    }
}

fn statement_vectors() -> serde_json::Value {
    serde_json::from_str(include_str!("data/statement_vectors.json")).unwrap()
}

#[test]
fn the_hash_of_a_movement_follows_the_text_of_the_contract() {
    // nodo src/database/ledger.py:message_hash, via gen_vectors.py:statements. The hash holds the local hash of the
    // kind, so it is the same in the bibliography of a statement and in any other.
    let vectors = statement_vectors();
    for vector in vectors["statements"].as_array().unwrap() {
        let statement = vector_statement(vector);
        for (movement, expected) in statement.movements.iter().zip(vector["movements"].as_array().unwrap()) {
            assert_eq!(hex::encode(movement_hash(movement).unwrap().value), expected["hash"].as_str().unwrap());
        }
        assert_eq!(hex::encode(genesis_hash(statement.account_ref.as_ref().unwrap()).unwrap().value),
                   vector["genesis_hash"].as_str().unwrap());
    }
    let mut bare = base_movements()[1].clone();
    bare.prev_hash = None;
    assert_eq!(movement_hash(&bare), None);
}

#[test]
fn the_signed_statement_has_the_bytes_that_nodo_writes() {
    // The bibliography holds the closure of the schema, of the scheme and of the kinds, in one post-order.
    let vectors = statement_vectors();
    for vector in vectors["statements"].as_array().unwrap() {
        let mut statement = vector_statement(vector);
        if vector["name"] == "with_ref" {
            statement.relayed = true;
            statement.instance_ref = instance_ref_with("child-token", &b2());
            statement.service_id = Some(Hash { r#type: b2(), value: vec![0xcd; 32] });
            statement.oldest_seq = 1;
            statement.retention_days = 30;
        }
        let seed: [u8; 32] = std::array::from_fn(|i| i as u8);
        let (signed, id) = common::sign_statement(&statement, &seed);
        assert_eq!(id, vectors["peer_id"].as_str().unwrap());
        let body = celaut_proto::celaut::signed::Body::decode(signed.body.as_slice()).unwrap();
        assert_eq!(body.bibliography.len() as u64, vector["entries"].as_u64().unwrap(), "{}", vector["name"]);
        assert_eq!(hash::value_hex(&hash::blake2b_256(&signed.body)), vector["body_blake2b"].as_str().unwrap(), "{}", vector["name"]);
        assert_eq!(hex::encode(&signed.signature), vector["signature"].as_str().unwrap());
        // And the statement reads as a statement of this node.
        let read = statement::read_signed(&signed, &id).unwrap();
        assert_eq!(read.movements.len(), statement.movements.len());
    }
}

// ─── A valid statement ────────────────────────────────────────────────────

#[test]
fn a_good_statement_is_verified_and_typed() {
    let v = verify(unsigned()).unwrap();
    assert_eq!(v.movements.len(), 4);
    assert_eq!(v.balance, 994970);
    assert!(!v.relayed);
    assert_eq!(v.service_id, hash_id(&service()));
    assert_eq!(
        v.head,
        KeptHead {
            seq: 4,
            hash: hash_id(&h(3))
        }
    );
    assert_eq!(v.next_from_seq, None);
    assert_eq!(v.peer_id, peer_id());
    assert_eq!(v.movements[0].amount, 995000);
    assert_eq!(v.movements[0].kind, Kind::Credit);
    assert_eq!(v.movements[2].kind, Kind::StatementQuery);
    assert_eq!(v.movements[1].hash, hash_id(&h(1)));
    let children: Vec<_> = v.children().collect();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].0, hash_id(&child()));
    assert_eq!(children[0].1.starts_seq, Some(1));
    assert_eq!(
        children[0].1.service_id.as_deref(),
        Some(hash::value_hex(&service()).as_str())
    );
    let stop = v.stop().unwrap();
    assert_eq!(
        (stop.reason.as_str(), stop.leftover, stop.tick.as_deref()),
        ("stopped", 0, None)
    );
    // The `Signed` is kept as the node sent it.
    assert_eq!(statement::read_signed(&v.signed, &peer_id()).unwrap(), v.statement);
}

#[test]
fn a_relayed_statement_shows_relayed() {
    let mut s = unsigned();
    s.relayed = true;
    assert!(verify(s).unwrap().relayed);
}

#[test]
fn a_statement_with_sha3_account_still_hashes_movements_with_blake2b() {
    // Nodo ledger.message_hash and genesis_hash_of_ref are always Blake2b-256.
    let sha3 = Algorithm::Sha3_256.type_bytes();
    let account = account_ref_with("parent-token-1", &sha3).unwrap();
    let genesis = genesis_hash(&account).unwrap();
    let mut s = unsigned();
    s.account_ref = Some(account);
    s.instance_ref = Some(child());
    let head = chain(&mut s.movements, &genesis);
    s.head_hash = Some(head);
    let v = verify(s).unwrap();
    assert_eq!(v.movements.len(), 4);
    assert!(v.head.hash.starts_with(&hex::encode(b2())));
}

#[test]
fn a_stop_with_a_tick_and_a_leftover_is_parsed() {
    let mut s = unsigned();
    s.movements[3].kind = kind_policy(
        "stop",
        r#"{"leftover":"12","reason":"out_of_balance","tick":"3"}"#,
    );
    let v = verify(rechain(s)).unwrap();
    let stop = v.stop().unwrap();
    assert_eq!(stop.reason, "out_of_balance");
    assert_eq!(stop.leftover, 12);
    assert_eq!(stop.tick.as_deref(), Some("3"));
}

#[test]
fn a_kind_that_is_not_known_is_kept() {
    let mut s = unsigned();
    s.movements[2].kind = kind_policy("something_new", "");
    let v = verify(rechain(s)).unwrap();
    assert_eq!(v.movements[2].kind, Kind::Unknown(String::new()));
}

// ─── The Signed ───────────────────────────────────────────────────────────

#[test]
fn a_bad_signature_is_refused() {
    let verify_signed = |s: Signed, peer: &str| {
        statement::verify(&request(), peer, s, None, NOW as i64)
    };
    let mut s = signed(unsigned());
    let first = if s.signature.starts_with(b"b") { b'c' } else { b'b' };
    s.signature[0] = first;
    assert!(invalid(verify_signed(s, &peer_id())).contains("signature"));
    // No signature.
    let mut s = signed(unsigned());
    s.signature.clear();
    assert!(invalid(verify_signed(s, &peer_id())).contains("no signature"));
    // Upper case is another spelling.
    let mut s = signed(unsigned());
    s.signature = s.signature.to_ascii_uppercase();
    assert!(invalid(verify_signed(s, &peer_id())).contains("signature"));
    // Signed by another node than the node of the connection.
    let other = "00".repeat(32);
    assert!(invalid(verify_signed(signed(unsigned()), &other)).contains("signature"));
}

#[test]
fn a_changed_byte_of_the_body_breaks_the_signature() {
    let mut s = signed(unsigned());
    // A byte in the middle of the content: still a body that decodes.
    let i = s.body.len() / 2;
    s.body[i] ^= 1;
    let result = statement::verify(&request(), &peer_id(), s, None, NOW as i64);
    assert!(matches!(result, Err(StatementError::Invalid(_))), "{result:?}");
}

#[test]
fn a_message_of_another_type_is_refused() {
    let (s, _) = celaut_wire::signed::sign_with_seed(&unsigned(), "celaut.Peer", vec![], &SEED).unwrap();
    let text = invalid(statement::verify(&request(), &peer_id(), s, None, NOW as i64));
    assert!(text.contains("celaut.BalanceStatement"), "{text}");
}

// ─── The instance_ref ─────────────────────────────────────────────────────

#[test]
fn another_instance_ref_is_refused() {
    let mut s = unsigned();
    s.instance_ref = instance_ref_with("another-child", &b2());
    assert!(invalid(verify(s)).contains("instance_ref"));
}

#[test]
fn an_answer_with_no_instance_ref_means_that_the_node_ignores_the_field() {
    let mut s = unsigned();
    s.instance_ref = None;
    s.service_id = None;
    let result = verify(s);
    assert!(
        matches!(result, Err(StatementError::NoDescendants)),
        "{result:?}"
    );
    let e = result.unwrap_err();
    assert_eq!(e.to_string(), "node does not support descendants");
    assert!(e.may_have_charged());
}

#[test]
fn an_instance_ref_in_the_answer_to_a_read_without_one_is_refused() {
    let mut r = request();
    r.instance_ref.clear();
    let s = signed(unsigned());
    assert!(invalid(statement::verify(&r, &peer_id(), s, None, NOW as i64)).contains("instance_ref"));
}

// ─── The chain ────────────────────────────────────────────────────────────

#[test]
fn a_broken_chain_that_is_signed_is_refused() {
    // The node signs a statement whose movement 3 does not hang from movement 2.
    let mut s = unsigned();
    s.movements[2].prev_hash = Some(h(0));
    assert!(invalid(verify(s)).contains("hang"));
    // A gap in the seq.
    let mut s = unsigned();
    s.movements.remove(2);
    assert!(invalid(verify(s)).contains("does not follow"));
    // The first movement of the account does not hang from the genesis hash.
    let mut s = unsigned();
    s.movements[0].prev_hash = Some(h(3));
    assert!(invalid(verify(s)).contains("hang"));
    // The head is not the hash of the last movement.
    let mut s = unsigned();
    s.head_hash = Some(h(2));
    assert!(invalid(verify(s)).contains("head_hash"));
    // The balance is not the balance after the last movement.
    let mut s = unsigned();
    s.balance = amount("1");
    assert!(invalid(verify(s)).contains("balance"));
}

#[test]
fn a_hash_value_that_breaks_the_chain_is_refused() {
    let mut s = unsigned();
    s.movements[2].prev_hash = Some(Hash {
        r#type: Algorithm::Sha3_256.type_bytes(),
        value: vec![1; 32],
    });
    assert!(invalid(verify(s)).contains("hang"));
    // A hash with a value that is not as long as its type is not a hash.
    let mut s = unsigned();
    s.head_hash = Some(Hash {
        r#type: b2(),
        value: vec![1; 5],
    });
    assert!(invalid(verify(s)).contains("head_hash"));
    // A type that this code does not calculate cannot be checked.
    let mut s = unsigned();
    s.account_ref = Some(Hash {
        r#type: vec![9; 32],
        value: vec![9; 32],
    });
    assert!(invalid(verify(s)).contains("not one that this code calculates"));
}

#[test]
fn a_movement_after_a_stop_is_refused() {
    let mut s = unsigned();
    let mut extra = movement(5, 1700001001, "-1", "994969", "statement_query", None, "");
    extra.prev_hash = Some(h(3));
    s.movements.push(extra);
    s.head_seq = 5;
    s.head_hash = Some(movement_hash(&s.movements[4]).unwrap());
    s.balance = amount("994969");
    s.to_seq = 0;
    let mut r = request();
    r.to_seq = 0;
    let text = invalid(statement::verify(&r, &peer_id(), signed(s), None, NOW as i64));
    assert!(text.contains("after a stop"), "{text}");
}

#[test]
fn a_child_bound_that_moves_mu_or_has_no_ref_is_refused() {
    let mut s = unsigned();
    s.movements[1].amount = amount("-1");
    assert!(invalid(verify(rechain(s))).contains("moves MU"));
    let mut s = unsigned();
    s.movements[1].instance_ref = None;
    assert!(invalid(verify(rechain(s))).contains("instance_ref"));
    let mut s = unsigned();
    s.movements[1].kind = kind_policy("child_bound", "starts_seq=not-a-number\n");
    assert!(invalid(verify(rechain(s))).contains("decimal number"));
}

#[test]
fn the_range_of_the_answer_must_be_the_range_of_the_request() {
    let mut s = unsigned();
    s.from_seq = 2;
    assert!(invalid(verify(s)).contains("range"));
    let mut s = unsigned();
    s.to_seq = 3;
    assert!(invalid(verify(s)).contains("range"));
}

#[test]
fn an_answer_with_no_movement_for_a_range_that_the_head_covers_is_refused() {
    let mut s = unsigned();
    s.movements.clear();
    assert!(invalid(verify(s)).contains("no movement"));
}

#[test]
fn fewer_movements_than_the_range_is_paging_and_gives_the_next_seq() {
    // The node gives the first 2 rows of 1..4 and signs the head.
    let mut s = unsigned();
    s.movements.truncate(2);
    let v = verify(s).unwrap();
    assert_eq!(v.movements.len(), 2);
    assert_eq!(v.next_from_seq, Some(3));
}

#[test]
fn a_head_that_goes_back_or_changes_is_refused() {
    let s = signed(unsigned());
    let check = |kept: &KeptHead| {
        statement::verify(&request(), &peer_id(), s.clone(), Some(kept), NOW as i64)
    };
    let ok = KeptHead {
        seq: 2,
        hash: hash_id(&h(1)),
    };
    assert!(check(&ok).is_ok());
    let other = hash_id(&hash::blake2b_256(b"other"));
    let back = KeptHead {
        seq: 9,
        hash: other.clone(),
    };
    assert!(invalid(check(&back)).contains("below"));
    let changed = KeptHead {
        seq: 4,
        hash: other.clone(),
    };
    assert!(invalid(check(&changed)).contains("another hash"));
    let changed = KeptHead {
        seq: 3,
        hash: other,
    };
    assert!(invalid(check(&changed)).contains('3'));
}

#[test]
fn a_head_only_read_checks_the_genesis_of_an_empty_account() {
    let mut r = request();
    r.from_seq = 0;
    r.to_seq = 0;
    let mut s = unsigned();
    s.from_seq = 0;
    s.to_seq = 0;
    s.movements.clear();
    s.head_seq = 0;
    s.head_hash = Some(genesis());
    s.balance = amount("0");
    let check = |s: BalanceStatement| statement::verify(&r, &peer_id(), signed(s), None, NOW as i64);
    assert!(check(s.clone()).is_ok());
    s.head_hash = Some(h(0));
    assert!(invalid(check(s)).contains("genesis"));
    // A read for the head that comes with movements.
    let mut s = unsigned();
    s.from_seq = 0;
    s.to_seq = 0;
    assert!(invalid(check(s)).contains("asked for none"));
}

// ─── The request and its cost ─────────────────────────────────────────────

fn rate(formal: &str, n: &str) -> Rate {
    Rate {
        descriptor: Some(common::descriptor_of(formal)),
        value: amount(n),
        scope: vec![],
        target: vec![],
    }
}

fn peer(rates: Vec<Rate>) -> Peer {
    Peer {
        rates,
        ..Default::default()
    }
}

#[test]
fn the_rates_come_from_the_peer_by_their_formal() {
    let p = peer(vec![
        rate(RATE_STATEMENT_QUERY, "100"),
        rate(RATE_STATEMENT_ROW, "1"),
        rate("name=build", "5"),
    ]);
    assert_eq!(
        Rates::from_peer(&p, common::universe()),
        Some(Rates {
            query_mu: 100,
            row_mu: 1
        })
    );
    // One rate is missing.
    assert_eq!(
        Rates::from_peer(&peer(vec![rate(RATE_STATEMENT_QUERY, "100")]), common::universe()),
        None
    );
    // The tags do not name a rate: only the formal does.
    let mut by_tag = rate("name=other", "100");
    by_tag.descriptor.as_mut().unwrap().tags = vec!["statement-query".into()];
    assert_eq!(
        Rates::from_peer(&peer(vec![by_tag, rate(RATE_STATEMENT_ROW, "1")]), common::universe()),
        None
    );
    // A rate that is not a decimal integer, or that has a leading zero (rule 5.2).
    for bad in ["x", "007", "00", "+5"] {
        assert_eq!(
            Rates::from_peer(&peer(vec![
                rate(RATE_STATEMENT_QUERY, bad),
                rate(RATE_STATEMENT_ROW, "1")
            ]), common::universe()),
            None,
            "{bad:?}"
        );
    }
    // A rate with a scope is not the general rate.
    let mut scoped = rate(RATE_STATEMENT_QUERY, "100");
    scoped.scope = vec![1];
    assert_eq!(
        Rates::from_peer(&peer(vec![scoped, rate(RATE_STATEMENT_ROW, "1")]), common::universe()),
        None
    );
    assert_eq!(Rates::from_peer(&Peer::default(), common::universe()), None);
}

#[test]
fn the_maximum_cost_follows_the_doc() {
    let rates = Rates {
        query_mu: 100,
        row_mu: 1,
    };
    // 4 rows, 16 hops: 15 reads of 104.
    assert_eq!(request().max_mu_needed(&rates), 15 * 104);
    // A head only read has no row.
    let mut r = request();
    r.from_seq = 0;
    r.to_seq = 0;
    assert_eq!(r.max_mu_needed(&rates), 15 * 100);
    // 1 and 2 hops are one read.
    r.remaining_hops = 1;
    assert_eq!(r.max_mu_needed(&rates), 100);
    r.remaining_hops = 2;
    assert_eq!(r.max_mu_needed(&rates), 100);
    r.remaining_hops = 3;
    assert_eq!(r.max_mu_needed(&rates), 200);
    // An open range is the limit of the node.
    let mut r = request();
    r.to_seq = 0;
    r.remaining_hops = 2;
    assert_eq!(r.max_mu_needed(&rates), 100 + 1000);
    // A range above the limit is the limit.
    r.from_seq = 1;
    r.to_seq = 5000;
    assert_eq!(r.max_mu_needed(&rates), 100 + 1000);
}

#[test]
fn the_request_is_built_with_all_the_fields() {
    let mut m = request().to_proto().unwrap();
    // The setting reads back through the bibliography of the request.
    let entries = std::mem::take(&mut m.bibliography);
    let bibliography = Bibliography::new(&entries).unwrap();
    let wire = m.policies[0].descriptor.as_mut().unwrap();
    wire.formal = flatten(&bibliography, &wire.formal).unwrap();
    let mut hops = statement::remaining_hops(16);
    hops.descriptor.as_mut().unwrap().tags = wire.tags.clone();
    assert_eq!(
        m,
        BalanceStatementRequest {
            token: "parent-token-1".into(),
            from_seq: 1,
            to_seq: 4,
            instance_ref: Some(child()),
            policies: vec![hops],
            bibliography: Vec::new(),
        }
    );
    let mut none = request();
    none.instance_ref.clear();
    assert_eq!(none.to_proto().unwrap().instance_ref, None);
    let mut bad = request();
    bad.instance_ref = "not a ref".into();
    assert!(matches!(bad.check(), Err(StatementError::BadRequest(_))));
    let mut bad = request();
    bad.remaining_hops = 0;
    assert!(matches!(bad.check(), Err(StatementError::BadRequest(_))));
    let mut bad = request();
    bad.from_seq = 5;
    bad.to_seq = 2;
    assert!(matches!(bad.check(), Err(StatementError::BadRequest(_))));
}

// ─── The call ─────────────────────────────────────────────────────────────

/// Answers each call with fixed parts, and keeps what it got.
struct Fixed {
    answer: Vec<Part>,
    calls: AtomicUsize,
    sent: Mutex<Vec<(String, Vec<Part>)>>,
}

impl Fixed {
    fn new(answer: Vec<Part>) -> Self {
        Fixed {
            answer,
            calls: AtomicUsize::new(0),
            sent: Mutex::new(Vec::new()),
        }
    }
}

impl Transport for Fixed {
    async fn call(
        &self,
        method: &str,
        parts: Vec<Part>,
        _accepted: &[i32],
    ) -> Result<Vec<Part>, WireError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.sent.lock().unwrap().push((method.into(), parts));
        Ok(self.answer.clone())
    }
}

const RATES: Rates = Rates {
    query_mu: 100,
    row_mu: 1,
};

async fn call(t: &Fixed, client: &str, r: &StatementRequest, max_mu: u128) -> Result<statement::VerifiedStatement, StatementError> {
    get_balance_statement(t, &peer_id(), client, r, &RATES, max_mu, None, NOW as i64).await
}

#[tokio::test]
async fn the_call_sends_nothing_over_the_budget() {
    let t = Fixed::new(vec![Part::new(1, signed(unsigned()).encode_to_vec())]);
    let needed = request().max_mu_needed(&RATES);
    match call(&t, "client", &request(), needed - 1).await {
        Err(StatementError::OverBudget { needed: n, max }) => {
            assert_eq!((n, max), (needed, needed - 1))
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(t.calls.load(Ordering::SeqCst), 0, "nothing went out");
    // A bad request goes nowhere either.
    let mut bad = request();
    bad.remaining_hops = 0;
    assert!(call(&t, "client", &bad, u128::MAX).await.is_err());
    assert_eq!(t.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn the_call_sends_one_request_and_gives_the_checked_statement() {
    let t = Fixed::new(vec![Part::new(1, signed(unsigned()).encode_to_vec())]);
    let needed = request().max_mu_needed(&RATES);
    let v = call(&t, "client", &request(), needed).await.unwrap();
    assert_eq!(v.movements.len(), 4);
    assert_eq!(t.calls.load(Ordering::SeqCst), 1);
    let sent = t.sent.lock().unwrap();
    assert_eq!(sent[0].0, "GetBalanceStatement");
    assert_eq!(sent[0].1[0].index, 1);
    assert_eq!(
        BalanceStatementRequest::decode(sent[0].1[0].data.as_slice()).unwrap(),
        request().to_proto().unwrap()
    );
    assert_eq!(sent[0].1[1].index, 2, "the Client is at index 2");
}

#[tokio::test]
async fn the_call_refuses_a_bad_answer_and_does_not_repeat() {
    let mut s = unsigned();
    s.instance_ref = instance_ref_with("other", &b2());
    let t = Fixed::new(vec![Part::new(1, signed(s).encode_to_vec())]);
    let result = call(&t, "c", &request(), u128::MAX).await;
    assert!(matches!(result, Err(StatementError::Invalid(_))), "{result:?}");
    assert_eq!(t.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn the_call_refuses_an_answer_of_a_node_that_ignores_the_field() {
    let mut s = unsigned();
    s.instance_ref = None;
    s.service_id = None;
    let t = Fixed::new(vec![Part::new(1, signed(s).encode_to_vec())]);
    let result = call(&t, "c", &request(), u128::MAX).await;
    assert!(matches!(result, Err(StatementError::NoDescendants)), "{result:?}");
}

#[tokio::test]
async fn the_call_refuses_a_truncated_or_missing_message() {
    let bytes = signed(unsigned()).encode_to_vec();
    let t = Fixed::new(vec![Part::new(1, bytes[..bytes.len() - 20].to_vec())]);
    let result = call(&t, "c", &request(), u128::MAX).await;
    assert!(
        matches!(
            result,
            Err(StatementError::Wire(WireError::Protocol(_))) | Err(StatementError::Invalid(_))
        ),
        "{result:?}"
    );
    let t = Fixed::new(vec![]);
    let result = call(&t, "c", &request(), u128::MAX).await;
    assert!(
        matches!(result, Err(StatementError::Wire(WireError::Protocol(_)))),
        "{result:?}"
    );
}

// ─── The checks that nodo makes, and that a node must not skip ─────────────

#[test]
fn an_answer_for_another_account_is_refused() {
    // A read of the held instance: no instance_ref, the token of the instance.
    let mut r = request();
    r.instance_ref.clear();
    let check = |s: BalanceStatement| statement::verify(&r, &peer_id(), signed(s), None, NOW as i64);
    // The right account is accepted.
    let mut s = unsigned();
    s.instance_ref = None;
    s.service_id = None;
    assert!(check(s).is_ok());
    // A signed statement of another account, with a stop row and its own genesis chain.
    let other = account_ref_with("another-token", &b2()).unwrap();
    let mut s = unsigned();
    s.instance_ref = None;
    s.service_id = None;
    s.account_ref = Some(other.clone());
    let head = chain(&mut s.movements, &genesis_hash(&other).unwrap());
    s.head_hash = Some(head);
    let text = invalid(check(s));
    assert!(text.contains("account"), "{text}");
}

#[tokio::test]
async fn an_answer_for_another_client_account_is_refused() {
    // An empty token reads the account of the client. The gateway knows the client id.
    let mut r = request();
    r.instance_ref.clear();
    r.token.clear();
    let mut s = unsigned();
    s.instance_ref = None;
    s.service_id = None;
    let account = account_ref_with("client-a", &b2()).unwrap();
    s.account_ref = Some(account.clone());
    let head = chain(&mut s.movements, &genesis_hash(&account).unwrap());
    s.head_hash = Some(head);
    let t = Fixed::new(vec![Part::new(1, signed(s).encode_to_vec())]);
    let result = call(&t, "client-a", &r, u128::MAX).await;
    assert!(result.is_ok(), "{result:?}");
    match call(&t, "client-b", &r, u128::MAX).await {
        Err(StatementError::Invalid(text)) => assert!(text.contains("account"), "{text}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_skipped_first_movement_is_refused() {
    // The read asks from 1 up to the head. The node signs 2 to 4 and hides 1.
    let mut r = request();
    r.to_seq = 0;
    let check = |s: BalanceStatement| statement::verify(&r, &peer_id(), signed(s), None, NOW as i64);
    let mut s = unsigned();
    s.to_seq = 0;
    s.movements.remove(0);
    let text = invalid(check(s));
    assert!(text.contains("held and not shown"), "{text}");
    // Only the stop row: the rows before it are hidden.
    let mut s = unsigned();
    s.to_seq = 0;
    s.movements = vec![s.movements[3].clone()];
    let text = invalid(check(s));
    assert!(text.contains("held and not shown"), "{text}");
}

#[test]
fn a_retention_gap_that_the_node_declares_is_accepted_and_shown() {
    // The node says that its oldest row is 2: it deleted row 1. This is a gap, and the
    // verified statement says so.
    let mut r = request();
    r.to_seq = 0;
    let mut s = unsigned();
    s.to_seq = 0;
    s.oldest_seq = 2;
    s.movements.remove(0);
    let v = statement::verify(&r, &peer_id(), signed(s), None, NOW as i64).unwrap();
    assert!(v.gap);
    assert_eq!(v.movements[0].seq, 2);
    // No gap for a read that starts at its first row.
    assert!(!verify(unsigned()).unwrap().gap);
}

#[test]
fn the_first_movement_must_start_from_zero() {
    let mut s = unsigned();
    s.movements[0].balance_after = amount("1000000");
    s.movements[0].amount = amount("5000");
    let text = invalid(verify(rechain(s)));
    assert!(text.contains("start from 0"), "{text}");
}

#[test]
fn a_balance_that_does_not_add_up_is_refused() {
    let mut s = unsigned();
    s.movements[2].balance_after = amount("994971");
    s.movements[3].balance_after = amount("994971");
    s.balance = amount("994971");
    let text = invalid(verify(rechain(s)));
    assert!(text.contains("add up"), "{text}");
}

#[test]
fn a_number_that_is_not_canonical_is_refused() {
    for bad in ["-0", "007", "+0", " 0", "0x0"] {
        let mut s = unsigned();
        s.movements[1].amount = amount(bad);
        let text = invalid(verify(rechain(s)));
        assert!(
            text.contains("canonical") || text.contains("decimal"),
            "{bad}: {text}"
        );
    }
    let mut s = unsigned();
    s.balance = amount("0994970");
    let text = invalid(verify(s));
    assert!(text.contains("canonical"), "{text}");
}

#[test]
fn an_old_or_future_statement_is_refused() {
    let s = signed(unsigned());
    let at = |now: i64| statement::verify(&request(), &peer_id(), s.clone(), None, now);
    // The skew is 120 seconds, both ways.
    assert!(at(NOW as i64 + 120).is_ok());
    assert!(at(NOW as i64 - 120).is_ok());
    assert!(invalid(at(NOW as i64 + 121)).contains("dated"));
    assert!(invalid(at(NOW as i64 - 121)).contains("dated"));
}

#[test]
fn a_movement_dated_after_the_statement_is_refused() {
    let mut s = unsigned();
    s.movements[3].ts = NOW + 1;
    let text = invalid(verify(rechain(s)));
    assert!(text.contains("after the statement"), "{text}");
}

#[test]
fn an_answer_with_more_movements_than_the_read_can_pay_for_is_refused() {
    // The read asks for rows 1 and 2. The node gives 3.
    let mut r = request();
    r.to_seq = 2;
    let mut s = unsigned();
    s.to_seq = 2;
    s.movements.truncate(3);
    s.head_seq = 3;
    let s = rechain(s);
    let text = invalid(statement::verify(&r, &peer_id(), signed(s), None, NOW as i64));
    assert!(text.contains("more movements"), "{text}");
}

#[test]
fn the_debug_text_of_a_request_hides_the_token() {
    let text = format!("{:?}", request());
    assert!(!text.contains("parent-token-1"), "{text}");
    assert!(text.contains(&hash_id(&child())));
}
