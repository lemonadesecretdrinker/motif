//! UML 2.5 as a Motif language: the part architecture work draws —
//! component, deployment, use case, class and activity diagrams.
//!
//! Each type carries its UML keyword (`«component»`) and the shape UML draws
//! it with, so any view can be drawn in UML notation, whatever language
//! its model is in: elements get their UML type by translation through the
//! baseline core ([`mapping`]), as they do for C4 and SysML v2.

use indexmap::IndexMap;
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, RelationRule, RelationshipTable, TypeRef,
};
use std::sync::Arc;

mod mapping;
pub use mapping::mapping;

pub const PREFIX: &str = "uml";
pub const VERSION: &str = "2.5.1";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

/// How UML draws an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A rectangle with its keyword over its name.
    Box,
    /// A rectangle with the component icon at its top right.
    Component,
    /// A three-dimensional box.
    Node,
    /// A stick figure with the name under it.
    Stick,
    /// An ellipse with the name inside.
    Ellipse,
    /// A rounded rectangle: activities, actions and states.
    Rounded,
    /// A folder with a tab.
    Folder,
    /// A small filled circle.
    Start,
    /// A small circle with a ring.
    End,
    /// A small diamond.
    Diamond,
    /// A rectangle with a folded corner.
    Note,
}

/// (type, supertype, keyword shown in guillemets or "" for none, shape)
pub const ELEMENTS: &[(&str, &str, &str, Shape)] = &[
    ("Class", "Classifier", "", Shape::Box),
    ("Interface", "Classifier", "interface", Shape::Box),
    ("DataType", "Classifier", "dataType", Shape::Box),
    ("Enumeration", "Classifier", "enumeration", Shape::Box),
    ("Signal", "Classifier", "signal", Shape::Box),
    ("Component", "Classifier", "component", Shape::Component),
    ("Collaboration", "Classifier", "", Shape::Ellipse),
    ("Actor", "Classifier", "", Shape::Stick),
    ("UseCase", "Classifier", "", Shape::Ellipse),
    ("Node", "DeploymentTarget", "node", Shape::Node),
    ("Device", "DeploymentTarget", "device", Shape::Node),
    (
        "ExecutionEnvironment",
        "DeploymentTarget",
        "executionEnvironment",
        Shape::Node,
    ),
    ("Artifact", "Classifier", "artifact", Shape::Box),
    ("Activity", "Behavior", "", Shape::Rounded),
    ("Action", "ActivityNode", "", Shape::Rounded),
    ("AcceptEventAction", "ActivityNode", "", Shape::Rounded),
    ("InitialNode", "ActivityNode", "", Shape::Start),
    ("ActivityFinalNode", "ActivityNode", "", Shape::End),
    ("DecisionNode", "ActivityNode", "", Shape::Diamond),
    ("ForkNode", "ActivityNode", "", Shape::Diamond),
    ("State", "Behavior", "", Shape::Rounded),
    ("Package", "Element", "", Shape::Folder),
    ("Constraint", "Element", "constraint", Shape::Note),
    ("Comment", "Element", "", Shape::Note),
];

/// (relationship, keyword on the line or "")
pub const RELATIONSHIPS: &[(&str, &str)] = &[
    ("Association", ""),
    ("Composition", ""),
    ("Aggregation", ""),
    ("Generalization", ""),
    ("Realization", ""),
    ("Dependency", ""),
    ("Usage", "use"),
    ("Deployment", "deploy"),
    ("Manifestation", "manifest"),
    ("Include", "include"),
    ("Extend", "extend"),
    ("ControlFlow", ""),
    ("ObjectFlow", ""),
    ("Transition", ""),
];

const RULES: &[(&str, &str, &str)] = &[
    ("Association", "Element", "Element"),
    ("Composition", "Element", "Element"),
    ("Aggregation", "Element", "Element"),
    ("Generalization", "Classifier", "Classifier"),
    ("Generalization", "ActivityNode", "ActivityNode"),
    ("Generalization", "Behavior", "Behavior"),
    ("Realization", "Element", "Element"),
    ("Dependency", "Element", "Element"),
    ("Usage", "Element", "Element"),
    ("Deployment", "Element", "DeploymentTarget"),
    ("Manifestation", "Artifact", "Element"),
    ("Include", "UseCase", "UseCase"),
    ("Extend", "UseCase", "UseCase"),
    ("ControlFlow", "ActivityNode", "ActivityNode"),
    ("ControlFlow", "Behavior", "Behavior"),
    ("ControlFlow", "ActivityNode", "Behavior"),
    ("ControlFlow", "Behavior", "ActivityNode"),
    ("ObjectFlow", "Element", "Element"),
    ("Transition", "Behavior", "Behavior"),
];

/// An element type's keyword (`component`) and shape.
pub fn notation(ty: &TypeRef) -> Option<(&'static str, Shape)> {
    if ty.package() != PREFIX {
        return None;
    }
    ELEMENTS
        .iter()
        .find(|e| e.0 == ty.local_name())
        .map(|e| (e.2, e.3))
}

/// A relationship type's keyword on the line (`use`), if any.
pub fn line_keyword(ty: &TypeRef) -> Option<&'static str> {
    if ty.package() != PREFIX {
        return None;
    }
    RELATIONSHIPS
        .iter()
        .find(|r| r.0 == ty.local_name())
        .map(|r| r.1)
        .filter(|k| !k.is_empty())
}

pub fn package() -> Arc<MetamodelPackage> {
    let mut concepts = IndexMap::new();
    let mut add = |name: &str, kind, abs, sup: Vec<&str>| {
        concepts.insert(
            t(name),
            ConceptType {
                id: t(name),
                name: name.into(),
                kind,
                is_abstract: abs,
                supertypes: sup.into_iter().map(t).collect(),
                properties: vec![],
            },
        );
    };
    use ConceptKind::*;
    add("Element", Element, true, vec![]);
    add("Classifier", Element, true, vec!["Element"]);
    add("DeploymentTarget", Element, true, vec!["Classifier"]);
    add("Behavior", Element, true, vec!["Classifier"]);
    add("ActivityNode", Element, true, vec!["Element"]);
    for &(name, sup, _, _) in ELEMENTS {
        add(name, Element, false, vec![sup]);
    }
    add("Relationship", Relationship, true, vec![]);
    for &(r, _) in RELATIONSHIPS {
        add(r, Relationship, false, vec!["Relationship"]);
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
        name: "UML 2.5 (Motif subset)".into(),
        version: VERSION.into(),
        concepts,
        relationships: rel,
        viewpoints: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::Registry;

    #[test]
    fn deployment_goes_to_deployment_targets_only() {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        assert!(r
            .check_relationship(&t("Deployment"), &t("Artifact"), &t("Device"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Deployment"), &t("Artifact"), &t("Class"))
            .is_err());
        assert_eq!(
            notation(&t("Component")),
            Some(("component", Shape::Component))
        );
        assert_eq!(line_keyword(&t("Usage")), Some("use"));
    }
}
