//! The C4 model as a Motif language package: people, software systems,
//! containers and components, the deployment nodes they run on, and the
//! relationships between them.
//!
//! C4 is deliberately small. It has one relationship, "uses", which runs
//! from consumer to provider, the opposite way to the core's serving.
//! Nesting (a container inside a software system) is held as a `Contains`
//! relationship, and deployment as `Deploys`. [`to_dsl`] prints a model as
//! Structurizr DSL.

use indexmap::IndexMap;
use motif_meta::{
    ConceptKind, ConceptType, MetamodelPackage, PropertyDef, RelationRule, RelationshipTable,
    TypeRef, ValueType,
};
use std::sync::Arc;

mod dsl;
mod mapping;
pub use dsl::to_dsl;
pub use mapping::mapping;

pub const PREFIX: &str = "c4";
pub const VERSION: &str = "1.0";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

/// (type, keyword in Structurizr DSL, has a technology)
pub const ELEMENTS: &[(&str, &str, bool)] = &[
    ("Person", "person", false),
    ("SoftwareSystem", "softwareSystem", false),
    ("Container", "container", true),
    ("Component", "component", true),
    ("DeploymentNode", "deploymentNode", true),
    ("InfrastructureNode", "infrastructureNode", true),
];

pub const RELATIONSHIPS: &[&str] = &["Uses", "Contains", "Deploys"];

const RULES: &[(&str, &str, &str)] = &[
    ("Uses", "Element", "Element"),
    ("Contains", "SoftwareSystem", "Container"),
    ("Contains", "Container", "Component"),
    ("Contains", "DeploymentNode", "DeploymentNode"),
    ("Contains", "DeploymentNode", "InfrastructureNode"),
    ("Deploys", "DeploymentNode", "Container"),
    ("Deploys", "DeploymentNode", "SoftwareSystem"),
];

fn string(name: &str) -> PropertyDef {
    PropertyDef {
        name: name.into(),
        value_type: ValueType::String,
        default: None,
    }
}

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
    for &(name, _, tech) in ELEMENTS {
        let mut props = vec![];
        if tech {
            props.push(string("technology"));
        }
        if matches!(name, "Person" | "SoftwareSystem") {
            props.push(PropertyDef {
                name: "external".into(),
                value_type: ValueType::Boolean,
                default: None,
            });
        }
        add(name, Element, false, vec!["Element"], props);
    }
    add("Relationship", Relationship, true, vec![], vec![]);
    for r in RELATIONSHIPS {
        let props = if *r == "Uses" {
            vec![string("technology")]
        } else {
            vec![]
        };
        add(r, Relationship, false, vec!["Relationship"], props);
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
        name: "C4 model".into(),
        version: VERSION.into(),
        concepts,
        relationships: rel,
        viewpoints: vec![],
    })
}

/// The Structurizr DSL keyword for an element type.
pub fn keyword(ty: &TypeRef) -> Option<&'static str> {
    ELEMENTS
        .iter()
        .find(|(n, ..)| ty.package() == PREFIX && ty.local_name() == *n)
        .map(|(_, k, _)| *k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::Registry;

    #[test]
    fn nesting_follows_the_c4_hierarchy() {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        assert!(r
            .check_relationship(&t("Contains"), &t("SoftwareSystem"), &t("Container"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Contains"), &t("SoftwareSystem"), &t("Component"))
            .is_err());
        assert!(r
            .check_relationship(&t("Uses"), &t("Person"), &t("SoftwareSystem"))
            .is_ok());
    }
}
