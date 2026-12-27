//! What a flat descriptor is: one of the files of the contract, or nothing that this code knows.
//!
//! A `Descriptor` on the wire has only its formal. It has no name. A reader knows a descriptor when its
//! formal is equal to the formal of a file (nodo `src/utils/architecture_match.py`). The client reads
//! each formal in its flat form ([`crate::flat`]), so the comparison is between the flat text and the
//! bytes of the file after `=== formal`. The name of a known descriptor is the first name of its file. An
//! unknown descriptor is shown by the start of its local hash, as nodo shows it (`descriptor_file.label`),
//! never by a name that its sender chose. The local hash of a formal with references cannot be calculated
//! from its flat text: the step that makes it flat gives it to [`keep_local_hash`].
//!
//! The contract has no file for the protocols of the services of this app (`http`, `chat`, `cards`,
//! `reels`). Their formal is one line, `name=<protocol>` ([`APP_PROTOCOLS`]), which is what the packer of
//! nodo writes for `{"formal": {"name": "<protocol>"}}` in a `service.json`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};

use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use celaut_proto::celaut::Descriptor;

include!(concat!(env!("OUT_DIR"), "/known_files.rs"));

const MARKER: &[u8] = b"\n=== formal\n";

/// The protocols that this app defines (`docs/celaut/chat.md`, `cards.md`, `reels.md`).
pub const APP_PROTOCOLS: [&str; 4] = ["http", "chat", "cards", "reels"];

/// A file of the contract.
#[derive(Debug, Clone, Copy)]
pub struct Known {
    /// The path below `contract/descriptors/` of nodo, with no `.descriptor`.
    pub rel: &'static str,
    /// The first name of the line `tags:` of the file.
    pub name: &'static str,
    /// The bytes after `=== formal`, without the last newline.
    pub formal: &'static [u8],
}

/// The files that this code holds, sorted by path.
pub fn files() -> &'static [Known] {
    static FILES_OF: OnceLock<Vec<Known>> = OnceLock::new();
    FILES_OF.get_or_init(|| {
        FILES
            .iter()
            .filter_map(|(path, bytes)| {
                let at = bytes.windows(MARKER.len()).position(|w| w == MARKER)?;
                let formal = bytes.get(at + MARKER.len()..bytes.len().checked_sub(1)?)?;
                let first = std::str::from_utf8(bytes.split(|b| *b == b'\n').next()?).ok()?;
                let name = first.strip_prefix("tags:")?.split(',').next()?.trim();
                Some(Known { rel: path.strip_suffix(".descriptor")?, name, formal })
            })
            .collect()
    })
}

/// The formal of the file `rel`, as authoring text.
pub fn formal(rel: &str) -> Option<&'static [u8]> {
    files().iter().find(|f| f.rel == rel).map(|f| f.formal)
}

/// The file that `d` is, or `None`. A formal that is not flat is no file.
pub fn file_of(d: &Descriptor) -> Option<&'static Known> {
    let text = crate::flat::authoring(&d.parts)?;
    if text.is_empty() {
        return None;
    }
    files().iter().find(|f| f.formal == text)
}

/// The protocol of [`APP_PROTOCOLS`] that `d` is, or `None`.
fn app_protocol(d: &Descriptor) -> Option<&'static str> {
    let text = crate::flat::authoring(&d.parts)?;
    let name = text.strip_prefix(b"name=")?;
    APP_PROTOCOLS.into_iter().find(|p| p.as_bytes() == name)
}

/// The name of `d` if this code knows it: the name of its file, or a protocol of the app.
pub fn known_name(d: &Descriptor) -> Option<&'static str> {
    file_of(d).map(|f| f.name).or_else(|| app_protocol(d))
}

/// True if `d` is the protocol `name`: a file of `protocols/` of the contract, or a protocol of the app.
pub fn is_protocol(d: &Descriptor, name: &str) -> bool {
    is(d, "protocols/", name) || app_protocol(d) == Some(name)
}

/// True if `d` is the descriptor with the name `name`, in the directory `directory` of the contract.
pub fn is(d: &Descriptor, directory: &str, name: &str) -> bool {
    file_of(d).is_some_and(|f| f.name == name && f.rel.starts_with(directory))
}

fn blake(pieces: &[&[u8]]) -> [u8; 32] {
    let mut hasher = Blake2b::<U32>::new();
    pieces.iter().for_each(|p| hasher.update(p));
    hasher.finalize().into()
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The hexadecimal digits of a local hash that a label shows (nodo `descriptor_file.SHOWN_HASH`).
const SHOWN_HASH: usize = 12;

/// The most local hashes that are kept: a sender cannot make this memory grow with no limit.
const MAX_KEPT: usize = 1 << 16;

/// The start of the local hash of each formal with references that was made flat, by the hash of its
/// flat text.
fn kept() -> &'static Mutex<HashMap<[u8; 32], String>> {
    static KEPT: OnceLock<Mutex<HashMap<[u8; 32], String>>> = OnceLock::new();
    KEPT.get_or_init(Default::default)
}

/// Keep `local_hash` (hexadecimal, nodo `formal_parts.local_hash`) of a formal with references whose
/// flat text is `authoring`. A formal that this code knows needs none.
pub fn keep_local_hash(authoring: &[u8], local_hash: &str) {
    if files().iter().any(|f| f.formal == authoring) {
        return;
    }
    let mut kept = kept().lock().unwrap_or_else(PoisonError::into_inner);
    if kept.len() < MAX_KEPT {
        kept.insert(blake(&[authoring]), local_hash.chars().take(SHOWN_HASH).collect());
    }
}

/// True if `text` names another descriptor by its id, `<type>:<digest>`. The type of each id is the
/// hash of no bytes.
fn has_reference(text: &[u8]) -> bool {
    static MARK: OnceLock<String> = OnceLock::new();
    let mark = MARK.get_or_init(|| format!("{}:", hex_of(&blake(&[])))).as_bytes();
    text.windows(mark.len()).any(|w| w == mark)
}

/// The start of the local hash of the flat formal `text`. A formal with no reference is one text part:
/// `T`, the length in 8 bytes, big endian, and the bytes. `None` for a formal with references whose
/// hash was not kept.
fn shown_hash(text: &[u8]) -> Option<String> {
    if let Some(hash) = kept().lock().unwrap_or_else(PoisonError::into_inner).get(&blake(&[text])) {
        return Some(hash.clone());
    }
    if has_reference(text) {
        return None;
    }
    let mut hash = hex_of(&blake(&[b"T", &(text.len() as u64).to_be_bytes(), text]));
    hash.truncate(SHOWN_HASH);
    Some(hash)
}

/// The text that names `d` to a person: [`known_name`], or `unknown <hash>`: the first 12 hexadecimal
/// digits of its local hash (nodo `formal_parts.local_hash`). An empty descriptor gives an empty text.
/// A formal that is not flat could not be read: it gives `unknown`.
pub fn label(d: &Descriptor) -> String {
    if let Some(name) = known_name(d) {
        return name.to_string();
    }
    if d.parts.is_empty() {
        return String::new();
    }
    match crate::flat::authoring(&d.parts).and_then(|text| shown_hash(&text)) {
        Some(hash) => format!("unknown {hash}"),
        None => "unknown".to_string(),
    }
}

/// The canonical architectures and the files that name each one (nodo
/// `architecture_match.ANNOUNCED_FORMALS`).
const ARCHITECTURES: [(&str, &[&str]); 2] = [
    ("linux/amd64", &["architectures/linux-amd64"]),
    ("linux/arm64", &["architectures/linux-arm64", "architectures/linux-arm64-any-page"]),
];

/// `linux/amd64` or `linux/arm64` if the formal of `d` is the formal of one of their files, or `None`
/// (nodo `architecture_match.canonical_of`).
pub fn architecture(d: &Descriptor) -> Option<&'static str> {
    let rel = file_of(d)?.rel;
    ARCHITECTURES.iter().find(|(_, rels)| rels.contains(&rel)).map(|(canonical, _)| *canonical)
}

/// The text that names an architecture to a person: [`architecture`], or the [`label`] of `d`.
pub fn architecture_label(d: &Descriptor) -> String {
    architecture(d).map_or_else(|| label(d), str::to_string)
}

/// The chain of a ledger that this code knows (`ergo`, `bitcoin`), by the name of its file.
pub fn ledger_chain(d: &Descriptor) -> Option<&'static str> {
    let file = file_of(d)?;
    file.rel.starts_with("ledgers/").then(|| crate::ledger_chain(file.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flat::from_authoring;

    fn d(text: &[u8]) -> Descriptor {
        Descriptor { parts: from_authoring(text) }
    }

    fn file(rel: &str) -> Descriptor {
        d(formal(rel).unwrap())
    }

    #[test]
    fn an_architecture_is_known_by_the_formal_of_its_file_only() {
        assert_eq!(architecture(&file("architectures/linux-amd64")), Some("linux/amd64"));
        assert_eq!(architecture(&file("architectures/linux-arm64")), Some("linux/arm64"));
        assert_eq!(architecture(&file("architectures/linux-arm64-any-page")), Some("linux/arm64"));
        assert_eq!(architecture(&d(b"name=linux-amd64")), None);
        assert_eq!(architecture(&Descriptor::default()), None);
        assert!(architecture_label(&d(b"name=linux-amd64")).starts_with("unknown "));
        assert_eq!(architecture_label(&Descriptor::default()), "");
    }

    #[test]
    fn a_name_comes_from_the_file_or_from_the_app() {
        assert_eq!(label(&file("protocols/address/tcp")), "tcp");
        assert_eq!(label(&d(b"name=chat")), "chat");
        // `formal_parts.local_hash` of nodo 370dcc2f.
        assert_eq!(label(&d(b"name=other")), "unknown e347a3b0cb58");
        // A text that names a descriptor, and whose hash nobody kept, has no hash to show.
        let id = format!("{}:{}", hex_of(&blake(&[])), "0".repeat(64));
        assert_eq!(label(&d(id.as_bytes())), "unknown");
        assert_eq!(ledger_chain(&file("ledgers/ergo-mainnet")), Some("ergo"));
        assert_eq!(ledger_chain(&file("protocols/address/tcp")), None);
    }

    #[test]
    fn each_embedded_file_reads() {
        assert_eq!(files().len(), FILES.len());
    }
}
