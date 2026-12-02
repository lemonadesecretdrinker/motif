//! The typed model core. Every change goes through [`Model::apply`] as a
//! [`Command`], so metamodel rules, security policy, undo and history apply to
//! every change, whether a person, an importer or an agent makes it.
//!
//! There is no untyped state: a concept cannot exist without a concrete type
//! from a loaded metamodel package, and a relationship cannot exist unless the
//! package's rules allow it between its endpoints.

pub mod security;

use indexmap::IndexMap;
use motif_meta::{ConceptKind, MetaError, Registry, TypeRef, Value};
use security::{Action, Actor, AllowAll, Decision, PolicyDecisionPoint, SecurityLabel};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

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
    /// Delete an object and every relationship attached to it.
    Delete {
        id: ObjectId,
    },
    /// Replace an existing object wholesale (used for undo).
    Replace(Box<Concept>),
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
    history: Vec<Transaction>,
    redo: Vec<Transaction>,
}

impl fmt::Debug for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Model")
            .field("concepts", &self.concepts.len())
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
            history: vec![],
            redo: vec![],
        }
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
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

    pub fn len(&self) -> usize {
        self.concepts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.concepts.is_empty()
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
        }
    }

    /// Apply one command and return the commands that reverse it.
    fn apply_one(&mut self, actor: &Actor, cmd: Command) -> Result<Vec<Command>, ModelError> {
        match cmd {
            Command::Create(c) => {
                if self.concepts.contains_key(&c.id) {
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
                Ok(inverse)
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
