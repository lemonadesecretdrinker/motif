//! Read-only questions about a model, for reports, agents and the app.
//!
//! Every answer passes through the policy decision point for the asking
//! actor: an object the actor may not read is never returned, counted or
//! hinted at. Agents get model content only through this facade, so the
//! same label rules apply to them as to people.

use crate::security::Actor;
use crate::view::View;
use crate::{Concept, Model, ObjectId};
use motif_meta::TypeRef;

/// A view of a model as one actor may see it.
#[derive(Clone, Copy)]
pub struct Query<'m> {
    model: &'m Model,
    actor: &'m Actor,
}

impl<'m> Query<'m> {
    pub fn new(model: &'m Model, actor: &'m Actor) -> Self {
        Query { model, actor }
    }

    pub fn actor(&self) -> &'m Actor {
        self.actor
    }

    pub fn concept(&self, id: &ObjectId) -> Option<&'m Concept> {
        self.model.get(self.actor, id).ok()
    }

    pub fn view(&self, id: &ObjectId) -> Option<&'m View> {
        self.model.view(self.actor, id).ok()
    }

    pub fn concepts(&self) -> impl Iterator<Item = &'m Concept> + 'm {
        self.model.visible(self.actor)
    }

    pub fn elements(&self) -> impl Iterator<Item = &'m Concept> + 'm {
        self.concepts().filter(|c| c.endpoints.is_none())
    }

    pub fn relationships(&self) -> impl Iterator<Item = &'m Concept> + 'm {
        self.concepts().filter(|c| c.endpoints.is_some())
    }

    pub fn views(&self) -> impl Iterator<Item = &'m View> + 'm {
        self.model.visible_views(self.actor)
    }

    /// Concepts of a type or any of its subtypes, e.g. every
    /// `archimate:BusinessElement`.
    pub fn of_type(&self, ty: &'m TypeRef) -> impl Iterator<Item = &'m Concept> + 'm {
        let registry = self.model.registry();
        self.concepts().filter(move |c| registry.is_a(&c.ty, ty))
    }

    /// Concepts whose name contains `text`, ignoring case.
    pub fn named(&self, text: &str) -> impl Iterator<Item = &'m Concept> + 'm {
        let needle = text.to_lowercase();
        self.concepts()
            .filter(move |c| c.name.to_lowercase().contains(&needle))
    }

    /// Readable relationships where `id` is the source.
    pub fn outgoing(&self, id: &'m ObjectId) -> impl Iterator<Item = &'m Concept> + 'm {
        self.relationships()
            .filter(move |r| r.endpoints.as_ref().is_some_and(|e| &e.source == id))
    }

    /// Readable relationships where `id` is the target.
    pub fn incoming(&self, id: &'m ObjectId) -> impl Iterator<Item = &'m Concept> + 'm {
        self.relationships()
            .filter(move |r| r.endpoints.as_ref().is_some_and(|e| &e.target == id))
    }

    /// Concepts one readable relationship away, with the relationship.
    pub fn neighbours(&self, id: &'m ObjectId) -> Vec<(&'m Concept, &'m Concept)> {
        let q = *self;
        self.relationships()
            .filter_map(move |r| {
                let e = r.endpoints.as_ref()?;
                let other = if &e.source == id {
                    &e.target
                } else if &e.target == id {
                    &e.source
                } else {
                    return None;
                };
                Some((r, q.concept(other)?))
            })
            .collect()
    }

    /// Readable views showing a concept as a shape or a line.
    pub fn views_showing(&self, id: &'m ObjectId) -> impl Iterator<Item = &'m View> + 'm {
        self.views().filter(move |v| {
            v.objects().iter().any(|o| o.concept.as_ref() == Some(id))
                || v.connections()
                    .iter()
                    .any(|c| c.relationship.as_ref() == Some(id))
        })
    }

    /// Readable elements that no readable view shows.
    pub fn unused(&self) -> Vec<&'m Concept> {
        let shown: std::collections::HashSet<&ObjectId> = self
            .views()
            .flat_map(|v| {
                let mut ids: Vec<&ObjectId> = v
                    .objects()
                    .iter()
                    .filter_map(|o| o.concept.as_ref())
                    .collect();
                ids.extend(
                    v.connections()
                        .iter()
                        .filter_map(|c| c.relationship.as_ref()),
                );
                ids
            })
            .collect();
        self.concepts().filter(|c| !shown.contains(&c.id)).collect()
    }
}

impl Model {
    /// Ask questions of the model as `actor`.
    pub fn query<'m>(&'m self, actor: &'m Actor) -> Query<'m> {
        Query::new(self, actor)
    }
}
