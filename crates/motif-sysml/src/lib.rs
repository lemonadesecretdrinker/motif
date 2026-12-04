//! A first SysML v2 language package: the subset Motif needs to translate
//! architecture models to and from ArchiMate, through the core.
//!
//! Covered: part, item, port, interface, action, state, requirement,
//! constraint, concern, attribute and analysis case definitions and usages,
//! packages, and the relationships between them (ownership, typing,
//! specialisation, perform, exhibit, succession, flow, satisfy, verify,
//! allocate, connect, dependency).
//!
//! SysML v2 models connections, flows and successions as features rather than
//! relationships. Motif holds them as typed relationships between the things
//! they join, which is what a translation needs, and prints them back in
//! SysML v2 textual notation with [`to_text`].

use indexmap::IndexMap;
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, RelationRule, RelationshipTable,
    TypeRef,
};
use std::sync::Arc;

mod mapping;
mod text;
pub use mapping::mapping;
pub use text::to_text;

pub const PREFIX: &str = "sysml";
pub const VERSION: &str = "2.0";
/// Free property that says what a part or item stands for: software, platform,
/// hardware, facility, actor, organisation, collaboration, capability,
/// material or artifact. It is SysML metadata in the textual notation.
pub const LAYER_KEY: &str = "sysml:layer";
/// Free property that says what kind of behaviour an action is: process,
/// interaction, service, value_stream or work_package. Unset means function.
pub const BEHAVIOUR_KEY: &str = "sysml:behaviour";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

/// (concrete type, keyword in the textual notation, family, definition?)
pub const ELEMENTS: &[(&str, &str, &str, bool)] = &[
    ("PartDefinition", "part def", "Part", true),
    ("PartUsage", "part", "Part", false),
    ("ItemDefinition", "item def", "Item", true),
    ("ItemUsage", "item", "Item", false),
    ("PortDefinition", "port def", "Port", true),
    ("PortUsage", "port", "Port", false),
    ("InterfaceDefinition", "interface def", "Interface", true),
    ("ActionDefinition", "action def", "Action", true),
    ("ActionUsage", "action", "Action", false),
    ("AcceptActionUsage", "action", "Action", false),
    ("DecisionNode", "decide", "Action", false),
    ("MergeNode", "merge", "Action", false),
    ("ForkNode", "fork", "Action", false),
    ("JoinNode", "join", "Action", false),
    ("StateDefinition", "state def", "State", true),
    ("StateUsage", "state", "State", false),
    (
        "RequirementDefinition",
        "requirement def",
        "Requirement",
        true,
    ),
    ("RequirementUsage", "requirement", "Requirement", false),
    (
        "ConstraintDefinition",
        "constraint def",
        "Requirement",
        true,
    ),
    ("ConcernDefinition", "concern def", "Requirement", true),
    ("AttributeDefinition", "attribute def", "Attribute", true),
    ("AttributeUsage", "attribute", "Attribute", false),
    ("AnalysisCaseDefinition", "analysis def", "Case", true),
    ("Package", "package", "Namespace", false),
];

pub const RELATIONSHIPS: &[&str] = &[
    "OwnedMember",
    "ReferenceMember",
    "Specialization",
    "FeatureTyping",
    "Perform",
    "Exhibit",
    "Succession",
    "FlowConnection",
    "Satisfy",
    "Verify",
    "Allocation",
    "ConnectionUsage",
    "Dependency",
];

const RULES: &[(&str, &str, &str)] = &[
    ("OwnedMember", "Element", "Element"),
    ("ReferenceMember", "Element", "Usage"),
    ("Specialization", "Definition", "Definition"),
    ("FeatureTyping", "Usage", "Definition"),
    ("Perform", "Part", "Action"),
    ("Exhibit", "Part", "State"),
    ("Succession", "Action", "Action"),
    ("Succession", "State", "State"),
    ("FlowConnection", "Action", "Action"),
    ("FlowConnection", "Part", "Part"),
    ("FlowConnection", "Port", "Port"),
    ("Satisfy", "Element", "Requirement"),
    ("Verify", "Element", "Requirement"),
    ("Allocation", "Element", "Element"),
    ("ConnectionUsage", "Part", "Part"),
    ("ConnectionUsage", "Port", "Port"),
    ("ConnectionUsage", "Part", "Port"),
    ("Dependency", "Element", "Element"),
];

pub fn package() -> Arc<MetamodelPackage> {
    let mut concepts = IndexMap::new();
    let mut add = |name: &str, kind, abs, sup: Vec<&str>, props: Vec<PropertyDef>| {
        concepts.insert(
            t(name),
            ConceptType {
                id: t(name),
                name: name.into(),
                kind,
                is_abstract: abs,
                supertypes: sup.into_iter().map(t).collect(),
                properties: props,
            },
        );
    };
    use ConceptKind::*;
    add("Element", Element, true, vec![], vec![]);
    add("Definition", Element, true, vec!["Element"], vec![]);
    add("Usage", Element, true, vec!["Element"], vec![]);
    for fam in [
        "Part",
        "Item",
        "Port",
        "Interface",
        "Action",
        "State",
        "Requirement",
        "Attribute",
        "Case",
        "Namespace",
    ] {
        add(fam, Element, true, vec!["Element"], vec![]);
    }
    for &(name, _, fam, def) in ELEMENTS {
        let mode = if name == "Package" {
            "Element"
        } else if def {
            "Definition"
        } else {
            "Usage"
        };
        add(name, Element, false, vec![mode, fam], vec![]);
    }
    add("Relationship", Relationship, true, vec![], vec![]);
    for r in RELATIONSHIPS {
        add(r, Relationship, false, vec!["Relationship"], vec![]);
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
        name: "SysML v2 (Motif subset)".into(),
        version: VERSION.into(),
        concepts,
        relationships: rel,
        viewpoints: vec![],
    })
}

/// The textual keyword for an element type, if it is one of ours.
pub fn keyword(ty: &TypeRef) -> Option<&'static str> {
    ELEMENTS
        .iter()
        .find(|(n, ..)| ty.package() == PREFIX && ty.local_name() == *n)
        .map(|(_, k, ..)| *k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::Registry;

    #[test]
    fn rules_hold_through_families() {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        assert!(r
            .check_relationship(&t("Perform"), &t("PartUsage"), &t("ActionUsage"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Perform"), &t("ActionUsage"), &t("PartUsage"))
            .is_err());
        assert!(r
            .check_relationship(&t("FeatureTyping"), &t("PartUsage"), &t("PartDefinition"))
            .is_ok());
        assert!(r
            .check_relationship(&t("FeatureTyping"), &t("PartDefinition"), &t("PartUsage"))
            .is_err());
        assert!(r
            .check_relationship(&t("Satisfy"), &t("PartUsage"), &t("RequirementDefinition"))
            .is_ok());
    }
}
