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

use celaut_proto::celaut::{
    formal_part::Part, service::container::Resources, Contract, Descriptor, EstimatedCost, FormalPart, Peer, Policy,
    Quantity,
};

use crate::descriptors::{catalog_form, NODO_CATALOG};
use crate::formal::{self, Bibliography, FormalError};

/// The flat formal of `parts`: the authoring text as one text part. An empty formal stays empty.
pub fn flatten(bibliography: &Bibliography<'_>, parts: &[FormalPart]) -> Result<Vec<FormalPart>, FormalError> {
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

fn descriptor(bibliography: &Bibliography<'_>, d: &mut Option<Descriptor>) -> Result<(), FormalError> {
    if let Some(d) = d {
        d.formal = flatten(bibliography, &d.formal)?;
    }
    Ok(())
}

fn policies(bibliography: &Bibliography<'_>, list: &mut [Policy]) -> Result<(), FormalError> {
    list.iter_mut().try_for_each(|p| descriptor(bibliography, &mut p.descriptor))
}

fn quantities(bibliography: &Bibliography<'_>, list: &mut [Quantity]) -> Result<(), FormalError> {
    list.iter_mut().try_for_each(|q| descriptor(bibliography, &mut q.descriptor))
}

fn contract(bibliography: &Bibliography<'_>, c: &mut Option<Contract>) -> Result<(), FormalError> {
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
    policies(bibliography, &mut quote.conditions)?;
    policies(bibliography, &mut quote.promises)
}

/// Make flat the quantities of the resources of a container. `bibliography` is the one of
/// the `Service`.
pub fn resources(resources: &mut Resources, bibliography: &Bibliography<'_>) -> Result<(), FormalError> {
    quantities(bibliography, &mut resources.at_init)?;
    quantities(bibliography, &mut resources.at_most)?;
    quantities(bibliography, &mut resources.benchmarks)
}

/// A contract in the wire form, with the descriptors that its formals name at any depth: the `Contract` and the
/// bibliography of a `Payment` that holds it. The entries are the ones of `bibliography`, children first, and
/// each reference of the contract and of the entries is the new index. Nothing else changes (tags, prose and
/// text), so the node compares the same structure. `bibliography` is the one of the artifact that held the
/// contract (the `Signed.Body` of the `Peer`).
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

/// The flat formal of a formal in catalog form. A reference that is not in [`NODO_CATALOG`] cannot be read.
pub fn catalog_to_flat(parts: &[FormalPart]) -> Option<Vec<FormalPart>> {
    let mut text = Vec::new();
    for part in parts {
        match formal::unpack(part).ok()? {
            formal::Kind::Text(bytes) => text.extend_from_slice(bytes),
            formal::Kind::Ref(index) => {
                let (id, _) = NODO_CATALOG.iter().find(|(_, i)| *i == index)?;
                text.extend_from_slice(id.as_bytes());
            }
        }
    }
    Some(if text.is_empty() { Vec::new() } else { vec![formal::text(&text)] })
}

/// The catalog form of a flat formal, as nodo writes it for a message with no bibliography. A formal that is
/// not flat is not changed.
pub fn flat_to_catalog(parts: &[FormalPart]) -> Vec<FormalPart> {
    match authoring(parts).map(|text| String::from_utf8(text)) {
        Some(Ok(text)) => catalog_form(&text),
        _ => parts.to_vec(),
    }
}

/// The quantities of a message in catalog form, as flat quantities. A quantity that cannot be read keeps its
/// parts, and the balancer refuses it.
pub fn catalog_quantities(list: &mut [Quantity]) {
    for q in list {
        if let Some(d) = &mut q.descriptor {
            if let Some(flat) = catalog_to_flat(&d.formal) {
                d.formal = flat;
            }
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
