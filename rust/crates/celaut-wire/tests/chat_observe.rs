//! The chat and the observation of a node: two optional gRPC services of the node
//! (`celaut.chat.Chat` and `celaut.observe.Observe`), with no bee-rpc, against an in-process
//! server. They are not the chat interface of the services (`docs/celaut/chat.proto`).

use std::convert::Infallible;
use std::task::{Context, Poll};

use celaut_proto::celaut::chat::{ChatAck, ChatEntry, ChatMessage, ChatThread, ChatThreadRequest};
use celaut_proto::celaut::observe::observe_event::Payload;
use celaut_proto::celaut::observe::{ObserveEvent, ObserveRequest};
use celaut_wire::chat;
use celaut_wire::hash::{self, Algorithm};
use celaut_wire::observe;
use tokio_stream::wrappers::{ReceiverStream, TcpListenerStream};
use tonic::codegen::{http, Body, BoxFuture, Service, StdError};
use tonic::Status;

const SEED: [u8; 32] = [21; 32];

fn peer_id() -> String {
    chat::sign_entry(&ChatEntry::default(), &SEED).unwrap().1
}

fn entry(sequence: u64, from_operator: bool, body: &str) -> ChatEntry {
    ChatEntry {
        sequence,
        conversation_id: 1,
        ts: 1000 + sequence,
        from_operator,
        body: body.into(),
        service: vec![],
        prev_hash: Some(hash::blake2b_256(b"start")),
        client_ref: chat::client_ref("client-1", &Algorithm::Blake2b256.type_bytes()),
    }
}

/// A node with the two services. `serves` tells which of them it serves.
#[derive(Clone)]
struct Node {
    chat: bool,
    observe: bool,
}

struct SendMethod;
impl tonic::server::UnaryService<ChatMessage> for SendMethod {
    type Response = ChatAck;
    type Future = BoxFuture<tonic::Response<ChatAck>, Status>;
    fn call(&mut self, request: tonic::Request<ChatMessage>) -> Self::Future {
        Box::pin(async move {
            let m = request.into_inner();
            if m.client_id != "client-1" {
                return Err(Status::permission_denied("unknown client"));
            }
            // A conversation 0 opens the conversation 1.
            let (signed, _) = chat::sign_entry(&entry(1, false, &m.body), &SEED).unwrap();
            Ok(tonic::Response::new(ChatAck {
                stored: true,
                reason: String::new(),
                entry: Some(signed),
            }))
        })
    }
}

struct ThreadMethod;
impl tonic::server::UnaryService<ChatThreadRequest> for ThreadMethod {
    type Response = ChatThread;
    type Future = BoxFuture<tonic::Response<ChatThread>, Status>;
    fn call(&mut self, request: tonic::Request<ChatThreadRequest>) -> Self::Future {
        Box::pin(async move {
            let r = request.into_inner();
            let client = r.client.unwrap_or_default().client_id;
            if client != "client-1" {
                return Err(Status::permission_denied("unknown client"));
            }
            let all = [(1, false, "hola"), (2, true, "buenas")];
            let entries = all
                .iter()
                .filter(|(n, _, _)| *n > r.after_sequence)
                .map(|(n, op, body)| chat::sign_entry(&entry(*n, *op, body), &SEED).unwrap().0)
                .collect();
            Ok(tonic::Response::new(ChatThread { entries, latest: 2 }))
        })
    }
}

struct WatchMethod;
impl tonic::server::ServerStreamingService<ObserveRequest> for WatchMethod {
    type Response = ObserveEvent;
    type ResponseStream = ReceiverStream<Result<ObserveEvent, Status>>;
    type Future = BoxFuture<tonic::Response<Self::ResponseStream>, Status>;
    fn call(&mut self, request: tonic::Request<ObserveRequest>) -> Self::Future {
        Box::pin(async move {
            let r = request.into_inner();
            let (tx, rx) = tokio::sync::mpsc::channel(8);
            let notice = ObserveEvent {
                kind: "notice".into(),
                payload: Some(Payload::Notice(
                    celaut_proto::celaut::observe::observe_event::Notice {
                        message: format!("packets={} receipts={} token={}", r.include_packets, r.include_receipts, r.instance_id),
                        degraded: false,
                    },
                )),
                ..Default::default()
            };
            tx.send(Ok(notice)).await.unwrap();
            Ok(tonic::Response::new(ReceiverStream::new(rx)))
        })
    }
}

impl<B> Service<http::Request<B>> for Node
where
    B: Body + Send + 'static,
    B::Error: Into<StdError> + Send + 'static,
{
    type Response = http::Response<tonic::body::Body>;
    type Error = Infallible;
    type Future = BoxFuture<Self::Response, Self::Error>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: http::Request<B>) -> Self::Future {
        let node = self.clone();
        Box::pin(async move {
            let path = request.uri().path().to_string();
            Ok(match path.as_str() {
                "/celaut.chat.Chat/Send" if node.chat => {
                    let codec = tonic_prost::ProstCodec::<ChatAck, ChatMessage>::default();
                    tonic::server::Grpc::new(codec).unary(SendMethod, request).await
                }
                "/celaut.chat.Chat/GetThread" if node.chat => {
                    let codec = tonic_prost::ProstCodec::<ChatThread, ChatThreadRequest>::default();
                    tonic::server::Grpc::new(codec).unary(ThreadMethod, request).await
                }
                "/celaut.observe.Observe/Watch" if node.observe => {
                    let codec = tonic_prost::ProstCodec::<ObserveEvent, ObserveRequest>::default();
                    tonic::server::Grpc::new(codec)
                        .server_streaming(WatchMethod, request)
                        .await
                }
                // A service that the node does not serve: UNIMPLEMENTED.
                _ => Status::unimplemented("no such service").into_http(),
            })
        })
    }
}

impl tonic::server::NamedService for Node {
    const NAME: &'static str = "celaut.chat.Chat";
}

/// The same node, registered under the name of the observe service: tonic routes by name.
#[derive(Clone)]
struct ObserveNode(Node);

impl tonic::server::NamedService for ObserveNode {
    const NAME: &'static str = "celaut.observe.Observe";
}

impl<B> Service<http::Request<B>> for ObserveNode
where
    B: Body + Send + 'static,
    B::Error: Into<StdError> + Send + 'static,
{
    type Response = http::Response<tonic::body::Body>;
    type Error = Infallible;
    type Future = BoxFuture<Self::Response, Self::Error>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Service::<http::Request<B>>::poll_ready(&mut self.0, cx)
    }

    fn call(&mut self, request: http::Request<B>) -> Self::Future {
        Service::<http::Request<B>>::call(&mut self.0, request)
    }
}

async fn serve(node: Node) -> tonic::transport::Channel {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(ObserveNode(node.clone()))
            .add_service(node)
            .serve_with_incoming(TcpListenerStream::new(listener)),
    );
    tonic::transport::Endpoint::from_shared(format!("http://{addr}"))
        .unwrap()
        .connect()
        .await
        .unwrap()
}

const FULL: Node = Node {
    chat: true,
    observe: true,
};

#[tokio::test]
async fn a_message_is_stored_and_the_node_gives_a_receipt() {
    let channel = serve(FULL).await;
    let ack = chat::send(channel, "client-1", 0, "hola").await.unwrap();
    assert!(ack.stored);
    let receipt = chat::ack_entry(&ack, &peer_id()).unwrap().unwrap();
    assert_eq!((receipt.entry.sequence, receipt.entry.body.as_str()), (1, "hola"));
    assert!(!receipt.entry.from_operator);
}

#[tokio::test]
async fn the_thread_gives_the_signed_entries_after_a_sequence() {
    let channel = serve(FULL).await;
    let thread = chat::get_thread(channel.clone(), "client-1", 0).await.unwrap();
    assert_eq!(thread.latest, 2);
    let read = chat::thread_entries(&thread, &peer_id());
    assert_eq!(read.len(), 2);
    assert!(read.iter().all(Result::is_ok));
    assert!(read[1].as_ref().unwrap().entry.from_operator);
    let after = chat::get_thread(channel, "client-1", 1).await.unwrap();
    assert_eq!(after.entries.len(), 1);
}

#[tokio::test]
async fn a_refusal_of_the_node_is_a_call_error_with_its_code() {
    let channel = serve(FULL).await;
    let error = chat::send(channel, "stranger", 0, "x").await.unwrap_err();
    assert!(error.to_string().contains("PermissionDenied"), "{error}");
}

#[tokio::test]
async fn a_node_that_does_not_serve_the_chat_says_so() {
    let channel = serve(Node {
        chat: false,
        observe: true,
    })
    .await;
    let error = chat::send(channel.clone(), "client-1", 0, "x").await.unwrap_err();
    assert!(error.to_string().contains(chat::NOT_SERVED), "{error}");
    let error = chat::get_thread(channel, "client-1", 0).await.unwrap_err();
    assert!(error.to_string().contains(chat::NOT_SERVED), "{error}");
}

#[tokio::test]
async fn watch_sends_the_token_and_the_flags_and_gives_the_events() {
    let channel = serve(FULL).await;
    let mut events = observe::watch(channel, "tok", true, true).await.unwrap();
    let first = events.message().await.unwrap().unwrap();
    assert_eq!(first.kind, "notice");
    match first.payload {
        Some(Payload::Notice(n)) => assert_eq!(n.message, "packets=true receipts=true token=tok"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_node_that_does_not_serve_observe_says_so() {
    let channel = serve(Node {
        chat: true,
        observe: false,
    })
    .await;
    let error = observe::watch(channel, "tok", false, false).await.unwrap_err();
    assert!(error.to_string().contains("does not serve observe"), "{error}");
}
