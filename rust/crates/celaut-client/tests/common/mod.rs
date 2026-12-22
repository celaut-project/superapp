//! Shared helpers: the vectors from the nodo code, and a transport with fixed streams.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use bee_rpc::buffer::buffer::Head;
use bee_rpc::buffer::Buffer;
use bee_rpc::frame::{serialize_part, ParseOptions, Parser, Part};
use celaut_proto::celaut::{BalanceMovement, BalanceStatement, Descriptor, FormalPart, Hash, Peer, Signed};
use celaut_wire::catalog::Catalog;
use celaut_wire::formal::Bibliography;
use celaut_wire::signed::sign_with_places;
use celaut_wire::{Transport, WireError};
use prost::Message;
use serde::Deserialize;

#[derive(Deserialize)]
pub struct PowVector {
    pub client_seed: String,
    pub challenge: String,
    pub expires_at: u64,
    pub difficulty: u32,
    pub solution: String,
    pub digest: String,
}

#[derive(Deserialize)]
pub struct PeerVector {
    pub name: String,
    pub peer_hex: String,
    pub public_key: String,
    pub ts: i64,
    pub digest: String,
    pub payload: String,
    pub signature: String,
}

#[derive(Deserialize)]
pub struct Vectors {
    pub identity_seed_hex: String,
    pub public_key: String,
    pub other_public_key: String,
    pub scheme_formal_hex: String,
    pub peers: Vec<PeerVector>,
}

/// The vectors of the proof of work (`vectors/generate_pow.py`).
pub fn pow_vectors() -> Vec<PowVector> {
    serde_json::from_str(include_str!("../vectors/pow_vectors.json")).expect("pow_vectors.json")
}

pub fn vectors() -> Vectors {
    serde_json::from_str(include_str!("../vectors/vectors.json")).expect("vectors.json")
}

impl PeerVector {
    pub fn peer(&self) -> Peer {
        let bytes = hex::decode(&self.peer_hex).expect("hex");
        Peer::decode(bytes.as_slice()).expect("Peer")
    }
}

/// The `Signed` Peer of `peer` by the fixed identity of the vectors, in the form of nodo
/// c2a61f6f (`signed.wrap`, as `celaut_wire::signed::sign_with_seed` writes it).
pub fn signed_peer(peer: &Peer, v: &Vectors) -> Signed {
    let seed: [u8; 32] = hex::decode(&v.identity_seed_hex)
        .expect("seed")
        .try_into()
        .expect("32 bytes");
    let (signed, id) =
        celaut_wire::signed::sign_with_seed(peer, celaut_wire::gateway::PEER_TYPE, vec![], &seed)
            .expect("sign");
    assert_eq!(id, v.public_key);
    signed
}

/// The Buffers of one message as a sender makes them.
pub fn stream_of(index: i32, message: &impl Message) -> Vec<Buffer> {
    serialize_part(&Part::new(index, message.encode_to_vec())).collect()
}

/// The same message cut in chunks of `size` bytes: head, chunks, separator.
pub fn chunked_stream_of(index: i32, message: &impl Message, size: usize) -> Vec<Buffer> {
    let data = message.encode_to_vec();
    let mut out = vec![Buffer {
        head: Some(Head {
            index,
            partitions: Vec::new(),
        }),
        ..Default::default()
    }];
    for piece in data.chunks(size) {
        out.push(Buffer {
            chunk: Some(piece.to_vec()),
            ..Default::default()
        });
    }
    out.push(Buffer {
        separator: Some(true),
        ..Default::default()
    });
    out
}

/// A transport that answers each call with the next fixed stream of Buffers. It parses
/// the stream with the bee-rpc parser, as the real call does, and records each request.
pub struct FixedStreams {
    answers: Mutex<VecDeque<Result<Vec<Buffer>, WireError>>>,
    pub requests: Mutex<Vec<(String, Vec<Part>)>>,
}

impl FixedStreams {
    pub fn new(answers: Vec<Vec<Buffer>>) -> Self {
        FixedStreams {
            answers: Mutex::new(answers.into_iter().map(Ok).collect()),
            requests: Mutex::new(Vec::new()),
        }
    }

    /// [`FixedStreams::new`] where a call can also fail.
    pub fn with_results(answers: Vec<Result<Vec<Buffer>, WireError>>) -> Self {
        FixedStreams {
            answers: Mutex::new(answers.into()),
            requests: Mutex::new(Vec::new()),
        }
    }

    pub fn request(&self, n: usize) -> (String, Vec<Part>) {
        self.requests.lock().expect("lock")[n].clone()
    }

    pub fn calls(&self) -> usize {
        self.requests.lock().expect("lock").len()
    }
}

impl Transport for FixedStreams {
    async fn call(
        &self,
        method: &str,
        parts: Vec<Part>,
        accepted: &[i32],
    ) -> Result<Vec<Part>, WireError> {
        self.requests
            .lock()
            .expect("lock")
            .push((method.to_string(), parts));
        let answer = self
            .answers
            .lock()
            .expect("lock")
            .pop_front()
            .ok_or_else(|| WireError::Call("no more fixed answers".into()))??;
        let mut parser = Parser::new(ParseOptions::accepting(accepted.iter().copied()));
        let mut out = Vec::new();
        for buffer in answer {
            out.extend(
                parser
                    .push(buffer)
                    .map_err(|e| WireError::Call(e.to_string()))?,
            );
        }
        out.extend(
            parser
                .finish()
                .map_err(|e| WireError::Call(e.to_string()))?,
        );
        Ok(out)
    }
}

// ─── The descriptors of a movement kind, in the form that nodo writes ───────────────────────

/// The files of the contract that the kinds of a movement name. They are the ones of the tests of `celaut-wire`
/// (`tests/contract/descriptors/`, copied by `contract.lock`).
pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../celaut-wire/tests/contract/descriptors");
        Catalog::with_directories(&[dir.as_path()]).unwrap()
    })
}

/// Each file of the catalog as a descriptor in catalog form: the index of an entry is the index of its file.
fn universe() -> &'static [Descriptor] {
    static UNIVERSE: OnceLock<Vec<Descriptor>> = OnceLock::new();
    UNIVERSE.get_or_init(|| {
        let catalog = catalog();
        catalog.files().iter().map(|f| catalog.descriptor(&f.rel).unwrap()).collect()
    })
}

thread_local! {
    static BIBLIOGRAPHY: Bibliography<'static> = Bibliography::new(universe()).unwrap();
}

/// The descriptor with this authoring text (the text of a file after `=== formal`), in catalog form.
pub fn descriptor_of(authoring: &str) -> Descriptor {
    Descriptor { tags: vec![], prose: String::new(), formal: catalog().convert(authoring.as_bytes(), false) }
}

/// The hash of a movement whose kind is in catalog form.
pub fn movement_hash(m: &BalanceMovement) -> Option<Hash> {
    BIBLIOGRAPHY.with(|bibliography| celaut_wire::statement::movement_hash(m, bibliography))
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
