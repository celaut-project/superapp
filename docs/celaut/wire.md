# Wire protocol of the nodo Gateway (light client view)

A node also announces most of this at runtime in `Peer.uri[].protocol_stack` (layers
`tls`, `http2`, `grpc`, `bee-rpc`, `celaut-gateway`), from
`nodo:src/identity/transport_stack.py`. The per-RPC tables are in
`nodo:protos/gateway_bee.py`.

The `nodo:` line numbers are from nodo dev `76dcac3b` (2026-11-10, issue #129), the commit
whose `celaut.proto` `celaut-proto` pins (`contract.lock`). Section 4 (the deposit) was
checked against nodo dev `ee5af5bc` and names functions, not lines.

`celaut.proto` was re-pinned to nodo dev `798e3b81` (2026-11-12). Since `76dcac3b` the contract has these
changes, all of them additive on the wire except the first:

- `GetResourceAvailability` takes a `ResourceAvailabilityRequest` at index 1. It has the old
  `ArchitectureResources` in `main` (field 1) and the `devices` in field 2. Celaut does not call this
  RPC. A client that calls it must wrap its old request in `main`.
- Devices with a direct connection (nodo#536): `Device`, `Container.devices`, `Peer.devices`,
  `AttachedDevice`, `DeviceChange`, and `devices` in the instance and in the answer and the input of
  `ModifyServiceSystemResources`. Celaut reads and keeps these fields (prost keeps them), and does not
  show or use them yet.
- The notice of the node (nodo#645): `Container.notice_declaration`. Celaut does not use it.
- A local instance of the node can call `Deposit` with an empty `client_id` (nodo#630). Only a comment.

`celaut.proto` was re-pinned to nodo dev `425ba843` (2026-11-14, head `54f3531d`). Since `798e3b81` the
contract has these changes. All are additive on the wire:

- The start `ExecutionReceipt` has the resources that the node reserved (nodo#419): `cpu_period`,
  `cpu_quota`, `mem_limit`, `disk_space`, `kernel` and `devices` (fields 25 to 30). Celaut does not use them.
- `BalanceMovement.detail` can have `actor` (`operator`, `client` or `instance`). Only a comment.

The tag of a ledger now names the chain and the network (nodo `e1eca3d8`): `ergo-mainnet`,
`bitcoin-regtest`. It is not on the wire as a new field, but it is a breaking change of the value. The
`chain` line in the `formal` of the ledger did not change (`ergo`, `bitcoin`). Celaut reads the chain
of the tag with `celaut_balancer::ledger_chain`: the part before the first `-`. It accepts the old tag
(`ergo`) and the new one.

`celaut.proto` was re-pinned to nodo dev `17e63ca4`. Since `54f3531d` the contract has these changes:

- Breaking: `Contract.xattrs` moved from field 2 to field 3. `Contract.protocol` (tags, prose, formal) is the
  new field 2. The xattr `contract_type` is removed: the kind of contract is in `protocol.tags`
  (`ergo-p2pk`, `bitcoin-p2wpkh`). The digest of a `Peer` has the formal, the sorted tags and the prose of
  each `protocol`, so the vectors in `celaut-client/tests/vectors` were made again.
- Breaking: the settings of a service moved from xattrs to `repeated Policy policies` in `Slot` (field 5),
  `ItemBranch` (6), the root `Filesystem` (2) and `Init` (2). Celaut reads none of them.
- New and not used by Celaut: `Policy`, `FaultEvidence`, `ReputationOpinion`, `ReputationProof`,
  `ReputationProofAck`, and the Gateway calls `GetReputationProofs` and `PushReputationProof`.
  (The digests and signatures of `ReputationProof` and of the signed `EstimatedCost` offer are
  implemented and checked against nodo in `celaut-wire` (`reputation.rs`, `offer.rs`), but no
  screen uses them yet.)

`celaut.proto` was then re-pinned to nodo dev `5798cea4` (file last changed in `69ca79c9`):

- Breaking: `Configuration.spec_slot` (field 2) is removed. `Configuration.initial_mu` moved from field 3 to
  field 2. Celaut never set `spec_slot`. It sets `initial_mu` through the generated type, so the code did not change.

`contract.lock` pinned nodo dev `5c66f185` at that time, and the files of the contract that Celaut copies are
written from it by `scripts/sync_contract.py`. Since `c2a61f6f` the contract has this change that
matters to Celaut:

- Breaking for the schema of a signed content (`Signed.Body.context`): the formal of a schema no longer
  names the source files and the root. It has the keys `base` (the id of the stone), `class`,
  `documents` (the ids of the documents of the text of the type and of each type that it reaches, with
  the comments), `language` and `type`. A reader that knows another formal refuses the content, so
  `celaut-wire/src/schema.rs` builds the formal as `src/identity/schemas.py` of nodo does, and the vectors
  in `celaut-wire/tests/data` were made again. `celaut-wire/contract/` now also holds the stone.
- Only comments in `celaut.proto` (what the formal of a schema gives). The other changes of the contract
  are descriptors that Celaut does not copy.

`contract.lock` then moved to nodo dev `dd19a1e4`. Since `5c66f185` the contract has these changes
that matter to Celaut:

- Breaking for each descriptor: the line `class` of a formal is now the id of a class descriptor
  (`contract/descriptors/classes/`), not a name. For example `class=schema` became the id of
  `classes/schema.descriptor`. So the id of each formal that is not a document changed. The formals
  that Celaut holds as constants (`celaut-balancer/src/descriptors.rs`,
  `celaut-client/src/payment_descriptors.rs`, `celaut-wire/src/descriptors.rs`, `signed.rs` and
  `statement.rs`) are the bytes of that commit.
- Breaking for the schema of a signed content: its line `class` is the id of
  `classes/schema.descriptor`, which `celaut-wire/contract/` now also holds. The vectors in
  `celaut-wire/tests/data` and the part `contracts` of `celaut-client/tests/vectors/payment_vectors.json`
  were made again.
- Only comments in `celaut.proto`: the comment of `Descriptor` defines the line `class` and the class
  descriptor, and some comments moved or became shorter. The text of the types is a part of each schema,
  so the ids of the schemas changed too.

`contract.lock` then moved to nodo dev `ad575e89` (292 commits after `68823822`, with issue #169). Since
`dd19a1e4` the contract has these changes that matter to Celaut:

- Breaking for each descriptor: `Descriptor.formal` is no longer bytes. It is a list of `FormalPart`: text, or
  a reference (an index) into the `bibliography` of the artifact that holds the descriptor (`Service`,
  `Signed.Body`, `Payment`, `PoWRequired`). A reference holds no digest.
- The ids in the formals are Blake2b-256 and each one is the id of a file of `contract/descriptors/`, so the
  *authoring text* of a formal (its text, with each reference written as the id of the entry that it names)
  is the same for the same structure. The constants that Celaut compares (`celaut-balancer/src/descriptors.rs`,
  `celaut-client/src/payment_descriptors.rs`, `celaut-wire/src/descriptors.rs`) are the authoring texts of the
  files of nodo `ad575e89`. All the ids in them are new. `celaut-wire/src/formal.rs` reads the parts, checks
  the bibliography (normal form, references in range, no cycle) and gives the authoring text.
- The client reads each formal one time, when it takes a `Peer`, an offer or a service in
  (`celaut-wire/src/flat.rs`), and keeps the *flat form*: one text part with the authoring text. The balancer
  and the rest of the client read the flat form with no bibliography. The messages that the client signs or
  sends back (the `Payment`, the `PoWRequired` bibliography) keep the wire form.
- A message that travels on its own and holds descriptors has its own `bibliography` (celaut-project/nodo#784).
- The schemas of the signed types are files of `contract/descriptors/schemas/` and `documents/`. The code of
  `celaut-wire/src/schema.rs` no longer builds them from the text of the proto.
- A statement of the node that holds a movement kind, a rate or a setting compares it by the local hash
  (`formal_parts.local_hash`) or by the authoring text. The tags and the prose never count.
- The value of the xattr `min_confirmations` is read as integer under rule 5.2: ASCII digits, no sign, no
  space, no `_` and no leading zero.
- Not used by Celaut: `celaut.succession` and ML-DSA-87.
- The app uses the transport with blocks of nodo (`nodo:src/utils/descriptor_blocks.py`). The documents of
  a bibliography and the large texts go as bee-rpc blocks. With `block_skip`, the receiver does not get
  the body of a block that it already has (section 2).

`contract.lock` then moved to nodo dev `370dcc2f`. These changes matter to Celaut:

- Breaking (celaut-project/nodo#802): a `Descriptor` has only `parts`. It has no tags, no prose and no `formal`
  field. Celaut knows a descriptor by the bytes of its formal: `celaut-balancer/src/known.rs` holds the files of
  nodo and the formals `name=http|chat|cards|reels` of the protocols of the app, which nodo has no file for.
  In the `service.json` of a service, a chat slot and a web slot are (`8080` and `8000` are examples; the
  default transport is `tcp`):

  ```json
  {"port": 8080, "protocol_stack": [["http2", "grpc"], {"formal": {"name": "chat"}}]}
  {"port": 8000, "protocol_stack": [{"formal": {"name": "http"}}]}
  ```
- Breaking: field numbers of `Service`, `Container` and other messages changed, and the bibliography fields
  are in nodo, so Celaut applies no patch to `celaut.proto`.
- The `filesystem` references index `Service.bibliography` (celaut-project/nodo#874). Celaut does not keep the
  filesystem.

`contract.lock` then moved to nodo dev `b6700d85c`. These changes matter to Celaut:

- Breaking: the `Client` is the first message of each request that has one, whatever its index is. The node
  checks it before it reads the rest, and refuses a request that starts with another message. The app changed
  the order of `StopService`, `ModifyDeposit`, `ModifyServiceSystemResources`, `GetService`,
  `GetBalanceStatement`, `Payable` and `GenerateClient` (section 3).
- `GenerateClient`: the binding goes after the `Client`. With no binding the app sends an empty `Signed`.
- `StopService` answers only when the instance is stopped. A service that asked for the stop notice has a time
  before that (`STOP_GRACE_SECONDS`, default 15 seconds). The app waits up to 120 seconds
  (`gateway::STOP_TIMEOUT`).
- The formals of `celaut.Client` and `celaut.EstimatedCost` changed, so the `Signed` vectors in
  `celaut-wire/tests/data` were made again.
- The reputation contract changed (celaut-project/nodo#1047): new descriptor, ErgoTree and address. The app
  holds no copy of it.
- New and not used by Celaut: `GetObject`, `ShareSize`, the `shares` field of
  `ModifyServiceSystemResourcesInput` and `InstanceState` (the app sends it empty, so each share keeps its
  size) and `ShareLocationRequest.size`.
- A start that fails can have the trailer `celaut-nothing-ran: 1`, and the node can keep the `initial_mu` of a
  failed start. Celaut does not read the trailer.

## 1. Transport

- **Port:** no fixed default. `network.GATEWAY_PORT: auto` picks a free port on the first
  start. Clients learn it from `Peer.uri[].port`.
- **TLS only for a remote client.** The TLS port binds `[::]`. The plaintext port
  (`GATEWAY_PORT + 1`) binds only the guest bridge or loopback (`nodo:src/serve.py:457-486`).
- **gRPC:** path `/celaut.Gateway/<Method>`, `application/grpc`, no custom metadata.
  Every method is `stream buffer.Buffer -> stream buffer.Buffer`. Errors are non-OK
  statuses with readable text.
- **TLS:** TLS 1.3, ALPN `h2`, SNI `celaut-node`, no client certificate. The server
  certificate is self-signed P-256 and changes when the node restarts.
- **Node identity in the certificate** (`nodo:src/identity/tls_identity.py`):
  - Extension OID `2.25.276125094420857322236898758448456352855`, not critical.
  - Its OCTET STRING contents are ASCII `"<pubkey_hex>:<sig_hex>"`.
  - `pubkey_hex` is the 64-character lowercase hex of an Ed25519 key. It is the
    **peer_id**. Reject a non-canonical spelling.
  - `sig_hex` is Ed25519 over UTF-8 `"CELAUT" + hex(DER SubjectPublicKeyInfo)`.
  - A Rust client verifies this in a custom rustls `ServerCertVerifier` and checks the
    TLS 1.3 handshake signature normally. That pins the certificate.

## 2. bee-rpc framing

`buffer.Buffer` (`nodo:protos/buffer.proto`): `chunk=1`, `separator=2`, `signal=3`,
`head=4 {index}`, `block=5`, `skip=6`. All are proto3 `optional`.

nodo pinned bee-rpc-over-grpc-py **v0.0.2** when this section was written; dev
`76dcac3b` pins **v0.0.3** (`nodo:bash/requirements.txt:18`). The `bee_rpc:client.py` line
numbers below are from v0.0.2.

**Send one object** (`bee_rpc:client.py:967-1156`, `serialize_to_buffer`):

- Bytes = the serialized message. Index 0 is always raw bytes.
- Fewer than 1 MiB: one `Buffer{chunk, head{index}, separator=true}`.
- 1 MiB or more: `Buffer{head{index}}`, then chunks of 1 MiB or less, then
  `Buffer{separator=true}`.
- A client sends its own messages inline. A client that relays a service (from
  `GetService` or a `.celaut.bee` file) sends its Buffers as they are, with their blocks
  (`docs/celaut/package.md`).

**Receive** (`bee_rpc:client.py:617-965`, `parse_from_buffer`):

- An object starts at a Buffer with `head`, `chunk` or `block`. It ends at
  `separator=true`, or at a Buffer with no `chunk`, no `head` and no `block`.
- `head.index` selects the type. With no head: index 1 if the table has it, else 0. An
  unknown index is an error.
- An object with 0 bytes is dropped, except when index 1 is `buffer.Empty`. So an
  all-default proto3 message never arrives. "Nothing received" can mean "all-default
  message".
- `signal=true` toggles "pause/resume sending". In StartService and
  GetServiceEstimatedCost the server sends a signal when it has the service ("stop
  uploading"), then its answer. GetServiceEstimatedCost then sends the resume;
  StartService does not. In both, the server reads the rest of the request to its end
  and drops it, so a client stops at the answer (`docs/celaut/package.md`).
- Blocks: `Buffer{block}` opens a block, the same hashes close it; they can nest and must
  not overlap. Block contents are chunks; concatenation gives the object. A receiver
  accepts up to 32 levels of nesting (`MAX_BLOCK_NESTING`, `bee_rpc:client.py:317`).
  A deeper block is an error.
- `skip` (receiver to sender) is optional. A client can ignore it. The app reads it in the
  calls that carry a service, and stops the blocks that it names (`docs/celaut/package.md`).
- The app also uses `block_skip` for `GetPeerInfo`, `ListPeers`, `IntroducePeer`, `Payable` and
  `GenerateClient` (`BLOCK_METHODS` and `wants_block_skip`, `celaut-wire/src/blocks.rs`). The app holds
  the blocks of the files of `contract/descriptors/` (texts of 512 bytes or more), takes their text from
  there, and asks the node not to send them. The message that the app reads has the same bytes as the
  inline form. The contract, the signatures and the ids do not change.
  The app does not call `ListPeers` or `IntroducePeer` now: the rule is in the transport for them.
  - `block_skip` keeps the request open until the answer ends. So the app uses it only if the request
    has what makes the handler of nodo stop: the `Client` (index 2) for `IntroducePeer` and `Payable`,
    the `Client` (index 1) for `GenerateClient`. `GetPeerInfo` and `ListPeers` always use it.
  - `Payable` also sends its `Payment` in block form: the bibliography is one block, with the large
    texts as blocks inside it. The node asks to skip the blocks that it holds. A `Payment` with no
    large text goes inline.
- A request ends when the client half-closes its side.

**Hash types** (`nodo:src/utils/hashing.py`): the type id is the digest of the empty
input. SHA3-256 = `a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a`.
The node registry uses SHA3-256.

## 3. RPCs

Auth "client" = `client_id` must exist on the node (rate limit 120 calls / 60 s per
client). Auth "token" = possession of an instance token.

The request indices are in the order of the send. The `Client` is the first message of each request that
has one: the node checks it before it reads the rest.

| RPC | Request indices | Response indices | Auth |
|---|---|---|---|
| GenerateClient | 1 `Client` (with `client_seed`), 2 `Signed` `Client` (empty: no binding) | 1 `Client` or 2 `PoWRequired` | none |
| GetPeerInfo | 1 `Client` | 1 `Peer` | client |
| GenerateDepositToken | 1 `Client` | 1 `TokenMessage` | client |
| Payable | 2 `Client`, 1 `Payment` | 1 `buffer.Empty` | client |
| GetServiceEstimatedCost | 1 Client, 2 RecursionGuard, 3 Configuration, 4 `Metadata.HashTag.Hash`, 5 Metadata, 6 Service | signal, then 1 `EstimatedCost` | client |
| StartService | same as above | signal, then 1 `ServiceInstance` (with the start receipt, [receipts.md](receipts.md)) | client |
| StopService | 2 `Client` (the father), 1 `TokenMessage{instance token}` | 1 `Refund` | token+client |
| ModifyDeposit | 2 `Client` (the father), 1 `ModifyDepositInput` | 1 `ModifyDepositOutput` | token+client |
| ModifyServiceSystemResources | 2 `Client` (the father), 1 `ModifyServiceSystemResourcesInput` (with `service_token`) | 1 `ModifyServiceSystemResourcesOutput` | token+client |
| GetMetrics | 1 `TokenMessage{instance token}` | 1 `Metrics` | token |
| GetClientMetrics | 1 `Client` | 1 `Metrics` (free) | client |
| GetResourceAvailability | 2 `Client`, 1 `ResourceAvailabilityRequest` (1 `main`, the old `ArchitectureResources`, and 2 `devices`) | 1 `ResourceAvailability` | client |
| GetService | 2 Client, 1 Hash | 4 Hash, 5 Metadata, 6 Service | client |
| ServiceTunnel | 1 `TokenMessage{token, slot, receipts}` or 2 `DescendantTunnel{token, instance_ref, slot, receipts, remaining_hops}`, then 0 bytes | 0 bytes, 2 `ExecutionReceipt` | token |
| GetBalanceStatement | 2 `Client`, 1 `BalanceStatementRequest` | 1 `BalanceStatement` | client |
| Observe | 1 `ObserveRequest{instance_id = instance token}` | 1 `ObserveEvent` (stream) | token |
| Chat | 1 `ChatMessage` | 1 `ChatAck` | client in the message (a binding to a peer is optional; [support-chat.md](support-chat.md)) |
| GetChatThread | 1 `ChatThreadRequest`, 2 `Client` | 1 `ChatThread` (free) | client |

Notes:

- **GenerateClient** (`nodo:src/gateway/client_pow.py`, issue #727): the caller sends a new UUID4 as
  `Client.client_seed` (32 lowercase hex characters, required). The node refuses a seed that a client
  already uses. The caller never chooses the `client_id`: the node makes it (64 hex characters: the
  seed and a 32-character tag that only the node can compute) and returns it. GenerateClient does
  not read `client_id`. The app stores the id that the node returns. An id of 32 characters that
  is already in the database stays as it is, but the node does not accept it any more (it needs a
  tag). The node then refuses the call as an unknown client, and the app asks the user what to do
  (`ClientError::is_unknown_client`). It never makes a new client by itself.
  - Difficulty = `clients // 500`. With difficulty > 0 the reply is
    `PoWRequired{descriptor, challenge, difficulty, bibliography, expires_at, issued_at}`. The
    challenge has five fields: `client_seed:nonce:difficulty:expires_at:mac`. The node uses the
    difficulty in the challenge. Retry with `Client{client_seed, challenge, pow_solution}`.
    Proof of work: the hex of `blake2b-512(utf8(challenge) || utf8(solution))` must end with
    `difficulty` zeros. The rule has no other seed term: the challenge binds the work to the seed.
  - The challenge expires (default 600 seconds). When `issued_at` is not zero, the time that is
    left is `expires_at - issued_at`, counted from the local time when the message came. When it
    is zero, `expires_at` is compared with the local clock. After that time the app stops the work
    and asks a new challenge with the same seed (three challenges at most, then `PowExpired`).
  - The challenge can also expire while the solution goes to the node. nodo then fails the call
    with `The challenge expired. Ask for a new one.`, and the app asks a new challenge in the same
    way. It does the same if the node answers the solution with a new `PoWRequired` whose
    `issued_at` is not before the old `expires_at`, or after the local end of the old challenge.
    For a challenge that is still valid, a new `PoWRequired` is `PowRejected`.
  - The app checks `PoWRequired.bibliography` (normal form, each reference in range, no cycle).
  - The `Client` (index 1) goes first and a `Signed` (index 2) after it. The node reads the second
    message only after it accepted the proof of work. A `Signed` `Client` with only the same
    `client_seed`, signed by the identity key of a peer, binds the client to the peer if the node
    knows it. Else use `AssociateClient` later. The app sends it only when the caller gives an
    identity seed (`celaut_wire::gateway::sign_client_binding`), else the `Signed` is empty: the
    request stays open (`block_skip`), so the node would wait for the message.
  - A new client gets free credit (`free_tier.CREDIT_MU_PER_NEW_CLIENT`, default 4 500 000 MU).
  - The `PoWRequired` can hold blocks. The app calls with `block_skip` (section 2), so the node
    does not send the blocks that the app holds.
- **GetPeerInfo** needs a client, so call GenerateClient first. Verify the `Peer`
  before you use it (`nodo:protos/celaut.proto:1117-1126` and `:1179-1181`):
  - `public_key` is 64 lowercase hex characters and is equal to the peer_id of the TLS
    certificate.
  - `signature` is Ed25519 by `public_key` over UTF-8
    `"<public_key>|<ts>|<content_digest>"` (`nodo:src/identity/node_identity.py:668-677`).
  - `content_digest` is the lowercase hex of blake2b-256 over the canonical text of all
    the other fields of the Peer (`canonical_peer_content_digest`,
    `nodo:src/identity/node_identity.py:578-665`). Since nodo `7533a177` (#344) the text
    has a seventh part, the `activity_window`: `-` when the Peer has no window, else
    `w:<on_close>:<spans>`, with each span as `start-end`, sorted as text and joined by `,`
    (an empty window, "always open", is `w:0:`). A client without it rejects the Peer of
    every node from `7533a177` on, with or without a window.
  - `signature_scheme` has one component that names Ed25519 as nodo defines it
    (`speaks_our_signature_scheme`, `nodo:src/identity/node_identity.py`). nodo checks
    this before the key.
  - `ts` (field 99) is more than the `ts` of the last Peer that the app accepted for the
    same `public_key`. A node serves the same signed Peer again for up to 60 seconds
    (`_SIGNED_PEER_TTL_S`, `nodo:src/gateway/utils.py`), so an equal `ts` with an equal
    content digest is the same message and the app accepts it.
  - The digest text is sorted by the text of each element. `benchmark` entries are sorted
    by their text, and a repeated key stays. The Rust port is in
    `rust/crates/celaut-client/src/peer.rs`, with vectors made by the nodo code.
- **StartService / GetServiceEstimatedCost** (`nodo:src/gateway/iterables/abstract_input_service_iterable.py`):
  send in this order: Client, `RecursionGuard{token: "", remaining_hops: 1}`,
  Configuration, then one Hash per hash type. Send Metadata and Service only if the
  node asks (no signal). The node starts the work on the message that makes the
  service known (a Hash or the Metadata when the node has the service, else the
  Service). Then it sends the signal, and after it the reply. It ignores a
  Configuration or a RecursionGuard that comes later (lines 118-138 and 194-231). For a
  quote, nodo sends only Client, Configuration and the hashes. StartService charges
  `Configuration.initial_mu` from the client balance: the `cost` of the quote (the builds,
  nodo#636) plus the balance of the instance, at least one maintenance period. With no
  `initial_mu`, it charges `cost` plus its default balance
  (`deposits.DEFAULT_INITIAL_PERIODS` periods; [balancer.md](balancer.md)). After the reply, half-close.
- **RecursionGuard:** `remaining_hops: 1` makes the node run the service itself. It
  does not delegate it. A light client must send it: a delegated instance has no path
  for a phone (see the next item).
- **ServiceInstance.instance.uri_slot[].uri** can be empty (no host ports). Then use
  ServiceTunnel. ServiceTunnel accepts only the token of an instance that runs on that
  node (`nodo:src/tunneling/rpc_tunnel.py:589-595`). For a delegated instance the node
  gives an alias token, and ServiceTunnel refuses it. A delegated instance is not
  reachable from the app.
- **Observe** takes the instance token in `ObserveRequest.instance_id`
  (`nodo:protos/gateway_bee.py:185-189`, `nodo:src/gateway/iterables/observe_iterable.py`).
- **ModifyServiceSystemResources** (`nodo:src/gateway/gateway.py`, `nodo:src/manager/hibernation.py`):
  hibernate and wake use this call. There is no other RPC. Send part 1 with `service_token`
  (the instance token) and `max_sysreq`, after part 2 with the `Client` of the father. The
  answer has the resources of the instance and its balance.
  - Hibernate: `max_sysreq.cpu_quota` or `mem_limit` is 0. The node sends the answer before
    the VM stops. The answer has 0 for CPU and RAM, so it does not give the old resources.
  - Wake: send `cpu_quota`, `cpu_period` and `mem_limit` together, all above 0. A field that
    is not set keeps the value of the node row, and a hibernated row holds 0 for all three.
    The answer gives the resources of the instance now. A wake that does not fit leaves the
    instance hibernated and refunds the call.
  - An empty `max_sysreq` with `service_token` changes nothing for a running instance and
    returns its real resources. The app uses it to read the resources just before it
    hibernates the instance. This is from the nodo source, and no live node confirmed it.
  - The instance pays the call fee (`modify_resources_mu`), not the caller. A call that the
    node refuses after the charge is refunded.
  - No RPC says that an instance is hibernated. `GetMetrics.suspended` is false for it.
  - The node refuses an instance with a shared filesystem, and an instance that it cannot
    start again from its own disk. A delegated instance (alias token) gets "no local
    instance with that token". A node older than `service_token` ignores the field.
  - A hibernated instance pays for its disk only. A top-up keeps it alive and does not
    wake it.
- **Chat** answers `stored=false, "client_id … is not associated with any peer"` to a
  light client on a node of `a97148dd` (`nodo:src/manager/chat.py:164-184` at `a97148dd`). A node with the
  support chat keeps the message in the thread of the client instead. `GetChatThread` is
  only on such a node.

## 4. Client lifecycle and Ergo deposit

1. TLS channel; the peer_id comes from the certificate.
2. `GenerateClient` → `client_id` (solve PoW if asked).
3. `GetPeerInfo` → `Peer.payment_contracts`. Take the first `ContractRate` with
   the ledger file `ledgers/ergo-mainnet`, xattr `token_id == "ERG"` and `mu_per_unit` more
   than 0 (the balancer takes the same one for the price). Xattr `script` is the
   ErgoTree of the node wallet (P2PK). The kind of contract is in `contract.protocol`. `mu_per_unit` is MU
   per nanoERG, an integer (default 1, `ledgers.ergo.payments.MU_PER_NANOERG`).
   - `contract.ledger` is the formal of `ledgers/ergo-mainnet.descriptor` and `contract.protocol` the formal of
     `contracts/payment/ergo-p2pk.descriptor`. The client pays only when both are those bytes
     (`manager._accept_contract`). The protocol binds the deposit token to R4.
4. `GenerateDepositToken` (`Client` at 1) → `TokenMessage.token` at 1: the text of a
   UUID4 with hyphens (36 characters, `str(uuid.uuid4())`). The node only writes it in its
   database as `pending` for the client. Nothing goes on a ledger. It expires after
   3600 s (`DEPOSIT_TOKEN_TTL`). The node refuses new tokens if
   `client.ACCEPT_NEW_DEPOSITS` is false.
5. Ergo transaction: one output with `ergoTree = script`, value at least
   `amount_mu / mu_per_unit` nanoERG (minimum box value 1 000 000), and
   `R4 = Coll[Byte]` of the UTF-8 deposit token: in EIP-12 the register is the hex of
   `0e`, the length as VLQ (`24` for 36 bytes), and the bytes. The app sends exactly
   `nanoERG`, and `Payment.amount = nanoERG × mu_per_unit` MU: the node divides and
   rounds down, so it asks for that `nanoERG`.
6. **`Payable`** with `Payment{deposit_token, contract (echo it unchanged), amount=MU}`
   at 1 and `Client` at 2. The `Client` goes first: the node checks it before it reads the
   `Payment` (`nodo:src/gateway/client_gate.py`). An accepted payment gives
   an OK status and an empty answer (index 1 is `buffer.Empty`). A refused one gives an
   error status, "Error: payment not valid." (`Payable` in `nodo:src/gateway/gateway.py`,
   `validate_payment_process` in `nodo:src/payment_system/payment_process.py`, `_validate`
   in `nodo:src/payment_system/contracts/ergo/interface.py`). The node accepts the payment
   only if all of these are true:
   - The deposit token is `pending` (not expired, not used) and belongs to a client
     that exists.
   - `contract.ledger` is the same declaration as the ledger of the node
     (`same_declaration`), and the payment method is found by the ledger, the
     SHA3-256 of the formal of `contract.protocol` and xattr `token_id`. A changed `Contract` fails,
     so send the one from GetPeerInfo without a change.
   - The address of `script` is the wallet address of the node.
   - The explorer of the node shows an unspent box with the deposit token in R4 and a
     value of at least the amount in nanoERG. The box needs no confirmation: it can be
     in the mempool. The node asks
     `{explorer}/api/v1/boxes/unspent/unconfirmed/byAddress/{address}` with no paging
     parameters. Its explorer is the default of Ergo AppKit for mainnet,
     `https://api.ergoplatform.com` (nodo builds `ErgoAppKit(node_url)` with no
     explorer URL). The answer is a JSON list of all the unspent boxes of the address:
     the endpoint ignores `offset` and `limit`. A node does not advertise its explorer,
     so the app uses this explorer too, fixed.
   - The node reads `additionalRegisters.R4.renderedValue` (the hex of the bytes of the
     `Coll[Byte]`, without the `0e` and the length), decodes it as UTF-8, and compares
     it with the token. It reads only the first box with the token. A box at the node
     address with an R4 that is not hex of UTF-8 text stops the check for every deposit
     while it comes first (celaut-project/nodo#541).

   **One attempt only:** the token becomes `payed` or `rejected`. Call it only after
   the box is visible on the explorer.

   Risks on the node side (nodo dev `ee5af5bc`): a box at the node address with an R4
   that is not hexadecimal UTF-8 text (for example an `SInt`, rendered as `1`) makes the
   check raise, and the node then refuses every deposit while that box is listed before
   the deposit box. And a node wallet with many boxes can depend on the paging of the
   explorer answer.
7. Balance: `GetClientMetrics(Client{client_id})`. It is free. `GetBalanceStatement` is not
   the way to read it: each statement costs MU and writes a `statement_query` movement on
   the account. The app never reads a statement by itself. Each read needs the
   confirmation of the user, with the maximum MU, and the API takes a `max_mu` budget. With
   `BalanceStatementRequest.instance_ref` and `remaining_hops`, the read is of a descendant
   of an instance that the app holds. The reads of the spending of a node and of an
   instance (issue #136) are in [spending.md](spending.md). The answer has `relayed`, `service_id` and
   `instance_ref`. The digest, the signature, the hash chain, the `child_bound` and `stop`
   movements, the cost and the checks are in [descendants.md](descendants.md). The `client_id`
   is the master secret: with it a caller can stop the instances of the client and move its
   funds. A node with no `GetClientMetrics` is not supported.
8. ServiceTunnel charges the instance: open fee 10 000 MU and 2 000 000 MU per GiB.
   StopService refunds the unused instance balance to the client.

## 5. ServiceTunnel bytes

- Request: `Buffer{head{1}, chunk=TokenMessage{token, slot="<internal port>", receipts=true}, separator}`,
  then each payload as `Buffer{head{0}, chunk, separator}` (`head.index=0` is required).
- Response: `Buffer{head{0}, chunk (64 KiB or less), separator}`.
- The node also sends the signed checkpoints of the execution receipt (nodo#419). Each is
  `Buffer{head{2}, chunk=ExecutionReceipt, separator}`.
- The client always asks for the receipts. It accepts index 2 also when it did not ask.
  See [receipts.md](receipts.md).
- TCP: message boundaries carry no meaning. UDP: one message = one datagram.
- To reach a descendant, send `DescendantTunnel` at index 2 in place of the `TokenMessage`
  at index 1: the token of an ancestor, the `instance_ref` of the descendant, the slot, the
  receipts flag and `remaining_hops`. The errors, the receipt naming and the answer of a
  node that does not know index 2 are in [descendants.md](descendants.md).
- Half-closing the request closes the write side of the TCP connection to the service.

## 6. Node address in a QR code

Josemi accepted this format on 2026-10-13. nodo itself has no QR format for a node
address. The app reads two forms. The text is trimmed first.

1. **URI:** `celaut://node?addr=<host>:<port>`
   - The scheme is `celaut` and the host is `node` (both case-insensitive).
   - `addr` comes exactly once. Its value is percent-decoded and must be `host:port` or
     `[ipv6]:port`, the same as in the address field. The port is required.
   - No user info, no port after `node`, no path other than `/`, and no fragment.
   - Other query parameters are ignored, so that a later version can add one (for
     example the expected peer_id) without breaking older apps.
   - Example: `celaut://node?addr=203.0.113.7:53460`.
2. **Bare address:** `host:port` or `[ipv6]:port`, with no scheme.

A third form is binary, not text: the peer invitation of nodo (`protos/invite.proto`). The
app tells it apart by its first bytes and reads it as [invite.md](invite.md) says.
The same invitation can be text: `celaut://node?invite=<URL-safe base64>`, the link that
opens the app ([invite.md](invite.md), section 6). With `invite`, the app reads the
invitation and ignores `addr`. The Share action of a node's detail makes this link
([invite.md](invite.md), section 6.4).

Any other text is not a node address (for example an Ergo address, an ErgoPay link or
a web link). The app shows the same error as for a bad typed address and stores
nothing.

A scanned address then goes through the same check as a typed address:
`celaut_add_node` connects to the node and checks its identity (section 1) before
anything is stored. A node that does not answer or fails the check gives the same
error as a typed address.
