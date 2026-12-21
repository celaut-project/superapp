//! The descriptors that the library holds as text (`src/descriptors.rs`, `src/catalog_files.rs`) against the files of
//! the contract and against what nodo `policies.make` writes (`tests/data/policy_vectors.json`).
mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use celaut_proto::celaut::Descriptor;
use celaut_wire::catalog_files::FILES;
use celaut_wire::descriptors::{self, catalog_form};
use celaut_wire::formal::Bibliography;
use prost::Message;

fn walk(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(&path, root, out);
        } else if path.extension().is_some_and(|e| e == "descriptor") {
            out.insert(path.strip_prefix(root).unwrap().to_string_lossy().into_owned());
        }
    }
}

#[test]
fn the_embedded_files_are_the_files_of_the_contract() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("contract/descriptors");
    let mut on_disk = BTreeSet::new();
    walk(&root, &root, &mut on_disk);
    let embedded: BTreeSet<String> = FILES.iter().map(|(rel, _)| rel.to_string()).collect();
    assert_eq!(embedded, on_disk);
    for (rel, bytes) in FILES {
        assert_eq!(std::fs::read(root.join(rel)).unwrap(), *bytes, "{rel}");
    }
}

#[test]
fn the_policies_are_the_ones_that_nodo_writes() {
    let v: serde_json::Value = serde_json::from_str(include_str!("data/policy_vectors.json")).unwrap();
    for (name, authoring) in [("REMAINING_HOPS", descriptors::REMAINING_HOPS), ("RECEIPTS", descriptors::RECEIPTS)] {
        let expected = Descriptor::decode(hex::decode(v[name].as_str().unwrap()).unwrap().as_slice()).unwrap();
        assert_eq!(catalog_form(authoring), expected.formal, "{name}");
    }
}

#[test]
fn the_local_hashes_are_the_hashes_of_the_descriptors_in_the_catalog() {
    let bibliography = Bibliography::new(common::universe()).unwrap();
    let hash_of = |authoring: &str| {
        let d = common::descriptor_of(authoring);
        bibliography.local_hash(&d.formal).unwrap()
    };
    for (stem, authoring) in descriptors::MOVEMENT_KINDS {
        let (_, expected) = descriptors::MOVEMENT_KIND_HASHES.iter().find(|(s, _)| s == &stem).unwrap();
        assert_eq!(&hash_of(authoring), expected, "{stem}");
    }
    for (authoring, expected) in [
        (descriptors::RATE_STATEMENT_QUERY, descriptors::RATE_STATEMENT_QUERY_HASH),
        (descriptors::RATE_STATEMENT_ROW, descriptors::RATE_STATEMENT_ROW_HASH),
        (descriptors::RATE_TUNNEL_OPEN, descriptors::RATE_TUNNEL_OPEN_HASH),
        (descriptors::REMAINING_HOPS, descriptors::REMAINING_HOPS_HASH),
        (descriptors::RECEIPTS, descriptors::RECEIPTS_HASH),
    ] {
        assert_eq!(hash_of(authoring), expected);
    }
}
