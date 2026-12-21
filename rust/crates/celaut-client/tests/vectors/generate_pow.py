"""Known-answer vectors of the proof of work, made with the nodo code.

Run from a nodo checkout (nodo ad575e89):

    cd <nodo> && PYTHONPATH=. venv/bin/python <this file> > pow_vectors.json

Each vector has a challenge `client_seed:nonce:difficulty:expires_at:mac` (`make_challenge`), the
solution of `solve_pow`, and the digest of `pow_digest`. The secret, the seed, the nonces and the
expiry are fixed, so the output is the same on each run. The vectors are used by
`celaut-client/tests/pow.rs` and `fetch.rs`.
"""
import json

from src.gateway import client_pow

SECRET = bytes(range(32))
SEED = "0123456789abcdef0123456789abcdef"
EXPIRES_AT = 1_900_000_000


def main():
    out = []
    for difficulty, nonce in ((1, "00" * 16), (2, "11" * 16), (3, "22" * 16), (4, "33" * 16)):
        challenge = client_pow.make_challenge(SEED, difficulty, SECRET, EXPIRES_AT, nonce=nonce)
        # The node reads the challenge with its own rule: check it.
        assert client_pow.parse_and_verify_challenge(challenge, SECRET, now=EXPIRES_AT) == (
            SEED, nonce, difficulty)
        solution = client_pow.solve_pow(challenge, difficulty)
        out.append({
            "client_seed": SEED,
            "challenge": challenge,
            "difficulty": difficulty,
            "expires_at": EXPIRES_AT,
            "solution": solution,
            "digest": client_pow.pow_digest(challenge, solution),
        })
    print(json.dumps(out, indent=2))


main()
