//! Views that fill themselves from the model.
//!
//! A viewpoint with a focus type and fill rules (a C4 container view: the
//! software system's containers plus whatever uses them or they use) gives
//! the same view every time for the same model, so a view never drifts from
//! the model and nobody draws boxes by hand. Relationships between the
//! elements that are in are added when the viewpoint allows their type.

use crate::security::Actor;
use crate::{Concept, Model, ObjectId};
use motif_meta::{FillRule, TypeRef, Viewpoint};
use std::collections::BTreeSet;

/// What a self-filling view shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filled {
    /// The view's subject, drawn as the boundary when it holds children.
    pub focus: Option<ObjectId>,
    /// The container around the focus, drawn as an outer boundary.
    pub parent: Option<ObjectId>,
    /// Elements inside the focus boundary (its children), in model order.
    pub inside: Vec<ObjectId>,
    /// Elements outside it: neighbours, or everything in a landscape.
    pub outside: Vec<ObjectId>,
    /// Relationships between shown elements.
    pub relationships: Vec<ObjectId>,
}

impl Filled {
    pub fn elements(&self) -> impl Iterator<Item = &ObjectId> {
        self.focus
            .iter()
            .chain(self.parent.iter())
            .chain(self.inside.iter())
            .chain(self.outside.iter())
    }

    pub fn contains(&self, id: &ObjectId) -> bool {
        self.elements().any(|e| e == id)
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum FillError {
    #[error("the viewpoint `{0}` needs a focus element")]
    NoFocus(String),
    #[error("`{id}` is not a `{want}`")]
    WrongFocus { id: ObjectId, want: TypeRef },
}

fn is_rel(registry: &motif_meta::Registry, c: &Concept, types: &[TypeRef]) -> bool {
    types.iter().any(|t| registry.is_a(&c.ty, t))
}

/// Fill a view of `viewpoint` about `focus` from `model`.
pub fn fill(
    model: &Model,
    actor: &Actor,
    viewpoint: &Viewpoint,
    focus: Option<&ObjectId>,
) -> Result<Filled, FillError> {
    let reg = model.registry();
    let mut out = Filled::default();
    if let Some(want) = &viewpoint.focus {
        let id = focus.ok_or_else(|| FillError::NoFocus(viewpoint.id.clone()))?;
        let c = model.get(actor, id).map_err(|_| FillError::WrongFocus {
            id: id.clone(),
            want: want.clone(),
        })?;
        if !reg.is_a(&c.ty, want) {
            return Err(FillError::WrongFocus {
                id: id.clone(),
                want: want.clone(),
            });
        }
        out.focus = Some(id.clone());
    }
    let visible: Vec<&Concept> = model.visible(actor).collect();
    let allowed = |c: &Concept| reg.viewpoint_allows(viewpoint, &c.ty);
    let element = |id: &ObjectId| {
        visible
            .iter()
            .find(|c| &c.id == id && c.endpoints.is_none())
            .copied()
    };
    let mut seen: BTreeSet<ObjectId> = out.focus.iter().cloned().collect();
    // The set later rules start from.
    let mut frontier: Vec<ObjectId> = out.focus.iter().cloned().collect();
    for rule in &viewpoint.fill {
        match rule {
            FillRule::All { types } => {
                for c in visible.iter().filter(|c| c.endpoints.is_none()) {
                    if types.iter().any(|t| reg.is_a(&c.ty, t)) && seen.insert(c.id.clone()) {
                        out.outside.push(c.id.clone());
                        frontier.push(c.id.clone());
                    }
                }
            }
            FillRule::Children { relations, depth } => {
                let mut level: Vec<ObjectId> = frontier.clone();
                for _ in 0..*depth {
                    let mut next = vec![];
                    for r in visible.iter().filter(|r| is_rel(reg, r, relations)) {
                        let e = r.endpoints.as_ref().unwrap();
                        if !level.contains(&e.source) {
                            continue;
                        }
                        if let Some(c) = element(&e.target) {
                            if allowed(c) && seen.insert(c.id.clone()) {
                                out.inside.push(c.id.clone());
                                next.push(c.id.clone());
                            }
                        }
                    }
                    if next.is_empty() {
                        break;
                    }
                    frontier.extend(next.iter().cloned());
                    level = next;
                }
            }
            FillRule::Neighbours { relations } => {
                let from: Vec<ObjectId> = frontier.clone();
                for r in visible.iter().filter(|r| is_rel(reg, r, relations)) {
                    let e = r.endpoints.as_ref().unwrap();
                    let other = if from.contains(&e.source) {
                        &e.target
                    } else if from.contains(&e.target) {
                        &e.source
                    } else {
                        continue;
                    };
                    if let Some(c) = element(other) {
                        if allowed(c) && seen.insert(c.id.clone()) {
                            out.outside.push(c.id.clone());
                        }
                    }
                }
            }
            FillRule::Parent { relations } => {
                let Some(f) = &out.focus else { continue };
                let p = visible.iter().find(|r| {
                    is_rel(reg, r, relations)
                        && r.endpoints.as_ref().is_some_and(|e| &e.target == f)
                });
                if let Some(p) = p {
                    let id = p.endpoints.as_ref().unwrap().source.clone();
                    if seen.insert(id.clone()) {
                        out.parent = Some(id);
                    }
                }
            }
        }
    }
    // A neighbour that is inside the parent but not the focus is still a
    // neighbour; nothing more to do. Now the relationships between shown
    // elements, skipping the ones the boundaries already show (nesting).
    let nesting: Vec<TypeRef> = viewpoint
        .fill
        .iter()
        .flat_map(|r| match r {
            FillRule::Children { relations, .. } | FillRule::Parent { relations } => {
                relations.clone()
            }
            _ => vec![],
        })
        .collect();
    for r in visible.iter().filter(|r| r.endpoints.is_some()) {
        let e = r.endpoints.as_ref().unwrap();
        if seen.contains(&e.source)
            && seen.contains(&e.target)
            && allowed(r)
            && !is_rel(reg, r, &nesting)
        {
            out.relationships.push(r.id.clone());
        }
    }
    Ok(out)
}
