//! What can be created: every concrete element type of a notation, grouped
//! as ArchiMate groups them, so the app's palette and the drafting agent
//! offer exactly the metamodel's types and nothing else.

use motif_meta::{ConceptKind, Registry, TypeRef};

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// "Business", "Application", ...
    pub name: &'static str,
    pub types: Vec<TypeRef>,
}

const LAYERS: [(&str, &[&str]); 6] = [
    ("Strategy", &["StrategyElement"]),
    ("Business", &["BusinessElement"]),
    ("Application", &["ApplicationElement"]),
    ("Technology", &["TechnologyElement", "PhysicalElement"]),
    ("Motivation", &["MotivationElement"]),
    ("Implementation", &["ImplementationMigrationElement"]),
];

/// The ArchiMate layer a type belongs to ("Other" for Location, Grouping
/// and Junction).
pub fn layer_of(registry: &Registry, ty: &TypeRef) -> &'static str {
    for (name, roots) in LAYERS {
        if roots
            .iter()
            .any(|r| registry.is_a(ty, &motif_archimate::t(r)))
        {
            return name;
        }
    }
    "Other"
}

/// Every element type that can be created in ArchiMate, by layer, in the
/// metamodel's own order.
pub fn element_types(registry: &Registry) -> Vec<Group> {
    let mut groups: Vec<Group> = LAYERS
        .iter()
        .map(|(n, _)| *n)
        .chain(std::iter::once("Other"))
        .map(|name| Group {
            name,
            types: vec![],
        })
        .collect();
    let Some(pkg) = registry.package("archimate") else {
        return vec![];
    };
    for c in pkg.concepts.values() {
        if c.is_abstract || c.kind != ConceptKind::Element {
            continue;
        }
        let layer = layer_of(registry, &c.id);
        if let Some(g) = groups.iter_mut().find(|g| g.name == layer) {
            g.types.push(c.id.clone());
        }
    }
    groups.retain(|g| !g.types.is_empty());
    groups
}

/// Every relationship type that can be created in ArchiMate.
pub fn relationship_types(registry: &Registry) -> Vec<TypeRef> {
    registry
        .package("archimate")
        .map(|pkg| {
            pkg.concepts
                .values()
                .filter(|c| !c.is_abstract && c.kind == ConceptKind::Relationship)
                .map(|c| c.id.clone())
                .collect()
        })
        .unwrap_or_default()
}
