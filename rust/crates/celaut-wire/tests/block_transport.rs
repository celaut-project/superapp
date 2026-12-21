//! The transport with blocks (`nodo:src/utils/descriptor_blocks.py`): the documents of a bibliography go as
//! bee-rpc blocks, and the app asks the node to skip the blocks that it holds ([`celaut_wire::blocks`]).
//!
//! - A real vector from nodo (`tests/data/gen_block_vector.py`) and a Signed Peer with blocks at depth 3 are
//!   read and verified. The message that the reader gets is the inline form.
//! - An in-process node answers `GetPeerInfo` and reads `Payable`, as nodo does. A call that holds the blocks
//!   moves fewer bytes than a call that holds none, and gives the same message.

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use bee_rpc::buffer::Buffer;
use bee_rpc::frame::{serialize_part, BlockStore, ParseOptions, Parser, Part};
use bee_rpc::hash::HashAlgorithm;
use bee_rpc::skip::{SkipFilter, StreamControl};
use celaut_proto::celaut::formal_part::Part as FormalKind;
use celaut_proto::celaut::{Amount, Client, Descriptor, FormalPart, Payment, Peer, Signed};
use celaut_wire::blocks::{message_buffers, payment_nodes, HeldBlocks, Node};
use celaut_wire::catalog::Catalog;
use celaut_wire::channel::call_on;
use celaut_wire::gateway::read_peer;
use celaut_wire::signed::{self, sign_with_seed};
use prost::Message;
use tokio::sync::mpsc;
use tokio_stream::wrappers::{ReceiverStream, TcpListenerStream};
use tokio_stream::Stream;
use tonic::codegen::{http, Body, BoxFuture, Service, StdError};
use tonic::{Status, Streaming};

const SEED: [u8; 32] = [7u8; 32];
const CALL_TIMEOUT: Duration = Duration::from_secs(60);

/// The Buffers of `tests/data/signed_client_blocks.bin`: each has a 4-byte length before it.
fn vector() -> Vec<Buffer> {
    let data = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/signed_client_blocks.bin")).unwrap();
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let n = u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        out.push(Buffer::decode(&data[at + 4..at + 4 + n]).unwrap());
        at += 4 + n;
    }
    out
}

/// Read `buffers` as the app does, with `store`. Gives the parts, the depth of the deepest block and the
/// skip requests that the reader queued.
fn read_all(buffers: &[Buffer], store: Option<Arc<dyn BlockStore>>) -> (Vec<Part>, usize, usize) {
    let control = StreamControl::new(HashAlgorithm::Sha3_256);
    let mut parser = Parser::new(ParseOptions::accepting([1])).with_control(control.clone());
    if let Some(store) = store {
        parser = parser.with_store(store);
    }
    let mut parts = Vec::new();
    for buffer in buffers {
        parts.extend(parser.push(buffer.clone()).unwrap());
    }
    parts.extend(parser.finish().unwrap());
    let depth = parser.block_starts().iter().map(|s| s.depth).max().unwrap_or(0);
    (parts, depth, control.take_outbound().len())
}

#[test]
fn a_signed_client_from_nodo_with_blocks_gives_the_signed_that_nodo_signed() {
    let (parts, depth, asked) = read_all(&vector(), None);
    assert!(depth >= 2, "the body is a block that holds the blocks of the documents");
    assert_eq!(asked, 0, "the reader holds nothing");
    assert_eq!(parts.len(), 1);
    let signed = Signed::decode(parts[0].data.as_slice()).unwrap();
    // The signature covers the expanded body: it verifies only if the blocks gave the exact bytes.
    let read = signed::verify::<Client>(&signed, "celaut.Client", None).unwrap();
    assert_eq!(read.message.client_seed(), "00000000-0000-4000-8000-000000000001");
}

#[test]
fn a_reader_that_holds_the_documents_asks_to_skip_them_and_gets_the_same_message() {
    let (plain, _, _) = read_all(&vector(), None);
    let (held, _, asked) = read_all(&vector(), Some(HeldBlocks::embedded()));
    assert!(asked >= 1, "the documents of the contract are held, so the reader asks for them");
    assert_eq!(held, plain);
}

/// The chunks of `bytes` of at most `size` bytes, as nodes.
fn chunked(bytes: &[u8], size: usize) -> Vec<Node> {
    bytes.chunks(size).map(|c| Node::Bytes(c.to_vec())).collect()
}

/// The text of the stone: the largest document of the contract. Every `Signed` has it in its bibliography.
fn stone() -> Vec<u8> {
    let catalog = Catalog::embedded();
    let index = catalog.index_of_rel("documents/stone.descriptor").unwrap();
    match &catalog.parts_of(index)[0].part {
        Some(FormalKind::Text(text)) => text.clone(),
        _ => panic!("the stone is one text"),
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> usize {
    haystack.windows(32).position(|w| w == &needle[..32]).filter(|&p| haystack[p..].starts_with(needle)).unwrap()
}

/// A `Signed` `Peer` and its transport form with blocks at depth 3: the body is a block (1), the text of the
/// stone is a block in it (2), and a part of that text is a block in it (3). The pieces are small, so that a
/// slow node can be asked to stop between two Buffers.
fn peer_with_depth_3() -> (Signed, Vec<Buffer>, String) {
    let peer = Peer { ts: 1, ..Default::default() };
    let (signed, signer) = sign_with_seed(&peer, "celaut.Peer", vec![], &SEED).unwrap();
    let text = stone();
    let at = find(&signed.body, &text);
    let (third, two_thirds) = (text.len() / 3, text.len() * 2 / 3);
    let mut inside_text = chunked(&text[..third], 4096);
    inside_text.push(Node::Block(chunked(&text[third..two_thirds], 4096)));
    inside_text.extend(chunked(&text[two_thirds..], 4096));
    let body = vec![
        Node::Bytes(signed.body[..at].to_vec()),
        Node::Block(inside_text),
        Node::Bytes(signed.body[at + text.len()..].to_vec()),
    ];
    assert_eq!(Node::expansion(&body), signed.body);
    // The signature goes first and the body last, as nodo writes it.
    let signature = Signed { signature: signed.signature.clone(), ..Default::default() }.encode_to_vec();
    let mut before_body = signature;
    before_body.push(0x0a);
    let mut length = signed.body.len();
    while length >= 0x80 {
        before_body.push((length & 0x7f) as u8 | 0x80);
        length >>= 7;
    }
    before_body.push(length as u8);
    let nodes = vec![Node::Bytes(before_body), Node::Block(body)];
    (signed, message_buffers(1, &nodes), signer)
}

#[test]
fn a_signed_peer_with_blocks_at_depth_3_is_expanded_before_the_check() {
    let (signed, buffers, signer) = peer_with_depth_3();
    let (parts, depth, _) = read_all(&buffers, None);
    assert_eq!(depth, 3);
    let read = Signed::decode(parts[0].data.as_slice()).unwrap();
    assert_eq!(read, signed, "the received message is the inline form");
    read_peer(read, &signer).unwrap();
    // The same with the documents held: the parser takes the text from the store, and the inner block with it.
    let (held, _, asked) = read_all(&buffers, Some(HeldBlocks::embedded()));
    assert!(asked >= 1);
    assert_eq!(held, parts);
}

// A node in process.

type Reply = Pin<Box<dyn Stream<Item = Result<Buffer, Status>> + Send>>;
type Handler = Arc<dyn Fn(Streaming<Buffer>, mpsc::Sender<Result<Buffer, Status>>) + Send + Sync>;

#[derive(Clone)]
struct Server(Handler);

impl tonic::server::NamedService for Server {
    const NAME: &'static str = "celaut.Gateway";
}

struct Method(Handler);

impl tonic::server::StreamingService<Buffer> for Method {
    type Response = Buffer;
    type ResponseStream = Reply;
    type Future = BoxFuture<tonic::Response<Reply>, Status>;

    fn call(&mut self, request: tonic::Request<Streaming<Buffer>>) -> Self::Future {
        let (tx, rx) = mpsc::channel(64);
        (self.0)(request.into_inner(), tx);
        let reply: Reply = Box::pin(ReceiverStream::new(rx));
        Box::pin(async move { Ok(tonic::Response::new(reply)) })
    }
}

impl<B> Service<http::Request<B>> for Server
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
        let handler = self.0.clone();
        Box::pin(async move {
            let codec = tonic_prost::ProstCodec::<Buffer, Buffer>::default();
            let mut grpc = tonic::server::Grpc::new(codec);
            Ok(grpc.streaming(Method(handler), request).await)
        })
    }
}

async fn serve(handler: Handler) -> tonic::transport::Channel {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(Server(handler))
            .serve_with_incoming(TcpListenerStream::new(listener)),
    );
    tonic::transport::Endpoint::from_shared(format!("http://{addr}")).unwrap().connect().await.unwrap()
}

fn chunk_len(buffer: &Buffer) -> usize {
    buffer.chunk.as_ref().map_or(0, Vec::len)
}

/// A node that answers `GetPeerInfo` with `answer`. The answer goes slowly, one Buffer at a time. With `honor`
/// the node stops the blocks that the caller asks to skip, as nodo does (`BeeClient.respond` with a
/// control). `sent` counts the bytes of chunks that the node sends.
fn peer_node(answer: Vec<Buffer>, honor: bool, sent: Arc<AtomicUsize>) -> Handler {
    Arc::new(move |mut request, tx| {
        let (answer, sent) = (answer.clone(), sent.clone());
        let control = StreamControl::new(HashAlgorithm::Sha3_256);
        let seen = control.clone();
        tokio::spawn(async move {
            while let Ok(Some(buffer)) = request.message().await {
                seen.observe(&buffer);
            }
        });
        tokio::spawn(async move {
            let mut filter = SkipFilter::new(control);
            for buffer in answer {
                tokio::time::sleep(Duration::from_millis(5)).await;
                let out = if honor { filter.push(buffer) } else { Some(buffer) };
                if let Some(out) = out {
                    sent.fetch_add(chunk_len(&out), Ordering::SeqCst);
                    if tx.send(Ok(out)).await.is_err() {
                        return;
                    }
                }
            }
        });
    })
}

async fn get_peer_info(channel: &tonic::transport::Channel, held: Arc<dyn BlockStore>) -> Signed {
    let answer = call_on(channel.clone(), "GetPeerInfo", vec![], &[1], CALL_TIMEOUT, held).await.unwrap();
    assert_eq!(answer.len(), 1);
    Signed::decode(answer[0].data.as_slice()).unwrap()
}

#[tokio::test]
async fn a_call_that_holds_the_blocks_moves_fewer_bytes_and_gives_the_same_message() {
    let (signed, buffers, signer) = peer_with_depth_3();
    let text = stone().len();

    let all = Arc::new(AtomicUsize::new(0));
    let channel = serve(peer_node(buffers.clone(), true, all.clone())).await;
    let first = get_peer_info(&channel, Arc::new(HeldBlocks::empty())).await;
    assert_eq!(first, signed);
    assert!(all.load(Ordering::SeqCst) >= text, "a caller that holds nothing gets the text of the stone");

    let less = Arc::new(AtomicUsize::new(0));
    let channel = serve(peer_node(buffers.clone(), true, less.clone())).await;
    let second = get_peer_info(&channel, HeldBlocks::embedded()).await;
    assert_eq!(second, signed, "the received message is the inline form");
    read_peer(second, &signer).unwrap();
    let (all, less) = (all.load(Ordering::SeqCst), less.load(Ordering::SeqCst));
    assert!(less + text / 2 < all, "the second call moved {less} bytes, the first {all}");

    // A node that does not honor the request sends each block in full. The caller drops it and reads the same.
    let full = Arc::new(AtomicUsize::new(0));
    let channel = serve(peer_node(buffers, false, full.clone())).await;
    assert_eq!(get_peer_info(&channel, HeldBlocks::embedded()).await, signed);
    assert!(full.load(Ordering::SeqCst) >= text);
}

/// A node that reads `Payable` as nodo does (`parse_with_client_skipping`): it holds `held`, so it asks the
/// caller to skip those blocks, and it answers when it has the `Payment` and the `Client`. `received` counts
/// the bytes of chunks that it reads, and `payment` takes the message that it parsed.
fn payable_node(
    held: Arc<HeldBlocks>,
    received: Arc<AtomicUsize>,
    payment: Arc<std::sync::Mutex<Option<Vec<u8>>>>,
) -> Handler {
    Arc::new(move |mut request, tx| {
        let (held, received, payment) = (held.clone(), received.clone(), payment.clone());
        tokio::spawn(async move {
            let control = StreamControl::new(HashAlgorithm::Sha3_256);
            let mut parser =
                Parser::new(ParseOptions::accepting([1, 2])).with_store(held).with_control(control.clone());
            let (mut got_payment, mut got_client) = (false, false);
            while !(got_payment && got_client) {
                let Ok(Some(buffer)) = request.message().await else { return };
                received.fetch_add(chunk_len(&buffer), Ordering::SeqCst);
                let Ok(parts) = parser.push(buffer) else { return };
                for out in control.take_outbound() {
                    let _ = tx.send(Ok(out)).await;
                }
                for part in parts {
                    match part.index {
                        1 => {
                            *payment.lock().unwrap() = Some(part.data);
                            got_payment = true;
                        }
                        2 => got_client = true,
                        _ => {}
                    }
                }
            }
            for buffer in serialize_part(&Part::new(1, Vec::new())) {
                let _ = tx.send(Ok(buffer)).await;
            }
        });
    })
}

fn payment_with_big_text(size: usize) -> Payment {
    let big: Vec<u8> = (0..size).map(|i| (i * 31 % 251) as u8).collect();
    let text = |bytes: Vec<u8>| FormalPart { part: Some(FormalKind::Text(bytes)) };
    Payment {
        deposit_token: "token".into(),
        amount: Some(Amount { n: "5".into() }),
        bibliography: vec![
            Descriptor { formal: vec![text(big)], ..Default::default() },
            Descriptor { formal: vec![text(b"small".to_vec())], ..Default::default() },
        ],
        ..Default::default()
    }
}

#[test]
fn the_block_form_of_a_payment_has_the_bytes_of_the_payment() {
    let payment = payment_with_big_text(2048);
    let nodes = payment_nodes(&payment).unwrap();
    assert_eq!(Node::expansion(&nodes), payment.encode_to_vec());
    // The bibliography is one block, with the large text as a block in it: the shape of nodo.
    let (parts, depth, _) = read_all(&message_buffers(1, &nodes), None);
    assert_eq!(depth, 2);
    assert_eq!(Payment::decode(parts[0].data.as_slice()).unwrap(), payment);
    // A payment with no large text has no block form.
    assert!(payment_nodes(&payment_with_big_text(100)).is_none());
    assert!(payment_nodes(&Payment::default()).is_none());
}

#[tokio::test]
async fn payable_with_a_held_bibliography_sends_fewer_bytes() {
    let size = 8 * 1024 * 1024;
    let payment = payment_with_big_text(size);
    let parts = |payment: &Payment| {
        let client = Client { client_id: "client-1".into(), ..Default::default() };
        vec![Part::new(1, payment.encode_to_vec()), Part::new(2, client.encode_to_vec())]
    };
    let mut big_text = HeldBlocks::empty();
    if let Some(FormalKind::Text(text)) = &payment.bibliography[0].formal[0].part {
        big_text.insert(text);
    }
    for (held, name) in [(HeldBlocks::empty(), "nothing"), (big_text, "the text")] {
        let received = Arc::new(AtomicUsize::new(0));
        let parsed = Arc::new(std::sync::Mutex::new(None));
        let channel = serve(payable_node(Arc::new(held.clone()), received.clone(), parsed.clone())).await;
        call_on(channel, "Payable", parts(&payment), &[1], CALL_TIMEOUT, HeldBlocks::embedded()).await.unwrap();
        let got = received.load(Ordering::SeqCst);
        let expected = payment.encode_to_vec();
        assert_eq!(parsed.lock().unwrap().as_deref(), Some(expected.as_slice()), "the node holds {name}");
        if held.is_empty() {
            assert!(got >= size, "a node that holds nothing reads the text: {got}");
        } else {
            assert!(got < size * 3 / 4, "a node that holds the text asked to skip it, and read {got} bytes");
        }
    }
}
