//! How BPMN 2.0 lands on the Motif core.
//!
//! BPMN fixes behaviour precisely and structure loosely: a pool can be an
//! organisation or a system, a lane a role or a department. Gateways are core
//! junctions, and their type carries across as the junction's kind.
//!
//! BPMN draws how a business works, so its elements sit at the conceptual
//! level unless the model says otherwise: a task becomes a business process
//! in ArchiMate, an event a business event. An element translated from a
//! logical or physical one keeps its own level.

use crate::{t, PREFIX};
use motif_meta::mapping::{Grade, Level, MappingTable, RelationMapping, TypeMapping, ValueMapping};
use motif_meta::TypeRef;

use Grade::*;

fn core(n: &str) -> TypeRef {
    TypeRef::new("core", n)
}

/// (BPMN type, core concept, grade, inbound only, note)
const ELEMENTS: &[(&str, &str, Grade, bool, &str)] = &[
    // A core process drawn in BPMN is a task unless it says otherwise: a
    // task is what sequence flows join. A whole BPMN process (what a pool
    // runs) is kept by its saved type.
    ("Task", "Process", Exact, false, "An atomic unit of work"),
    (
        "Process",
        "Process",
        Close,
        false,
        "The whole flow a pool carries out",
    ),
    (
        "Process",
        "ValueStream",
        Close,
        true,
        "A value stream drawn as an end-to-end process",
    ),
    (
        "SubProcess",
        "Process",
        Narrower,
        false,
        "A process inside another",
    ),
    (
        "CallActivity",
        "Process",
        Close,
        false,
        "A call to a reusable process",
    ),
    ("Task", "Function", Close, true, "BPMN has no functions"),
    ("Task", "Interaction", Close, true, ""),
    (
        "Task",
        "Service",
        Close,
        true,
        "BPMN has no services; a service task stands in",
    ),
    ("IntermediateEvent", "Event", Exact, false, ""),
    ("StartEvent", "Event", Narrower, false, ""),
    ("EndEvent", "Event", Narrower, false, ""),
    ("DataObject", "Information", Exact, false, ""),
    (
        "DataStore",
        "Information",
        Narrower,
        false,
        "Information that persists",
    ),
    (
        "Message",
        "Information",
        Narrower,
        false,
        "Information passed between participants",
    ),
    (
        "Participant",
        "Party",
        Close,
        false,
        "A pool: an organisation or a system",
    ),
    (
        "Participant",
        "Component",
        Close,
        true,
        "A system drawn as a pool",
    ),
    ("Participant", "Collaboration", Close, true, ""),
    (
        "Lane",
        "Role",
        Close,
        false,
        "A lane: a role or a department",
    ),
    ("Gateway", "Junction", Exact, false, ""),
];

/// (BPMN relationship, core relation, grade, inbound only, reversed, note)
const RELATIONS: &[(&str, &str, Grade, bool, bool, &str)] = &[
    ("SequenceFlow", "Triggering", Exact, false, false, ""),
    ("MessageFlow", "Flow", Exact, false, false, ""),
    (
        "DataOutputAssociation",
        "Access",
        Close,
        false,
        false,
        "The activity writes the data",
    ),
    (
        "DataInputAssociation",
        "Access",
        Close,
        false,
        true,
        "The activity reads the data: access read backwards",
    ),
    ("LaneMembership", "Assignment", Exact, false, false, ""),
    (
        "LaneSet",
        "Assignment",
        Close,
        false,
        false,
        "The pool's party fills the lane's role",
    ),
    (
        "Executes",
        "Assignment",
        Close,
        false,
        false,
        "The pool carries out the process",
    ),
    ("Contains", "Composition", Exact, false, false, ""),
    ("Contains", "Aggregation", Close, true, false, ""),
    ("Association", "Association", Exact, false, false, ""),
];

pub fn mapping() -> MappingTable {
    let mut m = MappingTable::new(PREFIX);
    for &(ty, c, grade, inbound_only, note) in ELEMENTS {
        m.elements.push(TypeMapping {
            language_type: t(ty),
            core: core(c),
            // Gateways are junctions, which have no level.
            level: (c != "Junction").then_some(Level::Conceptual),
            mode: None,
            grain: None,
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
    let g = || t("Gateway");
    m.values.extend([
        ValueMapping::new(g(), "gatewayType", "parallel", "kind", "and"),
        ValueMapping::new(g(), "gatewayType", "exclusive", "kind", "xor"),
        ValueMapping::new(g(), "gatewayType", "inclusive", "kind", "or"),
        ValueMapping::new(g(), "gatewayType", "eventBased", "kind", "xor"),
        ValueMapping::new(g(), "gatewayType", "complex", "kind", "or"),
    ]);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package;
    use motif_meta::ConceptKind;

    #[test]
    fn every_bpmn_type_is_mapped_or_explained() {
        let p = package();
        let m = mapping();
        for (ty, c) in &p.concepts {
            if c.is_abstract {
                continue;
            }
            match c.kind {
                ConceptKind::Element => {
                    assert!(!m.outbound(ty).is_empty() || m.is_unmapped(ty), "{ty}")
                }
                ConceptKind::Relationship => assert!(!m.relation_outbound(ty).is_empty(), "{ty}"),
                #[allow(unreachable_patterns)]
                _ => {}
            }
        }
        assert!(!m.relation_inbound(&core("Association")).is_empty());
    }
}
