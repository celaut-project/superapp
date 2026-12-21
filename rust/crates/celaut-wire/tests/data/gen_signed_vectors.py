"""The vectors of `Signed` in the format of nodo ad575e89 (`Signed.Body.bibliography`).

Run it from a checkout of nodo at the commit of `contract.lock`, with its python and protobuf below 7:

    PYTHONPATH=<nodo> PYTHONDONTWRITEBYTECODE=1 python3 gen_signed_vectors.py signed_vectors.json

It writes, for each type that celaut-wire reads or writes: the content, the digest of the `Signed` that
`src.identity.signed.wrap_with` gives for the seed `[7] * 32`, and the id and the `local_hash` of the context
and of the scheme in the bibliography of the body.
"""
import hashlib
import json
import sys

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

from protos import celaut_pb2 as celaut
from src.identity import schemas, signed
from src.utils import descriptor_file

SEED = bytes([7]) * 32

CONTENTS = {
    "celaut.Client": celaut.Client(client_id="abc"),
    "celaut.Amount": celaut.Amount(n="5"),
    "celaut.Peer": celaut.Peer(ts=1800000000),
    "celaut.EstimatedCost": celaut.EstimatedCost(),
    "celaut.BalanceStatement": celaut.BalanceStatement(head_seq=3, ts=1800000000),
    "celaut.ReputationProof": celaut.ReputationProof(ts=1000, pow_nonce=9),
    "celaut.StartReceipt": celaut.StartReceipt(),
    "celaut.TunnelCheckpoint": celaut.TunnelCheckpoint(),
}


def main(out):
    from protos import chat_pb2, observe_pb2
    contents = dict(CONTENTS)
    contents["celaut.chat.ChatEntry"] = chat_pb2.ChatEntry()
    contents["celaut.observe.ObserveCheckpoint"] = observe_pb2.ObserveCheckpoint()
    key = Ed25519PrivateKey.from_private_bytes(SEED)
    result = {"seed": SEED.hex(), "types": {}}
    for name, content in sorted(contents.items()):
        wrapped = signed.wrap_with(content, key)
        body = celaut.Signed.Body.FromString(wrapped.body)
        result["types"][name] = {
            "content": content.SerializeToString().hex(),
            # A Signed is some hundreds of kilobytes (the bibliography holds the documents): keep its digest.
            "signed_blake2b": hashlib.blake2b(wrapped.SerializeToString(), digest_size=32).hexdigest(),
            "body_blake2b": hashlib.blake2b(wrapped.body, digest_size=32).hexdigest(),
            "signature": wrapped.signature.hex(),
            "entries": len(body.bibliography),
            "context_hash": descriptor_file.local_hash(body.context, body.bibliography),
            "scheme_hash": descriptor_file.local_hash(body.scheme, body.bibliography),
            "context_id": descriptor_file.formal_id(descriptor_file.formal_text(body.context, body.bibliography)),
        }
    result["scheme_id"] = descriptor_file.file_id(signed.ED25519_REL)
    with open(out, "w") as f:
        json.dump(result, f, indent=1, sort_keys=True)
        f.write("\n")


if __name__ == "__main__":
    main(sys.argv[1])
