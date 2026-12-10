//! How UML lands on the Motif core.
//!
//! UML says little about levels: a component can be logical or physical, a
//! class can be data or a part of code. Types map with no level, so the
//! level an element already has carries through.

use crate::{t, PREFIX};
use motif_meta::mapping::{Grade, MappingTable, RelationMapping, TypeMapping};
use motif_meta::TypeRef;

use Grade::*;

fn core(n: &str) -> TypeRef {
    TypeRef::new("core", n)
}

/// (UML type, core concept, grade, inbound only, note)
const ELEMENTS: &[(&str, &str, Grade, bool, &str)] = &[
    ("Component", "Component", Exact, false, ""),
    ("Interface", "Interface", Exact, false, ""),
    (
        "Class",
        "Information",
        Close,
        false,
        "A class taken as information it holds",
    ),
    ("DataType", "Information", Narrower, false, ""),
    ("Enumeration", "Information", Narrower, false, ""),
    (
        "Signal",
        "Information",
        Narrower,
        false,
        "Information sent as a signal",
    ),
    ("Collaboration", "Collaboration", Exact, false, ""),
    (
        "Actor",
        "Party",
        Close,
        false,
        "A person or system outside that uses the subject",
    ),
    ("Actor", "Role", Close, true, ""),
    ("Actor", "Stakeholder", Close, true, ""),
    (
        "UseCase",
        "Service",
        Close,
        false,
        "What the system does for its actors",
    ),
    ("UseCase", "Function", Close, true, ""),
    ("UseCase", "Interaction", Close, true, ""),
    ("Node", "Node", Exact, false, ""),
    ("Node", "Facility", Close, true, ""),
    (
        "Node",
        "Network",
        Close,
        true,
        "UML draws networks as nodes",
    ),
    ("Device", "Equipment", Close, false, ""),
    (
        "ExecutionEnvironment",
        "Node",
        Narrower,
        false,
        "Software that hosts others",
    ),
    ("Artifact", "Deployable", Exact, false, ""),
    ("Activity", "Process", Exact, false, ""),
    (
        "Action",
        "Process",
        Narrower,
        false,
        "One step of an activity",
    ),
    ("Action", "Function", Close, true, ""),
    ("AcceptEventAction", "Event", Close, false, ""),
    (
        "InitialNode",
        "Event",
        Narrower,
        false,
        "Where a flow starts",
    ),
    (
        "ActivityFinalNode",
        "Event",
        Narrower,
        false,
        "Where a flow ends",
    ),
    ("DecisionNode", "Junction", Exact, false, ""),
    ("ForkNode", "Junction", Exact, false, ""),
    ("Package", "Grouping", Close, false, ""),
    ("Package", "Plateau", Close, true, ""),
    ("Package", "Location", Close, true, ""),
    ("Constraint", "Constraint", Exact, false, ""),
    (
        "Constraint",
        "Requirement",
        Close,
        true,
        "UML has no requirements",
    ),
    ("Constraint", "Principle", Close, true, ""),
    ("Comment", "Assumption", Close, false, ""),
    ("Comment", "Value", Close, true, "UML has no values"),
];

/// (UML relationship, core relation, grade, inbound only, reversed, note)
const RELATIONS: &[(&str, &str, Grade, bool, bool, &str)] = &[
    ("Association", "Association", Exact, false, false, ""),
    (
        "Association",
        "Assignment",
        Close,
        true,
        false,
        "An actor associated with what it does",
    ),
    ("Composition", "Composition", Exact, false, false, ""),
    ("Aggregation", "Aggregation", Exact, false, false, ""),
    ("Generalization", "Specialisation", Exact, false, false, ""),
    ("Realization", "Realisation", Exact, false, false, ""),
    ("Realization", "Satisfaction", Close, true, false, ""),
    (
        "Usage",
        "Serving",
        Close,
        false,
        true,
        "The user depends on what serves it",
    ),
    (
        "Dependency",
        "Access",
        Close,
        false,
        false,
        "Depends on the data it reads or writes",
    ),
    ("Dependency", "Influence", Close, true, false, ""),
    ("Dependency", "Verification", Close, true, false, ""),
    ("Dependency", "LocatedAt", Close, true, false, ""),
    ("Dependency", "DefinedBy", Close, true, false, ""),
    (
        "Deployment",
        "Allocation",
        Close,
        false,
        false,
        "Deployed on",
    ),
    (
        "Manifestation",
        "Realisation",
        Close,
        false,
        false,
        "An artifact makes something real",
    ),
    ("Include", "Aggregation", Close, false, false, ""),
    ("Extend", "Association", Close, false, false, ""),
    ("ControlFlow", "Triggering", Exact, false, false, ""),
    ("ObjectFlow", "Flow", Exact, false, false, ""),
    ("Transition", "Triggering", Close, false, false, ""),
];

pub fn mapping() -> MappingTable {
    let mut m = MappingTable::new(PREFIX);
    for &(ty, c, grade, inbound_only, note) in ELEMENTS {
        m.elements.push(TypeMapping {
            language_type: t(ty),
            core: core(c),
            level: None,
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
    m.unmapped.push((
        t("State"),
        "The core has no states; kept under uml: on the way through".into(),
    ));
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package;
    use motif_meta::ConceptKind;

    #[test]
    fn every_uml_type_is_mapped_or_explained() {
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
                _ => {}
            }
        }
        // Every core concept architects use reaches UML somehow.
        for c in [
            "Party",
            "Role",
            "Component",
            "Node",
            "Service",
            "Process",
            "Information",
            "Interface",
            "Deployable",
            "Equipment",
            "Event",
            "Junction",
        ] {
            assert!(!m.inbound(&core(c)).is_empty(), "{c}");
        }
        for r in [
            "Serving",
            "Composition",
            "Assignment",
            "Flow",
            "Triggering",
            "Access",
            "Association",
        ] {
            assert!(!m.relation_inbound(&core(r)).is_empty(), "{r}");
        }
    }
}
