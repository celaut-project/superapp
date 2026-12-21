//! Hibernate and wake an instance that the app runs, and keep its record
//! (`docs/celaut/decisions.md`).
//!
//! The node has no RPC that says "hibernated": this record is the only place that knows.
//! A wake needs the CPU and the RAM that the instance had when it was hibernated. They
//! can differ from the resources of the start, because the parent or the instance may
//! have resized it. So the app reads them from the node just before the request that
//! sets them to 0 ([`NodeSession::current_resources`]), and keeps them in the record
//! ([`InstanceRecord::awake_resources`]).
//!
//! Order of a hibernation:
//!
//! 1. Take the lock of the instance, so that no other call of this module runs on it.
//! 2. Read the current resources. If the read fails, use the last values that the app
//!    got from the node, and mark them [`ResourcesSource::LastKnown`]. If there are none,
//!    stop here: no call that changes the instance is made.
//! 3. Write them in the record, and flush the database.
//! 4. Send the hibernation. If it fails, or the node does not answer 0, write the
//!    previous values back: the record does not claim a hibernation.
//! 5. Set `hibernated_at`, and the price of the hibernated instance
//!    ([`hibernated_price`]), so that the keep-alive tops up the disk only.
//!
//! The wire has no call that reads and hibernates in one step. A resize of the instance
//! between step 2 and step 4 is not seen. The gap is small.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use celaut_balancer::descriptors::{DISK_TIME, MODIFY_RESOURCES, SCARCITY_MAX};
use celaut_proto::celaut::Peer;
use celaut_wire::Transport;

use crate::db::{
    CelautDb, DbError, HibernatedPrice, InstancePricing, InstanceRecord, Resources, ResourcesSource,
};
use crate::session::NodeSession;
use crate::ClientError;

/// Why a hibernation or a wake did not happen.
#[derive(Debug, thiserror::Error)]
pub enum HibernationError {
    /// The call to the node failed, or the node refused it. See
    /// [`ClientError::resource_refusal`].
    #[error(transparent)]
    Client(#[from] ClientError),
    /// The database could not save the record.
    #[error(transparent)]
    Db(#[from] DbError),
    /// The database has no instance with this id.
    #[error("the database has no instance with this id")]
    UnknownInstance,
    /// The instance is stopped.
    #[error("the instance is stopped")]
    Stopped,
    /// The record says that the instance is hibernated already.
    #[error("the instance is hibernated already")]
    AlreadyHibernated,
    /// The record does not say that the instance is hibernated, so there is nothing to wake.
    #[error("the instance is not hibernated")]
    NotHibernated,
    /// The app has no resources for this instance: the read failed, and the app never
    /// got a value from the node. The instance is not hibernated, because the app could
    /// not wake it with the same resources.
    #[error("the app does not know the resources of the instance, so it cannot hibernate it")]
    NoResources,
    /// The node answered the hibernation, but not with 0 for the CPU or the RAM. The
    /// record does not say that the instance is hibernated.
    #[error("the node did not confirm the hibernation")]
    NotConfirmed,
}

/// What a hibernation or a wake gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Hibernation {
    /// The resources in the record after the call: the ones that a wake sends (after a
    /// hibernation), or the ones that the instance has now (after a wake).
    pub resources: Resources,
    /// Where `resources` came from. After a hibernation, [`ResourcesSource::LastKnown`]
    /// means a guess: the UI must warn about it.
    pub source: ResourcesSource,
    /// The balance of the instance in MU after the last call, or 0 if the node gave none.
    pub balance_mu: u128,
}

type Locks = Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>;

/// The lock of one instance. It is the same for all callers in this process.
fn lock_of(instance_id: &str) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: OnceLock<Locks> = OnceLock::new();
    let mut map = LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Arc::clone(map.entry(instance_id.to_string()).or_default())
}

fn record_of(db: &CelautDb, instance_id: &str) -> Result<InstanceRecord, HibernationError> {
    db.read(|d| d.instances.get(instance_id).cloned())
        .ok_or(HibernationError::UnknownInstance)
}

/// Write the awake resources of the record and flush.
fn store(
    db: &CelautDb,
    instance_id: &str,
    resources: Option<Resources>,
    source: Option<ResourcesSource>,
    hibernated_at: Option<Option<i64>>,
) -> Result<(), HibernationError> {
    db.update(|d| match d.instances.get_mut(instance_id) {
        Some(r) => {
            r.awake_resources = resources;
            r.awake_source = source;
            if let Some(at) = hibernated_at {
                r.hibernated_at = at;
            }
            Ok(())
        }
        None => Err(HibernationError::UnknownInstance),
    })?
}

/// Hibernate the instance `instance_id` of the database, through `session`. `now` is the
/// time in Unix seconds for `hibernated_at`. Gives the resources that a wake will send.
///
/// If this gives an error, the record has the values that it had before the call.
pub async fn hibernate<T: Transport>(
    session: &NodeSession<T>,
    db: &CelautDb,
    instance_id: &str,
    now: i64,
) -> Result<Hibernation, HibernationError> {
    let lock = lock_of(instance_id);
    let _guard = lock.lock().await;
    let record = record_of(db, instance_id)?;
    if record.stopped_at.is_some() {
        return Err(HibernationError::Stopped);
    }
    if record.hibernated_at.is_some() {
        return Err(HibernationError::AlreadyHibernated);
    }
    let before = (record.awake_resources, record.awake_source);

    // The resources of this moment, not the ones of the start.
    let mut disk_space = None;
    let (resources, source) = match session.current_resources(&record.token).await {
        Ok(read) => match Resources::from_sysresources(&read.sysreq) {
            Some(r) => {
                disk_space = read.sysreq.disk_space;
                (r, ResourcesSource::ReadFromNode)
            }
            None => last_known(&record)?,
        },
        // The node refused: the hibernation would get the same refusal. Do not go on.
        Err(e) if e.resource_refusal().is_some() => return Err(e.into()),
        // No usable read (a timeout, an old node, or an all-zero answer). Use the last
        // values from the node, if there are any.
        Err(_) => last_known(&record)?,
    };

    // Save them before the request that sets them to 0 in the node.
    store(db, instance_id, Some(resources), Some(source), None)?;
    let answer = match session.hibernate(&record.token).await {
        Ok(a) => a,
        Err(e) => {
            // The record keeps its previous state. A failed write here changes nothing
            // for the caller: the error of the node is the one to show.
            let _ = store(db, instance_id, before.0, before.1, None);
            return Err(e.into());
        }
    };
    let confirmed = answer.sysreq.cpu_quota == Some(0) || answer.sysreq.mem_limit == Some(0);
    if !confirmed {
        let _ = store(db, instance_id, before.0, before.1, None);
        return Err(HibernationError::NotConfirmed);
    }
    store(
        db,
        instance_id,
        Some(resources),
        Some(source),
        Some(Some(now)),
    )?;
    // The price is a help for the keep-alive. If it fails to save, the hibernation stays,
    // and the keep-alive uses the price of the awake instance.
    let price = match (&record.pricing, disk_space) {
        (Some(pricing), Some(disk)) => hibernated_price(&session.info().peer, disk, pricing),
        _ => None,
    };
    let _ = set_price(db, instance_id, price);
    Ok(Hibernation {
        resources,
        source,
        balance_mu: answer.balance_mu,
    })
}

fn set_price(
    db: &CelautDb,
    instance_id: &str,
    price: Option<HibernatedPrice>,
) -> Result<(), DbError> {
    db.update(|d| {
        if let Some(r) = d.instances.get_mut(instance_id) {
            r.hibernated_price = price;
        }
    })
}

const GIB: u128 = 1 << 30;

/// The rate of the price `formal` that the node announced, in MU: nodo
/// `rates.rates_by_name`, the last rate with that formal, no scope and no target.
fn rate(peer: &Peer, formal: &str) -> Option<u128> {
    peer.rates
        .iter()
        .rev()
        .find(|r| {
            r.scope.is_empty()
                && r.target.is_empty()
                && r.descriptor
                    .as_ref()
                    .is_some_and(|d| celaut_wire::formal_stub::text_bytes(&d.formal) == formal.as_bytes())
        })
        .and_then(|r| r.value.as_ref())
        .and_then(|a| celaut_wire::integer_text::integer_of(a.n.trim()))
}

/// The promise `scarcity-max` of the node: the most that the price of the disk can be, as a
/// multiple of its rate (an integer of 1 or more). `None` with no promise, or a value that
/// is not one: then the caller assumes no limit (the descriptor of the promise).
fn scarcity_max(peer: &Peer) -> Option<u128> {
    let promise = peer.promises.iter().rev().find(|p| {
        p.descriptor
            .as_ref()
            .is_some_and(|d| celaut_wire::formal_stub::text_bytes(&d.formal) == SCARCITY_MAX.as_bytes())
    })?;
    let text = std::str::from_utf8(&promise.value).ok()?;
    celaut_wire::integer_text::integer_of(text).filter(|n| *n >= 1)
}

/// The price of a hibernated instance: its disk of `disk_bytes` for one period of
/// `awake.maintenance_seconds`, and the fee of the wake call. The node charges a
/// hibernated instance for its disk only (nodo `docs/PRICING.md`, "Hibernating an
/// instance"), so this is the cost of the awake instance without its CPU and RAM.
///
/// The figure is an upper bound, so that a top-up never comes late:
///
/// - The node announces the rate `disk-time` per GiB and 3600 seconds; the charge is
///   rounded up here.
/// - It multiplies by the promise `scarcity-max`, the most that the node adds when the
///   disk is scarce. With no promise there is no limit: the price is the maintenance of
///   the awake instance.
/// - It is never more than the maintenance of the awake instance (`awake`).
///
/// Gives `None` if the node advertises no disk rate (the node omits a rate of 0, or the
/// price is too small to show) or the numbers do not fit. The keep-alive then uses the
/// price of the awake instance.
pub fn hibernated_price(
    peer: &Peer,
    disk_bytes: u64,
    awake: &InstancePricing,
) -> Option<HibernatedPrice> {
    let disk_rate = rate(peer, DISK_TIME)?;
    let seconds = u128::from(awake.maintenance_seconds);
    let awake_mu: u128 = awake.maintenance_mu.trim().parse().ok()?;
    let disk = match scarcity_max(peer) {
        Some(scarcity) => disk_rate
            .checked_mul(scarcity)?
            .checked_mul(u128::from(disk_bytes))?
            .checked_mul(seconds)?
            .div_ceil(GIB * 3600)
            .min(awake_mu),
        None => awake_mu,
    };
    Some(HibernatedPrice {
        disk_maintenance_mu: disk.to_string(),
        wake_fee_mu: rate(peer, MODIFY_RESOURCES)
            .map(|f| f.to_string())
            .unwrap_or_default(),
    })
}

fn last_known(record: &InstanceRecord) -> Result<(Resources, ResourcesSource), HibernationError> {
    record
        .awake_resources
        .map(|r| (r, ResourcesSource::LastKnown))
        .ok_or(HibernationError::NoResources)
}

/// Wake the instance `instance_id` with the resources of its record: `cpu_quota`,
/// `cpu_period` and `mem_limit` together. When the node accepts, `hibernated_at` is
/// cleared and the record keeps the resources of the answer. If the call fails or the
/// node refuses it (for example, it has no room), the record stays hibernated, with the
/// same resources.
pub async fn wake<T: Transport>(
    session: &NodeSession<T>,
    db: &CelautDb,
    instance_id: &str,
) -> Result<Hibernation, HibernationError> {
    let lock = lock_of(instance_id);
    let _guard = lock.lock().await;
    let record = record_of(db, instance_id)?;
    if record.stopped_at.is_some() {
        return Err(HibernationError::Stopped);
    }
    if record.hibernated_at.is_none() {
        return Err(HibernationError::NotHibernated);
    }
    let stored = record
        .awake_resources
        .ok_or(HibernationError::NoResources)?;
    let answer = session
        .wake(&record.token, &stored.to_sysresources())
        .await?;
    // What the node says it has now. If the answer has no usable value, keep the stored
    // ones: the node accepted them.
    let (resources, source) = match Resources::from_sysresources(&answer.sysreq) {
        Some(r) => (r, ResourcesSource::LastKnown),
        None => (
            stored,
            record.awake_source.unwrap_or(ResourcesSource::LastKnown),
        ),
    };
    store(db, instance_id, Some(resources), Some(source), Some(None))?;
    // A wake is not a top-up, and a top-up is not a wake: the price of the awake
    // instance applies again only now.
    let _ = set_price(db, instance_id, None);
    Ok(Hibernation {
        resources,
        source,
        balance_mu: answer.balance_mu,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use celaut_proto::celaut::{Descriptor, Policy};

    fn peer(value: &str) -> Peer {
        Peer {
            promises: vec![Policy {
                descriptor: Some(Descriptor {
                    formal: celaut_wire::formal_stub::from_text(SCARCITY_MAX.as_bytes()),
                    ..Default::default()
                }),
                value: value.as_bytes().to_vec(),
            }],
            ..Default::default()
        }
    }

    /// Rule 5.2: the value of a rate is an integer with no leading zero.
    #[test]
    fn a_rate_has_no_leading_zero() {
        use celaut_proto::celaut::{Amount, Rate};
        let with = |n: &str| Peer {
            rates: vec![Rate {
                descriptor: Some(Descriptor {
                    formal: celaut_wire::formal_stub::from_text(DISK_TIME.as_bytes()),
                    ..Default::default()
                }),
                value: Some(Amount { n: n.into() }),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(rate(&with("12"), DISK_TIME), Some(12));
        for bad in ["012", "00", "+12", "1_2", ""] {
            assert_eq!(rate(&with(bad), DISK_TIME), None, "{bad:?}");
        }
    }

    /// Owner rule Q11: a number of a promise is ASCII digits only.
    #[test]
    fn scarcity_max_is_ascii_digits_only() {
        assert_eq!(scarcity_max(&peer("12")), Some(12));
        // Arabic-Indic one and two (U+0661 U+0662), a sign, an underscore, spaces.
        for bad in ["\u{661}\u{662}", "+12", "1_2", " 12", "12 ", "0", "", "012", "00"] {
            assert_eq!(scarcity_max(&peer(bad)), None, "{bad:?}");
        }
    }
}
