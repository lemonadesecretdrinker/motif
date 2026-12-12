//! How the SysML v2 subset lands on the Motif core.
//!
//! SysML v2 is general purpose: one part definition can be software,
//! hardware, a site or a person. The `sysml:layer` and `sysml:behaviour`
//! properties (metadata in the textual notation) settle which core concept a
//! part, item or action stands for. Without them the mapping is broader and
//! translation asks. Definitions and usages fix the mode; nothing fixes the
//! level, which travels as a property.

use crate::{t, BEHAVIOUR_KEY, LAYER_KEY, PREFIX};
use motif_meta::mapping::{
    Condition, Grade, MappingTable, Mode, RelationMapping, TypeMapping, ValueMapping,
};
use motif_meta::TypeRef;

use Grade::*;

fn core(n: &str) -> TypeRef {
    TypeRef::new("core", n)
}

struct B {
    m: MappingTable,
}

impl B {
    #[allow(clippy::too_many_arguments)]
    fn el(
        &mut self,
        ty: &str,
        c: &str,
        mode: Option<Mode>,
        grade: Grade,
        when: Option<(&str, &str)>,
        inbound_only: bool,
        note: &str,
    ) {
        self.m.elements.push(TypeMapping {
            language_type: t(ty),
            core: core(c),
            level: None,
            mode,
            grain: None,
            grade,
            when: when.map(|(k, v)| Condition::new(k, v)),
            inbound_only,
            note: note.into(),
        });
    }
    fn rel(&mut self, ty: &str, c: &str, grade: Grade, inbound_only: bool, note: &str) {
        self.m.relations.push(RelationMapping {
            language_type: t(ty),
            core: core(c),
            grade,
            when: None,
            inbound_only,
            reversed: false,
            note: note.into(),
        });
    }
}

pub fn mapping() -> MappingTable {
    let mut b = B {
        m: MappingTable::new(PREFIX),
    };
    let u = Some(Mode::Usage);
    let d = Some(Mode::Definition);
    // Parts: usages first, so a translation with no mode prefers a usage.
    for (ty, mode) in [("PartUsage", u), ("PartDefinition", d)] {
        b.el(
            ty,
            "Component",
            mode,
            Exact,
            Some((LAYER_KEY, "software")),
            false,
            "",
        );
        b.el(
            ty,
            "Node",
            mode,
            Exact,
            Some((LAYER_KEY, "platform")),
            false,
            "",
        );
        b.el(
            ty,
            "Equipment",
            mode,
            Exact,
            Some((LAYER_KEY, "hardware")),
            false,
            "",
        );
        b.el(
            ty,
            "Facility",
            mode,
            Exact,
            Some((LAYER_KEY, "facility")),
            false,
            "",
        );
        b.el(
            ty,
            "Party",
            mode,
            Exact,
            Some((LAYER_KEY, "organisation")),
            false,
            "",
        );
        b.el(
            ty,
            "Role",
            mode,
            Close,
            Some((LAYER_KEY, "actor")),
            false,
            "An actor in a use case",
        );
        b.el(
            ty,
            "Collaboration",
            mode,
            Close,
            Some((LAYER_KEY, "collaboration")),
            false,
            "",
        );
        b.el(
            ty,
            "Capability",
            mode,
            Close,
            Some((LAYER_KEY, "capability")),
            false,
            "",
        );
        b.el(
            ty,
            "Resource",
            mode,
            Close,
            Some((LAYER_KEY, "resource")),
            false,
            "",
        );
        b.el(
            ty,
            "Product",
            mode,
            Close,
            Some((LAYER_KEY, "product")),
            false,
            "",
        );
        b.el(
            ty,
            "Location",
            mode,
            Close,
            Some((LAYER_KEY, "location")),
            false,
            "",
        );
        b.el(
            ty,
            "Stakeholder",
            mode,
            Close,
            Some((LAYER_KEY, "stakeholder")),
            false,
            "",
        );
        b.el(
            ty,
            "Component",
            mode,
            Broader,
            None,
            false,
            "A part with no layer could be software, hardware, a site or people",
        );
    }
    for (ty, mode) in [("ItemUsage", u), ("ItemDefinition", d)] {
        b.el(
            ty,
            "Material",
            mode,
            Exact,
            Some((LAYER_KEY, "material")),
            false,
            "",
        );
        b.el(
            ty,
            "Deployable",
            mode,
            Close,
            Some((LAYER_KEY, "artifact")),
            false,
            "",
        );
        b.el(
            ty,
            "Deliverable",
            mode,
            Close,
            Some((LAYER_KEY, "deliverable")),
            false,
            "",
        );
        b.el(
            ty,
            "Information",
            mode,
            Broader,
            None,
            false,
            "Items can also be material",
        );
    }
    b.el("PortUsage", "Interface", u, Exact, None, false, "");
    b.el("PortDefinition", "Interface", d, Exact, None, false, "");
    b.el(
        "InterfaceDefinition",
        "Network",
        d,
        Close,
        None,
        false,
        "A connection type between ports",
    );
    for (ty, mode) in [("ActionUsage", u), ("ActionDefinition", d)] {
        b.el(
            ty,
            "Process",
            mode,
            Exact,
            Some((BEHAVIOUR_KEY, "process")),
            false,
            "",
        );
        b.el(
            ty,
            "Interaction",
            mode,
            Close,
            Some((BEHAVIOUR_KEY, "interaction")),
            false,
            "",
        );
        b.el(
            ty,
            "Service",
            mode,
            Close,
            Some((BEHAVIOUR_KEY, "service")),
            false,
            "No service element",
        );
        b.el(
            ty,
            "ValueStream",
            mode,
            Close,
            Some((BEHAVIOUR_KEY, "value_stream")),
            false,
            "",
        );
        b.el(
            ty,
            "WorkPackage",
            mode,
            Close,
            Some((BEHAVIOUR_KEY, "work_package")),
            false,
            "",
        );
        b.el(ty, "Function", mode, Exact, None, false, "");
    }
    b.el(
        "AcceptActionUsage",
        "Event",
        u,
        Close,
        None,
        false,
        "Waiting for something to happen",
    );
    b.el(
        "StateUsage",
        "Process",
        u,
        Close,
        None,
        false,
        "A lifecycle",
    );
    b.el(
        "StateDefinition",
        "Process",
        d,
        Close,
        None,
        false,
        "A lifecycle",
    );
    b.el(
        "StateDefinition",
        "Plateau",
        d,
        Close,
        None,
        true,
        "A state of the whole architecture",
    );
    b.el(
        "RequirementDefinition",
        "Requirement",
        d,
        Exact,
        None,
        false,
        "",
    );
    b.el("RequirementUsage", "Requirement", u, Exact, None, false, "");
    b.el(
        "ConstraintDefinition",
        "Constraint",
        d,
        Close,
        None,
        false,
        "A condition that must hold; the core's constraint limits a design",
    );
    b.el("ConcernDefinition", "Concern", d, Exact, None, false, "");
    b.el(
        "ItemDefinition",
        "Term",
        d,
        Close,
        Some((LAYER_KEY, "term")),
        true,
        "A defined term is kept as an item definition; its definition is the documentation",
    );
    for c in [
        "Goal",
        "Outcome",
        "Principle",
        "Driver",
        "Assessment",
        "CourseOfAction",
        "Gap",
        "Value",
        "Assumption",
        "Risk",
    ] {
        b.el(
            "RequirementDefinition",
            c,
            d,
            Close,
            None,
            true,
            "No motivation element beyond requirements and concerns",
        );
    }
    b.el(
        "AttributeUsage",
        "Measure",
        u,
        Close,
        None,
        false,
        "A quantity with a unit",
    );
    b.el(
        "AttributeDefinition",
        "Measure",
        d,
        Close,
        None,
        false,
        "A quantity with a unit",
    );
    b.el(
        "AnalysisCaseDefinition",
        "Decision",
        d,
        Close,
        None,
        false,
        "A trade study",
    );
    b.el(
        "Package",
        "Grouping",
        None,
        Close,
        None,
        false,
        "A namespace, not a meaningful set",
    );

    b.rel("OwnedMember", "Composition", Exact, false, "");
    b.rel("ReferenceMember", "Aggregation", Close, false, "");
    b.rel("Specialization", "Specialisation", Exact, false, "");
    b.rel("FeatureTyping", "DefinedBy", Exact, false, "");
    b.rel("Perform", "Assignment", Exact, false, "");
    b.rel("Exhibit", "Assignment", Exact, false, "");
    b.rel("Succession", "Triggering", Exact, false, "");
    b.rel("FlowConnection", "Flow", Exact, false, "");
    b.rel("Satisfy", "Satisfaction", Exact, false, "");
    b.rel("Verify", "Verification", Exact, false, "");
    b.rel("Allocation", "Allocation", Exact, false, "");
    b.rel(
        "ConnectionUsage",
        "Serving",
        Close,
        false,
        "A connection to a provided port",
    );
    b.rel("Dependency", "Association", Exact, false, "");
    b.rel(
        "Dependency",
        "Realisation",
        Close,
        true,
        "A refinement dependency",
    );
    b.rel("Dependency", "Influence", Close, true, "");
    b.rel(
        "Dependency",
        "Access",
        Close,
        true,
        "Reads or writes an item",
    );
    b.rel("Dependency", "LocatedAt", Close, true, "");
    // Control nodes are junctions; which one says what kind.
    for (ty, kind) in [
        ("DecisionNode", "xor"),
        ("ForkNode", "and"),
        ("MergeNode", "xor"),
        ("JoinNode", "and"),
    ] {
        b.el(
            ty,
            "Junction",
            u,
            Narrower,
            None,
            false,
            "A control node in an action flow",
        );
        b.m.values
            .push(ValueMapping::new(t(ty), "", "", "kind", kind));
    }
    b.m
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::ConceptKind;

    #[test]
    fn every_type_maps_and_every_core_concept_has_a_way_in() {
        let p = crate::package();
        let m = mapping();
        for (ty, c) in &p.concepts {
            if c.is_abstract {
                continue;
            }
            match c.kind {
                ConceptKind::Element => assert!(!m.outbound(ty).is_empty(), "{ty}"),
                ConceptKind::Relationship => assert!(!m.relation_outbound(ty).is_empty(), "{ty}"),
                #[allow(unreachable_patterns)]
                _ => {}
            }
        }
        for cc in motif_core::CONCEPTS.iter() {
            let c = core(cc.name);
            assert!(
                !m.inbound(&c).is_empty(),
                "no way into SysML for {}",
                cc.name
            );
        }
        for (r, _) in motif_core::RELATIONS {
            assert!(
                !m.relation_inbound(&core(r)).is_empty(),
                "no way into SysML for {r}"
            );
        }
    }
}
