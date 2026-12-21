"""Write a Signed Client in its block transport form, as nodo sends it, with the code of nodo.

Run it from a nodo checkout (commit ad575e89) with its venv, with protobuf below 7:

    cd nodo && PYTHONDONTWRITEBYTECODE=1 venv/bin/python <path>/gen_block_vector.py OUT_DIR

It writes `signed_client_blocks.bin`: the Buffers of the stream, each with a 4-byte big-endian length. The
seed of the key is 32 bytes of 0x07. The test `tests/block_transport.rs` reads it.
"""
import os
import struct
import sys
import tempfile

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from bee_rpc.utils import Enviroment
from bee_rpc.client import serialize_to_buffer

out = sys.argv[1]
blocks = tempfile.mkdtemp()
Enviroment.block_dir = blocks + "/"
# nodo.py sets the depth of the markers inside a block to the maximum: a document is a block inside the body.
Enviroment.block_depth = 32

from protos import celaut_pb2 as celaut
from src.identity import signed as signed_mod
from src.utils import descriptor_blocks

key = Ed25519PrivateKey.from_private_bytes(bytes([7]) * 32)
client = celaut.Client(client_seed="00000000-0000-4000-8000-000000000001")
signed = signed_mod.wrap_with(client, key)
made = descriptor_blocks.to_wire(signed)
assert made is not None, "the Signed has no blocks"
with open(os.path.join(out, "signed_client_blocks.bin"), "wb") as f:
    for buffer in serialize_to_buffer(message_iterator=[made], indices={1: celaut.Signed}):
        data = buffer.SerializeToString()
        f.write(struct.pack(">I", len(data)) + data)
print("ok", len(signed.body))
