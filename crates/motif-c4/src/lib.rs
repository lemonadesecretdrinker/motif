//! The C4 model as a Motif language package: people, software systems,
//! containers and components, the deployment nodes they run on, groups and
//! deployment environments, and the relationships between them.
//!
//! C4 is deliberately small. It has one relationship, "uses", which runs
//! from consumer to provider, the opposite way to the core's serving.
//! Nesting (a container inside a software system) is held as `Contains`,
//! membership of a group or environment as `Groups`, an instance's type as
//! `InstanceOf`, and deployment as `Deploys`.
//!
//! The six C4 diagrams are viewpoints with a focus and fill rules, so a view
//! fills itself from the model ([`motif_model::fill`]). [`to_dsl`] prints a
//! model as Structurizr DSL and [`from_dsl`] reads one back.

use indexmap::IndexMap;
use motif_meta::{
    ConceptKind, ConceptType, FillRule, MetamodelPackage, PropertyDef, RelationRule,
    RelationshipTable, TypeRef, ValueType, Viewpoint,
};
use std::collections::BTreeSet;
use std::sync::Arc;

mod dsl;
mod import;
mod mapping;
pub use dsl::{to_dsl, to_dsl_named};
pub use import::{from_dsl, DslError};
pub use mapping::mapping;

pub const PREFIX: &str = "c4";
pub const VERSION: &str = "1.1";
/// The catalogue that `technology` values are keys of.
pub const TECHNOLOGY: &str = "technology";

pub fn t(name: &str) -> TypeRef {
    TypeRef::new(PREFIX, name)
}

/// (type, supertype, Structurizr DSL keyword, Structurizr tag, has a technology)
pub const ELEMENTS: &[(&str, &str, &str, &str, bool)] = &[
    ("Person", "Element", "person", "", false),
    ("SoftwareSystem", "Element", "softwareSystem", "", false),
    ("Container", "Element", "container", "", true),
    ("DataStore", "Container", "container", "Database", true),
    ("MessageQueue", "Container", "container", "Queue", true),
    (
        "WebApplication",
        "Container",
        "container",
        "Web Browser",
        true,
    ),
    ("Component", "Element", "component", "", true),
    ("DeploymentNode", "Element", "deploymentNode", "", true),
    (
        "InfrastructureNode",
        "Element",
        "infrastructureNode",
        "",
        true,
    ),
    (
        "SoftwareSystemInstance",
        "Element",
        "softwareSystemInstance",
        "",
        false,
    ),
    (
        "ContainerInstance",
        "Element",
        "containerInstance",
        "",
        false,
    ),
    ("Group", "Element", "group", "", false),
    (
        "DeploymentEnvironment",
        "Element",
        "deploymentEnvironment",
        "",
        false,
    ),
];

pub const RELATIONSHIPS: &[&str] = &["Uses", "Contains", "Groups", "InstanceOf", "Deploys"];

const RULES: &[(&str, &str, &str)] = &[
    ("Uses", "Element", "Element"),
    ("Contains", "SoftwareSystem", "Container"),
    ("Contains", "Container", "Component"),
    ("Contains", "DeploymentNode", "DeploymentNode"),
    ("Contains", "DeploymentNode", "InfrastructureNode"),
    ("Groups", "Group", "Element"),
    ("Groups", "DeploymentEnvironment", "DeploymentNode"),
    ("Groups", "DeploymentEnvironment", "InfrastructureNode"),
    ("InstanceOf", "SoftwareSystemInstance", "SoftwareSystem"),
    ("InstanceOf", "ContainerInstance", "Container"),
    ("Deploys", "DeploymentNode", "SoftwareSystemInstance"),
    ("Deploys", "DeploymentNode", "ContainerInstance"),
    ("Deploys", "DeploymentNode", "Container"),
    ("Deploys", "DeploymentNode", "SoftwareSystem"),
];

fn prop(name: &str, value_type: ValueType) -> PropertyDef {
    PropertyDef {
        name: name.into(),
        value_type,
        default: None,
    }
}

pub fn package() -> Arc<MetamodelPackage> {
    let mut concepts = IndexMap::new();
    let mut add = |name: &str, kind, abs, sup: &str, props: Vec<PropertyDef>| {
        concepts.insert(
            t(name),
            ConceptType {
                id: t(name),
                name: name.into(),
                kind,
                is_abstract: abs,
                supertypes: if sup.is_empty() { vec![] } else { vec![t(sup)] },
                properties: props,
            },
        );
    };
    use ConceptKind::*;
    add("Element", Element, true, "", vec![]);
    for &(name, sup, _, _, tech) in ELEMENTS {
        let mut props = vec![];
        if tech && sup == "Element" {
            props.push(prop(
                "technology",
                ValueType::Catalogue {
                    catalogue: TECHNOLOGY.into(),
                },
            ));
        }
        if matches!(name, "Person" | "SoftwareSystem") {
            props.push(prop("external", ValueType::Boolean));
        }
        if name == "DeploymentNode" {
            props.push(prop("instances", ValueType::Integer));
        }
        add(name, Element, false, sup, props);
    }
    add("Relationship", Relationship, true, "", vec![]);
    for r in RELATIONSHIPS {
        let props = if *r == "Uses" {
            vec![
                prop(
                    "technology",
                    ValueType::Catalogue {
                        catalogue: TECHNOLOGY.into(),
                    },
                ),
                // Position in a dynamic view.
                prop("order", ValueType::Integer),
            ]
        } else {
            vec![]
        };
        add(r, Relationship, false, "Relationship", props);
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
        viewpoints: viewpoints(),
    })
}

fn set(names: &[&str]) -> BTreeSet<TypeRef> {
    names.iter().map(|n| t(n)).collect()
}

fn ts(names: &[&str]) -> Vec<TypeRef> {
    names.iter().map(|n| t(n)).collect()
}

/// The six C4 diagrams. Containers include their kinds (data store, queue,
/// web application) because those are Container subtypes.
pub fn viewpoints() -> Vec<Viewpoint> {
    let containers = ["Container", "DataStore", "MessageQueue", "WebApplication"];
    let vp = |id: &str,
              name: &str,
              elements: &[&str],
              rels: &[&str],
              focus: Option<&str>,
              fill: Vec<FillRule>,
              concern: &str| Viewpoint {
        id: id.into(),
        name: name.into(),
        elements: set(elements),
        relationships: set(rels),
        always: set(&["Group"]),
        stakeholders: vec!["Software architects".into(), "Developers".into()],
        concerns: vec![concern.into()],
        focus: focus.map(t),
        fill,
    };
    let mut container_view: Vec<&str> = vec!["Person", "SoftwareSystem"];
    container_view.extend(containers);
    let mut component_view = container_view.clone();
    component_view.push("Component");
    let mut dynamic = component_view.clone();
    dynamic.push("Group");
    vec![
        vp(
            "landscape",
            "System landscape",
            &["Person", "SoftwareSystem"],
            &["Uses"],
            None,
            vec![FillRule::All {
                types: ts(&["Person", "SoftwareSystem"]),
            }],
            "Which systems and people make up the enterprise, and how they connect",
        ),
        vp(
            "context",
            "System context",
            &["Person", "SoftwareSystem"],
            &["Uses"],
            Some("SoftwareSystem"),
            vec![FillRule::Neighbours {
                relations: ts(&["Uses"]),
            }],
            "Who uses the system, and which other systems it depends on",
        ),
        vp(
            "container",
            "Container",
            &container_view,
            &["Uses"],
            Some("SoftwareSystem"),
            vec![
                FillRule::Children {
                    relations: ts(&["Contains"]),
                    depth: 1,
                },
                FillRule::Neighbours {
                    relations: ts(&["Uses"]),
                },
            ],
            "What the system is built from, what each part does, and how they talk",
        ),
        vp(
            "component",
            "Component",
            &component_view,
            &["Uses"],
            Some("Container"),
            vec![
                FillRule::Parent {
                    relations: ts(&["Contains"]),
                },
                FillRule::Children {
                    relations: ts(&["Contains"]),
                    depth: 1,
                },
                FillRule::Neighbours {
                    relations: ts(&["Uses"]),
                },
            ],
            "What a container is built from and what each component is responsible for",
        ),
        vp(
            "dynamic",
            "Dynamic",
            &dynamic,
            &["Uses"],
            None,
            vec![],
            "How the parts work together, step by step, for one scenario",
        ),
        vp(
            "deployment",
            "Deployment",
            &[
                "DeploymentEnvironment",
                "DeploymentNode",
                "InfrastructureNode",
                "SoftwareSystemInstance",
                "ContainerInstance",
            ],
            &["Uses", "Deploys"],
            Some("DeploymentEnvironment"),
            vec![
                FillRule::Children {
                    relations: ts(&["Groups"]),
                    depth: 1,
                },
                FillRule::Children {
                    relations: ts(&["Contains", "Deploys"]),
                    depth: 6,
                },
            ],
            "Where each container runs in one environment, and on what",
        ),
    ]
}

/// The Structurizr DSL keyword for an element type.
pub fn keyword(ty: &TypeRef) -> Option<&'static str> {
    entry(ty).map(|(_, _, k, _, _)| *k)
}

/// The Structurizr tag that marks a container kind (`Database`).
pub fn tag(ty: &TypeRef) -> Option<&'static str> {
    entry(ty)
        .map(|(_, _, _, g, _)| *g)
        .filter(|g| !g.is_empty())
}

fn entry(
    ty: &TypeRef,
) -> Option<&'static (&'static str, &'static str, &'static str, &'static str, bool)> {
    ELEMENTS
        .iter()
        .find(|(n, ..)| ty.package() == PREFIX && ty.local_name() == *n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::Registry;
    use motif_model::{fill::fill, security::Actor, Command, Concept, Model};

    fn reg() -> Registry {
        let mut r = Registry::new();
        r.register(package()).unwrap();
        r
    }

    #[test]
    fn nesting_follows_the_c4_hierarchy() {
        let r = reg();
        assert!(r
            .check_relationship(&t("Contains"), &t("SoftwareSystem"), &t("Container"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Contains"), &t("SoftwareSystem"), &t("DataStore"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Contains"), &t("SoftwareSystem"), &t("Component"))
            .is_err());
        assert!(r
            .check_relationship(&t("Uses"), &t("Person"), &t("SoftwareSystem"))
            .is_ok());
        assert!(r
            .check_relationship(&t("InstanceOf"), &t("ContainerInstance"), &t("DataStore"))
            .is_ok());
    }

    #[test]
    fn views_fill_themselves() {
        let mut m = Model::new(Arc::new(reg()));
        let a = Actor::person("t");
        let items = vec![
            Concept::element(t("Person"), "Customer").with_id("customer"),
            Concept::element(t("SoftwareSystem"), "Claims").with_id("claims"),
            Concept::element(t("SoftwareSystem"), "Payments").with_id("pay"),
            Concept::element(t("Container"), "Web app").with_id("web"),
            Concept::element(t("DataStore"), "Claims DB").with_id("db"),
            Concept::element(t("Component"), "Claim form").with_id("form"),
            Concept::relationship(t("Contains"), "claims".into(), "web".into()).with_id("r1"),
            Concept::relationship(t("Contains"), "claims".into(), "db".into()).with_id("r2"),
            Concept::relationship(t("Contains"), "web".into(), "form".into()).with_id("r3"),
            Concept::relationship(t("Uses"), "customer".into(), "web".into()).with_id("u1"),
            Concept::relationship(t("Uses"), "web".into(), "db".into()).with_id("u2"),
            Concept::relationship(t("Uses"), "claims".into(), "pay".into()).with_id("u3"),
        ];
        m.apply(
            &a,
            items
                .into_iter()
                .map(|c| Command::Create(Box::new(c)))
                .collect(),
        )
        .unwrap();
        let r = m.registry();
        let ctx = fill(
            &m,
            &a,
            r.viewpoint(PREFIX, "context").unwrap(),
            Some(&"claims".into()),
        )
        .unwrap();
        assert_eq!(ctx.outside, vec!["pay".into()]);
        let cv = fill(
            &m,
            &a,
            r.viewpoint(PREFIX, "container").unwrap(),
            Some(&"claims".into()),
        )
        .unwrap();
        assert_eq!(cv.inside, vec!["web".into(), "db".into()]);
        assert!(cv.outside.contains(&"customer".into()));
        assert!(cv.outside.contains(&"pay".into()));
        assert!(cv.relationships.contains(&"u2".into()));
        assert!(
            !cv.relationships.contains(&"r1".into()),
            "nesting is shown by the boundary"
        );
        let comp = fill(
            &m,
            &a,
            r.viewpoint(PREFIX, "component").unwrap(),
            Some(&"web".into()),
        )
        .unwrap();
        assert_eq!(comp.parent, Some("claims".into()));
        assert_eq!(comp.inside, vec!["form".into()]);
        assert!(fill(
            &m,
            &a,
            r.viewpoint(PREFIX, "container").unwrap(),
            Some(&"web".into())
        )
        .is_err());
        let land = fill(&m, &a, r.viewpoint(PREFIX, "landscape").unwrap(), None).unwrap();
        assert_eq!(land.outside.len(), 3);
    }
}
