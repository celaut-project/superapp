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
    b.scheme.as_mut().unwrap().formal = celaut_wire::formal_stub::from_text(b"name=other");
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
