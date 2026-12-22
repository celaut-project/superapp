//! The resources and the benchmarks of a list of `Quantity`, in the local form that the
//! filter reads: the port of the read side of `nodo:src/utils/quantities.py`
//! (`read_resources`, `read_benchmarks`, `of_container`, `announcement_of`). A quantity is
//! known only by the formal of its descriptor.

use std::collections::{BTreeMap, BTreeSet};

use celaut_proto::celaut::service::container::Resources;
use celaut_proto::celaut::{ArchitectureResources, Descriptor, Quantity};

use crate::descriptors::{BENCHMARKS, CPU, DEVICE_MEMORY, DISK, MEMORY};

/// The period of the CPU formal, in microseconds (`quantities.CPU_PERIOD_US`).
pub const CPU_PERIOD_US: u64 = 100_000;

/// One score of a benchmark (nodo `protos/registry.proto`: `Score`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Score {
    pub key: String,
    pub value: Option<u64>,
}

/// The local form of a list of resources and scores (nodo `protos/registry.proto`:
/// `Sysresources`). It is not on the wire.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sysresources {
    pub blkio_weight: Option<u64>,
    pub cpu_period: Option<u64>,
    pub cpu_quota: Option<u64>,
    pub mem_limit: Option<u64>,
    pub disk_space: Option<u64>,
    pub benchmark: Vec<Score>,
}

/// A list of quantities that nodo refuses (`quantities.QuantityError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuantityError(pub String);

/// The authoring text of the formal of `q`, or `None` for a formal that is not flat (it has a reference).
fn formal_of(q: &Quantity) -> Option<Vec<u8>> {
    q.descriptor.as_ref().map_or_else(|| Some(Vec::new()), |d| crate::flat::authoring(&d.formal))
}

/// `quantities._check_formal`.
fn check_formal(
    q: &Quantity,
    place: &str,
    seen: &mut BTreeSet<Vec<u8>>,
) -> Result<Vec<u8>, QuantityError> {
    let Some(formal) = formal_of(q) else {
        return Err(QuantityError(format!(
            "A quantity in {place} has a formal that cannot be read."
        )));
    };
    if formal.is_empty() {
        return Err(QuantityError(format!(
            "A quantity in {place} has no formal."
        )));
    }
    if !seen.insert(formal.clone()) {
        return Err(QuantityError(format!(
            "Two quantities in {place} have the same formal."
        )));
    }
    Ok(formal)
}

fn benchmark_key(formal: &[u8]) -> Option<&'static str> {
    BENCHMARKS
        .iter()
        .find(|(_, f)| f.as_bytes() == formal)
        .map(|(k, _)| *k)
}

fn is_resource(formal: &[u8]) -> bool {
    [CPU, MEMORY, DISK, DEVICE_MEMORY]
        .iter()
        .any(|f| f.as_bytes() == formal)
}

/// `quantities.read_resources`: the resources of `quantities` into `out`. The memory of a
/// device is known, but the local form does not hold it.
pub fn read_resources(
    quantities: &[Quantity],
    place: &str,
    out: &mut Sysresources,
) -> Result<(), QuantityError> {
    let mut seen = BTreeSet::new();
    for q in quantities {
        let formal = check_formal(q, place, &mut seen)?;
        if benchmark_key(&formal).is_some() {
            return Err(QuantityError(format!(
                "A formal of a benchmark is not valid in {place}."
            )));
        }
        if formal == CPU.as_bytes() {
            if let Some(value) = q.value {
                out.cpu_period = Some(CPU_PERIOD_US);
                out.cpu_quota = Some(value.saturating_mul(CPU_PERIOD_US / 1000));
            }
        } else if formal == MEMORY.as_bytes() {
            if q.value.is_some() {
                out.mem_limit = q.value;
            }
        } else if formal == DISK.as_bytes() {
            if q.value.is_some() {
                out.disk_space = q.value;
            }
        } else if formal != DEVICE_MEMORY.as_bytes() {
            return Err(QuantityError(format!(
                "A quantity in {place} has a formal that this node does not know."
            )));
        }
    }
    Ok(())
}

/// `quantities.read_benchmarks`: the scores of `quantities` into `out.benchmark`, sorted by key.
pub fn read_benchmarks(
    quantities: &[Quantity],
    place: &str,
    out: &mut Sysresources,
) -> Result<(), QuantityError> {
    let mut seen = BTreeSet::new();
    let mut scores = BTreeMap::new();
    for q in quantities {
        let formal = check_formal(q, place, &mut seen)?;
        let Some(key) = benchmark_key(&formal) else {
            if is_resource(&formal) {
                return Err(QuantityError(format!(
                    "A formal of a resource is not valid in {place}."
                )));
            }
            return Err(QuantityError(format!(
                "A quantity in {place} has a formal that this node does not know."
            )));
        };
        if let Some(value) = q.value {
            scores.insert(key, value);
        }
    }
    out.benchmark
        .extend(scores.into_iter().map(|(key, value)| Score {
            key: key.to_string(),
            value: Some(value),
        }));
    Ok(())
}

/// `quantities.cpu_millis`: the CPU of `sys` in thousandths of one core, or `None` with no
/// quota. nodo rounds up `cpu_quota * 1000 / period` in floating point; this is the exact
/// integer of that (the same below 2^53).
pub fn cpu_millis(sys: &Sysresources) -> Option<u64> {
    let quota = sys.cpu_quota.filter(|q| *q != 0)?;
    let period = sys.cpu_period.filter(|p| *p != 0).unwrap_or(CPU_PERIOD_US);
    let millis = (u128::from(quota) * 1000).div_ceil(u128::from(period));
    Some(u64::try_from(millis).unwrap_or(u64::MAX))
}

/// `quantities.resource`: a quantity of the resource of `formal`.
/// The formal is flat. The wire crate writes it with the bibliography of the message when it sends it. A reader
/// compares the structure of the formal only (`quantities._check_formal`), so tags and prose are not set.
fn resource(formal: &str, value: u64) -> Quantity {
    Quantity {
        descriptor: Some(Descriptor {
            formal: crate::flat::from_authoring(formal.as_bytes()),
            ..Default::default()
        }),
        value: Some(value),
    }
}

/// `quantities.resource_quantities`: the CPU, the memory and the disk of `sys` as
/// quantities, the fields that are set and not 0 only.
pub fn resource_quantities(sys: &Sysresources) -> Vec<Quantity> {
    let mut out = Vec::new();
    if let Some(millis) = cpu_millis(sys) {
        out.push(resource(CPU, millis));
    }
    if let Some(mem) = sys.mem_limit.filter(|m| *m != 0) {
        out.push(resource(MEMORY, mem));
    }
    if let Some(disk) = sys.disk_space.filter(|d| *d != 0) {
        out.push(resource(DISK, disk));
    }
    out
}

/// `quantities.announcement_of`: what a node announced for one architecture.
pub fn announcement_of(entry: &ArchitectureResources) -> Result<Sysresources, QuantityError> {
    let mut out = Sysresources::default();
    read_resources(
        &entry.resources,
        "ArchitectureResources.resources",
        &mut out,
    )?;
    read_benchmarks(
        &entry.benchmarks,
        "ArchitectureResources.benchmarks",
        &mut out,
    )?;
    Ok(out)
}

/// `quantities.of_container`: `(at_init, at_most)` of a `Container.Resources`. The scores of
/// `benchmarks` are in `at_init.benchmark`; `at_most` has no scores.
pub fn of_container(resources: &Resources) -> Result<(Sysresources, Sysresources), QuantityError> {
    let mut at_init = Sysresources::default();
    read_resources(&resources.at_init, "resources.at_init", &mut at_init)?;
    read_benchmarks(&resources.benchmarks, "resources.benchmarks", &mut at_init)?;
    let mut at_most = Sysresources::default();
    read_resources(&resources.at_most, "resources.at_most", &mut at_most)?;
    Ok((at_init, at_most))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resources_read_back_as_they_were_written() {
        // nodo `resource_quantities` then `read_resources`: the CPU in millicores rounds up.
        let sys = Sysresources {
            cpu_quota: Some(150_001),
            cpu_period: Some(100_000),
            mem_limit: Some(1 << 30),
            disk_space: Some(0),
            ..Default::default()
        };
        let quantities = resource_quantities(&sys);
        assert_eq!(quantities.len(), 2);
        assert_eq!(quantities[0].value, Some(1501));
        let mut out = Sysresources::default();
        read_resources(&quantities, "test", &mut out).unwrap();
        assert_eq!(out.cpu_quota, Some(150_100));
        assert_eq!(out.cpu_period, Some(CPU_PERIOD_US));
        assert_eq!(out.mem_limit, Some(1 << 30));
        assert_eq!(out.disk_space, None);
        assert_eq!(cpu_millis(&Sysresources::default()), None);
    }
}
