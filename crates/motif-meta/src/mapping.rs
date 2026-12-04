//! Mappings from a language's types onto the baseline core metamodel.
//!
//! Every language package can declare how its types land on the core: which
//! core concept, at which level of concreteness, in which mode (definition,
//! usage or individual), and how faithfully. Translation between any two
//! languages then goes through the core instead of through pairwise
//! converters. Mappings are plain data so they can ship in packs and be
//! reviewed like code.

use crate::TypeRef;
use serde::{Deserialize, Serialize};
use std::fmt;

/// How concrete an element is. These are the realisation ladder's bands:
/// conceptual (L0 to L1), logical (L2), physical (L3) and as built (L4 to L5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Conceptual,
    Logical,
    Physical,
    AsBuilt,
}

impl Level {
    pub const ALL: [Level; 4] = [
        Level::Conceptual,
        Level::Logical,
        Level::Physical,
        Level::AsBuilt,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Level::Conceptual => "conceptual",
            Level::Logical => "logical",
            Level::Physical => "physical",
            Level::AsBuilt => "as_built",
        }
    }

    pub fn parse(s: &str) -> Option<Level> {
        Level::ALL.into_iter().find(|l| l.as_str() == s)
    }

    /// How far apart two levels are, for picking the nearest available one.
    pub fn distance(self, other: Level) -> u8 {
        (self as i8 - other as i8).unsigned_abs()
    }
}

/// Whether an element is a type, a use of a type in context, or one real thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Definition,
    Usage,
    Individual,
}

impl Mode {
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Definition => "definition",
            Mode::Usage => "usage",
            Mode::Individual => "individual",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        [Mode::Definition, Mode::Usage, Mode::Individual]
            .into_iter()
            .find(|m| m.as_str() == s)
    }
}

/// How faithfully a language type carries a core concept, in SKOS terms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    /// Same meaning; round-trips.
    Exact,
    /// The language type covers part of the core concept.
    Narrower,
    /// The language type covers more than the concept; a hint says which.
    Broader,
    /// Similar meaning with some shift; a stand-in.
    Close,
}

impl fmt::Display for Grade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Grade::Exact => "exact",
            Grade::Narrower => "narrower",
            Grade::Broader => "broader",
            Grade::Close => "close",
        })
    }
}

/// A test on an element's free properties that picks one mapping among
/// several for the same language type, such as SysML's `layer = hardware`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Condition {
    pub key: String,
    pub value: String,
}

impl Condition {
    pub fn new(key: &str, value: &str) -> Self {
        Condition {
            key: key.into(),
            value: value.into(),
        }
    }
}

/// One element type's landing on the core.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TypeMapping {
    pub language_type: TypeRef,
    pub core: TypeRef,
    /// Fixed by the language type, or `None` when the element says (or must be asked).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<Mode>,
    pub grade: Grade,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Condition>,
    /// Only used when translating into this language, never out of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inbound_only: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// One relationship type's landing on a core relation family.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RelationMapping {
    pub language_type: TypeRef,
    pub core: TypeRef,
    pub grade: Grade,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Condition>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inbound_only: bool,
    /// The language draws it the other way round from the core: C4's
    /// "uses" runs from consumer to provider, the core's serving from
    /// provider to consumer. Translation swaps the ends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// One attribute value's meaning in the core: BPMN's `gatewayType =
/// parallel` is the core junction's `kind = and`. With an empty
/// `attribute`, the language type itself implies the core value (a SysML
/// fork node is an `and` junction).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ValueMapping {
    pub language_type: TypeRef,
    #[serde(default)]
    pub attribute: String,
    #[serde(default)]
    pub value: String,
    pub core_attribute: String,
    pub core_value: String,
    /// Used only when coming in from the core (several language values
    /// share one core value, or the reverse).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inbound_only: bool,
}

impl ValueMapping {
    pub fn new(
        ty: TypeRef,
        attribute: &str,
        value: &str,
        core_attribute: &str,
        core_value: &str,
    ) -> Self {
        ValueMapping {
            language_type: ty,
            attribute: attribute.into(),
            value: value.into(),
            core_attribute: core_attribute.into(),
            core_value: core_value.into(),
            inbound_only: false,
        }
    }

    pub fn inbound_only(mut self) -> Self {
        self.inbound_only = true;
        self
    }
}

/// Everything a language declares about how it maps to the core.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MappingTable {
    /// The language package prefix, such as `archimate`.
    pub language: String,
    pub elements: Vec<TypeMapping>,
    pub relations: Vec<RelationMapping>,
    /// Element types with deliberately no core counterpart, with the reason.
    #[serde(default)]
    pub unmapped: Vec<(TypeRef, String)>,
    /// How attribute values carry across.
    #[serde(default)]
    pub values: Vec<ValueMapping>,
}

impl MappingTable {
    pub fn new(language: &str) -> Self {
        MappingTable {
            language: language.into(),
            ..Default::default()
        }
    }

    /// Mappings out of a language type, best grade first. Conditional ones
    /// come before unconditional ones so a matching hint wins.
    pub fn outbound(&self, ty: &TypeRef) -> Vec<&TypeMapping> {
        let mut v: Vec<&TypeMapping> = self
            .elements
            .iter()
            .filter(|m| &m.language_type == ty && !m.inbound_only)
            .collect();
        v.sort_by_key(|m| (m.when.is_none(), m.grade));
        v
    }

    /// Mappings into this language for a core concept, best grade first.
    pub fn inbound(&self, core: &TypeRef) -> Vec<&TypeMapping> {
        let mut v: Vec<&TypeMapping> = self.elements.iter().filter(|m| &m.core == core).collect();
        v.sort_by_key(|m| m.grade);
        v
    }

    pub fn relation_outbound(&self, ty: &TypeRef) -> Vec<&RelationMapping> {
        let mut v: Vec<&RelationMapping> = self
            .relations
            .iter()
            .filter(|m| &m.language_type == ty && !m.inbound_only)
            .collect();
        v.sort_by_key(|m| (m.when.is_none(), m.grade));
        v
    }

    pub fn relation_inbound(&self, core: &TypeRef) -> Vec<&RelationMapping> {
        let mut v: Vec<&RelationMapping> =
            self.relations.iter().filter(|m| &m.core == core).collect();
        v.sort_by_key(|m| m.grade);
        v
    }

    /// The core value for a language attribute value, if declared.
    pub fn value_outbound(
        &self,
        ty: &TypeRef,
        attribute: &str,
        value: &str,
    ) -> Option<&ValueMapping> {
        self.values.iter().find(|v| {
            &v.language_type == ty
                && v.attribute == attribute
                && v.value == value
                && !v.inbound_only
        })
    }

    /// The language attribute value for a core value on a type, if declared.
    pub fn value_inbound(
        &self,
        ty: &TypeRef,
        core_attribute: &str,
        core_value: &str,
    ) -> Option<&ValueMapping> {
        self.values.iter().find(|v| {
            &v.language_type == ty
                && !v.attribute.is_empty()
                && v.core_attribute == core_attribute
                && v.core_value == core_value
        })
    }

    /// Core values a language type implies just by being that type.
    pub fn implied<'a>(&'a self, ty: &'a TypeRef) -> impl Iterator<Item = &'a ValueMapping> + 'a {
        self.values
            .iter()
            .filter(move |v| &v.language_type == ty && v.attribute.is_empty())
    }

    pub fn is_unmapped(&self, ty: &TypeRef) -> bool {
        self.unmapped.iter().any(|(t, _)| t == ty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hinted_mappings_come_first_then_by_grade() {
        let t = |n: &str| TypeRef::new("x", n);
        let c = |n: &str| TypeRef::new("core", n);
        let mut m = MappingTable::new("x");
        m.elements.push(TypeMapping {
            language_type: t("Part"),
            core: c("Component"),
            level: None,
            mode: None,
            grade: Grade::Broader,
            when: None,
            inbound_only: false,
            note: String::new(),
        });
        m.elements.push(TypeMapping {
            language_type: t("Part"),
            core: c("Equipment"),
            level: None,
            mode: None,
            grade: Grade::Exact,
            when: Some(Condition::new("layer", "hardware")),
            inbound_only: false,
            note: String::new(),
        });
        let out = m.outbound(&t("Part"));
        assert_eq!(out[0].core, c("Equipment"));
        assert_eq!(out[1].core, c("Component"));
    }

    #[test]
    fn levels_order_and_distance() {
        assert!(Level::Conceptual < Level::Physical);
        assert_eq!(Level::Logical.distance(Level::AsBuilt), 2);
        assert_eq!(Level::parse("physical"), Some(Level::Physical));
    }
}
