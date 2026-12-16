//! The typed model core. Every change goes through [`Model::apply`] as a
//! [`Command`], so metamodel rules, security policy, undo and history apply to
//! every change, whether a person, an importer or an agent makes it.
//!
//! There is no untyped state: a concept cannot exist without a concrete type
//! from a loaded metamodel package, and a relationship cannot exist unless the
//! package's rules allow it between its endpoints.

pub mod cardinality;
pub mod fill;
pub mod query;
pub mod security;
pub mod view;

use indexmap::IndexMap;
use motif_meta::{ConceptKind, MetaError, Registry, TypeRef, Value};
use security::{Action, Actor, AllowAll, Decision, PolicyDecisionPoint, SecurityLabel};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::Arc;
use view::{ModelMeta, View, ViewConnection, ViewObject};

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectId(pub String);

impl ObjectId {
    pub fn new() -> Self {
        ObjectId(format!("id-{}", uuid::Uuid::new_v4().simple()))
    }
}

impl Default for ObjectId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for ObjectId {
    fn from(s: &str) -> Self {
        ObjectId(s.to_string())
    }
}

/// A free key/value property, as in Archi. Order is significant and kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Property {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Endpoints {
    pub source: ObjectId,
    pub target: ObjectId,
}

/// An element or relationship in a model. Relationships carry endpoints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Concept {
    pub id: ObjectId,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub documentation: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoints: Option<Endpoints>,
    /// Typed attributes defined by the metamodel (e.g. `accessType`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attributes: BTreeMap<String, Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    /// Tool-specific features (Archi `<feature>`), kept so imports lose nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<Property>,
    /// A specialisation (Archi "profile") of the metamodel type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specialisation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<SecurityLabel>,
    /// Identifiers this object had in other tools (e.g. Archi ids), so
    /// re-imports update rather than duplicate.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

impl Concept {
    pub fn element(ty: TypeRef, name: impl Into<String>) -> Self {
        Concept {
            id: ObjectId::new(),
            ty,
            name: name.into(),
            documentation: String::new(),
            endpoints: None,
            attributes: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            specialisation: None,
            label: None,
            aliases: vec![],
        }
    }

    pub fn relationship(ty: TypeRef, source: ObjectId, target: ObjectId) -> Self {
        Concept {
            endpoints: Some(Endpoints { source, target }),
            ..Concept::element(ty, "")
        }
    }

    pub fn with_id(mut self, id: impl Into<ObjectId>) -> Self {
        self.id = id.into();
        self
    }
}

impl From<String> for ObjectId {
    fn from(s: String) -> Self {
        ObjectId(s)
    }
}

/// A change to the model. Commands are the unit of validation, policy, undo,
/// audit and (later) review and merge.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Add a new element or relationship.
    Create(Box<Concept>),
    Rename {
        id: ObjectId,
        name: String,
    },
    SetDocumentation {
        id: ObjectId,
        text: String,
    },
    /// Set or clear a typed attribute.
    SetAttribute {
        id: ObjectId,
        name: String,
        value: Option<Value>,
    },
    SetProperties {
        id: ObjectId,
        properties: Vec<Property>,
    },
    SetSpecialisation {
        id: ObjectId,
        specialisation: Option<String>,
    },
    SetLabel {
        id: ObjectId,
        label: Option<SecurityLabel>,
    },
    /// Change an object's type. It stays typed throughout: the new type must be
    /// concrete, of the same kind, and keep every connected relationship legal.
    Retype {
        id: ObjectId,
        ty: TypeRef,
    },
    /// Delete an object, every relationship attached to it, and the shapes
    /// and lines that show any of them.
    Delete {
        id: ObjectId,
    },
    /// Replace an existing object wholesale (used for undo).
    Replace(Box<Concept>),
    /// Add a view. Its shapes and lines must show concepts already in the model.
    CreateView(Box<View>),
    /// Replace a view wholesale: layout edits arrive this way.
    ReplaceView(Box<View>),
    /// Delete a view, and shapes on other views that link to it.
    DeleteView {
        id: ObjectId,
    },
    /// Replace the model-level details (name, purpose, folders...).
    SetMeta(Box<ModelMeta>),
    /// Add, replace or remove an image used by shapes or specialisations,
    /// keyed by a relative path such as `images/logo.png`.
    SetImage {
        path: String,
        bytes: Option<Arc<[u8]>>,
    },
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ModelError {
    #[error(transparent)]
    Meta(#[from] MetaError),
    #[error("no object with id `{0}`")]
    NotFound(ObjectId),
    #[error("an object with id `{0}` already exists")]
    DuplicateId(ObjectId),
    #[error("a relationship needs a source and a target")]
    MissingEndpoints,
    #[error("an element cannot have endpoints")]
    UnexpectedEndpoints,
    #[error("retyping `{id}` to `{ty}` would make relationship `{relationship}` illegal")]
    RetypeBreaksRelationship {
        id: ObjectId,
        ty: TypeRef,
        relationship: ObjectId,
    },
    #[error("`{0}` is a notation type and cannot be used for a concept")]
    NotationType(TypeRef),
    #[error("view `{view}`: {reason}")]
    InvalidView { view: ObjectId, reason: String },
    #[error("image path `{0}` must be relative, with no `..` or empty parts")]
    BadImagePath(String),
    #[error("denied by policy: {0}")]
    Denied(String),
    #[error("nothing to {0}")]
    NothingTo(&'static str),
}

/// One applied, atomic group of commands and how to reverse it.
#[derive(Clone, Debug)]
pub struct Transaction {
    pub actor: Actor,
    pub commands: Vec<Command>,
    inverse: Vec<Command>,
}

pub struct Model {
    registry: Arc<Registry>,
    pdp: Arc<dyn PolicyDecisionPoint>,
    concepts: IndexMap<ObjectId, Concept>,
    views: IndexMap<ObjectId, View>,
    meta: ModelMeta,
    images: BTreeMap<String, Arc<[u8]>>,
    history: Vec<Transaction>,
    redo: Vec<Transaction>,
}

impl fmt::Debug for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Model")
            .field("concepts", &self.concepts.len())
            .field("views", &self.views.len())
            .finish()
    }
}

impl Model {
    pub fn new(registry: Arc<Registry>) -> Self {
        Self::with_policy(registry, Arc::new(AllowAll))
    }

    pub fn with_policy(registry: Arc<Registry>, pdp: Arc<dyn PolicyDecisionPoint>) -> Self {
        Model {
            registry,
            pdp,
            concepts: IndexMap::new(),
            views: IndexMap::new(),
            meta: ModelMeta::default(),
            images: BTreeMap::new(),
            history: vec![],
            redo: vec![],
        }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The registry, shared, for work that outlives a borrow of the model
    /// (such as a request running on another thread).
    pub fn shared_registry(&self) -> Arc<Registry> {
        self.registry.clone()
    }

    /// Read one object, subject to policy.
    pub fn get(&self, actor: &Actor, id: &ObjectId) -> Result<&Concept, ModelError> {
        let c = self
            .concepts
            .get(id)
            .ok_or_else(|| ModelError::NotFound(id.clone()))?;
        self.authorise(actor, Action::Read, c.label.as_ref())?;
        Ok(c)
    }

    /// Every object the actor may read, in insertion order.
    pub fn visible<'a>(&'a self, actor: &'a Actor) -> impl Iterator<Item = &'a Concept> + 'a {
        self.concepts.values().filter(move |c| {
            self.pdp.decide(actor, Action::Read, c.label.as_ref()) == Decision::Permit
        })
    }

    /// Read one view, subject to policy.
    pub fn view(&self, actor: &Actor, id: &ObjectId) -> Result<&View, ModelError> {
        let v = self
            .views
            .get(id)
            .ok_or_else(|| ModelError::NotFound(id.clone()))?;
        self.authorise(actor, Action::Read, v.label.as_ref())?;
        Ok(v)
    }

    /// Every view the actor may read, in insertion order.
    pub fn visible_views<'a>(&'a self, actor: &'a Actor) -> impl Iterator<Item = &'a View> + 'a {
        self.views.values().filter(move |v| {
            self.pdp.decide(actor, Action::Read, v.label.as_ref()) == Decision::Permit
        })
    }

    pub fn meta(&self) -> &ModelMeta {
        &self.meta
    }

    /// Images by relative path. Images carry no meaning, so no policy applies.
    pub fn images(&self) -> &BTreeMap<String, Arc<[u8]>> {
        &self.images
    }

    /// Number of concepts (elements and relationships).
    pub fn len(&self) -> usize {
        self.concepts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.concepts.is_empty() && self.views.is_empty()
    }

    /// Relationships attached to an object, as source or target.
    pub fn relationships_of<'a>(
        &'a self,
        id: &'a ObjectId,
    ) -> impl Iterator<Item = &'a Concept> + 'a {
        self.concepts.values().filter(move |c| {
            c.endpoints
                .as_ref()
                .is_some_and(|e| &e.source == id || &e.target == id)
        })
    }

    /// Apply a group of commands atomically: all succeed or none do.
    pub fn apply(&mut self, actor: &Actor, commands: Vec<Command>) -> Result<(), ModelError> {
        let mut inverse = Vec::new();
        for cmd in &commands {
            match self.apply_one(actor, cmd.clone()) {
                Ok(mut inv) => inverse.append(&mut inv),
                Err(e) => {
                    self.rollback(actor, inverse);
                    return Err(e);
                }
            }
        }
        self.history.push(Transaction {
            actor: actor.clone(),
            commands,
            inverse,
        });
        self.redo.clear();
        Ok(())
    }

    pub fn undo(&mut self, actor: &Actor) -> Result<(), ModelError> {
        let tx = self.history.pop().ok_or(ModelError::NothingTo("undo"))?;
        let mut redo_inverse = Vec::new();
        for cmd in tx.inverse.iter().rev() {
            match self.apply_one(actor, cmd.clone()) {
                Ok(mut inv) => redo_inverse.append(&mut inv),
                Err(e) => {
                    self.rollback(actor, redo_inverse);
                    self.history.push(tx);
                    return Err(e);
                }
            }
        }
        self.redo.push(tx);
        Ok(())
    }

    pub fn redo(&mut self, actor: &Actor) -> Result<(), ModelError> {
        let tx = self.redo.pop().ok_or(ModelError::NothingTo("redo"))?;
        let redo = std::mem::take(&mut self.redo);
        let result = self.apply(actor, tx.commands.clone());
        self.redo = redo;
        if result.is_err() {
            self.redo.push(tx);
        }
        result
    }

    /// Forget undo and redo history, e.g. after loading a model from disk.
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.redo.clear();
    }

    pub fn history(&self) -> &[Transaction] {
        &self.history
    }

    /// Undone transactions, the next one to redo last.
    pub fn undone(&self) -> &[Transaction] {
        &self.redo
    }

    fn rollback(&mut self, actor: &Actor, inverse: Vec<Command>) {
        for cmd in inverse.into_iter().rev() {
            // Inverses restore a state that was valid a moment ago.
            let _ = self.apply_one(actor, cmd);
        }
    }

    fn authorise(
        &self,
        actor: &Actor,
        action: Action,
        label: Option<&SecurityLabel>,
    ) -> Result<(), ModelError> {
        match self.pdp.decide(actor, action, label) {
            Decision::Permit => Ok(()),
            Decision::Deny { reason } => Err(ModelError::Denied(reason)),
        }
    }

    fn existing(&self, id: &ObjectId) -> Result<&Concept, ModelError> {
        self.concepts
            .get(id)
            .ok_or_else(|| ModelError::NotFound(id.clone()))
    }

    /// Check a concept against the metamodel and the current model.
    fn validate(&self, c: &Concept) -> Result<(), ModelError> {
        let kind = self.registry.concept(&c.ty)?.kind;
        self.registry.instantiable(&c.ty, kind)?;
        for (name, value) in &c.attributes {
            self.registry.check_value(&c.ty, name, value)?;
        }
        match (kind, &c.endpoints) {
            (ConceptKind::Element, None) => Ok(()),
            (ConceptKind::Element, Some(_)) => Err(ModelError::UnexpectedEndpoints),
            (ConceptKind::Relationship, None) => Err(ModelError::MissingEndpoints),
            (ConceptKind::Relationship, Some(e)) => {
                let s = &self.existing(&e.source)?.ty;
                let t = &self.existing(&e.target)?.ty;
                self.registry.check_relationship(&c.ty, s, t)?;
                Ok(())
            }
            (
                ConceptKind::Diagram | ConceptKind::DiagramObject | ConceptKind::DiagramConnection,
                _,
            ) => Err(ModelError::NotationType(c.ty.clone())),
        }
    }

    /// Check a view against the notation types and the current model.
    fn validate_view(&self, v: &View) -> Result<(), ModelError> {
        let bad = |reason: String| ModelError::InvalidView {
            view: v.id.clone(),
            reason,
        };
        self.registry.instantiable(&v.ty, ConceptKind::Diagram)?;
        if let Some(vp) = &v.viewpoint {
            if self.registry.view_viewpoint(v.ty.package(), vp).is_none() {
                return Err(bad(format!(
                    "viewpoint `{vp}` is not defined by `{}`",
                    v.ty.package()
                )));
            }
        }
        let objects = v.objects();
        let lines = v.connections();
        let mut ids = HashSet::new();
        for id in objects
            .iter()
            .map(|o| &o.id)
            .chain(lines.iter().map(|c| &c.id))
        {
            if !ids.insert(id) {
                return Err(bad(format!("id `{id}` is used more than once")));
            }
        }
        // What each end of a line shows: a shape's element or a line's relationship.
        let mut shows: BTreeMap<&ObjectId, Option<&ObjectId>> = BTreeMap::new();
        for o in &objects {
            self.check_shape(o).map_err(bad)?;
            shows.insert(&o.id, o.concept.as_ref());
        }
        for c in &lines {
            shows.insert(&c.id, c.relationship.as_ref());
        }
        for c in &lines {
            self.check_line(c, &shows).map_err(bad)?;
        }
        Ok(())
    }

    fn check_shape(&self, o: &ViewObject) -> Result<(), String> {
        self.registry
            .instantiable(&o.ty, ConceptKind::DiagramObject)
            .map_err(|e| format!("shape `{}`: {e}", o.id))?;
        if let Some(c) = &o.concept {
            let concept = self.concepts.get(c).ok_or_else(|| {
                format!("shape `{}` shows `{c}`, which is not in the model", o.id)
            })?;
            if concept.endpoints.is_some() {
                return Err(format!(
                    "shape `{}` shows relationship `{c}`; only elements are shown as shapes",
                    o.id
                ));
            }
        }
        Ok(())
    }

    fn check_line(
        &self,
        c: &ViewConnection,
        shows: &BTreeMap<&ObjectId, Option<&ObjectId>>,
    ) -> Result<(), String> {
        self.registry
            .instantiable(&c.ty, ConceptKind::DiagramConnection)
            .map_err(|e| format!("line `{}`: {e}", c.id))?;
        let end = |id: &ObjectId| {
            shows
                .get(id)
                .copied()
                .ok_or_else(|| format!("line `{}` ends on `{id}`, which is not on the view", c.id))
        };
        let (s, t) = (end(&c.source)?, end(&c.target)?);
        if let Some(r) = &c.relationship {
            let rel = self
                .concepts
                .get(r)
                .ok_or_else(|| format!("line `{}` shows `{r}`, which is not in the model", c.id))?;
            let e = rel
                .endpoints
                .as_ref()
                .ok_or_else(|| format!("line `{}` shows element `{r}`", c.id))?;
            if s != Some(&e.source) || t != Some(&e.target) {
                return Err(format!(
                    "line `{}` shows `{r}` but its ends show something else",
                    c.id
                ));
            }
        }
        Ok(())
    }

    /// Strip shapes and lines showing `gone` from every view, returning the
    /// commands that restore the views.
    fn strip_views(
        &mut self,
        actor: &Actor,
        gone: &HashSet<ObjectId>,
    ) -> Result<Vec<Command>, ModelError> {
        let mut changed = Vec::new();
        for v in self.views.values() {
            let mut nv = v.clone();
            if nv.strip(gone) {
                self.authorise(actor, Action::Update, v.label.as_ref())?;
                changed.push((v.clone(), nv));
            }
        }
        let mut inverse = Vec::new();
        for (old, new) in changed {
            self.views.insert(new.id.clone(), new);
            inverse.push(Command::ReplaceView(Box::new(old)));
        }
        Ok(inverse)
    }

    /// Apply one command and return the commands that reverse it.
    fn apply_one(&mut self, actor: &Actor, cmd: Command) -> Result<Vec<Command>, ModelError> {
        match cmd {
            Command::Create(c) => {
                if self.concepts.contains_key(&c.id) || self.views.contains_key(&c.id) {
                    return Err(ModelError::DuplicateId(c.id.clone()));
                }
                self.authorise(actor, Action::Create, c.label.as_ref())?;
                self.validate(&c)?;
                let id = c.id.clone();
                self.concepts.insert(id.clone(), *c);
                Ok(vec![Command::Delete { id }])
            }
            Command::Delete { id } => {
                let c = self.existing(&id)?;
                self.authorise(actor, Action::Delete, c.label.as_ref())?;
                // Relationships attached to this one go too, recursively,
                // because relationships may connect to relationships.
                let mut doomed = vec![id.clone()];
                let mut i = 0;
                while i < doomed.len() {
                    let current = doomed[i].clone();
                    for r in self.relationships_of(&current) {
                        if !doomed.contains(&r.id) {
                            doomed.push(r.id.clone());
                        }
                    }
                    i += 1;
                }
                for d in &doomed[1..] {
                    let label = self.existing(d)?.label.as_ref();
                    self.authorise(actor, Action::Delete, label)?;
                }
                // Strip views first: it is the last step that can be refused.
                let gone: HashSet<ObjectId> = doomed.iter().cloned().collect();
                let mut views = self.strip_views(actor, &gone)?;
                // Restore order: the deleted object first, then the
                // relationships that depended on it, in discovery order.
                let mut inverse = Vec::new();
                for d in &doomed {
                    let (idx, _, c) = self.concepts.shift_remove_full(d).expect("checked above");
                    let _ = idx;
                    inverse.push(Command::Create(Box::new(c)));
                }
                // Inverses are replayed in reverse, so reverse here to restore
                // the object before the relationships that need it.
                inverse.reverse();
                // Views are restored last, once what they show is back.
                views.append(&mut inverse);
                Ok(views)
            }
            Command::Replace(c) => {
                let old = self.existing(&c.id)?.clone();
                self.authorise(actor, Action::Update, old.label.as_ref())?;
                if old.label != c.label {
                    self.authorise(actor, Action::Relabel, c.label.as_ref())?;
                }
                self.validate(&c)?;
                self.concepts.insert(c.id.clone(), *c);
                Ok(vec![Command::Replace(Box::new(old))])
            }
            Command::Retype { id, ty } => {
                let old = self.existing(&id)?.clone();
                let kind = self.registry.concept(&old.ty)?.kind;
                self.registry.instantiable(&ty, kind)?;
                let mut new = old.clone();
                new.ty = ty.clone();
                // Keep only attributes the new type defines.
                let defs = self.registry.properties(&ty);
                new.attributes.retain(|n, v| {
                    defs.iter()
                        .any(|d| &d.name == n && v.conforms_to(&d.value_type))
                });
                // Every relationship touching it must stay legal.
                for r in self.relationships_of(&id) {
                    let e = r.endpoints.as_ref().unwrap();
                    let s = if e.source == id {
                        &ty
                    } else {
                        &self.existing(&e.source)?.ty
                    };
                    let t = if e.target == id {
                        &ty
                    } else {
                        &self.existing(&e.target)?.ty
                    };
                    if self.registry.check_relationship(&r.ty, s, t).is_err() {
                        return Err(ModelError::RetypeBreaksRelationship {
                            id: id.clone(),
                            ty: ty.clone(),
                            relationship: r.id.clone(),
                        });
                    }
                }
                self.apply_one(actor, Command::Replace(Box::new(new)))
            }
            Command::CreateView(v) => {
                if self.concepts.contains_key(&v.id) || self.views.contains_key(&v.id) {
                    return Err(ModelError::DuplicateId(v.id.clone()));
                }
                self.authorise(actor, Action::Create, v.label.as_ref())?;
                self.validate_view(&v)?;
                let id = v.id.clone();
                self.views.insert(id.clone(), *v);
                Ok(vec![Command::DeleteView { id }])
            }
            Command::ReplaceView(v) => {
                let old = self
                    .views
                    .get(&v.id)
                    .ok_or_else(|| ModelError::NotFound(v.id.clone()))?
                    .clone();
                self.authorise(actor, Action::Update, old.label.as_ref())?;
                if old.label != v.label {
                    self.authorise(actor, Action::Relabel, v.label.as_ref())?;
                }
                self.validate_view(&v)?;
                self.views.insert(v.id.clone(), *v);
                Ok(vec![Command::ReplaceView(Box::new(old))])
            }
            Command::DeleteView { id } => {
                let v = self
                    .views
                    .get(&id)
                    .ok_or_else(|| ModelError::NotFound(id.clone()))?;
                self.authorise(actor, Action::Delete, v.label.as_ref())?;
                let mut inverse = self.strip_views(actor, &HashSet::from([id.clone()]))?;
                let v = self.views.shift_remove(&id).expect("checked above");
                inverse.push(Command::CreateView(Box::new(v)));
                Ok(inverse)
            }
            Command::SetMeta(meta) => {
                self.authorise(actor, Action::Update, None)?;
                let old = std::mem::replace(&mut self.meta, *meta);
                Ok(vec![Command::SetMeta(Box::new(old))])
            }
            Command::SetImage { path, bytes } => {
                if !image_path_ok(&path) {
                    return Err(ModelError::BadImagePath(path));
                }
                self.authorise(actor, Action::Update, None)?;
                let old = match bytes {
                    Some(b) => self.images.insert(path.clone(), b),
                    None => self.images.remove(&path),
                };
                Ok(vec![Command::SetImage { path, bytes: old }])
            }
            Command::Rename { id, name } => self.update(actor, &id, |c| c.name = name),
            Command::SetDocumentation { id, text } => {
                self.update(actor, &id, |c| c.documentation = text)
            }
            Command::SetProperties { id, properties } => {
                self.update(actor, &id, |c| c.properties = properties)
            }
            Command::SetSpecialisation { id, specialisation } => {
                self.update(actor, &id, |c| c.specialisation = specialisation)
            }
            Command::SetLabel { id, label } => self.update(actor, &id, |c| c.label = label),
            Command::SetAttribute { id, name, value } => self.update(actor, &id, |c| match value {
                Some(v) => {
                    c.attributes.insert(name, v);
                }
                None => {
                    c.attributes.remove(&name);
                }
            }),
        }
    }

    fn update(
        &mut self,
        actor: &Actor,
        id: &ObjectId,
        f: impl FnOnce(&mut Concept),
    ) -> Result<Vec<Command>, ModelError> {
        let mut c = self.existing(id)?.clone();
        f(&mut c);
        self.apply_one(actor, Command::Replace(Box::new(c)))
    }
}

/// A relative path of plain parts: no root, no `.` or `..`, no backslashes.
pub fn image_path_ok(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && path
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_archimate::t;
    use security::Decision;

    fn model() -> Model {
        let mut r = Registry::new();
        r.register(motif_archimate::package()).unwrap();
        Model::new(Arc::new(r))
    }

    fn andy() -> Actor {
        Actor::person("andy")
    }

    fn create(m: &mut Model, c: Concept) -> ObjectId {
        let id = c.id.clone();
        m.apply(&andy(), vec![Command::Create(Box::new(c))])
            .unwrap();
        id
    }

    #[test]
    fn elements_must_have_a_concrete_known_type() {
        let mut m = model();
        for bad in [
            "archimate:Element",
            "archimate:BusinessElement",
            "archimate:Nope",
            "archimate:ServingRelationship",
        ] {
            let c = Concept::element(TypeRef::parse(bad).unwrap(), "x");
            assert!(
                m.apply(&andy(), vec![Command::Create(Box::new(c))])
                    .is_err(),
                "{bad} accepted"
            );
        }
        assert!(m.is_empty());
    }

    #[test]
    fn relationships_follow_the_metamodel() {
        let mut m = model();
        let actor = create(&mut m, Concept::element(t("BusinessActor"), "Customer"));
        let role = create(&mut m, Concept::element(t("BusinessRole"), "Insurant"));
        let ok = Concept::relationship(t("AssignmentRelationship"), actor.clone(), role.clone());
        let rel = create(&mut m, ok);
        let bad = Concept::relationship(t("CompositionRelationship"), role.clone(), actor.clone());
        assert!(matches!(
            m.apply(&andy(), vec![Command::Create(Box::new(bad))]),
            Err(ModelError::Meta(MetaError::RelationshipNotAllowed { .. }))
        ));
        assert_eq!(m.relationships_of(&actor).count(), 1);
        assert_eq!(
            m.get(&andy(), &rel)
                .unwrap()
                .endpoints
                .as_ref()
                .unwrap()
                .target,
            role
        );
    }

    #[test]
    fn transactions_are_atomic_and_undoable() {
        let mut m = model();
        let a = Concept::element(t("ApplicationComponent"), "CRM");
        let a_id = a.id.clone();
        let b = Concept::element(t("ApplicationService"), "Customer data");
        let b_id = b.id.clone();
        let bad = Concept::relationship(t("CompositionRelationship"), b_id.clone(), a_id.clone());
        let res = m.apply(
            &andy(),
            vec![
                Command::Create(Box::new(a.clone())),
                Command::Create(Box::new(b.clone())),
                Command::Create(Box::new(bad)),
            ],
        );
        assert!(res.is_err());
        assert!(m.is_empty(), "partial transaction left objects behind");

        let serve = Concept::relationship(t("RealizationRelationship"), a_id.clone(), b_id.clone());
        m.apply(
            &andy(),
            vec![
                Command::Create(Box::new(a)),
                Command::Create(Box::new(b)),
                Command::Create(Box::new(serve)),
            ],
        )
        .unwrap();
        assert_eq!(m.len(), 3);
        m.apply(&andy(), vec![Command::Delete { id: a_id.clone() }])
            .unwrap();
        assert_eq!(m.len(), 1, "deleting an element removes its relationships");
        m.undo(&andy()).unwrap();
        assert_eq!(m.len(), 3);
        m.redo(&andy()).unwrap();
        assert_eq!(m.len(), 1);
        m.undo(&andy()).unwrap();
        m.undo(&andy()).unwrap();
        assert!(m.is_empty());
    }

    #[test]
    fn retype_keeps_relationships_legal() {
        let mut m = model();
        let actor = create(&mut m, Concept::element(t("BusinessActor"), "Customer"));
        let role = create(&mut m, Concept::element(t("BusinessRole"), "Insurant"));
        create(
            &mut m,
            Concept::relationship(t("AssignmentRelationship"), actor.clone(), role.clone()),
        );
        // A business actor cannot be assigned to a data object, so this retype is refused.
        let err = m.apply(
            &andy(),
            vec![Command::Retype {
                id: role.clone(),
                ty: t("DataObject"),
            }],
        );
        assert!(matches!(
            err,
            Err(ModelError::RetypeBreaksRelationship { .. })
        ));
        // Retyping an element to a relationship type is refused outright.
        let err = m.apply(
            &andy(),
            vec![Command::Retype {
                id: role,
                ty: t("FlowRelationship"),
            }],
        );
        assert!(matches!(
            err,
            Err(ModelError::Meta(MetaError::WrongKind { .. }))
        ));
    }

    #[test]
    fn typed_attributes_are_checked() {
        let mut m = model();
        let app = create(&mut m, Concept::element(t("ApplicationComponent"), "CRM"));
        let data = create(&mut m, Concept::element(t("DataObject"), "Customer"));
        let access = create(
            &mut m,
            Concept::relationship(t("AccessRelationship"), app.clone(), data),
        );
        let set = |v: &str| Command::SetAttribute {
            id: access.clone(),
            name: "accessType".into(),
            value: Some(Value::String(v.into())),
        };
        assert!(m.apply(&andy(), vec![set("read")]).is_ok());
        assert!(m.apply(&andy(), vec![set("shred")]).is_err());
        let on_element = Command::SetAttribute {
            id: app,
            name: "accessType".into(),
            value: Some(Value::String("read".into())),
        };
        assert!(m.apply(&andy(), vec![on_element]).is_err());
    }

    fn shape(id: &str, concept: Option<&ObjectId>) -> ViewObject {
        ViewObject {
            id: id.into(),
            ty: TypeRef::parse("archimate:DiagramObject").unwrap(),
            name: String::new(),
            bounds: None,
            concept: concept.cloned(),
            view_ref: None,
            style: BTreeMap::new(),
            picture: None,
            texts: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            children: vec![],
            connections: vec![],
        }
    }

    fn line(id: &str, s: &str, t: &str, rel: Option<&ObjectId>) -> ViewConnection {
        ViewConnection {
            id: id.into(),
            ty: TypeRef::parse("archimate:Connection").unwrap(),
            name: String::new(),
            source: s.into(),
            target: t.into(),
            relationship: rel.cloned(),
            bendpoints: vec![],
            style: BTreeMap::new(),
            texts: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            connections: vec![],
        }
    }

    fn full_model() -> Model {
        Model::new(Arc::new(motif_archimate::registry()))
    }

    #[test]
    fn views_show_what_is_in_the_model() {
        let mut m = full_model();
        let actor = create(&mut m, Concept::element(t("BusinessActor"), "Customer"));
        let role = create(&mut m, Concept::element(t("BusinessRole"), "Insurant"));
        let rel = create(
            &mut m,
            Concept::relationship(t("AssignmentRelationship"), actor.clone(), role.clone()),
        );
        let mut v = View::new("v1", t("ArchimateDiagramModel"), "Customers");
        v.viewpoint = Some("organization".into());
        let mut a = shape("s1", Some(&actor));
        a.connections.push(line("l1", "s1", "s2", Some(&rel)));
        v.children = vec![a, shape("s2", Some(&role))];
        m.apply(&andy(), vec![Command::CreateView(Box::new(v.clone()))])
            .unwrap();
        assert_eq!(
            m.view(&andy(), &"v1".into()).unwrap().connections().len(),
            1
        );

        // A line whose ends do not match its relationship is refused.
        let mut wrong = v.clone();
        wrong.id = "v2".into();
        wrong.children[0].connections[0] = line("l1", "s2", "s1", Some(&rel));
        assert!(matches!(
            m.apply(&andy(), vec![Command::CreateView(Box::new(wrong))]),
            Err(ModelError::InvalidView { .. })
        ));
        // So is an unknown viewpoint, and a shape showing a relationship.
        let mut wrong = v.clone();
        wrong.id = "v3".into();
        wrong.viewpoint = Some("nope".into());
        assert!(m
            .apply(&andy(), vec![Command::CreateView(Box::new(wrong))])
            .is_err());
        let mut wrong = View::new("v4", t("ArchimateDiagramModel"), "x");
        wrong.children = vec![shape("s1", Some(&rel))];
        assert!(m
            .apply(&andy(), vec![Command::CreateView(Box::new(wrong))])
            .is_err());
        // Notation types cannot be used for concepts.
        assert!(matches!(
            m.apply(
                &andy(),
                vec![Command::Create(Box::new(Concept::element(
                    t("DiagramObject"),
                    "x"
                )))]
            ),
            Err(ModelError::NotationType(_))
        ));

        // Deleting an element takes its shape and lines off the view; undo restores them.
        m.apply(&andy(), vec![Command::Delete { id: role }])
            .unwrap();
        let after = m.view(&andy(), &"v1".into()).unwrap();
        assert_eq!(after.objects().len(), 1);
        assert!(after.connections().is_empty());
        m.undo(&andy()).unwrap();
        assert_eq!(m.view(&andy(), &"v1".into()).unwrap(), &v);
        m.redo(&andy()).unwrap();
        m.undo(&andy()).unwrap();
        assert_eq!(m.view(&andy(), &"v1".into()).unwrap(), &v);
    }

    #[test]
    fn deleting_a_view_removes_links_to_it() {
        let mut m = full_model();
        let target = View::new("v1", t("ArchimateDiagramModel"), "Detail");
        let mut overview = View::new("v2", t("ArchimateDiagramModel"), "Overview");
        let mut link = shape("ref", None);
        link.ty = t("DiagramModelReference");
        link.view_ref = Some("v1".into());
        overview.children.push(link);
        m.apply(
            &andy(),
            vec![
                Command::CreateView(Box::new(target)),
                Command::CreateView(Box::new(overview.clone())),
            ],
        )
        .unwrap();
        m.apply(&andy(), vec![Command::DeleteView { id: "v1".into() }])
            .unwrap();
        assert!(m.view(&andy(), &"v2".into()).unwrap().children.is_empty());
        m.undo(&andy()).unwrap();
        assert_eq!(m.view(&andy(), &"v2".into()).unwrap(), &overview);
        assert_eq!(m.visible_views(&andy()).count(), 2);
    }

    #[test]
    fn queries_see_only_what_the_actor_may_read() {
        let mut r = Registry::new();
        r.register(motif_archimate::package()).unwrap();
        let mut m = Model::with_policy(Arc::new(r), Arc::new(SecretOnly));
        let cleared = Actor::person("cleared");
        let app = Concept::element(t("ApplicationComponent"), "CRM");
        let mut depot = Concept::element(t("Facility"), "Fuel depot");
        depot.label = Some(SecurityLabel {
            policy_id: "NATO".into(),
            classification: Some("SECRET".into()),
            ..Default::default()
        });
        let svc = Concept::element(t("ApplicationService"), "Customer data");
        let real =
            Concept::relationship(t("RealizationRelationship"), app.id.clone(), svc.id.clone());
        let (app_id, depot_id) = (app.id.clone(), depot.id.clone());
        m.apply(
            &cleared,
            [app, depot, svc, real]
                .into_iter()
                .map(|c| Command::Create(Box::new(c)))
                .collect(),
        )
        .unwrap();
        let andy = andy();
        let q = m.query(&andy);
        assert_eq!(q.elements().count(), 2);
        assert!(q.concept(&depot_id).is_none());
        assert_eq!(q.named("depot").count(), 0);
        assert_eq!(m.query(&cleared).named("depot").count(), 1);
        let bt = t("ApplicationElement");
        assert_eq!(q.of_type(&bt).count(), 2);
        assert_eq!(q.neighbours(&app_id).len(), 1);
        assert_eq!(
            q.unused().len(),
            3,
            "no views yet, so every readable concept is unused"
        );
    }

    struct SecretOnly;
    impl PolicyDecisionPoint for SecretOnly {
        fn decide(&self, actor: &Actor, _: Action, label: Option<&SecurityLabel>) -> Decision {
            match label.and_then(|l| l.classification.as_deref()) {
                Some("SECRET") if actor.id != "cleared" => Decision::Deny {
                    reason: "not cleared".into(),
                },
                _ => Decision::Permit,
            }
        }
    }

    #[test]
    fn policy_applies_to_reads_and_writes() {
        let mut r = Registry::new();
        r.register(motif_archimate::package()).unwrap();
        let mut m = Model::with_policy(Arc::new(r), Arc::new(SecretOnly));
        let cleared = Actor::person("cleared");
        let mut depot = Concept::element(t("Facility"), "Fuel depot");
        depot.label = Some(SecurityLabel {
            policy_id: "NATO".into(),
            classification: Some("SECRET".into()),
            ..Default::default()
        });
        let id = depot.id.clone();
        assert!(m
            .apply(&andy(), vec![Command::Create(Box::new(depot.clone()))])
            .is_err());
        m.apply(&cleared, vec![Command::Create(Box::new(depot))])
            .unwrap();
        assert!(m.get(&andy(), &id).is_err());
        assert!(m.get(&cleared, &id).is_ok());
        assert_eq!(m.visible(&andy()).count(), 0);
        assert!(m
            .apply(
                &andy(),
                vec![Command::Rename {
                    id,
                    name: "Depot".into()
                }]
            )
            .is_err());
    }
}
