//! Handing work on: a roadmap work package starts its own HLD.
//!
//! The HLD is a model of its own, beside the one that holds the roadmap.
//! It starts from the work package, the capabilities it builds and the
//! goals they serve, carried over with the same ids, types and properties,
//! so both models name the same things. Each carried element records the
//! model it came from (`motif:ref`); the work package records its HLD
//! (`motif:hld`), and the HLD records its parent (`motif:parent`,
//! `motif:parent-work`). Paths are relative to the model's own folder.

use crate::design::{self, prop, set_prop, with_prop};
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, ModelError, ObjectId};
use std::collections::BTreeSet;

/// On a work package: the folder of the HLD it started.
pub const HLD: &str = "motif:hld";
/// On an HLD model: the folder of the model it was started from.
pub const PARENT: &str = "motif:parent";
/// On an HLD model: the id of the work package it delivers.
pub const PARENT_WORK: &str = "motif:parent-work";
/// On a carried element: the folder of the model it came from.
pub const REF: &str = "motif:ref";

fn is(c: &Concept, local: &str) -> bool {
    c.ty.local_name() == local
}

/// The elements related to `id` (either way), with the relationship.
fn near<'a>(model: &'a Model, actor: &Actor, id: &'a ObjectId) -> Vec<(&'a Concept, &'a Concept)> {
    model
        .relationships_of(id)
        .filter_map(|r| {
            let e = r.endpoints.as_ref()?;
            let other = if &e.source == id {
                &e.target
            } else {
                &e.source
            };
            let o = model.get(actor, other).ok()?;
            o.endpoints.is_none().then_some((r, o))
        })
        .collect()
}

/// What a work package hands to its HLD: the package, the capabilities
/// and plateau it realises, and the goals those serve (directly, or
/// through the courses of action its capabilities realise).
#[derive(Clone, Debug, PartialEq)]
pub struct Handoff {
    pub work: ObjectId,
    pub capabilities: Vec<ObjectId>,
    pub plateau: Option<ObjectId>,
    pub goals: Vec<ObjectId>,
}

pub fn handoff(model: &Model, actor: &Actor, work: &ObjectId) -> Handoff {
    let mut capabilities = vec![];
    let mut goals = vec![];
    let mut plateau = None;
    let push = |v: &mut Vec<ObjectId>, id: &ObjectId| {
        if !v.contains(id) {
            v.push(id.clone());
        }
    };
    for (_, o) in near(model, actor, work) {
        if is(o, "Capability") {
            push(&mut capabilities, &o.id);
        } else if is(o, "Goal") || is(o, "Outcome") {
            push(&mut goals, &o.id);
        } else if is(o, "Plateau") && plateau.is_none() {
            plateau = Some(o.id.clone());
        }
    }
    for cap in capabilities.clone() {
        for (_, o) in near(model, actor, &cap) {
            if is(o, "Goal") || is(o, "Outcome") {
                push(&mut goals, &o.id);
            }
            if is(o, "CourseOfAction") {
                for (_, g) in near(model, actor, &o.id) {
                    if is(g, "Goal") || is(g, "Outcome") {
                        push(&mut goals, &g.id);
                    }
                }
            }
        }
    }
    Handoff {
        work: work.clone(),
        capabilities,
        plateau,
        goals,
    }
}

/// A short folder name for an HLD: "claims-tom-claim-portal-pilot".
pub fn folder_name(parent: &str, work: &str) -> String {
    let slug = |s: &str| {
        let mut out = String::new();
        for ch in s.chars() {
            if ch.is_ascii_alphanumeric() {
                out.push(ch.to_ascii_lowercase());
            } else if !out.ends_with('-') && !out.is_empty() {
                out.push('-');
            }
        }
        out.trim_end_matches('-').to_string()
    };
    let p = slug(parent);
    let w = slug(work);
    match (p.is_empty(), w.is_empty()) {
        (true, _) => format!("{w}-hld"),
        (false, true) => p,
        (false, false) => format!("{p}-{w}"),
    }
}

/// A new model holding an HLD for `work`, started from what the roadmap
/// already says about it. `parent_path` is where the HLD will find the
/// parent model, relative to its own folder.
pub fn start_hld(
    parent: &Model,
    actor: &Actor,
    work: &ObjectId,
    parent_path: &str,
) -> Result<Model, ModelError> {
    let pack = crate::pack::scope_pack("hld").expect("built-in HLD scope");
    let w = parent.get(actor, work)?.clone();
    let h = handoff(parent, actor, work);
    let parent_name = parent.meta().name.clone();
    let mut model = Model::new(parent.shared_registry());
    let brief = if w.documentation.trim().is_empty() {
        format!("Deliver {} for {parent_name}.", w.name)
    } else {
        w.documentation.clone()
    };
    let triggers = vec!["brown".to_string()];
    let mut start = design::start(&model, actor, &pack, &w.name, &brief, &triggers);
    if let Some(Command::SetMeta(meta)) = start.first_mut() {
        meta.properties = with_prop(&meta.properties, PARENT, parent_path);
        meta.properties = with_prop(&meta.properties, PARENT_WORK, &work.0);
    }
    model.apply(actor, start)?;

    // Carry the elements over with their ids, types and properties.
    let carried: Vec<ObjectId> = std::iter::once(work.clone())
        .chain(h.capabilities.iter().cloned())
        .chain(h.goals.iter().cloned())
        .collect();
    let mut commands = vec![];
    for id in &carried {
        let mut c = parent.get(actor, id)?.clone();
        c.properties = with_prop(&c.properties, REF, parent_path);
        c.properties = with_prop(&c.properties, HLD, "");
        commands.push(Command::Create(Box::new(c)));
    }
    // And the relationships between them, as they are.
    let set: BTreeSet<&ObjectId> = carried.iter().collect();
    let mut rels = vec![];
    for id in &carried {
        for r in parent.relationships_of(id) {
            let Some(e) = r.endpoints.as_ref() else {
                continue;
            };
            if set.contains(&e.source) && set.contains(&e.target) && !rels.contains(&r.id) {
                rels.push(r.id.clone());
                commands.push(Command::Create(Box::new(r.clone())));
            }
        }
    }
    model.apply(actor, commands)?;
    // The lead-in names where it came from; the work, its capabilities and
    // the goals they serve go to the operational context.
    let names = |ids: &[ObjectId]| -> Vec<String> {
        ids.iter()
            .filter_map(|id| parent.get(actor, id).ok().map(|c| c.name.clone()))
            .collect()
    };
    let caps = names(&h.capabilities);
    let plateau = h
        .plateau
        .as_ref()
        .and_then(|p| parent.get(actor, p).ok())
        .map(|p| format!(", landing in {}", p.name))
        .unwrap_or_default();
    let mut purpose = format!(
        "This design delivers {}, from the {parent_name} roadmap{plateau}.",
        w.name
    );
    if !caps.is_empty() {
        purpose.push_str(&format!(" It builds {}.", join(&caps)));
    }
    purpose.push_str(" What problem does it solve, and for whom?");
    let mut views = vec![];
    for (section, ids, prose) in [
        ("method", vec![], purpose),
        (
            "context",
            std::iter::once(work.clone())
                .chain(h.capabilities.iter().cloned())
                .chain(h.goals.iter().cloned())
                .collect::<Vec<_>>(),
            String::new(),
        ),
    ] {
        let Some(v) = design::section_view(&model, actor, section) else {
            continue;
        };
        let mut v = v.clone();
        v.documentation = prose;
        let mut shapes = vec![];
        for (i, id) in ids.iter().enumerate() {
            let at = motif_edit::view::Point {
                x: 40.0 + (i % 4) as f64 * 180.0,
                y: 40.0 + (i / 4) as f64 * 120.0,
            };
            let s =
                motif_edit::view::put_shape(&mut v, id, at, motif_edit::view::DEFAULT_SIZE, None)
                    .map_err(|e| ModelError::InvalidView {
                    view: v.id.clone(),
                    reason: e.to_string(),
                })?;
            shapes.push((id.clone(), s));
        }
        for r in &rels {
            let c = model.get(actor, r)?;
            let e = c.endpoints.as_ref().expect("relationship");
            let find = |x: &ObjectId| shapes.iter().find(|(id, _)| id == x).map(|(_, s)| s);
            if let (Some(s), Some(t)) = (find(&e.source), find(&e.target)) {
                motif_edit::view::put_line(&mut v, s, t, r).map_err(|e| {
                    ModelError::InvalidView {
                        view: v.id.clone(),
                        reason: e.to_string(),
                    }
                })?;
            }
        }
        views.push(Command::ReplaceView(Box::new(v)));
    }
    model.apply(actor, views)?;
    model.clear_history();
    Ok(model)
}

fn join(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Record on the work package where its HLD is, relative to the parent
/// model's folder.
pub fn link_work(work: &Concept, hld_path: &str) -> Command {
    set_prop(work, HLD, hld_path)
}

/// Where the work package's HLD is, if it has one.
pub fn hld_of(c: &Concept) -> Option<&str> {
    prop(&c.properties, HLD)
}

/// The parent an HLD was started from: (folder, work package id).
pub fn parent_of(model: &Model) -> Option<(String, ObjectId)> {
    let p = &model.meta().properties;
    Some((
        prop(p, PARENT)?.to_string(),
        ObjectId::from(prop(p, PARENT_WORK)?.to_string()),
    ))
}
