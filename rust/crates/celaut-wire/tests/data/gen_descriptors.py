"""Write `src/descriptors.rs` and `tests/data/policy_vectors.json` from nodo ad575e89.

Run it from a checkout of nodo at the commit of `contract.lock`, with its python and protobuf below 7:

    PYTHONPATH=<nodo> PYTHONDONTWRITEBYTECODE=1 python3 gen_descriptors.py src/descriptors.rs tests/data/policy_vectors.json

For each descriptor that celaut-wire compares or writes it gives:
- the authoring text of its formal (the bytes of the file after `=== formal`), for a writer;
- the `local_hash` of nodo (`descriptor_file.local_hash` of the file in catalog form), for a reader. Nodo puts
  this hash in the hash of a movement and finds a kind, a rate or a setting by it.
- for a setting that goes in a message with no bibliography (`TunnelRequest.policies`,
  `BalanceStatementRequest.policies`), the index of each id in the sorted `files()` of nodo: the references of such
  a policy are the indexes of the catalog of the receiver (`policies.make`).
"""
import json
import sys

from protos import celaut_pb2 as celaut
from src.utils import descriptor_file, formal_parts, policies

KINDS = [
    "deposit", "credit", "debit", "start", "build", "maintenance", "child-start", "child-bound", "top-up",
    "withdrawal", "refund", "tunnel", "resource-change", "statement-query", "stop", "hibernate", "wake",
]
SINGLE = [
    ("RATE_STATEMENT_QUERY", "prices/node/statement-query.descriptor",
     "The `formal` of the rate `statement-query` of a node (`prices/node/statement-query.descriptor`): the price of one\n"
     "/// answer of `GetBalanceStatement`, in MU."),
    ("RATE_STATEMENT_ROW", "prices/node/statement-row.descriptor",
     "The `formal` of the rate `statement-row`: the price of one movement of an answer, in MU."),
    ("RATE_TUNNEL_OPEN", "prices/node/tunnel-open.descriptor",
     "`prices/node/tunnel-open.descriptor`: the rate of one stream of a `ServiceTunnel`, in MU\n"
     "/// (nodo `rates.rates_by_name` name `tunnel-open`)."),
    ("REMAINING_HOPS", "policies/tunnel_request/remaining-hops.descriptor",
     "`policies/tunnel_request/remaining-hops.descriptor`. It is the formal of\n"
     "/// `policies/balance_statement_request/remaining-hops.descriptor` too."),
    ("RECEIPTS", "policies/tunnel_request/receipts.descriptor", "`policies/tunnel_request/receipts.descriptor`."),
]
# The resources that a quantity of `ModifyServiceSystemResources` names (a message with no bibliography).
RESOURCES = [
    "quantities/resources/" + name + ".descriptor" for name in ("cpu", "memory", "disk", "device-memory")
]


def literal(data):
    out = []
    for b in data:
        c = chr(b)
        if c == "\n":
            out.append("\\n")
        elif c == '"':
            out.append('\\"')
        elif c == "\\":
            out.append("\\\\")
        elif 32 <= b < 127:
            out.append(c)
        else:
            raise ValueError(f"byte {b}")
    return '"' + "".join(out) + '"'


def local(rel):
    return descriptor_file.file_hash(rel)


def main(rust_out, json_out):
    files = descriptor_file.files()
    root = descriptor_file.ROOT
    import os

    def formal(rel):
        return descriptor_file.read(os.path.join(root, rel)).formal

    lines = []
    lines.append('''//! Descriptors of the contract that celaut-wire compares or writes. Each one is the formal of a file of
//! `contract/descriptors/` of nodo ad575e89 (`src/utils/descriptor_file.py`: `parse`).
//!
//! This file is written by `tests/data/gen_descriptors.py`, from the files of nodo. Do not edit it by hand.
//!
//! A formal on the wire is a list of parts: text, and references into a bibliography
//! ([`crate::formal`]). A node knows a descriptor only by its structure: the tags and the prose never
//! decide. This module gives two things for each descriptor:
//!
//! - the authoring text (`NAME`): the formal as text, where each reference is the id of a file. A writer
//!   uses it ([`catalog_form`]).
//! - the local hash of nodo (`NAME_HASH`, [`crate::formal::Bibliography::local_hash`]): a reader
//!   finds the descriptor by it, in the bibliography of the message that holds it. The hash is the one that
//!   nodo gives to the file in its catalog.

use celaut_proto::celaut::{formal_part::Part, FormalPart};

use crate::formal;
''')
    ids = {}  # id -> index in files()
    def note_ids(text):
        for m in formal_parts.ID.finditer(text):
            fid = m.group(0).decode()
            if fid not in ids:
                found = None
                for i, rel in enumerate(files):
                    if descriptor_file.file_id(rel) == fid:
                        found = i
                        break
                ids[fid] = found
    for name, rel, doc in SINGLE:
        text = formal(rel)
        lines.append(f"/// {doc}")
        lines.append(f"pub const {name}: &str = {literal(text)};")
        lines.append(f"/// The local hash of [`{name}`].")
        lines.append(f"pub const {name}_HASH: &str = \"{local(rel)}\";")
        lines.append("")
        if name in ("REMAINING_HOPS", "RECEIPTS"):
            note_ids(text)
    for rel in RESOURCES:
        note_ids(formal(rel))
    lines.append("/// The kinds of a `BalanceMovement`: the stem of each file of `balance_movements/` and")
    lines.append("/// its formal (nodo `src/database/ledger.py`: `_stems_by_formal`).")
    lines.append(f"pub const MOVEMENT_KINDS: [(&str, &str); {len(KINDS)}] = [")
    for k in KINDS:
        lines.append(f"    ({literal(k.encode())}, {literal(formal('balance_movements/' + k + '.descriptor'))}),")
    lines.append("];")
    lines.append("")
    lines.append("/// The local hash of each kind of [`MOVEMENT_KINDS`], by stem (nodo `ledger._stems_by_hash`).")
    lines.append(f"pub const MOVEMENT_KIND_HASHES: [(&str, &str); {len(KINDS)}] = [")
    for k in KINDS:
        lines.append(f"    ({literal(k.encode())}, \"{local('balance_movements/' + k + '.descriptor')}\"),")
    lines.append("];")
    lines.append("")
    lines.append("/// The index of a file in the sorted list of the descriptor files of nodo at the commit of")
    lines.append("/// `contract.lock` (`descriptor_file.files()`), by the id of the file. A message with no bibliography")
    lines.append("/// (`TunnelRequest.policies`, `BalanceStatementRequest.policies`) holds its policies in catalog form: a")
    lines.append("/// reference is such an index, read by the receiver in its own list (`policies.make`). Only the ids that")
    lines.append("/// the formals of [`REMAINING_HOPS`], [`RECEIPTS`] and of the four resources of a quantity name are here.")
    lines.append("pub const NODO_CATALOG: &[(&str, u32)] = &[")
    for fid, i in sorted(ids.items(), key=lambda kv: kv[1]):
        lines.append(f"    (\n        {literal(fid.encode())},\n        {i},\n    ),")
    lines.append("];")
    lines.append('''
/// The formal of a setting in catalog form, as nodo `policies.make` writes it: the parts of the authoring text,
/// with the id of each file of [`NODO_CATALOG`] as a reference to its index. An id that is not in the list
/// stays text.
pub fn catalog_form(authoring: &str) -> Vec<FormalPart> {
    let (parts, ids) = formal::to_parts(authoring.as_bytes());
    let place = |v: u32| {
        let id = ids.get(v as usize)?;
        NODO_CATALOG.iter().find(|(known, _)| known == id).map(|(_, index)| *index)
    };
    formal::normalize(parts.into_iter().map(|part| match part.part {
        Some(Part::Ref(v)) => match place(v) {
            Some(index) => formal::reference(index),
            None => formal::text(ids.get(v as usize).map_or(&[][..], |id| id.as_bytes())),
        },
        other => FormalPart { part: other },
    }))
}
''')
    open(rust_out, "w").write("\n".join(lines))
    vectors = {}
    for name, rel, _ in SINGLE:
        if name in ("REMAINING_HOPS", "RECEIPTS"):
            msg = policies.make(policies.REMAINING_HOPS if name == "REMAINING_HOPS" else policies.RECEIPTS, b"")
            vectors[name] = celaut.Descriptor(formal=msg.descriptor.formal).SerializeToString().hex()
    with open(json_out, "w") as f:
        json.dump(vectors, f, indent=1, sort_keys=True)
        f.write("\n")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
