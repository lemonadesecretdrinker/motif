//! How C4 lands on the Motif core.
//!
//! People and software systems sit at the conceptual and logical levels,
//! containers and components at the logical level, and deployment nodes at
//! the physical level. C4 has no motivation, strategy or behaviour elements,
//! so those core concepts have no C4 counterpart and are reported as not
//! shown. Its one relationship, uses, runs against the core's serving.

use crate::{t, PREFIX};
use motif_meta::mapping::{Grade, Level, MappingTable, RelationMapping, TypeMapping};
use motif_meta::TypeRef;

use Grade::*;
use Level::*;

fn core(n: &str) -> TypeRef {
    TypeRef::new("core", n)
}

type Row = (
    &'static str,
    &'static str,
    Option<Level>,
    Grade,
    bool,
    &'static str,
);

const ELEMENTS: &[Row] = &[
    (
        "Person",
        "Role",
        Some(Conceptual),
        Close,
        false,
        "A user of the system, usually a role",
    ),
    (
        "Person",
        "Party",
        Some(Conceptual),
        Close,
        true,
        "A named person or organisation",
    ),
    (
        "Person",
        "Stakeholder",
        None,
        Close,
        true,
        "Someone with an interest in the system",
    ),
    (
        "SoftwareSystem",
        "Component",
        Some(Logical),
        Exact,
        false,
        "",
    ),
    (
        "SoftwareSystem",
        "Collaboration",
        Some(Logical),
        Close,
        true,
        "Several systems working together",
    ),
    (
        "SoftwareSystem",
        "Product",
        Some(Conceptual),
        Close,
        true,
        "What a customer gets",
    ),
    (
        "Container",
        "Component",
        Some(Logical),
        Narrower,
        false,
        "A separately deployable application or data store",
    ),
    (
        "Container",
        "Deployable",
        Some(Physical),
        Close,
        true,
        "What gets deployed",
    ),
    (
        "Component",
        "Component",
        Some(Logical),
        Narrower,
        false,
        "A grouping of code inside a container",
    ),
    (
        "Component",
        "Interface",
        Some(Logical),
        Close,
        true,
        "An entry point",
    ),
    ("DeploymentNode", "Node", Some(Physical), Exact, false, ""),
    (
        "DeploymentNode",
        "Facility",
        Some(Physical),
        Close,
        true,
        "A data centre or site",
    ),
    (
        "DeploymentNode",
        "Location",
        None,
        Close,
        true,
        "Where things run",
    ),
    (
        "InfrastructureNode",
        "Equipment",
        Some(Physical),
        Close,
        false,
        "A load balancer, firewall or DNS service",
    ),
    (
        "InfrastructureNode",
        "Network",
        Some(Physical),
        Close,
        true,
        "",
    ),
];

/// (C4 relationship, core relation, grade, inbound only, reversed, note)
const RELATIONS: &[(&str, &str, Grade, bool, bool, &str)] = &[
    (
        "Uses",
        "Serving",
        Close,
        false,
        true,
        "Consumer uses provider: serving read backwards",
    ),
    (
        "Uses",
        "Flow",
        Close,
        true,
        false,
        "Something passed from one to the other",
    ),
    ("Uses", "Triggering", Close, true, false, ""),
    ("Uses", "Access", Close, true, false, "Reads or writes"),
    ("Uses", "Assignment", Close, true, false, ""),
    ("Uses", "Realisation", Close, true, false, ""),
    (
        "Uses",
        "Association",
        Close,
        true,
        false,
        "C4 has no plain association",
    ),
    ("Contains", "Composition", Exact, false, false, ""),
    ("Contains", "Aggregation", Close, true, false, ""),
    (
        "Deploys",
        "Allocation",
        Close,
        false,
        true,
        "The node hosts the container: allocation read backwards",
    ),
    ("Deploys", "Assignment", Close, true, false, ""),
];

pub fn mapping() -> MappingTable {
    let mut m = MappingTable::new(PREFIX);
    for &(ty, c, level, grade, inbound_only, note) in ELEMENTS {
        m.elements.push(TypeMapping {
            language_type: t(ty),
            core: core(c),
            level,
            mode: None,
            grade,
            when: None,
            inbound_only,
            note: note.into(),
        });
    }
    for &(ty, c, grade, inbound_only, reversed, note) in RELATIONS {
        m.relations.push(RelationMapping {
            language_type: t(ty),
            core: core(c),
            grade,
            when: None,
            inbound_only,
            reversed,
            note: note.into(),
        });
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package;
    use motif_meta::ConceptKind;

    #[test]
    fn every_c4_type_reaches_the_core() {
        let p = package();
        let m = mapping();
        for (ty, c) in &p.concepts {
            if c.is_abstract {
                continue;
            }
            match c.kind {
                ConceptKind::Element => assert!(!m.outbound(ty).is_empty(), "{ty}"),
                ConceptKind::Relationship => assert!(!m.relation_outbound(ty).is_empty(), "{ty}"),
            }
        }
        // Anything else can still come in, as an association stand-in.
        assert!(!m.relation_inbound(&core("Association")).is_empty());
    }
}
