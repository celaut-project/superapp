//! The schema of a signed content: `Signed.Body.context` (nodo `src/identity/schemas.py`).
//!
//! A schema names the type of a message and gives its definition. Nodo writes the schemas as files:
//! `contract/descriptors/schemas/<type>.descriptor`, one for each component of messages that
//! reach each other. The script `contract/scripts/schemas.py` of nodo writes them from
//! `celaut.proto`. A file has the line `type` with the types of its component, and the line
//! `documents` with the ids of the documents that hold the text of the definitions. This
//! module does not read a `.proto` and does not build any text: it reads those files (the
//! rules of `contract.lock` copy them in `contract/descriptors/schemas/`).
//!
//! A reader opens a content only when the context is the schema of the type that it needs. The
//! two must be equal by structure (`schemas.is_schema_of`, [`crate::formal::equal`]): the same
//! parts, and equal descriptors behind the references. The context of a body is read through
//! `Signed.Body.bibliography`. The schema that this code knows is read through the bibliography
//! that [`crate::catalog::Catalog::bibliography`] writes for it (the closure of the files).
//!
//! A writer needs the context in catalog form, and the documents that it names as extras
//! ([`schema`]): [`crate::catalog::Catalog::bibliography`] then writes the bibliography.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use celaut_proto::celaut::{Descriptor, FormalPart};

use crate::catalog::Catalog;
use crate::formal::{self, Bibliography};

const SCHEMAS: &str = "schemas/";
const STONE: &str = "documents/stone.descriptor";

/// A schema of a type of the protos of `celaut-proto`: the type of a signed content.
pub trait Schema: prost::Message + Default {
    /// The full name of the type, for example `celaut.Peer`.
    const TYPE: &'static str;
}

macro_rules! schema_of {
    ($($ty:ident),*) => {$(
        impl Schema for celaut_proto::celaut::$ty {
            const TYPE: &'static str = concat!("celaut.", stringify!($ty));
        }
    )*};
}

schema_of!(
    Peer,
    EstimatedCost,
    BalanceStatement,
    ReputationProof,
    StartReceipt,
    TunnelCheckpoint,
    Client,
    Amount
);

impl Schema for celaut_proto::celaut::observe::ObserveCheckpoint {
    const TYPE: &'static str = "celaut.observe.ObserveCheckpoint";
}

impl Schema for celaut_proto::celaut::chat::ChatEntry {
    const TYPE: &'static str = "celaut.chat.ChatEntry";
}

/// The value of the line `key` of a formal of lines `key=value` (`descriptor_file.formal_value`).
/// `None` if the formal has no such line, or more than one.
fn formal_value<'a>(formal_bytes: &'a [u8], key: &str) -> Option<&'a str> {
    let prefix = format!("{key}=");
    let mut found = None;
    for line in formal_bytes.split(|b| *b == b'\n') {
        if let Some(value) = line.strip_prefix(prefix.as_bytes()) {
            if found.is_some() {
                return None;
            }
            found = Some(std::str::from_utf8(value).ok()?);
        }
    }
    found
}

/// The index in the catalog of the schema of each type (`schemas._index`).
fn index() -> &'static HashMap<String, usize> {
    static INDEX: OnceLock<HashMap<String, usize>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut out = HashMap::new();
        for (i, file) in Catalog::embedded().files().iter().enumerate() {
            if !file.rel.starts_with(SCHEMAS) {
                continue;
            }
            for type_name in formal_value(&file.formal, "type").unwrap_or_default().split(',') {
                if !type_name.is_empty() {
                    out.insert(type_name.to_string(), i);
                }
            }
        }
        out
    })
}

/// The formal of the schema of `type_name`, as authoring text: the bytes of the file. `None` for
/// a type that has no schema.
pub fn formal(type_name: &str) -> Option<&'static [u8]> {
    let i = *index().get(type_name)?;
    Some(&Catalog::embedded().files().get(i)?.formal)
}

/// A descriptor of the files with the bibliography that it needs: what this code knows to compare
/// a descriptor that it reads.
#[derive(Debug)]
pub(crate) struct Known {
    /// The parts of the descriptor, with references into `bibliography`.
    pub formal: Vec<FormalPart>,
    /// The closure of the descriptor.
    pub bibliography: Vec<Descriptor>,
}

impl Known {
    /// True if `parts`, in `bibliography`, are equal by structure to this descriptor. A formal that
    /// breaks a rule is not equal.
    pub(crate) fn is_equal(&self, bibliography: &Bibliography<'_>, parts: &[FormalPart]) -> bool {
        let Ok(mine) = Bibliography::new(&self.bibliography) else {
            return false;
        };
        bibliography.check_place(parts).is_ok() && formal::equal(bibliography, parts, &mine, &self.formal).unwrap_or(false)
    }
}

/// What this code knows, by name: a type (`celaut.Peer`) or the scheme. It is made one time.
fn known(name: &str, make: impl FnOnce() -> Option<Known>) -> Option<Arc<Known>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<Known>>>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    cache.entry(name.to_string()).or_insert_with(|| make().map(Arc::new)).clone()
}

/// The schema of `type_name` and its closure.
pub(crate) fn known_schema(type_name: &str) -> Option<Arc<Known>> {
    known(type_name, || {
        let form = schema(type_name)?;
        let mut formal_parts = form.context.formal;
        let bibliography = Catalog::embedded().bibliography(&mut [&mut formal_parts], &form.extras).ok()?;
        Some(Known { formal: formal_parts, bibliography })
    })
}

/// The scheme `ed25519` and its closure.
pub(crate) fn known_scheme() -> Option<Arc<Known>> {
    known("scheme:ed25519", || {
        let mut scheme = crate::signed::ed25519_scheme()?;
        let bibliography = Catalog::embedded().bibliography(&mut [&mut scheme.formal], &[]).ok()?;
        Some(Known { formal: scheme.formal, bibliography })
    })
}

/// True if `context`, in the bibliography `bibliography` of its artifact, is the schema of
/// `type_name` that this code knows. A context with no part, a context that breaks a rule of the
/// bibliography, or a type with no schema is no schema (`schemas.is_schema_of`).
pub fn is_schema_of(context: Option<&Descriptor>, bibliography: &Bibliography<'_>, type_name: &str) -> bool {
    let (Some(context), Some(expected)) = (context, known_schema(type_name)) else {
        return false;
    };
    !context.formal.is_empty() && expected.is_equal(bibliography, &context.formal)
}

/// The schema of a type, in catalog form, for a writer: the context, and the documents that
/// it names. A reference past the last file of the catalog names `extras[k]`.
#[derive(Debug, Clone)]
pub struct SchemaForm {
    /// The context: the parts of the schema, and the type name as its only tag.
    pub context: Descriptor,
    /// The documents of the component of the type: `[text(the text), ref(the stone)]`.
    pub extras: Vec<Descriptor>,
}

/// The schema of the component of `type_name`, in catalog form (`schemas.schema` and
/// `schemas.documents`). `None` if the type has no schema, or the catalog lacks a file that it
/// names.
pub fn schema(type_name: &str) -> Option<SchemaForm> {
    schema_in(Catalog::embedded(), type_name)
}

/// [`schema`] with the files of `catalog`, which must hold the files that [`Catalog::embedded`] holds. An
/// extra is named by the index `catalog.files().len() + k`.
pub fn schema_in(catalog: &Catalog, type_name: &str) -> Option<SchemaForm> {
    let embedded = Catalog::embedded();
    let rel = &embedded.files().get(*index().get(type_name)?)?.rel;
    let file = catalog.files().get(catalog.index_of_rel(rel)?)?;
    let stone = catalog.index_of_rel(STONE)?;
    let stone_id = formal::authoring_id(&catalog.files().get(stone)?.formal);
    let first_extra = catalog.files().len();
    let mut extras = Vec::new();
    let mut extra_ids: Vec<&str> = Vec::new();
    for id in formal_value(&file.formal, "documents")?.split(',') {
        let document = catalog.files().get(catalog.index_of_id(id)?)?;
        // The formal of the document is its text, then the id of the stone.
        let text = document.formal.strip_suffix(stone_id.as_bytes())?;
        extras.push(Descriptor {
            tags: vec![document.rel.clone()],
            prose: String::new(),
            formal: vec![formal::text(text), formal::reference(u32::try_from(stone).ok()?)],
        });
        extra_ids.push(id);
    }
    let (parts, ids) = formal::to_parts(&file.formal);
    let places: Vec<Option<usize>> = ids
        .iter()
        .map(|id| match extra_ids.iter().position(|e| *e == id) {
            Some(k) => Some(first_extra + k),
            None => catalog.index_of_id(id),
        })
        .collect();
    let formal_parts: Vec<FormalPart> = formal::normalize(parts.into_iter().map(|part| match formal::unpack(&part) {
        Ok(formal::Kind::Ref(v)) => match places.get(v as usize).copied().flatten() {
            Some(at) => formal::reference(u32::try_from(at).unwrap_or(u32::MAX)),
            None => formal::text(ids.get(v as usize).map_or(&[][..], |id| id.as_bytes())),
        },
        _ => part,
    }));
    Some(SchemaForm {
        context: Descriptor { tags: vec![type_name.to_string()], prose: String::new(), formal: formal_parts },
        extras,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_that_the_app_reads_has_a_schema() {
        for type_name in [
            "celaut.Peer",
            "celaut.EstimatedCost",
            "celaut.BalanceStatement",
            "celaut.ReputationProof",
            "celaut.StartReceipt",
            "celaut.TunnelCheckpoint",
            "celaut.Client",
            "celaut.Amount",
            "celaut.observe.ObserveCheckpoint",
            "celaut.chat.ChatEntry",
        ] {
            assert!(formal(type_name).is_some(), "{type_name}");
            assert!(schema(type_name).is_some(), "{type_name}");
            assert!(known_schema(type_name).is_some(), "{type_name}");
        }
        // A type that the app does not sign has the file of its schema, and not its closure.
        assert!(formal("celaut.Service").is_some());
        assert!(schema("celaut.Service").is_none());
    }

    #[test]
    fn a_type_of_no_package_or_not_defined_has_no_schema() {
        assert!(formal("other.Peer").is_none());
        assert!(formal("celaut.NoSuchType").is_none());
        assert!(schema("celaut.NoSuchType").is_none());
    }

    #[test]
    fn a_component_has_the_schema_of_each_of_its_types() {
        // The messages of a component that reach each other have one file.
        assert_eq!(formal("celaut.Service"), formal("celaut.Service.Group"));
        assert_ne!(formal("celaut.Peer"), formal("celaut.Client"));
    }

    #[test]
    fn the_value_of_a_line_needs_one_line() {
        assert_eq!(formal_value(b"a=1\nb=2", "b"), Some("2"));
        assert_eq!(formal_value(b"a=1\na=2", "a"), None);
        assert_eq!(formal_value(b"a=1", "c"), None);
    }
}
