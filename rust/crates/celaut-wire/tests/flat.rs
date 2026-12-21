//! The flat form of a `Peer` that a node signed: each formal is read one time through the bibliography of the
//! `Signed`, and the rest of the code reads the authoring text. The bytes of the files are the ones of nodo.
mod common;

use celaut_proto::celaut::{Amount, Peer, Rate};
use celaut_wire::descriptors::{RATE_STATEMENT_QUERY, RATE_STATEMENT_ROW};
use celaut_wire::formal::Bibliography;
use celaut_wire::signed;
use celaut_wire::statement::{peer_rate, Rates};

const SEED: [u8; 32] = [3; 32];

fn rate(authoring: &str, n: &str) -> Rate {
    Rate {
        descriptor: Some(common::descriptor_of(authoring)),
        value: Some(Amount { n: n.into() }),
        ..Default::default()
    }
}

#[test]
fn a_rate_in_a_signed_peer_is_flat_after_the_read_and_equal_to_the_file() {
    let rates = vec![rate(RATE_STATEMENT_QUERY, "100"), rate(RATE_STATEMENT_ROW, "1")];
    let peer = Peer { rates, ..Default::default() };
    let (signed, id) = common::sign_peer(&peer, &SEED);
    let read = signed::verify::<Peer>(&signed, "celaut.Peer", Some(&id)).unwrap();
    assert!(!read.bibliography.is_empty());
    let bibliography = Bibliography::new(&read.bibliography).unwrap();
    let mut flat = read.message;
    // On the wire the formal holds references. Its authoring text is the text of the file.
    let wire = flat.rates[0].descriptor.clone().unwrap().formal;
    assert!(celaut_wire::flat::authoring(&wire).is_none());
    assert_eq!(bibliography.authoring(&wire).unwrap(), RATE_STATEMENT_QUERY.as_bytes());
    celaut_wire::flat::peer(&mut flat, &bibliography).unwrap();
    let text = celaut_wire::flat::authoring(&flat.rates[0].descriptor.as_ref().unwrap().formal).unwrap();
    assert_eq!(text, RATE_STATEMENT_QUERY.as_bytes());
    // A flat peer needs no bibliography to be read.
    assert_eq!(peer_rate(&flat, &[], RATE_STATEMENT_QUERY), Some(100));
    assert_eq!(Rates::from_peer(&flat, &[]), Some(Rates { query_mu: 100, row_mu: 1 }));
}

#[test]
fn a_formal_that_names_an_entry_that_is_not_there_is_not_flat() {
    let peer = Peer { rates: vec![rate(RATE_STATEMENT_QUERY, "100")], ..Default::default() };
    let (signed, id) = common::sign_peer(&peer, &SEED);
    let read = signed::verify::<Peer>(&signed, "celaut.Peer", Some(&id)).unwrap();
    let empty = Bibliography::new(&[]).unwrap();
    let mut flat = read.message;
    assert!(celaut_wire::flat::peer(&mut flat, &empty).is_err());
}
