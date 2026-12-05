//! Nesting means something. When one element's shape sits inside
//! another's, the model should say how they relate, as in Archi: putting a
//! child into a parent offers the relationships ArchiMate allows for
//! nesting (composition, aggregation, access, assignment, realisation and
//! specialisation, Archi's defaults in Archi's order), and the line for
//! that relationship is hidden while the child stays inside, because the
//! nesting already shows it.
//!
//! See Archi's `CreateNestedArchimateConnectionsWithDialogCommand` and
//! `DiagramModelUtils.shouldBeHiddenConnection`.

use crate::view::{connect, put_line};
use crate::EditError;
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::view::{View, ViewObject};
use motif_model::{Command, Concept, Model, ObjectId};
use std::collections::HashMap;

/// The relationship types nesting can stand for, in the order offered.
pub const NESTING_TYPES: [&str; 6] = [
    "CompositionRelationship",
    "AggregationRelationship",
    "AccessRelationship",
    "AssignmentRelationship",
    "RealizationRelationship",
    "SpecializationRelationship",
];

/// One element's shape directly inside another element's shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Nested {
    pub parent_shape: ObjectId,
    pub child_shape: ObjectId,
    pub parent: ObjectId,
    pub child: ObjectId,
}

/// How a nested pair is related in the model.
#[derive(Clone, Debug, PartialEq)]
pub enum Tie {
    /// A relationship joins them (the first found, nesting types first).
    Related(ObjectId),
    /// Nothing joins them; these nesting relationships are allowed.
    Unrelated(Vec<TypeRef>),
    /// Nothing joins them and ArchiMate allows no nesting relationship.
    Unrelatable,
}

fn nesting_types() -> Vec<TypeRef> {
    NESTING_TYPES
        .iter()
        .map(|t| motif_archimate::t(t))
        .collect()
}

fn is_junction(c: &Concept) -> bool {
    c.ty.local_name() == "Junction"
}

/// Every element shape on the view directly inside another element shape
/// (not counting plain groups and notes, which hold shapes without
/// meaning anything).
pub fn nested(model: &Model, actor: &Actor, v: &View) -> Vec<Nested> {
    let element = |o: &ViewObject| {
        let id = o.concept.as_ref()?;
        let c = model.get(actor, id).ok()?;
        (c.endpoints.is_none() && !is_junction(c)).then(|| id.clone())
    };
    fn walk(
        objs: &[ViewObject],
        parent: Option<(&ObjectId, ObjectId)>,
        element: &dyn Fn(&ViewObject) -> Option<ObjectId>,
        out: &mut Vec<Nested>,
    ) {
        for o in objs {
            let me = element(o);
            if let (Some((ps, pe)), Some(ce)) = (&parent, &me) {
                out.push(Nested {
                    parent_shape: (*ps).clone(),
                    child_shape: o.id.clone(),
                    parent: pe.clone(),
                    child: ce.clone(),
                });
            }
            // Only an element's own children count, as in Archi: a shape
            // inside a plain group inside an element is not nested in it.
            walk(&o.children, me.map(|e| (&o.id, e)), element, out);
        }
    }
    let mut out = vec![];
    walk(&v.children, None, &element, &mut out);
    out
}

/// How `parent` and `child` are related: any relationship between them in
/// either direction explains the nesting, nesting types first.
pub fn tie(model: &Model, actor: &Actor, parent: &ObjectId, child: &ObjectId) -> Tie {
    let types = nesting_types();
    let mut joining: Vec<&Concept> = model
        .relationships_of(parent)
        .filter(|r| model.get(actor, &r.id).is_ok())
        .filter(|r| {
            r.endpoints.as_ref().is_some_and(|e| {
                (&e.source == parent && &e.target == child)
                    || (&e.source == child && &e.target == parent)
            })
        })
        .collect();
    joining.sort_by_key(|r| {
        (
            types.iter().position(|t| t == &r.ty).unwrap_or(usize::MAX),
            r.id.clone(),
        )
    });
    if let Some(r) = joining.first() {
        return Tie::Related(r.id.clone());
    }
    let choices = choices(model, actor, parent, child);
    if choices.is_empty() {
        Tie::Unrelatable
    } else {
        Tie::Unrelated(choices)
    }
}

/// The nesting relationships ArchiMate allows from `parent` to `child`.
pub fn choices(model: &Model, actor: &Actor, parent: &ObjectId, child: &ObjectId) -> Vec<TypeRef> {
    let (Ok(p), Ok(c)) = (model.get(actor, parent), model.get(actor, child)) else {
        return vec![];
    };
    if is_junction(p) || is_junction(c) {
        return vec![];
    }
    let allowed = model.registry().allowed_relations(&p.ty, &c.ty);
    nesting_types()
        .into_iter()
        .filter(|t| allowed.contains(t))
        .collect()
}

/// The nested pairs on a view that nothing in the model relates, with the
/// relationship to suggest for each (the first allowed, in Archi's order).
pub fn unrelated(model: &Model, actor: &Actor, v: &View) -> Vec<(Nested, TypeRef)> {
    nested(model, actor, v)
        .into_iter()
        .filter_map(|n| match tie(model, actor, &n.parent, &n.child) {
            Tie::Unrelated(c) => c.into_iter().next().map(|t| (n, t)),
            _ => None,
        })
        .collect()
}

/// Relate nested pairs on a view, each by the type given: the relationship
/// is created (or an undrawn one of that type reused) and drawn as a line,
/// which stays hidden while the child is inside. One undo step.
pub fn relate(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    pairs: &[(Nested, TypeRef)],
) -> Result<Vec<Command>, EditError> {
    if pairs.is_empty() {
        return Ok(vec![]);
    }
    let mut creates = vec![];
    let mut made_here: HashMap<(ObjectId, ObjectId, TypeRef), ObjectId> = HashMap::new();
    let mut v = model.view(actor, view)?.clone();
    for (n, ty) in pairs {
        let key = (n.parent.clone(), n.child.clone(), ty.clone());
        let relationship = match made_here.get(&key) {
            // The same two elements nested twice on the view share one.
            Some(id) => id.clone(),
            None => {
                // Checked against the metamodel, as drawing a line is.
                let made = connect(model, actor, view, &n.parent_shape, &n.child_shape, ty)?;
                creates.extend(
                    made.commands
                        .into_iter()
                        .filter(|c| matches!(c, Command::Create(_))),
                );
                made_here.insert(key, made.relationship.clone());
                made.relationship
            }
        };
        put_line(&mut v, &n.parent_shape, &n.child_shape, &relationship)?;
    }
    creates.push(Command::ReplaceView(Box::new(v)));
    Ok(creates)
}

/// Whether a line from `a` to `b` joins a shape and a shape directly
/// inside it, so the nesting already shows it and the line is hidden.
pub fn line_is_nesting(v: &View, a: &ObjectId, b: &ObjectId) -> bool {
    fn holds(objs: &[ViewObject], outer: &ObjectId, inner: &ObjectId) -> bool {
        objs.iter().any(|o| {
            (&o.id == outer && o.children.iter().any(|c| &c.id == inner))
                || holds(&o.children, outer, inner)
        })
    }
    holds(&v.children, a, b) || holds(&v.children, b, a)
}
