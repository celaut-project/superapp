"""Run from nodo 5c66f185 with PYTHONDONTWRITEBYTECODE=1, MAIN_DIR=/tmp/sa-phase3-node,
and a throwaway /tmp venv (protobuf<7). No live node is used.
Input fixtures come from service-library gen_node_vectors.py:receipts/bibliography_forms.
Use nodo signed.wrap_with, signed.open_signed and execution_receipt.receipt_digest.
"""
import json
import sys
from pathlib import Path
sys.path.insert(0, str(Path.cwd()))
from tests.config_bootstrap import load_example_config
load_example_config()
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from protos import celaut_pb2 as pb, observe_pb2
from src.identity import signed, execution_receipt
OUT = Path(sys.argv[1])  # dir holding service-library tests/data node_bibliography.json + node_receipts.json
KEY = Ed25519PrivateKey.from_private_bytes(bytes(range(32)))
corpus = json.loads((OUT / "node_bibliography.json").read_text())
whole = pb.Signed.Body.FromString(pb.Signed.FromString(
    bytes.fromhex(corpus["complete"]["receipt"]["bytes"])).body).bibliography
out = {}
for name, case in json.loads((OUT / "node_receipts.json").read_text()).items():
    original = pb.Signed.FromString(bytes.fromhex(case["bytes"]))
    cls = pb.StartReceipt if name == "start" else (
        observe_pb2.ObserveCheckpoint if name.startswith("observe") else pb.TunnelCheckpoint)
    content = signed.content(original, cls)
    complete = signed.wrap_with(content, KEY)
    body = pb.Signed.Body.FromString(complete.body)
    # A writer may select a larger corpus; unused entries never make a reader refuse
    # (REASON 2.9). Keep the full actual nodo corpus in its original order.
    body.bibliography.extend(whole)
    complete = pb.Signed(body=body.SerializeToString(), signature=KEY.sign(body.SerializeToString()))
    out[name] = {}
    for form in ("complete", "omitted", "stripped"):
        b = pb.Signed.Body.FromString(complete.body)
        if form != "complete": b.ClearField("bibliography")
        raw = b.SerializeToString()
        message = pb.Signed(body=raw, signature=complete.signature if form == "stripped" else KEY.sign(raw))
        out[name][form] = {
            "bytes": message.SerializeToString().hex(),
            "digest": execution_receipt.receipt_digest(message),
            "opens": signed.open_signed(message, cls) is not None,
            "entries": len(b.bibliography),
        }
(OUT / "node_receipt_bibliographies.json").write_text(json.dumps(out, indent=1, sort_keys=True) + "\n")
