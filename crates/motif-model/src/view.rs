//! Views, model-level details and the navigation tree.
//!
//! Views keep layout and appearance; meaning stays with the concepts they
//! show. Every view, shape and line has a notation type from a loaded
//! package, so nothing on a canvas is untyped. Appearance attributes (fill,
//! font, alignment...) are kept as an open map so imports lose nothing.

use crate::security::SecurityLabel;
use crate::{ObjectId, Property};
use motif_meta::TypeRef;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bendpoint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_y: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_y: Option<i32>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A shape on a view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewObject {
    pub id: ObjectId,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Bounds>,
    /// The element this shape shows, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concept: Option<ObjectId>,
    /// The view this shape links to, for view references.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_ref: Option<ObjectId>,
    /// Appearance attributes (fill colour, font, alignment...).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub style: BTreeMap<String, String>,
    /// Text fields such as documentation, note content or canvas hints.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ViewObject>,
    /// Lines that start at this shape.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<ViewConnection>,
}

/// A line on a view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewConnection {
    pub id: ObjectId,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// A shape or another line on the same view.
    pub source: ObjectId,
    pub target: ObjectId,
    /// The relationship this line shows, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relationship: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bendpoints: Vec<Bendpoint>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub style: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<Property>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub id: ObjectId,
    #[serde(rename = "type")]
    pub ty: TypeRef,
    pub name: String,
    /// Viewpoint id within the view type's package, e.g. `organization`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewpoint: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub documentation: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub style: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<Property>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<SecurityLabel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ViewObject>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
}

impl View {
    pub fn new(id: impl Into<ObjectId>, ty: TypeRef, name: impl Into<String>) -> Self {
        View {
            id: id.into(),
            ty,
            name: name.into(),
            viewpoint: None,
            documentation: String::new(),
            style: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            label: None,
            children: vec![],
            locked: false,
        }
    }

    /// Every shape on the view, depth first.
    pub fn objects(&self) -> Vec<&ViewObject> {
        fn walk<'a>(objs: &'a [ViewObject], out: &mut Vec<&'a ViewObject>) {
            for o in objs {
                out.push(o);
                walk(&o.children, out);
            }
        }
        let mut out = vec![];
        walk(&self.children, &mut out);
        out
    }

    /// Every line on the view, in document order.
    pub fn connections(&self) -> Vec<&ViewConnection> {
        self.objects()
            .into_iter()
            .flat_map(|o| o.connections.iter())
            .collect()
    }

    /// Remove shapes showing or linking to any of `concepts` (with what they
    /// contain) and lines showing any of them, then lines left without an end.
    /// Returns whether anything changed.
    pub fn strip(&mut self, concepts: &HashSet<ObjectId>) -> bool {
        fn prune(objs: &mut Vec<ViewObject>, concepts: &HashSet<ObjectId>, changed: &mut bool) {
            let before = objs.len();
            objs.retain(|o| {
                !o.concept.as_ref().is_some_and(|c| concepts.contains(c))
                    && !o.view_ref.as_ref().is_some_and(|v| concepts.contains(v))
            });
            *changed |= objs.len() != before;
            for o in objs.iter_mut() {
                let n = o.connections.len();
                o.connections.retain(|c| {
                    !c.relationship
                        .as_ref()
                        .is_some_and(|r| concepts.contains(r))
                });
                *changed |= o.connections.len() != n;
                prune(&mut o.children, concepts, changed);
            }
        }
        let mut changed = false;
        prune(&mut self.children, concepts, &mut changed);
        // Lines may end on lines, so repeat until nothing dangles.
        loop {
            let mut ends: HashSet<ObjectId> = self.objects().iter().map(|o| o.id.clone()).collect();
            ends.extend(self.connections().iter().map(|c| c.id.clone()));
            let mut removed = false;
            fn drop_dangling(
                objs: &mut [ViewObject],
                ends: &HashSet<ObjectId>,
                removed: &mut bool,
            ) {
                for o in objs.iter_mut() {
                    let n = o.connections.len();
                    o.connections
                        .retain(|c| ends.contains(&c.source) && ends.contains(&c.target));
                    *removed |= o.connections.len() != n;
                    drop_dangling(&mut o.children, ends, removed);
                }
            }
            drop_dangling(&mut self.children, &ends, &mut removed);
            if !removed {
                break;
            }
            changed = true;
        }
        changed
    }
}

/// A specialisation of a metamodel type (Archi calls these profiles).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Specialisation {
    pub id: String,
    pub name: String,
    pub concept_type: TypeRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<Property>,
}

/// A folder in the navigation tree. Folders organise; they carry no meaning.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub name: String,
    /// The kind of top-level folder (Archi: `business`, `relations`, `diagrams`...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub documentation: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
    /// Concepts and views in this folder, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ObjectId>,
}

/// Model-level details.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelMeta {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub purpose: String,
    /// Version of the tool format the model came from (e.g. Archi's `5.0.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metadata: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub specialisations: Vec<Specialisation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<Folder>,
}
