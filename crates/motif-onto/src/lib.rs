//! Taxonomies, ontologies and dictionaries, built from the typed model.
//!
//! None of these is a second store. A taxonomy is the model's own
//! specialisation (kind of) and composition or aggregation (part of)
//! relationships, read as a tree. An ontology is the model's classes, their
//! kinds, parts, links and attributes, written as OWL 2 with every class
//! placed under its baseline core concept, and its terms written as SKOS.
//! A dictionary is every element with its definition, other names, kind
//! and where it is used. So each stays in step with the model, and every
//! term in each is typed against the language and the core.
//!
//! - [`taxonomy`]: trees of kinds and parts, with checks.
//! - [`owl`]: OWL and SKOS out, and in again as typed elements.
//! - [`dictionary`]: the checked dictionary (NAF A1, the old AV-2).

pub mod dictionary;
pub mod owl;
pub mod taxonomy;

use motif_framework::Framework;
use motif_meta::mapping::{Level, MappingTable};
use motif_meta::TypeRef;
use motif_model::{Concept, Model};

/// Free property on an element that names one of its attributes, for an
/// ontology: `attr:callsign = string`. The value is an XSD datatype name.
pub const ATTR_PREFIX: &str = "attr:";
/// Free property holding other names for an element, comma separated.
pub const ALIAS_KEY: &str = "alias";

/// The relation families a taxonomy or ontology reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    /// A is a kind of B.
    KindOf,
    /// A is made of B (composition): B has one whole.
    Composition,
    /// A groups B (aggregation): B may be in several.
    Aggregation,
    Association,
    Realisation,
    Other,
}

impl Family {
    /// The family of a relationship type, in any language, by its name.
    pub fn of(ty: &TypeRef) -> Family {
        let n = ty.local_name().to_ascii_lowercase();
        if n.starts_with("speciali") || n == "generalization" || n == "subclassification" {
            Family::KindOf
        } else if n.starts_with("composition") || n == "contains" {
            Family::Composition
        } else if n.starts_with("aggregation") {
            Family::Aggregation
        } else if n.starts_with("association") {
            Family::Association
        } else if n.starts_with("reali") {
            Family::Realisation
        } else {
            Family::Other
        }
    }

    pub fn is_part(self) -> bool {
        matches!(self, Family::Composition | Family::Aggregation)
    }

    pub fn label(self) -> &'static str {
        match self {
            Family::KindOf => "kind of",
            Family::Composition => "part of",
            Family::Aggregation => "in group",
            Family::Association => "related to",
            Family::Realisation => "realises",
            Family::Other => "other",
        }
    }
}

/// Where an element sits: its core concept, level, and framework concept.
#[derive(Clone, Debug, PartialEq)]
pub struct Placing {
    pub core: Option<TypeRef>,
    pub level: Option<Level>,
    /// The framework concept's display name (`Information Element`).
    pub framework: Option<String>,
}

/// Reads elements' core meaning through the language mappings and the
/// framework packs.
pub struct Lexicon {
    tables: Vec<MappingTable>,
    frameworks: Vec<Framework>,
}

impl Default for Lexicon {
    fn default() -> Self {
        Lexicon {
            tables: vec![motif_archimate::mapping()],
            frameworks: motif_framework::builtin(),
        }
    }
}

impl Lexicon {
    pub fn new(tables: Vec<MappingTable>, frameworks: Vec<Framework>) -> Self {
        Lexicon { tables, frameworks }
    }

    pub fn frameworks(&self) -> &[Framework] {
        &self.frameworks
    }

    pub fn tables(&self) -> &[MappingTable] {
        &self.tables
    }

    /// The core concept, level and framework concept of an element. A
    /// saved `motif:core` wins, then the framework concept, then the
    /// language's own mapping.
    pub fn place(&self, model: &Model, c: &Concept) -> Placing {
        let prop = |k: &str| {
            c.properties
                .iter()
                .find(|p| p.key == k)
                .map(|p| p.value.clone())
        };
        let mut out = Placing {
            core: None,
            level: prop(motif_core::LEVEL_KEY).and_then(|l| Level::parse(&l)),
            framework: None,
        };
        if c.ty.package() == motif_core::PREFIX {
            out.core = Some(c.ty.clone());
            return out;
        }
        if let Some(fc) = self
            .frameworks
            .iter()
            .find_map(|f| f.concept_of(model.meta(), c))
        {
            out.core = Some(TypeRef::new("core", &fc.core));
            out.level = out.level.or(fc.level);
            out.framework = Some(fc.name().to_string());
        }
        if let Some(core) = prop(motif_core::CORE_KEY).and_then(|s| TypeRef::parse(&s).ok()) {
            out.core = Some(core);
        }
        if out.core.is_none() {
            if let Some(m) = self
                .tables
                .iter()
                .filter(|t| t.language == c.ty.package())
                .flat_map(|t| t.outbound(&c.ty))
                .next()
            {
                out.core = Some(m.core.clone());
                out.level = out.level.or(m.level);
            }
        }
        out
    }

    /// Whether an element means a core term.
    pub fn is_term(&self, model: &Model, c: &Concept) -> bool {
        self.place(model, c).core.as_ref().map(|t| t.local_name()) == Some("Term")
    }
}

/// A short readable label for an element's kind: its framework concept,
/// else its type (`Information Element`, `Business Object`).
pub fn kind_label(placing: &Placing, c: &Concept) -> String {
    placing
        .framework
        .clone()
        .unwrap_or_else(|| split_camel(c.ty.local_name()))
}

/// `BusinessObject` → `Business Object`.
pub fn split_camel(s: &str) -> String {
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

/// Normalise a name for comparison: lower case, single spaces, no
/// punctuation, plural `s` dropped.
pub fn normal(name: &str) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let w = w.to_lowercase();
            if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
                w[..w.len() - 1].to_string()
            } else {
                w
            }
        })
        .collect();
    words.join(" ")
}

/// An element's other names.
pub fn aliases(c: &Concept) -> Vec<String> {
    c.properties
        .iter()
        .filter(|p| p.key == ALIAS_KEY)
        .flat_map(|p| p.value.split(','))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// An element's attributes: (name, datatype).
pub fn attributes(c: &Concept) -> Vec<(String, String)> {
    c.properties
        .iter()
        .filter_map(|p| {
            p.key
                .strip_prefix(ATTR_PREFIX)
                .map(|n| (n.to_string(), p.value.clone()))
        })
        .collect()
}

/// How sure a finding is that something is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "note",
        }
    }
}

/// Something a check found, with the elements it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub severity: Severity,
    pub message: String,
    pub elements: Vec<motif_model::ObjectId>,
}

#[cfg(test)]
pub(crate) mod test_model;
