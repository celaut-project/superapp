//! The whole M1 flow on fixed bee-rpc streams: GenerateClient (with proof of work),
//! GetPeerInfo, and the checks of the Peer.

mod common;

use celaut_client::peer::content_digest;
use celaut_client::{
    fetch_node_info, obtain_client_id_with, ClientError, MemoryPeerStore, PeerError, PeerStore, Seen,
};
use celaut_proto::celaut::signed::Body;
use celaut_proto::celaut::{Client, Descriptor, Peer, PoWRequired, Signed, Uri};
use celaut_wire::WireError;
use common::{chunked_stream_of, stream_of, FixedStreams};
use prost::Message;

fn client_reply(id: &str) -> Vec<bee_rpc::buffer::Buffer> {
    stream_of(
        1,
        &Client {
            client_id: id.into(),
            ..Default::default()
        },
    )
}

/// A client id of a node: 32 characters of a UUID4 and a 32-character tag.
const NODE_CLIENT_ID: &str = "c0ffee00c0ffee004c0ffee0c0ffee00aabbccddaabbccddaabbccddaabbccdd";

fn pow_reply(challenge: &str, difficulty: u32) -> Vec<bee_rpc::buffer::Buffer> {
    pow_reply_at(challenge, difficulty, 0, 0)
}

fn pow_reply_at(
    challenge: &str,
    difficulty: u32,
    expires_at: u64,
    issued_at: u64,
) -> Vec<bee_rpc::buffer::Buffer> {
    pow_required(PoWRequired {
        challenge: challenge.into(),
        difficulty,
        expires_at,
        issued_at,
        ..pow_message()
    })
}

fn pow_required(required: PoWRequired) -> Vec<bee_rpc::buffer::Buffer> {
    stream_of(2, &required)
}

fn pow_message() -> PoWRequired {
    PoWRequired {
        descriptor: Some(Descriptor {
            parts: celaut_balancer::flat::from_authoring(
                b"Blake2b(challenge || solution).hexdigest().endswith(\"0\" * difficulty)",
            ),
        }),
        ..Default::default()
    }
}

/// A Peer of the node of the vectors at `ts` (the form of nodo c2a61f6f).
fn node_peer(ts: u64) -> Peer {
    Peer {
        ts,
        uri: vec![Uri {
            ip: "203.0.113.7".into(),
            port: 8090,
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// `node_peer(ts)` signed by the node of the vectors.
fn signed(ts: u64) -> Signed {
    common::signed_peer(&node_peer(ts), &common::vectors())
}

/// The Client of a request: its first part. `GenerateClient` with no binding has a second part, the
/// empty `Signed`.
fn decode_client(parts: &[bee_rpc::frame::Part]) -> Client {
    assert!(parts[1..].iter().all(|p| p.index == 2 && p.data.is_empty()));
    assert_eq!(parts[0].index, 1);
    Client::decode(parts[0].data.as_slice()).unwrap()
}

#[tokio::test]
async fn free_node_gives_a_verified_peer() {
    let vectors = common::vectors();
    let peer = signed(1_800_000_000);
    let transport = FixedStreams::new(vec![
        client_reply(NODE_CLIENT_ID),
        // The Signed Peer comes in chunks.
        chunked_stream_of(1, &peer, 70),
    ]);
    let store = MemoryPeerStore::new();
    let info = fetch_node_info(&transport, &vectors.public_key, &store)
        .await
        .unwrap();
    assert_eq!(info.peer_id, vectors.public_key);
    assert_eq!(info.peer, node_peer(1_800_000_000));

    assert_eq!(transport.calls(), 2);
    let (method, parts) = transport.request(0);
    assert_eq!(method, "GenerateClient");
    let proposed = decode_client(&parts);
    // The caller sends a seed, a UUID4. It never sends a client id.
    assert!(proposed.client_id.is_empty());
    let seed = proposed.client_seed.as_deref().unwrap();
    assert_eq!(seed.len(), 32);
    assert!(seed.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
    assert_eq!(&seed[12..13], "4"); // UUID4
    assert!(proposed.challenge.is_none() && proposed.pow_solution.is_none());
    // GetPeerInfo uses the id that the node gave.
    let (method, parts) = transport.request(1);
    assert_eq!(method, "GetPeerInfo");
    // The id of the node has 64 characters, and the app uses it as it is.
    assert_eq!(decode_client(&parts).client_id, NODE_CLIENT_ID);

    let seen = store.get(&vectors.public_key).unwrap().unwrap();
    assert_eq!(
        seen,
        Seen {
            ts: 1_800_000_000,
            digest: content_digest(&peer)
        }
    );
}

#[tokio::test]
async fn proof_of_work_is_solved_and_sent_back() {
    let vectors = common::vectors();
    let work = &common::pow_vectors()[2]; // difficulty 3
    let transport = FixedStreams::new(vec![
        pow_reply(&work.challenge, work.difficulty),
        client_reply(NODE_CLIENT_ID),
        stream_of(1, &signed(7)),
    ]);
    let store = MemoryPeerStore::new();
    let info = fetch_node_info(&transport, &vectors.public_key, &store)
        .await
        .unwrap();
    assert_eq!(info.peer, node_peer(7));

    assert_eq!(transport.calls(), 3);
    let first = decode_client(&transport.request(0).1);
    let retry = decode_client(&transport.request(1).1);
    assert_eq!(transport.request(1).0, "GenerateClient");
    assert_eq!(retry.client_seed, first.client_seed);
    assert!(retry.client_id.is_empty());
    assert_eq!(retry.challenge.as_deref(), Some(work.challenge.as_str()));
    assert_eq!(retry.pow_solution.as_deref(), Some(work.solution.as_str()));
    assert_eq!(transport.request(2).0, "GetPeerInfo");
}

#[tokio::test]
async fn proof_of_work_uses_the_difficulty_of_the_challenge() {
    // The copy in PoWRequired says 1. The challenge says 2. The node checks the challenge.
    let vectors = common::vectors();
    let work = &common::pow_vectors()[1]; // difficulty 2
    let transport = FixedStreams::new(vec![
        pow_reply(&work.challenge, 1),
        client_reply(NODE_CLIENT_ID),
        stream_of(1, &signed(7)),
    ]);
    fetch_node_info(&transport, &vectors.public_key, &MemoryPeerStore::new())
        .await
        .unwrap();
    let retry = decode_client(&transport.request(1).1);
    assert_eq!(retry.pow_solution.as_deref(), Some(work.solution.as_str()));
}

#[tokio::test]
async fn an_expired_challenge_asks_a_new_one_with_the_same_seed() {
    let vectors = common::vectors();
    let old = &common::pow_vectors()[0];
    let work = &common::pow_vectors()[1];
    let transport = FixedStreams::new(vec![
        // `expires_at` 1 with no `issued_at`: it is over by the local clock.
        pow_reply_at(&old.challenge, 1, 1, 0),
        pow_reply(&work.challenge, 2),
        client_reply(NODE_CLIENT_ID),
        stream_of(1, &signed(7)),
    ]);
    fetch_node_info(&transport, &vectors.public_key, &MemoryPeerStore::new())
        .await
        .unwrap();
    assert_eq!(transport.calls(), 4);
    let first = decode_client(&transport.request(0).1);
    let second = decode_client(&transport.request(1).1);
    let third = decode_client(&transport.request(2).1);
    // The second request is a new ask: the same seed, no challenge.
    assert_eq!(second.client_seed, first.client_seed);
    assert!(second.challenge.is_none() && second.pow_solution.is_none());
    assert_eq!(third.client_seed, first.client_seed);
    assert_eq!(third.challenge.as_deref(), Some(work.challenge.as_str()));
    assert_eq!(third.pow_solution.as_deref(), Some(work.solution.as_str()));
}

#[tokio::test]
async fn challenges_that_are_always_late_end_in_an_error() {
    let work = &common::pow_vectors()[0];
    let transport = FixedStreams::new(vec![
        pow_reply_at(&work.challenge, 1, 1, 0),
        pow_reply_at(&work.challenge, 1, 1, 0),
        pow_reply_at(&work.challenge, 1, 1, 0),
    ]);
    let err = fetch_node_info(&transport, "x", &MemoryPeerStore::new())
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::PowExpired), "{err:?}");
    assert_eq!(transport.calls(), 3);
}

#[tokio::test]
async fn the_length_of_the_challenge_counts_from_the_local_time_when_issued_at_is_set() {
    // The clock of the node is far in the past: `expires_at` is over by the local clock. The
    // challenge lives for 600 seconds, and that is what counts.
    let work = &common::pow_vectors()[1];
    let transport = FixedStreams::new(vec![
        pow_reply_at(&work.challenge, 2, 1_000_600, 1_000_000),
        client_reply(NODE_CLIENT_ID),
    ]);
    let id = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap();
    assert_eq!(id, NODE_CLIENT_ID);
    assert_eq!(transport.calls(), 2);
    let retry = decode_client(&transport.request(1).1);
    assert_eq!(retry.client_seed.as_deref(), Some(work.client_seed.as_str()));
    assert_eq!(retry.pow_solution.as_deref(), Some(work.solution.as_str()));
}

#[tokio::test]
async fn a_challenge_of_zero_length_is_late() {
    let work = &common::pow_vectors()[1];
    let issued = 1_000_000;
    let transport = FixedStreams::new(vec![
        pow_reply_at(&work.challenge, 2, issued, issued),
        pow_reply_at(&work.challenge, 2, issued, issued),
        pow_reply_at(&work.challenge, 2, issued, issued),
    ]);
    let err = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap_err();
    assert!(matches!(err, ClientError::PowExpired), "{err:?}");
}

#[tokio::test]
async fn the_seed_and_the_binding_go_to_the_node_and_the_node_chooses_the_id() {
    let seed = "0123456789abcdef4123456789abcdef";
    let identity = [7u8; 32];
    let binding = celaut_wire::gateway::sign_client_binding(seed, &identity).unwrap();
    let transport = FixedStreams::new(vec![client_reply(NODE_CLIENT_ID)]);
    let id = obtain_client_id_with(&transport, seed, Some(&binding)).await.unwrap();
    assert_eq!(id, NODE_CLIENT_ID);
    let (method, parts) = transport.request(0);
    assert_eq!(method, "GenerateClient");
    // The Client (index 1) goes first and the binding (a Signed, index 2) after it.
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].index, 1);
    assert_eq!(parts[1].index, 2);
    assert_eq!(Signed::decode(parts[1].data.as_slice()).unwrap(), binding);
    let client = Client::decode(parts[0].data.as_slice()).unwrap();
    assert_eq!(client.client_seed.as_deref(), Some(seed));
    assert!(client.client_id.is_empty());
    // The binding is a Signed Client with only the seed, and the key of the identity signed it.
    let read = celaut_wire::signed::verify::<Client>(&binding, "celaut.Client", None).unwrap();
    assert_eq!(read.message, Client { client_seed: Some(seed.into()), ..Default::default() });
}

#[tokio::test]
async fn a_bibliography_that_is_not_valid_is_refused() {
    let work = &common::pow_vectors()[0];
    // A reference that is out of range.
    let transport = FixedStreams::new(vec![pow_required(PoWRequired {
        challenge: work.challenge.clone(),
        difficulty: 1,
        descriptor: Some(Descriptor {
            parts: vec![celaut_wire::formal::reference(3)],
            ..Default::default()
        }),
        bibliography: vec![],
        ..Default::default()
    })]);
    let err = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap_err();
    assert!(matches!(err, ClientError::Protocol(_)), "{err:?}");
    // A cycle in the bibliography.
    let looped = |to: u32| Descriptor {
        parts: vec![celaut_wire::formal::reference(to)],
        ..Default::default()
    };
    let transport = FixedStreams::new(vec![pow_required(PoWRequired {
        challenge: work.challenge.clone(),
        difficulty: 1,
        bibliography: vec![looped(1), looped(0)],
        ..Default::default()
    })]);
    let err = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap_err();
    assert!(matches!(err, ClientError::Protocol(_)), "{err:?}");
    // No request went on after the refusal.
    assert_eq!(transport.calls(), 1);
}

#[tokio::test]
async fn a_valid_bibliography_is_accepted() {
    let work = &common::pow_vectors()[0];
    let text = |t: &[u8]| Descriptor {
        parts: vec![celaut_wire::formal::text(t)],
        ..Default::default()
    };
    let transport = FixedStreams::new(vec![
        pow_required(PoWRequired {
            challenge: work.challenge.clone(),
            difficulty: 1,
            descriptor: Some(Descriptor {
                parts: vec![celaut_wire::formal::text(b"rule "), celaut_wire::formal::reference(1)],
                ..Default::default()
            }),
            bibliography: vec![text(b"leaf"), text(b"two ")],
            ..Default::default()
        }),
        client_reply(NODE_CLIENT_ID),
    ]);
    let id = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap();
    assert_eq!(id, NODE_CLIENT_ID);
}

#[tokio::test]
async fn too_much_work_is_refused() {
    let transport = FixedStreams::new(vec![pow_reply("seed:nonce:40:0:mac", 40)]);
    let err = fetch_node_info(&transport, "x", &MemoryPeerStore::new())
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::PowTooHard(40)), "{err:?}");
    assert_eq!(transport.calls(), 1);
}

#[tokio::test]
async fn a_second_proof_of_work_request_is_refused() {
    let work = &common::pow_vectors()[0];
    let transport = FixedStreams::new(vec![
        pow_reply(&work.challenge, 1),
        pow_reply(&work.challenge, 1),
    ]);
    let err = fetch_node_info(&transport, "x", &MemoryPeerStore::new())
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::PowRejected), "{err:?}");
    assert_eq!(transport.calls(), 2);
}

/// The answer of nodo to a solution that comes after `expires_at`.
fn expired_refusal() -> Result<Vec<bee_rpc::buffer::Buffer>, WireError> {
    Err(WireError::Call(
        "status: Unknown, message: \"Exception calling application: The challenge expired. Ask \
         for a new one.\""
            .into(),
    ))
}

#[tokio::test]
async fn a_challenge_that_expires_in_transit_asks_a_new_one() {
    let work = &common::pow_vectors()[1];
    // The node refuses the call.
    let transport = FixedStreams::with_results(vec![
        Ok(pow_reply_at(&work.challenge, 2, 1_000_600, 1_000_000)),
        expired_refusal(),
        Ok(pow_reply_at(&work.challenge, 2, 1_001_200, 1_000_601)),
        Ok(client_reply(NODE_CLIENT_ID)),
    ]);
    let id = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap();
    assert_eq!(id, NODE_CLIENT_ID);
    assert_eq!(transport.calls(), 4);
    let again = decode_client(&transport.request(2).1);
    assert_eq!(again.client_seed.as_deref(), Some(work.client_seed.as_str()));
    assert!(again.challenge.is_none() && again.pow_solution.is_none());

    // The node answers with a challenge that it issued after the old one expired.
    let transport = FixedStreams::new(vec![
        pow_reply_at(&work.challenge, 2, 1_000_600, 1_000_000),
        pow_reply_at(&work.challenge, 2, 1_001_200, 1_000_600),
        pow_reply_at(&work.challenge, 2, 1_001_200, 1_000_601),
        client_reply(NODE_CLIENT_ID),
    ]);
    let id = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap();
    assert_eq!(id, NODE_CLIENT_ID);
    assert_eq!(transport.calls(), 4);
}

#[tokio::test]
async fn challenges_that_always_expire_in_transit_end_in_an_error() {
    let work = &common::pow_vectors()[1];
    let challenge = || Ok(pow_reply_at(&work.challenge, 2, 1_000_600, 1_000_000));
    let transport = FixedStreams::with_results(vec![
        challenge(),
        expired_refusal(),
        challenge(),
        expired_refusal(),
        challenge(),
        expired_refusal(),
    ]);
    let err = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap_err();
    assert!(matches!(err, ClientError::PowExpired), "{err:?}");
    assert_eq!(transport.calls(), 6);
}

#[tokio::test]
async fn a_wrong_solution_for_a_valid_challenge_is_not_sent_again() {
    let work = &common::pow_vectors()[1];
    // The new challenge is from before the old one expired.
    let transport = FixedStreams::new(vec![
        pow_reply_at(&work.challenge, 2, 1_000_600, 1_000_000),
        pow_reply_at(&work.challenge, 2, 1_001_199, 1_000_599),
    ]);
    let err = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap_err();
    assert!(matches!(err, ClientError::PowRejected), "{err:?}");
    assert_eq!(transport.calls(), 2);
    // The refusal of nodo for a wrong solution is an error of the call.
    let transport = FixedStreams::with_results(vec![
        Ok(pow_reply_at(&work.challenge, 2, 1_000_600, 1_000_000)),
        Err(WireError::Call("Invalid proof of work solution.".into())),
    ]);
    let err = obtain_client_id_with(&transport, &work.client_seed, None).await.unwrap_err();
    assert!(matches!(err, ClientError::Wire(WireError::Call(_))), "{err:?}");
    assert_eq!(transport.calls(), 2);
}

#[tokio::test]
async fn bad_answers_are_errors() {
    let vectors = common::vectors();
    let store = MemoryPeerStore::new();
    // No message at all.
    let transport = FixedStreams::new(vec![vec![]]);
    let err = fetch_node_info(&transport, &vectors.public_key, &store)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ClientError::Wire(WireError::Protocol(_))),
        "{err:?}"
    );
    // An empty client id.
    let transport = FixedStreams::new(vec![client_reply("")]);
    let err = fetch_node_info(&transport, &vectors.public_key, &store)
        .await
        .unwrap_err();
    assert!(matches!(err, ClientError::Protocol(_)), "{err:?}");
    // Bytes that are no Client.
    let junk = bee_rpc::buffer::Buffer {
        chunk: Some(vec![0xff, 0xff, 0xff]),
        head: Some(bee_rpc::buffer::buffer::Head {
            index: 1,
            partitions: vec![],
        }),
        separator: Some(true),
        ..Default::default()
    };
    let transport = FixedStreams::new(vec![vec![junk]]);
    let err = fetch_node_info(&transport, &vectors.public_key, &store)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ClientError::Wire(WireError::Protocol(_))),
        "{err:?}"
    );
    // A head index that the method does not have.
    let wrong = stream_of(7, &Client::default());
    let transport = FixedStreams::new(vec![wrong]);
    let err = fetch_node_info(&transport, &vectors.public_key, &store)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ClientError::Wire(WireError::Call(_))),
        "{err:?}"
    );
    // A call that fails.
    let transport = FixedStreams::new(vec![]);
    let err = fetch_node_info(&transport, &vectors.public_key, &store)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ClientError::Wire(WireError::Call(_))),
        "{err:?}"
    );
    assert!(store.get(&vectors.public_key).unwrap().is_none());
}

async fn fetch_peer(
    peer: &Signed,
    certificate: &str,
    store: &MemoryPeerStore,
) -> Result<(), ClientError> {
    let transport = FixedStreams::new(vec![
        client_reply("22222222222222222222222222222222"),
        stream_of(1, peer),
    ]);
    fetch_node_info(&transport, certificate, store)
        .await
        .map(|_| ())
}

#[tokio::test]
async fn peer_of_another_node_is_refused_and_not_stored() {
    let vectors = common::vectors();
    let store = MemoryPeerStore::new();
    let err = fetch_peer(&signed(7), &vectors.other_public_key, &store)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ClientError::Peer(PeerError::KeyMismatch { .. })),
        "{err:?}"
    );
    assert!(store.get(&vectors.other_public_key).unwrap().is_none());
    assert!(store.get(&vectors.public_key).unwrap().is_none());
}

#[tokio::test]
async fn bad_signature_is_refused_and_not_stored() {
    let vectors = common::vectors();
    let store = MemoryPeerStore::new();
    // The signature covers the body: a body with another ts does not verify.
    let mut peer = signed(7);
    let mut body = Body::decode(peer.body.as_slice()).unwrap();
    body.content = node_peer(8).encode_to_vec();
    peer.body = body.encode_to_vec();
    let err = fetch_peer(&peer, &vectors.public_key, &store)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ClientError::Peer(PeerError::BadSignature)),
        "{err:?}"
    );
    assert!(store.get(&vectors.public_key).unwrap().is_none());
}

#[tokio::test]
async fn ts_must_not_go_back() {
    let vectors = common::vectors();
    let store = MemoryPeerStore::new();
    let peer = signed(1000);
    fetch_peer(&peer, &vectors.public_key, &store)
        .await
        .unwrap();
    // The same message again (the node serves it for up to 60 s).
    fetch_peer(&peer, &vectors.public_key, &store)
        .await
        .unwrap();
    // A newer one.
    let newer = signed(1001);
    fetch_peer(&newer, &vectors.public_key, &store)
        .await
        .unwrap();
    // The old one is now stale.
    let err = fetch_peer(&peer, &vectors.public_key, &store)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            ClientError::Peer(PeerError::StaleTs {
                ts: 1000,
                last: 1001
            })
        ),
        "{err:?}"
    );
    // Same ts, other content: stale too.
    let changed = common::signed_peer(
        &Peer {
            rates: vec![Default::default()],
            ..node_peer(1001)
        },
        &vectors,
    );
    let err = fetch_peer(&changed, &vectors.public_key, &store)
        .await
        .unwrap_err();
    assert!(
        matches!(err, ClientError::Peer(PeerError::StaleTs { .. })),
        "{err:?}"
    );
    assert_eq!(store.get(&vectors.public_key).unwrap().unwrap().ts, 1001);
}
