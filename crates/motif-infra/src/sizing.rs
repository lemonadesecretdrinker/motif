//! Capacity checks: does each cluster have room for what it runs, after
//! losing the hosts it must tolerate?
//!
//! For every cluster (any type that is an infrastructure cluster, so VCF
//! vSphere clusters too) it takes the host count and host size, from the
//! cluster's own attributes or from the hosts it contains, removes
//! `failures_to_tolerate` hosts, and compares what is left with the vCPU,
//! memory and storage of the virtual machines and platform services the
//! cluster or its hosts run. Anything the model does not say is assumed and
//! the assumption is reported, so the check never passes silently on
//! missing data.

use crate::t;
use motif_meta::quantity::Quantity;
use motif_meta::Value;
use motif_model::{security::Actor, Concept, Model, ObjectId};

/// vCPU per physical core assumed when the cluster does not say.
pub const DEFAULT_CPU_RATIO: f64 = 4.0;
/// Hosts a cluster must survive losing when it does not say.
pub const DEFAULT_FAILURES: f64 = 1.0;
/// Use above this share is a warning.
pub const WARN_AT: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Ok,
    Assumed,
    Warning,
    Over,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub severity: Severity,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClusterSizing {
    pub id: ObjectId,
    pub name: String,
    pub hosts: f64,
    pub usable_hosts: f64,
    pub vcpu_capacity: f64,
    pub vcpu_demand: f64,
    /// In GB.
    pub memory_capacity: f64,
    pub memory_demand: f64,
    /// In TB, from datastores in the cluster or host storage.
    pub storage_capacity: f64,
    pub storage_demand: f64,
    pub lines: Vec<Line>,
}

impl ClusterSizing {
    pub fn worst(&self) -> Severity {
        self.lines
            .iter()
            .map(|l| l.severity)
            .max()
            .unwrap_or(Severity::Ok)
    }
}

fn qty(c: &Concept, k: &str, unit: &str) -> Option<f64> {
    let v = match c.attributes.get(k)? {
        Value::Integer(i) => return Some(*i as f64),
        Value::String(s) => s,
        _ => return None,
    };
    let default = if unit.is_empty() { None } else { Some(unit) };
    let q = Quantity::parse(v, default)?;
    if unit.is_empty() {
        Some(q.value)
    } else {
        q.to(unit)
    }
}

fn fmt(n: f64) -> String {
    if (n - n.round()).abs() < 0.05 {
        format!("{}", n.round() as i64)
    } else {
        format!("{n:.1}")
    }
}

/// Size every cluster in the model.
pub fn check(model: &Model, actor: &Actor) -> Vec<ClusterSizing> {
    let reg = model.registry();
    let all: Vec<&Concept> = model.visible(actor).collect();
    let is = |c: &Concept, ty: &str| reg.is_a(&c.ty, &t(ty));
    let get = |id: &ObjectId| all.iter().find(|c| &c.id == id).copied();
    let targets = |src: &ObjectId, rel: &str| -> Vec<&Concept> {
        all.iter()
            .filter(|r| r.endpoints.as_ref().is_some_and(|e| &e.source == src) && is(r, rel))
            .filter_map(|r| get(&r.endpoints.as_ref().unwrap().target))
            .collect()
    };
    let mut out = vec![];
    for cl in all
        .iter()
        .filter(|c| c.endpoints.is_none() && is(c, "Cluster"))
    {
        let mut lines = vec![];
        let hosts_in: Vec<&Concept> = targets(&cl.id, "Contains")
            .into_iter()
            .filter(|c| is(c, "Host"))
            .collect();
        let stated = qty(cl, "hosts", "");
        let hosts = match (stated, hosts_in.len()) {
            (Some(n), 0) => n,
            (Some(n), k) if (n - k as f64).abs() > 0.5 => {
                lines.push(Line {
                    severity: Severity::Warning,
                    message: format!(
                        "The cluster says {} hosts but holds {k}. Using {k}.",
                        fmt(n)
                    ),
                });
                k as f64
            }
            (_, k) if k > 0 => k as f64,
            _ => {
                lines.push(Line {
                    severity: Severity::Assumed,
                    message: "No host count. Set `hosts` or add the hosts.".into(),
                });
                0.0
            }
        };
        let avg = |k: &str, unit: &str| -> Option<f64> {
            let v: Vec<f64> = hosts_in.iter().filter_map(|h| qty(h, k, unit)).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        let per_host = |cluster_key: &str, host_key: &str, unit: &str| {
            qty(cl, cluster_key, unit).or_else(|| avg(host_key, unit))
        };
        let cores = per_host("host_cores", "cores", "");
        let memory = per_host("host_memory", "memory", "GB");
        let host_storage = per_host("host_storage", "storage", "TB");
        let ftt = qty(cl, "failures_to_tolerate", "").unwrap_or_else(|| {
            lines.push(Line {
                severity: Severity::Assumed,
                message: format!(
                    "No failures to tolerate stated. Assuming {}.",
                    fmt(DEFAULT_FAILURES)
                ),
            });
            DEFAULT_FAILURES
        });
        let ratio = qty(cl, "cpu_ratio", "").unwrap_or(DEFAULT_CPU_RATIO);
        let usable = (hosts - ftt).max(0.0);
        // What runs on the cluster or its hosts.
        let mut runs: Vec<&Concept> = targets(&cl.id, "Hosts");
        for h in &hosts_in {
            runs.extend(targets(&h.id, "Hosts"));
        }
        runs.retain(|c| is(c, "VirtualMachine") || is(c, "PlatformService"));
        runs.sort_by(|a, b| a.id.cmp(&b.id));
        runs.dedup_by(|a, b| a.id == b.id);
        let demand = |k: &str, unit: &str| -> (f64, usize) {
            let mut sum = 0.0;
            let mut missing = 0;
            for r in &runs {
                let n = qty(r, "nodes", "").unwrap_or(1.0);
                match qty(r, k, unit) {
                    Some(v) => sum += v * n,
                    None => missing += 1,
                }
            }
            (sum, missing)
        };
        let (vcpu_demand, vcpu_missing) = demand("vcpu", "");
        let (memory_demand, mem_missing) = demand("memory", "GB");
        let (storage_gb, _) = demand("storage", "GB");
        let storage_demand = storage_gb / 1000.0;
        let datastores: Vec<&Concept> = targets(&cl.id, "Contains")
            .into_iter()
            .filter(|c| is(c, "Datastore"))
            .collect();
        let ds_cap: f64 = datastores
            .iter()
            .filter_map(|d| qty(d, "capacity", "TB"))
            .sum();
        let storage_capacity = if ds_cap > 0.0 {
            ds_cap
        } else {
            host_storage.map(|s| s * hosts).unwrap_or(0.0)
        };
        let vcpu_capacity = cores.map(|c| c * usable * ratio).unwrap_or(0.0);
        let memory_capacity = memory.map(|m| m * usable).unwrap_or(0.0);
        if !runs.is_empty() && (vcpu_missing > 0 || mem_missing > 0) {
            lines.push(Line {
                severity: Severity::Assumed,
                message: format!(
                    "{} of {} workloads have no vCPU or memory stated; they count as zero.",
                    vcpu_missing.max(mem_missing),
                    runs.len()
                ),
            });
        }
        let mut compare = |what: &str, unit: &str, need: f64, have: f64, known: bool| {
            if need == 0.0 {
                return;
            }
            if !known {
                lines.push(Line {
                    severity: Severity::Assumed,
                    message: format!(
                        "{what}: needs {} {unit}, but the host size is not stated.",
                        fmt(need)
                    ),
                });
                return;
            }
            let share = if have > 0.0 {
                need / have
            } else {
                f64::INFINITY
            };
            let (severity, verdict) = if share > 1.0 {
                (Severity::Over, "over capacity")
            } else if share > WARN_AT {
                (Severity::Warning, "tight")
            } else {
                (Severity::Ok, "fits")
            };
            lines.push(Line {
                severity,
                message: format!(
                    "{what}: needs {} of {} {unit} with {} host(s) down ({}%): {verdict}.",
                    fmt(need),
                    fmt(have),
                    fmt(ftt),
                    if share.is_finite() {
                        fmt(share * 100.0)
                    } else {
                        "∞".into()
                    }
                ),
            });
        };
        compare("vCPU", "vCPU", vcpu_demand, vcpu_capacity, cores.is_some());
        compare(
            "Memory",
            "GB",
            memory_demand,
            memory_capacity,
            memory.is_some(),
        );
        compare(
            "Storage",
            "TB",
            storage_demand,
            storage_capacity,
            ds_cap > 0.0 || host_storage.is_some(),
        );
        if hosts > 0.0 && usable < 1.0 {
            lines.push(Line {
                severity: Severity::Over,
                message: format!(
                    "{} host(s) cannot tolerate {} failure(s).",
                    fmt(hosts),
                    fmt(ftt)
                ),
            });
        }
        out.push(ClusterSizing {
            id: cl.id.clone(),
            name: cl.name.clone(),
            hosts,
            usable_hosts: usable,
            vcpu_capacity,
            vcpu_demand,
            memory_capacity,
            memory_demand,
            storage_capacity,
            storage_demand,
            lines,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vcf;
    use motif_model::Concept;

    fn with(mut c: Concept, attrs: &[(&str, &str)]) -> Concept {
        for (k, v) in attrs {
            c.attributes.insert((*k).into(), Value::String((*v).into()));
        }
        c
    }

    #[test]
    fn checks_capacity_after_failures() {
        let cl = with(
            Concept::element(vcf::t("VsphereCluster"), "Workload").with_id("cl"),
            &[
                ("hosts", "4"),
                ("host_cores", "32"),
                ("host_memory", "1 TiB"),
                ("failures_to_tolerate", "1"),
                ("cpu_ratio", "2"),
            ],
        );
        let ds = with(
            Concept::element(vcf::t("VsanDatastore"), "vSAN").with_id("ds"),
            &[("capacity", "20 TB")],
        );
        let mut items = vec![cl, ds];
        items.push(
            Concept::relationship(crate::t("Contains"), "cl".into(), "ds".into()).with_id("r0"),
        );
        for i in 0..10 {
            let id = format!("vm{i}");
            items.push(with(
                Concept::element(crate::t("VirtualMachine"), &id).with_id(id.as_str()),
                &[("vcpu", "16"), ("memory", "256 GB"), ("storage", "500")],
            ));
            items.push(
                Concept::relationship(crate::t("Hosts"), "cl".into(), id.as_str().into())
                    .with_id(format!("r{}", i + 1)),
            );
        }
        let (m, a) = vcf::tests::build(items);
        let r = check(&m, &a);
        assert_eq!(r.len(), 1);
        let c = &r[0];
        assert_eq!(c.usable_hosts, 3.0);
        assert_eq!(c.vcpu_capacity, 3.0 * 32.0 * 2.0);
        assert_eq!(c.vcpu_demand, 160.0);
        // 2560 GB needed of 3 x 1099.5 GB.
        assert_eq!(c.worst(), Severity::Warning, "{:?}", c.lines);
        assert!(
            c.lines
                .iter()
                .any(|l| l.message.starts_with("Storage: needs 5 of 20 TB")),
            "{:?}",
            c.lines
        );
    }

    #[test]
    fn says_what_it_assumed() {
        let (m, a) = vcf::tests::build(vcf::blueprint(vcf::Blueprint::SingleSiteMinimal, "m"));
        let r = check(&m, &a);
        assert!(!r.is_empty());
        assert!(
            r[0].lines.iter().all(|l| l.severity != Severity::Over),
            "{:?}",
            r[0].lines
        );
        let (m, a) = vcf::tests::build(vec![
            Concept::element(crate::t("Cluster"), "Bare").with_id("c")
        ]);
        let r = check(&m, &a);
        assert!(r[0].lines.iter().any(|l| l.severity == Severity::Assumed));
    }
}
