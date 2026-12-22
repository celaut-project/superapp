//! The flat form of a formal: one text part that holds the authoring text.
//!
//! A reference part names an entry of the bibliography of the artifact that holds the descriptor. A
//! reader that has only the message needs that bibliography. A reader of many messages (the balancer,
//! the client) does not keep it. It reads each formal one time, when it takes the message in, and
//! writes the authoring text back ([`crate::formal::Bibliography::authoring`]) as one text part. The ids
//! of the files of the contract are Blake2b-256, so equal structures give equal text, and a flat
//! formal is equal to a known descriptor if its text is the text of the file.
//!
//! This module has the two steps and the writers of the message types that the client reads:
//!
//! - [`flatten`], [`peer`], [`quote`], [`resources`]: from the wire form to the flat form, through the
//!   bibliography of the `Signed` or of the `Service` that held the message. A formal that breaks a
//!   rule of the contract is an error: nodo refuses the message too.
//! - [`catalog_to_flat`], [`flat_to_catalog`]: a message with no bibliography (`ModifyServiceSystemResources`)
//!   holds the formals in catalog form: a reference is the index of a file in the sorted list of files of
//!   the node ([`crate::descriptors::NODO_CATALOG`]).

use std::cell::Cell;

use celaut_proto::celaut::{
    formal_part::Part, service::container::Resources, Contract, Descriptor, EstimatedCost, FormalPart, Peer, Policy,
    Quantity,
};

use crate::descriptors::{catalog_form, NODO_CATALOG};
use crate::formal::{self, Authoring, Bibliography, FormalError, ID_LENGTH, MAX_AUTHORING, MAX_REFS};

/// The most bytes of flat text for one message. A message can name one reference many times, so the limit for one
/// formal is not sufficient. [`peer`], [`quote`] and [`resources`] use it for one call, and [`catalog_quantities`]
/// for one list. All the formals of nodo ad575e89 that are not documents are 685 KB together, and a formal of a
/// message is mostly some ids.
pub const MAX_FLAT_TEXT: usize = 16 * 1024 * 1024;

/// An [`Authoring`] that writes [`MAX_FLAT_TEXT`] bytes at most. Use one for each message. A reader of a message
/// that calls [`resources`] many times gives the same one to each call.
pub struct Limited<'a, A: Authoring> {
    bibliography: &'a A,
    left: Cell<usize>,
}

impl<'a, A: Authoring> Limited<'a, A> {
    /// The full limit, for the ids of `bibliography`.
    pub fn new(bibliography: &'a A) -> Self {
        Limited { bibliography, left: Cell::new(MAX_FLAT_TEXT) }
    }
}

impl<A: Authoring> Authoring for Limited<'_, A> {
    fn authoring(&self, parts: &[FormalPart]) -> Result<Vec<u8>, FormalError> {
        let text = self.bibliography.authoring(parts)?;
        self.left.set(self.left.get().checked_sub(text.len()).ok_or(FormalError::FlatTooLong)?);
        Ok(text)
    }
}

/// The flat formal of `parts`: the authoring text as one text part. An empty formal stays empty.
pub fn flatten(bibliography: &impl Authoring, parts: &[FormalPart]) -> Result<Vec<FormalPart>, FormalError> {
    let text = bibliography.authoring(parts)?;
    Ok(if text.is_empty() { Vec::new() } else { vec![formal::text(&text)] })
}

/// The authoring text of a flat formal. A formal with a reference part is not flat: it gives `None`.
pub fn authoring(parts: &[FormalPart]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for part in parts {
        match &part.part {
            Some(Part::Text(text)) => out.extend_from_slice(text),
            _ => return None,
        }
    }
    Some(out)
}

fn descriptor(bibliography: &impl Authoring, d: &mut Option<Descriptor>) -> Result<(), FormalError> {
    if let Some(d) = d {
        d.formal = flatten(bibliography, &d.formal)?;
    }
    Ok(())
}

fn policies(bibliography: &impl Authoring, list: &mut [Policy]) -> Result<(), FormalError> {
    list.iter_mut().try_for_each(|p| descriptor(bibliography, &mut p.descriptor))
}

fn quantities(bibliography: &impl Authoring, list: &mut [Quantity]) -> Result<(), FormalError> {
    list.iter_mut().try_for_each(|q| descriptor(bibliography, &mut q.descriptor))
}

fn contract(bibliography: &impl Authoring, c: &mut Option<Contract>) -> Result<(), FormalError> {
    if let Some(c) = c {
        descriptor(bibliography, &mut c.ledger)?;
        descriptor(bibliography, &mut c.protocol)?;
    }
    Ok(())
}

/// Make flat each descriptor of a `Peer` that the client reads: the facts of the addresses, the contracts, the
/// rates, the limits, the resources, the devices, the conditions and the promises. `bibliography` is the
/// one of the `Signed.Body` that held the `Peer`.
pub fn peer(peer: &mut Peer, bibliography: &Bibliography<'_>) -> Result<(), FormalError> {
    let bibliography = &Limited::new(bibliography);
    for uri in &mut peer.uri {
        policies(bibliography, &mut uri.facts)?;
    }
    for rate in &mut peer.payment_contracts {
        contract(bibliography, &mut rate.contract)?;
    }
    for rate in &mut peer.rates {
        descriptor(bibliography, &mut rate.descriptor)?;
        for target in &mut rate.target {
            target.formal = flatten(bibliography, &target.formal)?;
        }
    }
    for limit in &mut peer.limits {
        descriptor(bibliography, &mut limit.descriptor)?;
    }
    for entry in peer.resources.iter_mut().chain(peer.devices.iter_mut()) {
        descriptor(bibliography, &mut entry.architecture)?;
        quantities(bibliography, &mut entry.resources)?;
        quantities(bibliography, &mut entry.benchmarks)?;
        policies(bibliography, &mut entry.facts)?;
    }
    policies(bibliography, &mut peer.conditions)?;
    policies(bibliography, &mut peer.promises)
}

/// Make flat the conditions and the promises of an `EstimatedCost`. `bibliography` is the one of the
/// `Signed.Body` that held it.
pub fn quote(quote: &mut EstimatedCost, bibliography: &Bibliography<'_>) -> Result<(), FormalError> {
    let bibliography = &Limited::new(bibliography);
    policies(bibliography, &mut quote.conditions)?;
    policies(bibliography, &mut quote.promises)
}

/// Make flat the quantities of the resources of a container. `bibliography` is the one of
/// the `Service`.
pub fn resources(resources: &mut Resources, bibliography: &impl Authoring) -> Result<(), FormalError> {
    let bibliography = &Limited::new(bibliography);
    quantities(bibliography, &mut resources.at_init)?;
    quantities(bibliography, &mut resources.at_most)?;
    quantities(bibliography, &mut resources.benchmarks)
}

/// A contract in the wire form, with the descriptors that its formals name at any depth: the `Contract` and the
/// bibliography of a `Payment` that holds it. The entries are the ones of `bibliography`, children first, and
/// each reference of the contract and of the entries is the new index. Nothing else changes (tags, prose and
/// text), so the node compares the same structure. `bibliography` is the one of the artifact that held the
/// contract (the `Signed.Body` of the `Peer`).
///
/// The descriptors hold documents, so they have many megabytes (30 MB for a Bitcoin ledger of nodo). Each entry
/// is one time in the result, so it is not larger than `bibliography`. Do not keep one result for each contract
/// of a message: many contracts can name the same entries. Build it when a `Payment` needs it.
pub fn contract_closure(
    bibliography: &Bibliography<'_>,
    contract: &Contract,
) -> Result<(Contract, Vec<Descriptor>), FormalError> {
    let entries = bibliography.entries();
    let refs = |parts: &[FormalPart]| -> Vec<u32> {
        parts.iter().filter_map(|p| if let Some(Part::Ref(i)) = &p.part { Some(*i) } else { None }).collect()
    };
    let mut roots: Vec<u32> = Vec::new();
    for descriptor in [&contract.ledger, &contract.protocol].into_iter().flatten() {
        bibliography.check_place(&descriptor.formal)?;
        roots.extend(refs(&descriptor.formal));
    }
    // Post-order with an explicit stack. The bibliography has no cycle ([`Bibliography::new`]).
    let mut position: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut order: Vec<u32> = Vec::new();
    for root in roots {
        if position.contains_key(&root) {
            continue;
        }
        let mut stack: Vec<(u32, Vec<u32>)> = vec![(root, refs(&entry(entries, root)?.formal))];
        position.insert(root, u32::MAX);
        while let Some((node, children)) = stack.last_mut() {
            match children.pop() {
                Some(child) if !position.contains_key(&child) => {
                    position.insert(child, u32::MAX);
                    let below = refs(&entry(entries, child)?.formal);
                    stack.push((child, below));
                }
                Some(_) => {}
                None => {
                    let node = *node;
                    position.insert(node, u32::try_from(order.len()).unwrap_or(u32::MAX));
                    order.push(node);
                    stack.pop();
                }
            }
        }
    }
    let remap = |parts: &[FormalPart]| -> Vec<FormalPart> {
        parts
            .iter()
            .map(|p| match &p.part {
                Some(Part::Ref(i)) => formal::reference(position.get(i).copied().unwrap_or(u32::MAX)),
                other => FormalPart { part: other.clone() },
            })
            .collect()
    };
    let mut out = contract.clone();
    for descriptor in [&mut out.ledger, &mut out.protocol].into_iter().flatten() {
        descriptor.formal = remap(&descriptor.formal);
    }
    let closure = order
        .iter()
        .map(|i| {
            let source = entry(entries, *i)?;
            Ok(Descriptor { tags: source.tags.clone(), prose: source.prose.clone(), formal: remap(&source.formal) })
        })
        .collect::<Result<Vec<_>, FormalError>>()?;
    Ok((out, closure))
}

fn entry(entries: &[Descriptor], index: u32) -> Result<&Descriptor, FormalError> {
    entries
        .get(index as usize)
        .ok_or(FormalError::OutOfRange { index, size: entries.len() })
}

/// The flat formal of a formal in catalog form. A reference that is not in [`NODO_CATALOG`] cannot be read, and
/// neither can a formal that is larger than [`MAX_REFS`] or [`MAX_AUTHORING`].
pub fn catalog_to_flat(parts: &[FormalPart]) -> Option<Vec<FormalPart>> {
    let mut text = Vec::new();
    let mut refs = 0;
    for part in parts {
        let bytes = match formal::unpack(part).ok()? {
            formal::Kind::Text(bytes) => bytes,
            formal::Kind::Ref(index) => {
                refs += 1;
                let (id, _) = NODO_CATALOG.iter().find(|(_, i)| *i == index)?;
                debug_assert_eq!(id.len(), ID_LENGTH);
                id.as_bytes()
            }
        };
        if refs > MAX_REFS || bytes.len() > MAX_AUTHORING - text.len() {
            return None;
        }
        text.extend_from_slice(bytes);
    }
    Some(if text.is_empty() { Vec::new() } else { vec![formal::text(&text)] })
}

/// The catalog form of a flat formal, as nodo writes it for a message with no bibliography. A formal that is
/// not flat is not changed.
pub fn flat_to_catalog(parts: &[FormalPart]) -> Vec<FormalPart> {
    match authoring(parts).map(String::from_utf8) {
        Some(Ok(text)) => catalog_form(&text),
        _ => parts.to_vec(),
    }
}

/// The quantities of a message in catalog form, as flat quantities, with [`MAX_FLAT_TEXT`] bytes of flat text
/// for the list at most. A quantity that cannot be read keeps its parts, and the balancer refuses it.
pub fn catalog_quantities(list: &mut [Quantity]) {
    let mut left = MAX_FLAT_TEXT;
    for d in list.iter_mut().filter_map(|q| q.descriptor.as_mut()) {
        let Some(flat) = catalog_to_flat(&d.formal) else {
            continue;
        };
        let size = authoring(&flat).map_or(0, |text| text.len());
        if let Some(rest) = left.checked_sub(size) {
            left = rest;
            d.formal = flat;
        }
    }
}

/// The quantities of a flat list, in catalog form.
pub fn quantities_to_catalog(list: &mut [Quantity]) {
    for q in list {
        if let Some(d) = &mut q.descriptor {
            d.formal = flat_to_catalog(&d.formal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::descriptors::RECEIPTS;

    #[test]
    fn the_closure_of_a_contract_keeps_the_structure_and_leaves_out_the_rest() {
        // entry 0: a leaf; 1: names 0; 2: names 0 and 1; 3: not used.
        let leaf = |text: &[u8]| Descriptor { formal: vec![formal::text(text)], ..Default::default() };
        let entries = vec![
            leaf(b"leaf"),
            Descriptor { formal: vec![formal::text(b"a="), formal::reference(0)], ..Default::default() },
            Descriptor {
                formal: vec![formal::reference(1), formal::text(b"+"), formal::reference(0)],
                ..Default::default()
            },
            leaf(b"unused"),
        ];
        let bibliography = Bibliography::new(&entries).unwrap();
        let contract = Contract {
            ledger: Some(Descriptor { formal: vec![formal::text(b"l="), formal::reference(2)], ..Default::default() }),
            ..Default::default()
        };
        let (wire, closure) = contract_closure(&bibliography, &contract).unwrap();
        assert_eq!(closure.len(), 3);
        let after = Bibliography::new(&closure).unwrap();
        let ledger = &wire.ledger.as_ref().unwrap().formal;
        assert_eq!(
            after.authoring(ledger).unwrap(),
            bibliography.authoring(&contract.ledger.as_ref().unwrap().formal).unwrap()
        );
        // A reference that no entry answers is an error.
        let missing = Descriptor { formal: vec![formal::reference(9)], ..Default::default() };
        let bad = Contract { ledger: Some(missing), ..contract };
        assert!(contract_closure(&bibliography, &bad).is_err());
    }

    /// A bibliography with one entry, and a descriptor that names it [`MAX_REFS`] times.
    fn many_references() -> (Vec<Descriptor>, Descriptor) {
        let leaf = Descriptor { formal: vec![formal::text(b"leaf")], ..Default::default() };
        let many = Descriptor { formal: vec![formal::reference(0); MAX_REFS], ..Default::default() };
        (vec![leaf], many)
    }

    #[test]
    fn a_message_with_too_much_flat_text_is_refused() {
        let (entries, many) = many_references();
        let bibliography = Bibliography::new(&entries).unwrap();
        let most = MAX_FLAT_TEXT / (MAX_REFS * ID_LENGTH);
        let policy = Policy { descriptor: Some(many), ..Default::default() };
        let mut small = EstimatedCost { conditions: vec![policy.clone(); most], ..Default::default() };
        assert_eq!(quote(&mut small, &bibliography), Ok(()));
        // The limit is for the message, not for each list.
        let mut large = EstimatedCost {
            conditions: vec![policy.clone(); most],
            promises: vec![policy.clone()],
            ..Default::default()
        };
        assert_eq!(quote(&mut large, &bibliography), Err(FormalError::FlatTooLong));
        let mut node = Peer { conditions: vec![policy.clone(); most + 1], ..Default::default() };
        assert_eq!(peer(&mut node, &bibliography), Err(FormalError::FlatTooLong));
        let quantity = Quantity { descriptor: policy.descriptor, ..Default::default() };
        let mut wanted = Resources { at_init: vec![quantity; most + 1], ..Default::default() };
        assert_eq!(resources(&mut wanted, &bibliography), Err(FormalError::FlatTooLong));
    }

    #[test]
    fn a_too_large_catalog_formal_cannot_be_read() {
        let index = NODO_CATALOG[0].1;
        assert!(catalog_to_flat(&vec![formal::reference(index); MAX_REFS]).is_some());
        assert_eq!(catalog_to_flat(&vec![formal::reference(index); MAX_REFS + 1]), None);
        assert_eq!(catalog_to_flat(&[formal::text(&vec![b'a'; MAX_AUTHORING + 1])]), None);
    }

    #[test]
    fn the_quantities_of_one_list_have_a_limit_of_flat_text() {
        let index = NODO_CATALOG[0].1;
        let formal = vec![formal::reference(index); MAX_REFS];
        let most = MAX_FLAT_TEXT / (MAX_REFS * ID_LENGTH);
        let quantity = Quantity { descriptor: Some(Descriptor { formal, ..Default::default() }), ..Default::default() };
        let mut list = vec![quantity.clone(); most + 1];
        catalog_quantities(&mut list);
        assert!(authoring(&list[most - 1].descriptor.as_ref().unwrap().formal).is_some());
        // The quantity after the limit keeps its references, so the balancer refuses it.
        assert_eq!(list[most], quantity);
    }

    #[test]
    fn a_catalog_formal_is_flat_after_the_round_trip() {
        let catalog = catalog_form(RECEIPTS);
        assert!(catalog.iter().any(|p| matches!(p.part, Some(Part::Ref(_)))));
        let flat = catalog_to_flat(&catalog).unwrap();
        assert_eq!(authoring(&flat).unwrap(), RECEIPTS.as_bytes());
        assert_eq!(flat_to_catalog(&flat), catalog);
    }

    #[test]
    fn an_index_that_the_catalog_does_not_know_cannot_be_read() {
        assert_eq!(catalog_to_flat(&[formal::reference(9999)]), None);
    }

    #[test]
    fn a_formal_with_a_reference_is_not_flat() {
        assert_eq!(authoring(&[formal::text(b"a="), formal::reference(0)]), None);
        assert_eq!(authoring(&[]), Some(Vec::new()));
    }
}
