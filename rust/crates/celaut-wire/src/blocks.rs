//! The blocks that the app holds, for the calls whose messages carry the documents of a bibliography as
//! bee-rpc blocks.
//!
//! nodo sends the text of a document, and each large text of a lexicon, as a bee-rpc block
//! (`nodo:src/utils/descriptor_blocks.py`). The id of a block is the SHA3-256 of its text. The app holds
//! these documents: they are the files of `contract/descriptors/` ([`crate::catalog`]). A call with
//! [`HeldBlocks`] and `block_skip` asks the node not to send them. The parser takes their text from the
//! store, so the message that the caller reads has the same bytes as the inline form.
//!
//! This changes only the transport. The contract, the signature and the ids do not change.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use bee_rpc::buffer::buffer::Head;
use bee_rpc::buffer::Buffer;
use bee_rpc::frame::BlockStore;
use bee_rpc::hash::HashAlgorithm;
use bee_rpc::pointer::block_pointer;
use celaut_proto::celaut::formal_part::Part;
use celaut_proto::celaut::{Descriptor, Payment};
use prost::Message;

use crate::catalog::Catalog;

/// A text part of this size or more can be a block. nodo uses 512 bytes for a document or a lexicon
/// (`MIN_DOCUMENT_TEXT`). A smaller text always goes inline, so the store does not keep it.
const MIN_BLOCK_TEXT: usize = 512;

/// The calls whose request or answer has blocks. The app asks the node to skip the blocks that it holds.
pub const BLOCK_METHODS: &[&str] = &["GetPeerInfo", "ListPeers", "IntroducePeer", "Payable", "GenerateClient"];

/// The blocks of a set of texts, by id (SHA3-256).
#[derive(Debug, Default, Clone)]
pub struct HeldBlocks {
    blocks: HashMap<Vec<u8>, Arc<Vec<u8>>>,
}

impl HeldBlocks {
    /// A store with no block. A call with it receives each block.
    pub fn empty() -> Self {
        HeldBlocks::default()
    }

    /// The store of the texts in the formals of `catalog`.
    pub fn of_catalog(catalog: &Catalog) -> Self {
        let mut held = HeldBlocks::empty();
        for index in 0..catalog.files().len() {
            for part in catalog.parts_of(index) {
                if let Some(Part::Text(text)) = &part.part {
                    held.insert(text);
                }
            }
        }
        held
    }

    /// The store of the files that this crate holds. It is made one time.
    pub fn embedded() -> Arc<HeldBlocks> {
        static EMBEDDED: OnceLock<Arc<HeldBlocks>> = OnceLock::new();
        EMBEDDED.get_or_init(|| Arc::new(HeldBlocks::of_catalog(Catalog::embedded()))).clone()
    }

    /// Hold `text` if it is large enough to be a block.
    pub fn insert(&mut self, text: &[u8]) {
        if text.len() >= MIN_BLOCK_TEXT {
            let id = HashAlgorithm::Sha3_256.digest(text);
            self.blocks.entry(id).or_insert_with(|| Arc::new(text.to_vec()));
        }
    }

    /// How many blocks the store holds.
    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    /// True if the store holds no block.
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}

impl BlockStore for HeldBlocks {
    fn get(&self, id: &[u8]) -> Option<Vec<u8>> {
        self.blocks.get(id).map(|text| text.as_ref().clone())
    }
}

/// True if the call of `method` with `parts` can use `block_skip`.
///
/// `block_skip` keeps the request open until the answer ends. A handler of nodo that reads the request
/// to its end would wait for that. These handlers stop when they hold what they need
/// (`nodo:src/gateway/client_gate.py`, `parse_with_client_skipping`). `IntroducePeer` and `Payable`
/// stop at the `Client`, so the request must have one with a `client_id` (index 2). `GenerateClient`
/// needs the `Client` (index 1) with the `client_seed`. `GetPeerInfo` and `ListPeers` read at most one
/// message.
pub fn wants_block_skip(method: &str, parts: &[bee_rpc::frame::Part]) -> bool {
    let has = |index: i32| parts.iter().any(|p| p.index == index && !p.data.is_empty());
    match method {
        "GetPeerInfo" | "ListPeers" => true,
        "IntroducePeer" | "Payable" => has(2),
        "GenerateClient" => has(1),
        _ => false,
    }
}

/// A part of a message in block form: bytes, or a block that holds more parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// Bytes of the message.
    Bytes(Vec<u8>),
    /// A block. Its id is the SHA3-256 of the bytes of its parts, with the blocks inside it expanded.
    Block(Vec<Node>),
}

impl Node {
    /// Add the expanded bytes of the node to `out`: the markers are not in them.
    pub fn expand_into(&self, out: &mut Vec<u8>) {
        match self {
            Node::Bytes(bytes) => out.extend_from_slice(bytes),
            Node::Block(parts) => parts.iter().for_each(|p| p.expand_into(out)),
        }
    }

    /// The expanded bytes of `nodes`.
    pub fn expansion(nodes: &[Node]) -> Vec<u8> {
        let mut out = Vec::new();
        nodes.iter().for_each(|n| n.expand_into(&mut out));
        out
    }
}

fn marker(id: &[u8]) -> Buffer {
    Buffer {
        block: Some(block_pointer(id, HashAlgorithm::Sha3_256, false)),
        ..Default::default()
    }
}

fn push_node(node: &Node, out: &mut Vec<Buffer>) {
    match node {
        Node::Bytes(bytes) => {
            for chunk in bytes.chunks(bee_rpc::CHUNK_SIZE) {
                out.push(Buffer { chunk: Some(chunk.to_vec()), ..Default::default() });
            }
        }
        Node::Block(parts) => {
            let id = HashAlgorithm::Sha3_256.digest(&Node::expansion(parts));
            out.push(marker(&id));
            parts.iter().for_each(|p| push_node(p, out));
            out.push(marker(&id));
        }
    }
}

/// The Buffers of one message with the head `index`: its parts in order, a start marker and an end marker
/// for each block, and the separator. The reader gets the expansion of `nodes` as the message.
pub fn message_buffers(index: i32, nodes: &[Node]) -> Vec<Buffer> {
    let mut out = vec![Buffer { head: Some(Head { index, partitions: Vec::new() }), ..Default::default() }];
    nodes.iter().for_each(|n| push_node(n, &mut out));
    out.push(Buffer { separator: Some(true), ..Default::default() });
    out
}

fn varint(mut value: usize, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A field with a length, up to its content: the tag and the length.
fn field_head(tag: u8, length: usize) -> Vec<u8> {
    let mut out = vec![tag];
    varint(length, &mut out);
    out
}

/// The bibliography of a message as the parts of one block, with each text of `MIN_BLOCK_TEXT` bytes or
/// more as a block inside it. The expansion of the result is the bytes of the field `bibliography`
/// (`repeated Descriptor`, tag 0x2A of the field 5 of `Payment`). `None` if no text is large enough.
fn bibliography_nodes(bibliography: &[Descriptor], field_tag: u8) -> Option<Vec<Node>> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut any = false;
    for entry in bibliography {
        let mut head = field_head(field_tag, entry.encoded_len());
        let without_formal = Descriptor { formal: Vec::new(), ..entry.clone() };
        head.extend_from_slice(&without_formal.encode_to_vec());
        nodes.push(Node::Bytes(head));
        for part in &entry.formal {
            match &part.part {
                Some(Part::Text(text)) if text.len() >= MIN_BLOCK_TEXT => {
                    // The field `formal` (3) holds a FormalPart: the field `text` (1) and its bytes.
                    let inner = field_head(0x0A, text.len());
                    let mut head = field_head(0x1A, inner.len() + text.len());
                    head.extend_from_slice(&inner);
                    nodes.push(Node::Bytes(head));
                    nodes.push(Node::Block(vec![Node::Bytes(text.clone())]));
                    any = true;
                }
                _ => {
                    let bytes = part.encode_to_vec();
                    let mut field = field_head(0x1A, bytes.len());
                    field.extend_from_slice(&bytes);
                    nodes.push(Node::Bytes(field));
                }
            }
        }
    }
    any.then_some(nodes)
}

/// The block form of a `Payment`: the bytes before the bibliography, then one block that holds the
/// bibliography, with the large texts as blocks inside it. This is the form that nodo sends for a message
/// that ends with a bibliography (`nodo:src/utils/descriptor_blocks.py`, `_tail_to_wire`). The node can ask
/// the app to skip each block that it holds. The expansion is `payment.encode_to_vec()`.
///
/// `None` if the payment has no text of `MIN_BLOCK_TEXT` bytes or more, or if the form does not give the
/// same bytes. The caller then sends the inline form, which is always valid.
pub fn payment_nodes(payment: &Payment) -> Option<Vec<Node>> {
    if payment.bibliography.is_empty() {
        return None;
    }
    let tail_nodes = bibliography_nodes(&payment.bibliography, 0x2A)?;
    let full = payment.encode_to_vec();
    let tail_len = Payment { bibliography: payment.bibliography.clone(), ..Default::default() }.encoded_len();
    let first = full.get(..full.len().checked_sub(tail_len)?)?.to_vec();
    let nodes = vec![Node::Bytes(first), Node::Block(tail_nodes)];
    (Node::expansion(&nodes) == full).then_some(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bee_rpc::frame::Part as BeePart;

    #[test]
    fn the_embedded_store_holds_the_documents_by_their_sha3_256() {
        let held = HeldBlocks::embedded();
        assert!(!held.is_empty());
        let stone = Catalog::embedded().files().iter().find(|f| f.rel == "documents/stone.descriptor").unwrap();
        let index = Catalog::embedded().index_of_rel(&stone.rel).unwrap();
        let text = match &Catalog::embedded().parts_of(index)[0].part {
            Some(Part::Text(text)) => text.clone(),
            _ => panic!("the stone is one text"),
        };
        assert!(text.len() > 100_000);
        let id = HashAlgorithm::Sha3_256.digest(&text);
        assert_eq!(held.get(&id), Some(text));
        assert_eq!(held.get(&[0u8; 32]), None);
    }

    #[test]
    fn a_small_text_is_not_held() {
        let mut held = HeldBlocks::empty();
        held.insert(&[1u8; MIN_BLOCK_TEXT - 1]);
        assert!(held.is_empty());
        held.insert(&[1u8; MIN_BLOCK_TEXT]);
        assert_eq!(held.len(), 1);
    }

    #[test]
    fn block_skip_needs_a_client_where_the_handler_stops_at_the_client() {
        let client = |index| BeePart::new(index, b"x".to_vec());
        assert!(wants_block_skip("GetPeerInfo", &[]));
        assert!(wants_block_skip("ListPeers", &[client(1)]));
        assert!(wants_block_skip("GenerateClient", &[client(2), client(1)]));
        assert!(!wants_block_skip("GenerateClient", &[client(2)]));
        assert!(wants_block_skip("Payable", &[client(1), client(2)]));
        assert!(!wants_block_skip("Payable", &[client(1)]));
        assert!(!wants_block_skip("IntroducePeer", &[client(1), BeePart::new(2, vec![])]));
        assert!(!wants_block_skip("StopService", &[client(1), client(2)]));
    }
}
