"""Write `src/descriptors.rs` and `tests/data/policy_vectors.json` from nodo 370dcc2f.

Run it from a checkout of nodo at the commit of `contract.lock`, with its python and protobuf below 7:

    PYTHONPATH=<nodo> PYTHONDONTWRITEBYTECODE=1 python3 gen_descriptors.py src/descriptors.rs tests/data/policy_vectors.json

For each descriptor that celaut-wire compares or writes it gives:
- the authoring text of its formal (the bytes of the file after `=== formal`), for a writer;
- the `local_hash` of nodo (`descriptor_file.local_hash` of the file in catalog form), for a reader. Nodo puts
  this hash in the hash of a movement and finds a kind, a rate or a setting by it.

The vectors are what `descriptor_file.message_bibliography` of nodo writes for the descriptors that the app sends in
a message (nodo#784): each formal with its references, and the SHA3-256 of the entries of the bibliography, one
serialized `Descriptor` after the other.
"""
import hashlib
import json
import os
import sys

from protos import celaut_pb2 as celaut
from src.utils import descriptor_file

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
# The messages of the vectors, by name: the files whose descriptors one message holds.
VECTORS = {
    "tunnel": ["policies/tunnel_request/receipts.descriptor", "policies/tunnel_request/remaining-hops.descriptor"],
    "hops": ["policies/tunnel_request/remaining-hops.descriptor"],
    "resources": [
        "quantities/resources/" + name + ".descriptor" for name in ("cpu", "memory", "disk", "device-memory")
    ],
}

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
    root = descriptor_file.ROOT

    def formal(rel):
        return descriptor_file.read(os.path.join(root, rel)).formal

    lines = []
    lines.append('''//! Descriptors of the contract that celaut-wire compares or writes. Each one is the formal of a file of
//! `contract/descriptors/` of nodo 370dcc2f (`src/utils/descriptor_file.py`: `parse`).
//!
//! This file is written by `tests/data/gen_descriptors.py`, from the files of nodo. Do not edit it by hand.
//!
//! A formal on the wire is a list of parts: text, and references into a bibliography
//! ([`crate::formal`]). A node knows a descriptor only by its structure: a descriptor has no names, and only its parts
//! decide. This module gives two things for each descriptor:
//!
//! - the authoring text (`NAME`): the formal as text, where each reference is the id of a file. A writer
//!   writes it in a message with its bibliography ([`crate::flat::write_bibliography`]).
//! - the local hash of nodo (`NAME_HASH`, [`crate::formal::Bibliography::local_hash`]): a reader
//!   finds the descriptor by it, in the bibliography of the message that holds it. The hash is the one that
//!   nodo gives to the file in its catalog.
''')
    for name, rel, doc in SINGLE:
        text = formal(rel)
        lines.append(f"/// {doc}")
        lines.append(f"pub const {name}: &str = {literal(text)};")
        lines.append(f"/// The local hash of [`{name}`].")
        lines.append(f"pub const {name}_HASH: &str = \"{local(rel)}\";")
        lines.append("")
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
    open(rust_out, "w").write("\n".join(lines))
    vectors = {}
    for name, rels in VECTORS.items():
        descriptors = [descriptor_file.load_message(rel) for rel in rels]
        message = celaut.TunnelRequest(policies=[celaut.Policy(descriptor=d) for d in descriptors])
        bibliography = descriptor_file.message_bibliography([message])
        digest = hashlib.sha3_256()
        for entry in bibliography:
            digest.update(entry.SerializeToString())
        vectors[name] = {
            "formals": [
                celaut.Descriptor(parts=p.descriptor.parts).SerializeToString().hex() for p in message.policies
            ],
            "entries": len(bibliography),
            "bibliography_sha3_256": digest.hexdigest(),
        }
    with open(json_out, "w") as f:
        json.dump(vectors, f, indent=1, sort_keys=True)
        f.write("\n")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
