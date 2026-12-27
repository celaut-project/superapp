//! One node and one client id on it (milestone M2).
//!
//! A [`NodeSession`] makes the client id once ([`crate::obtain_client_id`]), checks the
//! advertisement of the node with it, and keeps both. The node gives a new client its
//! free credit (`free_tier.CREDIT_MU_PER_NEW_CLIENT`), so each new session starts with
//! that balance.

use celaut_balancer::quantities::{read_resources, resource_quantities, Sysresources};
use celaut_balancer::known::is_protocol;
use celaut_balancer::{amount, erg_rate};
use celaut_proto::celaut::chat::{ChatAck, ChatThread};
use celaut_proto::celaut::service::Api;
use celaut_proto::celaut::{Configuration, EstimatedCost, Instance, Payment, Signed};
use celaut_proto::celaut::{Descriptor, Layer};
use celaut_wire::gateway::{
    generate_deposit_token, get_client_metrics, get_metrics, get_service_estimated_cost,
    get_service_estimated_cost_with_service, get_service_raw, get_service_skippable,
    modify_deposit, modify_system_resources, payable, start_service, stop_service, ServiceRequest,
};
use celaut_wire::{ReceiptSink, Transport, TunnelOpener, WireError};

use celaut_wire::statement::VerifiedStatement;

use crate::deposit::{check_deposit_token, BtcPayment, ErgPayment};
use crate::descendants::{
    self, quote_read, read_statement, DescendantError, DescendantRecord, ReadQuote,
};
use crate::spending;
use crate::{
    fetch_node_info_as, obtain_client_id, ClientError, NodeInfo, PeerStore, ResourcesError,
};

/// A service instance that this client started.
#[derive(Debug, Clone, PartialEq)]
pub struct StartedInstance {
    /// The instance token. It is a bearer secret: whoever has it can stop the
    /// instance and use its balance.
    pub token: String,
    /// The ports of the instance and their addresses.
    pub instance: Instance,
    /// The `Signed` start receipt of the node (nodo#419), if it gave one. Not checked
    /// here: see [`crate::receipts::check_start`].
    pub receipt: Option<Signed>,
    /// The salt of the digest of the variables in the start receipt
    /// (`ServiceInstance.envs_salt`): [`crate::receipts::check_start`] needs it.
    pub envs_salt: Vec<u8>,
}

impl StartedInstance {
    /// The internal ports of the instance (`Instance.uri_slot[].internal_port`), the
    /// slots that `ServiceTunnel` accepts.
    pub fn slots(&self) -> Vec<u16> {
        self.instance
            .uri_slot
            .iter()
            .filter_map(|s| u16::try_from(s.internal_port).ok())
            .collect()
    }

    /// The slots that follow the chat convention (`docs/celaut/chat.md`, section 3), in
    /// the order of `Service.Api`. The client uses the first one.
    pub fn chat_slots(&self) -> Vec<u16> {
        chat_slots(&self.instance)
    }

    /// The slots that follow the cards interface (`docs/celaut/cards.md`, section 3), in
    /// the order of `Service.Api`.
    pub fn cards_slots(&self) -> Vec<u16> {
        cards_slots(&self.instance)
    }

    /// The slots that follow the reels interface (`docs/celaut/reels.md`), in the order of
    /// `Service.Api`.
    pub fn reels_slots(&self) -> Vec<u16> {
        reels_slots(&self.instance)
    }

    /// The slots that a browser can open (see [`web_slots`]), in the order of `Service.Api`.
    pub fn web_slots(&self) -> Vec<u16> {
        web_slots(&self.instance)
    }
}

/// The resources of an instance that the node answered after a change or a read of
/// `ModifyServiceSystemResources`, and the balance of the instance.
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceChange {
    /// The resources in the answer. After a hibernation, the node sends 0 for the CPU and
    /// the RAM: they are not the resources that the instance had. After a wake, they
    /// are the resources that the instance has now.
    pub sysreq: Sysresources,
    /// The balance of the instance in MU, after the fee of the call.
    pub balance_mu: u128,
}

/// The first of `cpu_quota`, `cpu_period` and `mem_limit` that is not set or is 0.
fn first_unset(sysreq: &Sysresources) -> Option<&'static str> {
    [
        ("cpu_quota", sysreq.cpu_quota),
        ("cpu_period", sysreq.cpu_period),
        ("mem_limit", sysreq.mem_limit),
    ]
    .into_iter()
    .find(|(_, value)| value.is_none_or(|v| v == 0))
    .map(|(name, _)| name)
}

/// nodo `transport_stack.layer_paths` (at most 256 paths of 32 layers): each path of the
/// tree `layers` from a root to a top. Kept are the paths whose root is the protocol `tcp`,
/// without the root: the protocols above it, bottom to top. nodo builds
/// the tree of a `service.json` stack as one such path (`layers_of_stack`).
fn tcp_paths(layers: &[Layer]) -> Vec<Vec<&Descriptor>> {
    fn walk<'a>(
        layer: &'a Layer,
        mut path: Vec<&'a Descriptor>,
        out: &mut Vec<Vec<&'a Descriptor>>,
    ) {
        if out.len() >= 256 {
            return;
        }
        path.push(layer.protocol.as_ref().unwrap_or(&EMPTY));
        if layer.above.is_empty() || path.len() >= 32 {
            out.push(path);
            return;
        }
        for child in &layer.above {
            walk(child, path.clone(), out);
        }
    }
    static EMPTY: Descriptor = Descriptor { parts: Vec::new() };
    let mut out = Vec::new();
    for root in layers {
        walk(root, Vec::new(), &mut out);
    }
    out.into_iter()
        .filter(|path| is_protocol(path[0], "tcp"))
        .map(|path| path[1..].to_vec())
        .collect()
}

/// The protocols of the chat slot, from bottom to top: `http2`, `grpc`, `chat`.
const CHAT_STACK: [&str; 3] = ["http2", "grpc", "chat"];

/// The ports of `api` that follow the chat convention: a slot with the transport `tcp`,
/// and a protocol stack that has `http2`, above it `grpc`, and above it `chat` (the stack
/// is written bottom to top), in the order of the interface (`docs/celaut/chat.md`,
/// section 3). A slot with the stack `http`, `chat` does not count. The reachability of a
/// port is not checked here: for a service that is not running, there is no instance yet.
pub fn api_chat_ports(api: &Api) -> Vec<u16> {
    api_stack_ports(api, &CHAT_STACK)
}

/// The protocols of the cards slot, from bottom to top: `http2`, `grpc`, `cards`.
const CARDS_STACK: [&str; 3] = ["http2", "grpc", "cards"];

/// The ports of `api` that follow the cards interface (`docs/celaut/cards.md`, section
/// 3): as [`api_chat_ports`], with `cards` in place of `chat`.
pub fn api_cards_ports(api: &Api) -> Vec<u16> {
    api_stack_ports(api, &CARDS_STACK)
}

/// The protocols of the reels slot, from bottom to top: `http2`, `grpc`, `reels`.
const REELS_STACK: [&str; 3] = ["http2", "grpc", "reels"];

/// The ports of `api` that follow the reels interface (`docs/celaut/reels.md`): as
/// [`api_chat_ports`], with `reels` in place of `chat`.
pub fn api_reels_ports(api: &Api) -> Vec<u16> {
    api_stack_ports(api, &REELS_STACK)
}

/// The `tcp` ports of `api` whose protocol stack has the protocols of `stack`, in that order
/// from bottom to top, in the order of the interface, each port once.
fn api_stack_ports(api: &Api, stack: &[&str]) -> Vec<u16> {
    let mut found = Vec::new();
    for slot in &api.slot {
        let follows = tcp_paths(&slot.protocol).iter().any(|path| {
            let mut wanted = stack.iter().peekable();
            for p in path {
                if wanted.peek().is_some_and(|name| is_protocol(p, name)) {
                    wanted.next();
                }
            }
            wanted.peek().is_none()
        });
        let Ok(port) = u16::try_from(slot.port) else {
            continue;
        };
        if follows && !found.contains(&port) {
            found.push(port);
        }
    }
    found
}

/// The slots of `instance` that follow the chat convention (see [`api_chat_ports`]). A
/// slot counts only if the instance has that port, because `ServiceTunnel` accepts only
/// the ports of the instance.
pub fn chat_slots(instance: &Instance) -> Vec<u16> {
    let Some(api) = instance.api.as_ref() else {
        return Vec::new();
    };
    on_instance(instance, api_chat_ports(api))
}

/// The slots of `instance` that follow the cards interface (see [`api_cards_ports`]). As
/// for the chat, a slot counts only if the instance has that port.
pub fn cards_slots(instance: &Instance) -> Vec<u16> {
    let Some(api) = instance.api.as_ref() else {
        return Vec::new();
    };
    on_instance(instance, api_cards_ports(api))
}

/// The slots of `instance` that follow the reels interface (see [`api_reels_ports`]). As
/// for the chat, a slot counts only if the instance has that port.
pub fn reels_slots(instance: &Instance) -> Vec<u16> {
    let Some(api) = instance.api.as_ref() else {
        return Vec::new();
    };
    on_instance(instance, api_reels_ports(api))
}

/// The `ports` that the instance has in `Instance.uri_slot`.
fn on_instance(instance: &Instance, ports: Vec<u16>) -> Vec<u16> {
    ports
        .into_iter()
        .filter(|port| {
            instance
                .uri_slot
                .iter()
                .any(|u| u16::try_from(u.internal_port) == Ok(*port))
        })
        .collect()
}

/// The ports of `api` that a browser can open: a slot with the transport `tcp` and a
/// protocol `http` in its stack, and no `chat` protocol (a service of the chat convention
/// has its own screen, and an old revision of it speaks JSON, not pages). Another
/// protocol above `http` that a browser does not speak (`grpc`, `http2`) does not count.
pub fn api_web_ports(api: &Api) -> Vec<u16> {
    let mut found = Vec::new();
    for slot in &api.slot {
        let paths = tcp_paths(&slot.protocol);
        let web = paths
            .iter()
            .any(|path| path.iter().any(|p| is_protocol(p, "http")))
            && !paths
                .iter()
                .flatten()
                .any(|p| is_protocol(p, "chat") || is_protocol(p, "grpc"));
        let Ok(port) = u16::try_from(slot.port) else {
            continue;
        };
        if web && !found.contains(&port) {
            found.push(port);
        }
    }
    found
}

/// The slots of `instance` that a browser can open (see [`api_web_ports`]). As for the
/// chat, a slot counts only if the instance has that port.
pub fn web_slots(instance: &Instance) -> Vec<u16> {
    let Some(api) = instance.api.as_ref() else {
        return Vec::new();
    };
    on_instance(instance, api_web_ports(api))
}

/// A client on one node.
#[derive(Debug)]
pub struct NodeSession<T: Transport> {
    transport: T,
    client_id: String,
    info: NodeInfo,
}

impl<T: Transport> NodeSession<T> {
    /// Make a client id on the node and check its advertisement. `peer_id` is the
    /// identity that the TLS certificate proved.
    pub async fn open(
        transport: T,
        peer_id: &str,
        store: &dyn PeerStore,
    ) -> Result<Self, ClientError> {
        let client_id = obtain_client_id(&transport).await?;
        let info = fetch_node_info_as(&transport, &client_id, peer_id, store).await?;
        Ok(NodeSession {
            transport,
            client_id,
            info,
        })
    }

    /// A session with the client id that the app already has on the node, so that its
    /// balance on the node stays usable. The advertisement is checked as in
    /// [`NodeSession::open`].
    pub async fn resume(
        transport: T,
        peer_id: &str,
        client_id: String,
        store: &dyn PeerStore,
    ) -> Result<Self, ClientError> {
        let info = fetch_node_info_as(&transport, &client_id, peer_id, store).await?;
        Ok(NodeSession {
            transport,
            client_id,
            info,
        })
    }

    /// The identity of the node.
    pub fn peer_id(&self) -> &str {
        &self.info.peer_id
    }

    /// The checked advertisement of the node.
    pub fn info(&self) -> &NodeInfo {
        &self.info
    }

    /// The client id on this node. A bearer secret, as an instance token.
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// The conditions that the node announces now (`Peer.conditions`: the schedule of nodo
    /// c2a61f6f is the condition `schedule`, `terms.read_schedule`), read again with
    /// `GetPeerInfo` and checked against the identity of the node (`peer::open_peer`): the
    /// conditions of [`Self::info`] are the ones of the connection, and a node can change its
    /// schedule while the connection lives.
    pub async fn fresh_conditions(&self) -> Result<Vec<celaut_proto::celaut::Policy>, ClientError> {
        let signed =
            crate::peer::get_signed_peer(&self.transport, &self.info.peer_id, &self.client_id)
                .await?;
        Ok(signed.peer.conditions)
    }

    /// The transport to the node.
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// The MU per nanoERG of the node, if it gives a rate for ERG.
    pub fn mu_per_nano_erg(&self) -> Option<u128> {
        erg_rate(&self.info.peer).ok()
    }

    /// The request for a service, with the guard of a light client (no delegation).
    pub fn request(&self, service_id: [u8; 32], configuration: Configuration) -> ServiceRequest {
        ServiceRequest {
            client_id: self.client_id.clone(),
            service_id,
            configuration,
        }
    }

    /// `GetServiceEstimatedCost`.
    pub async fn quote(
        &self,
        service_id: [u8; 32],
        configuration: Configuration,
    ) -> Result<EstimatedCost, ClientError> {
        let request = self.request(service_id, configuration);
        // TODO(phase3): keep the `Signed` offer for `Configuration.offer` of the start.
        Ok(
            get_service_estimated_cost(&self.transport, &self.info.peer_id, &request)
                .await?
                .offer,
        )
    }

    /// `GetService`: the Buffers of the service, as the node sends them, for another
    /// node (`crate::package`). A node that does not have the service gives nothing.
    pub async fn get_service(
        &self,
        service_id: [u8; 32],
    ) -> Result<celaut_wire::Buffers, ClientError> {
        Ok(get_service_raw(&self.transport, &self.client_id, service_id).await?)
    }

    /// `GetService` for a reader that describes the service and does not need its
    /// filesystem: the Buffers, and a way to ask the node to skip the block that holds it
    /// (`crate::service_info`). Not for a transfer to another node, which needs it all.
    pub async fn get_service_skippable(
        &self,
        service_id: [u8; 32],
    ) -> Result<celaut_wire::RawAnswer, ClientError> {
        Ok(get_service_skippable(&self.transport, &self.client_id, service_id).await?)
    }

    /// `GetServiceEstimatedCost` with the service: the node stores `service`, and gives
    /// the price. After it, the node has the service, and the other calls need only its
    /// hash. `skips` takes the blocks that the node says it holds: wrap `service` with
    /// [`celaut_wire::Skips::wrap`] to stop them.
    pub async fn quote_with_service(
        &self,
        service_id: [u8; 32],
        configuration: Configuration,
        service: celaut_wire::Buffers,
        skips: &celaut_wire::Skips,
    ) -> Result<EstimatedCost, ClientError> {
        let request = self.request(service_id, configuration);
        // TODO(phase3): keep the `Signed` offer for `Configuration.offer` of the start.
        let peer_id = &self.info.peer_id;
        Ok(get_service_estimated_cost_with_service(
            &self.transport,
            peer_id,
            &request,
            service,
            skips,
        )
        .await?
        .offer)
    }

    /// `StartService`. The node charges the cost to the balance of this client.
    pub async fn start(
        &self,
        service_id: [u8; 32],
        configuration: Configuration,
    ) -> Result<StartedInstance, ClientError> {
        let request = self.request(service_id, configuration);
        let answer = start_service(&self.transport, &request).await?;
        Ok(StartedInstance {
            token: answer.token,
            instance: answer.instance.unwrap_or_default(),
            receipt: answer.receipt,
            envs_salt: answer.envs_salt,
        })
    }

    /// `StopService`. Gives the refund in MU of the node: the unused balance of the
    /// instance, which goes back to this client.
    pub async fn stop(&self, token: &str) -> Result<u128, ClientError> {
        let refund = stop_service(&self.transport, token, &self.client_id).await?;
        Ok(amount(refund.amount.as_ref())?)
    }

    /// `ModifyServiceSystemResources` with no change: read the resources that the instance
    /// has now (`cpu_quota`, `cpu_period`, `mem_limit`, `disk_space`) and its balance.
    /// The node has no free read. This call costs the instance one fee for a change of
    /// resources, and it changes nothing. Call it just before [`Self::hibernate`], and
    /// store the result: these are the resources that [`Self::wake`] must send.
    ///
    /// An error if `cpu_quota`, `cpu_period` or `mem_limit` is 0 or not set: the
    /// instance is hibernated (by this client or by itself), and there is nothing to store
    /// ([`ResourcesError::NotReadable`]). Do not use the launch resources of
    /// `StartService` in place of this read: the instance may have a different size now.
    pub async fn current_resources(&self, token: &str) -> Result<ResourceChange, ClientError> {
        let change = self.change_resources(token, Default::default()).await?;
        if let Some(field) = first_unset(&change.sysreq) {
            return Err(ResourcesError::NotReadable(field).into());
        }
        Ok(change)
    }

    /// Hibernate the instance: `ModifyServiceSystemResources` with `cpu_quota` and
    /// `mem_limit` at 0. After it the instance costs its disk only. The node sends the
    /// answer before it stops the VM, and the answer has no resources of before: read
    /// them with [`Self::current_resources`] and store them first. The instance pays the
    /// fee. The node refuses an instance with a shared filesystem or one that it cannot
    /// start again from its own disk ([`crate::ResourceRefusal`]).
    pub async fn hibernate(&self, token: &str) -> Result<ResourceChange, ClientError> {
        // nodo c2a61f6f: `ModifyServiceSystemResourcesInput.hibernated` (gateway.py).
        let change = celaut_wire::gateway::ResourceChange {
            hibernated: Some(true),
            ..Default::default()
        };
        self.change_resources(token, change).await
    }

    /// Wake a hibernated instance with `resources`. `cpu_quota`, `cpu_period` and
    /// `mem_limit` must be set and above 0: the node keeps 0 for a field that is not set,
    /// and a wake with one field cannot work. If one is missing, this gives
    /// [`ResourcesError::WakeIncomplete`] and makes no call. Only these three fields go
    /// to the node, whatever else `resources` has. The wake runs the entrypoint again:
    /// the state of the process is lost, and the address and the ports stay. The answer
    /// has the resources that the instance has now. If the node has no room, the instance
    /// stays hibernated and the call is refunded ([`crate::ResourceRefusal::DoesNotFit`]).
    pub async fn wake(
        &self,
        token: &str,
        resources: &Sysresources,
    ) -> Result<ResourceChange, ClientError> {
        if let Some(field) = first_unset(resources) {
            return Err(ResourcesError::WakeIncomplete(field).into());
        }
        let request = Sysresources {
            cpu_quota: resources.cpu_quota,
            cpu_period: resources.cpu_period,
            mem_limit: resources.mem_limit,
            ..Default::default()
        };
        // nodo `quantities.resource_quantities`, with `hibernated` false (gateway.py).
        let change = celaut_wire::gateway::ResourceChange {
            resources: resource_quantities(&request),
            hibernated: Some(false),
            ..Default::default()
        };
        self.change_resources(token, change).await
    }

    async fn change_resources(
        &self,
        token: &str,
        change: celaut_wire::gateway::ResourceChange,
    ) -> Result<ResourceChange, ClientError> {
        let answer =
            modify_system_resources(&self.transport, token, &self.client_id, change).await?;
        // nodo `quantities.read_resources` of `InstanceState.resources`.
        let mut sysreq = Sysresources::default();
        read_resources(&answer.resources, "InstanceState.resources", &mut sysreq)
            .map_err(|e| ClientError::Protocol(e.0))?;
        Ok(ResourceChange {
            sysreq,
            balance_mu: amount(answer.balance.as_ref())?,
        })
    }

    /// `ModifyDeposit`: move `mu` MU of the credit of this client on the node to the
    /// instance `token`. Nothing goes on a ledger. An error if the node did not move it.
    pub async fn top_up(&self, token: &str, mu: u128) -> Result<(), ClientError> {
        let mu = i128::try_from(mu)
            .map_err(|_| ClientError::Protocol("the amount is too large".into()))?;
        self.move_deposit(token, mu).await
    }

    /// `ModifyDeposit` with a negative difference: move `mu` MU of the balance of the
    /// instance `token` back to the credit of this client on the node (issue #136). An
    /// error if the node did not move it, for example when the instance has less.
    pub async fn take_back(&self, token: &str, mu: u128) -> Result<(), ClientError> {
        let mu = i128::try_from(mu)
            .map_err(|_| ClientError::Protocol("the amount is too large".into()))?;
        self.move_deposit(token, -mu).await
    }

    async fn move_deposit(&self, token: &str, difference: i128) -> Result<(), ClientError> {
        let answer = modify_deposit(&self.transport, token, &self.client_id, difference).await?;
        if answer.accepted {
            Ok(())
        } else {
            Err(ClientError::Protocol(format!(
                "the node did not move the credit: {}",
                answer.reason
            )))
        }
    }

    /// `GetClientMetrics` for this client: its balance in MU of the node. A node that
    /// does not know the RPC is partially incompatible, and there is no fallback.
    pub async fn balance(&self) -> Result<u128, ClientError> {
        let metrics = get_client_metrics(&self.transport, &self.client_id)
            .await
            .map_err(missing_client_metrics)?;
        Ok(amount(Some(&metrics))?)
    }

    /// Send via celaut.chat.Chat; only UNIMPLEMENTED means unsupported.
    pub async fn support_send(&self, body: &str) -> Result<Option<ChatAck>, ClientError> {
        match self.transport.chat_send(&self.client_id, body).await {
            Ok(ack) => {
                if let Some(entry) = &ack.entry {
                    self.open_support_entry(entry.clone())?;
                } else if ack.stored {
                    return Err(ClientError::Protocol("stored chat acknowledgement has no signed entry".into()));
                }
                Ok(Some(ack))
            }
            Err(WireError::Call(reason)) if reason.starts_with("Unimplemented:") => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Full nodo chat_signature.open_entry check, including this session's client.
    pub fn open_support_entry(&self, signed: celaut_proto::celaut::Signed)
        -> Result<celaut_wire::chat::SignedEntry, ClientError> {
        let client_ref = celaut_wire::hash::blake2b_256_hex(
            format!("celaut-chat-client:{}", self.client_id).as_bytes());
        celaut_wire::chat::open_entry(signed, &client_ref, self.peer_id())
            .map_err(|e| ClientError::Protocol(e.to_string()))
    }

    /// GetThread via celaut.chat.Chat; no unverified entries reach the UI.
    pub async fn support_thread(&self, after_sequence: u64) -> Result<Option<ChatThread>, ClientError> {
        match self.transport.chat_thread(&self.client_id, after_sequence).await {
            Ok(thread) => {
                for entry in &thread.entries {
                    self.open_support_entry(entry.clone())?;
                }
                Ok(Some(thread))
            }
            Err(WireError::Call(reason)) if reason.starts_with("Unimplemented:") => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// `GetMetrics` for an instance: its balance in MU of the node.
    pub async fn instance_balance(&self, token: &str) -> Result<u128, ClientError> {
        let metrics = get_metrics(&self.transport, token).await?;
        Ok(amount(metrics.balance.as_ref())?)
    }

    /// The ERG payment contract of the node, from the checked advertisement.
    pub fn erg_payment(&self) -> Result<ErgPayment, ClientError> {
        let mut payment = ErgPayment::of(&self.info.peer)?;
        payment.wire = self.info.payment_wire.contract(payment.rate_index);
        Ok(payment)
    }

    /// The Bitcoin networks on which the node takes BTC, from the checked advertisement.
    pub fn btc_networks(&self) -> Vec<String> {
        BtcPayment::networks(&self.info.peer)
    }

    /// The BTC payment contract of the node on the Bitcoin network `network`, from the
    /// checked advertisement.
    pub fn btc_payment(&self, network: &str) -> Result<BtcPayment, ClientError> {
        let mut payment = BtcPayment::of(&self.info.peer, network)?;
        payment.wire = self.info.payment_wire.contract(payment.rate_index);
        Ok(payment)
    }

    /// `GenerateDepositToken` for this client. The node only writes the token in its
    /// database; nothing goes on a ledger. The token is checked before it is given,
    /// because the wallet writes it on the ledger.
    pub async fn deposit_token(&self) -> Result<String, ClientError> {
        let token = generate_deposit_token(&self.transport, &self.client_id).await?;
        check_deposit_token(&token)?;
        Ok(token)
    }

    /// `Payable` for this client. The node checks a deposit token once only: call it
    /// when the deposit box is visible on the explorer of the node.
    pub async fn payable(&self, payment: &Payment) -> Result<(), ClientError> {
        Ok(payable(&self.transport, &self.client_id, payment).await?)
    }
}

impl<T: Transport> NodeSession<T> {
    /// The quote for the next read of the statement of `record` on this node: the most MU
    /// that it can cost. It sends nothing. Show it to the user and read only after a yes.
    pub fn quote_statement(
        &self,
        record: &DescendantRecord,
        remaining_hops: u32,
    ) -> Result<ReadQuote, DescendantError> {
        quote_read(
            record,
            descendants::rates_of(&self.info.peer),
            remaining_hops,
        )
    }

    /// The quote for the streams of a tunnel to `record`: the most MU that one stream can
    /// cost to open. It sends nothing. Show it to the user and open the tunnel only after
    /// a yes ([`descendants::TunnelQuote::streams_for`]).
    pub fn quote_tunnel(
        &self,
        record: &DescendantRecord,
        remaining_hops: u32,
    ) -> Result<descendants::TunnelQuote, DescendantError> {
        descendants::quote_tunnel(record, &self.info.peer, remaining_hops)
    }

    /// Read one statement of `record` (`GetBalanceStatement` with `instance_ref`). This is
    /// one paid call: it never repeats, and the caller must ask the user for each read.
    /// `max_mu` is the budget that the user confirmed. If the maximum cost of `quote` is
    /// above it, nothing is sent ([`DescendantError::OverBudget`]).
    pub async fn read_statement(
        &self,
        record: &DescendantRecord,
        quote: &ReadQuote,
        max_mu: u128,
    ) -> Result<VerifiedStatement, DescendantError> {
        read_statement(
            &self.transport,
            &self.info.peer_id,
            &self.client_id,
            record,
            quote,
            max_mu,
            unix_now(),
        )
        .await
    }
}

/// The key of `Peer.rates` for the fee of `ModifyDeposit`, if a node ever charges it.
pub const MODIFY_DEPOSIT_FEE_KEY: &str = "modify_deposit_mu";

impl<T: Transport> NodeSession<T> {
    /// The quote for the next read of the account of this client: the most MU that it can
    /// cost (issue #136). It sends nothing.
    pub fn quote_client_statement(
        &self,
        tally: Option<&spending::Tally>,
    ) -> Result<spending::AccountRead, spending::SpendingError> {
        spending::quote_client_read(&self.info.peer, &self.client_id, tally)
    }

    /// The quote for the next read of the account of the instance `token`, running or
    /// stopped. It sends nothing.
    pub fn quote_instance_statement(
        &self,
        token: &str,
        tally: Option<&spending::Tally>,
    ) -> Result<spending::AccountRead, spending::SpendingError> {
        spending::quote_instance_read(&self.info.peer, token, tally)
    }

    /// [`NodeSession::quote_instance_statement`] from the movement after `rows_seq`: the
    /// cursor that the tally shares with the check of the descendants. It sends nothing.
    pub fn quote_instance_statement_after(
        &self,
        token: &str,
        rows_seq: u64,
    ) -> Result<spending::AccountRead, spending::SpendingError> {
        spending::quote_instance_read_after(&self.info.peer, token, rows_seq)
    }

    /// Read one statement of an account of the app and add it to `tally`. This is one paid
    /// call: the caller asks the user for each read, with the most MU of `quote`. Gives
    /// the tally after the read and the verified statement. `utc_offset_s` is the offset
    /// of the clock of the device, for the day of each movement.
    pub async fn read_account(
        &self,
        quote: &spending::AccountRead,
        tally: Option<&spending::Tally>,
        max_mu: u128,
        utc_offset_s: i32,
    ) -> Result<(spending::Tally, VerifiedStatement), spending::SpendingError> {
        spending::read(
            &self.transport,
            &self.info.peer_id,
            &self.client_id,
            quote,
            tally,
            max_mu,
            unix_now(),
            utc_offset_s,
        )
        .await
    }

    /// The fee that the node advertises for a move of MU to or from an instance
    /// (`ModifyDeposit`), in MU: `modify_deposit_mu` in `Peer.rates` (Josemi, PR
    /// #148). `None` if the node advertises none: nodo charges nothing for it today.
    pub fn modify_deposit_fee(&self) -> Option<u128> {
        celaut_wire::statement::peer_rate(&self.info.peer, &[], MODIFY_DEPOSIT_FEE_KEY)
    }
}

impl<T: Transport + TunnelOpener> NodeSession<T> {
    /// Open a tunnel to port `slot` of the descendant `record`, through the token of the
    /// held instance (`DescendantTunnel`). The receipts go to `receipts`: use
    /// [`descendants::receipt_sink`] to keep them with the descendant. A node that does
    /// not know descendants ends the stream with `WireError::NoDescendants`. The call
    /// goes on the transport of the session, so with Tor on it uses the route of the app.
    ///
    /// `remaining_hops`, if given, is limited to [`descendants::MAX_REMAINING_HOPS`]. The
    /// tunnel costs the opening fee, and the app asks the user as for a normal tunnel.
    pub fn open_descendant_tunnel(
        &self,
        record: &DescendantRecord,
        slot: u16,
        remaining_hops: Option<u32>,
        receipts: Option<ReceiptSink>,
    ) -> Result<celaut_wire::Tunnel, DescendantError> {
        if record.depth == 0 {
            return Err(DescendantError::NotADescendant);
        }
        if record.peer_id != self.info.peer_id {
            return Err(DescendantError::OtherNode);
        }
        if let Some(hops) = remaining_hops {
            if hops == 0 || hops > descendants::MAX_REMAINING_HOPS {
                return Err(DescendantError::BadHops {
                    hops,
                    max: descendants::MAX_REMAINING_HOPS,
                });
            }
        }
        Ok(self.transport.open_descendant_tunnel(
            &record.parent_token,
            &record.instance_ref,
            slot,
            remaining_hops,
            receipts,
        ))
    }
}

/// The time of the app in Unix seconds, for the date check of a statement.
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// A service id from 64 hexadecimal characters.
pub fn parse_service_id(text: &str) -> Option<[u8; 32]> {
    let text = text.trim();
    if text.len() != 64 {
        return None;
    }
    let bytes = hex::decode(text.to_ascii_lowercase()).ok()?;
    bytes.try_into().ok()
}

#[cfg(test)]
mod chat_slot_tests {
    use super::*;
    use celaut_proto::celaut::instance::UriSlot;
    use celaut_proto::celaut::service::api::Slot;
    use celaut_proto::celaut::service::Api;

    /// The protocol of the file `protocols/address/<name>` of the contract, or the formal `name=<name>`.
    fn protocol(tags: &[&str]) -> Descriptor {
        let name = tags[0];
        let formal = celaut_balancer::known::formal(&format!("protocols/address/{name}"))
            .map_or_else(|| format!("name={name}").into_bytes(), <[u8]>::to_vec);
        Descriptor { parts: celaut_balancer::flat::from_authoring(&formal) }
    }

    /// nodo `transport_stack.layers_of_stack`: one path of layers, bottom to top.
    fn layers(stack: &[&[&str]]) -> Vec<Layer> {
        stack.iter().rev().fold(Vec::new(), |above, tags| {
            vec![Layer {
                protocol: Some(protocol(tags)),
                above,
            }]
        })
    }

    fn slot(port: u32, transport: &str, stack: &[&[&str]]) -> Slot {
        let root = [transport];
        let mut path: Vec<&[&str]> = vec![&root];
        path.extend_from_slice(stack);
        Slot {
            port,
            protocol: layers(&path),
            ..Default::default()
        }
    }

    /// An instance with these `Service.Api` slots, and every port in `uri_slot`.
    fn instance(slots: Vec<Slot>) -> Instance {
        let uri_slot = slots
            .iter()
            .map(|s| UriSlot {
                internal_port: s.port,
                uri: Vec::new(),
            })
            .collect();
        Instance {
            api: Some(Api {
                slot: slots,
                ..Default::default()
            }),
            uri_slot,
        }
    }

    #[test]
    fn tcp_http_is_a_web_slot() {
        let i = instance(vec![slot(80, "tcp", &[&["http"]])]);
        assert_eq!(web_slots(&i), vec![80]);
        assert!(chat_slots(&i).is_empty());
    }

    #[test]
    fn a_service_can_have_a_chat_slot_and_a_web_slot() {
        let i = instance(vec![
            slot(8080, "tcp", &[&["http2"], &["grpc"], &["chat"]]),
            slot(3000, "tcp", &[&["http"]]),
        ]);
        assert_eq!(chat_slots(&i), vec![8080]);
        assert_eq!(web_slots(&i), vec![3000]);
    }

    #[test]
    fn grpc_chat_and_udp_are_not_web_slots() {
        let grpc = instance(vec![slot(1, "tcp", &[&["http2"], &["grpc"]])]);
        let old_chat = instance(vec![slot(2, "tcp", &[&["http"], &["chat"]])]);
        let udp = instance(vec![slot(3, "udp", &[&["http"]])]);
        let absent = Instance {
            api: Some(Api {
                slot: vec![slot(4, "tcp", &[&["http"]])],
                ..Default::default()
            }),
            uri_slot: Vec::new(),
        };
        for i in [grpc, old_chat, udp, absent] {
            assert!(web_slots(&i).is_empty());
        }
    }

    #[test]
    fn http2_grpc_chat_is_a_chat_slot() {
        let i = instance(vec![slot(8080, "tcp", &[&["http2"], &["grpc"], &["chat"]])]);
        assert_eq!(chat_slots(&i), vec![8080]);
    }

    #[test]
    fn the_slots_keep_the_order_of_the_api_and_other_slots_are_left_out() {
        let i = instance(vec![
            slot(22, "tcp", &[&["ssh"]]),
            slot(
                9000,
                "tcp",
                &[&["http2", "h2c"], &["grpc", "proto"], &["chat", "text"]],
            ),
            slot(8080, "tcp", &[&["tls"], &["http2"], &["grpc"], &["chat"]]),
            slot(8081, "tcp", &[&["http2"], &["grpc"]]),
        ]);
        assert_eq!(chat_slots(&i), vec![9000, 8080]);
    }

    #[test]
    fn a_wrong_or_incomplete_stack_is_not_a_chat_slot() {
        let i = instance(vec![
            slot(1, "tcp", &[&["chat"], &["grpc"], &["http2"]]),
            slot(2, "tcp", &[&["chat"]]),
            slot(3, "tcp", &[&["grpc"], &["chat"]]),
            slot(4, "tcp", &[&["http"], &["chat"]]),
            slot(5, "tcp", &[&["http"], &["grpc"], &["chat"]]),
            slot(6, "tcp", &[&["http2"], &["chat"]]),
            slot(7, "tcp", &[&["http2"], &["chat"], &["grpc"]]),
        ]);
        assert!(chat_slots(&i).is_empty());
    }

    #[test]
    fn a_udp_slot_is_not_a_chat_slot() {
        let i = instance(vec![slot(8080, "udp", &[&["http2"], &["grpc"], &["chat"]])]);
        assert!(chat_slots(&i).is_empty());
        let mut no_transport = slot(8080, "tcp", &[&["http2"], &["grpc"], &["chat"]]);
        no_transport.protocol = layers(&[&["http2"], &["grpc"], &["chat"]]);
        assert!(chat_slots(&instance(vec![no_transport])).is_empty());
    }

    #[test]
    fn a_port_that_the_instance_does_not_have_is_left_out() {
        let mut i = instance(vec![slot(8080, "tcp", &[&["http2"], &["grpc"], &["chat"]])]);
        i.uri_slot.clear();
        assert!(chat_slots(&i).is_empty());
    }

    #[test]
    fn a_port_that_is_not_a_u16_is_left_out() {
        let i = instance(vec![
            slot(0x1_0000, "tcp", &[&["http2"], &["grpc"], &["chat"]]),
            slot(u32::MAX, "tcp", &[&["http2"], &["grpc"], &["chat"]]),
        ]);
        assert!(chat_slots(&i).is_empty());
    }

    #[test]
    fn a_repeated_port_counts_once() {
        let i = instance(vec![
            slot(8080, "tcp", &[&["http2"], &["grpc"], &["chat"]]),
            slot(8080, "tcp", &[&["http2"], &["grpc"], &["chat"]]),
        ]);
        assert_eq!(chat_slots(&i), vec![8080]);
    }

    #[test]
    fn an_instance_with_no_api_has_no_chat_slot() {
        let i = Instance {
            api: None,
            uri_slot: Vec::new(),
        };
        assert!(chat_slots(&i).is_empty());
    }

    #[test]
    fn started_instance_gives_its_chat_slots() {
        let started = StartedInstance {
            token: "t".into(),
            instance: instance(vec![slot(8080, "tcp", &[&["http2"], &["grpc"], &["chat"]])]),
            receipt: None,
            envs_salt: Vec::new(),
        };
        assert_eq!(started.chat_slots(), vec![8080]);
        assert_eq!(started.slots(), vec![8080]);
    }

    #[test]
    fn a_cards_slot_is_neither_a_chat_slot_nor_a_web_slot() {
        // docs/celaut/cards.md, section 3: the stack http2, grpc, cards.
        let started = StartedInstance {
            token: "t".into(),
            instance: instance(vec![
                slot(8080, "tcp", &[&["http2"], &["grpc"], &["chat"]]),
                slot(8081, "tcp", &[&["http2"], &["grpc"], &["cards"]]),
            ]),
            receipt: None,
            envs_salt: Vec::new(),
        };
        assert_eq!(started.cards_slots(), vec![8081]);
        assert_eq!(started.chat_slots(), vec![8080]);
        assert!(started.web_slots().is_empty());
        // Not on tcp, a stack in another order, or a port that the instance does not have.
        for (s, has_port) in [
            (slot(8081, "udp", &[&["http2"], &["grpc"], &["cards"]]), true),
            (slot(8081, "tcp", &[&["cards"], &["grpc"], &["http2"]]), true),
            (slot(8081, "tcp", &[&["http"], &["cards"]]), true),
            (slot(8081, "tcp", &[&["http2"], &["grpc"], &["cards"]]), false),
        ] {
            let mut i = instance(vec![s]);
            if !has_port {
                i.uri_slot.clear();
            }
            assert!(cards_slots(&i).is_empty());
        }
    }

    #[test]
    fn a_reels_slot_is_neither_a_cards_slot_nor_a_chat_slot() {
        // docs/celaut/reels.md: the stack http2, grpc, reels.
        let started = StartedInstance {
            token: "t".into(),
            instance: instance(vec![
                slot(8081, "tcp", &[&["http2"], &["grpc"], &["cards"]]),
                slot(8082, "tcp", &[&["http2"], &["grpc"], &["reels"]]),
            ]),
            receipt: None,
            envs_salt: Vec::new(),
        };
        assert_eq!(started.reels_slots(), vec![8082]);
        assert_eq!(started.cards_slots(), vec![8081]);
        assert!(started.chat_slots().is_empty());
        assert!(started.web_slots().is_empty());
        for (s, has_port) in [
            (slot(8082, "udp", &[&["http2"], &["grpc"], &["reels"]]), true),
            (slot(8082, "tcp", &[&["reels"], &["grpc"], &["http2"]]), true),
            (slot(8082, "tcp", &[&["http"], &["reels"]]), true),
            (slot(8082, "tcp", &[&["http2"], &["grpc"], &["reels"]]), false),
        ] {
            let mut i = instance(vec![s]);
            if !has_port {
                i.uri_slot.clear();
            }
            assert!(reels_slots(&i).is_empty());
        }
    }
}

/// The texts of a node that has no `GetClientMetrics`: a gRPC "unimplemented" status or a
/// bee-rpc "method not found".
const MISSING_RPC_TEXTS: [&str; 3] = ["unimplemented", "method not found", "unknown method"];

/// True if the error says that the node does not know the RPC.
fn is_missing_rpc(error: &WireError) -> bool {
    match error {
        WireError::Call(text) => {
            let lower = text.to_ascii_lowercase();
            MISSING_RPC_TEXTS.iter().any(|t| lower.contains(t))
        }
        _ => false,
    }
}

/// Says what is wrong when the node has no `GetClientMetrics`. It does not tell the user
/// to update the node.
fn missing_client_metrics(error: WireError) -> ClientError {
    {
        if is_missing_rpc(&error) {
            return ClientError::Protocol(
                "the node interface is partially incompatible: it has no GetClientMetrics"
                    .to_string(),
            );
        }
    }
    error.into()
}

#[cfg(test)]
mod missing_rpc_tests {
    use super::*;

    #[test]
    fn a_node_with_no_get_client_metrics_is_called_partially_incompatible() {
        let err = missing_client_metrics(WireError::Call(
            "status: Unimplemented, message: \"Method not found: GetClientMetrics\"".into(),
        ));
        let text = err.to_string();
        assert!(text.contains("partially incompatible"), "{text}");
        assert!(!text.to_ascii_lowercase().contains("update"), "{text}");
    }

    #[test]
    fn other_errors_pass_unchanged() {
        let err = missing_client_metrics(WireError::Timeout);
        assert!(matches!(err, ClientError::Wire(WireError::Timeout)));
    }
}


#[cfg(test)]
mod support_chat_tests {
    use super::*;
    use celaut_proto::celaut::Signed;

    struct ChatTransport { entry: Signed, fails: bool }
    impl Transport for ChatTransport {
        async fn call(&self, _: &str, _: Vec<bee_rpc::frame::Part>, _: &[i32])
            -> Result<Vec<bee_rpc::frame::Part>, WireError> {
            panic!("support chat must not use Gateway");
        }
        async fn chat_thread(&self, client: &str, after: u64) -> Result<ChatThread, WireError> {
            assert_eq!(client, vectors()["client_id"].as_str().unwrap());
            assert_eq!(after, 7);
            if self.fails { return Err(WireError::Call("PermissionDenied: refused".into())); }
            Ok(ChatThread { entries: vec![self.entry.clone()], latest: 8 })
        }
        async fn chat_send(&self, _: &str, body: &str) -> Result<ChatAck, WireError> {
            assert_eq!(body, "hello");
            Ok(ChatAck { stored: true, reason: String::new(), entry: Some(self.entry.clone()) })
        }
    }
    fn vectors() -> serde_json::Value {
        serde_json::from_str(include_str!("../../celaut-wire/tests/data/node_chat.json")).unwrap()
    }
    /// The `Signed` of a case, as nodo wrote it (`celaut-wire/tests/nodo_chat.rs`).
    fn signed_of(case: &serde_json::Value) -> Signed {
        let hex_of = |name: &str| hex::decode(case[name].as_str().unwrap()).unwrap();
        let seed: [u8; 32] = hex_of("seed").try_into().unwrap();
        let (mut signed, _) =
            celaut_wire::signed::sign_bytes_with_seed(hex_of("content"), case["type"].as_str().unwrap(), vec![], &seed)
                .unwrap();
        if case["flip_signature"].as_bool().unwrap() {
            signed.signature[0] ^= 1;
        }
        signed
    }
    fn session(case: &serde_json::Value, fails: bool) -> NodeSession<ChatTransport> {
        let v = vectors();
        NodeSession {
            transport: ChatTransport { entry: signed_of(case), fails },
            client_id: v["client_id"].as_str().unwrap().into(),
            info: NodeInfo {
                peer_id: v["peer_id"].as_str().unwrap().into(),
                peer: Default::default(),
                payment_wire: Default::default(),
            },
        }
    }
    #[tokio::test]
    async fn get_thread_and_send_verify_every_entry_for_this_client() {
        for case in vectors()["cases"].as_array().unwrap() {
            let s = session(case, false);
            let expected = case["opens"].as_bool().unwrap();
            assert_eq!(s.support_thread(7).await.is_ok(), expected, "{}", case["name"]);
            assert_eq!(s.support_send("hello").await.is_ok(), expected, "{}", case["name"]);
        }
    }
    #[tokio::test]
    async fn a_chat_permission_error_is_not_unsupported() {
        let v = vectors();
        assert!(session(&v["cases"][0], true).support_thread(7).await.is_err());
    }
}
