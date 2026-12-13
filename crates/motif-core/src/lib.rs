//! The baseline metamodel: the small core every modelling language hangs off.
//!
//! It has 44 concepts in eight areas, four foundation categories (things that
//! persist, things that happen, intentions, and situations), and 16 relation
//! families. Languages such as ArchiMate and SysML v2 declare a
//! [`MappingTable`](motif_meta::mapping::MappingTable) onto it, so any
//! language can be translated into any other through the core.
//!
//! The core is a [`MetamodelPackage`] like any other, so a model can be held
//! in core terms directly. [`turtle`] writes it out as OWL 2 for ontology work.

use indexmap::IndexMap;
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, RelationRule, RelationshipTable,
    TypeRef, ValueType,
};
use std::sync::Arc;

pub const PREFIX: &str = "core";
pub const VERSION: &str = "0.1";
/// Namespace used for the OWL form.
pub const NAMESPACE: &str = "urn:motif:core#";

/// Free-property keys that carry the three axes on any element in any
/// language, so they survive translation into languages with no slot for them.
pub const CORE_KEY: &str = "motif:core";
pub const LEVEL_KEY: &str = "motif:level";
pub const MODE_KEY: &str = "motif:mode";
pub const GRAIN_KEY: &str = "motif:grain";
/// The fourth axis: the technology domain an element belongs to
/// ([`DOMAINS`], by id), on any element in any language. Domain packs
/// (motif-domain) set it on what they create; translation keeps it.
pub const DOMAIN_KEY: &str = "motif:domain";

/// A technology domain: an area of specialist practice (networking,
/// virtualisation, security...) whose kinds of thing hang off core
/// concepts. Any language's element can be attributed to one, so a Cisco
/// router, an ArchiMate Device and a SysML part can all say "networking".
pub struct TechDomain {
    pub id: &'static str,
    pub label: &'static str,
    /// The word on the add menu's shelf for its symbols.
    pub shelf: &'static str,
    /// The family it sits in, by id ([`DOMAIN_FAMILIES`]).
    pub family: &'static str,
    pub meaning: &'static str,
}

/// Families of technology domains, in display order.
pub const DOMAIN_FAMILIES: [(&str, &str); 7] = [
    ("infrastructure", "Infrastructure"),
    ("platform", "Platforms"),
    ("security", "Security"),
    ("data", "Data and AI"),
    ("application", "Applications"),
    ("operations", "Operations"),
    ("governance", "Governance"),
];

const fn td(
    id: &'static str,
    label: &'static str,
    shelf: &'static str,
    family: &'static str,
    meaning: &'static str,
) -> TechDomain {
    TechDomain {
        id,
        label,
        shelf,
        family,
        meaning,
    }
}

/// The technology domains, in display order (the order shelves show in).
pub const DOMAINS: [TechDomain; 19] = [
    td("net", "Network", "Networking", "infrastructure", "Routing, switching, addressing and links that carry traffic between places and systems."),
    td("vmw", "Virtualisation", "Virtualisation", "infrastructure", "Hypervisors, virtual machines, software-defined storage and networks, and their management (VMware Cloud Foundation and kin)."),
    td("compute", "Compute and storage", "Compute and storage", "infrastructure", "Physical servers, GPU servers, mainframes, hyperconverged nodes and the storage they use: arrays, NAS, object, tape and the SAN."),
    td("hpc", "High performance compute", "High performance compute", "infrastructure", "HPC and AI training clusters: head, login, compute and GPU nodes, the interconnect, parallel file systems, schedulers and jobs."),
    td("euc", "End-user computing", "End-user computing", "infrastructure", "People's work devices (desktops, laptops, phones, tablets, printers), what they run, how they are managed and virtual desktops: classes of device, not an asset register."),
    td("cloud", "Cloud", "Cloud", "infrastructure", "Public cloud accounts, regions, networks and managed services, said the same way for any provider."),
    td("kube", "Containers", "Containers", "platform", "Container platforms: clusters, namespaces, workloads and their delivery (Kubernetes, OpenShift)."),
    td("platform", "Platform engineering", "Platform engineering", "platform", "Infrastructure as code, golden paths and the platform teams' own services."),
    td("sec", "Security and identity", "Security and identity", "security", "Identity, access, secrets, keys, trust boundaries and the controls that protect them."),
    td("netsec", "Network security", "Network security", "security", "Firewalls, segmentation, inspection and secure edges."),
    td("devsec", "DevSecOps", "DevSecOps", "security", "Pipelines, artefacts and the security checks built into how software is delivered."),
    td("data", "Data engineering", "Data engineering", "data", "Sources, ingestion, storage and processing of data: pipelines, lakes and warehouses."),
    td("dgov", "Data governance", "Data governance", "data", "Ownership, catalogues, lineage, quality and the rules data is kept under."),
    td("bi", "Analytics and BI", "Analytics and BI", "data", "Semantic models, metrics, reports and dashboards."),
    td("mlops", "ML and MLOps", "ML and MLOps", "data", "Features, models, training, serving and their monitoring."),
    td("agent", "Agentic AI", "Agentic AI", "data", "Agents, the models and tools they use, their memory and the guardrails around them."),
    td("integ", "Application and integration", "Application and integration", "application", "Applications, APIs, messaging and events between them."),
    td("obs", "Observability and resilience", "Observability and resilience", "operations", "Telemetry, alerting, recovery and the objectives a service is held to."),
    td("comply", "Compliance", "Compliance", "governance", "Control frameworks, controls and the evidence that they are met."),
];

/// A technology domain by id.
pub fn tech_domain(id: &str) -> Option<&'static TechDomain> {
    DOMAINS.iter().find(|d| d.id == id)
}

/// Kinds of grouping, in the core attribute `kind` on Grouping. They behave
/// differently in checks: a trust boundary is crossed by flows, an
/// environment holds deployments, a fault domain must not hold every copy.
pub const GROUPING_KINDS: [&str; 7] = [
    "general",
    "environment",
    "zone",
    "trust_boundary",
    "fault_domain",
    "management_scope",
    "team",
];

/// Design qualities a requirement can be about, in the core attribute
/// `quality`: the VCDX set (availability, manageability, performance,
/// recoverability, security) and three more architects ask for.
pub const QUALITIES: [&str; 8] = [
    "availability",
    "manageability",
    "performance",
    "recoverability",
    "security",
    "usability",
    "cost",
    "other",
];

/// Likelihood and impact on a risk, in the core attributes of those names.
pub const RISK_SCALE: [&str; 5] = ["very_low", "low", "medium", "high", "very_high"];

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

/// Foundation categories, abstract.
pub const ROOT: &str = "Element";
pub const ENDURANT: &str = "Endurant";
pub const PERDURANT: &str = "Perdurant";
pub const INTENTION: &str = "Intention";
pub const SITUATION: &str = "Situation";
pub const ACTIVE: &str = "ActiveStructure";
pub const PASSIVE: &str = "PassiveStructure";
pub const BEHAVIOUR: &str = "Behaviour";

/// The areas the concepts are grouped in, for people. Order is display order.
pub const AREAS: [(&str, &str); 8] = [
    ("who", "Who and what acts"),
    ("active", "Active structure"),
    ("passive", "Passive structure"),
    ("behaviour", "Behaviour"),
    ("motivation", "Motivation"),
    ("strategy", "Strategy"),
    ("change", "Change"),
    ("context", "Context"),
];

/// One core concept: name, area, its direct supertype, and what it means.
pub struct CoreConcept {
    pub name: &'static str,
    pub label: &'static str,
    pub area: &'static str,
    pub parent: &'static str,
    pub meaning: &'static str,
}

const fn c(
    name: &'static str,
    label: &'static str,
    area: &'static str,
    parent: &'static str,
    meaning: &'static str,
) -> CoreConcept {
    CoreConcept {
        name,
        label,
        area,
        parent,
        meaning,
    }
}

pub const CONCEPTS: [CoreConcept; 44] = [
    c(
        "Party",
        "Party",
        "who",
        ACTIVE,
        "A person or organisation that can act",
    ),
    c(
        "Role",
        "Role",
        "who",
        ACTIVE,
        "A responsibility a party takes on",
    ),
    c(
        "Collaboration",
        "Collaboration",
        "who",
        ACTIVE,
        "Several parties or components acting together",
    ),
    c(
        "Component",
        "Component",
        "active",
        ACTIVE,
        "Something that performs behaviour: a software or system part",
    ),
    c(
        "Node",
        "Node",
        "active",
        ACTIVE,
        "A platform that hosts components",
    ),
    c(
        "Equipment",
        "Equipment",
        "active",
        ACTIVE,
        "A physical device or machine",
    ),
    c(
        "Facility",
        "Facility",
        "active",
        ACTIVE,
        "A building or plant that houses equipment",
    ),
    c(
        "Interface",
        "Interface",
        "active",
        ACTIVE,
        "An access point: a port, an API, a channel",
    ),
    c(
        "Network",
        "Network",
        "active",
        ACTIVE,
        "A communication or distribution link",
    ),
    c(
        "Information",
        "Information",
        "passive",
        PASSIVE,
        "Data or documents, at any level from business meaning to a file",
    ),
    c(
        "Material",
        "Material",
        "passive",
        PASSIVE,
        "Physical stuff that is used or moved",
    ),
    c(
        "Deployable",
        "Deployable",
        "passive",
        PASSIVE,
        "A built thing you install: a package, an image, a binary",
    ),
    c(
        "Product",
        "Product",
        "passive",
        PASSIVE,
        "A bundle of services and information offered to customers",
    ),
    c(
        "Function",
        "Function",
        "behaviour",
        BEHAVIOUR,
        "Behaviour grouped by what it does",
    ),
    c(
        "Process",
        "Process",
        "behaviour",
        BEHAVIOUR,
        "Behaviour in order toward a result",
    ),
    c(
        "Interaction",
        "Interaction",
        "behaviour",
        BEHAVIOUR,
        "Behaviour performed by a collaboration",
    ),
    c(
        "Event",
        "Event",
        "behaviour",
        PERDURANT,
        "Something that happens and can start behaviour",
    ),
    c(
        "Service",
        "Service",
        "behaviour",
        BEHAVIOUR,
        "Behaviour offered to others through an interface",
    ),
    c(
        "Stakeholder",
        "Stakeholder",
        "motivation",
        INTENTION,
        "Someone with an interest in the outcome",
    ),
    c(
        "Concern",
        "Concern",
        "motivation",
        INTENTION,
        "A matter a stakeholder cares about",
    ),
    c(
        "Driver",
        "Driver",
        "motivation",
        INTENTION,
        "Something that pushes for change",
    ),
    c(
        "Assessment",
        "Assessment",
        "motivation",
        INTENTION,
        "A finding about a driver: a strength, risk or gap",
    ),
    c(
        "Goal",
        "Goal",
        "motivation",
        INTENTION,
        "An end state someone wants",
    ),
    c(
        "Outcome",
        "Outcome",
        "motivation",
        INTENTION,
        "A measurable result",
    ),
    c(
        "Principle",
        "Principle",
        "motivation",
        INTENTION,
        "A general rule for design choices",
    ),
    c(
        "Requirement",
        "Requirement",
        "motivation",
        INTENTION,
        "A statement that must be met",
    ),
    c(
        "Constraint",
        "Constraint",
        "motivation",
        "Requirement",
        "A requirement that limits how the others may be met",
    ),
    c(
        "Assumption",
        "Assumption",
        "motivation",
        INTENTION,
        "Something taken as true without proof, to be confirmed",
    ),
    c(
        "Risk",
        "Risk",
        "motivation",
        "Assessment",
        "Something that might happen and harm an outcome, with its likelihood and impact",
    ),
    c(
        "Value",
        "Value",
        "motivation",
        INTENTION,
        "The worth something gives someone",
    ),
    c(
        "Measure",
        "Measure",
        "motivation",
        INTENTION,
        "How an outcome or quality is measured: a KPI with a unit",
    ),
    c(
        "Capability",
        "Capability",
        "strategy",
        ENDURANT,
        "What the organisation must be able to do",
    ),
    c(
        "ValueStream",
        "Value stream",
        "strategy",
        BEHAVIOUR,
        "How value is delivered, stage by stage",
    ),
    c(
        "CourseOfAction",
        "Course of action",
        "strategy",
        INTENTION,
        "The approach chosen to reach goals",
    ),
    c(
        "Resource",
        "Resource",
        "strategy",
        ENDURANT,
        "Something the organisation holds and can use",
    ),
    c(
        "WorkPackage",
        "Work package",
        "change",
        BEHAVIOUR,
        "Work to be done to make a change",
    ),
    c(
        "Deliverable",
        "Deliverable",
        "change",
        ENDURANT,
        "What a work package produces",
    ),
    c(
        "Plateau",
        "Plateau",
        "change",
        SITUATION,
        "A stable state of the architecture over a period",
    ),
    c(
        "Gap",
        "Gap",
        "change",
        SITUATION,
        "The difference between two plateaus",
    ),
    c("Location", "Location", "context", ENDURANT, "A place"),
    c(
        "Grouping",
        "Grouping",
        "context",
        ENDURANT,
        "An arbitrary set of things",
    ),
    c(
        "Term",
        "Term",
        "context",
        ENDURANT,
        "A word or idea defined in a vocabulary, taxonomy or ontology: its definition, other names and broader terms",
    ),
    c(
        "Decision",
        "Decision",
        "context",
        INTENTION,
        "A choice made, with its options and what it cost",
    ),
    c(
        "Junction",
        "Junction",
        "behaviour",
        PERDURANT,
        "Where relationships split or join: all of them (and), one (xor) or some (or)",
    ),
];

/// The kinds of junction, held in the core attribute `kind`.
pub const JUNCTION_KINDS: [&str; 3] = ["and", "or", "xor"];

/// Relation families that may pass through a junction.
pub const THROUGH_JUNCTIONS: [&str; 10] = [
    "Triggering",
    "Flow",
    "Serving",
    "Realisation",
    "Assignment",
    "Access",
    "Influence",
    "Association",
    "Aggregation",
    "Composition",
];

/// The abstract types above the concepts: (name, parent, meaning).
pub const CATEGORIES: [(&str, &str, &str); 8] = [
    (ROOT, "", "Anything in a model"),
    (ENDURANT, ROOT, "A thing that persists through time"),
    (PERDURANT, ROOT, "A thing that happens over time"),
    (INTENTION, ROOT, "Something wanted, required or decided"),
    (SITUATION, ROOT, "A state of affairs over a period"),
    (ACTIVE, ENDURANT, "Structure that can perform behaviour"),
    (PASSIVE, ENDURANT, "Structure that is used or exchanged"),
    (
        BEHAVIOUR,
        PERDURANT,
        "Behaviour performed by active structure",
    ),
];

/// The 16 relation families: (name, reads as).
pub const RELATIONS: [(&str, &str); 16] = [
    ("Composition", "A is made of B; B cannot exist without A"),
    ("Aggregation", "A groups B; B can belong elsewhere too"),
    ("Specialisation", "A is a kind of B"),
    ("DefinedBy", "A usage or individual is of type B"),
    ("Assignment", "A performs, or is responsible for, B"),
    ("Realisation", "A makes B real at a more concrete level"),
    ("Serving", "A provides its function to B"),
    ("Access", "A reads or writes B"),
    ("Flow", "A passes something to B"),
    ("Triggering", "A happening leads to B happening"),
    ("Influence", "A affects B, positively or negatively"),
    ("Allocation", "A logical thing is placed on a physical one"),
    ("Satisfaction", "A meets requirement B"),
    ("Verification", "A test or check shows B is met"),
    ("LocatedAt", "A is at place B"),
    ("Association", "Related, meaning given by a label"),
];

/// Which categories each family may join, stated on abstract types and
/// inherited, so they apply in every language. (family, source, target).
const RULES: [(&str, &str, &str); 30] = [
    ("Composition", ENDURANT, ENDURANT),
    ("Composition", PERDURANT, PERDURANT),
    ("Composition", INTENTION, INTENTION),
    ("Composition", SITUATION, SITUATION),
    ("Aggregation", ENDURANT, ENDURANT),
    ("Aggregation", PERDURANT, PERDURANT),
    ("Aggregation", INTENTION, INTENTION),
    ("Aggregation", "Grouping", ROOT),
    ("Aggregation", "Plateau", ROOT),
    ("Assignment", ACTIVE, PERDURANT),
    ("Assignment", ACTIVE, ACTIVE),
    ("Assignment", "Resource", "Capability"),
    ("Assignment", "Stakeholder", INTENTION),
    ("Realisation", ROOT, ROOT),
    ("Serving", ENDURANT, ENDURANT),
    ("Serving", ENDURANT, PERDURANT),
    ("Serving", PERDURANT, ENDURANT),
    ("Serving", PERDURANT, PERDURANT),
    ("Access", PERDURANT, PASSIVE),
    ("Access", ACTIVE, PASSIVE),
    ("Flow", PERDURANT, PERDURANT),
    ("Flow", ACTIVE, ACTIVE),
    ("Triggering", PERDURANT, PERDURANT),
    ("Triggering", ACTIVE, ACTIVE),
    ("Influence", ROOT, INTENTION),
    ("Allocation", ROOT, ENDURANT),
    ("Satisfaction", ROOT, "Requirement"),
    ("Verification", ROOT, "Requirement"),
    ("LocatedAt", ROOT, "Location"),
    ("Association", ROOT, ROOT),
];

pub fn concept(name: &str) -> Option<&'static CoreConcept> {
    CONCEPTS.iter().find(|c| c.name == name)
}

fn enum_prop(name: &str, literals: &[&str]) -> PropertyDef {
    PropertyDef {
        name: name.into(),
        value_type: ValueType::Enum {
            literals: literals.iter().map(|s| s.to_string()).collect(),
        },
        default: None,
    }
}

fn text_prop(name: &str) -> PropertyDef {
    PropertyDef {
        name: name.into(),
        value_type: ValueType::String,
        default: None,
    }
}

/// The few attributes the core itself defines.
fn properties(concept: &str) -> Vec<PropertyDef> {
    match concept {
        "Junction" => vec![enum_prop("kind", &JUNCTION_KINDS)],
        "Grouping" => vec![enum_prop("kind", &GROUPING_KINDS)],
        "Requirement" => vec![enum_prop("quality", &QUALITIES)],
        "Risk" => vec![
            enum_prop("likelihood", &RISK_SCALE),
            enum_prop("impact", &RISK_SCALE),
            text_prop("response"),
        ],
        "Assumption" => vec![text_prop("confirm_by")],
        // A design decision record: what was chosen, why, what follows, and
        // what else was weighed.
        "Decision" => vec![
            text_prop("justification"),
            text_prop("implication"),
            text_prop("alternatives"),
        ],
        _ => vec![],
    }
}

/// Build the core as a metamodel package.
pub fn package() -> Arc<MetamodelPackage> {
    let mut concepts = IndexMap::new();
    let mut add = |name: &str, kind: ConceptKind, abs: bool, parent: &str| {
        concepts.insert(
            t(name),
            ConceptType {
                id: t(name),
                name: name.into(),
                kind,
                is_abstract: abs,
                supertypes: if parent.is_empty() {
                    vec![]
                } else {
                    vec![t(parent)]
                },
                properties: properties(name),
            },
        );
    };
    for (n, p, _) in CATEGORIES {
        add(n, ConceptKind::Element, true, p);
    }
    for c in &CONCEPTS {
        add(c.name, ConceptKind::Element, false, c.parent);
    }
    add("Relation", ConceptKind::Relationship, true, "");
    for (n, _) in RELATIONS {
        add(n, ConceptKind::Relationship, false, "Relation");
    }
    let mut rel = RelationshipTable::default();
    let allow = |rel: &mut RelationshipTable, f: &str, s: &str, tg: &str| {
        rel.allow(
            t(s),
            t(tg),
            RelationRule {
                relation: t(f),
                derived: false,
            },
        )
    };
    for (f, s, tg) in RULES {
        allow(&mut rel, f, s, tg);
    }
    for f in THROUGH_JUNCTIONS {
        allow(&mut rel, f, "Junction", ROOT);
        allow(&mut rel, f, ROOT, "Junction");
    }
    // Specialisation and "defined by" only join a concept to itself.
    for c in &CONCEPTS {
        allow(&mut rel, "Specialisation", c.name, c.name);
        allow(&mut rel, "DefinedBy", c.name, c.name);
    }
    Arc::new(MetamodelPackage {
        prefix: PREFIX.into(),
        name: "Motif core".into(),
        version: VERSION.into(),
        concepts,
        relationships: rel,
        viewpoints: vec![],
    })
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The core as OWL 2 in Turtle: classes for categories and concepts, object
/// properties for relation families, and the level and mode value sets.
pub fn turtle() -> String {
    let mut o = String::new();
    o.push_str("# Motif core metamodel, generated by motif-core. Do not edit by hand.\n");
    o.push_str(&format!("@prefix core: <{NAMESPACE}> .\n"));
    o.push_str("@prefix owl: <http://www.w3.org/2002/07/owl#> .\n");
    o.push_str("@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n\n");
    o.push_str(&format!(
        "<urn:motif:core> a owl:Ontology ;\n    owl:versionInfo \"{VERSION}\" ;\n    rdfs:label \"Motif core metamodel\" .\n\n"
    ));
    for (n, p, m) in CATEGORIES {
        o.push_str(&format!("core:{n} a owl:Class ;\n"));
        if !p.is_empty() {
            o.push_str(&format!("    rdfs:subClassOf core:{p} ;\n"));
        }
        o.push_str(&format!("    rdfs:comment \"{}\" .\n\n", esc(m)));
    }
    o.push_str("core:Endurant owl:disjointWith core:Perdurant, core:Intention, core:Situation .\n");
    o.push_str("core:Perdurant owl:disjointWith core:Intention, core:Situation .\n");
    o.push_str("core:Intention owl:disjointWith core:Situation .\n\n");
    for c in &CONCEPTS {
        o.push_str(&format!(
            "core:{} a owl:Class ;\n    rdfs:subClassOf core:{} ;\n    rdfs:label \"{}\" ;\n    rdfs:comment \"{}\" .\n\n",
            c.name,
            c.parent,
            esc(c.label),
            esc(c.meaning)
        ));
    }
    for (n, m) in RELATIONS {
        let p = n[..1].to_lowercase() + &n[1..];
        o.push_str(&format!(
            "core:{p} a owl:ObjectProperty ;\n    rdfs:label \"{n}\" ;\n    rdfs:comment \"{}\" .\n\n",
            esc(m)
        ));
    }
    o.push_str("core:Level a owl:Class ;\n    owl:oneOf ( core:Conceptual core:Logical core:Physical core:AsBuilt ) .\n");
    o.push_str(
        "core:Mode a owl:Class ;\n    owl:oneOf ( core:Definition core:Usage core:Individual ) .\n",
    );
    o.push_str("core:Grain a owl:Class ;\n    owl:oneOf ( core:Landscape core:System core:Unit core:Part core:Estate core:Domain core:Cluster core:Host core:Vm ) .\n");
    o.push_str("core:grain a owl:ObjectProperty, owl:FunctionalProperty ;\n    rdfs:domain core:Endurant ;\n    rdfs:range core:Grain .\n");
    o.push_str("core:level a owl:ObjectProperty, owl:FunctionalProperty ;\n    rdfs:domain core:Element ;\n    rdfs:range core:Level .\n");
    o.push_str("core:mode a owl:ObjectProperty, owl:FunctionalProperty ;\n    rdfs:domain core:Element ;\n    rdfs:range core:Mode .\n");
    // Technology domains: the fourth axis, a closed set grouped in families.
    o.push_str("\ncore:TechnologyDomain a owl:Class ;\n    rdfs:label \"Technology domain\" ;\n    owl:oneOf (");
    for d in &DOMAINS {
        o.push_str(&format!(" core:domain_{}", d.id));
    }
    o.push_str(" ) .\n");
    o.push_str("core:technologyDomain a owl:ObjectProperty ;\n    rdfs:domain core:Element ;\n    rdfs:range core:TechnologyDomain .\n");
    o.push_str("core:family a owl:DatatypeProperty ;\n    rdfs:domain core:TechnologyDomain .\n");
    for d in &DOMAINS {
        let fam = DOMAIN_FAMILIES
            .iter()
            .find(|(f, _)| *f == d.family)
            .map(|(_, l)| *l)
            .unwrap_or(d.family);
        o.push_str(&format!(
            "core:domain_{} a core:TechnologyDomain, owl:NamedIndividual ;\n    rdfs:label \"{}\" ;\n    core:family \"{}\" ;\n    rdfs:comment \"{}\" .\n",
            d.id,
            esc(d.label),
            esc(fam),
            esc(d.meaning)
        ));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::Registry;

    fn reg() -> Registry {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        r
    }

    #[test]
    fn has_43_concepts_in_8_areas_and_16_families() {
        assert_eq!(CONCEPTS.len(), 44);
        for c in &CONCEPTS {
            assert!(AREAS.iter().any(|(a, _)| *a == c.area), "{}", c.name);
        }
        let p = package();
        let rels = p
            .concepts
            .values()
            .filter(|c| c.kind == ConceptKind::Relationship && !c.is_abstract)
            .count();
        assert_eq!(rels, 16);
    }

    #[test]
    fn every_concept_sits_under_one_foundation_category() {
        let r = reg();
        for c in &CONCEPTS {
            let n = [ENDURANT, PERDURANT, INTENTION, SITUATION]
                .iter()
                .filter(|f| r.is_a(&t(c.name), &t(f)))
                .count();
            assert_eq!(n, 1, "{}", c.name);
        }
    }

    #[test]
    fn rules_follow_the_categories() {
        let r = reg();
        let ok = |f: &str, s: &str, tg: &str| r.check_relationship(&t(f), &t(s), &t(tg)).is_ok();
        assert!(ok("Assignment", "Component", "Function"));
        assert!(!ok("Assignment", "Function", "Component"));
        assert!(ok("Access", "Process", "Information"));
        assert!(!ok("Access", "Process", "Goal"));
        assert!(!ok("Composition", "Process", "Component"));
        assert!(ok("Specialisation", "Goal", "Goal"));
        assert!(!ok("DefinedBy", "Goal", "Outcome"));
        assert!(ok("Satisfaction", "Component", "Requirement"));
        assert!(ok("Association", "Gap", "Party"));
    }

    #[test]
    fn technology_domains_have_families_and_unique_ids() {
        for (i, d) in DOMAINS.iter().enumerate() {
            assert!(
                DOMAIN_FAMILIES.iter().any(|(f, _)| *f == d.family),
                "{}",
                d.id
            );
            assert!(DOMAINS[..i].iter().all(|x| x.id != d.id), "{}", d.id);
            // Ids never clash with a language prefix.
            assert!(
                ![
                    "core",
                    "archimate",
                    "sysml",
                    "uml",
                    "c4",
                    "bpmn",
                    "infra",
                    "vcf",
                    "k8s",
                    "ai",
                    "ad"
                ]
                .contains(&d.id),
                "{}",
                d.id
            );
        }
        assert_eq!(tech_domain("net").unwrap().shelf, "Networking");
    }

    #[test]
    fn turtle_is_checked_in_and_current() {
        let checked_in = include_str!("../core.ttl");
        assert_eq!(
            checked_in,
            turtle(),
            "core.ttl is stale: run `cargo run -p motif-core --example write_ttl`"
        );
    }
}
