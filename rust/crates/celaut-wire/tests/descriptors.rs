//! The descriptors that the library holds as text (`src/descriptors.rs`, `src/catalog_files.rs`) against the files of
//! the contract and against what nodo `policies.make` writes (`tests/data/policy_vectors.json`).
mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use celaut_balancer::descriptors::{CPU, DEVICE_MEMORY, DISK, MEMORY};
use celaut_proto::celaut::{Descriptor, descriptor::Part as FormalPart};
use celaut_wire::catalog_files::FILES;
use celaut_wire::descriptors;
use celaut_wire::flat::write_bibliography;
use celaut_wire::formal::{self, Bibliography};
use prost::Message;
use sha3::{Digest, Sha3_256};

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
fn the_bibliography_of_a_message_is_the_one_that_nodo_writes() {
    let v: serde_json::Value = serde_json::from_str(include_str!("data/policy_vectors.json")).unwrap();
    for (name, authorings) in [
        ("tunnel", vec![descriptors::RECEIPTS, descriptors::REMAINING_HOPS]),
        ("hops", vec![descriptors::REMAINING_HOPS]),
        ("resources", vec![CPU, MEMORY, DISK, DEVICE_MEMORY]),
    ] {
        let mut formals: Vec<Vec<FormalPart>> = authorings.iter().map(|a| vec![formal::text(a.as_bytes())]).collect();
        let mut places: Vec<_> = formals.iter_mut().collect();
        let entries = write_bibliography(&mut places).unwrap();
        let expected = &v[name];
        assert_eq!(entries.len() as u64, expected["entries"].as_u64().unwrap(), "{name}");
        let mut digest = Sha3_256::new();
        for entry in &entries {
            digest.update(entry.encode_to_vec());
        }
        assert_eq!(hex::encode(digest.finalize()), expected["bibliography_sha3_256"].as_str().unwrap(), "{name}");
        let bibliography = Bibliography::new(&entries).unwrap();
        for ((formal, authoring), nodo) in formals.iter().zip(&authorings).zip(expected["formals"].as_array().unwrap()) {
            let bytes = hex::decode(nodo.as_str().unwrap()).unwrap();
            assert_eq!(*formal, Descriptor::decode(bytes.as_slice()).unwrap().parts, "{name}");
            assert_eq!(bibliography.authoring(formal).unwrap(), authoring.as_bytes(), "{name}");
        }
    }
}

#[test]
fn the_local_hashes_are_the_hashes_of_the_descriptors_in_the_catalog() {
    let bibliography = Bibliography::new(common::universe()).unwrap();
    let hash_of = |authoring: &str| {
        let d = common::descriptor_of(authoring);
        bibliography.local_hash(&d.parts).unwrap()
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
