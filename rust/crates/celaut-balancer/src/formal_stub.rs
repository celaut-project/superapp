//! TEMPORARY stub of the part 1 move to `FormalPart` (the same as in celaut-wire). The next part replaces it.
//!
//! It keeps the old behaviour of bytes: a formal is one text part. A formal with a reference is
//! not read, so it does not match any known formal.

use celaut_proto::celaut::{formal_part::Part, FormalPart};

/// The bytes of the text parts of a formal, in order. A reference gives nothing.
pub fn text_bytes(formal: &[FormalPart]) -> Vec<u8> {
    formal
        .iter()
        .filter_map(|p| match &p.part {
            Some(Part::Text(t)) => Some(t.as_slice()),
            _ => None,
        })
        .flatten()
        .copied()
        .collect()
}

/// A formal of one text part. An empty text gives no part.
pub fn from_text(text: &[u8]) -> Vec<FormalPart> {
    if text.is_empty() {
        return Vec::new();
    }
    vec![FormalPart { part: Some(Part::Text(text.to_vec())) }]
}
