//! The architecture description layer, after ISO/IEC/IEEE 42010.
//!
//! The core says what things are. This layer says how an architecture is
//! described: an architecture description of an entity of interest names
//! its stakeholders and their concerns, selects viewpoints that frame those
//! concerns, and holds views, each governed by one viewpoint. Frameworks
//! (NAF, TOGAF, C4, TARS) are sets of perspectives, aspects, viewpoints and
//! model kinds; languages (ArchiMate, SysML v2, C4, BPMN) provide model kinds.
//!
//! Stakeholders and concerns are the core's own `core:Stakeholder` and
//! `core:Concern`, so nothing is held twice.
//!
//! Sources, and how far each is checked:
//! - Terms follow the 2022 edition (entity of interest, architecture
//!   description framework, view component, correspondence method). Only
//!   its public preview (terms and clauses 1 to 5.2) has been read, so the
//!   framework, model kind and correspondence rules are **unverified**
//!   against the full text. See [`VERIFICATION`].
//! - The conformance rules in [`check`] come from the 2007 edition
//!   (ISO/IEC 42010:2007, IEEE 1471-2000), clause 5, paraphrased.

use indexmap::IndexMap;
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, RelationRule, RelationshipTable,
    TypeRef, ValueType,
};
use std::sync::Arc;

mod check;
pub mod naf;
pub use check::{check, Finding, Severity};

pub const PREFIX: &str = "ad";
pub const VERSION: &str = "0.1";

/// How far this layer has been checked against the standard.
pub const VERIFICATION: &str = "Terms: ISO/IEC/IEEE 42010:2022 public preview (clauses 1 to 5.2). \
Conformance rules: ISO/IEC 42010:2007 clause 5. Framework, model kind and correspondence rules: \
unverified against the full 2022 text.";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

#[cfg(test)]
fn core(name: &str) -> TypeRef {
    motif_core::t(name)
}

/// (type, meaning, string properties)
pub const ELEMENTS: &[(&str, &str, &[&str])] = &[
    (
        "ArchitectureDescription",
        "An expression of an architecture: the description as a whole",
        &["status", "issued", "issuer", "scope", "context"],
    ),
    (
        "EntityOfInterest",
        "What the description is about: an enterprise, system, capability or service",
        &[],
    ),
    (
        "StakeholderPerspective",
        "A way of thinking about an entity from a group of stakeholders' point of view",
        &[],
    ),
    (
        "Aspect",
        "A characteristic of the entity looked at as a whole, such as its structure or behaviour",
        &[],
    ),
    (
        "Viewpoint",
        "The conventions for building and using views that frame given concerns",
        &["code", "source", "rationale"],
    ),
    (
        "ModelKind",
        "The conventions for one kind of model: which concepts, relations and level",
        &["language", "concepts", "relations", "level"],
    ),
    (
        "View",
        "Part of a description that addresses concerns, following one viewpoint",
        &[],
    ),
    (
        "ViewComponent",
        "A separable part of a view: a diagram, table or section",
        &["diagram"],
    ),
    (
        "Legend",
        "How to read a view component: its notation or image pack",
        &["notation"],
    ),
    (
        "Correspondence",
        "A relation between elements of a description, such as a translation step",
        &["kind"],
    ),
    (
        "CorrespondenceMethod",
        "A rule for how elements correspond, such as a language mapping table",
        &[],
    ),
    (
        "Framework",
        "An architecture description framework: conventions for a community, such as NAF",
        &["version", "verification"],
    ),
    (
        "Language",
        "An architecture description language, such as ArchiMate or BPMN",
        &["prefix"],
    ),
];

/// (relationship, source, target). Types without a prefix are this layer's.
pub const RULES: &[(&str, &str, &str)] = &[
    ("Describes", "ArchitectureDescription", "EntityOfInterest"),
    ("Identifies", "ArchitectureDescription", "core:Stakeholder"),
    ("Identifies", "ArchitectureDescription", "core:Concern"),
    ("HasConcern", "core:Stakeholder", "core:Concern"),
    ("Selects", "ArchitectureDescription", "Viewpoint"),
    ("Frames", "Viewpoint", "core:Concern"),
    ("Addresses", "Viewpoint", "core:Stakeholder"),
    ("FromPerspective", "Viewpoint", "StakeholderPerspective"),
    ("OnAspect", "Viewpoint", "Aspect"),
    ("UsesModelKind", "Viewpoint", "ModelKind"),
    ("Governs", "Viewpoint", "View"),
    ("Comprises", "ArchitectureDescription", "View"),
    ("Comprises", "View", "ViewComponent"),
    ("Comprises", "Framework", "Viewpoint"),
    ("Comprises", "Framework", "StakeholderPerspective"),
    ("Comprises", "Framework", "Aspect"),
    ("Comprises", "Framework", "ModelKind"),
    ("Comprises", "Framework", "CorrespondenceMethod"),
    ("Comprises", "Framework", "core:Stakeholder"),
    ("Comprises", "Framework", "core:Concern"),
    ("GovernedBy", "ViewComponent", "ModelKind"),
    ("DocumentedBy", "ViewComponent", "Legend"),
    ("Relates", "Correspondence", "ADElement"),
    ("Relates", "Correspondence", "core:Element"),
    ("FollowsMethod", "Correspondence", "CorrespondenceMethod"),
    ("ConformsTo", "ArchitectureDescription", "Framework"),
    ("Provides", "Language", "ModelKind"),
    ("Rationale", "ArchitectureDescription", "core:Decision"),
];

fn ty(name: &str) -> TypeRef {
    match name.split_once(':') {
        Some((p, n)) => TypeRef::new(p, n),
        None => t(name),
    }
}

/// The layer as a metamodel package. Register the core first: rules point
/// at `core:Stakeholder`, `core:Concern` and `core:Decision`.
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
    add("ADElement", Element, true, vec![], vec![]);
    for &(name, _, props) in ELEMENTS {
        let props = props
            .iter()
            .map(|p| PropertyDef {
                name: (*p).into(),
                value_type: ValueType::String,
                default: None,
            })
            .collect();
        add(name, Element, false, vec!["ADElement"], props);
    }
    add("ADRelationship", Relationship, true, vec![], vec![]);
    let mut seen = vec![];
    for &(r, ..) in RULES {
        if !seen.contains(&r) {
            seen.push(r);
            add(r, Relationship, false, vec!["ADRelationship"], vec![]);
        }
    }
    let mut rel = RelationshipTable::default();
    for &(r, s, tg) in RULES {
        rel.allow(
            ty(s),
            ty(tg),
            RelationRule {
                relation: t(r),
                derived: false,
            },
        );
    }
    Arc::new(MetamodelPackage {
        prefix: PREFIX.into(),
        name: "Architecture description (ISO/IEC/IEEE 42010)".into(),
        version: VERSION.into(),
        concepts,
        relationships: rel,
        viewpoints: vec![],
    })
}

/// A registry with the core and this layer, for convenience.
pub fn registry() -> motif_meta::Registry {
    let mut r = motif_meta::Registry::new();
    r.register(motif_core::package()).unwrap();
    r.register(package()).unwrap();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_reach_into_the_core() {
        let r = registry();
        assert!(r
            .check_relationship(&t("Frames"), &t("Viewpoint"), &core("Concern"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Frames"), &t("Viewpoint"), &core("Goal"))
            .is_err());
        assert!(r
            .check_relationship(&t("Relates"), &t("Correspondence"), &core("Process"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Governs"), &t("Viewpoint"), &t("View"))
            .is_ok());
    }
}
