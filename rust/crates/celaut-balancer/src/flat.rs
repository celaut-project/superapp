//! The flat form of a formal: one text part that holds the authoring text.
//!
//! On the wire a formal is a list of parts, and a reference part names an entry of the bibliography of
//! the artifact (`celaut.Descriptor.Part`). The balancer has no bibliography. The client reads each formal
//! through the bibliography of its artifact one time, when it takes the message in, and writes the
//! authoring text back as one text part (`celaut_wire::formal::Bibliography::flatten`). The balancer reads
//! this flat form. The authoring text of a known descriptor is one of the constants of
//! [`crate::descriptors`], or the formal of a file of [`crate::known`].

use celaut_proto::celaut::{descriptor::part::Part, descriptor::Part as FormalPart};

/// The authoring text of a flat formal. A formal with a reference part is not flat: it gives `None`, so
/// it is never equal to a known descriptor.
pub fn authoring(formal: &[FormalPart]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for part in formal {
        match &part.part {
            Some(Part::Text(text)) => out.extend_from_slice(text),
            _ => return None,
        }
    }
    Some(out)
}

/// The flat formal of an authoring text. An empty text gives no part.
pub fn from_authoring(text: &[u8]) -> Vec<FormalPart> {
    if text.is_empty() {
        return Vec::new();
    }
    vec![FormalPart { part: Some(Part::Text(text.to_vec())) }]
}

/// The authoring text of a flat formal, or no bytes for a formal that is not flat. No known descriptor has
/// an empty text, so the empty answer is never equal to one.
pub fn text_bytes(formal: &[FormalPart]) -> Vec<u8> {
    authoring(formal).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_formal_reads_back_as_its_text() {
        assert_eq!(authoring(&from_authoring(b"a=1\nb=2")), Some(b"a=1\nb=2".to_vec()));
        assert_eq!(authoring(&from_authoring(b"")), Some(Vec::new()));
        assert_eq!(text_bytes(&from_authoring(b"x")), b"x");
    }

    #[test]
    fn a_formal_with_a_reference_is_not_flat_and_matches_no_descriptor() {
        let formal = vec![
            FormalPart { part: Some(Part::Text(b"payment.kind=p2pk".to_vec())) },
            FormalPart { part: Some(Part::Ref(0)) },
        ];
        assert_eq!(authoring(&formal), None);
        assert!(text_bytes(&formal).is_empty());
    }
}
