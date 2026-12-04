//! The library: what can be brought into a model from outside it.
//!
//! **Patterns** are typed fragments: a few elements with «placeholder»
//! names and the relationships between them. Placing one copies it onto a
//! view; every copy remembers the pattern and version it came from
//! (`motif:pattern`), so a newer version can be offered later.
//!
//! **Reference models** are whole models kept beside yours, read-only.
//! Bringing an element from one makes it part of your model and records
//! where it came from (`motif:ref`); bringing the same element again shows
//! the one you already have instead of a second copy.

use motif_edit::view::{put_line, put_shape, Point, DEFAULT_SIZE};
use motif_edit::EditError;
use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Concept, Model, ObjectId, Property};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;

/// Where a placed element came from in the library.
pub const PATTERN: &str = "motif:pattern";
pub const REFERENCE: &str = "motif:ref";

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Model(#[from] motif_model::ModelError),
    #[error("{0} is not in this reference model")]
    NotInReference(String),
    #[error("the pattern {pattern} is not valid: {reason}")]
    Invalid { pattern: String, reason: String },
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PatternElement {
    pub key: String,
    /// ArchiMate local type name.
    #[serde(rename = "type")]
    pub ty: String,
    pub name: String,
    /// Column and row in the pattern's grid.
    pub at: (u32, u32),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PatternRelation {
    pub from: String,
    pub to: String,
    /// Relationship local name without "Relationship".
    #[serde(rename = "type")]
    pub ty: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Pattern {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub version: String,
    pub elements: Vec<PatternElement>,
    pub relations: Vec<PatternRelation>,
}

/// The built-in patterns.
pub fn patterns() -> Vec<Pattern> {
    serde_json::from_str(include_str!("../patterns/builtin.json")).expect("built-in patterns")
}

/// Grid pitch for placing a pattern.
const PITCH: (f64, f64) = (170.0, 100.0);

impl Pattern {
    /// Check every type and relationship against the metamodel.
    pub fn validate(&self, registry: &Registry) -> Result<(), LibraryError> {
        let invalid = |reason: String| LibraryError::Invalid {
            pattern: self.id.clone(),
            reason,
        };
        let ty_of = |key: &str| {
            self.elements
                .iter()
                .find(|e| e.key == key)
                .map(|e| motif_archimate::t(&e.ty))
                .ok_or_else(|| invalid(format!("no element {key}")))
        };
        for e in &self.elements {
            registry
                .instantiable(&motif_archimate::t(&e.ty), motif_meta::ConceptKind::Element)
                .map_err(|_| invalid(format!("{} is not an element type", e.ty)))?;
        }
        for r in &self.relations {
            let rel = motif_archimate::t(&format!("{}Relationship", r.ty));
            let (s, t) = (ty_of(&r.from)?, ty_of(&r.to)?);
            if !registry.allowed_relations(&s, &t).contains(&rel) {
                return Err(invalid(format!(
                    "{} from {} to {} is not allowed",
                    r.ty, r.from, r.to
                )));
            }
        }
        Ok(())
    }

    /// Place a copy of the pattern on `view`, its top-left at `at` (view
    /// coordinates). Returns the commands and the new elements by key.
    pub fn place(
        &self,
        model: &Model,
        actor: &Actor,
        view: &ObjectId,
        at: Point,
    ) -> Result<(Vec<Command>, HashMap<String, ObjectId>), LibraryError> {
        self.validate(model.registry())?;
        let mut v: View = model.view(actor, view)?.clone();
        let mark = Property {
            key: PATTERN.into(),
            value: format!("{}@{}", self.id, self.version),
        };
        let mut commands = vec![];
        let mut ids = HashMap::new();
        let mut shapes = HashMap::new();
        for e in &self.elements {
            let mut c = Concept::element(motif_archimate::t(&e.ty), e.name.clone());
            c.properties = vec![mark.clone()];
            let shape = put_shape(
                &mut v,
                &c.id,
                Point {
                    x: at.x + e.at.0 as f64 * PITCH.0,
                    y: at.y + e.at.1 as f64 * PITCH.1,
                },
                DEFAULT_SIZE,
                None,
            )?;
            shapes.insert(e.key.clone(), shape);
            ids.insert(e.key.clone(), c.id.clone());
            commands.push(Command::Create(Box::new(c)));
        }
        for r in &self.relations {
            let rel = Concept::relationship(
                motif_archimate::t(&format!("{}Relationship", r.ty)),
                ids[&r.from].clone(),
                ids[&r.to].clone(),
            );
            put_line(&mut v, &shapes[&r.from], &shapes[&r.to], &rel.id)?;
            commands.push(Command::Create(Box::new(rel)));
        }
        commands.push(Command::ReplaceView(Box::new(v)));
        Ok((commands, ids))
    }
}

/// A model kept beside yours to bring elements from.
pub struct Reference {
    pub id: &'static str,
    pub name: &'static str,
    pub source: &'static str,
    pub version: &'static str,
    bytes: &'static [u8],
}

/// The built-in reference models.
pub fn references() -> Vec<Reference> {
    vec![Reference {
        id: "archisurance",
        name: "ArchiSurance",
        source: "The Open Group's teaching case, as Archi ships it",
        version: "3.1",
        bytes: include_bytes!("../../motif-archi/tests/data/Archisurance.archimate"),
    }]
}

impl Reference {
    /// Open the reference model, read-only by convention: nothing writes
    /// it back.
    pub fn open(&self, registry: Arc<Registry>, actor: &Actor) -> Result<Model, LibraryError> {
        motif_archi::import(self.bytes, registry, actor).map_err(|e| LibraryError::Invalid {
            pattern: self.id.into(),
            reason: e.to_string(),
        })
    }

    fn mark(&self, id: &ObjectId) -> String {
        format!("{}#{}@{}", self.id, id.0.as_str(), self.version)
    }

    /// Bring element `id` of the reference model onto `view` at `at`. If
    /// the model already holds it, that element is shown instead.
    pub fn bring(
        &self,
        reference: &Model,
        model: &Model,
        actor: &Actor,
        view: &ObjectId,
        id: &ObjectId,
        at: Point,
    ) -> Result<(Vec<Command>, ObjectId), LibraryError> {
        let src = reference
            .get(actor, id)
            .map_err(|_| LibraryError::NotInReference(id.0.as_str().into()))?;
        if src.endpoints.is_some() {
            return Err(LibraryError::NotInReference(id.0.as_str().into()));
        }
        let mark = self.mark(id);
        let mut v: View = model.view(actor, view)?.clone();
        let mut commands = vec![];
        let have = model.visible(actor).find(|c| {
            c.properties
                .iter()
                .any(|p| p.key == REFERENCE && p.value.split('@').next() == mark.split('@').next())
        });
        let concept = match have {
            Some(c) => c.id.clone(),
            None => {
                let mut c = Concept::element(src.ty.clone(), src.name.clone());
                c.documentation = src.documentation.clone();
                c.properties = src.properties.clone();
                c.properties.push(Property {
                    key: REFERENCE.into(),
                    value: mark,
                });
                let id = c.id.clone();
                commands.push(Command::Create(Box::new(c)));
                id
            }
        };
        if v.objects()
            .iter()
            .all(|o| o.concept.as_ref() != Some(&concept))
        {
            put_shape(&mut v, &concept, at, DEFAULT_SIZE, None)?;
            commands.push(Command::ReplaceView(Box::new(v)));
        }
        Ok((commands, concept))
    }
}
