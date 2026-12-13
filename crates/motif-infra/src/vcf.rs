//! VMware Cloud Foundation (VCF) 9 as a vendor pack on the infrastructure
//! language. Each VCF type specialises an infrastructure type, so it keeps
//! that type's rules, attributes, grain and core concept, and translates to
//! ArchiMate, C4 or SysML exactly as the infrastructure type does (the VCF
//! type name is kept so a round trip restores it).
//!
//! Hierarchy, as VCF 9 uses it: a fleet shares VCF Operations and VCF
//! Automation across one or more instances; an instance has one management
//! domain and one or more workload domains; domains hold vSphere clusters of
//! ESXi hosts.
//!
//! [`blueprint`] builds the five design blueprints of the VCF 9 Design Guide
//! as typed model fragments, with their key design decisions. Host counts
//! and sizes are starting values for the design to confirm, marked as such.

use crate::{infra_type, InfraType, PREFIX as INFRA};
use indexmap::IndexMap;
use motif_meta::mapping::MappingTable;
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, TypeRef, Value, ValueType,
};
use motif_model::{Concept, ObjectId, Property};
use std::sync::Arc;

pub const PREFIX: &str = "vcf";
pub const VERSION: &str = "9.0";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

/// (VCF type, infrastructure type it specialises, meaning)
pub const TYPES: &[(&str, &str, &str)] = &[
    (
        "Fleet",
        "ManagementScope",
        "VCF instances that share VCF Operations and VCF Automation",
    ),
    (
        "Instance",
        "Platform",
        "One VCF deployment: a management domain and its workload domains",
    ),
    (
        "ManagementDomain",
        "Domain",
        "The domain that runs the instance's management components",
    ),
    (
        "WorkloadDomain",
        "Domain",
        "A domain that runs workloads, with its own vCenter and lifecycle",
    ),
    (
        "VsphereCluster",
        "Cluster",
        "A vSphere cluster of ESXi hosts",
    ),
    (
        "NsxEdgeCluster",
        "Cluster",
        "NSX Edge nodes that run the gateways' routing and services",
    ),
    ("EsxiHost", "Host", "A server running ESXi"),
    (
        "VCenter",
        "PlatformService",
        "vCenter: manages one domain's clusters and hosts",
    ),
    (
        "NsxManager",
        "PlatformService",
        "NSX Manager: manages one domain's networks and security",
    ),
    (
        "SddcManager",
        "PlatformService",
        "SDDC Manager: builds and updates the instance",
    ),
    (
        "VcfOperations",
        "PlatformService",
        "VCF Operations: monitoring, capacity and fleet management",
    ),
    (
        "VcfAutomation",
        "PlatformService",
        "VCF Automation: the self-service portal",
    ),
    (
        "VcfOperationsForLogs",
        "PlatformService",
        "VCF Operations for logs: log collection and search",
    ),
    (
        "Tier0Gateway",
        "Gateway",
        "NSX Tier-0 gateway: routes between NSX and the physical network",
    ),
    (
        "Tier1Gateway",
        "Gateway",
        "NSX Tier-1 gateway: routes between segments for a tenant or app",
    ),
    ("NsxSegment", "Segment", "An NSX overlay or VLAN segment"),
    (
        "VsanDatastore",
        "Datastore",
        "A vSAN datastore made from the cluster's own disks",
    ),
];

/// Attributes VCF adds on top of the infrastructure ones.
fn properties(name: &str) -> Vec<PropertyDef> {
    let p = |n: &str, value_type| PropertyDef {
        name: n.into(),
        value_type,
        default: None,
    };
    match name {
        "VsanDatastore" => vec![p(
            "architecture",
            ValueType::Enum {
                literals: vec!["osa".into(), "esa".into()],
            },
        )],
        "NsxSegment" => vec![p(
            "transport",
            ValueType::Enum {
                literals: vec!["overlay".into(), "vlan".into()],
            },
        )],
        "Tier0Gateway" => vec![p(
            "ha_mode",
            ValueType::Enum {
                literals: vec!["active_active".into(), "active_standby".into()],
            },
        )],
        _ => vec![],
    }
}

pub fn package() -> Arc<MetamodelPackage> {
    let infra = crate::package();
    let mut concepts = IndexMap::new();
    for &(name, sup, _) in TYPES {
        concepts.insert(
            t(name),
            ConceptType {
                id: t(name),
                name: name.into(),
                kind: ConceptKind::Element,
                is_abstract: false,
                supertypes: vec![TypeRef::new(INFRA, sup)],
                properties: properties(name),
            },
        );
    }
    Arc::new(MetamodelPackage {
        prefix: PREFIX.into(),
        name: "VMware Cloud Foundation".into(),
        version: VERSION.into(),
        concepts,
        // The infrastructure rules, so a connector from a VCF element offers
        // the same relationships as from the type it specialises.
        relationships: infra.relationships.clone(),
        viewpoints: vec![],
    })
}

/// Each VCF type lands on the core as the infrastructure type it specialises.
pub fn mapping() -> MappingTable {
    let types: Vec<(&str, &InfraType)> = TYPES
        .iter()
        .map(|&(n, sup, _)| (n, infra_type(sup).expect("known infrastructure type")))
        .collect();
    let mut m = crate::mapping_for(PREFIX, &|n| t(n), types);
    // Relationships are infrastructure ones; the VCF table needs none.
    m.relations.clear();
    for e in &mut m.elements {
        if let Some(&(_, _, meaning)) = TYPES
            .iter()
            .find(|(n, ..)| *n == e.language_type.local_name())
        {
            e.note = meaning.into();
        }
    }
    m
}

/// The design blueprints of the VCF 9 Design Guide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blueprint {
    SingleSiteMinimal,
    SingleSite,
    MultiSiteOneRegion,
    MultiSiteMultiRegion,
    OneRegionPlusRegions,
}

impl Blueprint {
    pub const ALL: [Blueprint; 5] = [
        Blueprint::SingleSiteMinimal,
        Blueprint::SingleSite,
        Blueprint::MultiSiteOneRegion,
        Blueprint::MultiSiteMultiRegion,
        Blueprint::OneRegionPlusRegions,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Blueprint::SingleSiteMinimal => "vcf-single-site-minimal",
            Blueprint::SingleSite => "vcf-single-site",
            Blueprint::MultiSiteOneRegion => "vcf-multi-site-one-region",
            Blueprint::MultiSiteMultiRegion => "vcf-multi-site-multi-region",
            Blueprint::OneRegionPlusRegions => "vcf-one-region-plus-regions",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Blueprint::SingleSiteMinimal => "VCF fleet in a single site with minimal footprint",
            Blueprint::SingleSite => "VCF fleet in a single site",
            Blueprint::MultiSiteOneRegion => "VCF fleet with multiple sites in a single region",
            Blueprint::MultiSiteMultiRegion => {
                "VCF fleet with multiple sites across multiple regions"
            }
            Blueprint::OneRegionPlusRegions => {
                "VCF fleet with multiple sites in a single region plus additional regions"
            }
        }
    }

    /// When to choose it, and what it costs: what the design partner says
    /// when it proposes the blueprint.
    pub fn trade_off(self) -> &'static str {
        match self {
            Blueprint::SingleSiteMinimal => "Least hardware: management and workloads share one cluster. No site failure protection, and management competes with workloads.",
            Blueprint::SingleSite => "Management apart from workloads in one site. Survives host failures, not a site failure.",
            Blueprint::MultiSiteOneRegion => "Clusters stretched over two sites in one region. Survives a site failure with no data loss, but needs low-latency links and a witness.",
            Blueprint::MultiSiteMultiRegion => "An instance per region, with recovery between regions. Survives a region failure, at the cost of a second full instance and recovery tooling.",
            Blueprint::OneRegionPlusRegions => "A stretched primary region plus instances in other regions for local workloads or recovery. Most resilient and most costly.",
        }
    }
}

struct Builder {
    prefix: String,
    items: Vec<Concept>,
    n: usize,
}

impl Builder {
    fn id(&mut self, hint: &str) -> ObjectId {
        self.n += 1;
        ObjectId(format!("{}-{hint}-{}", self.prefix, self.n))
    }

    fn el(&mut self, ty: TypeRef, name: &str, attrs: &[(&str, Value)]) -> ObjectId {
        let id = self.id(&ty.local_name().to_lowercase());
        let mut c = Concept::element(ty, name).with_id(id.clone());
        for (k, v) in attrs {
            c.attributes.insert((*k).into(), v.clone());
        }
        if !attrs.is_empty() {
            c.properties.push(Property {
                key: "motif:source".into(),
                value: "Starting value from the VCF blueprint: confirm against the VCF 9 Design Guide and your sizing".into(),
            });
        }
        self.items.push(c);
        id
    }

    fn vcf(&mut self, ty: &str, name: &str, attrs: &[(&str, Value)]) -> ObjectId {
        self.el(t(ty), name, attrs)
    }

    fn infra(&mut self, ty: &str, name: &str) -> ObjectId {
        self.el(crate::t(ty), name, &[])
    }

    fn rel(&mut self, ty: TypeRef, s: &ObjectId, d: &ObjectId) {
        let id = self.id("r");
        self.items
            .push(Concept::relationship(ty, s.clone(), d.clone()).with_id(id));
    }

    fn contains(&mut self, s: &ObjectId, d: &ObjectId) {
        self.rel(crate::t("Contains"), s, d);
    }

    fn decision(
        &mut self,
        name: &str,
        justification: &str,
        implication: &str,
        alternatives: &str,
    ) -> ObjectId {
        let id = self.id("decision");
        let mut c = Concept::element(TypeRef::new("core", "Decision"), name).with_id(id.clone());
        for (k, v) in [
            ("justification", justification),
            ("implication", implication),
            ("alternatives", alternatives),
        ] {
            c.attributes.insert(k.into(), Value::String(v.into()));
        }
        self.items.push(c);
        id
    }

    fn requirement(&mut self, name: &str, quality: &str) -> ObjectId {
        let id = self.id("requirement");
        let mut c = Concept::element(TypeRef::new("core", "Requirement"), name).with_id(id.clone());
        c.attributes
            .insert("quality".into(), Value::String(quality.into()));
        self.items.push(c);
        id
    }

    fn satisfies(&mut self, s: &ObjectId, req: &ObjectId) {
        self.rel(TypeRef::new("core", "Satisfaction"), s, req);
    }

    /// A domain with its vCenter, NSX Manager and one cluster of `hosts`
    /// ESXi hosts on vSAN.
    fn domain(
        &mut self,
        instance: &ObjectId,
        ty: &str,
        name: &str,
        hosts: i64,
        stretched: bool,
    ) -> (ObjectId, ObjectId) {
        let d = self.vcf(ty, name, &[]);
        self.contains(instance, &d);
        let vc = self.vcf("VCenter", &format!("{name} vCenter"), &[]);
        let nsx = self.vcf(
            "NsxManager",
            &format!("{name} NSX Manager"),
            &[("nodes", Value::String("3".into()))],
        );
        self.contains(&d, &vc);
        self.contains(&d, &nsx);
        let mut attrs = vec![
            ("hosts", Value::String(hosts.to_string())),
            ("failures_to_tolerate", Value::String("1".into())),
        ];
        if stretched {
            attrs.push(("stretched", Value::Boolean(true)));
        }
        let cl = self.vcf("VsphereCluster", &format!("{name} cluster"), &attrs);
        self.contains(&d, &cl);
        let ds = self.vcf("VsanDatastore", &format!("{name} vSAN"), &[]);
        self.contains(&cl, &ds);
        self.rel(crate::t("Manages"), &vc, &cl);
        self.rel(crate::t("Hosts"), &cl, &vc);
        self.rel(crate::t("Hosts"), &cl, &nsx);
        (d, cl)
    }

    /// An instance with its management domain, SDDC Manager, and `workload`
    /// workload domains.
    fn instance(
        &mut self,
        fleet: &ObjectId,
        name: &str,
        mgmt_hosts: i64,
        workload: usize,
        stretched: bool,
    ) -> (ObjectId, ObjectId) {
        let i = self.vcf("Instance", name, &[]);
        self.rel(crate::t("Member"), fleet, &i);
        let (mgmt, mgmt_cl) = self.domain(
            &i,
            "ManagementDomain",
            &format!("{name} management"),
            mgmt_hosts,
            stretched,
        );
        let sddc = self.vcf("SddcManager", &format!("{name} SDDC Manager"), &[]);
        self.contains(&mgmt, &sddc);
        self.rel(crate::t("Hosts"), &mgmt_cl, &sddc);
        for w in 0..workload {
            let (wd, wcl) = self.domain(
                &i,
                "WorkloadDomain",
                &format!("{name} workload {}", w + 1),
                4,
                stretched,
            );
            let edge = self.vcf(
                "NsxEdgeCluster",
                &format!("{name} workload {} edge cluster", w + 1),
                &[("hosts", Value::String("2".into()))],
            );
            self.contains(&wd, &edge);
            let t0 = self.vcf(
                "Tier0Gateway",
                &format!("{name} workload {} Tier-0", w + 1),
                &[],
            );
            let t1 = self.vcf(
                "Tier1Gateway",
                &format!("{name} workload {} Tier-1", w + 1),
                &[],
            );
            self.contains(&wd, &t0);
            self.contains(&wd, &t1);
            self.rel(crate::t("Hosts"), &edge, &t0);
            self.rel(crate::t("Hosts"), &edge, &t1);
            // The Tier-1 reaches the physical network through the Tier-0.
            self.rel(crate::t("ConnectsTo"), &t1, &t0);
            let seg = self.vcf(
                "NsxSegment",
                &format!("{name} workload {} app segment", w + 1),
                &[("transport", Value::String("overlay".into()))],
            );
            self.contains(&wd, &seg);
            self.rel(crate::t("ConnectsTo"), &seg, &t1);
            let _ = wcl;
        }
        (i, mgmt_cl)
    }
}

/// The blueprint as typed model fragments: a fleet, its instances, domains,
/// clusters and management components, the sites and regions they sit in,
/// the requirements the blueprint answers, and its key design decisions.
/// Ids start with `prefix`.
pub fn blueprint(kind: Blueprint, prefix: &str) -> Vec<Concept> {
    let mut b = Builder {
        prefix: prefix.into(),
        items: vec![],
        n: 0,
    };
    let fleet = b.vcf("Fleet", "VCF fleet", &[]);
    let ops = b.vcf("VcfOperations", "VCF Operations", &[]);
    let auto = b.vcf("VcfAutomation", "VCF Automation", &[]);
    b.rel(crate::t("Member"), &fleet, &ops);
    b.rel(crate::t("Member"), &fleet, &auto);
    let region = b.infra("Region", "Region A");
    let site_a = b.infra("Site", "Site A");
    b.contains(&region, &site_a);
    let manage = b.requirement("Manage every instance from one place", "manageability");
    b.satisfies(&ops, &manage);
    match kind {
        Blueprint::SingleSiteMinimal => {
            let (i, cl) = b.instance(&fleet, "Instance A", 4, 0, false);
            b.rel(crate::t("LocatedAt"), &i, &site_a);
            let cost = b.requirement("Run on the least hardware", "cost");
            let d = b.decision(
                "Run workloads in the management domain",
                "The footprint is too small to justify a separate workload domain.",
                "Management and workloads share capacity and maintenance windows.",
                "A separate workload domain (more hosts).",
            );
            b.satisfies(&d, &cost);
            b.satisfies(&cl, &cost);
        }
        Blueprint::SingleSite => {
            let (i, _) = b.instance(&fleet, "Instance A", 4, 1, false);
            b.rel(crate::t("LocatedAt"), &i, &site_a);
            let avail = b.requirement("Survive the loss of one host", "availability");
            let d = b.decision(
                "Keep management apart from workloads",
                "Workload peaks and changes cannot starve the management components.",
                "At least two clusters to buy, run and update.",
                "Consolidated management and workloads (minimal footprint blueprint).",
            );
            b.satisfies(&d, &avail);
        }
        Blueprint::MultiSiteOneRegion | Blueprint::OneRegionPlusRegions => {
            let site_b = b.infra("Site", "Site B");
            b.contains(&region, &site_b);
            let az_a = b.infra("FaultDomain", "Availability zone A");
            let az_b = b.infra("FaultDomain", "Availability zone B");
            b.rel(crate::t("Member"), &az_a, &site_a);
            b.rel(crate::t("Member"), &az_b, &site_b);
            let (i, _) = b.instance(&fleet, "Instance A", 8, 1, true);
            b.rel(crate::t("LocatedAt"), &i, &region);
            let survive = b.requirement(
                "Survive the loss of a site with no data loss",
                "recoverability",
            );
            let d = b.decision(
                "Stretch clusters across two availability zones",
                "A site failure restarts workloads in the other site with no data loss.",
                "Low-latency links between sites, a vSAN witness in a third place, and twice the hosts.",
                "Separate instances per site with replication (some data loss); one site only.",
            );
            b.satisfies(&d, &survive);
            if kind == Blueprint::OneRegionPlusRegions {
                let region_b = b.infra("Region", "Region B");
                let site_c = b.infra("Site", "Site C");
                b.contains(&region_b, &site_c);
                let (ib, _) = b.instance(&fleet, "Instance B", 4, 1, false);
                b.rel(crate::t("LocatedAt"), &ib, &site_c);
                let local = b.requirement(
                    "Run workloads close to users in other regions",
                    "performance",
                );
                let d2 = b.decision(
                    "Add an instance per extra region in the same fleet",
                    "One VCF Operations and VCF Automation run every region.",
                    "Each extra region needs its own management domain.",
                    "Separate fleets per region.",
                );
                b.satisfies(&d2, &local);
            }
        }
        Blueprint::MultiSiteMultiRegion => {
            let region_b = b.infra("Region", "Region B");
            let site_b = b.infra("Site", "Site B");
            b.contains(&region_b, &site_b);
            let (ia, cla) = b.instance(&fleet, "Instance A", 4, 1, false);
            let (ib, clb) = b.instance(&fleet, "Instance B", 4, 1, false);
            b.rel(crate::t("LocatedAt"), &ia, &site_a);
            b.rel(crate::t("LocatedAt"), &ib, &site_b);
            b.rel(crate::t("Replicates"), &cla, &clb);
            let survive = b.requirement("Recover from the loss of a region", "recoverability");
            let d = b.decision(
                "Run an instance per region and recover between them",
                "A region failure leaves the other region running and able to take the workloads.",
                "A second full instance, replication and recovery plans to test.",
                "Stretched clusters (one region only); backups restored to new hardware (slow).",
            );
            b.satisfies(&d, &survive);
        }
    }
    b.items
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use motif_meta::Registry;
    use motif_model::{security::Actor, Command, Model};

    pub(crate) fn reg() -> Arc<Registry> {
        let mut r = Registry::new();
        r.register(motif_core::package()).unwrap();
        r.register(crate::package()).unwrap();
        r.register(package()).unwrap();
        Arc::new(r)
    }

    pub(crate) fn build(items: Vec<Concept>) -> (Model, Actor) {
        let mut m = Model::new(reg());
        let a = Actor::person("t");
        let (els, rels): (Vec<_>, Vec<_>) = items.into_iter().partition(|c| c.endpoints.is_none());
        m.apply(
            &a,
            els.into_iter()
                .chain(rels)
                .map(|c| Command::Create(Box::new(c)))
                .collect(),
        )
        .unwrap();
        (m, a)
    }

    #[test]
    fn vcf_types_keep_their_infrastructure_meaning() {
        let r = reg();
        assert!(r.is_a(&t("EsxiHost"), &crate::t("Host")));
        assert!(r.is_a(&t("EsxiHost"), &TypeRef::new("core", "Node")));
        assert!(r
            .check_relationship(&crate::t("Contains"), &t("VsphereCluster"), &t("EsxiHost"))
            .is_ok());
        assert!(r
            .allowed_relations(&t("WorkloadDomain"), &t("VsphereCluster"))
            .contains(&crate::t("Contains")));
        assert!(r
            .check_value(&t("VsphereCluster"), "hosts", &Value::String("4".into()))
            .is_ok());
        let m = mapping();
        for (n, ..) in TYPES {
            assert!(!m.outbound(&t(n)).is_empty(), "{n}");
        }
    }

    #[test]
    fn every_blueprint_builds_a_valid_typed_model() {
        for b in Blueprint::ALL {
            let (m, a) = build(blueprint(b, b.id()));
            let n = |ty: &str| m.visible(&a).filter(|c| c.ty == t(ty)).count();
            assert_eq!(n("Fleet"), 1, "{}", b.name());
            assert!(n("ManagementDomain") >= 1);
            assert!(
                m.visible(&a).any(|c| c.ty.local_name() == "Decision"),
                "{}",
                b.name()
            );
        }
        let (m, a) = build(blueprint(Blueprint::MultiSiteMultiRegion, "x"));
        assert_eq!(m.visible(&a).filter(|c| c.ty == t("Instance")).count(), 2);
    }

    #[test]
    fn logical_view_fills_from_an_instance() {
        let (m, a) = build(blueprint(Blueprint::SingleSite, "s"));
        let inst = m
            .visible(&a)
            .find(|c| c.ty == t("Instance"))
            .unwrap()
            .id
            .clone();
        let vp = m.registry().viewpoint(crate::PREFIX, "logical").unwrap();
        let f = motif_model::fill::fill(&m, &a, vp, Some(&inst)).unwrap();
        let names: Vec<String> = f
            .inside
            .iter()
            .map(|id| m.get(&a, id).unwrap().ty.local_name().to_string())
            .collect();
        assert!(names.contains(&"ManagementDomain".to_string()), "{names:?}");
        assert!(names.contains(&"WorkloadDomain".to_string()));
        assert!(names.contains(&"VCenter".to_string()));
        assert!(names.contains(&"VsphereCluster".to_string()));
    }
}
