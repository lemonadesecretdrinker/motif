//! Reading prose with a language model, constrained and cited.
//!
//! Each section of the document goes to the provider with one tool,
//! [`TOOL`], whose schema offers only the metamodel's concrete types, and
//! every element and relationship must carry a quote from the section.
//! Quotes are checked against the section's text: a quote that isn't there
//! is a problem, sent back to be fixed like an illegal relationship, and
//! dropped if it stays wrong. Types and relationships go through
//! `motif_draft::check`, the same check Describe a Change uses.
//!
//! A marked document is never sent to a provider whose ceiling doesn't
//! allow labelled content, and existing elements the provider may not see
//! are left out of the context.

use crate::resolve::Resolution;
use crate::source::{BlockKind, Loc, Source};
use crate::{Candidates, Cite, IngestError, Origin};
use motif_ai::{
    may_send, ChatProvider, ChatRequest, Message, Part, ProviderConfig, Role, StopReason, ToolSpec,
};
use motif_draft::{Known, Ref};
use motif_edit::palette;
use motif_meta::Registry;
use motif_model::security::{Actor, SecurityLabel};
use motif_model::{Model, ObjectId};
use serde_json::{json, Value as Json};
use std::collections::HashMap;

pub const TOOL: &str = "record_model_content";
pub const CONFIRM_TOOL: &str = "settle_matches";
/// Sections are sent in pieces of about this many characters.
pub const CHUNK: usize = 9_000;
/// At most this many known names go with each request.
pub const MAX_CONTEXT: usize = 300;
const MAX_TOKENS: u32 = 16_000;
const REPAIRS: usize = 1;

const SYSTEM: &str = "You read architecture documents and record the ArchiMate 3.2 model content they state, for an architect who reviews everything before it is kept.

Call the record_model_content tool once for the passage you are given. Record only what the passage states, not what you know about the domain or what might be true. Use only the types the tool offers, and the most specific one the text supports: an application or system is an ApplicationComponent, what it offers is an ApplicationService, a team or organisation is a BusinessActor, a job title is a BusinessRole, an activity with steps is a BusinessProcess, a server or cloud platform is a Node, a database product is SystemSoftware. Relationship directions: serving goes from the service or component to what it serves, realization from the realizer to what it realizes, assignment from the active structure to its behaviour or role, access from the behaviour or component to the data, flow from sender to receiver.

Every element and relationship needs a quote: the shortest exact sentence or phrase from the passage, copied character for character, that states it. If an element is already known (listed in the message), refer to it by its exact name as a relationship end instead of recording it again. Use the names the document uses. If the passage states nothing for the model, call the tool with empty lists.";

/// A piece of the document sent in one request.
#[derive(Clone, Debug)]
pub struct Chunk {
    pub section: Vec<String>,
    pub text: String,
    /// Each block's place and its offset in `text`.
    pub blocks: Vec<(usize, Loc)>,
}

impl Chunk {
    /// Where a quote is, if it is in this chunk.
    fn locate(&self, quote: &str) -> Option<Loc> {
        let hay = fold(&self.text);
        let needle = fold(quote);
        if needle.len() < 3 {
            return None;
        }
        let at = hay.find(&needle)?;
        // Offsets in the folded text track the original closely enough to
        // pick the block (folding only collapses whitespace and quotes).
        let ratio = at as f64 / hay.len().max(1) as f64;
        let approx = (ratio * self.text.len() as f64) as usize;
        self.blocks
            .iter()
            .rev()
            .find(|(off, _)| *off <= approx)
            .or(self.blocks.first())
            .map(|(_, l)| l.clone())
    }
}

/// Lower-case, single-spaced, plain quotes and dashes.
fn fold(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{201b}' => '\'',
            '\u{201c}' | '\u{201d}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            '\u{a0}' => ' ',
            c => c,
        })
        .collect();
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .trim_end_matches(['.', ','])
        .to_string()
}

/// The document's sections, packed into chunks.
pub fn chunks(source: &Source) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = vec![];
    for (section, blocks) in source.sections() {
        let mut cur = Chunk {
            section: section.clone(),
            text: String::new(),
            blocks: vec![],
        };
        for b in blocks {
            let text = match &b.kind {
                BlockKind::Item => format!("- {}", b.text),
                BlockKind::Table(rows) => rows
                    .iter()
                    .map(|r| format!("| {} |", r.join(" | ")))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => b.text.clone(),
            };
            if !cur.text.is_empty() && cur.text.len() + text.len() > CHUNK {
                out.push(std::mem::replace(
                    &mut cur,
                    Chunk {
                        section: section.clone(),
                        text: String::new(),
                        blocks: vec![],
                    },
                ));
            }
            cur.blocks.push((cur.text.len(), b.loc.clone()));
            cur.text.push_str(&text);
            cur.text.push_str("\n\n");
        }
        // Small neighbouring sections share a request.
        match out.last_mut() {
            Some(prev) if prev.text.len() + cur.text.len() < CHUNK / 3 && !cur.text.is_empty() => {
                let base = prev.text.len();
                prev.text.push_str(&format!("[{}]\n", section.join(" > ")));
                let base = base + section.join(" > ").len() + 3;
                prev.blocks
                    .extend(cur.blocks.into_iter().map(|(o, l)| (o + base, l)));
                prev.text.push_str(&cur.text);
            }
            _ if !cur.text.is_empty() => out.push(cur),
            _ => {}
        }
    }
    out
}

/// The tool the provider records through.
pub fn tool_spec(registry: &Registry) -> ToolSpec {
    let elements: Vec<String> = palette::element_types(registry)
        .iter()
        .flat_map(|g| g.types.iter())
        .map(|t| t.local_name().to_string())
        .collect();
    let relations: Vec<String> = palette::relationship_types(registry)
        .iter()
        .map(|t| t.local_name().to_string())
        .collect();
    let quote = "The exact words from the passage that state this, copied character for character.";
    let end = "The key of an element recorded in this call, or the exact name of a known element.";
    ToolSpec {
        name: TOOL.into(),
        description: "Record the ArchiMate elements and relationships the passage states, each with the quote that states it.".into(),
        input_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["elements", "relationships"],
            "properties": {
                "elements": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["key", "type", "name", "documentation", "quote"],
                        "properties": {
                            "key": {"type": "string", "description": "A short key, such as e1, for relationships in this call."},
                            "type": {"type": "string", "enum": elements},
                            "name": {"type": "string", "description": "The name the document uses."},
                            "documentation": {"type": "string", "description": "One sentence from or closely following the passage on what it is, or empty."},
                            "quote": {"type": "string", "description": quote}
                        }
                    }
                },
                "relationships": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["type", "source", "target", "quote"],
                        "properties": {
                            "type": {"type": "string", "enum": relations},
                            "source": {"type": "string", "description": end},
                            "target": {"type": "string", "description": end},
                            "quote": {"type": "string", "description": quote}
                        }
                    }
                }
            }
        }),
        strict: true,
    }
}

/// The label a document's marking stands for.
pub fn marking_label(marking: &str) -> SecurityLabel {
    SecurityLabel {
        policy_id: "document marking".into(),
        classification: Some(marking.to_string()),
        ..Default::default()
    }
}

/// Reads a document's prose with a provider.
#[derive(Clone, Debug)]
pub struct Reader {
    chunks: Vec<Chunk>,
    /// Existing elements the provider may be told about.
    context: Vec<Known>,
    tool: ToolSpec,
    document: String,
}

/// Prepare to read `source`: refuse a marked document the provider may not
/// receive, and gather the elements it may be told about.
pub fn prepare(
    config: &ProviderConfig,
    model: &Model,
    actor: &Actor,
    source: &Source,
) -> Result<Reader, IngestError> {
    let label = source.marking.as_deref().map(marking_label);
    if let Err(e) = may_send(config, &[label.as_ref()]) {
        return Err(match (&source.marking, e) {
            (Some(m), motif_ai::AiError::NotPermitted { .. }) => IngestError::Marked(m.clone()),
            (_, e) => IngestError::Ai(e),
        });
    }
    let context = model
        .visible(actor)
        .filter(|c| c.endpoints.is_none())
        .filter(|c| may_send(config, &[c.label.as_ref()]).is_ok())
        .take(MAX_CONTEXT)
        .map(|c| Known {
            id: c.id.clone(),
            ty: c.ty.clone(),
            name: c.name.clone(),
        })
        .collect();
    Ok(Reader {
        chunks: chunks(source),
        context,
        tool: tool_spec(model.registry()),
        document: source.name.clone(),
    })
}

impl Reader {
    pub fn chunks(&self) -> &[Chunk] {
        &self.chunks
    }

    /// Read every chunk. `found` are the rule-based candidates, offered as
    /// known names so the model links to them instead of repeating them.
    /// A chunk that fails is noted and skipped; the run fails only if every
    /// chunk does.
    pub fn run(
        &self,
        provider: &dyn ChatProvider,
        registry: &Registry,
        found: &Candidates,
        progress: &mut dyn FnMut(&str),
    ) -> Result<(Candidates, Vec<String>), IngestError> {
        let mut out = Candidates::default();
        let mut notes = vec![];
        let mut failed = 0;
        let mut last_err = None;
        for (i, chunk) in self.chunks.iter().enumerate() {
            let at = chunk
                .section
                .last()
                .map(String::as_str)
                .unwrap_or("the start");
            progress(&format!(
                "Reading \u{201c}{at}\u{201d} ({} of {})",
                i + 1,
                self.chunks.len()
            ));
            match self.read(provider, registry, found, chunk) {
                Ok((c, n)) => {
                    out.merge(c);
                    notes.extend(n);
                }
                Err(e) => {
                    failed += 1;
                    notes.push(format!("Could not read \u{201c}{at}\u{201d}: {e}"));
                    last_err = Some(e);
                }
            }
        }
        if failed > 0 && failed == self.chunks.len() {
            return Err(last_err.expect("a failure was recorded"));
        }
        Ok((out, notes))
    }

    fn known_for(&self, found: &Candidates) -> Vec<Known> {
        let mut k = self.context.clone();
        for (i, e) in found.elements.iter().enumerate() {
            k.push(Known {
                id: ObjectId(format!("found:{i}")),
                ty: e.ty.clone(),
                name: e.name.clone(),
            });
        }
        k
    }

    /// Read one chunk.
    pub fn read(
        &self,
        provider: &dyn ChatProvider,
        registry: &Registry,
        found: &Candidates,
        chunk: &Chunk,
    ) -> Result<(Candidates, Vec<String>), IngestError> {
        let known = self.known_for(found);
        let mut context = String::new();
        if !known.is_empty() {
            context.push_str("Known elements (type | name):\n");
            for k in known.iter().take(MAX_CONTEXT) {
                context.push_str(&format!("{} | {}\n", k.ty.local_name(), k.name));
            }
            context.push('\n');
        }
        let mut req = ChatRequest {
            system: SYSTEM.into(),
            messages: vec![Message::user(format!(
                "Document: {}\nSection: {}\n\n{context}Passage:\n<<<\n{}\n>>>",
                self.document,
                if chunk.section.is_empty() {
                    "(before the first heading)".to_string()
                } else {
                    chunk.section.join(" > ")
                },
                chunk.text.trim()
            ))],
            tools: vec![self.tool.clone()],
            max_tokens: MAX_TOKENS,
        };
        for round in 0..=REPAIRS {
            let resp = provider.send(&req)?;
            match resp.stop {
                StopReason::Refusal => return Err(motif_draft::DraftError::Refused.into()),
                StopReason::MaxTokens => return Err(motif_draft::DraftError::Truncated.into()),
                _ => {}
            }
            let Some((call_id, input)) = resp.content.iter().find_map(|p| match p {
                Part::ToolCall { id, name, input } if name == TOOL => {
                    Some((id.clone(), input.clone()))
                }
                _ => None,
            }) else {
                // Nothing recorded: the passage held nothing for the model.
                return Ok((Candidates::default(), vec![]));
            };
            let (c, problems) = self.check(registry, found, &known, chunk, &input);
            if problems.is_empty() || round == REPAIRS {
                let notes = problems
                    .into_iter()
                    .map(|p| format!("Left out (language model): {p}"))
                    .collect();
                return Ok((c, notes));
            }
            let mut results = vec![Part::ToolResult {
                call_id: call_id.clone(),
                content: format!(
                    "Some of this cannot be recorded:\n- {}\nCall {TOOL} again with the whole corrected record.",
                    problems.join("\n- ")
                ),
                is_error: true,
            }];
            for p in &resp.content {
                if let Part::ToolCall { id, .. } = p {
                    if *id != call_id {
                        results.push(Part::ToolResult {
                            call_id: id.clone(),
                            content: "Only the first record is read.".into(),
                            is_error: true,
                        });
                    }
                }
            }
            req.messages.push(Message::assistant(resp.content.clone()));
            req.messages.push(Message {
                role: Role::User,
                content: results,
            });
        }
        unreachable!("the last round returns")
    }

    /// Check a record: quotes must be in the passage, then types and
    /// relationships go through the metamodel check.
    fn check(
        &self,
        registry: &Registry,
        found: &Candidates,
        known: &[Known],
        chunk: &Chunk,
        input: &Json,
    ) -> (Candidates, Vec<String>) {
        let mut problems = vec![];
        let s = |v: &Json, k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
        let mut quotes: HashMap<String, (Loc, String)> = HashMap::new();
        let mut elements = vec![];
        for e in input["elements"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let (name, quote) = (s(e, "name"), s(e, "quote"));
            match chunk.locate(&quote) {
                Some(loc) => {
                    quotes.insert(s(e, "key"), (loc, quote));
                    elements.push(e.clone());
                }
                None => problems.push(format!(
                    "element \u{201c}{name}\u{201d}: its quote is not in the passage word for word"
                )),
            }
        }
        let mut rel_quotes = vec![];
        let mut relationships = vec![];
        for r in input["relationships"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let quote = s(r, "quote");
            match chunk.locate(&quote) {
                Some(loc) => {
                    rel_quotes.push((loc, quote));
                    let mut r = r.clone();
                    r["name"] = json!("");
                    relationships.push(r);
                }
                None => problems.push(format!(
                    "{} from \u{201c}{}\u{201d} to \u{201c}{}\u{201d}: its quote is not in the passage word for word",
                    s(r, "type"),
                    s(r, "source"),
                    s(r, "target")
                )),
            }
        }
        // Elements first, then each relationship on its own, so each keeps
        // its quote.
        let with = |rels: &[Json]| {
            motif_draft::check(
                registry,
                known,
                &json!({"summary": "", "elements": elements, "relationships": rels}),
            )
        };
        let (draft, more) = with(&[]);
        problems.extend(more);
        let mut checked = vec![];
        for (n, raw) in relationships.iter().enumerate() {
            let (d, more) = with(std::slice::from_ref(raw));
            match d.relationships.into_iter().next() {
                Some(r) => checked.push((r, rel_quotes[n].clone())),
                None => problems.extend(
                    more.into_iter()
                        .filter(|p| p.starts_with("relationship 1 "))
                        .map(|p| {
                            p.replacen("relationship 1 ", &format!("relationship {} ", n + 1), 1)
                        }),
                ),
            }
        }

        let mut out = Candidates::default();
        let mut index: HashMap<Ref, usize> = HashMap::new();
        for e in &draft.elements {
            let (loc, quote) = quotes[&e.key].clone();
            let i = out.element(
                e.ty.clone(),
                &e.name,
                Origin::Model,
                0.75,
                Cite { loc, quote },
            );
            if out.elements[i].documentation.is_empty() {
                out.elements[i].documentation = e.documentation.clone();
            }
            index.insert(Ref::New(e.key.clone()), i);
        }
        let mut end = |r: &Ref, out: &mut Candidates, cite: &Cite| -> Option<usize> {
            if let Some(i) = index.get(r) {
                return Some(*i);
            }
            let Ref::Existing(id) = r else { return None };
            // A rule-based candidate or an existing element, by name.
            let (ty, name) = match id
                .0
                .strip_prefix("found:")
                .and_then(|n| n.parse::<usize>().ok())
            {
                Some(n) => (found.elements[n].ty.clone(), found.elements[n].name.clone()),
                None => {
                    let k = known.iter().find(|k| k.id == *id)?;
                    (k.ty.clone(), k.name.clone())
                }
            };
            let i = out.element(ty, &name, Origin::Model, 0.75, cite.clone());
            index.insert(r.clone(), i);
            Some(i)
        };
        for (r, (loc, quote)) in checked {
            let cite = Cite { loc, quote };
            let (Some(s), Some(t)) = (
                end(&r.source, &mut out, &cite),
                end(&r.target, &mut out, &cite),
            ) else {
                continue;
            };
            let weak = r.ty.local_name() == "AssociationRelationship";
            out.relate(
                r.ty.clone(),
                s,
                t,
                Origin::Model,
                if weak { 0.55 } else { 0.7 },
                cite,
            );
        }
        (out, problems)
    }

    /// Ask whether uncertain matches are the same element, and accept those
    /// the model says are.
    pub fn confirm(
        &self,
        provider: &dyn ChatProvider,
        candidates: &Candidates,
        resolved: &mut Resolution,
    ) -> Result<(), IngestError> {
        // Only pairs whose existing element the provider may see.
        let pairs: Vec<_> = resolved
            .uncertain
            .iter()
            .filter(|u| self.context.iter().any(|k| k.id == u.existing))
            .cloned()
            .collect();
        if pairs.is_empty() {
            return Ok(());
        }
        let mut list = String::new();
        for (n, u) in pairs.iter().enumerate() {
            let c = &candidates.elements[u.candidate];
            let quote = c
                .cites
                .first()
                .map(|c| c.quote.as_str())
                .unwrap_or_default();
            list.push_str(&format!(
                "{}. Document: {} \u{201c}{}\u{201d}, from: \u{201c}{}\u{201d}\n   Model: {} \u{201c}{}\u{201d}\n",
                n + 1,
                c.ty.local_name(),
                c.name,
                quote,
                u.existing_type,
                u.existing_name
            ));
        }
        let tool = ToolSpec {
            name: CONFIRM_TOOL.into(),
            description:
                "Say for each numbered pair whether the document's element is the model's element."
                    .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["answers"],
                "properties": {"answers": {"type": "array", "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["pair", "same"],
                    "properties": {"pair": {"type": "integer"}, "same": {"type": "boolean"}}
                }}}
            }),
            strict: true,
        };
        let req = ChatRequest {
            system: "You help an architect avoid duplicate elements. For each numbered pair, decide whether the document's element and the model's element are the same real thing. Say same only when the evidence is clear; when unsure, say not the same. Answer with the settle_matches tool.".into(),
            messages: vec![Message::user(list)],
            tools: vec![tool],
            max_tokens: 2_000,
        };
        let resp = provider.send(&req)?;
        let Some(input) = resp.content.iter().find_map(|p| match p {
            Part::ToolCall { name, input, .. } if name == CONFIRM_TOOL => Some(input.clone()),
            _ => None,
        }) else {
            return Ok(());
        };
        for a in input["answers"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            let n = a["pair"].as_u64().unwrap_or(0) as usize;
            if a["same"].as_bool() != Some(true) || n == 0 || n > pairs.len() {
                continue;
            }
            let u = &pairs[n - 1];
            let name = candidates.elements[u.candidate].name.clone();
            resolved.accept(u, &name, "confirmed by the language model");
        }
        Ok(())
    }
}
