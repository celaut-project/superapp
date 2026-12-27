//! The flat form of a formal: one text part that holds the authoring text.
//!
//! A reference part names an entry of the bibliography of the artifact that holds the descriptor. A
//! reader that has only the message needs that bibliography. A reader of many messages (the balancer,
//! the client) does not keep it. It reads each formal one time, when it takes the message in, and
//! writes the authoring text back ([`crate::formal::Bibliography::authoring`]) as one text part. The ids
//! of the files of the contract are Blake2b-256, so equal structures give equal text, and a flat
//! formal is equal to a known descriptor if its text is the text of the file.
//!
//! This module has the two steps for the message types that the client reads and writes:
//!
//! - [`flatten`], [`peer`], [`quote`], [`resources`], [`instance_state`], [`instance`]: from the wire form to the
//!   flat form, through the bibliography of the `Signed`, of the `Service` or of the message that held them. A
//!   formal that breaks a rule of the contract is an error, or keeps its references, and then it is equal to no
//!   known descriptor: the reader refuses it.
//! - [`write_bibliography`]: from the flat form to the wire form, for a message that the client sends
//!   (nodo#784). Each reference is an index into the `bibliography` of the message.

use std::cell::Cell;

use celaut_proto::celaut::{
    descriptor::part::Part, descriptor::Part as FormalPart, service::container::Resources, Contract, Descriptor, EstimatedCost, Instance,
    InstanceState, Layer, Peer, Policy, Quantity,
};

use crate::catalog::{Catalog, CatalogError};
use crate::formal::{self, Authoring, Bibliography, FormalError};

/// The most bytes of flat text for one message. A message can name one reference many times, so the limit for one
/// formal is not sufficient. [`peer`], [`quote`], [`resources`], [`instance_state`] and [`instance`] use it for one
/// call. All the formals of nodo ad575e89 that are not documents are 685 KB together, and a formal of a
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
        d.parts = flatten(bibliography, &d.parts)?;
    }
    Ok(())
}

fn policies(bibliography: &impl Authoring, list: &mut [Policy]) -> Result<(), FormalError> {
    list.iter_mut().try_for_each(|p| descriptor(bibliography, &mut p.descriptor))
}

fn quantities(bibliography: &impl Authoring, list: &mut [Quantity]) -> Result<(), FormalError> {
    list.iter_mut().try_for_each(|q| descriptor(bibliography, &mut q.descriptor))
}

/// The descriptors of a tree of protocol layers. The tree is a message that was decoded, so its depth is
/// bounded by the recursion limit of the decoder.
fn layer_places<'a>(layers: &'a mut [Layer], out: &mut Vec<&'a mut Descriptor>) {
    for layer in layers {
        out.extend(layer.protocol.as_mut());
        layer_places(&mut layer.above, out);
    }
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
        let mut protocols = Vec::new();
        layer_places(&mut uri.protocol, &mut protocols);
        for protocol in protocols {
            protocol.parts = flatten(bibliography, &protocol.parts)?;
        }
        policies(bibliography, &mut uri.facts)?;
    }
    for rate in &mut peer.payment_contracts {
        contract(bibliography, &mut rate.contract)?;
    }
    for rate in &mut peer.rates {
        descriptor(bibliography, &mut rate.descriptor)?;
        for target in &mut rate.target {
            target.parts = flatten(bibliography, &target.parts)?;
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
/// each reference of the contract and of the entries is the new index. Nothing else changes (the
/// text stays), so the node compares the same structure. `bibliography` is the one of the artifact that held the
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
        bibliography.check_place(&descriptor.parts)?;
        roots.extend(refs(&descriptor.parts));
    }
    // Post-order with an explicit stack. The bibliography has no cycle ([`Bibliography::new`]).
    let mut position: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
    let mut order: Vec<u32> = Vec::new();
    for root in roots {
        if position.contains_key(&root) {
            continue;
        }
        let mut stack: Vec<(u32, Vec<u32>)> = vec![(root, refs(&entry(entries, root)?.parts))];
        position.insert(root, u32::MAX);
        while let Some((node, children)) = stack.last_mut() {
            match children.pop() {
                Some(child) if !position.contains_key(&child) => {
                    position.insert(child, u32::MAX);
                    let below = refs(&entry(entries, child)?.parts);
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
        descriptor.parts = remap(&descriptor.parts);
    }
    let closure = order
        .iter()
        .map(|i| {
            let source = entry(entries, *i)?;
            Ok(Descriptor { parts: remap(&source.parts) })
        })
        .collect::<Result<Vec<_>, FormalError>>()?;
    Ok((out, closure))
}

fn entry(entries: &[Descriptor], index: u32) -> Result<&Descriptor, FormalError> {
    entries
        .get(index as usize)
        .ok_or(FormalError::OutOfRange { index, size: entries.len() })
}

/// Make flat each formal at `list` that can be read in `bibliography`. A formal that cannot be read, or that is
/// over the limit of flat text, keeps its parts.
fn flatten_readable<'a>(bibliography: &impl Authoring, list: impl IntoIterator<Item = &'a mut Descriptor>) {
    for d in list {
        if let Ok(flat) = flatten(bibliography, &d.parts) {
            d.parts = flat;
        }
    }
}

/// The descriptors of an `Instance`: the protocols of its interface, and the protocols and the facts of its
/// addresses.
fn instance_places(instance: &mut Instance) -> Vec<&mut Descriptor> {
    let mut out = Vec::new();
    for slot in instance.api.iter_mut().flat_map(|a| a.slot.iter_mut()) {
        layer_places(&mut slot.protocol, &mut out);
    }
    for uri in instance.uri_slot.iter_mut().flat_map(|s| s.uri.iter_mut()) {
        layer_places(&mut uri.protocol, &mut out);
        out.extend(uri.facts.iter_mut().filter_map(|p| p.descriptor.as_mut()));
    }
    out
}

/// Make flat the protocols and the facts of the addresses of an `Instance`, through `bibliography`, the one of the message that
/// held it (`ServiceInstance`). A bibliography that breaks a rule reads no formal.
pub fn instance(instance: &mut Instance, bibliography: &[Descriptor]) {
    let Ok(bibliography) = Bibliography::new(bibliography) else {
        return;
    };
    flatten_readable(&Limited::new(&bibliography), instance_places(instance));
}

/// Make flat the resources, the devices and the address facts of an `InstanceState`, through its own
/// `bibliography`, and drop the bibliography: it has many megabytes, and a flat formal does not need it. A formal
/// that cannot be read keeps its references, so no reader takes it for a descriptor that it knows: a balance can
/// still be read.
pub fn instance_state(state: &mut InstanceState) {
    let entries = std::mem::take(&mut state.bibliography);
    let Ok(bibliography) = Bibliography::new(&entries) else {
        return;
    };
    let bibliography = &Limited::new(&bibliography);
    flatten_readable(bibliography, state.resources.iter_mut().filter_map(|q| q.descriptor.as_mut()));
    for device in state.devices.iter_mut().filter_map(|d| d.device.as_mut()) {
        let quantities = device.resources.iter_mut().chain(device.benchmarks.iter_mut()).map(|q| &mut q.descriptor);
        let facts = device.facts.iter_mut().map(|p| &mut p.descriptor);
        let all = std::iter::once(&mut device.architecture).chain(quantities).chain(facts);
        flatten_readable(bibliography, all.filter_map(Option::as_mut));
    }
    if let Some(instance) = &mut state.instance {
        flatten_readable(bibliography, instance_places(instance));
    }
}

/// Write the flat formals at `places` in the wire form, and give the `bibliography` of the message that holds them
/// (nodo `descriptor_file.message_bibliography`): the closure of the files of the contract that they name. An id
/// that is no file of [`Catalog::embedded`] stays text. A formal that is not flat is an error: its references
/// belong to another bibliography. After an error no place is changed.
pub fn write_bibliography(places: &mut [&mut Vec<FormalPart>]) -> Result<Vec<Descriptor>, CatalogError> {
    let catalog = Catalog::embedded();
    let mut converted = places
        .iter()
        .map(|p| authoring(p).map(|text| catalog.convert(&text, false)).ok_or(CatalogError::NotFlat))
        .collect::<Result<Vec<_>, _>>()?;
    let mut all: Vec<&mut Vec<FormalPart>> = converted.iter_mut().collect();
    let entries = catalog.bibliography(&mut all, &[])?;
    for (place, wire) in places.iter_mut().zip(converted) {
        **place = wire;
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::descriptors::RECEIPTS;
    use crate::formal::{ID_LENGTH, MAX_REFS};

    #[test]
    fn the_closure_of_a_contract_keeps_the_structure_and_leaves_out_the_rest() {
        // entry 0: a leaf; 1: names 0; 2: names 0 and 1; 3: not used.
        let leaf = |text: &[u8]| Descriptor { parts: vec![formal::text(text)] };
        let entries = vec![
            leaf(b"leaf"),
            Descriptor { parts: vec![formal::text(b"a="), formal::reference(0)] },
            Descriptor {
                parts: vec![formal::reference(1), formal::text(b"+"), formal::reference(0)],
            },
            leaf(b"unused"),
        ];
        let bibliography = Bibliography::new(&entries).unwrap();
        let contract = Contract {
            ledger: Some(Descriptor { parts: vec![formal::text(b"l="), formal::reference(2)] }),
            ..Default::default()
        };
        let (wire, closure) = contract_closure(&bibliography, &contract).unwrap();
        assert_eq!(closure.len(), 3);
        let after = Bibliography::new(&closure).unwrap();
        let ledger = &wire.ledger.as_ref().unwrap().parts;
        assert_eq!(
            after.authoring(ledger).unwrap(),
            bibliography.authoring(&contract.ledger.as_ref().unwrap().parts).unwrap()
        );
        // A reference that no entry answers is an error.
        let missing = Descriptor { parts: vec![formal::reference(9)] };
        let bad = Contract { ledger: Some(missing), ..contract };
        assert!(contract_closure(&bibliography, &bad).is_err());
    }

    /// A bibliography with one entry, and a descriptor that names it [`MAX_REFS`] times.
    fn many_references() -> (Vec<Descriptor>, Descriptor) {
        let leaf = Descriptor { parts: vec![formal::text(b"leaf")] };
        let many = Descriptor { parts: vec![formal::reference(0); MAX_REFS] };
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

    fn quantity(formal: Vec<FormalPart>) -> Quantity {
        Quantity { descriptor: Some(Descriptor { parts: formal }), ..Default::default() }
    }

    fn text_of(q: &Quantity) -> Option<Vec<u8>> {
        authoring(&q.descriptor.as_ref().unwrap().parts)
    }

    /// A state whose bibliography has its entries in an order that is not the order of any list of files.
    fn state(bibliography: Vec<Descriptor>, formals: Vec<Vec<FormalPart>>) -> InstanceState {
        InstanceState {
            resources: formals.into_iter().map(quantity).collect(),
            bibliography,
            ..Default::default()
        }
    }

    #[test]
    fn a_state_is_read_through_its_own_bibliography() {
        let leaf = |text: &[u8]| Descriptor { parts: vec![formal::text(text)] };
        let mut read = state(
            vec![leaf(b"second"), leaf(b"first")],
            vec![vec![formal::text(b"a="), formal::reference(1)], vec![formal::reference(0)], vec![formal::reference(2)]],
        );
        instance_state(&mut read);
        let first = format!("a={}", formal::authoring_id(b"first"));
        assert_eq!(text_of(&read.resources[0]), Some(first.into_bytes()));
        assert_eq!(text_of(&read.resources[1]), Some(formal::authoring_id(b"second").into_bytes()));
        // A reference out of range keeps its parts, so no reader takes it.
        assert_eq!(text_of(&read.resources[2]), None);
        assert!(read.bibliography.is_empty());
    }

    #[test]
    fn a_bibliography_with_a_cycle_reads_no_formal() {
        let circle = Descriptor { parts: vec![formal::reference(0)] };
        let mut read = state(vec![circle], vec![vec![formal::reference(0)]]);
        instance_state(&mut read);
        assert_eq!(text_of(&read.resources[0]), None);
    }

    #[test]
    fn what_is_written_reads_back_as_its_text() {
        let flat = vec![formal::text(RECEIPTS.as_bytes())];
        let mut place = flat.clone();
        let entries = write_bibliography(&mut [&mut place]).unwrap();
        assert!(place.iter().any(|p| matches!(p.part, Some(Part::Ref(_)))));
        let bibliography = Bibliography::new(&entries).unwrap();
        assert_eq!(flatten(&bibliography, &place).unwrap(), flat);
    }

    #[test]
    fn a_formal_that_is_not_flat_is_not_written() {
        let mut good = vec![formal::text(RECEIPTS.as_bytes())];
        let mut bad = vec![formal::reference(0)];
        let before = good.clone();
        assert_eq!(write_bibliography(&mut [&mut good, &mut bad]).unwrap_err(), CatalogError::NotFlat);
        assert_eq!(good, before);
    }

    #[test]
    fn an_index_of_an_empty_bibliography_cannot_be_read() {
        let mut read = state(Vec::new(), vec![vec![formal::reference(0)]]);
        instance_state(&mut read);
        assert_eq!(text_of(&read.resources[0]), None);
    }

    fn label(bibliography: &Bibliography<'_>, parts: &[FormalPart]) -> String {
        celaut_balancer::known::label(&Descriptor { parts: flatten(bibliography, parts).unwrap() })
    }

    /// A literal id in a text gives the same flat text as a reference, but not the same local hash. So
    /// neither of the two is shown with a hash, and no formal changes what another one shows.
    #[test]
    fn a_literal_id_does_not_get_or_change_the_hash_of_a_reference() {
        let entries = vec![
            Descriptor { parts: vec![formal::text(b"x")] },
            Descriptor { parts: vec![formal::text(b"y")] },
        ];
        let bibliography = Bibliography::new(&entries).unwrap();
        let id = formal::authoring_id(b"x");
        // S1: ["one=<id of x>"] as literal text, and ["one=", ref x].
        let literal = vec![formal::text(format!("one={id}").as_bytes())];
        let referred = vec![formal::text(b"one="), formal::reference(0)];
        assert_ne!(bibliography.local_hash(&literal), bibliography.local_hash(&referred));
        assert_eq!(label(&bibliography, &referred), "unknown");
        assert_eq!(label(&bibliography, &literal), "unknown");
        // S2: ["a=<id of x>;b=", ref y] does not change ["a=", ref x, ";b=", ref y].
        let both = vec![formal::text(b"a="), formal::reference(0), formal::text(b";b="), formal::reference(1)];
        let mixed = vec![formal::text(format!("a={id};b=").as_bytes()), formal::reference(1)];
        let before = label(&bibliography, &both);
        assert_eq!(label(&bibliography, &mixed), "unknown");
        assert_eq!(label(&bibliography, &both), before);
        assert_eq!(before, "unknown");
    }

    /// The hash of a text with no id is the one of nodo 370dcc2f (`formal_parts.local_hash`), and
    /// [`Bibliography::local_hash`] gives the one of nodo also for a formal with references.
    #[test]
    fn the_local_hashes_are_the_ones_of_nodo() {
        let entries = vec![
            Descriptor { parts: vec![formal::text(b"leaf")] },
            Descriptor { parts: vec![formal::text(b"mid="), formal::reference(0)] },
            Descriptor {
                parts: vec![formal::text(b"top="), formal::reference(1), formal::text(b";"), formal::reference(0)],
            },
        ];
        let bibliography = Bibliography::new(&entries).unwrap();
        for (parts, expected) in [
            (vec![formal::text(b"name=other")], "e347a3b0cb58"),
            (vec![formal::text(&[b'a'; 300])], "73e6f0509bd7"),
        ] {
            assert_eq!(&bibliography.local_hash(&parts).unwrap()[..12], expected);
            assert_eq!(label(&bibliography, &parts), format!("unknown {expected}"));
        }
        for (parts, expected) in [
            (vec![formal::text(b"kind="), formal::reference(2)], "1356d65eab31"),
            (vec![formal::reference(0)], "23da740da893"),
        ] {
            assert_eq!(&bibliography.local_hash(&parts).unwrap()[..12], expected);
            assert_eq!(label(&bibliography, &parts), "unknown");
        }
    }

    #[test]
    fn a_formal_with_a_reference_is_not_flat() {
        assert_eq!(authoring(&[formal::text(b"a="), formal::reference(0)]), None);
        assert_eq!(authoring(&[]), Some(Vec::new()));
    }
}
