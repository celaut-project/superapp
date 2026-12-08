//! The chat of a node: an optional protocol (`extensions/chat.proto` of nodo, package
//! `celaut.chat`). A text chat between a client and the operator of the node.
//!
//! **This is not the chat interface of the services** (`docs/celaut/chat.proto`, the
//! `ChatService` that a service in a tunnel speaks, generated for Dart). The two have nothing in
//! common but the word. This one is a normal gRPC service of the node, `celaut.chat.Chat`, with no
//! bee-rpc: a node that serves it announces it as one more branch of the gRPC layer of its
//! address (the layer `celaut-chat`), and a node that does not serve it answers `UNIMPLEMENTED`.
//! Before the redesign of the contract these were two RPCs of the Gateway (`Chat` and
//! `GetChatThread`); they are not any more.
//!
//! A conversation lives on the node and has the name `client_id#conversation_id`. The node signs
//! each entry that it stores (`Signed` `ChatEntry`), so the entry is a receipt that the node got
//! the message. The signature binds the node and nobody else: it does not prove that the client
//! wrote the text.
//!
//! The hash chain of the entries (`ChatEntry.prev_hash`) is calculated as the `celaut-chat` layer
//! says, and that layer is not written yet in nodo: this module checks the signature, the context
//! and the shape of an entry, and not the chain.

use std::str::FromStr;

use celaut_proto::celaut::chat::{ChatAck, ChatEntry, ChatMessage, ChatThread, ChatThreadRequest};
use celaut_proto::celaut::{Client, Hash, Signed};
use tonic::codegen::http::uri::PathAndQuery;
use tonic::transport::Channel;

use crate::hash::{self, compute};
use crate::signed::{self, SignedError};
use crate::WireError;

/// The full name of the type of an entry, as the context of its `Signed` gives it.
pub const ENTRY_TYPE: &str = "celaut.chat.ChatEntry";

/// The prefix of the `client_ref` of an entry.
pub const CLIENT_REF_PREFIX: &str = "celaut-chat-client:";

/// What a chat call answers when the node does not serve the chat.
pub const NOT_SERVED: &str = "the node does not serve the chat";

/// The `client_ref` of a client id: the hash, with the algorithm of `type_bytes`, of
/// `"celaut-chat-client:"` followed by the `client_id`. An entry never holds the `client_id`
/// itself.
pub fn client_ref(client_id: &str, type_bytes: &[u8]) -> Option<Hash> {
    compute(type_bytes, format!("{CLIENT_REF_PREFIX}{client_id}").as_bytes())
}

fn status(e: tonic::Status) -> WireError {
    if e.code() == tonic::Code::Unimplemented {
        return WireError::Call(format!("Unimplemented: {NOT_SERVED}"));
    }
    WireError::Call(format!("{:?}: {}", e.code(), e.message()))
}

async fn unary<Req, Res>(channel: Channel, path: &'static str, request: Req) -> Result<Res, WireError>
where
    Req: prost::Message + Send + Sync + 'static,
    Res: prost::Message + Default + Send + Sync + 'static,
{
    let path = PathAndQuery::from_str(path).map_err(|e| WireError::Call(e.to_string()))?;
    let mut client = tonic::client::Grpc::new(channel);
    client
        .ready()
        .await
        .map_err(|e| WireError::Connect(e.to_string()))?;
    let codec = tonic_prost::ProstCodec::<Req, Res>::default();
    let answer = client
        .unary(tonic::Request::new(request), path, codec)
        .await
        .map_err(status)?;
    Ok(answer.into_inner())
}

/// `Send`: send `body` to the operator of the node as the client `client_id`, in the conversation
/// `conversation_id` (0 opens a new one: the node gives it the next number and returns it in the
/// entry of the `ChatAck`). A node that did not store the message says why in `reason`; that is not
/// a wire error. The client does not need a binding to a peer.
pub async fn send(
    channel: Channel,
    client_id: &str,
    conversation_id: u64,
    body: &str,
) -> Result<ChatAck, WireError> {
    let message = ChatMessage {
        client_id: client_id.to_string(),
        conversation_id,
        topic: None,
        body: body.to_string(),
        service: vec![],
    };
    unary(channel, "/celaut.chat.Chat/Send", message).await
}

/// `GetThread`: the messages of all the conversations of the client with a sequence more than
/// `after_sequence` (0 for all, up to the limit of the node), as `Signed` entries of the node.
/// It is free.
pub async fn get_thread(
    channel: Channel,
    client_id: &str,
    after_sequence: u64,
) -> Result<ChatThread, WireError> {
    let request = ChatThreadRequest {
        after_sequence,
        client: Some(Client {
            client_id: client_id.to_string(),
            ..Default::default()
        }),
    };
    unary(channel, "/celaut.chat.Chat/GetThread", request).await
}

/// An entry that the node signed.
#[derive(Debug, Clone, PartialEq)]
pub struct SignedEntry {
    /// The entry.
    pub entry: ChatEntry,
    /// The `Signed` as the node sent it. The client keeps it: it is the receipt of the node.
    pub signed: Signed,
}

/// Read the entry in `signed`, and check that `peer_id` signed it. An entry that is not in a
/// `Signed` with a valid signature is not valid. The `sequence` and the `conversation_id` are
/// at least 1 in a stored entry, and the `client_ref` and the `prev_hash` are hashes.
pub fn read_entry(signed: Signed, peer_id: &str) -> Result<SignedEntry, SignedError> {
    let read = signed::verify::<ChatEntry>(&signed, ENTRY_TYPE, Some(peer_id))?;
    let e = &read.message;
    let shaped = e.sequence >= 1
        && e.conversation_id >= 1
        && e.client_ref.as_ref().is_some_and(hash::is_well_formed)
        && e.prev_hash.as_ref().is_some_and(hash::is_well_formed);
    if !shaped {
        return Err(SignedError::BadContent {
            type_name: ENTRY_TYPE.to_string(),
            reason: "an entry needs sequence, conversation_id, client_ref and prev_hash".to_string(),
        });
    }
    Ok(SignedEntry {
        entry: read.message,
        signed,
    })
}

/// nodo src/identity/chat_signature.py:open_entry: signature, exact schema, signer
/// and client_ref must all match. The credential itself never enters the signed entry.
pub fn open_entry(signed: Signed, client_ref: &str, peer_id: &str) -> Result<SignedEntry, SignedError> {
    let read = signed::verify::<ChatEntry>(&signed, ENTRY_TYPE, Some(peer_id))?;
    if read.message.client_ref.as_ref().map(hash::value_hex).unwrap_or_default() != client_ref {
        return Err(SignedError::BadContent {
            type_name: ENTRY_TYPE.into(), reason: "the entry is for another client".into(),
        });
    }
    Ok(SignedEntry { entry: read.message, signed })
}

/// The entries of a thread, each checked with [`read_entry`], in the order that the node gave.
pub fn thread_entries(thread: &ChatThread, peer_id: &str) -> Vec<Result<SignedEntry, SignedError>> {
    thread
        .entries
        .iter()
        .map(|signed| read_entry(signed.clone(), peer_id))
        .collect()
}

/// The entry that a `ChatAck` holds, when the node stored the message: the receipt of the node.
/// `None` if the node did not store it. An entry that does not verify is an error: a node that
/// says `stored` and gives no valid receipt did not give a receipt.
pub fn ack_entry(ack: &ChatAck, peer_id: &str) -> Result<Option<SignedEntry>, SignedError> {
    if !ack.stored {
        return Ok(None);
    }
    match &ack.entry {
        Some(signed) => read_entry(signed.clone(), peer_id).map(Some),
        None => Err(SignedError::NotSigned),
    }
}

/// Sign a `ChatEntry` with the Ed25519 key of `seed`. For tests and tools: the app never signs an
/// entry of a node.
pub fn sign_entry(entry: &ChatEntry, seed: &[u8; 32]) -> Result<(Signed, String), String> {
    signed::sign_with_seed(entry, ENTRY_TYPE, vec![], seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hash::Algorithm;

    const SEED: [u8; 32] = [6; 32];

    fn entry(sequence: u64) -> ChatEntry {
        let t = Algorithm::Blake2b256.type_bytes();
        ChatEntry {
            sequence,
            conversation_id: 1,
            ts: 100,
            from_operator: false,
            body: "hola".into(),
            service: vec![],
            prev_hash: Some(hash::blake2b_256(b"start")),
            client_ref: client_ref("c1", &t),
        }
    }

    #[test]
    fn an_entry_of_the_node_verifies() {
        let (signed, peer) = sign_entry(&entry(1), &SEED).unwrap();
        let read = read_entry(signed, &peer).unwrap();
        assert_eq!(read.entry.body, "hola");
        assert_eq!(
            read.entry.client_ref,
            client_ref("c1", &Algorithm::Blake2b256.type_bytes())
        );
    }

    #[test]
    fn an_entry_of_another_node_is_refused() {
        let (signed, _) = sign_entry(&entry(1), &SEED).unwrap();
        assert_eq!(
            read_entry(signed, &"3".repeat(64)).unwrap_err(),
            SignedError::WrongSigner
        );
    }

    #[test]
    fn an_entry_with_no_signature_is_not_valid() {
        let (mut signed, peer) = sign_entry(&entry(1), &SEED).unwrap();
        signed.signature.clear();
        assert_eq!(read_entry(signed, &peer).unwrap_err(), SignedError::NotSigned);
    }

    #[test]
    fn an_entry_without_sequence_is_refused() {
        let (signed, peer) = sign_entry(&entry(0), &SEED).unwrap();
        assert!(matches!(
            read_entry(signed, &peer),
            Err(SignedError::BadContent { .. })
        ));
    }

    #[test]
    fn a_stored_ack_must_hold_a_valid_receipt() {
        let (signed, peer) = sign_entry(&entry(1), &SEED).unwrap();
        let ack = ChatAck {
            stored: true,
            reason: String::new(),
            entry: Some(signed),
        };
        assert!(ack_entry(&ack, &peer).unwrap().is_some());
        let no_receipt = ChatAck {
            stored: true,
            ..Default::default()
        };
        assert!(ack_entry(&no_receipt, &peer).is_err());
        let refused = ChatAck {
            stored: false,
            reason: "full".into(),
            entry: None,
        };
        assert_eq!(ack_entry(&refused, &peer).unwrap(), None);
    }

    #[test]
    fn a_thread_gives_each_entry_its_result() {
        let (a, peer) = sign_entry(&entry(1), &SEED).unwrap();
        let (b, _) = sign_entry(&entry(2), &[8; 32]).unwrap();
        let thread = ChatThread {
            entries: vec![a, b],
            latest: 2,
        };
        let read = thread_entries(&thread, &peer);
        assert!(read[0].is_ok());
        assert_eq!(read[1].as_ref().unwrap_err(), &SignedError::WrongSigner);
    }
}
