//! Infrastructure as a Motif language: sites and regions, platforms,
//! domains, clusters, hosts and virtual machines, platform services,
//! networks, gateways, datastores, and the zones and fault domains that
//! group them, with sizing as quantities.
//!
//! Every infrastructure type is also a core concept (its supertypes name
//! one), so core relationships such as satisfaction or influence join
//! infrastructure to requirements, risks and decisions in the same model,
//! and the core's rules check them. The [`mapping`] places each type on
//! the core with its grain, so translation to ArchiMate, C4 and SysML is
//! graded like any other language.
//!
//! Vendor packs sit on top: [`vcf`] adds VMware Cloud Foundation types as
//! specialisations, [`k8s`] Kubernetes and OpenShift, and [`ai`] agentic AI
//! (agents, models, tools, MCP servers, guardrails). [`icons`] types the
//! vendors' own diagram symbols (Cisco, VMware, Azure, AWS, Kubernetes,
//! Red Hat, HashiCorp and more) against all of them. The [`catalogue`] types technology names, [`sizing`]
//! checks capacity against demand, [`register`] writes the requirements,
//! constraints, assumptions and risks register and the design decision
//! register, and [`vcf::blueprint`] builds the VCF design blueprints as
//! typed model fragments.

use indexmap::IndexMap;
use motif_meta::mapping::{
    Grade, Grain, Level, MappingTable, RelationMapping, TypeMapping, ValueMapping,
};
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, RelationRule, RelationshipTable,
    TypeRef, ValueType, Viewpoint,
};
use std::collections::BTreeSet;
use std::sync::Arc;

pub mod ai;
pub mod catalogue;
pub mod icons;
pub mod k8s;
pub mod register;
pub mod scope;
pub mod sizing;
pub mod vcf;
pub mod vendor;

pub const PREFIX: &str = "infra";
pub const VERSION: &str = "0.1";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

fn core(n: &str) -> TypeRef {
    TypeRef::new("core", n)
}

/// One element type: name, core concept, grain, level, grade, meaning.
pub struct InfraType {
    pub name: &'static str,
    pub core: &'static str,
    pub grain: Option<Grain>,
    pub level: Option<Level>,
    pub grade: Grade,
    /// The core grouping kind this type always is.
    pub kind: Option<&'static str>,
    pub meaning: &'static str,
}

const fn it(
    name: &'static str,
    core: &'static str,
    grain: Option<Grain>,
    level: Option<Level>,
    grade: Grade,
    meaning: &'static str,
) -> InfraType {
    InfraType {
        name,
        core,
        grain,
        level,
        grade,
        kind: None,
        meaning,
    }
}

const fn group(name: &'static str, kind: &'static str, meaning: &'static str) -> InfraType {
    InfraType {
        name,
        core: "Grouping",
        grain: None,
        level: None,
        grade: Grade::Exact,
        kind: Some(kind),
        meaning,
    }
}

use Grade::*;
use Level::*;

pub const TYPES: &[InfraType] = &[
    it(
        "Region",
        "Location",
        None,
        Some(Physical),
        Exact,
        "A geographic area holding one or more sites",
    ),
    it(
        "AvailabilityZone",
        "Location",
        None,
        Some(Physical),
        Close,
        "A part of a region with its own power, cooling and network, so a failure stays inside it",
    ),
    it(
        "Site",
        "Facility",
        None,
        Some(Physical),
        Exact,
        "A data centre or other building that holds equipment",
    ),
    it(
        "Rack",
        "Equipment",
        None,
        Some(Physical),
        Close,
        "A rack of equipment in a site",
    ),
    it(
        "Platform",
        "Node",
        Some(Grain::Estate),
        Some(Physical),
        Exact,
        "A whole cloud or estate run as one, such as a VCF instance",
    ),
    it(
        "Domain",
        "Node",
        Some(Grain::Domain),
        Some(Physical),
        Exact,
        "An isolated slice of a platform with its own management and lifecycle",
    ),
    it(
        "Cluster",
        "Node",
        Some(Grain::Cluster),
        Some(Physical),
        Exact,
        "Hosts pooled and run as one",
    ),
    it(
        "Host",
        "Node",
        Some(Grain::Host),
        Some(Physical),
        Exact,
        "One physical server and its hypervisor",
    ),
    it(
        "VirtualMachine",
        "Node",
        Some(Grain::Vm),
        Some(Physical),
        Exact,
        "One virtual machine",
    ),
    it(
        "PlatformService",
        "Component",
        Some(Grain::System),
        Some(Physical),
        Close,
        "Software that runs or manages the platform, such as vCenter or NSX Manager",
    ),
    it(
        "Segment",
        "Network",
        None,
        Some(Physical),
        Exact,
        "A layer 2 network: a VLAN or overlay segment",
    ),
    it(
        "Switch",
        "Equipment",
        None,
        Some(Physical),
        Close,
        "A physical network switch: joins devices on one network",
    ),
    it(
        "Gateway",
        "Equipment",
        None,
        Some(Physical),
        Close,
        "Routes traffic between networks",
    ),
    it(
        "LoadBalancer",
        "Equipment",
        None,
        Some(Physical),
        Close,
        "Spreads traffic over several targets",
    ),
    it(
        "Firewall",
        "Equipment",
        None,
        Some(Physical),
        Close,
        "Filters traffic by policy",
    ),
    it(
        "Datastore",
        "Node",
        None,
        Some(Physical),
        Close,
        "Storage that hosts use: a vSAN, NFS or VMFS datastore",
    ),
    group(
        "Zone",
        "zone",
        "A security zone: members share a trust level and policy",
    ),
    group(
        "FaultDomain",
        "fault_domain",
        "Members that can fail together; copies must not all sit in one",
    ),
    group(
        "ManagementScope",
        "management_scope",
        "Members managed together, such as a VCF fleet",
    ),
];

/// (name, core relation, reversed, grade, reads as)
pub const RELATIONS: &[(&str, &str, bool, Grade, &str)] = &[
    ("Contains", "Composition", false, Exact, "A is made of B"),
    (
        "Hosts",
        "Allocation",
        true,
        Exact,
        "A runs B: B is placed on A",
    ),
    (
        "ConnectsTo",
        "Association",
        false,
        Close,
        "A is attached to network B",
    ),
    ("Member", "Aggregation", false, Exact, "Group A holds B"),
    ("LocatedAt", "LocatedAt", false, Exact, "A is at place B"),
    ("Replicates", "Flow", false, Close, "A copies its data to B"),
    ("Manages", "Serving", false, Close, "A manages B"),
];

const RULES: &[(&str, &str, &str)] = &[
    ("Contains", "Region", "AvailabilityZone"),
    ("Contains", "Region", "Site"),
    ("Contains", "AvailabilityZone", "Site"),
    ("Contains", "Site", "Rack"),
    ("Contains", "Rack", "Switch"),
    ("ConnectsTo", "Host", "Switch"),
    ("ConnectsTo", "Switch", "Gateway"),
    ("Contains", "Rack", "Host"),
    ("Contains", "Platform", "Domain"),
    ("Contains", "Platform", "Cluster"),
    ("Contains", "Domain", "Cluster"),
    ("Contains", "Domain", "PlatformService"),
    ("Contains", "Platform", "PlatformService"),
    ("Contains", "Cluster", "Host"),
    ("Contains", "Cluster", "Datastore"),
    ("Contains", "Domain", "Segment"),
    ("Contains", "Domain", "Gateway"),
    ("Hosts", "Host", "VirtualMachine"),
    ("Hosts", "Cluster", "VirtualMachine"),
    ("Hosts", "Host", "PlatformService"),
    ("Hosts", "Cluster", "PlatformService"),
    ("Hosts", "VirtualMachine", "PlatformService"),
    ("Hosts", "Cluster", "Gateway"),
    ("Hosts", "Datastore", "VirtualMachine"),
    ("ConnectsTo", "Element", "Segment"),
    ("ConnectsTo", "Segment", "Gateway"),
    ("ConnectsTo", "Gateway", "Gateway"),
    ("Member", "Zone", "Element"),
    ("Member", "FaultDomain", "Element"),
    ("Member", "ManagementScope", "Element"),
    ("LocatedAt", "Element", "Site"),
    ("LocatedAt", "Element", "AvailabilityZone"),
    ("LocatedAt", "Element", "Region"),
    ("LocatedAt", "Element", "Rack"),
    ("Replicates", "Datastore", "Datastore"),
    ("Replicates", "Cluster", "Cluster"),
    ("Replicates", "Site", "Site"),
    ("Manages", "PlatformService", "Element"),
];

fn q(name: &str, unit: &str) -> PropertyDef {
    PropertyDef {
        name: name.into(),
        value_type: ValueType::Quantity { unit: unit.into() },
        default: None,
    }
}

fn p(name: &str, value_type: ValueType) -> PropertyDef {
    PropertyDef {
        name: name.into(),
        value_type,
        default: None,
    }
}

fn technology() -> PropertyDef {
    p(
        "technology",
        ValueType::Catalogue {
            catalogue: "technology".into(),
        },
    )
}

/// Sizing and network attributes, by type.
pub fn properties(name: &str) -> Vec<PropertyDef> {
    match name {
        "Cluster" => vec![
            q("hosts", ""),
            q("host_cores", ""),
            q("host_memory", "GB"),
            q("host_storage", "TB"),
            // vCPU per physical core the design allows.
            q("cpu_ratio", ""),
            q("failures_to_tolerate", ""),
            p("stretched", ValueType::Boolean),
            technology(),
        ],
        "Host" => vec![
            q("cores", ""),
            q("memory", "GB"),
            q("storage", "TB"),
            q("network", "Gbps"),
            technology(),
        ],
        "VirtualMachine" => vec![
            q("vcpu", ""),
            q("memory", "GB"),
            q("storage", "GB"),
            technology(),
        ],
        "PlatformService" => vec![
            q("vcpu", ""),
            q("memory", "GB"),
            q("storage", "GB"),
            q("nodes", ""),
            technology(),
        ],
        "Segment" => vec![
            p("vlan", ValueType::Integer),
            p("cidr", ValueType::String),
            p("mtu", ValueType::Integer),
            q("bandwidth", "Gbps"),
        ],
        "Datastore" => vec![q("capacity", "TB"), technology()],
        "Gateway" | "LoadBalancer" | "Firewall" | "Platform" | "Domain" => vec![technology()],
        "Site" | "Region" | "AvailabilityZone" => vec![q("power", "kW")],
        _ => vec![],
    }
}

pub fn package() -> Arc<MetamodelPackage> {
    let mut concepts = IndexMap::new();
    concepts.insert(
        t("Element"),
        ConceptType {
            id: t("Element"),
            name: "Element".into(),
            kind: ConceptKind::Element,
            is_abstract: true,
            supertypes: vec![],
            properties: vec![],
        },
    );
    for ty in TYPES {
        concepts.insert(
            t(ty.name),
            ConceptType {
                id: t(ty.name),
                name: ty.name.into(),
                kind: ConceptKind::Element,
                is_abstract: false,
                // Also the core concept, so core rules and attributes apply.
                supertypes: vec![t("Element"), core(ty.core)],
                properties: properties(ty.name),
            },
        );
    }
    concepts.insert(
        t("Relationship"),
        ConceptType {
            id: t("Relationship"),
            name: "Relationship".into(),
            kind: ConceptKind::Relationship,
            is_abstract: true,
            supertypes: vec![],
            properties: vec![],
        },
    );
    for (name, ..) in RELATIONS {
        concepts.insert(
            t(name),
            ConceptType {
                id: t(name),
                name: (*name).into(),
                kind: ConceptKind::Relationship,
                is_abstract: false,
                supertypes: vec![t("Relationship")],
                properties: vec![],
            },
        );
    }
    let mut rel = RelationshipTable::default();
    for &(r, s, tg) in RULES {
        rel.allow(
            t(s),
            t(tg),
            RelationRule {
                relation: t(r),
                derived: false,
            },
        );
    }
    Arc::new(MetamodelPackage {
        prefix: PREFIX.into(),
        name: "Infrastructure".into(),
        version: VERSION.into(),
        concepts,
        relationships: rel,
        viewpoints: viewpoints(),
    })
}

/// The infrastructure diagrams. Vendor types count as the types they
/// specialise, so these serve vendor packs too.
pub fn viewpoints() -> Vec<Viewpoint> {
    use motif_meta::FillRule;
    let set = |ns: &[&str]| -> BTreeSet<TypeRef> { ns.iter().map(|n| t(n)).collect() };
    let rels = |ns: &[&str]| -> Vec<TypeRef> { ns.iter().map(|n| t(n)).collect() };
    let vp = |id: &str,
              name: &str,
              elements: &[&str],
              relationships: &[&str],
              focus: Option<&str>,
              fill: Vec<FillRule>,
              concern: &str| Viewpoint {
        id: id.into(),
        name: name.into(),
        elements: set(elements),
        relationships: relationships.iter().map(|n| t(n)).collect(),
        always: set(&["Zone", "FaultDomain", "ManagementScope"]),
        stakeholders: vec![
            "Infrastructure architects".into(),
            "Platform engineers".into(),
        ],
        concerns: vec![concern.into()],
        focus: focus.map(t),
        fill,
    };
    vec![
        vp(
            "logical",
            "Logical infrastructure",
            &[
                "Platform",
                "Domain",
                "Cluster",
                "PlatformService",
                "Datastore",
            ],
            &["Manages", "Replicates"],
            Some("Platform"),
            vec![FillRule::Children {
                relations: rels(&["Contains", "Hosts"]),
                depth: 4,
            }],
            "Which domains and clusters the platform has, and what manages each",
        ),
        vp(
            "physical",
            "Physical infrastructure",
            &[
                "Region",
                "AvailabilityZone",
                "Site",
                "Rack",
                "Host",
                "Cluster",
            ],
            &["Replicates"],
            Some("Region"),
            vec![FillRule::Children {
                relations: rels(&["Contains"]),
                depth: 4,
            }],
            "Where the hardware is: regions, zones, sites, racks and hosts",
        ),
        vp(
            "network",
            "Network topology",
            &[
                "Segment",
                "Gateway",
                "LoadBalancer",
                "Firewall",
                "Cluster",
                "Host",
                "VirtualMachine",
                "PlatformService",
            ],
            &["ConnectsTo"],
            Some("Domain"),
            vec![
                FillRule::Children {
                    relations: rels(&["Contains"]),
                    depth: 1,
                },
                FillRule::Neighbours {
                    relations: rels(&["ConnectsTo"]),
                },
            ],
            "Which networks there are, how they route, and what is attached to each",
        ),
        vp(
            "placement",
            "Workload placement",
            &[
                "Cluster",
                "Host",
                "VirtualMachine",
                "PlatformService",
                "Datastore",
            ],
            &[],
            Some("Cluster"),
            vec![FillRule::Children {
                relations: rels(&["Contains", "Hosts"]),
                depth: 3,
            }],
            "What runs where, and whether the cluster has room for it",
        ),
    ]
}

/// How infrastructure lands on the core.
pub fn mapping() -> MappingTable {
    mapping_for(
        PREFIX,
        &|n| t(n),
        TYPES.iter().map(|ty| (ty.name, ty)).collect(),
    )
}

/// A mapping table for `prefix` whose types are infrastructure types
/// (a vendor pack maps each of its types as the infrastructure type it
/// specialises).
pub(crate) fn mapping_for(
    prefix: &str,
    ty: &dyn Fn(&str) -> TypeRef,
    types: Vec<(&str, &InfraType)>,
) -> MappingTable {
    let mut m = MappingTable::new(prefix);
    for (name, it) in types {
        m.elements.push(TypeMapping {
            language_type: ty(name),
            core: core(it.core),
            level: it.level,
            mode: None,
            grain: it.grain,
            grade: it.grade,
            when: None,
            inbound_only: false,
            note: it.meaning.into(),
        });
        if let Some(k) = it.kind {
            m.values
                .push(ValueMapping::new(ty(name), "", "", "kind", k));
        }
    }
    for &(name, c, reversed, grade, note) in RELATIONS {
        m.relations.push(RelationMapping {
            language_type: t(name),
            core: core(c),
            grade,
            when: None,
            inbound_only: false,
            reversed,
            note: note.into(),
        });
    }
    m
}

/// Find an infrastructure type by name.
/// The infrastructure language and every vendor language on it.
pub fn packages() -> Vec<Arc<MetamodelPackage>> {
    vec![package(), vcf::package(), k8s::package(), ai::package()]
}

/// Mapping tables for [`packages`].
pub fn mappings() -> Vec<MappingTable> {
    vec![mapping(), vcf::mapping(), k8s::mapping(), ai::mapping()]
}

pub fn infra_type(name: &str) -> Option<&'static InfraType> {
    TYPES.iter().find(|t| t.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::Registry;

    pub(crate) fn reg() -> Registry {
        let mut r = Registry::new();
        r.register(motif_core::package()).unwrap();
        r.register(package()).unwrap();
        r.register(vcf::package()).unwrap();
        r
    }

    #[test]
    fn every_type_is_a_core_concept_and_maps() {
        let r = reg();
        let m = mapping();
        for ty in TYPES {
            assert!(r.is_a(&t(ty.name), &core(ty.core)), "{}", ty.name);
            assert!(!m.outbound(&t(ty.name)).is_empty());
        }
    }

    #[test]
    fn core_rules_join_infrastructure_to_motivation() {
        let r = reg();
        assert!(r
            .check_relationship(&core("Satisfaction"), &t("Cluster"), &core("Requirement"))
            .is_ok());
        assert!(r
            .check_relationship(&core("Influence"), &core("Risk"), &core("Decision"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Contains"), &t("Cluster"), &t("Host"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Contains"), &t("Host"), &t("Cluster"))
            .is_err());
        // Grain order holds for everything Contains allows between nodes.
        let m = mapping();
        for &(rel, s, tg) in RULES {
            if rel != "Contains" {
                continue;
            }
            let g = |n: &str| m.outbound(&t(n))[0].grain;
            if let (Some(a), Some(b)) = (g(s), g(tg)) {
                if a.ladder() == b.ladder() {
                    assert!(a.may_contain(b), "{s} contains {tg}");
                }
            }
        }
    }

    #[test]
    fn sizing_attributes_take_quantities() {
        let r = reg();
        use motif_meta::Value;
        assert!(r
            .check_value(&t("Host"), "memory", &Value::String("1024 GB".into()))
            .is_ok());
        assert!(r
            .check_value(&t("Host"), "memory", &Value::String("1 TiB".into()))
            .is_ok());
        assert!(r
            .check_value(&t("Host"), "memory", &Value::String("4 h".into()))
            .is_err());
        assert!(r
            .check_value(&t("Zone"), "kind", &Value::String("zone".into()))
            .is_ok());
    }
}
