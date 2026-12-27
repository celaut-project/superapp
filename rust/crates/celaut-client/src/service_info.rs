//! What a service says about itself, read from its `Service` part as a stream
//! (`docs/celaut/service-info.md`).
//!
//! The `Service` of a package holds the filesystem of the container in its bytes, and the
//! filesystem is most of the weight: hundreds of megabytes (`claude-code.bee` has 536 MB).
//! The app does not need it to describe the service, so the Service part is not decoded as
//! one message. This module walks its protobuf fields as a stream, skips the bytes of the
//! filesystem without keeping them, and decodes only the small parts: the prose, the
//! architecture, the resources, the entry point, the environment variables, the interface,
//! the networks and the workloads. The memory that it holds is one Buffer and the parts
//! that it keeps, whatever the size of the service.
//!
//! The fields come in the order of their numbers, so the interface and the networks (3 and
//! 4) are after the container (2), and so after the filesystem: the whole Service part is
//! read to the end, but never kept.
//!
//! The bibliography (8) is the last field. It holds the documents that the descriptors name, so
//! it can be more than 100 MiB. The reader keeps only what the ids need: the bytes of the first
//! text of each entry go into a hash as they arrive.
//!
//! The Buffers are the ones of `GetService` or of a `.bee` file through
//! [`crate::package::read`]: the Service part is the object with the index 5, and its
//! bytes are its chunks in order, with the chunks of its blocks included.

use std::path::Path;

use bee_rpc::buffer::Buffer;
use celaut_proto::celaut::service::container::{Init, Resources};
use celaut_proto::celaut::service::{Api, Clause, Network};
use celaut_proto::celaut::{descriptor::part::Part, Descriptor, DescriptorKeyValue, Layer};
use celaut_wire::flat::Limited;
use celaut_wire::formal::{EntryDigest, Ids};
use celaut_wire::gateway::SHA3_256_TYPE;
use celaut_wire::{Buffers, Skipper};
use prost::Message;
use tokio_stream::StreamExt;

use crate::package::{inspect, read, Cancel, PackageError};
use crate::session::api_chat_ports;

/// A field of at least this many bytes is asked to be skipped, if the node can skip it
/// (it is a block that holds the filesystem of a service).
const SKIP_THRESHOLD: u64 = 1024 * 1024;

/// How long the reader waits for the next Buffer before it gives up.
const IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// The least that a Buffer counts against the limit, in bytes.
const BUFFER_OVERHEAD: u64 = 16;

/// The index of the Service part.
const SERVICE_INDEX: i32 = 5;

/// The largest part that is decoded. A larger part is skipped and counted.
const MAX_ENTRY: u64 = 256 * 1024;

/// How many items of one list a service can have here. A longer list is refused.
pub const MAX_ITEMS: usize = 256;

/// How many entries of the bibliography the reader takes. The bibliography is the closure of all
/// the descriptors of the service, so it is much longer than the other lists. With more entries, the
/// read does not fail: the formals that have a reference stay unreadable.
const MAX_BIBLIOGRAPHY: usize = 64 * 1024;

/// How many bytes of the bibliography the reader keeps in memory, with the same result when there
/// are more. The first text of each entry is not kept, so it does not count.
const MAX_BIBLIOGRAPHY_KEPT: usize = 8 * 1024 * 1024;

/// A variable that a service declares.
#[derive(Debug, Clone, PartialEq)]
pub struct Declared {
    pub name: String,
    /// The format of the value, flat after the read ([`celaut_balancer::known`] names it).
    pub format: Descriptor,
    /// What the author says the variable is for (`DescriptorKeyValue.description`). A person reads it;
    /// it never decides anything.
    pub description: String,
}

/// The bytes of the Service part, pulled one Buffer at a time.
struct ServiceBytes {
    input: Buffers,
    buf: Vec<u8>,
    pos: usize,
    /// The index of the object that is open, if one is.
    open: Option<i32>,
    ended: bool,
    /// The bytes of the Service part that were read.
    consumed: u64,
    /// The bytes of the whole stream that were read, for the limit.
    seen: u64,
    limit: Option<u64>,
    /// True if the stream passed the limit: the Service part ends there for the reader.
    limit_hit: bool,
    /// The parts that were larger than the reader decodes, and were skipped.
    skipped: u32,
    /// True if a chunk came in the top-level block that is open.
    filled: bool,
    /// True if a block ended with no content, and the node was not asked to skip it (a package
    /// kept without the content of its blocks). The bytes after it are not in their place.
    hole: bool,
    /// True when the reader is at the bibliography, the last field of the Service.
    in_bibliography: bool,
    /// Asks the node to skip a block, if the transport can.
    skipper: Option<Skipper>,
    /// The ids of the blocks of the Service part that are open, outermost first.
    stack: Vec<Vec<u8>>,
    /// The id of the block that the node was asked to skip, until its end marker comes.
    skipping: Option<Vec<u8>>,
    /// The block that opened at the top level since it was last looked at.
    opened: Option<Vec<u8>>,
    /// How many blocks the node was asked to skip.
    blocks_skipped: u32,
    /// A field that is a block is skipped whatever its length. For a package file, whose
    /// blocks may have no content (a library file kept without its filesystem), and where
    /// the length of a field is the one of the whole block, however small.
    any_size: bool,
}

/// The id of a block, from its marker: the SHA3-256 hash that names it.
fn block_id(block: &bee_rpc::buffer::buffer::Block) -> Option<Vec<u8>> {
    block
        .hashes
        .iter()
        .find(|h| h.r#type == SHA3_256_TYPE)
        .map(|h| h.value.clone())
        .filter(|v| !v.is_empty())
}

fn invalid(text: &str) -> PackageError {
    PackageError::Invalid(text.into())
}

impl ServiceBytes {
    fn new(input: Buffers, limit: Option<u64>, skipper: Option<Skipper>) -> Self {
        ServiceBytes {
            input,
            buf: Vec::new(),
            pos: 0,
            open: None,
            ended: false,
            consumed: 0,
            seen: 0,
            limit,
            limit_hit: false,
            skipped: 0,
            filled: false,
            hole: false,
            in_bibliography: false,
            skipper,
            stack: Vec::new(),
            skipping: None,
            opened: None,
            blocks_skipped: 0,
            any_size: false,
        }
    }

    /// Read one more Buffer, and keep its bytes if it is part of the Service. False when
    /// the Service part is over (or the stream is).
    async fn pull(&mut self) -> Result<bool, PackageError> {
        if self.ended {
            return Ok(false);
        }
        // A node that goes quiet must not hold the reader for ever.
        let next = tokio::time::timeout(IDLE_TIMEOUT, self.input.next())
            .await
            .map_err(|_| invalid("the node stopped sending the service"))?;
        let Some(item) = next else {
            self.ended = true;
            return Ok(false);
        };
        let buffer: Buffer = item?;
        // Each Buffer counts at least its framing, so a stream of empty Buffers reaches the
        // limit too.
        self.seen += (buffer.encoded_len() as u64).max(BUFFER_OVERHEAD);
        if self.limit.is_some_and(|l| self.seen > l) {
            self.limit_hit = true;
            self.ended = true;
            return Ok(false);
        }
        let starts = buffer.head.is_some() || buffer.chunk.is_some() || buffer.block.is_some();
        if self.open.is_none() && starts {
            self.open = Some(buffer.head.as_ref().map_or(0, |h| h.index));
        }
        if self.open == Some(SERVICE_INDEX) {
            if let Some(id) = buffer.block.as_ref().and_then(block_id) {
                self.mark_block(id);
            }
            // The chunks of a block that the node was asked to skip are not the field: they
            // are what was on the way when the request arrived.
            if let (Some(chunk), None) = (&buffer.chunk, &self.skipping) {
                if self.pos > 0 && self.pos == self.buf.len() {
                    self.buf.clear();
                    self.pos = 0;
                }
                self.buf.extend_from_slice(chunk);
                self.filled = true;
            }
        }
        if buffer.separator == Some(true) || (self.open.is_some() && !starts) {
            if self.open == Some(SERVICE_INDEX) {
                self.ended = true;
            }
            self.open = None;
        }
        Ok(true)
    }

    /// A block marker of the Service part. The id of a block that is open closes it, and
    /// the blocks that were open inside it (a node that skips a block drops the markers of
    /// its children); any other id opens one.
    fn mark_block(&mut self, id: Vec<u8>) {
        match self.stack.iter().rposition(|open| *open == id) {
            Some(at) => {
                self.stack.truncate(at);
                if at == 0 {
                    self.hole |= self.skipping.is_none() && !self.filled;
                    self.skipping = None;
                }
            }
            None => {
                if self.stack.is_empty() {
                    self.filled = false;
                    self.opened = Some(id.clone());
                }
                self.stack.push(id);
            }
        }
    }

    /// Skip the `len` bytes of a field. A field of a megabyte or more that is a block, and
    /// that the node can skip, is not read: the reader asks the node to drop it, ignores what
    /// was on the way until the end marker of the block, and counts the field as read (the
    /// length of a field that is a block is the length of the block). If the field is not a
    /// block, or the node cannot skip, the bytes are read and dropped.
    async fn skip_field(&mut self, len: u64) -> Result<(), PackageError> {
        if (len >= SKIP_THRESHOLD || self.any_size) && self.skipper.is_some() && self.pos >= self.buf.len() {
            self.opened = None;
            // The next Buffer: a marker if the field is a block, else its first bytes.
            while self.pos >= self.buf.len() && self.opened.is_none() {
                if !self.pull().await? {
                    break;
                }
            }
            if let Some(id) = self.opened.take() {
                let asked = self.skipper.as_ref().is_some_and(|skip| skip(&id));
                if asked && self.stack.len() == 1 {
                    self.skipping = Some(id);
                    self.blocks_skipped += 1;
                    while self.skipping.is_some() {
                        if !self.pull().await? {
                            return Err(invalid("the Service is cut"));
                        }
                    }
                    self.consumed = self.consumed.saturating_add(len);
                    return Ok(());
                }
            }
        }
        self.skip(len).await
    }

    /// Make sure that at least one byte is ready. False at the end of the Service part.
    async fn ready(&mut self) -> Result<bool, PackageError> {
        while self.pos >= self.buf.len() {
            if !self.pull().await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn byte(&mut self) -> Result<Option<u8>, PackageError> {
        if !self.ready().await? {
            return Ok(None);
        }
        let b = self.buf[self.pos];
        self.pos += 1;
        self.consumed += 1;
        Ok(Some(b))
    }

    /// A varint. `None` if the Service part ends before its first byte.
    async fn varint(&mut self) -> Result<Option<u64>, PackageError> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let Some(b) = self.byte().await? else {
                return if shift == 0 {
                    Ok(None)
                } else {
                    Err(invalid("the Service is cut"))
                };
            };
            value |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(Some(value));
            }
        }
        Err(invalid("a varint of the Service is too long"))
    }

    async fn need_varint(&mut self) -> Result<u64, PackageError> {
        self.varint()
            .await?
            .ok_or_else(|| invalid("the Service is cut"))
    }

    async fn take(&mut self, n: u64) -> Result<Vec<u8>, PackageError> {
        let n = usize::try_from(n).map_err(|_| invalid("a field is too long"))?;
        let mut out = Vec::with_capacity(n.min(64 * 1024));
        while out.len() < n {
            if !self.ready().await? {
                return Err(invalid("the Service is cut"));
            }
            let take = (n - out.len()).min(self.buf.len() - self.pos);
            out.extend_from_slice(&self.buf[self.pos..self.pos + take]);
            self.pos += take;
            self.consumed += take as u64;
        }
        Ok(out)
    }

    async fn skip(&mut self, n: u64) -> Result<(), PackageError> {
        self.feed(n, |_| {}).await
    }

    /// Give the next `n` bytes to `sink`, in the pieces that are ready.
    async fn feed(&mut self, mut n: u64, mut sink: impl FnMut(&[u8])) -> Result<(), PackageError> {
        while n > 0 {
            if !self.ready().await? {
                return Err(invalid("the Service is cut"));
            }
            let take = n.min((self.buf.len() - self.pos) as u64);
            sink(&self.buf[self.pos..self.pos + take as usize]);
            self.pos += take as usize;
            self.consumed += take;
            n -= take;
        }
        Ok(())
    }

    /// Skip the value of a field of this wire type.
    async fn skip_value(&mut self, wire_type: u64) -> Result<(), PackageError> {
        match wire_type {
            0 => {
                self.need_varint().await?;
                Ok(())
            }
            1 => self.skip(8).await,
            2 => {
                let len = self.need_varint().await?;
                self.skip(len).await
            }
            5 => self.skip(4).await,
            _ => Err(invalid(
                "the Service has a field of a wire type that is not valid",
            )),
        }
    }
}

/// What a service says about itself. A field that the service does not set is empty.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ServiceInfo {
    /// `Service.prose`.
    pub prose: String,
    /// `Container.architecture`.
    pub architecture: Option<Descriptor>,
    /// The size of the filesystem of the container, in bytes. The filesystem is not kept.
    pub filesystem_bytes: u64,
    /// `Container.init`: the executable that the node starts.
    pub init: Option<Init>,
    /// `Container.resources`.
    pub resources: Option<Resources>,
    /// The protocols that the service expects from the node (`Container.node_protocol`).
    pub node_protocol_stack: Vec<Layer>,
    /// The environment variables that the service declares, in order.
    pub environment: Vec<Declared>,
    /// `Service.api`.
    pub api: Option<Api>,
    /// `Service.network`.
    pub networks: Vec<Network>,
    /// The descendant instances that the service can start while it runs
    /// (`Service.possible_environment_workload`). An AND of clauses; a clause is an OR of
    /// groups; a group is an AND of workloads that run at the same time (nodo#538).
    pub workloads: Vec<Clause>,
    /// The descendant instances that the service starts at its start
    /// (`Service.initial_environment_workload`), in the same form. The `cost` of a quote
    /// includes their start (nodo#538).
    pub initial_workloads: Vec<Clause>,
    /// How many clauses of the two fields were too large to read (they carry a whole
    /// service).
    pub workloads_skipped: u32,
    /// How many other parts (the architecture, the resources, a network, …) were larger than
    /// the reader decodes and were skipped, or are resources whose references the reader could not
    /// read through the bibliography. Each is unknown, not absent.
    pub parts_skipped: u32,
    /// True if the interface was larger than the reader decodes and was skipped, so the
    /// chat check cannot tell.
    pub api_skipped: bool,
    /// How many blocks the node was asked not to send (the block of the filesystem).
    pub blocks_skipped: u32,
    /// True if the stream passed the limit before the bibliography of the Service part. The fields
    /// after the filesystem (everything but the prose and the architecture) are then
    /// unknown, which is not the same as empty.
    pub truncated: bool,
}

impl ServiceInfo {
    /// True if the interface was read, so [`ServiceInfo::chat_ports`] is the answer and not
    /// a guess: the service was not cut, its interface was not skipped, and, with no chat
    /// port, each of its protocols was read.
    pub fn interface_known(&self) -> bool {
        !self.truncated && !self.api_skipped && (!self.chat_ports().is_empty() || !self.has_unread_protocol())
    }

    /// True if a protocol of the interface kept its references, because the bibliography that
    /// names them could not be read. Such a protocol can be any one, the chat included.
    fn has_unread_protocol(&self) -> bool {
        fn unread(layers: &[Layer]) -> bool {
            layers.iter().any(|l| {
                let parts = l.protocol.iter().flat_map(|d| &d.parts);
                parts.into_iter().any(|p| matches!(p.part, Some(Part::Ref(_)))) || unread(&l.above)
            })
        }
        self.api.iter().flat_map(|a| &a.slot).any(|s| unread(&s.protocol))
    }

    /// The ports of the interface that follow the chat convention (`docs/celaut/chat.md`,
    /// section 2), in the order of the interface. Empty also when the interface is not
    /// known: check [`ServiceInfo::truncated`].
    pub fn chat_ports(&self) -> Vec<u16> {
        self.api.as_ref().map(api_chat_ports).unwrap_or_default()
    }
}

/// Decode a part of `len` bytes, or skip it if it is larger than [`MAX_ENTRY`]. A skipped
/// part is counted in `src.skipped`.
async fn part<M: Message + Default>(
    src: &mut ServiceBytes,
    len: u64,
    what: &str,
) -> Result<Option<M>, PackageError> {
    if len > MAX_ENTRY {
        src.skip(len).await?;
        src.skipped += 1;
        return Ok(None);
    }
    let bytes = src.take(len).await?;
    M::decode(bytes.as_slice())
        .map(Some)
        .map_err(|e| PackageError::Invalid(format!("{what}: {e}")))
}

fn keep<T>(list: &mut Vec<T>, item: T) -> Result<(), PackageError> {
    if list.len() >= MAX_ITEMS {
        return Err(invalid("the service has too long a list"));
    }
    list.push(item);
    Ok(())
}

/// The fields of `Service.container`, from `consumed` up to `end`.
async fn scan_container(
    src: &mut ServiceBytes,
    end: u64,
    info: &mut ServiceInfo,
) -> Result<(), PackageError> {
    while src.consumed < end {
        let tag = src.need_varint().await?;
        let (field, wire_type) = (tag >> 3, tag & 7);
        // nodo `celaut.proto` `Service.Container`: 1 architecture, 2 filesystem,
        // 3 init, 4 resources, 5 node_protocol, 6 environment_variables (7 devices: not read).
        if wire_type != 2 || !(1..=6).contains(&field) {
            src.skip_value(wire_type).await?;
            continue;
        }
        let len = src.need_varint().await?;
        match field {
            1 => info.architecture = part(src, len, "the architecture").await?,
            // The filesystem is skipped: it is the weight of the service.
            2 => {
                info.filesystem_bytes = info.filesystem_bytes.saturating_add(len);
                src.skip_field(len).await?;
            }
            3 => info.init = part(src, len, "the init").await?,
            4 => info.resources = part(src, len, "the resources").await?,
            5 => {
                if let Some(p) = part(src, len, "a node protocol").await? {
                    keep(&mut info.node_protocol_stack, p)?;
                }
            }
            _ => {
                if len > MAX_ENTRY {
                    return Err(invalid("an entry of the declaration is too large"));
                }
                if let Some(entry) =
                    part::<DescriptorKeyValue>(src, len, "a declared variable").await?
                {
                    keep(
                        &mut info.environment,
                        Declared {
                            name: entry.key,
                            format: entry.value.unwrap_or_default(),
                            description: entry.description,
                        },
                    )?;
                }
            }
        }
    }
    if src.consumed != end {
        return Err(invalid("the container of the Service is cut"));
    }
    Ok(())
}

/// What the reader keeps of the bibliography: what the ids of its entries need.
#[derive(Default)]
struct Bibliography {
    entries: Vec<EntryDigest>,
    /// The bytes that the entries keep in memory.
    kept: usize,
    /// True if the reader cannot use the bibliography: it has more than the reader takes, or
    /// an entry breaks a rule.
    unusable: bool,
}

impl Bibliography {
    fn give_up(&mut self) {
        self.entries = Vec::new();
        self.unusable = true;
    }

    /// The ids of the entries, or none if the reader cannot use the bibliography.
    fn ids(self) -> Option<Ids> {
        if self.unusable {
            return None;
        }
        Ids::new(self.entries).ok()
    }
}

/// One entry of the bibliography (a `Descriptor` of `len` bytes), as a stream. Its parts
/// (field 1) give its id. A part that breaks a rule makes the bibliography unusable, not the read.
async fn scan_entry(src: &mut ServiceBytes, len: u64, bibliography: &mut Bibliography) -> Result<(), PackageError> {
    let end = src.consumed.saturating_add(len);
    if bibliography.unusable || bibliography.entries.len() >= MAX_BIBLIOGRAPHY {
        bibliography.give_up();
        return src.skip(len).await;
    }
    let mut entry = EntryDigest::default();
    let mut valid = true;
    while valid && src.consumed < end {
        let tag = src.need_varint().await?;
        if (tag >> 3, tag & 7) != (1, 2) {
            src.skip_value(tag & 7).await?;
            continue;
        }
        let part_len = src.need_varint().await?;
        let part_end = src.consumed.saturating_add(part_len);
        // A `Descriptor.Part` has one field: `text` (1) or `ref` (2). A part with no bytes has none.
        let tag = if part_len == 0 || part_end > end { 0 } else { src.need_varint().await? };
        match (tag >> 3, tag & 7) {
            (1, 2) if src.consumed < part_end => {
                let text_len = src.need_varint().await?;
                valid = src.consumed.saturating_add(text_len) == part_end && entry.start_text(text_len).is_ok();
                if valid {
                    let mut kept = 0;
                    // The text that stays in memory is bounded before it is read.
                    let mut left = text_len;
                    while left > 0 && bibliography.kept + kept <= MAX_BIBLIOGRAPHY_KEPT {
                        let step = left.min(64 * 1024);
                        src.feed(step, |bytes| kept += entry.text_chunk(bytes)).await?;
                        left -= step;
                    }
                    bibliography.kept += kept;
                }
            }
            (2, 0) if src.consumed < part_end => match u32::try_from(src.need_varint().await?) {
                Ok(index) => {
                    entry.reference(index);
                    bibliography.kept += std::mem::size_of::<Part>();
                }
                Err(_) => valid = false,
            },
            _ => valid = false,
        }
        valid = valid && bibliography.kept <= MAX_BIBLIOGRAPHY_KEPT && src.consumed == part_end;
    }
    if !valid {
        bibliography.give_up();
        return src.skip(end.saturating_sub(src.consumed)).await;
    }
    if src.consumed != end {
        return Err(invalid("a bibliography entry is cut"));
    }
    bibliography.entries.push(entry);
    Ok(())
}

async fn scan(
    src: &mut ServiceBytes,
    info: &mut ServiceInfo,
    bibliography: &mut Bibliography,
) -> Result<(), PackageError> {
    while let Some(tag) = src.varint().await? {
        let (field, wire_type) = (tag >> 3, tag & 7);
        // nodo `celaut.proto` `Service`: 1 schema (not read), 2 prose, 3 container,
        // 4 api, 5 network, 6 possible_environment_workload, 7 initial_environment_workload, 8 bibliography.
        if wire_type != 2 || !(2..=8).contains(&field) {
            src.skip_value(wire_type).await?;
            continue;
        }
        let len = src.need_varint().await?;
        match field {
            8 => {
                src.in_bibliography = true;
                let read = scan_entry(src, len, bibliography).await;
                // A block with no content moves the bytes after it: nothing more can be read, and
                // what was read of the bibliography can be wrong. The other fields are before it.
                if src.hole {
                    bibliography.give_up();
                    return Ok(());
                }
                read?;
            }
            2 => {
                if len > MAX_ENTRY {
                    return Err(invalid("the prose of the Service is too long"));
                }
                let bytes = src.take(len).await?;
                info.prose = String::from_utf8(bytes)
                    .map_err(|_| invalid("the prose of the Service is not UTF-8"))?;
            }
            3 => {
                let end = src.consumed.saturating_add(len);
                scan_container(src, end, info).await?;
            }
            4 => {
                let api = part(src, len, "the interface").await?;
                info.api_skipped = api.is_none();
                info.api = api;
            }
            5 => {
                if let Some(n) = part(src, len, "a network").await? {
                    keep(&mut info.networks, n)?;
                }
            }
            _ => {
                // A clause that is too large is counted apart: it carries a whole service.
                let before = src.skipped;
                match part(src, len, "a workload").await? {
                    Some(w) if field == 7 => keep(&mut info.initial_workloads, w)?,
                    Some(w) => keep(&mut info.workloads, w)?,
                    None => {
                        src.skipped = before;
                        info.workloads_skipped += 1;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Make flat one descriptor, through the ids of the bibliography. A descriptor that cannot be read keeps
/// its references, so it is equal to no known one.
fn flatten_one(d: &mut Descriptor, ids: &Limited<'_, Ids>) {
    if d.parts.iter().any(|p| matches!(p.part, Some(Part::Ref(_)))) {
        if let Ok(flat) = celaut_wire::flat::flatten(ids, &d.parts) {
            d.parts = flat;
        }
    }
}

fn flatten_layers(layers: &mut [Layer], ids: &Limited<'_, Ids>) {
    for layer in layers {
        if let Some(d) = layer.protocol.as_mut() {
            flatten_one(d, ids);
        }
        flatten_layers(&mut layer.above, ids);
    }
}

/// Make flat the descriptors that name a thing to a person or to the client: the architecture, the
/// protocols, the rates, the networks and the formats of the variables. Together they get
/// [`celaut_wire::flat::MAX_FLAT_TEXT`] bytes of flat text at most.
fn flatten_names(info: &mut ServiceInfo, ids: &Ids) {
    let ids = &Limited::new(ids);
    if let Some(d) = info.architecture.as_mut() {
        flatten_one(d, ids);
    }
    flatten_layers(&mut info.node_protocol_stack, ids);
    for variable in &mut info.environment {
        flatten_one(&mut variable.format, ids);
    }
    for slot in info.api.iter_mut().flat_map(|a| a.slot.iter_mut()) {
        flatten_layers(&mut slot.protocol, ids);
        for rate in &mut slot.rates {
            if let Some(d) = rate.descriptor.as_mut() {
                flatten_one(d, ids);
            }
            rate.target.iter_mut().for_each(|d| flatten_one(d, ids));
        }
    }
    for network in &mut info.networks {
        if let Some(d) = network.domain.as_mut().and_then(|p| p.descriptor.as_mut()) {
            flatten_one(d, ids);
        }
        flatten_layers(&mut network.protocol, ids);
    }
}

/// Read the quantities of one container through the ids of the bibliography, so that the balancer reads
/// them flat (`celaut_wire::flat`). False if they have a reference that cannot be read: they stay as they
/// are, and the balancer does not know a formal with a reference.
fn flatten(resources: &mut Resources, ids: Option<&Limited<'_, Ids>>) -> bool {
    let has_reference = [&resources.at_init, &resources.at_most, &resources.benchmarks]
        .into_iter()
        .flatten()
        .filter_map(|q| q.descriptor.as_ref())
        .any(|d| d.parts.iter().any(|p| matches!(p.part, Some(Part::Ref(_)))));
    if !has_reference {
        return true;
    }
    let Some(ids) = ids else {
        return false;
    };
    let mut flat = resources.clone();
    let read = celaut_wire::flat::resources(&mut flat, ids).is_ok();
    if read {
        *resources = flat;
    }
    read
}

/// Make flat the resources of the container and of each workload. The references of a nested service
/// (`dependency.service`) index the bibliography of the outer Service (nodo `workload_admission.group_request`).
/// All of them together get [`celaut_wire::flat::MAX_FLAT_TEXT`] bytes of flat text at most: a set of resources
/// that does not fit stays as it is.
/// It gives the number of resources that could not be read.
fn flatten_resources(info: &mut ServiceInfo, ids: Option<&Ids>) -> u32 {
    let ids = ids.map(Limited::new);
    let nested = info
        .initial_workloads
        .iter_mut()
        .chain(info.workloads.iter_mut())
        .flat_map(|c| c.any_of.iter_mut())
        .flat_map(|g| g.workloads.iter_mut())
        .filter_map(|w| w.dependency.as_mut()?.service.as_mut()?.container.as_mut()?.resources.as_mut());
    info.resources
        .as_mut()
        .into_iter()
        .chain(nested)
        .map(|r| u32::from(!flatten(r, ids.as_ref())))
        .sum()
}

/// Read what the service says about itself from the Buffers of a service (`GetService`,
/// or a package through [`read`]). With a `skipper`, the node is asked not to send the block of
/// the filesystem, so it is not even received. With `limit`, a stream of more bytes than that ends
/// the reading: what was read so far is given, with `truncated` set (a node can send a
/// service of gigabytes, and the fields after the filesystem need all of it).
pub async fn read_service_info(
    input: Buffers,
    limit: Option<u64>,
    skipper: Option<Skipper>,
) -> Result<ServiceInfo, PackageError> {
    read_info(ServiceBytes::new(input, limit, skipper)).await
}

async fn read_info(mut src: ServiceBytes) -> Result<ServiceInfo, PackageError> {
    let mut info = ServiceInfo::default();
    let mut bibliography = Bibliography::default();
    match scan(&mut src, &mut info, &mut bibliography).await {
        Ok(()) => {}
        // The reader ended at the limit, in the middle of the service: not a cut service.
        Err(_) if src.limit_hit => {}
        Err(e) => return Err(e),
    }
    let ids = bibliography.ids();
    if let Some(ids) = &ids {
        flatten_names(&mut info, ids);
    }
    let unread = flatten_resources(&mut info, ids.as_ref());
    // The bibliography is the last field: a limit that ends it leaves no other field unknown.
    info.truncated = src.limit_hit && !src.in_bibliography;
    info.parts_skipped = src.skipped + unread;
    info.blocks_skipped = src.blocks_skipped;
    Ok(info)
}

/// The same for a package file: the library file of a service, or a file that was
/// fetched from a node.
pub async fn read_service_info_of_file(path: &Path) -> Result<ServiceInfo, PackageError> {
    let info = inspect(path).await?;
    if !info.has_service {
        return Err(invalid("the file has no Service part"));
    }
    // The file is local: the reader drops the content of the block of the filesystem as it
    // goes, and a file kept without that content (no chunk between the markers) reads the
    // same as a whole one.
    let mut src = ServiceBytes::new(
        read(path.to_path_buf(), info.layout, Cancel::new()),
        None,
        Some(std::sync::Arc::new(|_: &[u8]| true)),
    );
    src.any_size = true;
    read_info(src).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use bee_rpc::buffer::buffer::Head;
    use celaut_balancer::descriptors::BENCHMARKS;
    use celaut_balancer::quantities::{of_container, resource_quantities, Sysresources};
    use celaut_proto::celaut::service::api::Slot;
    use celaut_proto::celaut::service::container::Resources as ContainerResources;
    use celaut_proto::celaut::service::workload::Dependency;
    use celaut_proto::celaut::service::{Group, Workload};
    use celaut_proto::celaut::service::Container;
    use celaut_proto::celaut::{Hash, Policy, Quantity, Service};

    fn varint(mut v: u64, out: &mut Vec<u8>) {
        while v >= 0x80 {
            out.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
        out.push(v as u8);
    }

    fn declaration(names: &[&str]) -> Vec<DescriptorKeyValue> {
        names
            .iter()
            .map(|n| DescriptorKeyValue {
                key: n.to_string(),
                value: Some(flat_of(b"name=text")),
                description: format!("the {n}"),
            })
            .collect()
    }

    fn flat_of(formal: &[u8]) -> Descriptor {
        Descriptor { parts: celaut_balancer::flat::from_authoring(formal) }
    }

    /// The protocol of the file `protocols/address/<name>` of the contract, or the formal `name=<name>`.
    fn protocol(tags: &[&str]) -> Descriptor {
        let name = tags[0];
        let formal = celaut_balancer::known::formal(&format!("protocols/address/{name}"))
            .map_or_else(|| format!("name={name}").into_bytes(), <[u8]>::to_vec);
        Descriptor { parts: celaut_balancer::flat::from_authoring(&formal) }
    }

    /// nodo `transport_stack.layers_of_stack`: one path of layers, bottom to top.
    fn layers(stack: &[Descriptor]) -> Vec<Layer> {
        stack.iter().rev().fold(Vec::new(), |above, p| {
            vec![Layer {
                protocol: Some(p.clone()),
                above,
            }]
        })
    }

    fn slot(port: u32, transport: &str, stack: &[&[&str]]) -> Slot {
        let mut path = vec![protocol(&[transport])];
        path.extend(stack.iter().map(|t| protocol(t)));
        Slot {
            port,
            protocol: layers(&path),
            ..Default::default()
        }
    }

    /// The resources at init (nodo `quantities.set_container`), with no benchmark.
    fn resources() -> Vec<Quantity> {
        resource_quantities(&Sysresources {
            cpu_quota: Some(200_000),
            cpu_period: Some(100_000),
            mem_limit: Some(512 << 20),
            disk_space: Some(2 << 30),
            ..Default::default()
        })
    }

    /// The score `int_ops_per_sec` 1_000_000 (nodo `quantities.benchmark`).
    fn benchmarks() -> Vec<Quantity> {
        let (_, formal) = BENCHMARKS
            .iter()
            .find(|(k, _)| *k == "int_ops_per_sec")
            .unwrap();
        vec![Quantity {
            descriptor: Some(flat_of(formal.as_bytes())),
            value: Some(1_000_000),
        }]
    }

    /// A Service with every part that the reader keeps, and a filesystem of `fs` bytes.
    fn service(fs: usize, names: &[&str]) -> Service {
        Service {
            prose: "A service for the tests ñ".into(),
            container: Some(Container {
                architecture: Some(flat_of(celaut_balancer::known::formal("architectures/linux-arm64").unwrap())),
                filesystem: vec![7u8; fs],
                init: Some(Init {
                    entry_path: vec!["usr".into(), "bin".into(), "serve".into()],
                    policies: Vec::new(),
                }),
                resources: Some(ContainerResources {
                    at_init: resources(),
                    at_most: resource_quantities(&Sysresources {
                        mem_limit: Some(1 << 30),
                        ..Default::default()
                    }),
                    benchmarks: benchmarks(),
                }),
                node_protocol: layers(&[protocol(&["grpc"])]),
                environment_variables: declaration(names),
                ..Default::default()
            }),
            api: Some(Api {
                slot: vec![
                    slot(3030, "tcp", &[&["http2"], &["grpc"], &["chat"]]),
                    slot(53, "udp", &[]),
                ],
                payment_contracts: Vec::new(),
            }),
            network: vec![
                Network {
                    domain: Some(Policy {
                        descriptor: Some(flat_of(b"pow.chain=ergo")),
                        value: Vec::new(),
                    }),
                    protocol: layers(&[protocol(&["https"])]),
                    policies: Vec::new(),
                },
                Network {
                    domain: Some(Policy {
                        descriptor: Some(protocol(&["*"])),
                        value: Vec::new(),
                    }),
                    ..Default::default()
                },
            ],
            possible_environment_workload: vec![Clause {
                any_of: vec![Group {
                    workloads: vec![Workload {
                        count: 3,
                        dependency: Some(Dependency {
                            service: Some(Service {
                                container: Some(Container {
                                    resources: Some(ContainerResources {
                                        at_init: resources(),
                                        ..Default::default()
                                    }),
                                    ..Default::default()
                                }),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                    }],
                }],
            }],
            initial_environment_workload: vec![Clause {
                any_of: vec![
                    Group {
                        workloads: vec![Workload {
                            count: 1,
                            dependency: Some(Dependency {
                                hash: vec![Hash {
                                    r#type: vec![1],
                                    value: vec![7; 32],
                                }],
                                ..Default::default()
                            }),
                        }],
                    },
                    Group {
                        workloads: vec![Workload {
                            count: 2,
                            dependency: None,
                        }],
                    },
                ],
            }],
            ..Default::default()
        }
    }

    fn stream(buffers: Vec<Buffer>) -> Buffers {
        Box::pin(tokio_stream::iter(buffers.into_iter().map(Ok)))
    }

    fn head(index: i32) -> Option<Head> {
        Some(Head {
            index,
            partitions: Vec::new(),
        })
    }

    /// The parts of a package: a hash part (index 4), then the Service in chunks of `size`
    /// bytes, with a block marker in the middle.
    fn package(bytes: &[u8], size: usize) -> Buffers {
        let mut out = vec![Buffer {
            head: head(4),
            chunk: Some(vec![1, 2, 3]),
            separator: Some(true),
            ..Default::default()
        }];
        out.push(Buffer {
            head: head(SERVICE_INDEX),
            ..Default::default()
        });
        for (i, part) in bytes.chunks(size).enumerate() {
            if i == 1 {
                out.push(Buffer {
                    block: Some(Default::default()),
                    ..Default::default()
                });
            }
            out.push(Buffer {
                chunk: Some(part.to_vec()),
                ..Default::default()
            });
        }
        out.push(Buffer {
            separator: Some(true),
            ..Default::default()
        });
        stream(out)
    }

    #[tokio::test]
    async fn the_resources_are_flat_after_the_read_of_the_bibliography_of_the_service() {
        let mut service = service(10, &[]);
        let resources = service.container.as_mut().unwrap().resources.as_mut().unwrap();
        // The formal of the memory names the entry 0 of the bibliography, written after the container.
        let named = Descriptor { parts: vec![part(Part::Text(b"leaf".to_vec()))] };
        resources.at_init[0].descriptor = Some(Descriptor {
            parts: vec![part(Part::Text(b"name=".to_vec())), part(Part::Ref(0))],
        });
        service.bibliography = vec![named.clone()];
        let id = celaut_wire::formal::Bibliography::new(&service.bibliography)
            .unwrap()
            .authoring(&[part(Part::Ref(0))])
            .unwrap();
        let info = read_service_info(package(&service.encode_to_vec(), 4096), None, None).await.unwrap();
        let first = &info.resources.unwrap().at_init[0];
        let text = celaut_balancer::flat::authoring(&first.descriptor.as_ref().unwrap().parts).unwrap();
        assert_eq!(String::from_utf8(text).unwrap(), format!("name={}", String::from_utf8(id).unwrap()));
    }

    fn part(part: celaut_proto::celaut::descriptor::part::Part) -> celaut_proto::celaut::descriptor::Part {
        celaut_proto::celaut::descriptor::Part { part: Some(part) }
    }

    fn entry(parts: Vec<celaut_proto::celaut::descriptor::Part>) -> Descriptor {
        Descriptor { parts }
    }

    /// A service whose resources, and the ones of its workloads, name the last entry of `bibliography`.
    fn referenced(mut service: Service, bibliography: Vec<Descriptor>) -> Service {
        let last = u32::try_from(bibliography.len() - 1).unwrap();
        let named = |q: &mut Quantity| {
            q.descriptor = Some(entry(vec![part(Part::Text(b"name=".to_vec())), part(Part::Ref(last))]));
        };
        named(&mut service.container.as_mut().unwrap().resources.as_mut().unwrap().at_init[0]);
        let initial = Clause {
            any_of: vec![Group {
                workloads: vec![service.possible_environment_workload[0].any_of[0].workloads[0].clone()],
            }],
        };
        service.initial_environment_workload.push(initial);
        let possible = service.possible_environment_workload.iter_mut();
        for clause in possible.chain(&mut service.initial_environment_workload) {
            for workload in clause.any_of.iter_mut().flat_map(|g| g.workloads.iter_mut()) {
                if let Some(nested) = workload.dependency.as_mut().and_then(|d| d.service.as_mut()) {
                    let resources = nested.container.as_mut().unwrap().resources.as_mut().unwrap();
                    resources.at_init.iter_mut().for_each(named);
                }
            }
        }
        service.bibliography = bibliography;
        service
    }

    /// The authoring text that each referenced formal of [`referenced`] must have.
    fn expected(bibliography: &[Descriptor]) -> Vec<u8> {
        let last = u32::try_from(bibliography.len() - 1).unwrap();
        let bibliography = celaut_wire::formal::Bibliography::new(bibliography).unwrap();
        let id = bibliography.authoring(&[part(Part::Ref(last))]).unwrap();
        [b"name=".as_slice(), &id].concat()
    }

    fn workload_resources(clause: &Clause) -> &ContainerResources {
        let dependency = clause.any_of[0].workloads[0].dependency.as_ref().unwrap();
        dependency.service.as_ref().unwrap().container.as_ref().unwrap().resources.as_ref().unwrap()
    }

    fn assert_flat(info: &ServiceInfo, bibliography: &[Descriptor]) {
        let want = expected(bibliography);
        for resources in [
            info.resources.as_ref().unwrap(),
            workload_resources(&info.workloads[0]),
            workload_resources(&info.initial_workloads[1]),
        ] {
            let formal = &resources.at_init[0].descriptor.as_ref().unwrap().parts;
            assert_eq!(celaut_balancer::flat::authoring(formal).as_ref(), Some(&want));
        }
        assert_eq!(info.parts_skipped, 0);
    }

    /// A document of `size` bytes and its stone: a document is `[text, ref(stone)]`.
    fn document(size: usize) -> Vec<Descriptor> {
        vec![
            entry(vec![part(Part::Text(b"stone".to_vec()))]),
            entry(vec![part(Part::Text(vec![b'd'; size])), part(Part::Ref(0))]),
            entry(vec![part(Part::Ref(1)), part(Part::Text(b";".to_vec())), part(Part::Ref(0))]),
        ]
    }

    #[tokio::test]
    async fn the_resources_of_the_workloads_are_flat_through_the_bibliography_of_the_outer_service() {
        let service = referenced(service(10, &[]), document(100));
        let info = read_service_info(package(&service.encode_to_vec(), 4096), None, None).await.unwrap();
        assert_flat(&info, &service.bibliography);
    }

    #[tokio::test]
    async fn a_document_that_is_larger_than_a_part_gives_the_right_id() {
        let service = referenced(service(10, &[]), document(3 * MAX_ENTRY as usize));
        for size in [1000, 1 << 20] {
            let info = read_service_info(package(&service.encode_to_vec(), size), None, None).await.unwrap();
            assert_flat(&info, &service.bibliography);
        }
    }

    #[tokio::test]
    async fn the_flat_text_of_a_service_has_one_limit_for_all_its_workloads() {
        // Each set of resources is 1 MiB of flat text and a few KiB from the node.
        let refs = celaut_wire::formal::MAX_REFS;
        let each = 8;
        let fits = celaut_wire::flat::MAX_FLAT_TEXT / (each * refs * celaut_wire::formal::ID_LENGTH);
        let mut service = service(10, &[]);
        service.bibliography = vec![entry(vec![part(Part::Text(b"leaf".to_vec()))])];
        let quantity = Quantity {
            descriptor: Some(entry(vec![part(Part::Ref(0)); refs])),
            ..Default::default()
        };
        service.container.as_mut().unwrap().resources = None;
        let mut workload = service.possible_environment_workload[0].any_of[0].workloads[0].clone();
        let nested = workload.dependency.as_mut().unwrap().service.as_mut().unwrap();
        nested.container.as_mut().unwrap().resources.as_mut().unwrap().at_init = vec![quantity; each];
        let clause = Clause { any_of: vec![Group { workloads: vec![workload] }] };
        service.possible_environment_workload = vec![clause; fits + 3];
        let info = read_service_info(package(&service.encode_to_vec(), 4096), None, None).await.unwrap();
        assert_eq!(info.parts_skipped, 3);
        let is_flat = |clause: &Clause| {
            let formal = &workload_resources(clause).at_init[0].descriptor.as_ref().unwrap().parts;
            celaut_balancer::flat::authoring(formal).is_some()
        };
        assert_eq!(info.workloads.iter().filter(|c| is_flat(c)).count(), fits);
    }

    #[tokio::test]
    async fn the_bibliography_can_be_longer_than_the_other_lists() {
        let mut entries = vec![entry(vec![part(Part::Text(b"end".to_vec()))])];
        for i in 0..4 * MAX_ITEMS as u32 {
            entries.push(entry(vec![part(Part::Text(b"n".to_vec())), part(Part::Ref(i))]));
        }
        let service = referenced(service(10, &[]), entries);
        let info = read_service_info(package(&service.encode_to_vec(), 4096), None, None).await.unwrap();
        assert_flat(&info, &service.bibliography);
    }

    #[tokio::test]
    async fn a_bibliography_that_is_too_long_does_not_fail_the_read() {
        let leaf = entry(vec![part(Part::Text(b"leaf".to_vec()))]);
        let too_many = vec![leaf.clone(); MAX_BIBLIOGRAPHY + 1];
        // Texts that are not the first of their entry stay in memory.
        let long = part(Part::Text(vec![b'x'; MAX_BIBLIOGRAPHY_KEPT + 1]));
        let too_large = vec![leaf, entry(vec![part(Part::Ref(0)), long])];
        for bibliography in [too_many, too_large] {
            let service = referenced(service(10, &["A"]), bibliography);
            let info = read_service_info(package(&service.encode_to_vec(), 1 << 20), None, None).await.unwrap();
            assert_eq!(info.environment.len(), 1);
            assert_eq!(info.parts_skipped, 3);
            assert!(of_container(info.resources.as_ref().unwrap()).is_err());
        }
    }

    #[tokio::test]
    async fn a_bibliography_entry_that_breaks_a_rule_does_not_fail_the_read() {
        let leaf = entry(vec![part(Part::Text(b"leaf".to_vec()))]);
        let two_texts = entry(vec![part(Part::Text(b"a".to_vec())), part(Part::Text(b"b".to_vec()))]);
        let empty_text = entry(vec![part(Part::Text(Vec::new())), part(Part::Ref(0))]);
        let no_part = entry(vec![celaut_proto::celaut::descriptor::Part { part: None }, part(Part::Ref(0))]);
        let long_text = entry(vec![part(Part::Text(vec![b'a'; 3])), part(Part::Text(vec![b'b'; 100_000]))]);
        for broken in [two_texts, empty_text, no_part, long_text] {
            let service = referenced(service(10, &["A"]), vec![broken, leaf.clone()]);
            let info = read_service_info(package(&service.encode_to_vec(), 7), None, None).await.unwrap();
            assert_eq!(info.prose, "A service for the tests ñ");
            assert_eq!(info.environment.len(), 1);
            assert_eq!(info.chat_ports(), vec![3030]);
            assert_eq!(info.networks.len(), 2);
            assert_eq!(info.parts_skipped, 3);
        }
    }

    #[tokio::test]
    async fn a_limit_that_ends_the_bibliography_leaves_the_other_fields_known() {
        let service = referenced(service(10, &["A"]), document(200_000));
        let info = read_service_info(package(&service.encode_to_vec(), 4096), Some(100_000), None).await.unwrap();
        assert!(!info.truncated);
        assert_eq!(info.environment.len(), 1);
        assert_eq!(info.parts_skipped, 3);
    }

    #[tokio::test]
    async fn every_part_is_read_after_a_large_filesystem() {
        let bytes = service(300_000, &["API_KEY", "DB_PASSWORD"]).encode_to_vec();
        for size in [1, 7, 4096, 1 << 20] {
            let info = read_service_info(package(&bytes, size), None, None)
                .await
                .unwrap();
            assert!(!info.truncated, "chunks of {size}");
            assert_eq!(info.prose, "A service for the tests ñ");
            assert_eq!(info.filesystem_bytes, 300_000);
            let arch = info.architecture.as_ref().unwrap();
            assert_eq!(celaut_balancer::known::architecture(arch), Some("linux/arm64"));
            assert_eq!(
                info.init.as_ref().unwrap().entry_path,
                ["usr", "bin", "serve"]
            );
            let (at_init, at_most) = of_container(info.resources.as_ref().unwrap()).unwrap();
            assert_eq!(at_init.mem_limit, Some(512 << 20));
            assert_eq!(at_most.mem_limit, Some(1 << 30));
            assert_eq!(info.node_protocol_stack.len(), 1);
            let names: Vec<_> = info.environment.iter().map(|d| d.name.as_str()).collect();
            assert_eq!(names, ["API_KEY", "DB_PASSWORD"]);
            assert_eq!(info.environment[1].description, "the DB_PASSWORD");
            let api = info.api.as_ref().unwrap();
            assert_eq!(api.slot.len(), 2);
            assert_eq!(info.networks.len(), 2);
            let domain = info.networks[0].domain.as_ref().unwrap();
            let domain = domain.descriptor.as_ref().unwrap();
            assert_eq!(celaut_balancer::flat::text_bytes(&domain.parts), b"pow.chain=ergo");
            assert_eq!(info.workloads.len(), 1);
            assert_eq!(info.workloads[0].any_of[0].workloads[0].count, 3);
            assert_eq!(info.initial_workloads.len(), 1);
            let groups = &info.initial_workloads[0].any_of;
            assert_eq!(groups.len(), 2);
            assert_eq!(groups[0].workloads[0].count, 1);
            assert_eq!(groups[1].workloads[0].count, 2);
            assert_eq!(info.workloads_skipped, 0);
        }
    }

    #[tokio::test]
    async fn the_filesystem_is_never_kept() {
        // A filesystem of 40 MiB, read in chunks of 1 MiB: the buffer of the reader stays
        // as large as one chunk and the parts that it keeps, never as the filesystem.
        let bytes = service(40 << 20, &["A"]).encode_to_vec();
        let mut src = ServiceBytes::new(package(&bytes, 1 << 20), None, None);
        let mut max = 0usize;
        // Drive the scan by hand, so the buffer can be measured between the pulls.
        // `Service.prose` (2) first: the schema (1) is not set.
        let tag = src.varint().await.unwrap().unwrap();
        assert_eq!(tag >> 3, 2);
        let len = src.need_varint().await.unwrap();
        src.take(len).await.unwrap();
        let tag = src.varint().await.unwrap().unwrap();
        assert_eq!(tag >> 3, 3);
        let len = src.need_varint().await.unwrap();
        let end = src.consumed + len;
        // The architecture is the first field of the container, then the filesystem.
        while src.consumed < end {
            let tag = src.need_varint().await.unwrap();
            let len = src.need_varint().await.unwrap();
            if tag >> 3 == 2 {
                let mut left = len;
                while left > 0 {
                    let step = left.min(1 << 20);
                    src.skip(step).await.unwrap();
                    max = max.max(src.buf.capacity());
                    left -= step;
                }
            } else {
                src.skip(len).await.unwrap();
            }
        }
        assert!(max < 4 << 20, "the buffer grew to {max} bytes");
    }

    #[tokio::test]
    async fn the_chat_interface_is_found_on_the_declared_ports() {
        let bytes = service(10, &[]).encode_to_vec();
        let info = read_service_info(package(&bytes, 64), None, None)
            .await
            .unwrap();
        assert_eq!(info.chat_ports(), vec![3030]);
        // No interface, or one without the chat protocol above http2 and grpc: not supported.
        let none = Service::default().encode_to_vec();
        let info = read_service_info(package(&none, 64), None, None)
            .await
            .unwrap();
        assert!(info.chat_ports().is_empty());
        for stack in [
            vec![vec!["chat"], vec!["grpc"], vec!["http2"]],
            vec![vec!["http"], vec!["chat"]],
            vec![vec!["http2"], vec!["chat"]],
            vec![vec!["http2"], vec!["grpc"]],
            vec![vec!["http"]],
            vec![vec!["chat"]],
            vec![],
        ] {
            let stack: Vec<&[&str]> = stack.iter().map(|p| p.as_slice()).collect();
            let svc = Service {
                api: Some(Api {
                    slot: vec![slot(80, "tcp", &stack)],
                    payment_contracts: Vec::new(),
                }),
                ..Default::default()
            };
            let info = read_service_info(package(&svc.encode_to_vec(), 64), None, None)
                .await
                .unwrap();
            assert!(info.chat_ports().is_empty(), "{stack:?}");
        }
        let udp = Service {
            api: Some(Api {
                slot: vec![slot(80, "udp", &[&["http2"], &["grpc"], &["chat"]])],
                payment_contracts: Vec::new(),
            }),
            ..Default::default()
        };
        let info = read_service_info(package(&udp.encode_to_vec(), 64), None, None)
            .await
            .unwrap();
        assert!(info.chat_ports().is_empty());
    }

    #[tokio::test]
    async fn a_service_with_nothing_gives_an_empty_info() {
        let empty = Service::default().encode_to_vec();
        let info = read_service_info(package(&empty, 4), None, None)
            .await
            .unwrap();
        assert_eq!(info, ServiceInfo::default());
        // No Service part at all.
        let info = read_service_info(stream(vec![]), None, None).await.unwrap();
        assert_eq!(info, ServiceInfo::default());
    }

    #[tokio::test]
    async fn the_limit_gives_what_came_before_the_filesystem_and_says_so() {
        let bytes = service(200_000, &["A"]).encode_to_vec();
        let info = read_service_info(package(&bytes, 4096), Some(50_000), None)
            .await
            .unwrap();
        assert!(info.truncated);
        assert_eq!(info.prose, "A service for the tests ñ");
        assert_eq!(
            celaut_balancer::known::architecture(&info.architecture.unwrap()),
            Some("linux/arm64")
        );
        // What is after the filesystem is unknown, not empty.
        assert!(info.api.is_none() && info.environment.is_empty() && info.networks.is_empty());
        let whole = read_service_info(package(&bytes, 4096), Some(1 << 20), None)
            .await
            .unwrap();
        assert!(!whole.truncated);
        assert_eq!(whole.environment.len(), 1);
    }

    #[tokio::test]
    async fn a_protocol_that_cannot_be_read_does_not_say_there_is_no_chat() {
        // The reference names no entry: the bibliography does not have it.
        let unread = Descriptor {
            parts: vec![celaut_wire::formal::reference(7)],
        };
        let mut svc = service(0, &[]);
        svc.api.as_mut().unwrap().slot = vec![Slot {
            port: 8080,
            protocol: layers(&[protocol(&["tcp"]), unread.clone()]),
            ..Default::default()
        }];
        let read = |svc: &Service| read_service_info(package(&svc.encode_to_vec(), 4096), None, None);
        let info = read(&svc).await.unwrap();
        assert!(info.chat_ports().is_empty() && !info.api_skipped && !info.truncated);
        assert!(!info.interface_known());
        // A chat that was read is still an answer.
        svc.api.as_mut().unwrap().slot.push(slot(8081, "tcp", &[&["http2"], &["grpc"], &["chat"]]));
        let info = read(&svc).await.unwrap();
        assert_eq!(info.chat_ports(), vec![8081]);
        assert!(info.interface_known());
    }

    #[tokio::test]
    async fn a_part_that_is_too_large_is_counted_and_the_interface_is_not_known() {
        let mut svc = service(0, &[]);
        svc.api.as_mut().unwrap().slot = (0..2000)
            .map(|i| Slot {
                port: i,
                protocol: layers(&[
                    protocol(&["tcp"]),
                    flat_of("x".repeat(200).as_bytes()),
                ]),
                ..Default::default()
            })
            .collect();
        assert!(svc.api.as_ref().unwrap().encoded_len() as u64 > MAX_ENTRY);
        let info = read_service_info(package(&svc.encode_to_vec(), 4096), None, None)
            .await
            .unwrap();
        // Not "no chat interface": the interface is unknown.
        assert!(info.api.is_none() && info.api_skipped);
        assert!(!info.interface_known());
        assert_eq!(info.parts_skipped, 1);
        assert!(!info.truncated);
        // The parts after it are still read.
        assert_eq!(info.networks.len(), 2);
        // A normal service has all of its parts and a known interface.
        let ok = read_service_info(package(&service(0, &[]).encode_to_vec(), 4096), None, None)
            .await
            .unwrap();
        assert!(ok.interface_known() && ok.parts_skipped == 0 && !ok.api_skipped);
    }

    #[tokio::test]
    async fn a_stream_of_empty_buffers_reaches_the_limit() {
        // Before the Service part, an empty Buffer changes nothing (inside it, it would end
        // the part), so a node could send them for ever.
        let mut parts: Vec<Buffer> = (0..1000).map(|_| Buffer::default()).collect();
        parts.push(Buffer {
            head: head(SERVICE_INDEX),
            ..Default::default()
        });
        let info = read_service_info(stream(parts), Some(4096), None)
            .await
            .unwrap();
        assert!(info.truncated);
    }

    #[tokio::test(start_paused = true)]
    async fn a_node_that_stops_sending_does_not_hold_the_reader() {
        let silent: Buffers = Box::pin(futures::stream::pending());
        let err = read_service_info(silent, Some(1 << 20), None)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("stopped sending"), "{err}");
    }

    #[tokio::test]
    async fn a_workload_that_carries_a_whole_service_is_counted_and_not_read() {
        let mut big = service(0, &[]);
        let nested = Clause {
            any_of: vec![Group {
                workloads: vec![Workload {
                    count: 1,
                    dependency: Some(Dependency {
                        hash: Vec::new(),
                        service: Some(service((MAX_ENTRY as usize) + 1000, &["X"])),
                        ..Default::default()
                    }),
                }],
            }],
        };
        big.possible_environment_workload.push(nested.clone());
        big.initial_environment_workload.push(nested);
        let info = read_service_info(package(&big.encode_to_vec(), 4096), None, None)
            .await
            .unwrap();
        assert_eq!(info.workloads.len(), 1);
        assert_eq!(info.initial_workloads.len(), 1);
        assert_eq!(info.workloads_skipped, 2);
        assert_eq!(info.api.unwrap().slot.len(), 2);
    }

    #[tokio::test]
    async fn a_cut_service_is_an_error_and_never_a_panic() {
        let bytes = service(1000, &["A", "B"]).encode_to_vec();
        for cut in [1, 3, 500, bytes.len() - 3] {
            let _ = read_service_info(package(&bytes[..cut], 64), None, None).await;
        }
        let mut junk = Vec::new();
        varint((3 << 3) | 2, &mut junk);
        varint(1 << 40, &mut junk);
        junk.extend_from_slice(&[0xff; 32]);
        assert!(read_service_info(package(&junk, 8), None, None)
            .await
            .is_err());
        // A group wire type is not valid.
        assert!(read_service_info(package(&[0x0b], 8), None, None)
            .await
            .is_err());
        // The prose must be UTF-8.
        let mut bad = Vec::new();
        varint((2 << 3) | 2, &mut bad);
        varint(2, &mut bad);
        bad.extend_from_slice(&[0xff, 0xfe]);
        assert!(read_service_info(package(&bad, 8), None, None)
            .await
            .is_err());
    }

    #[tokio::test]
    async fn another_part_with_the_same_bytes_is_not_the_service() {
        let other = service(10, &["A"]).encode_to_vec();
        let mut parts = vec![Buffer {
            head: head(4),
            chunk: Some(other),
            separator: Some(true),
            ..Default::default()
        }];
        parts.push(Buffer {
            head: head(SERVICE_INDEX),
            chunk: Some(service(0, &["B"]).encode_to_vec()),
            separator: Some(true),
            ..Default::default()
        });
        let info = read_service_info(stream(parts), None, None).await.unwrap();
        assert_eq!(info.environment.len(), 1);
        assert_eq!(info.environment[0].name, "B");
    }

    /// A real package, for a manual check: `CELAUT_TEST_BEE=/path/to/service.bee cargo
    /// test -p celaut-client --lib real_package -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "needs a .bee file"]
    async fn real_package() {
        let path = std::env::var("CELAUT_TEST_BEE").expect("set CELAUT_TEST_BEE");
        let started = std::time::Instant::now();
        let got = read_service_info_of_file(Path::new(&path)).await.unwrap();
        println!(
            "prose {:?}\narch {:?}\nfs {} bytes\nenv {:?}\nslots {:?}\nnetworks {}\nchat {:?}\nin {:?}",
            got.prose,
            got.architecture.as_ref().map(celaut_balancer::known::architecture_label),
            got.filesystem_bytes,
            got.environment,
            got.api.as_ref().map(|a| a.slot.len()),
            got.networks.len(),
            got.chat_ports(),
            started.elapsed()
        );
    }

    // --- skipping the block of the filesystem -------------------------------------------

    use bee_rpc::hash::HashAlgorithm;
    use bee_rpc::pointer::block_pointer;
    use bee_rpc::skip::{skip_buffer, SkipFilter, StreamControl};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    const ALG: HashAlgorithm = HashAlgorithm::Sha3_256;

    /// A Service whose filesystem is `fs` bytes, in pieces: what comes before the
    /// filesystem (its tag and length included), the filesystem, and what comes after.
    fn pieces(fs: usize, names: &[&str]) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut svc = service(0, names);
        svc.container.as_mut().unwrap().filesystem = vec![0xAB; fs];
        let bytes = svc.encode_to_vec();
        let start = bytes.windows(8).position(|w| w == [0xAB; 8]).unwrap();
        (
            bytes[..start].to_vec(),
            bytes[start..start + fs].to_vec(),
            bytes[start + fs..].to_vec(),
        )
    }

    fn marker(id: &[u8]) -> Buffer {
        Buffer {
            block: Some(block_pointer(id, ALG, false)),
            ..Default::default()
        }
    }

    fn chunk(data: &[u8]) -> Buffer {
        Buffer {
            chunk: Some(data.to_vec()),
            ..Default::default()
        }
    }

    /// The Buffers of a Service part as nodo sends them: the filesystem in a block, with
    /// blocks of its own inside it.
    fn block_buffers(fs: usize, names: &[&str]) -> Vec<Buffer> {
        let (before, body, after) = pieces(fs, names);
        let top = ALG.digest(&body);
        let (left, right) = body.split_at(body.len() / 2);
        let (child_a, child_b) = (ALG.digest(left), ALG.digest(right));
        let mut out = vec![
            Buffer {
                head: head(SERVICE_INDEX),
                chunk: Some(before),
                ..Default::default()
            },
            marker(&top),
            marker(&child_a),
        ];
        out.extend(left.chunks(64 * 1024).map(chunk));
        out.push(marker(&child_a));
        out.push(marker(&child_b));
        out.extend(right.chunks(64 * 1024).map(chunk));
        out.push(marker(&child_b));
        out.push(marker(&top));
        out.push(chunk(&after));
        out.push(Buffer {
            separator: Some(true),
            ..Default::default()
        });
        out
    }

    #[tokio::test]
    async fn a_package_kept_without_its_filesystem_gives_the_same_information() {
        use crate::package::Check;
        let dir = std::env::temp_dir().join(format!("celaut-info-stripped-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (whole, stripped) = (dir.join("whole.bee"), dir.join("stripped.bee"));
        let mut raw = Vec::new();
        for b in block_buffers(300_000, &["A", "B"]) {
            let record = b.encode_to_vec();
            raw.extend((record.len() as u32).to_be_bytes());
            raw.extend(record);
        }
        std::fs::write(&whole, &raw).unwrap();
        // This package says no service id, so it cannot pass `finish`: only the output of
        // the stripping check is used.
        let mut check = Check::stripping();
        check.feed(&raw).unwrap();
        let kept = check.take_output();
        // Each descriptor of the fixture carries its formal (hundreds of bytes or more).
        assert!(kept.len() < 40_000, "{} bytes", kept.len());
        std::fs::write(&stripped, kept).unwrap();
        let a = read_service_info_of_file(&whole).await.unwrap();
        let b = read_service_info_of_file(&stripped).await.unwrap();
        assert_eq!(a.filesystem_bytes, 300_000);
        assert_eq!(b.filesystem_bytes, a.filesystem_bytes);
        assert_eq!(b.environment, a.environment);
        assert_eq!(b.environment.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A", "B"]);
        assert!(!b.truncated);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A node that honours the skip requests, as the reference does: the stream is lazy, and
    /// each Buffer goes through the filter when it is asked for, so what the reader asked to
    /// skip is not sent. Gives the stream, the skipper, the ids that were asked and how many
    /// Buffers left the node.
    fn skipping_node(
        buffers: Vec<Buffer>,
    ) -> (Buffers, Skipper, Arc<Mutex<Vec<Vec<u8>>>>, Arc<AtomicUsize>) {
        let control = StreamControl::new(ALG);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let sent = Arc::new(AtomicUsize::new(0));
        let (observe, record) = (control.clone(), asked.clone());
        let skipper: Skipper = Arc::new(move |id: &[u8]| {
            record.lock().unwrap().push(id.to_vec());
            observe.observe(&skip_buffer(id, ALG))
        });
        let filter = SkipFilter::new(control);
        let count = sent.clone();
        let stream = futures::stream::unfold(
            (buffers.into_iter(), filter),
            move |(mut rest, mut filter)| {
                let count = count.clone();
                async move {
                    for buffer in rest.by_ref() {
                        if let Some(out) = filter.push(buffer) {
                            count.fetch_add(1, Ordering::SeqCst);
                            return Some((Ok(out), (rest, filter)));
                        }
                    }
                    None
                }
            },
        );
        (Box::pin(stream), skipper, asked, sent)
    }

    #[tokio::test]
    async fn the_node_is_asked_to_skip_the_filesystem_and_the_rest_is_read() {
        let fs = 8 << 20;
        let buffers = block_buffers(fs, &["API_KEY", "MODE"]);
        let total = buffers.len();
        let top = ALG.digest(&pieces(fs, &["API_KEY", "MODE"]).1);
        let (stream, skipper, asked, sent) = skipping_node(buffers);
        let info = read_service_info(stream, None, Some(skipper))
            .await
            .unwrap();
        // Everything after the filesystem is read: the variables, the interface, the networks.
        assert!(!info.truncated);
        assert_eq!(info.filesystem_bytes, fs as u64);
        let names: Vec<_> = info.environment.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["API_KEY", "MODE"]);
        assert_eq!(info.chat_ports(), vec![3030]);
        assert_eq!(info.networks.len(), 2);
        assert_eq!(info.workloads.len(), 1);
        // The request named the block of the filesystem, once, and the body did not come.
        assert_eq!(*asked.lock().unwrap(), vec![top]);
        assert_eq!(info.blocks_skipped, 1);
        let sent = sent.load(Ordering::SeqCst);
        assert!(sent < 10, "{sent} of {total} Buffers left the node");
    }

    #[tokio::test]
    async fn without_a_skipper_the_same_service_is_read_in_full() {
        let fs = 8 << 20;
        let buffers = block_buffers(fs, &["API_KEY"]);
        let total = buffers.len();
        let sent = Arc::new(AtomicUsize::new(0));
        let count = sent.clone();
        let stream: Buffers = Box::pin(tokio_stream::iter(buffers.into_iter().map(move |b| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(b)
        })));
        let info = read_service_info(stream, None, None).await.unwrap();
        assert_eq!(sent.load(Ordering::SeqCst), total);
        assert_eq!(info.blocks_skipped, 0);
        assert_eq!(info.filesystem_bytes, fs as u64);
        assert_eq!(info.environment.len(), 1);
        assert_eq!(info.chat_ports(), vec![3030]);
    }

    #[tokio::test]
    async fn a_node_that_refuses_the_request_gives_the_filesystem_and_the_result_is_the_same() {
        let fs = 4 << 20;
        let buffers = block_buffers(fs, &["API_KEY"]);
        let total = buffers.len();
        let sent = Arc::new(AtomicUsize::new(0));
        let count = sent.clone();
        let stream: Buffers = Box::pin(tokio_stream::iter(buffers.into_iter().map(move |b| {
            count.fetch_add(1, Ordering::SeqCst);
            Ok(b)
        })));
        let refusing: Skipper = Arc::new(|_: &[u8]| false);
        let info = read_service_info(stream, None, Some(refusing))
            .await
            .unwrap();
        assert_eq!(sent.load(Ordering::SeqCst), total);
        assert_eq!(info.blocks_skipped, 0);
        assert_eq!(info.environment.len(), 1);
        assert_eq!(info.chat_ports(), vec![3030]);
    }

    #[tokio::test]
    async fn a_large_field_that_is_not_a_block_is_read_and_the_node_is_not_asked() {
        // The same message with the filesystem inline, as `claude-code.bee` is not: no marker.
        let fs = 3 << 20;
        let (before, body, after) = pieces(fs, &["API_KEY"]);
        let mut parts = vec![Buffer {
            head: head(SERVICE_INDEX),
            chunk: Some(before),
            ..Default::default()
        }];
        parts.extend(body.chunks(1 << 20).map(chunk));
        parts.push(chunk(&after));
        parts.push(Buffer {
            separator: Some(true),
            ..Default::default()
        });
        let (stream, skipper, asked, _) = skipping_node(parts);
        let info = read_service_info(stream, None, Some(skipper))
            .await
            .unwrap();
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(info.blocks_skipped, 0);
        assert_eq!(info.environment.len(), 1);
        assert_eq!(info.chat_ports(), vec![3030]);
    }

    #[tokio::test]
    async fn a_small_field_is_never_asked_to_skip() {
        // Under a megabyte the bytes are cheaper than the request.
        let (before, body, after) = pieces(100_000, &["A"]);
        let top = ALG.digest(&body);
        let parts = vec![
            Buffer {
                head: head(SERVICE_INDEX),
                chunk: Some(before),
                ..Default::default()
            },
            marker(&top),
            chunk(&body),
            marker(&top),
            chunk(&after),
            Buffer {
                separator: Some(true),
                ..Default::default()
            },
        ];
        let (stream, skipper, asked, _) = skipping_node(parts);
        let info = read_service_info(stream, None, Some(skipper))
            .await
            .unwrap();
        assert!(asked.lock().unwrap().is_empty());
        assert_eq!(info.environment.len(), 1);
    }

    #[tokio::test]
    async fn blocks_that_were_open_when_the_request_arrived_close_with_the_skipped_one() {
        // The node sent the start of a child before it saw the request, and then dropped the
        // child, its end marker included, and sent only the end of the skipped block.
        let fs = 2 << 20;
        let (before, body, after) = pieces(fs, &["A", "B"]);
        let top = ALG.digest(&body);
        let child = ALG.digest(&body[..1000]);
        let parts = vec![
            Buffer {
                head: head(SERVICE_INDEX),
                chunk: Some(before),
                ..Default::default()
            },
            marker(&top),
            marker(&child),
            chunk(&body[..64 * 1024]),
            marker(&top),
            chunk(&after),
            Buffer {
                separator: Some(true),
                ..Default::default()
            },
        ];
        let ids = Arc::new(Mutex::new(Vec::new()));
        let record = ids.clone();
        let skipper: Skipper = Arc::new(move |id: &[u8]| {
            record.lock().unwrap().push(id.to_vec());
            true
        });
        let info = read_service_info(stream(parts), None, Some(skipper))
            .await
            .unwrap();
        assert_eq!(*ids.lock().unwrap(), vec![top]);
        assert_eq!(info.environment.len(), 2);
        assert_eq!(info.filesystem_bytes, fs as u64);
        assert_eq!(info.chat_ports(), vec![3030]);
    }

    #[tokio::test]
    async fn a_document_block_with_no_content_does_not_fail_the_read() {
        let service = referenced(service(10, &["A"]), document(100_000));
        let bytes = service.encode_to_vec();
        let start = bytes.windows(8).position(|w| w == b"dddddddd").unwrap();
        let top = ALG.digest(&bytes[start..start + 100_000]);
        // The file kept without the content of its blocks: the two markers, and nothing between.
        let parts = vec![
            Buffer {
                head: head(SERVICE_INDEX),
                chunk: Some(bytes[..start].to_vec()),
                ..Default::default()
            },
            marker(&top),
            marker(&top),
            chunk(&bytes[start + 100_000..]),
            Buffer {
                separator: Some(true),
                ..Default::default()
            },
        ];
        let info = read_service_info(stream(parts), None, None).await.unwrap();
        assert_eq!(info.environment.len(), 1);
        assert_eq!(info.networks.len(), 2);
        assert_eq!(info.parts_skipped, 3);
    }

    #[tokio::test]
    async fn a_node_that_never_ends_the_block_is_a_cut_service() {
        let fs = 2 << 20;
        let (before, body, _) = pieces(fs, &[]);
        let top = ALG.digest(&body);
        let parts = vec![
            Buffer {
                head: head(SERVICE_INDEX),
                chunk: Some(before),
                ..Default::default()
            },
            marker(&top),
            chunk(&[1, 2, 3]),
            Buffer {
                separator: Some(true),
                ..Default::default()
            },
        ];
        let skipper: Skipper = Arc::new(|_: &[u8]| true);
        let err = read_service_info(stream(parts), None, Some(skipper))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("cut"), "{err}");
    }
}
