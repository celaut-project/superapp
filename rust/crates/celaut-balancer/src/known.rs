//! What a flat descriptor is: one of the files of the contract, or nothing that this code knows.
//!
//! A `Descriptor` on the wire has only its formal. It has no name. A reader knows a descriptor when its
//! formal is equal to the formal of a file (nodo `src/utils/architecture_match.py`). The client reads
//! each formal in its flat form ([`crate::flat`]), so the comparison is between the flat text and the
//! bytes of the file after `=== formal`. The name of a known descriptor is the first name of its file. An
//! unknown descriptor is shown by the start of its hash, never by a name that its sender chose.
//!
//! The contract has no file for the protocols of the services of this app (`http`, `chat`, `cards`,
//! `reels`). Their formal is one line, `name=<protocol>` ([`APP_PROTOCOLS`]), which is what the packer of
//! nodo writes for `{"formal": {"name": "<protocol>"}}` in a `service.json`.

use std::sync::OnceLock;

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

/// The text that names `d` to a person: [`known_name`], or `unknown <hash>`: the first 12 hexadecimal
/// digits of the Blake2b-256 of the authoring text. An empty descriptor gives an empty text. A formal
/// that is not flat could not be read: it gives `unknown`.
pub fn label(d: &Descriptor) -> String {
    if let Some(name) = known_name(d) {
        return name.to_string();
    }
    if d.parts.is_empty() {
        return String::new();
    }
    match crate::flat::authoring(&d.parts) {
        Some(text) => {
            let mut hasher = Blake2b::<U32>::new();
            hasher.update(&text);
            let digest = hasher.finalize();
            let start: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
            format!("unknown {start}")
        }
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
        assert_eq!(label(&d(b"name=other")).len(), "unknown ".len() + 12);
        assert_eq!(ledger_chain(&file("ledgers/ergo-mainnet")), Some("ergo"));
        assert_eq!(ledger_chain(&file("protocols/address/tcp")), None);
    }

    #[test]
    fn each_embedded_file_reads() {
        assert_eq!(files().len(), FILES.len());
    }
}
