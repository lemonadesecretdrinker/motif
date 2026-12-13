//! The meta-metamodel: the small, fixed vocabulary every modelling language is
//! expressed in. Languages (ArchiMate, later C4, SysML v2, NAF...) are
//! [`MetamodelPackage`]s loaded into a [`Registry`] at run time. Nothing in the
//! model core knows about any particular language.

pub mod mapping;
pub mod quantity;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

/// A package-qualified type name, such as `archimate:BusinessActor`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TypeRef(String);

impl TypeRef {
    pub fn new(package: &str, name: &str) -> Self {
        TypeRef(format!("{package}:{name}"))
    }

    pub fn parse(s: &str) -> Result<Self, MetaError> {
        match s.split_once(':') {
            Some((p, n)) if !p.is_empty() && !n.is_empty() => Ok(TypeRef(s.to_string())),
            _ => Err(MetaError::BadTypeRef(s.to_string())),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn package(&self) -> &str {
        self.0.split_once(':').map(|(p, _)| p).unwrap_or("")
    }

    pub fn local_name(&self) -> &str {
        self.0.split_once(':').map(|(_, n)| n).unwrap_or(&self.0)
    }
}

impl fmt::Display for TypeRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a concept type instantiates as in a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConceptKind {
    Element,
    Relationship,
    /// A view (diagram) type, such as an ArchiMate view or an Archi canvas.
    Diagram,
    /// Something placed on a view: a shape for an element, a group, a note...
    DiagramObject,
    /// A line on a view, usually showing a relationship.
    DiagramConnection,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "type")]
pub enum ValueType {
    String,
    Integer,
    Boolean,
    /// One of a fixed set of literals.
    Enum {
        literals: Vec<String>,
    },
    /// A number with a unit of the same dimension as `unit`, written as
    /// text (`512 GiB`); see [`quantity`].
    Quantity {
        unit: String,
    },
    /// The key of an entry in a named catalogue pack, such as a technology
    /// (`postgresql-16`). The catalogue checks that the key exists.
    Catalogue {
        catalogue: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Boolean(bool),
    Integer(i64),
    String(String),
}

impl Value {
    pub fn conforms_to(&self, ty: &ValueType) -> bool {
        match (self, ty) {
            (Value::String(_), ValueType::String) => true,
            (Value::Integer(_), ValueType::Integer) => true,
            (Value::Boolean(_), ValueType::Boolean) => true,
            (Value::String(s), ValueType::Enum { literals }) => literals.iter().any(|l| l == s),
            (Value::String(s), ValueType::Quantity { unit }) => quantity::conforms(s, unit),
            (Value::Integer(_), ValueType::Quantity { .. }) => true,
            (Value::String(s), ValueType::Catalogue { .. }) => !s.trim().is_empty(),
            _ => false,
        }
    }
}

/// A typed attribute that the metamodel defines for a concept type.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PropertyDef {
    pub name: String,
    pub value_type: ValueType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConceptType {
    pub id: TypeRef,
    pub name: String,
    pub kind: ConceptKind,
    #[serde(default)]
    pub is_abstract: bool,
    #[serde(default)]
    pub supertypes: Vec<TypeRef>,
    #[serde(default)]
    pub properties: Vec<PropertyDef>,
}

/// One allowed relationship type between a source and a target type.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationRule {
    pub relation: TypeRef,
    /// Allowed only as a derived relationship (lower-case letters in Archi's table).
    pub derived: bool,
}

/// Which relationship types may connect which source and target types.
/// Rules may be stated on abstract types; lookups walk supertypes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RelationshipTable {
    rules: IndexMap<TypeRef, IndexMap<TypeRef, Vec<RelationRule>>>,
}

impl RelationshipTable {
    pub fn allow(&mut self, source: TypeRef, target: TypeRef, rule: RelationRule) {
        let rules = self
            .rules
            .entry(source)
            .or_default()
            .entry(target)
            .or_default();
        if !rules.iter().any(|r| r.relation == rule.relation) {
            rules.push(rule);
        }
    }

    /// Add every rule of `other` (a language that builds on two others
    /// takes both their rules).
    pub fn merge(&mut self, other: &RelationshipTable) {
        for (s, targets) in &other.rules {
            for (t, rules) in targets {
                for r in rules {
                    self.allow(s.clone(), t.clone(), r.clone());
                }
            }
        }
    }

    pub fn rules(&self, source: &TypeRef, target: &TypeRef) -> &[RelationRule] {
        self.rules
            .get(source)
            .and_then(|t| t.get(target))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn len(&self) -> usize {
        self.rules.values().map(|t| t.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// A viewpoint restricts which concept types a view may contain, and says
/// who it is for and which concerns it answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewpoint {
    pub id: String,
    pub name: String,
    /// Allowed element types. Empty means every element type is allowed.
    pub elements: BTreeSet<TypeRef>,
    /// Allowed relationship types. Empty means every relationship type is allowed.
    pub relationships: BTreeSet<TypeRef>,
    /// Types allowed in every viewpoint of this package (e.g. Junction, Grouping).
    #[serde(default)]
    pub always: BTreeSet<TypeRef>,
    #[serde(default)]
    pub stakeholders: Vec<String>,
    #[serde(default)]
    pub concerns: Vec<String>,
    /// The element type a view of this viewpoint is about, such as the one
    /// software system a C4 container view shows. `None`: the view has no
    /// single subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<TypeRef>,
    /// How a view fills itself from the model, starting at its focus.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fill: Vec<FillRule>,
}

/// One step in filling a view from the model. Rules run in order; each
/// starts from everything the earlier rules brought in (or from the focus).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "rule")]
pub enum FillRule {
    /// Every element of these types in the model (a landscape).
    All { types: Vec<TypeRef> },
    /// What the starting elements contain through these relationship types,
    /// `depth` levels down.
    Children { relations: Vec<TypeRef>, depth: u8 },
    /// Elements joined to the starting ones by these relationship types, in
    /// either direction, that are of the allowed element types. They are
    /// shown outside the focus boundary.
    Neighbours { relations: Vec<TypeRef> },
    /// The container that holds the focus, drawn as its boundary.
    Parent { relations: Vec<TypeRef> },
}

/// A language: its concept types, relationship rules and viewpoints.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MetamodelPackage {
    /// The prefix used in [`TypeRef`]s, e.g. `archimate`.
    pub prefix: String,
    pub name: String,
    pub version: String,
    pub concepts: IndexMap<TypeRef, ConceptType>,
    pub relationships: RelationshipTable,
    pub viewpoints: Vec<Viewpoint>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum MetaError {
    #[error("`{0}` is not a qualified type name (expected package:Name)")]
    BadTypeRef(String),
    #[error("unknown type `{0}`")]
    UnknownType(TypeRef),
    #[error("`{0}` is abstract and cannot be instantiated")]
    AbstractType(TypeRef),
    #[error("`{ty}` is a {actual:?} type, expected {expected:?}")]
    WrongKind {
        ty: TypeRef,
        actual: ConceptKind,
        expected: ConceptKind,
    },
    #[error("`{relation}` is not allowed from `{source_type}` to `{target_type}`")]
    RelationshipNotAllowed {
        relation: TypeRef,
        source_type: TypeRef,
        target_type: TypeRef,
    },
    #[error("package `{0}` is already registered")]
    DuplicatePackage(String),
    #[error("`{ty}` has no property `{property}`")]
    UnknownProperty { ty: TypeRef, property: String },
    #[error("value for `{property}` on `{ty}` does not match its type")]
    BadValue { ty: TypeRef, property: String },
}

/// All loaded metamodel packages. Metamodels are plug-ins: anything that can
/// build a [`MetamodelPackage`] can register one.
#[derive(Clone, Debug, Default)]
pub struct Registry {
    packages: IndexMap<String, Arc<MetamodelPackage>>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, package: Arc<MetamodelPackage>) -> Result<(), MetaError> {
        if self.packages.contains_key(&package.prefix) {
            return Err(MetaError::DuplicatePackage(package.prefix.clone()));
        }
        self.packages.insert(package.prefix.clone(), package);
        Ok(())
    }

    pub fn packages(&self) -> impl Iterator<Item = &Arc<MetamodelPackage>> {
        self.packages.values()
    }

    pub fn package(&self, prefix: &str) -> Option<&Arc<MetamodelPackage>> {
        self.packages.get(prefix)
    }

    pub fn concept(&self, ty: &TypeRef) -> Result<&ConceptType, MetaError> {
        self.packages
            .get(ty.package())
            .and_then(|p| p.concepts.get(ty))
            .ok_or_else(|| MetaError::UnknownType(ty.clone()))
    }

    /// Resolve a type that a model object may be created with: it must exist,
    /// be concrete and be of the expected kind.
    pub fn instantiable(&self, ty: &TypeRef, kind: ConceptKind) -> Result<&ConceptType, MetaError> {
        let c = self.concept(ty)?;
        if c.kind != kind {
            return Err(MetaError::WrongKind {
                ty: ty.clone(),
                actual: c.kind,
                expected: kind,
            });
        }
        if c.is_abstract {
            return Err(MetaError::AbstractType(ty.clone()));
        }
        Ok(c)
    }

    /// The type itself followed by all its supertypes, nearest first.
    pub fn ancestry(&self, ty: &TypeRef) -> Vec<TypeRef> {
        let mut out = vec![ty.clone()];
        let mut i = 0;
        while i < out.len() {
            if let Ok(c) = self.concept(&out[i]) {
                for s in &c.supertypes {
                    if !out.contains(s) {
                        out.push(s.clone());
                    }
                }
            }
            i += 1;
        }
        out
    }

    pub fn is_a(&self, ty: &TypeRef, ancestor: &TypeRef) -> bool {
        self.ancestry(ty).contains(ancestor)
    }

    /// Every relationship rule that applies between two concept types,
    /// including rules stated on their supertypes. Only rules from the
    /// source type's package apply.
    pub fn rules_between(&self, source: &TypeRef, target: &TypeRef) -> Vec<RelationRule> {
        let Some(pkg) = self.packages.get(source.package()) else {
            return vec![];
        };
        let mut out: Vec<RelationRule> = Vec::new();
        let targets = self.ancestry(target);
        for s in self.ancestry(source) {
            for t in &targets {
                for r in pkg.relationships.rules(&s, t) {
                    if !out.iter().any(|o| o.relation == r.relation) {
                        out.push(r.clone());
                    }
                }
            }
        }
        out
    }

    /// The relationship types a connector may offer between two concept types.
    pub fn allowed_relations(&self, source: &TypeRef, target: &TypeRef) -> Vec<TypeRef> {
        self.rules_between(source, target)
            .into_iter()
            .map(|r| r.relation)
            .collect()
    }

    pub fn check_relationship(
        &self,
        relation: &TypeRef,
        source: &TypeRef,
        target: &TypeRef,
    ) -> Result<(), MetaError> {
        self.instantiable(relation, ConceptKind::Relationship)?;
        // A package may also state rules for its own relationship types
        // between other packages' concepts (the architecture description
        // layer relates core stakeholders to core concerns).
        let in_own_package = relation.package() != source.package()
            && self.packages.get(relation.package()).is_some_and(|pkg| {
                let targets = self.ancestry(target);
                self.ancestry(source).iter().any(|s| {
                    targets.iter().any(|t| {
                        pkg.relationships
                            .rules(s, t)
                            .iter()
                            .any(|r| &r.relation == relation)
                    })
                })
            });
        if in_own_package
            || self
                .rules_between(source, target)
                .iter()
                .any(|r| &r.relation == relation)
        {
            Ok(())
        } else {
            Err(MetaError::RelationshipNotAllowed {
                relation: relation.clone(),
                source_type: source.clone(),
                target_type: target.clone(),
            })
        }
    }

    /// All typed properties of a concept type, inherited ones included.
    pub fn properties(&self, ty: &TypeRef) -> Vec<&PropertyDef> {
        let mut out: Vec<&PropertyDef> = Vec::new();
        for t in self.ancestry(ty) {
            if let Ok(c) = self.concept(&t) {
                for p in &c.properties {
                    if !out.iter().any(|o| o.name == p.name) {
                        out.push(p);
                    }
                }
            }
        }
        out
    }

    pub fn check_value(
        &self,
        ty: &TypeRef,
        property: &str,
        value: &Value,
    ) -> Result<(), MetaError> {
        let def = self
            .properties(ty)
            .into_iter()
            .find(|p| p.name == property)
            .ok_or_else(|| MetaError::UnknownProperty {
                ty: ty.clone(),
                property: property.into(),
            })?;
        if value.conforms_to(&def.value_type) {
            Ok(())
        } else {
            Err(MetaError::BadValue {
                ty: ty.clone(),
                property: property.into(),
            })
        }
    }

    pub fn viewpoint(&self, prefix: &str, id: &str) -> Option<&Viewpoint> {
        self.packages
            .get(prefix)?
            .viewpoints
            .iter()
            .find(|v| v.id == id)
    }

    /// The viewpoint a view of a type in `view_package` names. A plain id
    /// (`layered`) is the view language's own; a qualified one (`naf:L2`)
    /// is a framework's, so an ArchiMate view can follow a NAF viewpoint.
    pub fn view_viewpoint(&self, view_package: &str, id: &str) -> Option<&Viewpoint> {
        match id.split_once(':') {
            Some((prefix, code)) => self.viewpoint(prefix, code),
            None => self.viewpoint(view_package, id),
        }
    }

    /// Whether a viewpoint allows a concept type to appear in a view.
    pub fn viewpoint_allows(&self, viewpoint: &Viewpoint, ty: &TypeRef) -> bool {
        if viewpoint.always.iter().any(|a| self.is_a(ty, a)) {
            return true;
        }
        match self.concept(ty).map(|c| c.kind) {
            // A subtype counts: a vendor's cluster is a cluster.
            Ok(ConceptKind::Element) => {
                viewpoint.elements.is_empty() || viewpoint.elements.iter().any(|e| self.is_a(ty, e))
            }
            Ok(ConceptKind::Relationship) => {
                viewpoint.relationships.is_empty()
                    || viewpoint.relationships.iter().any(|r| self.is_a(ty, r))
            }
            // Notation types (notes, groups, connections) are always allowed.
            Ok(_) => true,
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toy() -> Registry {
        let t = |n: &str| TypeRef::new("toy", n);
        let mut concepts = IndexMap::new();
        let mut add = |n: &str, kind, abs, sup: &[&str]| {
            concepts.insert(
                t(n),
                ConceptType {
                    id: t(n),
                    name: n.into(),
                    kind,
                    is_abstract: abs,
                    supertypes: sup.iter().map(|s| t(s)).collect(),
                    properties: vec![],
                },
            );
        };
        add("Thing", ConceptKind::Element, true, &[]);
        add("Box", ConceptKind::Element, false, &["Thing"]);
        add("Ball", ConceptKind::Element, false, &["Thing"]);
        add("Contains", ConceptKind::Relationship, false, &[]);
        let mut rel = RelationshipTable::default();
        rel.allow(
            t("Box"),
            t("Thing"),
            RelationRule {
                relation: t("Contains"),
                derived: false,
            },
        );
        let mut r = Registry::new();
        r.register(Arc::new(MetamodelPackage {
            prefix: "toy".into(),
            name: "Toy".into(),
            version: "1".into(),
            concepts,
            relationships: rel,
            viewpoints: vec![],
        }))
        .unwrap();
        r
    }

    #[test]
    fn rules_apply_through_supertypes() {
        let r = toy();
        let t = |n: &str| TypeRef::new("toy", n);
        assert!(r
            .check_relationship(&t("Contains"), &t("Box"), &t("Ball"))
            .is_ok());
        assert!(r
            .check_relationship(&t("Contains"), &t("Ball"), &t("Box"))
            .is_err());
    }

    #[test]
    fn abstract_and_unknown_types_cannot_be_instantiated() {
        let r = toy();
        let t = |n: &str| TypeRef::new("toy", n);
        assert_eq!(
            r.instantiable(&t("Thing"), ConceptKind::Element)
                .unwrap_err(),
            MetaError::AbstractType(t("Thing"))
        );
        assert!(r.instantiable(&t("Nope"), ConceptKind::Element).is_err());
        assert!(r
            .instantiable(&t("Contains"), ConceptKind::Element)
            .is_err());
    }
}
