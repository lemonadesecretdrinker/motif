//! Turn a document into a typed model proposal.
//!
//! The pipeline has six steps, and only one needs a language model:
//!
//! 1. **Read** ([`source`]): Markdown, Word, PDF or text becomes headings,
//!    paragraphs, list items and tables, each with its place in the
//!    document. Protective markings are noticed.
//! 2. **Extract by rule** ([`rules`]): tables are mapped column by column,
//!    list items under typed headings become elements, and sentences
//!    matching verb patterns become relationships. Cheap, exact, on-prem.
//! 3. **Extract with a model** ([`llm`], optional): each section goes to the
//!    provider with one tool whose schema offers only the metamodel's types,
//!    and every proposed element and relationship must quote the sentence it
//!    came from; quotes not found in the section are sent back or dropped.
//! 4. **Resolve** ([`resolve`]): candidates are merged with each other and
//!    matched against the model ("CRM" and "Customer Relationship
//!    Management", "the Portal" and "Customer Portal").
//! 5. **Check**: everything goes through `motif_draft::check`, the same
//!    metamodel check Describe a Change uses, so nothing untyped or illegal
//!    survives.
//! 6. **Propose** ([`apply`]): the result is a [`Proposal`] that keeps each
//!    item's confidence and source; [`apply::preview`] turns it into one
//!    edit that adds the elements with their sources as properties and
//!    builds starter views, and [`apply::gaps`] lists what looks missing.

pub mod apply;
pub mod llm;
pub mod resolve;
pub mod rules;
pub mod source;

use motif_ai::{ChatProvider, ProviderConfig};
use motif_draft::{Draft, Known, Ref};
use motif_meta::{Registry, TypeRef};
use motif_model::security::Actor;
use motif_model::{Model, ObjectId};
use serde_json::json;
use source::{Loc, Source};
use std::collections::HashMap;
use std::sync::Arc;

pub use rules::{Column, Link, TableMapping};

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error(transparent)]
    Source(#[from] source::SourceError),
    #[error(transparent)]
    Ai(#[from] motif_ai::AiError),
    #[error(transparent)]
    Draft(#[from] motif_draft::DraftError),
    #[error(transparent)]
    Model(#[from] motif_model::ModelError),
    #[error(transparent)]
    Edit(#[from] motif_edit::EditError),
    #[error("the document is marked {0}, and the provider may not receive marked content")]
    Marked(String),
    #[error("nothing in the document could be turned into model elements")]
    Nothing,
}

/// Where a candidate came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Origin {
    /// A mapped table row.
    Table,
    /// A list item under a heading that names a type.
    List,
    /// A sentence matching a verb pattern.
    Sentence,
    /// A language model reading the prose.
    Model,
}

impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Origin::Table => "table",
            Origin::List => "list",
            Origin::Sentence => "sentence pattern",
            Origin::Model => "language model",
        }
    }
}

/// A passage a candidate was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct Cite {
    pub loc: Loc,
    pub quote: String,
}

/// An element read from the document, not yet checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub ty: TypeRef,
    pub name: String,
    pub documentation: String,
    /// Extra columns from a table row.
    pub properties: Vec<(String, String)>,
    /// Other names it goes by in the document.
    pub aliases: Vec<String>,
    /// How sure the extraction is, from 0 to 1.
    pub confidence: f32,
    pub origins: Vec<Origin>,
    pub cites: Vec<Cite>,
}

/// A relationship read from the document, between two candidates.
#[derive(Clone, Debug, PartialEq)]
pub struct CandidateRel {
    pub ty: TypeRef,
    pub source: usize,
    pub target: usize,
    pub confidence: f32,
    pub origins: Vec<Origin>,
    pub cites: Vec<Cite>,
}

/// Everything read so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Candidates {
    pub elements: Vec<Candidate>,
    pub relationships: Vec<CandidateRel>,
}

/// Lower-case, single-spaced, without a leading "the".
pub fn norm(s: &str) -> String {
    let n = s
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    n.strip_prefix("the ").map(str::to_string).unwrap_or(n)
}

/// Agreement between two sources raises confidence a little.
fn corroborate(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05).min(0.98)
}

impl Candidates {
    /// Add an element, or merge it into one of the same name. Where two
    /// sources disagree on the type, the more confident one wins.
    pub fn element(
        &mut self,
        ty: TypeRef,
        name: &str,
        origin: Origin,
        confidence: f32,
        cite: Cite,
    ) -> usize {
        let name = name.trim();
        let key = norm(name);
        if let Some(i) = self
            .elements
            .iter()
            .position(|e| norm(&e.name) == key || e.aliases.iter().any(|a| norm(a) == key))
        {
            let e = &mut self.elements[i];
            if e.ty != ty && confidence > e.confidence {
                e.ty = ty;
            }
            e.confidence = if e.origins.contains(&origin) {
                e.confidence.max(confidence)
            } else {
                corroborate(e.confidence, confidence)
            };
            if !e.origins.contains(&origin) {
                e.origins.push(origin);
            }
            if !e.cites.iter().any(|c| c.quote == cite.quote) {
                e.cites.push(cite);
            }
            return i;
        }
        self.elements.push(Candidate {
            ty,
            name: name.to_string(),
            documentation: String::new(),
            properties: vec![],
            aliases: vec![],
            confidence,
            origins: vec![origin],
            cites: vec![cite],
        });
        self.elements.len() - 1
    }

    /// Add a relationship, or merge it into the same one.
    pub fn relate(
        &mut self,
        ty: TypeRef,
        source: usize,
        target: usize,
        origin: Origin,
        confidence: f32,
        cite: Cite,
    ) {
        if source == target {
            return;
        }
        if let Some(r) = self
            .relationships
            .iter_mut()
            .find(|r| r.ty == ty && r.source == source && r.target == target)
        {
            r.confidence = if r.origins.contains(&origin) {
                r.confidence.max(confidence)
            } else {
                corroborate(r.confidence, confidence)
            };
            if !r.origins.contains(&origin) {
                r.origins.push(origin);
            }
            if !r.cites.iter().any(|c| c.quote == cite.quote) {
                r.cites.push(cite);
            }
            return;
        }
        self.relationships.push(CandidateRel {
            ty,
            source,
            target,
            confidence,
            origins: vec![origin],
            cites: vec![cite],
        });
    }

    /// Fold `other` in, mapping its relationship ends.
    pub fn merge(&mut self, other: Candidates) {
        let mut map = vec![];
        for e in other.elements {
            let origin = e.origins.first().copied().unwrap_or(Origin::Model);
            let mut cites = e.cites.into_iter();
            let first = cites.next().unwrap_or(Cite {
                loc: Loc::default(),
                quote: String::new(),
            });
            let i = self.element(e.ty, &e.name, origin, e.confidence, first);
            for c in cites {
                if !self.elements[i].cites.contains(&c) {
                    self.elements[i].cites.push(c);
                }
            }
            let mine = &mut self.elements[i];
            if mine.documentation.is_empty() {
                mine.documentation = e.documentation;
            }
            for p in e.properties {
                if !mine.properties.iter().any(|(k, _)| *k == p.0) {
                    mine.properties.push(p);
                }
            }
            for a in e.aliases {
                if !mine.aliases.contains(&a) {
                    mine.aliases.push(a);
                }
            }
            map.push(i);
        }
        for r in other.relationships {
            let origin = r.origins.first().copied().unwrap_or(Origin::Model);
            for c in r.cites {
                self.relate(
                    r.ty.clone(),
                    map[r.source],
                    map[r.target],
                    origin,
                    r.confidence,
                    c,
                );
            }
        }
    }
}

/// How a proposed item was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub confidence: f32,
    pub origins: Vec<Origin>,
    pub cites: Vec<Cite>,
    /// Table columns kept as properties.
    pub properties: Vec<(String, String)>,
}

impl Info {
    /// "85% · table, language model"
    pub fn summary(&self) -> String {
        let how: Vec<&str> = self.origins.iter().map(|o| o.label()).collect();
        format!("{:.0}% \u{b7} {}", self.confidence * 100.0, how.join(", "))
    }
}

/// A document candidate that turned out to be an element already in the
/// model.
#[derive(Clone, Debug, PartialEq)]
pub struct Matched {
    /// The name in the document.
    pub name: String,
    pub existing: ObjectId,
    pub existing_name: String,
    /// How it was matched, such as "same name" or "acronym".
    pub how: String,
    pub confidence: f32,
}

/// A checked proposal from a document, with where every item came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// The document's file name.
    pub source: String,
    pub marking: Option<String>,
    /// The elements and relationships, checked against the metamodel.
    pub draft: Draft,
    /// Per new element, by draft key.
    pub elements: HashMap<String, Info>,
    /// Per relationship, in the draft's order.
    pub relationships: Vec<Info>,
    /// Candidates that were matched to existing elements.
    pub matched: Vec<Matched>,
    /// How each table was mapped.
    pub tables: Vec<TableMapping>,
    /// What was left out, and other things worth knowing.
    pub notes: Vec<String>,
}

impl Proposal {
    pub fn is_empty(&self) -> bool {
        self.draft.is_empty()
    }

    /// Leave out these new elements and every relationship that touches
    /// them.
    pub fn without(&mut self, keys: &[String]) {
        let gone = |r: &Ref| matches!(r, Ref::New(k) if keys.contains(k));
        self.draft.elements.retain(|e| !keys.contains(&e.key));
        for k in keys {
            self.elements.remove(k);
        }
        let keep: Vec<bool> = self
            .draft
            .relationships
            .iter()
            .map(|r| !gone(&r.source) && !gone(&r.target))
            .collect();
        let mut i = 0;
        self.draft.relationships.retain(|_| {
            i += 1;
            keep[i - 1]
        });
        let mut i = 0;
        self.relationships.retain(|_| {
            i += 1;
            keep[i - 1]
        });
    }

    /// Leave out the relationship at `index`.
    pub fn without_relationship(&mut self, index: usize) {
        if index < self.draft.relationships.len() {
            self.draft.relationships.remove(index);
            self.relationships.remove(index);
        }
    }

    /// Leave out everything less confident than `min`: elements (with their
    /// relationships), then relationships.
    pub fn keep_confident(&mut self, min: f32) -> usize {
        let before = self.draft.elements.len() + self.draft.relationships.len();
        let weak: Vec<String> = self
            .elements
            .iter()
            .filter(|(_, i)| i.confidence < min)
            .map(|(k, _)| k.clone())
            .collect();
        self.without(&weak);
        while let Some(i) = self.relationships.iter().position(|r| r.confidence < min) {
            self.without_relationship(i);
        }
        before - self.draft.elements.len() - self.draft.relationships.len()
    }

    /// The lowest confidence of anything proposed.
    pub fn lowest(&self) -> Option<f32> {
        self.elements
            .values()
            .chain(&self.relationships)
            .map(|i| i.confidence)
            .min_by(|a, b| a.total_cmp(b))
    }
}

/// Every element in the model, for checking and matching.
pub fn known(model: &Model, actor: &Actor) -> Vec<Known> {
    model
        .visible(actor)
        .filter(|c| c.endpoints.is_none())
        .map(|c| Known {
            id: c.id.clone(),
            ty: c.ty.clone(),
            name: c.name.clone(),
        })
        .collect()
}

/// Rule-based extraction from a document: no language model.
pub fn by_rules(
    source: &Source,
    registry: &Registry,
    known: &[Known],
    mappings: &HashMap<usize, TableMapping>,
) -> (Candidates, Vec<TableMapping>) {
    let known: Vec<(String, TypeRef)> = known
        .iter()
        .map(|k| (k.name.clone(), k.ty.clone()))
        .collect();
    rules::extract(source, registry, &known, mappings)
}

/// Check resolved candidates against the metamodel and build the proposal.
pub fn propose(
    source: &Source,
    candidates: &Candidates,
    resolved: &resolve::Resolution,
    tables: Vec<TableMapping>,
    registry: &Registry,
    known: &[Known],
) -> Proposal {
    let key = |i: usize| -> String {
        match resolved.existing.get(&i) {
            Some(id) => id.0.clone(),
            None => format!("d{}", i + 1),
        }
    };
    let elements: Vec<_> = candidates
        .elements
        .iter()
        .enumerate()
        .filter(|(i, _)| !resolved.existing.contains_key(i))
        .map(|(i, e)| {
            json!({
                "key": key(i),
                "type": e.ty.local_name(),
                "name": e.name,
                "documentation": e.documentation,
            })
        })
        .collect();
    let relationships: Vec<_> = candidates
        .relationships
        .iter()
        .map(|r| {
            json!({
                "type": r.ty.local_name(),
                "source": key(r.source),
                "target": key(r.target),
                "name": "",
            })
        })
        .collect();
    let input = json!({
        "summary": format!("Read from {}", source.name),
        "elements": elements,
        "relationships": relationships,
    });
    let (draft, problems) = motif_draft::check(registry, known, &input);

    let info_of = |c: &Candidate| Info {
        confidence: c.confidence,
        origins: c.origins.clone(),
        cites: c.cites.clone(),
        properties: c.properties.clone(),
    };
    let mut infos = HashMap::new();
    for e in &draft.elements {
        if let Some(i) = e
            .key
            .strip_prefix('d')
            .and_then(|n| n.parse::<usize>().ok())
        {
            infos.insert(e.key.clone(), info_of(&candidates.elements[i - 1]));
        }
    }
    // What `check` reused by exact name also counts as matched.
    let mut matched = resolved.matched.clone();
    for (k, id) in &draft.reused {
        if let Some(i) = k.strip_prefix('d').and_then(|n| n.parse::<usize>().ok()) {
            let c = &candidates.elements[i - 1];
            matched.push(Matched {
                name: c.name.clone(),
                existing: id.clone(),
                existing_name: c.name.clone(),
                how: "same name and type".into(),
                confidence: 1.0,
            });
        }
    }
    // Relationship ends as `check` saw them.
    let end = |i: usize| -> Ref {
        match resolved.existing.get(&i) {
            Some(id) => Ref::Existing(id.clone()),
            None => {
                let k = format!("d{}", i + 1);
                match draft.reused.iter().find(|(rk, _)| *rk == k) {
                    Some((_, id)) => Ref::Existing(id.clone()),
                    None => Ref::New(k),
                }
            }
        }
    };
    let relationships = draft
        .relationships
        .iter()
        .map(|r| {
            let found: Vec<&CandidateRel> = candidates
                .relationships
                .iter()
                .filter(|c| c.ty == r.ty && end(c.source) == r.source && end(c.target) == r.target)
                .collect();
            let mut info = Info {
                confidence: 0.0,
                origins: vec![],
                cites: vec![],
                properties: vec![],
            };
            for c in found {
                info.confidence = if info.origins.is_empty() {
                    c.confidence
                } else {
                    corroborate(info.confidence, c.confidence)
                };
                for o in &c.origins {
                    if !info.origins.contains(o) {
                        info.origins.push(*o);
                    }
                }
                info.cites.extend(c.cites.iter().cloned());
            }
            info
        })
        .collect();
    let mut notes: Vec<String> = problems
        .into_iter()
        .map(|p| format!("Left out: {p}"))
        .collect();
    notes.extend(resolved.notes.iter().cloned());
    Proposal {
        source: source.name.clone(),
        marking: source.marking.clone(),
        draft,
        elements: infos,
        relationships,
        matched,
        tables,
        notes,
    }
}

/// Everything an import needs, taken from the model up front so it can
/// run on another thread.
pub struct Job {
    registry: Arc<Registry>,
    known: Vec<Known>,
    source: Source,
    mappings: HashMap<usize, TableMapping>,
    reader: Option<llm::Reader>,
}

/// Prepare to import `source`. With a provider, its prose will be read by
/// the language model too; a marked document the provider may not receive
/// is refused here (read it by rule only instead).
pub fn prepare(
    source: Source,
    model: &Model,
    actor: &Actor,
    mappings: HashMap<usize, TableMapping>,
    provider: Option<&ProviderConfig>,
) -> Result<Job, IngestError> {
    let reader = match provider {
        Some(cfg) => Some(llm::prepare(cfg, model, actor, &source)?),
        None => None,
    };
    Ok(Job {
        registry: model.shared_registry(),
        known: known(model, actor),
        source,
        mappings,
        reader,
    })
}

impl Job {
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// Whether a language model will read the prose.
    pub fn uses_model(&self) -> bool {
        self.reader.is_some()
    }

    /// Run the pipeline. `progress` hears what is happening. Without a
    /// provider (or when the job was prepared without one) only the rules
    /// run.
    pub fn run(
        &self,
        provider: Option<&dyn ChatProvider>,
        progress: &mut dyn FnMut(&str),
    ) -> Result<Proposal, IngestError> {
        let registry = &*self.registry;
        progress("Reading tables, lists and sentences");
        let (mut candidates, tables) =
            by_rules(&self.source, registry, &self.known, &self.mappings);
        let mut notes = vec![];
        if let (Some(reader), Some(provider)) = (&self.reader, provider) {
            let (found, n) = reader.run(provider, registry, &candidates, progress)?;
            candidates.merge(found);
            notes.extend(n);
        }
        progress("Matching against the model");
        let mut resolved = resolve::resolve(&mut candidates, &self.known);
        if let (Some(reader), Some(provider)) = (&self.reader, provider) {
            if !resolved.uncertain.is_empty() {
                progress("Asking about possible duplicates");
                reader.confirm(provider, &candidates, &mut resolved)?;
            }
        }
        resolved.note_uncertain(&candidates);
        resolved.notes.extend(notes);
        let p = propose(
            &self.source,
            &candidates,
            &resolved,
            tables,
            registry,
            &self.known,
        );
        if p.is_empty() {
            return Err(IngestError::Nothing);
        }
        Ok(p)
    }
}

/// Read a document by rule only, resolve it against the model and check it.
pub fn rules_only(
    source: &Source,
    model: &Model,
    actor: &Actor,
    mappings: &HashMap<usize, TableMapping>,
) -> Proposal {
    let known = known(model, actor);
    let registry = model.registry();
    let (mut candidates, tables) = by_rules(source, registry, &known, mappings);
    let mut resolved = resolve::resolve(&mut candidates, &known);
    resolved.note_uncertain(&candidates);
    propose(source, &candidates, &resolved, tables, registry, &known)
}
