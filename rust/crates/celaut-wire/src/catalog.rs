//! The files of `contract/descriptors/` of nodo as a catalog, and the bibliography that a writer
//! of a `Signed` puts in the body (nodo `src/utils/descriptor_file.py`).
//!
//! A descriptor file has the tags, the prose and the formal of one `Descriptor`. Its formal is
//! the authoring text: each reference is the id `<type>:<digest>` of another file. The id is the
//! handle of the author. On the wire a reference is an index into the bibliography of the
//! artifact (see [`crate::formal`]).
//!
//! The catalog form is the form of a descriptor before it goes to an artifact: each reference
//! is the index of a file of the catalog. A reference past the last file names an extra: a
//! descriptor that is not a file (the documents of a schema). [`Catalog::bibliography`] writes
//! the bibliography of an artifact from descriptors in catalog form, and it writes into each of
//! their references the index of the entry. It gives the bytes that nodo writes
//! (`descriptor_file.message_bibliography`): the same descriptors give the same bibliography,
//! in the order of a post-order of the graph.
//!
//! A reader needs none of this: it checks a formal with [`crate::formal`]. The writer needs the
//! files, because the bibliography of a message holds the text of the documents that it names.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use celaut_proto::celaut::{formal_part::Part, Descriptor, FormalPart};
use prost::Message;

use crate::formal;

const TAGS_PREFIX: &[u8] = b"tags:";
const MARKER: &[u8] = b"\n=== formal\n";
const DOCUMENTS: &str = "documents/";

/// Why a catalog cannot be read, or a bibliography cannot be written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CatalogError {
    /// The bytes of a file do not follow the format of a descriptor file.
    #[error("the file {path} is not a descriptor file: {reason}")]
    BadFile {
        /// The path of the file.
        path: String,
        /// Why.
        reason: &'static str,
    },
    /// A reference is not the index of a file or of an extra.
    #[error("the ref {0} is not the index of a file or of an extra")]
    BadRef(u32),
    /// A formal that must be one text has a reference.
    #[error("a formal is not flat")]
    NotFlat,
}

/// One descriptor file.
#[derive(Debug, Clone)]
pub struct File {
    /// The path below `contract/descriptors/`, with `/`.
    pub rel: String,
    /// The tags of the file.
    pub tags: Vec<String>,
    /// The prose of the file.
    pub prose: String,
    /// The formal of the file: the bytes after the line `=== formal`, without the last newline.
    pub formal: Cow<'static, [u8]>,
}

impl File {
    /// True if the file is a document: its formal is the exact bytes of a document, and the id of
    /// its stone at the end.
    pub fn is_document(&self) -> bool {
        self.rel.starts_with(DOCUMENTS)
    }
}

/// The tags, the prose and the formal of the bytes of a descriptor file
/// (`descriptor_file.parse`).
pub fn parse(rel: &str, data: Cow<'static, [u8]>) -> Result<File, CatalogError> {
    let bad = |reason| CatalogError::BadFile { path: rel.to_string(), reason };
    if !data.ends_with(b"\n") {
        return Err(bad("the file must end with a newline"));
    }
    if !data.starts_with(TAGS_PREFIX) {
        return Err(bad("the first line must start with 'tags:'"));
    }
    let at = data
        .windows(MARKER.len())
        .position(|w| w == MARKER)
        .ok_or_else(|| bad("the file has no line '=== formal'"))?;
    let start = at + MARKER.len();
    let end = data.len() - 1;
    let head = &data[..at];
    if head.contains(&b'\r') {
        return Err(bad("the tags or the prose have a carriage return"));
    }
    if start >= end {
        return Err(bad("the formal is empty"));
    }
    let text = std::str::from_utf8(head).map_err(|_| bad("the tags and the prose are not UTF-8"))?;
    let (first, prose) = text.split_once('\n').unwrap_or((text, ""));
    let tags: Vec<String> = first[TAGS_PREFIX.len()..]
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    let prose = prose.trim_matches('\n').to_string();
    let formal = match data {
        Cow::Borrowed(bytes) => Cow::Borrowed(&bytes[start..end]),
        Cow::Owned(bytes) => Cow::Owned(bytes[start..end].to_vec()),
    };
    Ok(File {
        rel: rel.to_string(),
        tags,
        prose,
        formal,
    })
}

/// A catalog entry that a bibliography can hold.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Node {
    File(usize),
    Extra(usize),
}

/// The files of the contract, sorted by path, with their formals in catalog form.
#[derive(Debug)]
pub struct Catalog {
    files: Vec<File>,
    parts: Vec<Vec<FormalPart>>,
    by_digest: HashMap<String, usize>,
}

static EMBEDDED: OnceLock<Catalog> = OnceLock::new();

impl Catalog {
    /// The files that this crate holds (`catalog_files::FILES`).
    pub fn embedded() -> &'static Catalog {
        EMBEDDED.get_or_init(|| {
            let files = crate::catalog_files::FILES
                .iter()
                .map(|(rel, bytes)| ((*rel).to_string(), Cow::Borrowed(*bytes)));
            // The files are part of the crate: a bad file is a bug that a test finds (the catalog
            // is then empty, and no schema is known).
            Catalog::new(files)
                .unwrap_or_else(|_| Catalog { files: Vec::new(), parts: Vec::new(), by_digest: HashMap::new() })
        })
    }

    /// A catalog of these files, `(path, bytes)`. The paths use `/`.
    pub fn new(
        files: impl IntoIterator<Item = (String, Cow<'static, [u8]>)>,
    ) -> Result<Catalog, CatalogError> {
        let mut files = files
            .into_iter()
            .map(|(rel, data)| parse(&rel, data))
            .collect::<Result<Vec<_>, _>>()?;
        files.sort_by(|a, b| a.rel.cmp(&b.rel));
        let mut by_digest = HashMap::new();
        for (i, file) in files.iter().enumerate() {
            by_digest.entry(formal::digest_hex(&file.formal)).or_insert(i);
        }
        let mut catalog = Catalog { files, parts: Vec::new(), by_digest };
        let parts = (0..catalog.files.len())
            .map(|i| catalog.convert(&catalog.files[i].formal, catalog.files[i].is_document()))
            .collect();
        catalog.parts = parts;
        Ok(catalog)
    }

    /// A catalog of the files of `contract/descriptors/` that this crate holds, and of the
    /// `.descriptor` files below each of `directories` (a directory that has the same layout as
    /// `contract/descriptors/`). A file of a directory replaces the file with the same path. For tests and
    /// tools that need the closure of a descriptor that the library does not hold.
    pub fn with_directories(directories: &[&std::path::Path]) -> Result<Catalog, CatalogError> {
        fn walk(
            root: &std::path::Path,
            at: &std::path::Path,
            out: &mut std::collections::BTreeMap<String, Cow<'static, [u8]>>,
        ) {
            let Ok(entries) = std::fs::read_dir(at) else { return };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else if path.extension().is_some_and(|e| e == "descriptor") {
                    let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
                    if let Ok(data) = std::fs::read(&path) {
                        out.insert(rel, Cow::Owned(data));
                    }
                }
            }
        }
        let mut files: std::collections::BTreeMap<String, Cow<'static, [u8]>> = crate::catalog_files::FILES
            .iter()
            .map(|(rel, bytes)| ((*rel).to_string(), Cow::Borrowed(*bytes)))
            .collect();
        for directory in directories {
            walk(directory, directory, &mut files);
        }
        Catalog::new(files)
    }

    /// The files, sorted by path: the index of a file is its place in this list.
    pub fn files(&self) -> &[File] {
        &self.files
    }

    /// The index of the file with this path.
    pub fn index_of_rel(&self, rel: &str) -> Option<usize> {
        self.files.binary_search_by(|f| f.rel.as_str().cmp(rel)).ok()
    }

    /// The index of the first file whose id is `id` (`<type>:<digest>`). Only the Blake2b-256
    /// ids are known.
    pub fn index_of_id(&self, id: &str) -> Option<usize> {
        let (kind, digest) = id.split_once(':')?;
        if kind != formal::id_type() {
            return None;
        }
        self.by_digest.get(digest).copied()
    }

    /// The formal of the file `index`, in catalog form.
    pub fn parts_of(&self, index: usize) -> &[FormalPart] {
        self.parts.get(index).map_or(&[], Vec::as_slice)
    }

    /// The file `rel` as a `Descriptor` in catalog form (`descriptor_file.load_message`).
    pub fn descriptor(&self, rel: &str) -> Option<Descriptor> {
        let i = self.index_of_rel(rel)?;
        let file = &self.files[i];
        Some(Descriptor {
            tags: file.tags.clone(),
            prose: file.prose.clone(),
            formal: self.parts[i].clone(),
        })
    }

    /// The parts of an authoring formal in catalog form (`_Catalog.convert`): each id of a file
    /// is a reference to that file. An id that no file has stays text. A document is
    /// `[text(its bytes), ref(its stone)]`.
    pub fn convert(&self, formal_bytes: &[u8], document: bool) -> Vec<FormalPart> {
        let (parts, ids) = if document { document_parts(formal_bytes) } else { formal::to_parts(formal_bytes) };
        let places: Vec<Option<usize>> = ids.iter().map(|id| self.index_of_id(id)).collect();
        if document && places.iter().any(Option::is_none) {
            // The stone is not a file here: the document keeps its trailer as text.
            return formal::normalize([formal::text(formal_bytes)]);
        }
        formal::normalize(parts.into_iter().map(|part| match part.part {
            Some(Part::Ref(v)) => match places.get(v as usize).copied().flatten() {
                Some(index) => formal::reference(u32::try_from(index).unwrap_or(u32::MAX)),
                None => formal::text(ids.get(v as usize).map_or(&[][..], |id| id.as_bytes())),
            },
            other => FormalPart { part: other },
        }))
    }

    /// The bibliography of an artifact whose descriptors, at the places `places`, are in catalog
    /// form (`descriptor_file.message_bibliography`).
    ///
    /// A reference of a place that is less than the number of files names that file. A
    /// reference of `files + k` names `extras[k]`. The result holds each descriptor that the
    /// places reach, at any depth, once, children first. It does not hold a descriptor that no
    /// place reaches. This function writes into each reference of `places` the index of the entry
    /// in the result.
    pub fn bibliography(
        &self,
        places: &mut [&mut Vec<FormalPart>],
        extras: &[Descriptor],
    ) -> Result<Vec<Descriptor>, CatalogError> {
        let first_extra = self.files.len();
        let node_of = |index: u32| -> Result<Node, CatalogError> {
            let i = index as usize;
            if i < first_extra {
                Ok(Node::File(i))
            } else if i - first_extra < extras.len() {
                Ok(Node::Extra(i - first_extra))
            } else {
                Err(CatalogError::BadRef(index))
            }
        };
        fn own<'a>(catalog: &'a Catalog, extras: &'a [Descriptor], node: Node) -> &'a [FormalPart] {
            match node {
                Node::File(i) => catalog.parts_of(i),
                Node::Extra(k) => extras.get(k).map_or(&[][..], |e| e.formal.as_slice()),
            }
        }
        let refs_of = |parts: &[FormalPart]| -> Result<Vec<Node>, CatalogError> {
            let mut out: Vec<Node> = Vec::new();
            for part in parts {
                if let Some(Part::Ref(index)) = &part.part {
                    let node = node_of(*index)?;
                    if !out.contains(&node) {
                        out.push(node);
                    }
                }
            }
            Ok(out)
        };
        // The places in the order of the bytes of their formals; the equal ones count one time.
        let mut keyed: Vec<(Vec<u8>, usize)> = places
            .iter()
            .enumerate()
            .map(|(i, p)| (Descriptor { formal: (**p).clone(), ..Default::default() }.encode_to_vec(), i))
            .collect();
        keyed.sort();
        keyed.dedup_by(|a, b| a.0 == b.0);
        let mut roots: Vec<Node> = Vec::new();
        for (_, i) in &keyed {
            roots.extend(refs_of(places[*i])?);
        }
        // Post-order, children first, each node one time, with no recursion.
        let mut order: Vec<Node> = Vec::new();
        let mut visited: HashSet<Node> = HashSet::new();
        for root in roots {
            if !visited.insert(root) {
                continue;
            }
            let mut path: Vec<(Node, Vec<Node>, usize)> = vec![(root, refs_of(own(self, extras, root))?, 0)];
            while let Some((node, kids, next)) = path.last_mut() {
                if let Some(child) = kids.get(*next).copied() {
                    *next += 1;
                    if visited.insert(child) {
                        let grand = refs_of(own(self, extras, child))?;
                        path.push((child, grand, 0));
                    }
                } else {
                    order.push(*node);
                    path.pop();
                }
            }
        }
        let index: HashMap<Node, u32> = order
            .iter()
            .enumerate()
            .map(|(position, node)| (*node, u32::try_from(position).unwrap_or(u32::MAX)))
            .collect();
        let remap = |parts: &[FormalPart]| -> Result<Vec<FormalPart>, CatalogError> {
            parts
                .iter()
                .map(|part| match &part.part {
                    Some(Part::Ref(r)) => {
                        let at = index.get(&node_of(*r)?).copied().ok_or(CatalogError::BadRef(*r))?;
                        Ok(formal::reference(at))
                    }
                    other => Ok(FormalPart { part: other.clone() }),
                })
                .collect()
        };
        let entries = order
            .iter()
            .map(|node| {
                let (tags, prose) = match node {
                    Node::File(i) => (self.files[*i].tags.clone(), self.files[*i].prose.clone()),
                    Node::Extra(k) => (extras[*k].tags.clone(), extras[*k].prose.clone()),
                };
                Ok(Descriptor { tags, prose, formal: remap(own(self, extras, *node))? })
            })
            .collect::<Result<Vec<_>, CatalogError>>()?;
        for place in places.iter_mut() {
            let rewritten = remap(place)?;
            **place = rewritten;
        }
        Ok(entries)
    }
}

/// The parts of a document and the id of its stone (`formal_parts.to_parts(document=True)`): the
/// bytes before the stone, and a reference to the stone, which is the id at the end. A document
/// that does not end with an id is one text part.
fn document_parts(bytes: &[u8]) -> (Vec<FormalPart>, Vec<String>) {
    if bytes.len() < formal::ID_LENGTH {
        return (formal::normalize([formal::text(bytes)]), Vec::new());
    }
    let at = bytes.len() - formal::ID_LENGTH;
    let stone = &bytes[at..];
    let is_id = stone[..64].iter().chain(&stone[65..]).all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && stone[64] == b':';
    if !is_id {
        return (formal::normalize([formal::text(bytes)]), Vec::new());
    }
    (
        formal::normalize([formal::text(&bytes[..at]), formal::reference(0)]),
        vec![String::from_utf8_lossy(stone).into_owned()],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(rel: &str, tags: &str, prose: &str, formal_text: &str) -> (String, Cow<'static, [u8]>) {
        let data = format!("tags: {tags}\n\n{prose}\n\n=== formal\n{formal_text}\n");
        (rel.to_string(), Cow::Owned(data.into_bytes()))
    }

    #[test]
    fn a_file_has_tags_prose_and_formal() {
        let f = parse("x.descriptor", file("x", "a, b", "Some prose.", "k=v").1).unwrap();
        assert_eq!(f.tags, vec!["a", "b"]);
        assert_eq!(f.prose, "Some prose.");
        assert_eq!(f.formal.as_ref(), b"k=v");
        assert!(parse("x", Cow::Borrowed(b"tags: a\n")).is_err());
        assert!(parse("x", Cow::Borrowed(b"no tags\n=== formal\nk\n")).is_err());
        assert!(parse("x", Cow::Borrowed(b"tags: a\n\n=== formal\n\n")).is_err());
    }

    /// `leaf` (a file), `mid` (names leaf), `top` (names mid and leaf), `unused`.
    fn small() -> Catalog {
        let leaf = file("a/leaf.descriptor", "leaf", "", "leaf=1");
        let leaf_id = formal::authoring_id(b"leaf=1");
        let mid = file("a/mid.descriptor", "mid", "Mid.", &format!("mid={leaf_id}"));
        let mid_id = formal::authoring_id(format!("mid={leaf_id}").as_bytes());
        let top = file("a/top.descriptor", "top", "", &format!("top={mid_id};leaf={leaf_id}"));
        let unused = file("a/unused.descriptor", "unused", "", "unused=1");
        Catalog::new([leaf, mid, top, unused]).unwrap()
    }

    #[test]
    fn the_formal_of_a_file_is_in_catalog_form() {
        let c = small();
        assert_eq!(c.files().len(), 4);
        let top = c.index_of_rel("a/top.descriptor").unwrap();
        let mid = c.index_of_rel("a/mid.descriptor").unwrap();
        let leaf = c.index_of_rel("a/leaf.descriptor").unwrap();
        assert_eq!(
            c.parts_of(top),
            [
                formal::text(b"top="),
                formal::reference(u32::try_from(mid).unwrap()),
                formal::text(b";leaf="),
                formal::reference(u32::try_from(leaf).unwrap())
            ]
        );
    }

    #[test]
    fn the_bibliography_holds_what_the_places_reach_children_first() {
        let c = small();
        let mut place = c.descriptor("a/top.descriptor").unwrap().formal;
        let entries = c.bibliography(&mut [&mut place], &[]).unwrap();
        // leaf, mid: a file comes after each file that it names. The place is a use, not an entry.
        let tags: Vec<_> = entries.iter().map(|e| e.tags[0].as_str()).collect();
        assert_eq!(tags, vec!["leaf", "mid"]);
        // The place now holds the index of the entry.
        assert_eq!(place, [formal::text(b"top="), formal::reference(1), formal::text(b";leaf="), formal::reference(0)]);
        // The bibliography reads back to the authoring text of the file.
        let bib = formal::Bibliography::new(&entries).unwrap();
        let top = c.files()[c.index_of_rel("a/top.descriptor").unwrap()].formal.clone();
        assert_eq!(bib.authoring(&place).unwrap(), top.to_vec());
        assert_eq!(entries[1].prose, "Mid.");
    }

    #[test]
    fn an_extra_goes_into_the_bibliography() {
        let c = small();
        let leaf = c.index_of_rel("a/leaf.descriptor").unwrap();
        let extra = Descriptor {
            tags: vec!["doc".into()],
            prose: String::new(),
            formal: vec![formal::text(b"text"), formal::reference(u32::try_from(leaf).unwrap())],
        };
        let mut place = vec![formal::text(b"p="), formal::reference(u32::try_from(c.files().len()).unwrap())];
        let entries = c.bibliography(&mut [&mut place], &[extra]).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[1].tags, vec!["doc"]);
        assert_eq!(place[1], formal::reference(1));
        let mut bad = vec![formal::reference(99)];
        assert_eq!(c.bibliography(&mut [&mut bad], &[]).unwrap_err(), CatalogError::BadRef(99));
    }

    #[test]
    fn a_document_ends_with_the_reference_to_its_stone() {
        let stone = file("documents/stone.descriptor", "stone", "", "the stone");
        let stone_id = formal::authoring_id(b"the stone");
        let doc = file("documents/d.descriptor", "d", "", &format!("The text.{stone_id}"));
        let c = Catalog::new([stone, doc]).unwrap();
        let d = c.index_of_rel("documents/d.descriptor").unwrap();
        let s = c.index_of_rel("documents/stone.descriptor").unwrap();
        assert_eq!(c.parts_of(d), [formal::text(b"The text."), formal::reference(u32::try_from(s).unwrap())]);
    }

    #[test]
    fn the_files_of_the_crate_read_and_the_ed25519_scheme_has_its_closure() {
        let c = Catalog::embedded();
        assert!(c.files().len() > 80);
        let rel = "signatures/schemes/ed25519.descriptor";
        let mut scheme = c.descriptor(rel).unwrap();
        let entries = c.bibliography(&mut [&mut scheme.formal], &[]).unwrap();
        let bib = formal::Bibliography::new(&entries).unwrap();
        let file = &c.files()[c.index_of_rel(rel).unwrap()];
        // The scheme, read back from the bibliography, is the authoring text of the file.
        assert_eq!(bib.authoring(&scheme.formal).unwrap(), file.formal.to_vec());
    }
}
