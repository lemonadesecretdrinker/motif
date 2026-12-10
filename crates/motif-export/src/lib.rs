//! Write a model in other tools' formats.
//!
//! Each format holds a different part of what a Motif model says. Every
//! export comes with a [`Report`]: what went across exactly, what went
//! across in a nearer-but-not-equal form, and what the format cannot hold.
//! Nothing is dropped without saying so.

mod csv;
mod exchange;
mod structurizr;
mod sysml;
mod turtle;

use motif_meta::{ConceptKind, Value};
use motif_model::security::Actor;
use motif_model::{Concept, Model};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Archi's own `.archimate` file.
    Archi,
    /// The Open Group ArchiMate Model Exchange File Format.
    Exchange,
    /// Archi's CSV: elements, relations and properties files.
    Csv,
    /// OWL classes and RDF individuals, in Turtle.
    Turtle,
    /// SysML v2 textual notation.
    SysML,
    /// Structurizr DSL, for C4 diagrams.
    Structurizr,
    /// OmniGraffle, one canvas per view, every shape and line typed.
    OmniGraffle,
}

impl Format {
    pub const ALL: [Format; 7] = [
        Format::Archi,
        Format::Exchange,
        Format::Csv,
        Format::Turtle,
        Format::SysML,
        Format::Structurizr,
        Format::OmniGraffle,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Format::Archi => "Archi file",
            Format::Exchange => "Open Group Exchange Format",
            Format::Csv => "CSV (Archi)",
            Format::Turtle => "OWL / RDF (Turtle)",
            Format::SysML => "SysML v2 text",
            Format::Structurizr => "Structurizr DSL (C4)",
            Format::OmniGraffle => "OmniGraffle",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::Archi => "archimate",
            Format::Exchange => "xml",
            Format::Csv => "csv",
            Format::Turtle => "ttl",
            Format::SysML => "sysml",
            Format::Structurizr => "dsl",
            Format::OmniGraffle => "graffle",
        }
    }

    /// Whether the export is several files, written into one folder.
    pub fn is_folder(self) -> bool {
        self == Format::Csv
    }
}

/// One file of an export: its name (inside the chosen folder, or the file
/// name itself) and its bytes.
#[derive(Clone, Debug)]
pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// What went across, and what did not.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Elements and relationships written with the same meaning.
    pub exact: usize,
    /// Written, but as the nearest thing the format has: reason → names.
    pub approximate: BTreeMap<String, Vec<String>>,
    /// Not written: reason → names.
    pub lost: BTreeMap<String, Vec<String>>,
}

impl Report {
    fn exact(&mut self) {
        self.exact += 1;
    }

    fn near(&mut self, why: impl Into<String>, what: impl Into<String>) {
        self.approximate
            .entry(why.into())
            .or_default()
            .push(what.into());
    }

    fn lose(&mut self, why: impl Into<String>, what: impl Into<String>) {
        self.lost.entry(why.into()).or_default().push(what.into());
    }

    pub fn is_exact(&self) -> bool {
        self.approximate.is_empty() && self.lost.is_empty()
    }

    /// The report in plain sentences, one per reason.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!(
            "{} elements and relationships kept exactly.",
            self.exact
        )];
        let list = |names: &[String]| {
            let shown: Vec<&str> = names.iter().take(4).map(String::as_str).collect();
            let more = names.len().saturating_sub(shown.len());
            if more > 0 {
                format!("{}, and {more} more", shown.join(", "))
            } else {
                shown.join(", ")
            }
        };
        for (why, names) in &self.approximate {
            out.push(format!(
                "Changed ({}): {why}. {}.",
                names.len(),
                list(names)
            ));
        }
        for (why, names) in &self.lost {
            out.push(format!(
                "Left out ({}): {why}. {}.",
                names.len(),
                list(names)
            ));
        }
        out
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error(transparent)]
    Archi(#[from] motif_archi::ArchiError),
}

/// Write the model in a format.
pub fn export(
    model: &Model,
    actor: &Actor,
    format: Format,
) -> Result<(Vec<File>, Report), ExportError> {
    let name = |ext: &str| format!("{}.{ext}", file_stem(&model.meta().name));
    Ok(match format {
        Format::Archi => {
            let bytes = motif_archi::export(model, actor)?;
            let r = Report {
                exact: elements(model, actor).count() + relationships(model, actor).count(),
                ..Report::default()
            };
            (
                vec![File {
                    name: name("archimate"),
                    bytes,
                }],
                r,
            )
        }
        Format::Exchange => {
            let (text, r) = exchange::write(model, actor);
            (
                vec![File {
                    name: name("xml"),
                    bytes: text.into_bytes(),
                }],
                r,
            )
        }
        Format::Csv => csv::write(model, actor),
        Format::Turtle => {
            let (text, r) = turtle::write(model, actor);
            (
                vec![File {
                    name: name("ttl"),
                    bytes: text.into_bytes(),
                }],
                r,
            )
        }
        Format::SysML => {
            let (text, r) = sysml::write(model, actor);
            (
                vec![File {
                    name: name("sysml"),
                    bytes: text.into_bytes(),
                }],
                r,
            )
        }
        Format::OmniGraffle => {
            let (bytes, g) = motif_graffle::export(model, actor, &Default::default());
            let r = Report {
                exact: g.exact,
                approximate: g.approximate,
                lost: g.lost,
            };
            (
                vec![File {
                    name: name("graffle"),
                    bytes,
                }],
                r,
            )
        }
        Format::Structurizr => {
            let (text, r) = structurizr::write(model, actor);
            (
                vec![File {
                    name: name("dsl"),
                    bytes: text.into_bytes(),
                }],
                r,
            )
        }
    })
}

/// A name that is safe as a file name.
pub fn file_stem(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    if s.trim().is_empty() {
        "Model".into()
    } else {
        s.trim().to_string()
    }
}

// ---------------------------------------------------------------------------
// Shared helpers

fn kind(model: &Model, c: &Concept) -> Option<ConceptKind> {
    model.registry().concept(&c.ty).ok().map(|t| t.kind)
}

/// The model's elements the actor may read, in order.
fn elements<'a>(model: &'a Model, actor: &'a Actor) -> impl Iterator<Item = &'a Concept> + 'a {
    model
        .visible(actor)
        .filter(move |c| c.endpoints.is_none() && kind(model, c) == Some(ConceptKind::Element))
}

/// The model's relationships the actor may read, in order.
fn relationships<'a>(model: &'a Model, actor: &'a Actor) -> impl Iterator<Item = &'a Concept> + 'a {
    model.visible(actor).filter(|c| c.endpoints.is_some())
}

/// An ArchiMate relationship's short name: `Serving` for `ServingRelationship`.
fn short(local: &str) -> &str {
    local.strip_suffix("Relationship").unwrap_or(local)
}

/// A readable label for an element or relationship.
fn label(model: &Model, actor: &Actor, c: &Concept) -> String {
    match &c.endpoints {
        None if c.name.is_empty() => c.ty.local_name().to_string(),
        None => c.name.clone(),
        Some(e) => {
            let n = |id| {
                model
                    .get(actor, id)
                    .map(|x| x.name.clone())
                    .unwrap_or_default()
            };
            format!(
                "{} {} {}",
                n(&e.source),
                short(c.ty.local_name()),
                n(&e.target)
            )
        }
    }
}

fn attr_str<'a>(c: &'a Concept, key: &str) -> Option<&'a str> {
    match c.attributes.get(key) {
        Some(Value::String(s)) => Some(s),
        _ => None,
    }
}

fn attr_bool(c: &Concept, key: &str) -> bool {
    matches!(c.attributes.get(key), Some(Value::Boolean(true)))
}

/// Things every element and relationship can carry that only Motif keeps.
fn motif_only(r: &mut Report, model: &Model, actor: &Actor, c: &Concept) {
    if c.label.is_some() {
        r.lose(
            "security labels have no place in this format",
            label(model, actor, c),
        );
    }
}

/// Whether a relationship says more than its type: an access other than
/// write, an influence strength, or a direction.
fn has_detail(c: &Concept) -> bool {
    attr_str(c, "accessType").is_some_and(|a| a != "write")
        || attr_str(c, "strength").is_some_and(|s| !s.is_empty())
        || attr_bool(c, "directed")
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\n' | '\r' | '\t') => {}
            c => out.push(c),
        }
    }
    out
}
