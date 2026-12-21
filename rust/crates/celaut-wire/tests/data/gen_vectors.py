"""The statement and the chat vectors of celaut-wire, from the code of nodo ad575e89.

Run it from a checkout of nodo at the commit of `contract.lock`, with its python and protobuf below 7:

    cd <nodo> && PYTHONPATH=<nodo> PYTHONDONTWRITEBYTECODE=1 python3 <here>/gen_vectors.py OUT_DIR

It writes OUT_DIR/statement_vectors.json and OUT_DIR/node_chat.json. A message is signed with the key of the
seed `bytes(range(32))` and `signed.wrap_with`. The output is the same at each run: Ed25519 is deterministic and
nothing reads the clock or a random source.

A statement holds the kind of each movement as a descriptor with references. The references of a message that nodo
builds index its own list of files, and the writer of the bibliography changes them. So the file does not hold the
bytes of the statement (some megabytes: the bibliography holds the documents). It holds the rows, the hash of each
movement (`ledger.message_hash`) and the digest of the `Signed`. A test builds the same statement from the rows and
compares them.
"""
import hashlib
import json
import os
import sys

# The example configuration of nodo, in a temporary directory (`tests/config_bootstrap.py` of nodo).
sys.path.insert(0, os.getcwd())
from tests.config_bootstrap import load_example_config  # noqa: E402

load_example_config()

from cryptography.hazmat.primitives import serialization  # noqa: E402
from cryptography.hazmat.primitives.asymmetric import ed25519  # noqa: E402

from protos import celaut_pb2 as pb  # noqa: E402
from protos import chat_pb2  # noqa: E402
from src.database import ledger  # noqa: E402
from src.identity import chat_signature as cs  # noqa: E402
from src.identity import signed  # noqa: E402

OUT = sys.argv[1]
KEY = ed25519.Ed25519PrivateKey.from_private_bytes(bytes(range(32)))
PEER_ID = KEY.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw).hex()
TS = 1798329600


def digest(data):
    return hashlib.blake2b(data, digest_size=32).hexdigest()


def hex_of(hash_message):
    return hash_message.value.hex() if hash_message.value else ""


def dump(name, value):
    with open(os.path.join(OUT, name), "w") as f:
        json.dump(value, f, indent=1, sort_keys=True)
        f.write("\n")


# -- Statements ------------------------------------------------------------------------------

def rows():
    child = ledger.instance_ref("child-token")
    return [
        ("start", 1000, "", {"execution_name": "ab" * 32}),
        ("maintenance", -10, "", {"seconds": "60"}),
        ("child_start", -100, child, {"actor": "instance"}),
        ("child_bound", 0, child, {"starts_seq": "3", "service_id": "cd" * 32}),
        ("refund", -890, "", {"refunds_seq": "1"}),
        ("stop", 0, "", {"reason": "stopped", "leftover": "0"}),
    ]


def statement(name, account, table, **fields):
    ref = ledger.account_ref(account)
    prev, balance, movements, out = ledger.genesis_hash_of_ref(ref), 0, [], []
    for seq, (kind, amount, instance_ref, detail) in enumerate(table, 1):
        balance += amount
        m = ledger.movement_message(prev, seq, 1798329000 + seq, amount, balance, kind, instance_ref, detail)
        movements.append(m)
        prev = ledger.message_hash(m)
        out.append({
            "stem": kind.replace("_", "-"), "seq": seq, "ts": m.ts, "amount": m.amount.n,
            "balance_after": m.balance_after.n, "value": m.kind.value.hex(),
            "instance_ref": hex_of(m.instance_ref), "prev_hash": hex_of(m.prev_hash), "hash": prev,
        })
    s = pb.BalanceStatement(
        ts=TS, account_ref=ledger.to_hash(ref), from_seq=1 if table else 0, to_seq=len(table),
        head_seq=len(table), head_hash=ledger.to_hash(prev), balance=pb.Amount(n=str(balance)), **fields)
    s.movements.extend(movements)
    wrapped = signed.wrap_with(s, KEY)
    body = pb.Signed.Body.FromString(wrapped.body)
    return {
        "name": name, "account": account, "account_ref": ref, "genesis_hash": ledger.genesis_hash(account),
        "movements": out, "head_hash": prev, "balance": balance, "entries": len(body.bibliography),
        "body_blake2b": digest(wrapped.body), "signed_blake2b": digest(wrapped.SerializeToString()),
        "signature": wrapped.signature.hex(),
    }


def statements():
    child = ledger.instance_ref("child-token")
    return {
        "peer_id": PEER_ID,
        "statements": [
            statement("plain", "client-1", rows()),
            statement("with_ref", "client-1", rows(), relayed=True, instance_ref=ledger.to_hash(child),
                      service_id=pb.Hash(type=ledger.hash_type(), value=bytes.fromhex("cd" * 32)),
                      oldest_seq=1, retention_days=30),
            statement("empty_account", "client-2", []),
        ],
    }


# -- Chat entries ----------------------------------------------------------------------------

def wrap(content):
    return signed.wrap_with(content, KEY)


def chat():
    client_id, number = "client-1", 1
    ref = cs.client_ref(client_id)
    prev, good = cs.genesis_hash(ref, number), []
    for sequence, (from_operator, text) in enumerate([(False, "hello"), (True, "hello, how can I help?")], 1):
        entry = chat_pb2.ChatEntry(
            sequence=sequence, conversation_id=number, ts=TS + sequence, from_operator=from_operator,
            body=text, prev_hash=cs.as_hash(prev), client_ref=cs.as_hash(ref))
        prev = cs.entry_hash(ref, entry)
        good.append(wrap(entry))
    first = cs.content(good[0])
    other_key = ed25519.Ed25519PrivateKey.from_private_bytes(bytes([9] * 32))
    other_client = chat_pb2.ChatEntry()
    other_client.CopyFrom(first)
    other_client.client_ref.CopyFrom(cs.as_hash(cs.client_ref("client-2")))
    # Field 99 (varint 1) is not a field of ChatEntry: protobuf keeps it, and so does the body that nodo signs.
    unknown = chat_pb2.ChatEntry.FromString(first.SerializeToString() + bytes([0x98, 0x06, 1]))
    # A case is a content, the type of its context and the key: a test signs it with `sign_with_seed`, and the body
    # must be the one of nodo (a `Signed` of a chat entry is some hundreds of kilobytes: the bibliography holds the
    # documents of the schema).
    chat_type, other_seed = "celaut.chat.ChatEntry", bytes([9] * 32)
    cases = [
        ("first", chat_type, first.SerializeToString(), bytes(range(32)), False),
        ("answer", chat_type, cs.content(good[1]).SerializeToString(), bytes(range(32)), False),
        ("wrong_signer", chat_type, first.SerializeToString(), other_seed, False),
        ("wrong_client_ref", chat_type, other_client.SerializeToString(), bytes(range(32)), False),
        ("bad_signature", chat_type, first.SerializeToString(), bytes(range(32)), True),
        ("unknown_field", chat_type, unknown.SerializeToString(), bytes(range(32)), False),
        ("not_a_chat_entry", "celaut.StartReceipt", pb.StartReceipt(ts=TS).SerializeToString(), bytes(range(32)), False),
    ]
    out = []
    for name, type_name, content, seed, flip in cases:
        key = ed25519.Ed25519PrivateKey.from_private_bytes(seed)
        message = signed.wrap_with(
            chat_pb2.ChatEntry.FromString(content) if type_name == chat_type else pb.StartReceipt.FromString(content), key)
        body = message.body
        if flip:
            message = pb.Signed(body=body, signature=bytes([message.signature[0] ^ 1]) + message.signature[1:])
        opened = cs.open_entry(message, ref, PEER_ID)
        out.append({
            "name": name, "type": type_name, "content": content.hex(), "seed": seed.hex(), "flip_signature": flip,
            "body_blake2b": digest(body), "signature": message.signature.hex(), "opens": opened is not None,
            "sequence": opened.sequence if opened is not None else None,
            "body": opened.body if opened is not None else None,
        })
    return {
        "client_id": client_id, "client_ref": ref, "peer_id": PEER_ID, "cases": out,
        "entry_hashes": [cs.entry_hash(ref, cs.content(g)) for g in good],
    }


dump("statement_vectors.json", statements())
dump("node_chat.json", chat())
