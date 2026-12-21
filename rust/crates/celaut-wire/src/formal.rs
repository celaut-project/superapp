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
//! # Three ways to use a descriptor
//!
//! - [`equal`]: two descriptors, each one in its own bibliography, are equal if they have the same
//!   structure. Each pair of entries is compared one time. Tags and prose do not count.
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
use std::collections::HashSet;

use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use celaut_proto::celaut::{formal_part::Part, Descriptor, FormalPart};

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
}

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

/// The references of `parts`, in order, each one time.
fn refs_of(parts: &[FormalPart]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for part in parts {
        if let Some(Part::Ref(index)) = &part.part {
            if !out.contains(index) {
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
        let mut children: Vec<Vec<u32>> = Vec::with_capacity(size);
        for entry in entries {
            check_normal_form(&entry.formal)?;
            let kids = refs_of(&entry.formal);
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
                let waiting: Vec<u32> = refs_of(&entry.formal)
                    .into_iter()
                    .filter(|c| memo.borrow()[*c as usize].is_none())
                    .collect();
                if waiting.is_empty() {
                    let value = self.value_of(&entry.formal, which)?;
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
        let type_hex = id_type();
        let mut out = Vec::new();
        for part in parts {
            match unpack(part)? {
                Kind::Text(bytes) => out.extend_from_slice(bytes),
                Kind::Ref(index) => {
                    let child = self.ids.borrow()[index as usize].ok_or(FormalError::Cycle(index as usize))?;
                    out.extend_from_slice(type_hex.as_bytes());
                    out.push(b':');
                    out.extend_from_slice(hex::encode(child).as_bytes());
                }
            }
        }
        Ok(out)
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

/// True if `a` (in the bibliography `ba`) and `b` (in `bb`) are equal by structure
/// (`formal_parts.equal`): the same number of parts, and part by part: text with text has equal
/// bytes, and a reference with a reference names two equal descriptors. Any other pair is not
/// equal. Each pair of entries is compared one time. Tags and prose do not count.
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
                        todo.push((&ba.entry(rx)?.formal, &bb.entry(ry)?.formal));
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
    let mut parts: Vec<FormalPart> = Vec::new();
    let mut last = 0;
    let mut at = 0;
    while at + ID_LENGTH <= formal.len() {
        if is_id_at(formal, at) {
            let id = String::from_utf8_lossy(&formal[at..at + ID_LENGTH]).into_owned();
            let index = match ids.iter().position(|i| *i == id) {
                Some(index) => index,
                None => {
                    ids.push(id);
                    ids.len() - 1
                }
            };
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
        Descriptor { tags: vec![], prose: String::new(), formal: parts }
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
        let n = 200_000usize;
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
    fn the_authoring_text_names_the_ids_of_the_entries() {
        let entries = chain();
        let bib = Bibliography::new(&entries).unwrap();
        let leaf = authoring_id(b"leaf");
        let mid = authoring_id(format!("mid={leaf}").as_bytes());
        assert_eq!(bib.authoring(&[reference(1)]).unwrap(), mid.clone().into_bytes());
        assert_eq!(bib.authoring(&entries[2].formal).unwrap(), format!("top={mid};{leaf}").into_bytes());
        assert_eq!(bib.id(&entries[1].formal).unwrap(), mid);
        assert!(bib.is_authoring(&entries[1].formal, format!("mid={leaf}").as_bytes()));
        assert!(!bib.is_authoring(&entries[1].formal, b"mid="));
    }

    #[test]
    fn the_local_hash_has_the_form_of_nodo() {
        // formal_parts.local_hash: blake2b-256 of b"T" + 8 bytes of length + text, and of
        // b"R" + the hash of the entry. Checked with the python of nodo (see the test of the
        // contract in tests/signed_contract.rs for a real descriptor).
        let entries = chain();
        let bib = Bibliography::new(&entries).unwrap();
        let leaf = digest(&[b"T".as_slice(), &4u64.to_be_bytes(), b"leaf"].concat());
        assert_eq!(bib.local_hash(&entries[0].formal).unwrap(), hex::encode(leaf));
        let mid = digest(&[b"T".as_slice(), &4u64.to_be_bytes(), b"mid=", b"R", &leaf].concat());
        assert_eq!(bib.local_hash(&entries[1].formal).unwrap(), hex::encode(mid));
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
        assert!(equal(&ba, &a[2].formal, &bb, &b[1].formal).unwrap());
        assert_eq!(ba.local_hash(&a[2].formal).unwrap(), bb.local_hash(&b[1].formal).unwrap());
        assert_eq!(ba.authoring(&a[2].formal).unwrap(), bb.authoring(&b[1].formal).unwrap());
        assert!(!equal(&ba, &a[2].formal, &bb, &b[0].formal).unwrap());
        // A text and a reference are never equal, even if the bytes would be the same.
        let flat = vec![d(vec![t("top=")])];
        let bf = Bibliography::new(&flat).unwrap();
        assert!(!equal(&ba, &a[2].formal, &bf, &flat[0].formal).unwrap());
    }

    #[test]
    fn a_text_that_looks_like_an_id_is_not_a_reference() {
        let id = authoring_id(b"leaf");
        let flat = vec![d(vec![text(format!("x={id}").as_bytes())])];
        let bib = Bibliography::new(&flat).unwrap();
        let entries = vec![d(vec![t("leaf")]), d(vec![t("x="), reference(0)])];
        let other = Bibliography::new(&entries).unwrap();
        // Same authoring text, different structure.
        assert_eq!(bib.authoring(&flat[0].formal).unwrap(), other.authoring(&entries[1].formal).unwrap());
        assert!(!equal(&bib, &flat[0].formal, &other, &entries[1].formal).unwrap());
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
