//! How ArchiMate 3.2 lands on the Motif core.
//!
//! ArchiMate's layers fix the level: business is conceptual, application is
//! logical, technology and physical are physical. ArchiMate has no split
//! between definition and usage, so mode is left open.

use crate::{t, PREFIX};
use motif_meta::mapping::{Grade, Level, MappingTable, RelationMapping, TypeMapping, ValueMapping};
use motif_meta::TypeRef;

fn core(n: &str) -> TypeRef {
    TypeRef::new("core", n)
}

use Grade::*;
use Level::*;

/// (ArchiMate type, core concept, level, grade, inbound only, note)
type Row = (
    &'static str,
    &'static str,
    Option<Level>,
    Grade,
    bool,
    &'static str,
);

const ELEMENTS: &[Row] = &[
    ("BusinessActor", "Party", Some(Conceptual), Exact, false, ""),
    ("BusinessRole", "Role", Some(Conceptual), Exact, false, ""),
    (
        "BusinessCollaboration",
        "Collaboration",
        Some(Conceptual),
        Exact,
        false,
        "",
    ),
    (
        "BusinessInterface",
        "Interface",
        Some(Conceptual),
        Exact,
        false,
        "",
    ),
    (
        "BusinessProcess",
        "Process",
        Some(Conceptual),
        Exact,
        false,
        "",
    ),
    (
        "BusinessFunction",
        "Function",
        Some(Conceptual),
        Exact,
        false,
        "",
    ),
    (
        "BusinessInteraction",
        "Interaction",
        Some(Conceptual),
        Exact,
        false,
        "",
    ),
    ("BusinessEvent", "Event", Some(Conceptual), Exact, false, ""),
    (
        "BusinessService",
        "Service",
        Some(Conceptual),
        Exact,
        false,
        "",
    ),
    (
        "BusinessObject",
        "Information",
        Some(Conceptual),
        Exact,
        false,
        "",
    ),
    (
        "Contract",
        "Information",
        Some(Conceptual),
        Narrower,
        false,
        "An agreement; kept as a specialised business object",
    ),
    (
        "Representation",
        "Information",
        Some(Physical),
        Close,
        false,
        "A perceptible form of information",
    ),
    ("Product", "Product", Some(Conceptual), Exact, false, ""),
    (
        "ApplicationComponent",
        "Component",
        Some(Logical),
        Exact,
        false,
        "",
    ),
    (
        "ApplicationCollaboration",
        "Collaboration",
        Some(Logical),
        Exact,
        false,
        "",
    ),
    (
        "ApplicationInterface",
        "Interface",
        Some(Logical),
        Exact,
        false,
        "",
    ),
    (
        "ApplicationFunction",
        "Function",
        Some(Logical),
        Exact,
        false,
        "",
    ),
    (
        "ApplicationInteraction",
        "Interaction",
        Some(Logical),
        Exact,
        false,
        "",
    ),
    (
        "ApplicationProcess",
        "Process",
        Some(Logical),
        Exact,
        false,
        "",
    ),
    ("ApplicationEvent", "Event", Some(Logical), Exact, false, ""),
    (
        "ApplicationService",
        "Service",
        Some(Logical),
        Exact,
        false,
        "",
    ),
    ("DataObject", "Information", Some(Logical), Exact, false, ""),
    ("Node", "Node", Some(Physical), Exact, false, ""),
    (
        "Device",
        "Equipment",
        Some(Physical),
        Close,
        false,
        "Computing hardware",
    ),
    (
        "SystemSoftware",
        "Component",
        Some(Physical),
        Narrower,
        false,
        "Software named at the physical level",
    ),
    (
        "TechnologyCollaboration",
        "Collaboration",
        Some(Physical),
        Exact,
        false,
        "",
    ),
    (
        "TechnologyInterface",
        "Interface",
        Some(Physical),
        Exact,
        false,
        "",
    ),
    (
        "Path",
        "Network",
        Some(Physical),
        Close,
        false,
        "A logical link between nodes",
    ),
    (
        "CommunicationNetwork",
        "Network",
        Some(Physical),
        Exact,
        false,
        "",
    ),
    (
        "TechnologyFunction",
        "Function",
        Some(Physical),
        Exact,
        false,
        "",
    ),
    (
        "TechnologyProcess",
        "Process",
        Some(Physical),
        Exact,
        false,
        "",
    ),
    (
        "TechnologyInteraction",
        "Interaction",
        Some(Physical),
        Exact,
        false,
        "",
    ),
    ("TechnologyEvent", "Event", Some(Physical), Exact, false, ""),
    (
        "TechnologyService",
        "Service",
        Some(Physical),
        Exact,
        false,
        "",
    ),
    (
        "Artifact",
        "Information",
        Some(Physical),
        Exact,
        false,
        "A file or record",
    ),
    (
        "Artifact",
        "Deployable",
        Some(Physical),
        Close,
        true,
        "A built package shown as an artifact",
    ),
    ("Equipment", "Equipment", Some(Physical), Exact, false, ""),
    ("Facility", "Facility", Some(Physical), Exact, false, ""),
    (
        "DistributionNetwork",
        "Network",
        Some(Physical),
        Exact,
        false,
        "For material",
    ),
    ("Material", "Material", Some(Physical), Exact, false, ""),
    ("Stakeholder", "Stakeholder", None, Exact, false, ""),
    ("Driver", "Driver", None, Exact, false, ""),
    (
        "Driver",
        "Concern",
        None,
        Close,
        true,
        "ArchiMate has no concern element",
    ),
    ("Assessment", "Assessment", None, Exact, false, ""),
    ("Goal", "Goal", None, Exact, false, ""),
    ("Outcome", "Outcome", None, Exact, false, ""),
    (
        "Outcome",
        "Measure",
        None,
        Close,
        true,
        "No measure element; the measure rides on an outcome",
    ),
    ("Principle", "Principle", None, Exact, false, ""),
    ("Requirement", "Requirement", None, Exact, false, ""),
    ("Constraint", "Constraint", None, Exact, false, ""),
    (
        "Assessment",
        "Risk",
        None,
        Close,
        true,
        "A risk is an assessment, as in the Risk and Security overlay",
    ),
    (
        "Assessment",
        "Assumption",
        None,
        Close,
        true,
        "ArchiMate has no assumption element; an assessment holds it",
    ),
    (
        "Meaning",
        "Information",
        Some(Conceptual),
        Close,
        false,
        "An interpretation of information",
    ),
    (
        "Meaning",
        "Term",
        None,
        Close,
        true,
        "A defined term is drawn as a meaning",
    ),
    ("Value", "Value", None, Exact, false, ""),
    ("Resource", "Resource", None, Exact, false, ""),
    ("Capability", "Capability", None, Exact, false, ""),
    ("ValueStream", "ValueStream", None, Exact, false, ""),
    ("CourseOfAction", "CourseOfAction", None, Exact, false, ""),
    ("WorkPackage", "WorkPackage", None, Exact, false, ""),
    ("Deliverable", "Deliverable", None, Exact, false, ""),
    (
        "ImplementationEvent",
        "Event",
        None,
        Narrower,
        false,
        "An event in a change programme",
    ),
    ("Plateau", "Plateau", None, Exact, false, ""),
    ("Gap", "Gap", None, Exact, false, ""),
    ("Location", "Location", None, Exact, false, ""),
    ("Grouping", "Grouping", None, Exact, false, ""),
    (
        "Grouping",
        "Decision",
        None,
        Close,
        true,
        "No decision element; a grouping of the options",
    ),
];

/// (ArchiMate relationship, core family, grade, inbound only, note)
const RELATIONS: &[(&str, &str, Grade, bool, &str)] = &[
    ("CompositionRelationship", "Composition", Exact, false, ""),
    ("AggregationRelationship", "Aggregation", Exact, false, ""),
    ("AssignmentRelationship", "Assignment", Exact, false, ""),
    ("RealizationRelationship", "Realisation", Exact, false, ""),
    ("ServingRelationship", "Serving", Exact, false, ""),
    ("AccessRelationship", "Access", Exact, false, ""),
    ("InfluenceRelationship", "Influence", Exact, false, ""),
    ("TriggeringRelationship", "Triggering", Exact, false, ""),
    (
        "FlowRelationship",
        "Flow",
        Narrower,
        false,
        "No typed item; the item is kept as residue",
    ),
    (
        "SpecializationRelationship",
        "Specialisation",
        Exact,
        false,
        "",
    ),
    ("AssociationRelationship", "Association", Exact, false, ""),
    (
        "RealizationRelationship",
        "Allocation",
        Close,
        true,
        "Placing a logical element on a physical one",
    ),
    (
        "RealizationRelationship",
        "Satisfaction",
        Close,
        true,
        "Meeting a requirement",
    ),
    (
        "AggregationRelationship",
        "LocatedAt",
        Close,
        true,
        "Location aggregates what is there",
    ),
    (
        "SpecializationRelationship",
        "DefinedBy",
        Close,
        true,
        "No usage-to-definition link",
    ),
    (
        "AssociationRelationship",
        "Verification",
        Close,
        true,
        "No verify relationship; a labelled association",
    ),
];

pub fn mapping() -> MappingTable {
    let mut m = MappingTable::new(PREFIX);
    for &(a, c, level, grade, inbound_only, note) in ELEMENTS {
        m.elements.push(TypeMapping {
            language_type: t(a),
            core: core(c),
            level,
            mode: None,
            grain: None,
            grade,
            when: None,
            inbound_only,
            note: note.into(),
        });
    }
    for &(a, c, grade, inbound_only, note) in RELATIONS {
        m.relations.push(RelationMapping {
            language_type: t(a),
            core: core(c),
            grade,
            when: None,
            inbound_only,
            reversed: false,
            note: note.into(),
        });
    }
    m.elements.push(TypeMapping {
        language_type: t("Junction"),
        core: core("Junction"),
        level: None,
        mode: None,
        grain: None,
        grade: Exact,
        when: None,
        inbound_only: false,
        note: String::new(),
    });
    m.values.extend([
        ValueMapping::new(t("Junction"), "type", "and", "kind", "and"),
        ValueMapping::new(t("Junction"), "type", "or", "kind", "or"),
        ValueMapping::new(t("Junction"), "type", "or", "kind", "xor").inbound_only(),
    ]);
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::ConceptKind;

    #[test]
    fn every_concrete_archimate_type_is_mapped_or_explained() {
        let p = crate::package();
        let m = mapping();
        for (ty, c) in &p.concepts {
            if c.is_abstract {
                continue;
            }
            let mapped = match c.kind {
                ConceptKind::Element => !m.outbound(ty).is_empty() || m.is_unmapped(ty),
                ConceptKind::Relationship => !m.relation_outbound(ty).is_empty(),
                // Notation types (diagrams, notes, groups on views) are not model content.
                _ => true,
            };
            assert!(mapped, "{ty} has no mapping");
        }
    }
}
