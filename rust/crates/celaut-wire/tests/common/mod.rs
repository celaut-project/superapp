//! What the tests share: the files of the contract as a catalog, and the descriptors of the contract in the form
//! that nodo writes before it makes the bibliography of a message (catalog form: a reference is the index of a file).
//!
//! The catalog holds the files of the library and the closure of the movement kinds, of the rates and of the
//! settings (`tests/contract/descriptors/`, copied by `contract.lock`). The whole catalog is also a bibliography
//! ([`universe`]): a descriptor in catalog form is valid in it.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::OnceLock;

use celaut_proto::celaut::{BalanceStatement, Descriptor, FormalPart, Hash, Peer, Signed};
use celaut_wire::catalog::Catalog;
use celaut_wire::formal::Bibliography;
use celaut_wire::signed::sign_with_places;

/// The catalog of the tests.
pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/contract/descriptors");
        Catalog::with_directories(&[dir.as_path()]).unwrap()
    })
}

/// Each file of the catalog as a descriptor in catalog form: the index of an entry is the index of its file.
pub fn universe() -> &'static [Descriptor] {
    static UNIVERSE: OnceLock<Vec<Descriptor>> = OnceLock::new();
    UNIVERSE.get_or_init(|| {
        let catalog = catalog();
        catalog.files().iter().map(|f| catalog.descriptor(&f.rel).unwrap()).collect()
    })
}

thread_local! {
    static BIBLIOGRAPHY: Bibliography<'static> = Bibliography::new(universe()).unwrap();
}

/// Use the bibliography of [`universe`]. Each thread has its own, with its memory of the hashes.
pub fn with_universe<T>(f: impl FnOnce(&Bibliography<'static>) -> T) -> T {
    BIBLIOGRAPHY.with(f)
}

/// The descriptor with this authoring text (the text of a file after `=== formal`), in catalog form.
pub fn descriptor_of(authoring: &str) -> Descriptor {
    Descriptor {
        tags: vec![],
        prose: String::new(),
        formal: catalog().convert(authoring.as_bytes(), false),
    }
}

/// The hash of a movement in the bibliography of [`universe`].
pub fn movement_hash(m: &celaut_proto::celaut::BalanceMovement) -> Option<Hash> {
    with_universe(|bibliography| celaut_wire::statement::movement_hash(m, bibliography))
}

fn statement_places(s: &mut BalanceStatement) -> Vec<&mut Vec<FormalPart>> {
    s.movements
        .iter_mut()
        .filter_map(|m| m.kind.as_mut().and_then(|k| k.descriptor.as_mut()).map(|d| &mut d.formal))
        .collect()
}

/// Sign a statement whose movements have kinds in catalog form, with the bibliography that nodo would write.
pub fn sign_statement(s: &BalanceStatement, seed: &[u8; 32]) -> (Signed, String) {
    let mut copy = s.clone();
    sign_with_places(catalog(), &mut copy, statement_places, "celaut.BalanceStatement", seed).unwrap()
}

fn peer_places(p: &mut Peer) -> Vec<&mut Vec<FormalPart>> {
    p.rates.iter_mut().filter_map(|r| r.descriptor.as_mut().map(|d| &mut d.formal)).collect()
}

/// Sign a peer whose rates have descriptors in catalog form.
pub fn sign_peer(p: &Peer, seed: &[u8; 32]) -> (Signed, String) {
    let mut copy = p.clone();
    sign_with_places(catalog(), &mut copy, peer_places, "celaut.Peer", seed).unwrap()
}

/// [`sign_statement`] for a statement with no movement: the bibliography holds the closure of the schema and of the
/// scheme only.
pub fn sign_statement_with(s: &BalanceStatement, seed: &[u8; 32]) -> (Signed, String) {
    sign_statement(s, seed)
}
