//! Turning a proposal into one edit, with starter views and gap findings.
//!
//! Every new element and relationship carries where it came from as
//! properties ([`SOURCE`], [`SOURCE_TEXT`], [`CONFIDENCE`]), so the source
//! passage stays one click away after the import is kept. A marked
//! document's marking becomes a security label on everything it adds.

use crate::llm::marking_label;
use crate::{Info, IngestError, Proposal};
use motif_draft::Ref;
use motif_edit::palette;
use motif_meta::{Registry, TypeRef};
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Model, ObjectId, Property};
use std::collections::{BTreeMap, HashMap};

/// Property: the document and place an item was read from.
pub const SOURCE: &str = "Source";
/// Property: the passage that states it.
pub const SOURCE_TEXT: &str = "Source text";
/// Property: how sure the import was, and how it was found.
pub const CONFIDENCE: &str = "Import confidence";

/// A layer gets its own starter view when it has at least this many new
/// elements and the import is larger than [`SPLIT_ABOVE`].
pub const LAYER_VIEW_MIN: usize = 4;
pub const SPLIT_ABOVE: usize = 12;

/// Something that looks missing around a new element.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub element: ObjectId,
    pub name: String,
    pub text: String,
}

/// One edit that adds a proposal to the model.
#[derive(Debug)]
pub struct Applied {
    /// Apply with [`motif_edit::Document::apply`]: one undo step.
    pub commands: Vec<Command>,
    /// The starter views, the overview first.
    pub views: Vec<ObjectId>,
    /// New elements by draft key.
    pub elements: Vec<(String, ObjectId)>,
    /// New relationships.
    pub relationships: Vec<ObjectId>,
    /// The concept behind each of the draft's relationships.
    pub relationship_of: Vec<ObjectId>,
    /// Shapes and lines on the starter views, to show as proposed.
    pub shapes: Vec<ObjectId>,
    pub lines: Vec<ObjectId>,
    pub gaps: Vec<Gap>,
}

fn stem(name: &str) -> &str {
    std::path::Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
}

fn provenance(doc: &str, info: &Info) -> Vec<Property> {
    let mut props: Vec<Property> = info
        .properties
        .iter()
        .map(|(k, v)| Property {
            key: k.clone(),
            value: v.clone(),
        })
        .collect();
    if let Some(first) = info.cites.first() {
        props.push(Property {
            key: SOURCE.into(),
            value: format!("{doc}, {}", first.loc),
        });
        let mut quote = first.quote.clone();
        if quote.chars().count() > 400 {
            quote = quote.chars().take(400).collect::<String>() + "\u{2026}";
        }
        props.push(Property {
            key: SOURCE_TEXT.into(),
            value: quote,
        });
        if info.cites.len() > 1 {
            let more: Vec<String> = info.cites[1..]
                .iter()
                .take(5)
                .map(|c| c.loc.to_string())
                .collect();
            props.push(Property {
                key: "Also stated at".into(),
                value: more.join("; "),
            });
        }
    }
    props.push(Property {
        key: CONFIDENCE.into(),
        value: info.summary(),
    });
    props
}

/// The commands that add `p` to the model: its elements and relationships
/// with their sources, an overview view of everything it adds, and a view
/// per layer for a larger import. Views are documented with what was
/// matched and what looks missing.
pub fn preview(model: &Model, actor: &Actor, p: &Proposal) -> Result<Applied, IngestError> {
    let registry = model.registry();
    let mut plan = motif_draft::plan(model, actor, &p.draft)?;
    let label = p.marking.as_deref().map(marking_label);

    // Sources and labels on what is created.
    let by_id: HashMap<&ObjectId, &String> = plan.elements.iter().map(|(k, id)| (id, k)).collect();
    let rel_info: HashMap<&ObjectId, &Info> =
        plan.relationship_of.iter().zip(&p.relationships).collect();
    let mut commands = vec![];
    for c in std::mem::take(&mut plan.commands) {
        let Command::Create(mut concept) = c else {
            commands.push(c);
            continue;
        };
        let info = match by_id.get(&concept.id) {
            Some(k) => p.elements.get(*k),
            None => rel_info.get(&concept.id).copied(),
        };
        if let Some(info) = info {
            concept.properties.extend(provenance(&p.source, info));
        }
        if label.is_some() {
            concept.label = label.clone();
        }
        commands.push(Command::Create(concept));
    }

    let gaps = gaps(registry, p, &plan.ids);

    // The overview, then a view per busy layer.
    let new_ids: Vec<ObjectId> = plan.elements.iter().map(|(_, id)| id.clone()).collect();
    let mut views: Vec<(String, Vec<ObjectId>)> =
        vec![(format!("Imported: {}", stem(&p.source)), vec![])];
    if new_ids.len() > SPLIT_ABOVE {
        let mut layers: BTreeMap<usize, (&str, Vec<ObjectId>)> = BTreeMap::new();
        let order: Vec<&str> = palette::element_types(registry)
            .iter()
            .map(|g| g.name)
            .collect();
        for e in &p.draft.elements {
            let layer = palette::layer_of(registry, &e.ty);
            let rank = order
                .iter()
                .position(|n| *n == layer)
                .unwrap_or(order.len());
            let id = plan.ids[&Ref::New(e.key.clone())].0.clone();
            layers.entry(rank).or_insert((layer, vec![])).1.push(id);
        }
        for (_, (layer, ids)) in layers {
            if ids.len() >= LAYER_VIEW_MIN {
                views.push((format!("Imported: {} \u{b7} {layer}", stem(&p.source)), ids));
            }
        }
    }
    let mut out = Applied {
        commands: vec![],
        views: vec![],
        elements: plan.elements.clone(),
        relationships: plan.relationships.clone(),
        relationship_of: plan.relationship_of.clone(),
        shapes: vec![],
        lines: vec![],
        gaps,
    };
    for (i, (name, only)) in views.into_iter().enumerate() {
        let (cmd, id) = motif_edit::view::new_view(&name, None);
        let Command::CreateView(mut v) = cmd else {
            unreachable!("new_view makes a view")
        };
        let v: &mut View = &mut v;
        let (shapes, lines) = motif_draft::place(registry, v, &plan, &p.draft, &only)?;
        if i == 0 {
            v.documentation = overview_text(p, &out.gaps);
        }
        v.label = label.clone();
        out.shapes.extend(shapes);
        out.lines.extend(lines);
        out.views.push(id);
        commands.push(Command::CreateView(Box::new(v.clone())));
    }
    out.commands = commands;
    Ok(out)
}

/// What the overview view's documentation says.
fn overview_text(p: &Proposal, gaps: &[Gap]) -> String {
    let mut s = format!(
        "Read from {}: {} new element{} and {} relationship{}.",
        p.source,
        p.draft.elements.len(),
        if p.draft.elements.len() == 1 { "" } else { "s" },
        p.draft.relationships.len(),
        if p.draft.relationships.len() == 1 {
            ""
        } else {
            "s"
        },
    );
    if let Some(m) = &p.marking {
        s.push_str(&format!(" The document is marked {m}."));
    }
    if !p.matched.is_empty() {
        s.push_str("\n\nMatched to elements already in the model:");
        for m in &p.matched {
            if m.name == m.existing_name {
                s.push_str(&format!("\n\u{2022} {} ({})", m.name, m.how));
            } else {
                s.push_str(&format!(
                    "\n\u{2022} {} is {} ({})",
                    m.name, m.existing_name, m.how
                ));
            }
        }
    }
    if !gaps.is_empty() {
        s.push_str("\n\nWorth checking:");
        for g in gaps {
            s.push_str(&format!("\n\u{2022} {}", g.text));
        }
    }
    if !p.notes.is_empty() {
        s.push_str("\n\nNotes:");
        for n in &p.notes {
            s.push_str(&format!("\n\u{2022} {n}"));
        }
    }
    s
}

/// What looks missing around the proposal's new elements, judged from the
/// relationships it brings: applications without an owner or anything they
/// serve, processes nothing supports, capabilities nothing realizes,
/// infrastructure that hosts nothing, and elements left unconnected.
pub fn gaps(
    registry: &Registry,
    p: &Proposal,
    ids: &HashMap<Ref, (ObjectId, TypeRef)>,
) -> Vec<Gap> {
    let is = |ty: &TypeRef, root: &str| registry.is_a(ty, &motif_archimate::t(root));
    let type_of = |r: &Ref| ids.get(r).map(|(_, t)| t.clone());
    let mut out = vec![];
    for e in &p.draft.elements {
        let me = Ref::New(e.key.clone());
        let Some((id, _)) = ids.get(&me) else {
            continue;
        };
        let rels: Vec<(&str, bool, TypeRef)> = p
            .draft
            .relationships
            .iter()
            .filter_map(|r| {
                let outgoing = r.source == me;
                if !outgoing && r.target != me {
                    return None;
                }
                let other = if outgoing { &r.target } else { &r.source };
                Some((r.ty.local_name(), outgoing, type_of(other)?))
            })
            .collect();
        let local = e.ty.local_name();
        let has = |rel: &str, outgoing: bool, root: &str| {
            rels.iter().any(|(r, o, t)| {
                (*r == rel || rel.is_empty()) && *o == outgoing && (root.is_empty() || is(t, root))
            })
        };
        let mut say = |text: String| {
            out.push(Gap {
                element: id.clone(),
                name: e.name.clone(),
                text,
            })
        };
        if rels.is_empty() {
            say(format!("{} is not connected to anything", e.name));
            continue;
        }
        match local {
            "ApplicationComponent" => {
                let owned = rels.iter().any(|(_, _, t)| {
                    is(t, "BusinessActor") || is(t, "BusinessRole") || is(t, "Stakeholder")
                });
                if !owned {
                    say(format!(
                        "{} has no owner (no business actor or role)",
                        e.name
                    ));
                }
                let serves = has("ServingRelationship", true, "")
                    || has("RealizationRelationship", true, "")
                    || has("FlowRelationship", true, "");
                if !serves {
                    say(format!("{} serves or realizes nothing", e.name));
                }
            }
            "BusinessProcess" | "BusinessFunction" => {
                if !has("ServingRelationship", false, "ApplicationElement")
                    && !has("ServingRelationship", false, "BusinessService")
                {
                    say(format!(
                        "{} has no supporting application or service",
                        e.name
                    ));
                }
                if !has("AssignmentRelationship", false, "") {
                    say(format!("nobody is assigned to {}", e.name));
                }
            }
            "Capability" => {
                if !has("RealizationRelationship", false, "")
                    && !has("ServingRelationship", false, "")
                {
                    say(format!(
                        "nothing realizes or serves the {} capability",
                        e.name
                    ));
                }
            }
            "ApplicationService" | "BusinessService" | "TechnologyService" => {
                if !has("RealizationRelationship", false, "") {
                    say(format!("nothing realizes {}", e.name));
                }
            }
            "Node" | "Device" | "SystemSoftware"
                if !has("ServingRelationship", true, "")
                    && !has("AssignmentRelationship", true, "")
                    && !has("RealizationRelationship", true, "") =>
            {
                say(format!("{} hosts or serves nothing", e.name));
            }
            _ => {}
        }
    }
    out
}
