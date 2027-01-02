//! The typed Gateway calls.
//!
//! Indices come from `nodo:protos/gateway_bee.py` (`GATEWAY_RPCS`). The `celaut-gateway` layer
//! that is to give them in the contract is not written yet.
//!
//! The `Client` is the first message of each request that has one, whatever its index is
//! (`Gateway` in `celaut.proto`). The node checks it before it reads the rest.
//!
//! A message that a node signs (a `Peer`, an offer, a balance statement) arrives as a
//! [`Signed`]. The calls that read one take the `peer_id` of the node of the connection and check
//! the signature against it ([`crate::signed`]); they give the message and keep the `Signed` as
//! the node sent it, because it is the evidence. The chat of a node is not a call of the Gateway:
//! it is the gRPC service `celaut.chat.Chat` ([`crate::chat`]).

use std::time::Duration;

use bee_rpc::frame::Part;
use celaut_proto::celaut::{
    Ack, Amount, Client, Configuration, DeviceChange, EstimatedCost, Hash, InstanceState,
    ModifyDepositInput, ModifyServiceSystemResourcesInput, Payment, Peer, PoWRequired, Quantity,
    RecursionGuard, Refund, ServiceInstance, Signed, TokenMessage,
};
use prost::Message;

use crate::signed::{self, SignedError};

use crate::statement::{
    self, KeptHead, Rates, StatementError, StatementRequest, VerifiedStatement,
};
use crate::{Transport, WireError};

/// The type id of SHA3-256: the digest of the empty input
/// (`nodo:src/utils/hashing.py`). The registry of a node uses it.
pub const SHA3_256_TYPE: [u8; 32] = [
    0xa7, 0xff, 0xc6, 0xf8, 0xbf, 0x1e, 0xd7, 0x66, 0x51, 0xc1, 0x47, 0x56, 0xa0, 0x61, 0xd6, 0x62,
    0xf5, 0x80, 0xff, 0x4d, 0xe4, 0x3b, 0x49, 0xfa, 0x82, 0xd8, 0x0a, 0x4b, 0x80, 0xf8, 0x43, 0x4a,
];

/// The time limit of `StartService`. The node can build the service and boot it before
/// it answers, and it stops an instance whose call ended before the answer (nodo #487).
pub const START_TIMEOUT: Duration = Duration::from_secs(600);

/// The time limit of a call whose answer, and maybe its request, holds the bibliography of the resources
/// (`GetMetrics`, `ModifyServiceSystemResources`): about 13 MB, which the default of
/// [`crate::ConnectOptions`] is too short for. The node charges a change before it answers, so a limit that is
/// too short loses the answer of a change that was made. 300 seconds are enough at 45 KB/s. A dead node still
/// fails soon: the connection has a keep-alive.
pub const RESOURCES_TIMEOUT: Duration = Duration::from_secs(300);

/// The time limit of a call whose request holds the bibliography of `remaining-hops`, about 2.5 MB
/// (`GetServiceEstimatedCost`, `GetBalanceStatement`; the node charges a statement).
pub const SETTINGS_TIMEOUT: Duration = Duration::from_secs(90);

/// What `GenerateClient` answers.
#[derive(Debug, Clone, PartialEq)]
pub enum GenerateClientReply {
    /// A new client (index 1).
    Client(Client),
    /// The node asks for a proof of work first (index 2).
    PowRequired(PoWRequired),
}

fn decode<M: Message + Default>(part: &Part, what: &str) -> Result<M, WireError> {
    M::decode(part.data.as_slice())
        .map_err(|e| WireError::Protocol(format!("{what} does not decode: {e}")))
}

/// `GenerateClient`: send one `Client` (index 1) with a `client_seed`, get a `Client` (1) or a
/// `PoWRequired` (2). `binding` is a `Signed` `Client` (index 2) that has only the same
/// `client_seed`, signed by the identity key of a peer: the node binds the new client to that
/// peer, if it knows it. The `Client` goes first. The node checks its proof of work, and only then
/// reads the second message. With no binding that message is an empty `Signed`: the request stays
/// open until the answer ends (`block_skip`), so the node would wait for it.
///
/// The `client_id` of the answer is the one to use from then on. The caller never chooses it, and
/// the node does not read the `client_id` of the request.
pub async fn generate_client<T: Transport>(
    transport: &T,
    request: &Client,
    binding: Option<&Signed>,
) -> Result<GenerateClientReply, WireError> {
    let binding = binding.map(Message::encode_to_vec).unwrap_or_default();
    let parts = vec![
        Part::new(1, request.encode_to_vec()),
        Part::new(2, binding),
    ];
    let answer = transport.call("GenerateClient", parts, &[1, 2]).await?;
    // The first part with a message index. Index 0 is raw bytes: not used here.
    for part in &answer {
        match part.index {
            1 => return Ok(GenerateClientReply::Client(decode(part, "the Client")?)),
            2 => {
                return Ok(GenerateClientReply::PowRequired(decode(
                    part,
                    "the PoWRequired",
                )?));
            }
            _ => {}
        }
    }
    Err(WireError::Protocol(
        "GenerateClient gave no Client and no PoWRequired".to_string(),
    ))
}

/// The full name of the type of a `Peer`, as the context of its `Signed` gives it.
pub const PEER_TYPE: &str = "celaut.Peer";

/// A `Peer` that its node signed, with the `Signed` as the node sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct SignedPeer {
    /// The announcement.
    pub peer: Peer,
    /// The `Signed` that held it: what the node signed. Keep it to pass the `Peer` on with no
    /// change (`IntroducePeer`).
    pub signed: Signed,
    /// The `peer_id` of the signer.
    pub signer: String,
}

/// Read the `Peer` in `signed`, and check that `peer_id` signed it. A `Peer` that is not in a
/// `Signed` with a signature that verifies is refused. The caller still compares `peer.ts` with
/// the last `Peer` that it accepted from the same signer: a reader accepts only a newer one.
pub fn read_peer(signed: Signed, peer_id: &str) -> Result<SignedPeer, SignedError> {
    let read = signed::verify::<Peer>(&signed, PEER_TYPE, Some(peer_id))?;
    Ok(SignedPeer {
        peer: read.message,
        signer: read.signer,
        signed,
    })
}

/// The `Signed` `Client` that binds a new client to the peer of `identity_seed`: a `Client` that has
/// only the `client_seed`, signed by the identity key. Give it to [`generate_client`].
pub fn sign_client_binding(client_seed: &str, identity_seed: &[u8; 32]) -> Result<Signed, WireError> {
    let client = Client {
        client_seed: Some(client_seed.to_string()),
        ..Default::default()
    };
    signed::sign_with_seed(&client, "celaut.Client", vec![], identity_seed)
        .map(|(signed, _)| signed)
        .map_err(|e| WireError::Protocol(format!("the Signed Client: {e}")))
}

fn signed_error(what: &str, e: SignedError) -> WireError {
    WireError::Protocol(format!("{what}: {e}"))
}

/// `GetPeerInfo`: send a `Client` that has the id (index 1), get a `Signed` `Peer` (1). The
/// signature is checked against `peer_id`, the node of the connection.
pub async fn get_peer_info<T: Transport>(
    transport: &T,
    peer_id: &str,
    client_id: &str,
) -> Result<SignedPeer, WireError> {
    let client = Client {
        client_id: client_id.to_string(),
        ..Default::default()
    };
    let parts = vec![Part::new(1, client.encode_to_vec())];
    let answer = transport.call("GetPeerInfo", parts, &[1]).await?;
    match answer.iter().find(|p| p.index == 1) {
        Some(part) => {
            let signed: Signed = decode(part, "the Signed Peer")?;
            read_peer(signed, peer_id).map_err(|e| signed_error("the Peer of the node", e))
        }
        None => Err(WireError::Protocol("GetPeerInfo gave no Peer".to_string())),
    }
}

/// The request of `GetServiceEstimatedCost` and `StartService` for a service that the
/// node already has: the client, the recursion guard, the configuration and the hash.
#[derive(Debug, Clone, PartialEq)]
pub struct ServiceRequest {
    /// The client id on this node.
    pub client_id: String,
    /// The SHA3-256 of the service (the service id), 32 bytes.
    pub service_id: [u8; 32],
    /// The configuration. All-default means "the defaults of the node".
    pub configuration: Configuration,
}

/// The guard that a light client sends: a new tree (no token), and one hop. The node
/// runs the service itself and does not delegate it, because a delegated instance has
/// no path for a phone (ServiceTunnel accepts only local instances).
pub fn no_delegation_guard() -> Result<RecursionGuard, WireError> {
    // nodo `src/utils/tools/recursion_guard.py`: `recursion_guard_message` (`hops_policy`).
    let mut policies = vec![crate::statement::remaining_hops(1)];
    let bibliography = crate::statement::policy_bibliography(&mut policies)?;
    Ok(RecursionGuard { token: String::new(), policies, bibliography })
}

impl ServiceRequest {
    /// The parts in the order that the node needs: Client (1), RecursionGuard (2) and
    /// Configuration (3) before the Hash (4). The node starts the work on the Hash of a
    /// service that it has, and ignores a Configuration or a guard that comes later
    /// (`nodo:src/gateway/iterables/abstract_input_service_iterable.py`).
    ///
    /// An all-default Configuration has no bytes. A receiver drops a part with no bytes,
    /// so it is not sent.
    pub fn parts(&self) -> Result<Vec<Part>, WireError> {
        let client = Client {
            client_id: self.client_id.clone(),
            ..Default::default()
        };
        let hash = Hash {
            r#type: SHA3_256_TYPE.to_vec(),
            value: self.service_id.to_vec(),
        };
        let mut parts = vec![
            Part::new(1, client.encode_to_vec()),
            Part::new(2, no_delegation_guard()?.encode_to_vec()),
        ];
        let configuration = self.configuration.encode_to_vec();
        if !configuration.is_empty() {
            parts.push(Part::new(3, configuration));
        }
        parts.push(Part::new(4, hash.encode_to_vec()));
        Ok(parts)
    }
}

/// The first part with index `index`, decoded.
fn find<M: Message + Default>(answer: &[Part], index: i32, what: &str) -> Result<M, WireError> {
    match answer.iter().find(|p| p.index == index) {
        Some(part) => decode(part, what),
        None => Err(WireError::Protocol(format!("the node gave no {what}"))),
    }
}

/// The time limit of a call that moves a whole service (`GetService`, and a quote that
/// carries the service). A service can be large, and a phone can be slow.
pub const SERVICE_TRANSFER_TIMEOUT: Duration = Duration::from_secs(3600);

/// `GetService`: the service with the id `service_id`, as the Buffers of the answer:
/// the hashes (index 4), the Metadata (5) and the Service (6) with its blocks. These are
/// the indices of `StartService`, so the Buffers can go to another node as they are.
/// A node that does not have the service answers nothing.
pub async fn get_service_raw<T: Transport>(
    transport: &T,
    client_id: &str,
    service_id: [u8; 32],
) -> Result<crate::transport::Buffers, WireError> {
    let hash = Hash {
        r#type: SHA3_256_TYPE.to_vec(),
        value: service_id.to_vec(),
    };
    let client = Client {
        client_id: client_id.to_string(),
        ..Default::default()
    };
    let parts = vec![
        Part::new(2, client.encode_to_vec()),
        Part::new(1, hash.encode_to_vec()),
    ];
    transport
        .call_raw("GetService", parts, SERVICE_TRANSFER_TIMEOUT)
        .await
}

/// [`get_service_raw`], with a way to ask the node to skip a block: for a reader that
/// describes the service and does not need the filesystem of its container.
pub async fn get_service_skippable<T: Transport>(
    transport: &T,
    client_id: &str,
    service_id: [u8; 32],
) -> Result<crate::transport::RawAnswer, WireError> {
    let hash = Hash {
        r#type: SHA3_256_TYPE.to_vec(),
        value: service_id.to_vec(),
    };
    let client = Client {
        client_id: client_id.to_string(),
        ..Default::default()
    };
    let parts = vec![
        Part::new(2, client.encode_to_vec()),
        Part::new(1, hash.encode_to_vec()),
    ];
    transport
        .call_raw_skippable("GetService", parts, SERVICE_TRANSFER_TIMEOUT)
        .await
}

/// `GetServiceEstimatedCost` with the service: the request parts, then `service` (the
/// Buffers of a service with the `StartService` indices 4, 5 and 6). The node stores the
/// service, so later calls need only its hash. If `service` fails, the node refuses the
/// request and the error is [`WireError::Relay`].
///
/// A node that already has the service answers after the hash, and the transport then
/// stops sending the service ([`Transport::call_with_service`]). A node that has only some
/// of its blocks can ask for them to be skipped: wrap `service` with [`crate::Skips::wrap`]
/// to stop them. Wrap `service` in a [`crate::SendCounter`] to know how much of it went,
/// after that wrap.
pub async fn get_service_estimated_cost_with_service<T: Transport>(
    transport: &T,
    peer_id: &str,
    request: &ServiceRequest,
    service: crate::transport::Buffers,
    skips: &crate::Skips,
) -> Result<SignedOffer, WireError> {
    let answer = transport
        .call_with_service(
            "GetServiceEstimatedCost",
            request.parts()?,
            service,
            &[1],
            SERVICE_TRANSFER_TIMEOUT,
            skips,
        )
        .await?;
    read_offer(find(&answer, 1, "the Signed EstimatedCost")?, peer_id)
}

/// `GetServiceEstimatedCost`: the offer of this node to run the service. The node signs it, and
/// the signature is checked against `peer_id`, the node of the connection.
pub async fn get_service_estimated_cost<T: Transport>(
    transport: &T,
    peer_id: &str,
    request: &ServiceRequest,
) -> Result<SignedOffer, WireError> {
    let answer = transport
        .call_with_timeout("GetServiceEstimatedCost", request.parts()?, &[1], SETTINGS_TIMEOUT)
        .await?;
    read_offer(find(&answer, 1, "the Signed EstimatedCost")?, peer_id)
}

/// An offer that its node signed, with the `Signed` as the node sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct SignedOffer {
    /// The offer.
    pub offer: EstimatedCost,
    /// The `Signed` that held it. Send it back in `Configuration.offer` to start with the costs,
    /// the conditions and the promises of the offer, and keep it: if the node applies a promise
    /// against the caller, it is evidence against the node.
    pub signed: Signed,
}

fn read_offer(signed: Signed, peer_id: &str) -> Result<SignedOffer, WireError> {
    let offer = crate::offer::verify_flat(&signed, peer_id)
        .map_err(|e| signed_error("the offer of the node", e))?;
    Ok(SignedOffer { offer, signed })
}

/// `StartService`: start the service. The node charges the cost to the client. The
/// answer has the instance token: keep it, it is the only way to stop the instance.
pub async fn start_service<T: Transport>(
    transport: &T,
    request: &ServiceRequest,
) -> Result<ServiceInstance, WireError> {
    let answer = transport
        .call_with_timeout("StartService", request.parts()?, &[1], START_TIMEOUT)
        .await?;
    let mut instance: ServiceInstance = find(&answer, 1, "ServiceInstance")?;
    if instance.token.is_empty() {
        return Err(WireError::Protocol(
            "the node gave an instance with no token".to_string(),
        ));
    }
    // A formal that cannot be read does not stop a start that the node has charged.
    let bibliography = std::mem::take(&mut instance.bibliography);
    if let Some(addresses) = &mut instance.instance {
        crate::flat::instance(addresses, &bibliography);
    }
    Ok(instance)
}

fn token_part(token: &str) -> Vec<Part> {
    let message = TokenMessage {
        token: token.to_string(),
    };
    vec![Part::new(1, message.encode_to_vec())]
}

/// The time limit of `StopService`. The node answers only when the instance is stopped: it can
/// wait for the end of the stop notice of the service (`STOP_GRACE_SECONDS` of nodo, 15 seconds by
/// default, set by the operator) and then for the VM.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(120);

/// `StopService`: stop the instance. The node gives the unused balance of the instance
/// back to the client and answers with that amount. The call has the `Client` (index 2)
/// and then the instance token (index 1): the node accepts it only from the client that
/// started the instance.
///
/// A receiver drops an all-default message (it has no bytes), so no part means a
/// refund of 0.
pub async fn stop_service<T: Transport>(
    transport: &T,
    token: &str,
    client_id: &str,
) -> Result<Refund, WireError> {
    let mut parts = vec![client_part(2, client_id)];
    parts.extend(token_part(token));
    let answer = transport
        .call_with_timeout("StopService", parts, &[1], STOP_TIMEOUT)
        .await?;
    match answer.iter().find(|p| p.index == 1) {
        Some(part) => decode(part, "the Refund"),
        None => Ok(Refund::default()),
    }
}

/// `GetMetrics`: the state of an instance now (`token` = instance token): its resources, its
/// balance, its attached devices, whether it is hibernated, and its `Instance`. No part means an
/// empty state, as in [`stop_service`]. The balance of a client is [`get_client_metrics`].
pub async fn get_metrics<T: Transport>(
    transport: &T,
    token: &str,
) -> Result<InstanceState, WireError> {
    let answer = transport
        .call_with_timeout("GetMetrics", token_part(token), &[1], RESOURCES_TIMEOUT)
        .await?;
    let mut state: InstanceState = match answer.iter().find(|p| p.index == 1) {
        Some(part) => decode(part, "the InstanceState")?,
        None => InstanceState::default(),
    };
    crate::flat::instance_state(&mut state);
    Ok(state)
}

/// `GetClientMetrics`: send the `Client` (index 1), get the balance of the client as an `Amount`
/// (1). It is free, and the node does not give it with an instance token. No part means a balance
/// of 0.
pub async fn get_client_metrics<T: Transport>(
    transport: &T,
    client_id: &str,
) -> Result<Amount, WireError> {
    let answer = transport
        .call("GetClientMetrics", vec![client_part(1, client_id)], &[1])
        .await?;
    match answer.iter().find(|p| p.index == 1) {
        Some(part) => decode(part, "the Amount"),
        None => Ok(Amount::default()),
    }
}

/// `ModifyDeposit`: move `difference_mu` MU from the parent of the instance (the client
/// that started it) to the instance of the token `token`; a negative `difference_mu`
/// moves MU from the instance back to the parent. The call has the
/// `Client` (index 2), which must be that parent when the parent is a client, and then the
/// `ModifyDepositInput` (index 1). The node moves nothing if the parent has less, or the instance has less
/// than it gives back: then the `Ack` has `accepted` false and `reason` says why. Nothing goes on
/// a ledger: this moves credit that the client already has on the node.
///
/// A receiver drops an all-default message (it has no bytes), so no part means an `Ack` with
/// `accepted` false and no reason.
pub async fn modify_deposit<T: Transport>(
    transport: &T,
    token: &str,
    client_id: &str,
    difference_mu: i128,
) -> Result<Ack, WireError> {
    let input = ModifyDepositInput {
        difference: Some(Amount {
            n: difference_mu.to_string(),
        }),
        service_token: token.to_string(),
    };
    let answer = transport
        .call(
            "ModifyDeposit",
            vec![
                client_part(2, client_id),
                Part::new(1, input.encode_to_vec()),
            ],
            &[1],
        )
        .await?;
    match answer.iter().find(|p| p.index == 1) {
        Some(part) => decode(part, "the Ack"),
        None => Ok(Ack::default()),
    }
}

/// What `ModifyServiceSystemResources` changes (`ModifyServiceSystemResourcesInput`, without the
/// token). A field that is not set keeps the value of the node.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResourceChange {
    /// The new resources of the instance, as quantities (formals of resources only).
    pub resources: Vec<Quantity>,
    /// Devices to attach, detach or resize.
    pub devices: Option<DeviceChange>,
    /// `Some(true)` hibernates the instance, `Some(false)` wakes it, `None` changes neither.
    pub hibernated: Option<bool>,
}

/// `ModifyServiceSystemResources`: change the resources of the instance of the token
/// `token`, or read them. The call has the `Client` (index 2), which must be the
/// parent of the instance when the parent is a client, and then the
/// `ModifyServiceSystemResourcesInput` (index 1) with `service_token` set. The answer (1) is the `InstanceState` after the call.
///
/// With an empty `change` the request changes nothing and the answer holds the current state.
/// The node takes its fee from the balance of the instance, not from the client.
///
/// Each message has its own `bibliography` (nodo#784). The caller gives and gets flat formals
/// ([`crate::flat`]).
///
/// A receiver drops an all-default message (it has no bytes), so no part means an empty state.
pub async fn modify_system_resources<T: Transport>(
    transport: &T,
    token: &str,
    client_id: &str,
    change: ResourceChange,
) -> Result<InstanceState, WireError> {
    let input = resources_input(token, change)?;
    let answer = transport
        .call_with_timeout(
            "ModifyServiceSystemResources",
            vec![
                client_part(2, client_id),
                Part::new(1, input.encode_to_vec()),
            ],
            &[1],
            RESOURCES_TIMEOUT,
        )
        .await?;
    let mut state: InstanceState = match answer.iter().find(|p| p.index == 1) {
        Some(part) => decode(part, "the InstanceState")?,
        None => InstanceState::default(),
    };
    crate::flat::instance_state(&mut state);
    Ok(state)
}

/// The request of [`modify_system_resources`]: one bibliography serves the resources and the devices.
fn resources_input(token: &str, change: ResourceChange) -> Result<ModifyServiceSystemResourcesInput, WireError> {
    let mut input = ModifyServiceSystemResourcesInput {
        resources: change.resources,
        service_token: token.to_string(),
        devices: change.devices,
        hibernated: change.hibernated,
        // The app does not change the size of a share: each one keeps its size.
        shares: Vec::new(),
        bibliography: Vec::new(),
    };
    let mut quantities: Vec<_> = input.resources.iter_mut().collect();
    if let Some(devices) = &mut input.devices {
        quantities.extend(devices.attach.iter_mut().flat_map(|a| a.resources.iter_mut()));
        quantities.extend(devices.resize.iter_mut().flat_map(|r| r.resources.iter_mut()));
    }
    let mut places: Vec<_> = quantities.into_iter().filter_map(|q| q.descriptor.as_mut()).map(|d| &mut d.parts).collect();
    input.bibliography = crate::flat::write_bibliography(&mut places)
        .map_err(|e| WireError::Protocol(format!("the resources of the request: {e}")))?;
    Ok(input)
}

fn client_part(index: i32, client_id: &str) -> Part {
    let client = Client {
        client_id: client_id.to_string(),
        ..Default::default()
    };
    Part::new(index, client.encode_to_vec())
}

/// `GenerateDepositToken`: send the `Client` (index 1), get a `TokenMessage` (1) with a
/// new deposit token.
///
/// The node only writes the token in its database, as `pending` for this client
/// (`nodo:src/payment_system/payment_process.py`, `generate_deposit_token`). Nothing
/// goes on a ledger. The token is the text of a UUID4 with hyphens, and it expires
/// after one hour (`DEPOSIT_TOKEN_TTL`).
pub async fn generate_deposit_token<T: Transport>(
    transport: &T,
    client_id: &str,
) -> Result<String, WireError> {
    let answer = transport
        .call(
            "GenerateDepositToken",
            vec![client_part(1, client_id)],
            &[1],
        )
        .await?;
    let message: TokenMessage = find(&answer, 1, "TokenMessage")?;
    if message.token.is_empty() {
        return Err(WireError::Protocol(
            "the node gave an empty deposit token".to_string(),
        ));
    }
    Ok(message.token)
}

/// `Payable`: send the `Client` (index 2) and then the `Payment` (index 1). The node accepts the
/// payment with an OK status and an empty answer (index 1 is `buffer.Empty`). It refuses
/// it with an error status.
///
/// The node makes one check per deposit token: after it, the token is `payed` or
/// `rejected` (`nodo:src/payment_system/payment_process.py`, `validate_payment_process`).
/// Call it only when the payment is visible to the node.
pub async fn payable<T: Transport>(
    transport: &T,
    client_id: &str,
    payment: &Payment,
) -> Result<(), WireError> {
    let parts = vec![
        client_part(2, client_id),
        Part::new(1, payment.encode_to_vec()),
    ];
    transport.call("Payable", parts, &[1]).await?;
    Ok(())
}

/// `GetBalanceStatement`: read the signed movements of an account, or, with
/// `request.instance_ref`, of a descendant of the instance of `request.token`
/// (`docs/celaut/descendants.md`).
///
/// A read costs MU and writes a `statement_query` movement on the node, so the caller
/// must pass `max_mu`: the most that the user agreed to pay. The call sends nothing and
/// gives [`StatementError::OverBudget`] when [`StatementRequest::max_mu_needed`] is more
/// than `max_mu`. The caller must show that maximum to the user and get a new
/// confirmation for each read. The call never repeats a read.
///
/// `peer_id` is the identity that the TLS connection proved ([`crate::Connection::peer_id`]):
/// the node must have signed the statement. `rates` are the rates of that node
/// ([`Rates::from_peer`]). `kept` is the head of an earlier read of the same descendant
/// on the same node, if the caller has one.
///
/// `now` is the time of the app in Unix seconds. The statement must be dated near it.
/// With an empty `request.token` and no `instance_ref`, the answer must be for the account
/// of `client_id`.
///
/// The answer is checked as [`statement::verify`] says. An answer from a node that
/// ignores `instance_ref` is [`StatementError::NoDescendants`].
#[allow(clippy::too_many_arguments)]
pub async fn get_balance_statement<T: Transport>(
    transport: &T,
    peer_id: &str,
    client_id: &str,
    request: &StatementRequest,
    rates: &Rates,
    max_mu: u128,
    kept: Option<&KeptHead>,
    now: i64,
) -> Result<VerifiedStatement, StatementError> {
    request.check()?;
    let needed = request.max_mu_needed(rates);
    if needed > max_mu {
        return Err(StatementError::OverBudget {
            needed,
            max: max_mu,
        });
    }
    let parts = vec![
        client_part(2, client_id),
        Part::new(1, request.to_proto()?.encode_to_vec()),
    ];
    let answer = transport.call_with_timeout("GetBalanceStatement", parts, &[1], SETTINGS_TIMEOUT).await?;
    let signed: Signed = find(&answer, 1, "the Signed BalanceStatement")?;
    if request.token.is_empty() && request.instance_ref.is_empty() {
        // The account of the client: the app knows the client_id, and so the account_ref, with the
        // hash type that the node chose.
        let statement = statement::read_signed(&signed, peer_id).map_err(|e| {
            StatementError::Invalid(format!("the statement of the node: {e}"))
        })?;
        let expected = statement
            .account_ref
            .as_ref()
            .and_then(|a| statement::account_ref_with(client_id, &a.r#type));
        if expected.is_none() || statement.account_ref != expected {
            return Err(StatementError::Invalid(
                "the account of the answer is not the account that was asked for".into(),
            ));
        }
    }
    statement::verify(request, peer_id, signed, kept, now)
}
