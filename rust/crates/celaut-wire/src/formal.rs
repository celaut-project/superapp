//! The formal of a `Descriptor` as a list of parts (`FormalPart` of `celaut.proto`).
//!
//! On the wire a formal is a list of parts. A part is text, or a reference: an index into the
//! bibliography of the artifact that holds the descriptor (`Service`, `Signed.Body`, `Payment`).
//! A reference holds no digest. This module is the port of nodo `src/utils/formal_parts.py`.
//! It has pure functions on parts and on a bibliography. It reads no file.
//!
//! # The rules of an artifact
//!
//! [`Bibliography::new`] checks the rules that a reader checks before it uses an artifact:
//!
//! - each formal is in normal form: no empty text part, no two text parts in a row, no part that
//!   is neither text nor reference ([`check_normal_form`]);
//! - each reference is an index in range;
//! - the graph of the references has no cycle.
//!
//! The searches use an explicit stack. A bibliography of many megabytes, with long chains of
//! references, does not use the stack of the thread.
//!
//! # The limits
//!
//! The data comes from a node that can be hostile. A reference is a few bytes on the wire and its id is
//! [`ID_LENGTH`] bytes of text. [`MAX_ENTRIES`], [`MAX_REFS`] and [`MAX_AUTHORING`] put a limit on the
//! memory and on the time. They are not rules of nodo. Each one is much larger than what the
//! descriptors of nodo need. The sizes in their comments are the ones of the 393 descriptor files of
//! `contract/descriptors` in nodo ad575e89. The app embeds only a part of these files.
//!
//! No limit is on the bytes of a bibliography. It holds the documents that the descriptors name, so a
//! real one has many megabytes (the longest document is 49 MB, the largest closure is 128 MB).
//!
//! # Three ways to use a descriptor
//!
//! - [`equal`]: two descriptors, each one in its own bibliography, are equal if they have the same
//!   structure. Each pair of entries is compared one time. 
//! - [`Bibliography::authoring`]: the authoring text of a formal. It is the text of a
//!   descriptor file of nodo, where each reference is the id `<type>:<digest>` of the entry that
//!   it names. The id of an entry is the id of its own authoring text, so the text is unique.
//!   The ids of all the files of the contract are Blake2b-256. A reader that holds the authoring
//!   text of a descriptor that it knows can compare it with the text of a formal that it reads.
//! - [`Bibliography::local_hash`]: the local hash of nodo (`formal_parts.local_hash`). It is not
//!   a part of the contract and it is never sent. Nodo puts it in the hash of a
//!   `BalanceMovement` in place of the descriptor of the kind, so a reader needs the same value
//!   to check the chain of a statement.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use celaut_proto::celaut::{descriptor::part::Part, Descriptor, descriptor::Part as FormalPart};

/// A list of parts or a bibliography that breaks a rule of the contract.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FormalError {
    /// A part has no text and no reference.
    #[error("a part has no text and no reference")]
    EmptyPart,
    /// A text part has no bytes.
    #[error("a text part is empty")]
    EmptyText,
    /// Two text parts follow each other.
    #[error("two text parts are in a row")]
    TwoTexts,
    /// A reference is not an index of the bibliography.
    #[error("a ref is {index}, and the bibliography has {size} entries")]
    OutOfRange {
        /// The index of the reference.
        index: u32,
        /// The number of entries.
        size: usize,
    },
    /// The references of the bibliography go round.
    #[error("the references have a cycle at entry {0}")]
    Cycle(usize),
    /// The bibliography has more than [`MAX_ENTRIES`] entries.
    #[error("the bibliography has {size} entries, and the limit is {MAX_ENTRIES}")]
    TooManyEntries {
        /// The number of entries.
        size: usize,
    },
    /// A formal has more than [`MAX_REFS`] references.
    #[error("a formal has more than {MAX_REFS} references")]
    TooManyRefs,
    /// The authoring text of a formal is longer than [`MAX_AUTHORING`].
    #[error("the authoring text of a formal is longer than {MAX_AUTHORING} bytes")]
    AuthoringTooLong,
    /// The flat formals of one message are longer than [`crate::flat::MAX_FLAT_TEXT`] in total.
    #[error("the flat formals of the message are longer than {} bytes", crate::flat::MAX_FLAT_TEXT)]
    FlatTooLong,
}

/// The most entries of a bibliography. All the descriptor files of nodo are 393, and the largest closure
/// is 67 entries. The reader of a service (`celaut-client`) has the same limit.
pub const MAX_ENTRIES: usize = 64 * 1024;

/// The most reference parts in one formal, with the repeated ones. No descriptor of nodo has more than 30.
/// With this limit the ids of one formal are 132 KB at most.
pub const MAX_REFS: usize = 1024;

/// The most bytes of the authoring text of the formal of a place. The longest formal of a file of nodo that is
/// not a document is 109 KB. A document is longer (49 MB at most), but it is an entry: a place names it by its
/// id. The text of an entry that is only hashed for its id has no limit of its own.
pub const MAX_AUTHORING: usize = 4 * 1024 * 1024;

/// The type of an id: the digest of an empty input with Blake2b-256, in lowercase hexadecimal.
pub fn id_type() -> &'static str {
    static TYPE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TYPE.get_or_init(|| hex::encode(digest(&[])))
}

fn digest(data: &[u8]) -> [u8; 32] {
    let mut hasher = Blake2b::<U32>::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// The Blake2b-256 digest of `data` in lowercase hexadecimal.
pub fn digest_hex(data: &[u8]) -> String {
    hex::encode(digest(data))
}

/// The id of an authoring formal: `<type>:<digest>`, with Blake2b-256 (`formal_parts.authoring_id`).
pub fn authoring_id(formal: &[u8]) -> String {
    format!("{}:{}", id_type(), hex::encode(digest(formal)))
}

/// The length of an id in the text of a formal: two digests and the colon.
pub const ID_LENGTH: usize = 129;

/// A part as text or as a reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind<'a> {
    /// Bytes of the formal.
    Text(&'a [u8]),
    /// An index into the bibliography.
    Ref(u32),
}

/// The kind of a part (`formal_parts.unpack`).
pub fn unpack(part: &FormalPart) -> Result<Kind<'_>, FormalError> {
    match &part.part {
        Some(Part::Text(text)) => Ok(Kind::Text(text)),
        Some(Part::Ref(index)) => Ok(Kind::Ref(*index)),
        None => Err(FormalError::EmptyPart),
    }
}

/// A text part.
pub fn text(bytes: &[u8]) -> FormalPart {
    FormalPart { part: Some(Part::Text(bytes.to_vec())) }
}

/// A reference part.
pub fn reference(index: u32) -> FormalPart {
    FormalPart { part: Some(Part::Ref(index)) }
}

/// `parts` in normal form: no empty text, no two texts in a row (`formal_parts.normalize`).
/// A part with no text and no reference is dropped.
pub fn normalize(parts: impl IntoIterator<Item = FormalPart>) -> Vec<FormalPart> {
    let mut out: Vec<FormalPart> = Vec::new();
    for part in parts {
        match part.part {
            Some(Part::Text(bytes)) => {
                if bytes.is_empty() {
                    continue;
                }
                if let Some(FormalPart { part: Some(Part::Text(last)) }) = out.last_mut() {
                    last.extend_from_slice(&bytes);
                    continue;
                }
                out.push(FormalPart { part: Some(Part::Text(bytes)) });
            }
            Some(Part::Ref(index)) => out.push(reference(index)),
            None => {}
        }
    }
    out
}

/// Check that `parts` are in normal form (`formal_parts.check_normal_form`).
pub fn check_normal_form(parts: &[FormalPart]) -> Result<(), FormalError> {
    check_ref_count(parts)?;
    let mut previous_text = false;
    for part in parts {
        match unpack(part)? {
            Kind::Text(bytes) => {
                if bytes.is_empty() {
                    return Err(FormalError::EmptyText);
                }
                if previous_text {
                    return Err(FormalError::TwoTexts);
                }
                previous_text = true;
            }
            Kind::Ref(_) => previous_text = false,
        }
    }
    Ok(())
}

/// Check that `parts` have no more than [`MAX_REFS`] references.
fn check_ref_count(parts: &[FormalPart]) -> Result<(), FormalError> {
    let refs = parts.iter().filter(|p| matches!(p.part, Some(Part::Ref(_))));
    if refs.take(MAX_REFS + 1).count() > MAX_REFS {
        return Err(FormalError::TooManyRefs);
    }
    Ok(())
}

/// The authoring text of `parts`. `id` gives the digest of the entry that a reference names. The length is
/// checked before the bytes are written.
fn write_authoring(
    parts: &[FormalPart],
    id: impl Fn(u32) -> Result<[u8; 32], FormalError>,
) -> Result<Vec<u8>, FormalError> {
    let mut out = Vec::new();
    for part in parts {
        let kind = unpack(part)?;
        let add = match kind {
            Kind::Text(bytes) => bytes.len(),
            Kind::Ref(_) => ID_LENGTH,
        };
        if add > MAX_AUTHORING - out.len() {
            return Err(FormalError::AuthoringTooLong);
        }
        match kind {
            Kind::Text(bytes) => out.extend_from_slice(bytes),
            Kind::Ref(index) => {
                let digest = id(index)?;
                out.extend_from_slice(id_type().as_bytes());
                out.push(b':');
                out.extend_from_slice(hex::encode(digest).as_bytes());
            }
        }
    }
    Ok(out)
}

/// The references of `parts`, in order, each one time.
fn refs_of(parts: &[FormalPart]) -> Vec<u32> {
    let mut seen: HashSet<u32> = HashSet::new();
    let mut out: Vec<u32> = Vec::new();
    for part in parts {
        if let Some(Part::Ref(index)) = &part.part {
            if seen.insert(*index) {
                out.push(*index);
            }
        }
    }
    out
}

/// A bibliography that passed the rules of an artifact, with a memory of the ids and of the local
/// hashes that it has calculated. Build it one time for each artifact that you read.
#[derive(Debug)]
pub struct Bibliography<'a> {
    entries: &'a [Descriptor],
    ids: RefCell<Vec<Option<[u8; 32]>>>,
    hashes: RefCell<Vec<Option<[u8; 32]>>>,
}

/// Which value to calculate for an entry.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Id,
    Hash,
}

impl<'a> Bibliography<'a> {
    /// Check `entries`: normal form, each reference in range, no cycle
    /// (`formal_parts.validate` and `check_acyclic`).
    pub fn new(entries: &'a [Descriptor]) -> Result<Self, FormalError> {
        let size = entries.len();
        if size > MAX_ENTRIES {
            return Err(FormalError::TooManyEntries { size });
        }
        let mut children: Vec<Vec<u32>> = Vec::with_capacity(size);
        for entry in entries {
            check_normal_form(&entry.parts)?;
            let kids = refs_of(&entry.parts);
            if let Some(bad) = kids.iter().find(|k| usize::try_from(**k).map_or(true, |k| k >= size)) {
                return Err(FormalError::OutOfRange { index: *bad, size });
            }
            children.push(kids);
        }
        // 0 new, 1 on the path, 2 done.
        let mut state = vec![0u8; size];
        for start in 0..size {
            if state[start] != 0 {
                continue;
            }
            state[start] = 1;
            let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
            while let Some((node, next)) = stack.last().copied() {
                match children[node].get(next) {
                    Some(&child) => {
                        if let Some(top) = stack.last_mut() {
                            top.1 += 1;
                        }
                        let child = child as usize;
                        match state[child] {
                            1 => return Err(FormalError::Cycle(child)),
                            0 => {
                                state[child] = 1;
                                stack.push((child, 0));
                            }
                            _ => {}
                        }
                    }
                    None => {
                        state[node] = 2;
                        stack.pop();
                    }
                }
            }
        }
        Ok(Bibliography {
            entries,
            ids: RefCell::new(vec![None; size]),
            hashes: RefCell::new(vec![None; size]),
        })
    }

    /// The entries.
    pub fn entries(&self) -> &'a [Descriptor] {
        self.entries
    }

    /// Check that the formal of a place of the artifact (not an entry) is in normal form and that
    /// each of its references is in range.
    pub fn check_place(&self, parts: &[FormalPart]) -> Result<(), FormalError> {
        check_normal_form(parts)?;
        for part in parts {
            if let Some(Part::Ref(index)) = &part.part {
                self.entry(*index)?;
            }
        }
        Ok(())
    }

    fn entry(&self, index: u32) -> Result<&'a Descriptor, FormalError> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.entries.get(i))
            .ok_or(FormalError::OutOfRange { index, size: self.entries.len() })
    }

    /// Calculate the value of each entry that `roots` name, children first, with no recursion.
    fn fill(&self, roots: &[u32], which: Value) -> Result<(), FormalError> {
        let memo = match which {
            Value::Id => &self.ids,
            Value::Hash => &self.hashes,
        };
        for &root in roots {
            self.entry(root)?;
            let mut stack: Vec<u32> = vec![root];
            while let Some(&node) = stack.last() {
                let at = node as usize;
                if memo.borrow()[at].is_some() {
                    stack.pop();
                    continue;
                }
                let entry = self.entry(node)?;
                let waiting: Vec<u32> = refs_of(&entry.parts)
                    .into_iter()
                    .filter(|c| memo.borrow()[*c as usize].is_none())
                    .collect();
                if waiting.is_empty() {
                    let value = self.value_of(&entry.parts, which)?;
                    memo.borrow_mut()[at] = Some(value);
                    stack.pop();
                } else {
                    stack.extend(waiting);
                }
            }
        }
        Ok(())
    }

    /// The value of `parts`, when the entries that it names have theirs.
    fn value_of(&self, parts: &[FormalPart], which: Value) -> Result<[u8; 32], FormalError> {
        let mut hasher = Blake2b::<U32>::new();
        let type_hex = id_type();
        for part in parts {
            match unpack(part)? {
                Kind::Text(bytes) => {
                    if which == Value::Hash {
                        hasher.update(b"T");
                        hasher.update((bytes.len() as u64).to_be_bytes());
                    }
                    hasher.update(bytes);
                }
                Kind::Ref(index) => {
                    self.entry(index)?;
                    let child = match which {
                        Value::Id => self.ids.borrow()[index as usize],
                        Value::Hash => self.hashes.borrow()[index as usize],
                    }
                    .ok_or(FormalError::Cycle(index as usize))?;
                    match which {
                        Value::Id => {
                            hasher.update(type_hex.as_bytes());
                            hasher.update(b":");
                            hasher.update(hex::encode(child).as_bytes());
                        }
                        Value::Hash => {
                            hasher.update(b"R");
                            hasher.update(child);
                        }
                    }
                }
            }
        }
        Ok(hasher.finalize().into())
    }

    fn roots(parts: &[FormalPart]) -> Vec<u32> {
        refs_of(parts)
    }

    /// The authoring text of `parts`: each reference becomes the id of the entry that it names
    /// (`formal_parts.from_parts`). A document (`[text, ref(stone)]`) is written in the same way:
    /// its bytes, then the id of its stone.
    pub fn authoring(&self, parts: &[FormalPart]) -> Result<Vec<u8>, FormalError> {
        self.check_place(parts)?;
        self.fill(&Self::roots(parts), Value::Id)?;
        write_authoring(parts, |index| {
            self.ids.borrow()[index as usize].ok_or(FormalError::Cycle(index as usize))
        })
    }

    /// The id of the authoring text of `parts`: `<type>:<digest>`.
    pub fn id(&self, parts: &[FormalPart]) -> Result<String, FormalError> {
        self.check_place(parts)?;
        self.fill(&Self::roots(parts), Value::Id)?;
        Ok(format!("{}:{}", id_type(), hex::encode(self.value_of(parts, Value::Id)?)))
    }

    /// The local hash of `parts` as lowercase hexadecimal (`formal_parts.local_hash`, algorithm
    /// `blake2b-256`). Two equal descriptors give the same hash in any bibliography. It is for
    /// an index of this node, and for the hash of a movement. It is not for the wire.
    pub fn local_hash(&self, parts: &[FormalPart]) -> Result<String, FormalError> {
        self.check_place(parts)?;
        self.fill(&Self::roots(parts), Value::Hash)?;
        Ok(hex::encode(self.value_of(parts, Value::Hash)?))
    }

    /// True if the authoring text of `parts` is `authoring`. A formal that breaks a rule is not
    /// equal to any text.
    pub fn is_authoring(&self, parts: &[FormalPart], authoring: &[u8]) -> bool {
        self.authoring(parts).is_ok_and(|text| text == authoring)
    }
}

/// What can write the authoring text of the formal of a place: a [`Bibliography`], or the [`Ids`] of one.
pub trait Authoring {
    /// The authoring text of `parts`, as [`Bibliography::authoring`].
    fn authoring(&self, parts: &[FormalPart]) -> Result<Vec<u8>, FormalError>;
    /// The local hash of `parts`, as [`Bibliography::local_hash`].
    fn local_hash(&self, parts: &[FormalPart]) -> Result<String, FormalError>;
}

impl Authoring for Bibliography<'_> {
    fn authoring(&self, parts: &[FormalPart]) -> Result<Vec<u8>, FormalError> {
        Bibliography::authoring(self, parts)
    }

    fn local_hash(&self, parts: &[FormalPart]) -> Result<String, FormalError> {
        Bibliography::local_hash(self, parts)
    }
}

/// An entry of a bibliography that is kept for its id only, and is built as it arrives. The bytes of
/// its first text part go into the hash and are not kept, so a document of many megabytes costs no
/// memory. Only what comes after that text is kept.
#[derive(Default)]
pub struct EntryDigest {
    head: Blake2b<U32>,
    /// The start of the local hash: `head` with the tag and the length of that text.
    head_hash: Blake2b<U32>,
    tail: Vec<FormalPart>,
    in_head: bool,
}

impl EntryDigest {
    /// Start a text part of `len` bytes. It gives an error if the part breaks the normal form. Then give
    /// the bytes to [`EntryDigest::text_chunk`].
    pub fn start_text(&mut self, len: u64) -> Result<(), FormalError> {
        if len == 0 {
            return Err(FormalError::EmptyText);
        }
        match self.tail.last() {
            Some(FormalPart { part: Some(Part::Text(_)) }) => return Err(FormalError::TwoTexts),
            Some(_) => self.tail.push(text(&[])),
            None if self.in_head => return Err(FormalError::TwoTexts),
            None => {
                self.in_head = true;
                self.head_hash.update(b"T");
                self.head_hash.update(len.to_be_bytes());
            }
        }
        Ok(())
    }

    /// Bytes of the text part that [`EntryDigest::start_text`] started. It gives the number of bytes that
    /// the entry kept in memory.
    pub fn text_chunk(&mut self, bytes: &[u8]) -> usize {
        match self.tail.last_mut() {
            Some(FormalPart { part: Some(Part::Text(last)) }) => {
                last.extend_from_slice(bytes);
                bytes.len()
            }
            _ => {
                self.head.update(bytes);
                self.head_hash.update(bytes);
                0
            }
        }
    }

    /// A reference part.
    pub fn reference(&mut self, index: u32) {
        self.tail.push(reference(index));
    }
}

/// The ids and the local hashes of the entries of a bibliography, with the same rules as
/// [`Bibliography::new`]. It does not hold the entries, so it cannot compare them.
#[derive(Debug)]
pub struct Ids {
    ids: Vec<[u8; 32]>,
    hashes: Vec<[u8; 32]>,
}

impl Ids {
    /// Calculate the id of each entry, children first, with no recursion. It gives an error for a
    /// reference out of range and for a cycle.
    pub fn new(entries: Vec<EntryDigest>) -> Result<Self, FormalError> {
        let size = entries.len();
        if size > MAX_ENTRIES {
            return Err(FormalError::TooManyEntries { size });
        }
        for entry in &entries {
            check_ref_count(&entry.tail)?;
        }
        let mut ids: Vec<Option<[u8; 32]>> = vec![None; size];
        let mut hashes: Vec<[u8; 32]> = vec![[0; 32]; size];
        let mut on_path = vec![false; size];
        for start in 0..size {
            // Each item is an entry and the next of its parts to look at.
            let mut stack: Vec<(usize, usize)> = vec![(start, 0)];
            while let Some((node, next)) = stack.last_mut() {
                let node = *node;
                if ids[node].is_some() {
                    stack.pop();
                    continue;
                }
                on_path[node] = true;
                if let Some(part) = entries[node].tail.get(*next) {
                    *next += 1;
                    if let Some(Part::Ref(index)) = part.part {
                        let child = usize::try_from(index)
                            .ok()
                            .filter(|c| *c < size)
                            .ok_or(FormalError::OutOfRange { index, size })?;
                        if ids[child].is_none() {
                            if on_path[child] {
                                return Err(FormalError::Cycle(child));
                            }
                            stack.push((child, 0));
                        }
                    }
                    continue;
                }
                let mut hasher = entries[node].head.clone();
                let mut local = entries[node].head_hash.clone();
                for part in &entries[node].tail {
                    match unpack(part)? {
                        Kind::Text(bytes) => {
                            hasher.update(bytes);
                            local.update(b"T");
                            local.update((bytes.len() as u64).to_be_bytes());
                            local.update(bytes);
                        }
                        Kind::Ref(index) => {
                            let child = ids[index as usize].ok_or(FormalError::Cycle(index as usize))?;
                            hasher.update(id_type().as_bytes());
                            hasher.update(b":");
                            hasher.update(hex::encode(child).as_bytes());
                            local.update(b"R");
                            local.update(hashes[index as usize]);
                        }
                    }
                }
                hashes[node] = local.finalize().into();
                ids[node] = Some(hasher.finalize().into());
                on_path[node] = false;
                stack.pop();
            }
        }
        ids.into_iter()
            .enumerate()
            .map(|(i, id)| id.ok_or(FormalError::Cycle(i)))
            .collect::<Result<_, _>>()
            .map(|ids| Ids { ids, hashes })
    }
}

impl Authoring for Ids {
    fn authoring(&self, parts: &[FormalPart]) -> Result<Vec<u8>, FormalError> {
        check_normal_form(parts)?;
        write_authoring(parts, |index| {
            usize::try_from(index)
                .ok()
                .and_then(|i| self.ids.get(i))
                .copied()
                .ok_or(FormalError::OutOfRange { index, size: self.ids.len() })
        })
    }

    fn local_hash(&self, parts: &[FormalPart]) -> Result<String, FormalError> {
        check_normal_form(parts)?;
        let mut hasher = Blake2b::<U32>::new();
        for part in parts {
            match unpack(part)? {
                Kind::Text(bytes) => {
                    hasher.update(b"T");
                    hasher.update((bytes.len() as u64).to_be_bytes());
                    hasher.update(bytes);
                }
                Kind::Ref(index) => {
                    let child = usize::try_from(index)
                        .ok()
                        .and_then(|i| self.hashes.get(i))
                        .ok_or(FormalError::OutOfRange { index, size: self.hashes.len() })?;
                    hasher.update(b"R");
                    hasher.update(child);
                }
            }
        }
        Ok(hex::encode(hasher.finalize()))
    }
}

/// True if `a` (in the bibliography `ba`) and `b` (in `bb`) are equal by structure
/// (`formal_parts.equal`): the same number of parts, and part by part: text with text has equal
/// bytes, and a reference with a reference names two equal descriptors. Any other pair is not
/// equal. Each pair of entries is compared one time. 
pub fn equal(
    ba: &Bibliography<'_>,
    a: &[FormalPart],
    bb: &Bibliography<'_>,
    b: &[FormalPart],
) -> Result<bool, FormalError> {
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut todo: Vec<(&[FormalPart], &[FormalPart])> = vec![(a, b)];
    while let Some((pa, pb)) = todo.pop() {
        if pa.len() != pb.len() {
            return Ok(false);
        }
        for (x, y) in pa.iter().zip(pb) {
            match (unpack(x)?, unpack(y)?) {
                (Kind::Text(tx), Kind::Text(ty)) => {
                    if tx != ty {
                        return Ok(false);
                    }
                }
                (Kind::Ref(rx), Kind::Ref(ry)) => {
                    if seen.insert((rx, ry)) {
                        todo.push((&ba.entry(rx)?.parts, &bb.entry(ry)?.parts));
                    }
                }
                _ => return Ok(false),
            }
        }
    }
    Ok(true)
}

/// The parts of an authoring text, and the ids that its references name
/// (`formal_parts.to_parts`, not for a document). A reference part holds an index into the ids.
/// Each id is listed one time, in the order of the first use. The caller maps the ids to the
/// indexes of its own bibliography. The result is in normal form.
pub fn to_parts(formal: &[u8]) -> (Vec<FormalPart>, Vec<String>) {
    let mut ids: Vec<String> = Vec::new();
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut parts: Vec<FormalPart> = Vec::new();
    let mut last = 0;
    let mut at = 0;
    while at + ID_LENGTH <= formal.len() {
        if is_id_at(formal, at) {
            let id = String::from_utf8_lossy(&formal[at..at + ID_LENGTH]).into_owned();
            let index = *known.entry(id).or_insert_with_key(|id| {
                ids.push(id.clone());
                ids.len() - 1
            });
            parts.push(text(&formal[last..at]));
            parts.push(reference(u32::try_from(index).unwrap_or(u32::MAX)));
            at += ID_LENGTH;
            last = at;
        } else {
            at += 1;
        }
    }
    parts.push(text(&formal[last..]));
    (normalize(parts), ids)
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_lower_hex(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// True if an id (`\b[0-9a-f]{64}:[0-9a-f]{64}\b`) starts at `at`.
pub fn is_id_at(formal: &[u8], at: usize) -> bool {
    let end = at + ID_LENGTH;
    if end > formal.len() {
        return false;
    }
    if at > 0 && is_word(formal[at - 1]) {
        return false;
    }
    if end < formal.len() && is_word(formal[end]) {
        return false;
    }
    is_lower_hex(&formal[at..at + 64]) && formal[at + 64] == b':' && is_lower_hex(&formal[at + 65..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(parts: Vec<FormalPart>) -> Descriptor {
        Descriptor { parts }
    }

    fn t(s: &str) -> FormalPart {
        text(s.as_bytes())
    }

    /// `leaf`, `[text "mid=", ref 0]`, `[text "top=", ref 1, text ";", ref 0]`.
    fn chain() -> Vec<Descriptor> {
        vec![
            d(vec![t("leaf")]),
            d(vec![t("mid="), reference(0)]),
            d(vec![t("top="), reference(1), t(";"), reference(0)]),
        ]
    }

    #[test]
    fn normal_form_refuses_an_empty_text_and_two_texts() {
        assert_eq!(check_normal_form(&[t("a"), reference(0), t("b")]), Ok(()));
        assert_eq!(check_normal_form(&[t("")]), Err(FormalError::EmptyText));
        assert_eq!(check_normal_form(&[t("a"), t("b")]), Err(FormalError::TwoTexts));
        assert_eq!(check_normal_form(&[FormalPart { part: None }]), Err(FormalError::EmptyPart));
    }

    #[test]
    fn normalize_merges_and_drops() {
        let out = normalize(vec![t("a"), t(""), t("b"), reference(1), t("c")]);
        assert_eq!(out, vec![t("ab"), reference(1), t("c")]);
    }

    #[test]
    fn a_reference_out_of_range_is_refused() {
        let entries = vec![d(vec![reference(1)])];
        assert_eq!(Bibliography::new(&entries).unwrap_err(), FormalError::OutOfRange { index: 1, size: 1 });
        let entries = chain();
        let bib = Bibliography::new(&entries).unwrap();
        assert!(bib.authoring(&[reference(3)]).is_err());
        assert!(bib.local_hash(&[reference(9)]).is_err());
    }

    #[test]
    fn a_cycle_is_refused() {
        let entries = vec![d(vec![reference(1)]), d(vec![t("x"), reference(0)])];
        assert!(matches!(Bibliography::new(&entries), Err(FormalError::Cycle(_))));
        let entries = vec![d(vec![reference(0)])];
        assert!(matches!(Bibliography::new(&entries), Err(FormalError::Cycle(_))));
    }

    #[test]
    fn a_bibliography_with_an_entry_that_is_not_normal_is_refused() {
        let entries = vec![d(vec![t("a"), t("b")])];
        assert_eq!(Bibliography::new(&entries).unwrap_err(), FormalError::TwoTexts);
    }

    #[test]
    fn a_long_chain_does_not_use_the_stack() {
        let n = MAX_ENTRIES;
        let mut entries = vec![d(vec![t("end")])];
        for i in 1..n {
            entries.push(d(vec![t("n"), reference(u32::try_from(i - 1).unwrap())]));
        }
        let bib = Bibliography::new(&entries).unwrap();
        let top = [reference(u32::try_from(n - 1).unwrap())];
        assert_eq!(bib.authoring(&top).unwrap().len(), ID_LENGTH);
        assert_eq!(bib.local_hash(&top).unwrap().len(), 64);
    }

    #[test]
    fn a_bibliography_with_too_many_entries_is_refused() {
        let size = MAX_ENTRIES + 1;
        let entries = vec![d(vec![t("x")]); size];
        assert_eq!(Bibliography::new(&entries).unwrap_err(), FormalError::TooManyEntries { size });
        let digests = (0..size).map(|_| EntryDigest::default()).collect();
        assert_eq!(Ids::new(digests).unwrap_err(), FormalError::TooManyEntries { size });
        assert!(Bibliography::new(&entries[1..]).is_ok());
    }

    #[test]
    fn a_formal_with_too_many_references_is_refused() {
        let most = vec![reference(0); MAX_REFS];
        let more = vec![reference(0); MAX_REFS + 1];
        let entries = vec![d(vec![t("leaf")]), d(most.clone())];
        let bib = Bibliography::new(&entries).unwrap();
        assert_eq!(bib.authoring(&most).unwrap().len(), MAX_REFS * ID_LENGTH);
        assert_eq!(bib.authoring(&more), Err(FormalError::TooManyRefs));
        assert_eq!(bib.id(&more), Err(FormalError::TooManyRefs));
        assert_eq!(bib.local_hash(&more), Err(FormalError::TooManyRefs));
        let entries = vec![d(vec![t("leaf")]), d(more.clone())];
        assert_eq!(Bibliography::new(&entries).unwrap_err(), FormalError::TooManyRefs);
        let mut entry = EntryDigest::default();
        (0..=MAX_REFS).for_each(|_| entry.reference(1));
        assert_eq!(Ids::new(vec![entry, EntryDigest::default()]).unwrap_err(), FormalError::TooManyRefs);
        assert_eq!(Ids::new(vec![]).unwrap().authoring(&more), Err(FormalError::TooManyRefs));
    }

    #[test]
    fn a_too_long_authoring_text_is_refused() {
        let entries = vec![d(vec![t("leaf")])];
        let bib = Bibliography::new(&entries).unwrap();
        let ids = Ids::new(vec![EntryDigest::default()]).unwrap();
        let most = [text(&vec![b'a'; MAX_AUTHORING - ID_LENGTH]), reference(0)];
        assert_eq!(bib.authoring(&most).unwrap().len(), MAX_AUTHORING);
        assert_eq!(ids.authoring(&most).unwrap().len(), MAX_AUTHORING);
        let more = [text(&vec![b'a'; MAX_AUTHORING - ID_LENGTH + 1]), reference(0)];
        assert_eq!(bib.authoring(&more), Err(FormalError::AuthoringTooLong));
        assert_eq!(ids.authoring(&more), Err(FormalError::AuthoringTooLong));
        let long = [text(&vec![b'a'; MAX_AUTHORING + 1])];
        assert_eq!(bib.authoring(&long), Err(FormalError::AuthoringTooLong));
    }

    #[test]
    fn the_authoring_text_names_the_ids_of_the_entries() {
        let entries = chain();
        let bib = Bibliography::new(&entries).unwrap();
        let leaf = authoring_id(b"leaf");
        let mid = authoring_id(format!("mid={leaf}").as_bytes());
        assert_eq!(bib.authoring(&[reference(1)]).unwrap(), mid.clone().into_bytes());
        assert_eq!(bib.authoring(&entries[2].parts).unwrap(), format!("top={mid};{leaf}").into_bytes());
        assert_eq!(bib.id(&entries[1].parts).unwrap(), mid);
        assert!(bib.is_authoring(&entries[1].parts, format!("mid={leaf}").as_bytes()));
        assert!(!bib.is_authoring(&entries[1].parts, b"mid="));
    }

    #[test]
    fn the_local_hash_has_the_form_of_nodo() {
        // formal_parts.local_hash: blake2b-256 of b"T" + 8 bytes of length + text, and of
        // b"R" + the hash of the entry. Checked with the python of nodo (see the test of the
        // contract in tests/signed_contract.rs for a real descriptor).
        let entries = chain();
        let bib = Bibliography::new(&entries).unwrap();
        let leaf = digest(&[b"T".as_slice(), &4u64.to_be_bytes(), b"leaf"].concat());
        assert_eq!(bib.local_hash(&entries[0].parts).unwrap(), hex::encode(leaf));
        let mid = digest(&[b"T".as_slice(), &4u64.to_be_bytes(), b"mid=", b"R", &leaf].concat());
        assert_eq!(bib.local_hash(&entries[1].parts).unwrap(), hex::encode(mid));
    }

    #[test]
    fn the_ids_of_entries_that_arrive_in_pieces_are_the_ids_of_the_bibliography() {
        let digest_of = |parts: &[FormalPart]| {
            let mut entry = EntryDigest::default();
            for part in parts {
                match unpack(part).unwrap() {
                    Kind::Text(bytes) => {
                        entry.start_text(bytes.len() as u64).unwrap();
                        bytes.chunks(2).for_each(|c| {
                            entry.text_chunk(c);
                        });
                    }
                    Kind::Ref(index) => entry.reference(index),
                }
            }
            entry
        };
        let entries = chain();
        let ids = Ids::new(entries.iter().map(|e| digest_of(&e.parts)).collect()).unwrap();
        let bib = Bibliography::new(&entries).unwrap();
        for i in 0..3 {
            assert_eq!(ids.authoring(&[reference(i)]), bib.authoring(&[reference(i)]));
        }
        assert!(ids.authoring(&[reference(3)]).is_err());
        let cycle = vec![digest_of(&[reference(1)]), digest_of(&[t("x"), reference(0)])];
        assert!(matches!(Ids::new(cycle), Err(FormalError::Cycle(_))));
        assert!(matches!(Ids::new(vec![digest_of(&[reference(1)])]), Err(FormalError::OutOfRange { .. })));
        let mut entry = digest_of(&[t("a")]);
        assert_eq!(entry.start_text(1), Err(FormalError::TwoTexts));
        assert_eq!(entry.start_text(0), Err(FormalError::EmptyText));
    }

    #[test]
    fn equal_descriptors_in_two_bibliographies_have_one_hash() {
        // The same structure, with the entries in another order.
        let a = chain();
        let b = vec![
            d(vec![t("mid="), reference(2)]),
            d(vec![t("top="), reference(0), t(";"), reference(2)]),
            d(vec![t("leaf")]),
        ];
        let (ba, bb) = (Bibliography::new(&a).unwrap(), Bibliography::new(&b).unwrap());
        assert!(equal(&ba, &a[2].parts, &bb, &b[1].parts).unwrap());
        assert_eq!(ba.local_hash(&a[2].parts).unwrap(), bb.local_hash(&b[1].parts).unwrap());
        assert_eq!(ba.authoring(&a[2].parts).unwrap(), bb.authoring(&b[1].parts).unwrap());
        assert!(!equal(&ba, &a[2].parts, &bb, &b[0].parts).unwrap());
        // A text and a reference are never equal, even if the bytes would be the same.
        let flat = vec![d(vec![t("top=")])];
        let bf = Bibliography::new(&flat).unwrap();
        assert!(!equal(&ba, &a[2].parts, &bf, &flat[0].parts).unwrap());
    }

    #[test]
    fn a_text_that_looks_like_an_id_is_not_a_reference() {
        let id = authoring_id(b"leaf");
        let flat = vec![d(vec![text(format!("x={id}").as_bytes())])];
        let bib = Bibliography::new(&flat).unwrap();
        let entries = vec![d(vec![t("leaf")]), d(vec![t("x="), reference(0)])];
        let other = Bibliography::new(&entries).unwrap();
        // Same authoring text, different structure.
        assert_eq!(bib.authoring(&flat[0].parts).unwrap(), other.authoring(&entries[1].parts).unwrap());
        assert!(!equal(&bib, &flat[0].parts, &other, &entries[1].parts).unwrap());
    }

    #[test]
    fn to_parts_turns_the_ids_into_references() {
        let a = authoring_id(b"a");
        let b = authoring_id(b"b");
        let formal = format!("x={a};y={b};z={a}");
        let (parts, ids) = to_parts(formal.as_bytes());
        assert_eq!(ids, vec![a, b]);
        assert_eq!(
            parts,
            vec![t("x="), reference(0), t(";y="), reference(1), t(";z="), reference(0)]
        );
        assert!(check_normal_form(&parts).is_ok());
        // An id that is a part of a longer word is not an id.
        let (parts, ids) = to_parts(format!("q{}", authoring_id(b"a")).as_bytes());
        assert!(ids.is_empty());
        assert_eq!(parts.len(), 1);
        // An id at the start or at the end of the text gives no empty text.
        let (parts, _) = to_parts(authoring_id(b"a").as_bytes());
        assert_eq!(parts, vec![reference(0)]);
    }
}
