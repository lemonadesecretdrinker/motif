//! Describe a change in words and get a typed draft back.
//!
//! The person writes something like "add a claims triage service used by
//! the call centre". [`draft`] asks a language model for a proposal through
//! one tool, [`TOOL`], whose schema only offers the metamodel's concrete
//! element and relationship types. Every proposal is checked again here:
//! types must be instantiable and every relationship must be one ArchiMate
//! allows between its two ends. Problems go back to the model to fix, up to
//! [`MAX_REPAIRS`] times; anything still wrong is left out and listed in
//! [`Draft::dropped`]. Nothing untyped or illegal reaches the model.
//!
//! [`preview`] turns a draft into the commands that add it to a view, laid
//! out below what is there, so the app can show it for review and an accept
//! is one [`motif_edit::Document::apply`], one undo step.
//!
//! Model content goes to the provider only as its data ceiling allows:
//! elements the provider may not see are left out of the context.

use motif_ai::{
    may_send, AiError, ChatProvider, ChatRequest, Message, Part, ProviderConfig, Role, StopReason,
    ToolSpec,
};
use motif_edit::palette;
use motif_edit::view::{self, Point};
use motif_edit::EditError;
use motif_meta::{ConceptKind, Registry, TypeRef};
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Concept, Model, ObjectId};
use serde_json::{json, Value as Json};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The one tool the model is offered.
pub const TOOL: &str = "propose_change";
/// How many times a proposal with problems is sent back to be fixed.
pub const MAX_REPAIRS: usize = 2;
/// At most this many existing elements are described to the model.
pub const MAX_CONTEXT: usize = 400;
const MAX_TOKENS: u32 = 16_000;

const SYSTEM: &str = "You draft changes to an ArchiMate 3.2 architecture model for an architect, who reviews every draft before it is applied.

Call the propose_change tool once with the whole change. Use only the element and relationship types the tool offers; every element must have a type. Reuse an existing element by giving its id as a relationship end instead of creating a duplicate. Every relationship must be valid ArchiMate between its two ends, in the right direction: serving goes from the service or component to what it serves, realization from the realizer to what it realizes, assignment from the active structure to the behaviour or role, access from the behaviour to the passive object. Name structure elements with noun phrases and behaviour elements with verb phrases, in the style of the names already in the model. Draft what was asked and what it needs to make sense, not more.

If the request is too unclear to draft, ask one short question in plain text instead of calling the tool.";

#[derive(Debug, thiserror::Error)]
pub enum DraftError {
    #[error(transparent)]
    Ai(#[from] AiError),
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Model(#[from] motif_model::ModelError),
    #[error("the model declined to draft this")]
    Refused,
    #[error("the answer was cut off before it finished; try a smaller change")]
    Truncated,
    /// The model answered in words, usually a question about the request.
    #[error("{0}")]
    Answered(String),
    #[error("nothing valid could be drafted: {}", .0.join("; "))]
    Invalid(Vec<String>),
}

/// One end of a drafted relationship.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ref {
    /// A new element in the draft, by its key.
    New(String),
    /// An element already in the model.
    Existing(ObjectId),
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewElement {
    pub key: String,
    pub ty: TypeRef,
    pub name: String,
    pub documentation: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NewRelation {
    pub ty: TypeRef,
    pub source: Ref,
    pub target: Ref,
    pub name: String,
}

/// A checked proposal: every type is concrete and every relationship is
/// allowed between its ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    /// The model's one-line description of the change.
    pub summary: String,
    pub elements: Vec<NewElement>,
    pub relationships: Vec<NewRelation>,
    /// Proposed elements that matched an existing one (same type and
    /// name) and were reused instead of duplicated.
    pub reused: Vec<(String, ObjectId)>,
    /// What was proposed but left out, and why.
    pub dropped: Vec<String>,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.elements.is_empty() && self.relationships.is_empty()
    }
}

/// An element the model is told about.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub id: ObjectId,
    pub ty: TypeRef,
    pub name: String,
}

/// The existing elements to describe to the model: those on `view` first,
/// then the rest, leaving out any the provider may not receive.
pub fn known_elements(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    provider: &ProviderConfig,
) -> Vec<Known> {
    let mut seen = HashSet::new();
    let on_view: Vec<ObjectId> = model
        .view(actor, view)
        .map(|v| {
            v.objects()
                .iter()
                .filter_map(|o| o.concept.clone())
                .collect()
        })
        .unwrap_or_default();
    let rest = model.visible(actor).map(|c| c.id.clone());
    on_view
        .into_iter()
        .chain(rest)
        .filter(|id| seen.insert(id.clone()))
        .filter_map(|id| model.get(actor, &id).ok())
        .filter(|c| c.endpoints.is_none())
        .filter(|c| may_send(provider, &[c.label.as_ref()]).is_ok())
        .take(MAX_CONTEXT)
        .map(|c| Known {
            id: c.id.clone(),
            ty: c.ty.clone(),
            name: c.name.clone(),
        })
        .collect()
}

/// The tool the model proposes through. Its type lists are the metamodel's
/// concrete types, so the provider can enforce them.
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
    let end = "The key of a new element in this proposal, or the id of an existing element.";
    ToolSpec {
        name: TOOL.into(),
        description: "Propose new ArchiMate elements and relationships for the architect to review. Send the whole change in one call.".into(),
        input_schema: json!({
            "type": "object",
            "additionalProperties": false,
            "required": ["summary", "elements", "relationships"],
            "properties": {
                "summary": {"type": "string", "description": "One sentence on what the change adds."},
                "elements": {
                    "type": "array",
                    "description": "New elements. Leave out any that already exist; refer to those by id.",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["key", "type", "name", "documentation"],
                        "properties": {
                            "key": {"type": "string", "description": "A short key for this element, such as e1, that relationships in this proposal use."},
                            "type": {"type": "string", "enum": elements},
                            "name": {"type": "string"},
                            "documentation": {"type": "string", "description": "One sentence on what it is, or empty."}
                        }
                    }
                },
                "relationships": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["type", "source", "target", "name"],
                        "properties": {
                            "type": {"type": "string", "enum": relations},
                            "source": {"type": "string", "description": end},
                            "target": {"type": "string", "description": end},
                            "name": {"type": "string", "description": "Usually empty."}
                        }
                    }
                }
            }
        }),
        strict: true,
    }
}

fn context_text(model: &Model, actor: &Actor, view: &ObjectId, known: &[Known]) -> String {
    let view_name = model
        .view(actor, view)
        .map(|v| v.name.clone())
        .unwrap_or_default();
    let mut s = format!(
        "Model: {}\nCurrent view: {}\n\n",
        model.meta().name,
        view_name
    );
    if known.is_empty() {
        s.push_str("The model has no elements yet.\n");
    } else {
        s.push_str("Existing elements (id | type | name), those on the current view first:\n");
        for k in known {
            s.push_str(&format!("{} | {} | {}\n", k.id, k.ty.local_name(), k.name));
        }
    }
    s
}

fn element_type(registry: &Registry, name: &str) -> Option<TypeRef> {
    let ty = TypeRef::parse(name)
        .ok()
        .filter(|t| name.contains(':') && !t.local_name().is_empty())
        .unwrap_or_else(|| motif_archimate::t(name));
    registry
        .instantiable(&ty, ConceptKind::Element)
        .ok()
        .map(|_| ty)
}

fn relation_type(registry: &Registry, name: &str) -> Option<TypeRef> {
    let local = if name.contains(':') {
        name.rsplit(':').next().unwrap_or(name)
    } else {
        name
    };
    // "Serving" as well as "ServingRelationship".
    [local.to_string(), format!("{local}Relationship")]
        .into_iter()
        .map(|n| motif_archimate::t(&n))
        .find(|t| registry.instantiable(t, ConceptKind::Relationship).is_ok())
}

fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Check a proposal (the tool's input) against the metamodel and the
/// known elements. Returns the valid part and the problems found.
pub fn check(registry: &Registry, known: &[Known], input: &Json) -> (Draft, Vec<String>) {
    let mut problems = vec![];
    let mut draft = Draft {
        summary: input["summary"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .to_string(),
        ..Draft::default()
    };
    let str_of = |v: &Json, k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
    let by_id: HashMap<&str, &Known> = known.iter().map(|k| (k.id.0.as_str(), k)).collect();

    // Each key resolves to a new element or, for a duplicate, an existing one.
    let mut keys: HashMap<String, (Ref, TypeRef)> = HashMap::new();
    for (i, e) in input["elements"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let (key, ty_name, name) = (str_of(e, "key"), str_of(e, "type"), str_of(e, "name"));
        let what = if name.is_empty() {
            format!("element {}", i + 1)
        } else {
            format!("element \"{name}\"")
        };
        let Some(ty) = element_type(registry, &ty_name) else {
            problems.push(format!(
                "{what}: `{ty_name}` is not an ArchiMate element type that can be created"
            ));
            continue;
        };
        if name.is_empty() {
            problems.push(format!("{what}: it needs a name"));
            continue;
        }
        if key.is_empty() || keys.contains_key(&key) || by_id.contains_key(key.as_str()) {
            problems.push(format!(
                "{what}: its key `{key}` must be non-empty and unique"
            ));
            continue;
        }
        if let Some(k) = known
            .iter()
            .find(|k| k.ty == ty && norm(&k.name) == norm(&name))
        {
            draft.reused.push((key.clone(), k.id.clone()));
            keys.insert(key, (Ref::Existing(k.id.clone()), ty));
            continue;
        }
        keys.insert(key.clone(), (Ref::New(key.clone()), ty.clone()));
        draft.elements.push(NewElement {
            key,
            ty,
            name,
            documentation: str_of(e, "documentation"),
        });
    }

    let resolve = |end: &str| -> Result<(Ref, TypeRef, String), String> {
        if let Some((r, ty)) = keys.get(end) {
            let label = match r {
                Ref::New(k) => draft
                    .elements
                    .iter()
                    .find(|e| &e.key == k)
                    .map(|e| e.name.clone()),
                Ref::Existing(id) => by_id.get(id.0.as_str()).map(|k| k.name.clone()),
            };
            return Ok((r.clone(), ty.clone(), label.unwrap_or_default()));
        }
        if let Some(k) = by_id.get(end) {
            return Ok((Ref::Existing(k.id.clone()), k.ty.clone(), k.name.clone()));
        }
        let named: Vec<&Known> = known
            .iter()
            .filter(|k| norm(&k.name) == norm(end))
            .collect();
        match named.as_slice() {
            [k] => Ok((Ref::Existing(k.id.clone()), k.ty.clone(), k.name.clone())),
            [] => Err(format!(
                "`{end}` is not a key in this proposal or the id of an existing element"
            )),
            _ => Err(format!(
                "`{end}` names more than one existing element; use its id"
            )),
        }
    };

    let mut seen = HashSet::new();
    for (i, r) in input["relationships"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let ty_name = str_of(r, "type");
        let what = format!("relationship {} ({ty_name})", i + 1);
        let Some(ty) = relation_type(registry, &ty_name) else {
            problems.push(format!(
                "{what}: `{ty_name}` is not an ArchiMate relationship type"
            ));
            continue;
        };
        let (source, target) = match (resolve(&str_of(r, "source")), resolve(&str_of(r, "target")))
        {
            (Ok(s), Ok(t)) => (s, t),
            (Err(e), _) | (_, Err(e)) => {
                problems.push(format!("{what}: {e}"));
                continue;
            }
        };
        let allowed = registry.allowed_relations(&source.1, &target.1);
        if !allowed.contains(&ty) {
            let mut hint: Vec<&str> = allowed.iter().map(|t| t.local_name()).collect();
            hint.sort_unstable();
            problems.push(format!(
                "{what}: ArchiMate does not allow {} from {} \"{}\" to {} \"{}\"; allowed in that direction: {}",
                ty.local_name(),
                source.1.local_name(),
                source.2,
                target.1.local_name(),
                target.2,
                if hint.is_empty() { "none".to_string() } else { hint.join(", ") }
            ));
            continue;
        }
        if !seen.insert((ty.clone(), source.0.clone(), target.0.clone())) {
            continue;
        }
        draft.relationships.push(NewRelation {
            ty,
            source: source.0,
            target: target.0,
            name: str_of(r, "name"),
        });
    }
    (draft, problems)
}

/// Ask the provider to draft `request` as a change to `view`.
pub fn draft(
    provider: &dyn ChatProvider,
    config: &ProviderConfig,
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    request: &str,
) -> Result<Draft, DraftError> {
    prepare(config, model, actor, view, request)?.run(provider)
}

/// Everything a draft request needs, taken from the model up front so it
/// can run on another thread while the app stays responsive.
#[derive(Clone, Debug)]
pub struct Drafter {
    registry: Arc<Registry>,
    known: Vec<Known>,
    request: ChatRequest,
}

/// Gather the context for drafting `request` on `view`.
pub fn prepare(
    config: &ProviderConfig,
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    request: &str,
) -> Result<Drafter, DraftError> {
    may_send(config, &[])?;
    let known = known_elements(model, actor, view, config);
    let request = ChatRequest {
        system: SYSTEM.into(),
        messages: vec![Message::user(format!(
            "{}\nThe change to draft:\n{}",
            context_text(model, actor, view, &known),
            request.trim()
        ))],
        tools: vec![tool_spec(model.registry())],
        max_tokens: MAX_TOKENS,
    };
    Ok(Drafter {
        registry: model.shared_registry(),
        known,
        request,
    })
}

impl Drafter {
    /// Talk to the provider until there is a checked draft.
    pub fn run(&self, provider: &dyn ChatProvider) -> Result<Draft, DraftError> {
        let registry = &*self.registry;
        let known = &self.known;
        let mut req = self.request.clone();
        for round in 0..=MAX_REPAIRS {
            let resp = provider.send(&req)?;
            match resp.stop {
                StopReason::Refusal => return Err(DraftError::Refused),
                StopReason::MaxTokens => return Err(DraftError::Truncated),
                _ => {}
            }
            let calls: Vec<(&String, &Json)> = resp
                .content
                .iter()
                .filter_map(|p| match p {
                    Part::ToolCall { id, name, input } if name == TOOL => Some((id, input)),
                    _ => None,
                })
                .collect();
            let Some(&(call_id, input)) = calls.first() else {
                let text = resp.text().trim().to_string();
                return Err(DraftError::Answered(if text.is_empty() {
                    "the model proposed nothing".into()
                } else {
                    text
                }));
            };
            let (mut d, problems) = check(registry, known, input);
            if problems.is_empty() || round == MAX_REPAIRS {
                if d.is_empty() {
                    return Err(DraftError::Invalid(problems));
                }
                d.dropped = problems;
                return Ok(d);
            }
            let mut results = vec![Part::ToolResult {
                call_id: call_id.clone(),
                content: format!(
                    "The proposal has problems:\n- {}\nCall {TOOL} again with the whole corrected proposal.",
                    problems.join("\n- ")
                ),
                is_error: true,
            }];
            // Every tool call needs a result, even ones that are not read.
            for p in &resp.content {
                if let Part::ToolCall { id, .. } = p {
                    if id != call_id {
                        results.push(Part::ToolResult {
                            call_id: id.clone(),
                            content: "Only the first proposal is read.".into(),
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
        unreachable!("the last round always returns")
    }
}

/// What adding a draft to a view takes, and what it adds.
#[derive(Debug)]
pub struct Preview {
    /// One edit: apply with [`motif_edit::Document::apply`].
    pub commands: Vec<Command>,
    /// The new elements, by draft key.
    pub elements: Vec<(String, ObjectId)>,
    /// New relationships (existing ones that are only drawn are not listed).
    pub relationships: Vec<ObjectId>,
    /// Shapes and lines the draft adds to the view, to show it ghosted.
    pub shapes: Vec<ObjectId>,
    pub lines: Vec<ObjectId>,
}

const GAP_X: f64 = 40.0;
const GAP_Y: f64 = 45.0;
const MARGIN: f64 = 40.0;
/// A layer's row wraps after this many shapes.
pub const ROW_MAX: usize = 8;

/// The model side of adding a draft: the concepts it creates, and the
/// concept behind each of its ends and relationships.
#[derive(Debug)]
pub struct Plan {
    /// `Create` commands for the new elements and relationships.
    pub commands: Vec<Command>,
    /// Each end in the draft: its concept and type.
    pub ids: HashMap<Ref, (ObjectId, TypeRef)>,
    /// The new elements, by draft key.
    pub elements: Vec<(String, ObjectId)>,
    /// New relationships (an identical existing one is reused, not listed).
    pub relationships: Vec<ObjectId>,
    /// The relationship concept for each of the draft's relationships, in
    /// order, new or reused.
    pub relationship_of: Vec<ObjectId>,
}

/// Plan the concepts `draft` creates. An identical relationship already in
/// the model is reused.
pub fn plan(model: &Model, actor: &Actor, draft: &Draft) -> Result<Plan, DraftError> {
    let mut out = Plan {
        commands: vec![],
        ids: HashMap::new(),
        elements: vec![],
        relationships: vec![],
        relationship_of: vec![],
    };
    for e in &draft.elements {
        let mut c = Concept::element(e.ty.clone(), e.name.clone());
        c.documentation = e.documentation.clone();
        out.ids
            .insert(Ref::New(e.key.clone()), (c.id.clone(), e.ty.clone()));
        out.elements.push((e.key.clone(), c.id.clone()));
        out.commands.push(Command::Create(Box::new(c)));
    }
    for r in draft
        .relationships
        .iter()
        .flat_map(|r| [&r.source, &r.target])
    {
        if let Ref::Existing(id) = r {
            let ty = model.get(actor, id)?.ty.clone();
            out.ids.insert(r.clone(), (id.clone(), ty));
        }
    }
    let mut made: HashMap<(TypeRef, ObjectId, ObjectId), ObjectId> = HashMap::new();
    for r in &draft.relationships {
        let (s, _) = &out.ids[&r.source];
        let (t, _) = &out.ids[&r.target];
        let key = (r.ty.clone(), s.clone(), t.clone());
        let existing = made.get(&key).cloned().or_else(|| {
            model
                .relationships_of(s)
                .find(|c| {
                    c.ty == r.ty
                        && c.endpoints
                            .as_ref()
                            .is_some_and(|e| &e.source == s && &e.target == t)
                })
                .map(|c| c.id.clone())
        });
        let rel = match existing {
            Some(id) => id,
            None => {
                let mut c = Concept::relationship(r.ty.clone(), s.clone(), t.clone());
                c.name = r.name.clone();
                let id = c.id.clone();
                out.relationships.push(id.clone());
                out.commands.push(Command::Create(Box::new(c)));
                made.insert(key, id.clone());
                id
            }
        };
        out.relationship_of.push(rel);
    }
    Ok(out)
}

/// Draw part of a planned draft on `v`: the elements in `elements` (and
/// any end of a drawn relationship the view lacks) below the view's
/// content, one row per ArchiMate layer, and the draft's relationships
/// whose ends are both on the view. With `elements` empty, the whole draft
/// is drawn. Returns the shapes and lines added.
pub fn place(
    registry: &Registry,
    v: &mut View,
    plan: &Plan,
    draft: &Draft,
    elements: &[ObjectId],
) -> Result<(Vec<ObjectId>, Vec<ObjectId>), DraftError> {
    let whole = elements.is_empty();
    let wanted: HashSet<&ObjectId> = elements.iter().collect();
    let mut shapes = vec![];
    let mut lines = vec![];

    // Where each element is shown already.
    let mut shape_of: HashMap<ObjectId, ObjectId> = HashMap::new();
    for o in v.objects() {
        if let Some(c) = &o.concept {
            shape_of.entry(c.clone()).or_insert_with(|| o.id.clone());
        }
    }

    // What needs a shape: in draft order, one row per layer.
    let mut todo: Vec<(ObjectId, TypeRef)> = draft
        .elements
        .iter()
        .map(|e| plan.ids[&Ref::New(e.key.clone())].clone())
        .filter(|(id, _)| whole || wanted.contains(id))
        .collect();
    if whole {
        for r in &draft.relationships {
            for end in [&r.source, &r.target] {
                let (id, ty) = &plan.ids[end];
                if !shape_of.contains_key(id) && !todo.iter().any(|(t, _)| t == id) {
                    todo.push((id.clone(), ty.clone()));
                }
            }
        }
    }
    todo.retain(|(id, _)| !shape_of.contains_key(id));
    let (left, bottom) = extent(v);
    let order: Vec<&str> = palette::element_types(registry)
        .iter()
        .map(|g| g.name)
        .collect();
    let mut rows: Vec<(usize, Vec<ObjectId>)> = vec![];
    for (id, ty) in todo {
        let layer = palette::layer_of(registry, &ty);
        let rank = order
            .iter()
            .position(|n| *n == layer)
            .unwrap_or(order.len());
        match rows.iter_mut().find(|(r, _)| *r == rank) {
            Some((_, ids)) => ids.push(id),
            None => rows.push((rank, vec![id])),
        }
    }
    rows.sort_by_key(|(r, _)| *r);
    let mut rows = split_rows(rows, plan, draft);
    order_rows(&mut rows, plan, draft);
    let (w, h) = view::DEFAULT_SIZE;
    let top = if bottom > 0.0 {
        bottom + MARGIN * 1.5
    } else {
        MARGIN
    };
    // Rows are centred on the widest one.
    let widest = rows
        .iter()
        .map(|(_, r)| r.len().min(ROW_MAX))
        .max()
        .unwrap_or(0);
    let mut row = 0;
    for (_, elements) in &rows {
        for chunk in elements.chunks(ROW_MAX) {
            let indent = (widest - chunk.len()) as f64 * (w as f64 + GAP_X) / 2.0;
            for (col, id) in chunk.iter().enumerate() {
                let at = Point {
                    x: left + indent + col as f64 * (w as f64 + GAP_X),
                    y: top + row as f64 * (h as f64 + GAP_Y),
                };
                let shape = view::put_shape(v, id, at, (w, h), None)?;
                shape_of.insert(id.clone(), shape.clone());
                shapes.push(shape);
            }
            row += 1;
        }
    }

    let mut drawn: HashSet<ObjectId> = v
        .connections()
        .iter()
        .filter_map(|c| c.relationship.clone())
        .collect();
    for (r, rel) in draft.relationships.iter().zip(&plan.relationship_of) {
        let (s, _) = &plan.ids[&r.source];
        let (t, _) = &plan.ids[&r.target];
        let (Some(ss), Some(ts)) = (shape_of.get(s), shape_of.get(t)) else {
            continue;
        };
        if !drawn.insert(rel.clone()) {
            continue;
        }
        lines.push(view::put_line(v, ss, ts, rel)?);
    }
    Ok((shapes, lines))
}

/// Split a layer's row where its elements relate to each other, so those
/// lines run between rows instead of through the boxes beside them: what a
/// relationship points to sits above where it starts (a served component
/// above the one serving it).
fn split_rows(
    rows: Vec<(usize, Vec<ObjectId>)>,
    plan: &Plan,
    draft: &Draft,
) -> Vec<(usize, Vec<ObjectId>)> {
    let edges: Vec<(&ObjectId, &ObjectId)> = draft
        .relationships
        .iter()
        .filter_map(|r| Some((&plan.ids.get(&r.source)?.0, &plan.ids.get(&r.target)?.0)))
        .collect();
    let mut out = vec![];
    for (rank, ids) in rows {
        let mut level: HashMap<&ObjectId, usize> = ids.iter().map(|i| (i, 0)).collect();
        // Longest path, bounded so cycles end.
        for _ in 0..ids.len() {
            let mut changed = false;
            for (s, t) in &edges {
                if let (Some(&ls), Some(&lt)) = (level.get(s), level.get(t)) {
                    if lt < ls + 1 && ls + 1 < ids.len() {
                        level.insert(t, ls + 1);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let top = level.values().copied().max().unwrap_or(0);
        for l in (0..=top).rev() {
            let sub: Vec<ObjectId> = ids.iter().filter(|i| level[i] == l).cloned().collect();
            if !sub.is_empty() {
                out.push((rank, sub));
            }
        }
    }
    out
}

/// Order each row so connected elements sit near each other and lines
/// cross less: a few sweeps of the barycentre heuristic, each element moved
/// towards the mean position of its neighbours in other rows.
fn order_rows(rows: &mut [(usize, Vec<ObjectId>)], plan: &Plan, draft: &Draft) {
    let mut links: HashMap<&ObjectId, Vec<&ObjectId>> = HashMap::new();
    for r in &draft.relationships {
        let (Some((s, _)), Some((t, _))) = (plan.ids.get(&r.source), plan.ids.get(&r.target))
        else {
            continue;
        };
        links.entry(s).or_default().push(t);
        links.entry(t).or_default().push(s);
    }
    let n = rows.len();
    for sweep in 0..6 {
        // Where everything is now, as a fraction across its row.
        let mut at: HashMap<ObjectId, f64> = HashMap::new();
        for (_, ids) in rows.iter() {
            let len = ids.len().max(1) as f64;
            for (i, id) in ids.iter().enumerate() {
                at.insert(id.clone(), (i as f64 + 0.5) / len);
            }
        }
        let order: Vec<usize> = if sweep % 2 == 0 {
            (0..n).collect()
        } else {
            (0..n).rev().collect()
        };
        for ri in order {
            let ids = &mut rows[ri].1;
            let mut keyed: Vec<(f64, usize, ObjectId)> = ids
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    let own = (i as f64 + 0.5) / ids.len().max(1) as f64;
                    let ns: Vec<f64> = links
                        .get(id)
                        .map(|v| {
                            v.iter()
                                .filter(|o| !ids.contains(o))
                                .filter_map(|o| at.get(*o).copied())
                                .collect()
                        })
                        .unwrap_or_default();
                    let key = if ns.is_empty() {
                        own
                    } else {
                        ns.iter().sum::<f64>() / ns.len() as f64
                    };
                    (key, i, id.clone())
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            *ids = keyed.into_iter().map(|(_, _, id)| id).collect();
            let len = ids.len().max(1) as f64;
            for (i, id) in ids.iter().enumerate() {
                at.insert(id.clone(), (i as f64 + 0.5) / len);
            }
        }
    }
}

/// The commands that add `draft` to `view`: new elements and the existing
/// ones it uses but the view lacks are placed below the view's content, one
/// row per ArchiMate layer, and every relationship is drawn.
pub fn preview(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    draft: &Draft,
) -> Result<Preview, DraftError> {
    let mut v: View = model.view(actor, view)?.clone();
    let plan = plan(model, actor, draft)?;
    let (shapes, lines) = place(model.registry(), &mut v, &plan, draft, &[])?;
    let mut commands = plan.commands;
    commands.push(Command::ReplaceView(Box::new(v)));
    Ok(Preview {
        commands,
        elements: plan.elements,
        relationships: plan.relationships,
        shapes,
        lines,
    })
}

/// The left edge and bottom of a view's content (0, 0 when empty, with the
/// left edge then at the margin).
fn extent(v: &View) -> (f64, f64) {
    let rects: Vec<(Point, f64, f64)> = v
        .children
        .iter()
        .filter_map(|o| view::shape_rect(v, &o.id))
        .collect();
    if rects.is_empty() {
        return (MARGIN, 0.0);
    }
    let left = rects.iter().map(|(p, _, _)| p.x).fold(f64::MAX, f64::min);
    let bottom = rects.iter().map(|(p, _, h)| p.y + h).fold(0.0, f64::max);
    (left.max(0.0), bottom)
}
