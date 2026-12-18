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

/// How a view draws the elements it shows. Either way every shape shows the
/// same typed concept: pictures change appearance, never meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Representation {
    /// The metamodel's own notation (ArchiMate figures).
    #[default]
    Notation,
    /// Pictures from the picture packs the view ticks, in place of the
    /// figures. Vendor and domain symbols (VMware, Cisco, AWS...) are
    /// specialised pictures: packs like any other, whose pictures are
    /// narrower, so they win over a general pack's picture for the same
    /// type. An element no ticked pack has a picture for keeps its
    /// notation figure. Older models saved a separate "domain" look: it
    /// reads as pictures.
    #[serde(alias = "domain")]
    Pictures,
}

impl Representation {
    pub const ALL: [Representation; 2] = [Representation::Notation, Representation::Pictures];

    pub fn is_notation(&self) -> bool {
        *self == Representation::Notation
    }

    /// The word saved for it (Archi feature, CLI).
    pub fn key(&self) -> &'static str {
        match self {
            Representation::Notation => "notation",
            Representation::Pictures => "pictures",
        }
    }

    /// Read a saved word; also takes the CLI's older words.
    pub fn parse(s: &str) -> Option<Representation> {
        match s.trim().to_ascii_lowercase().as_str() {
            "notation" | "archimate" | "off" => Some(Representation::Notation),
            "pictures" | "on" | "domain" | "symbols" | "vendor" => Some(Representation::Pictures),
            _ => None,
        }
    }

    /// Its place on the Show As switch.
    pub fn index(&self) -> usize {
        match self {
            Representation::Notation => 0,
            Representation::Pictures => 1,
        }
    }
}

/// One shape's own choice, overriding its view's representation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "show", rename_all = "snake_case")]
pub enum PictureChoice {
    /// Always the notation figure.
    Notation,
    /// Always a picture, found by the view's packs and their rules.
    Picture,
    /// Always this picture from this pack.
    PackImage { pack: String, file: String },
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
    /// This shape's own choice of notation or picture, if it overrides the view.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<PictureChoice>,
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

/// Domain symbol sets built in: a shape pinned to one of these shows the
/// vendor's symbol only when its view shows domain symbols.
pub const SYMBOL_SETS: [&str; 9] = [
    "vmware",
    "cisco",
    "aws",
    "azure",
    "kubernetes",
    "redhat",
    "hashicorp",
    "agentic",
    "brands",
];

impl ViewObject {
    /// Whether the shape's own picture is a vendor symbol (set by placing
    /// a symbol in earlier versions), not a picture chosen by hand.
    pub fn picture_is_symbol(&self) -> bool {
        matches!(&self.picture, Some(PictureChoice::PackImage { pack, .. })
            if SYMBOL_SETS.contains(&pack.as_str()))
    }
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
    /// Lines that start at this line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<ViewConnection>,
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
    /// Notation or pictures. Shapes may override it one by one.
    #[serde(default, skip_serializing_if = "Representation::is_notation")]
    pub representation: Representation,
    /// Ids of the image packs pictures come from, in order: later packs win.
    /// Empty means every installed pack.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packs: Vec<String>,
    /// Other text fields, such as canvas hints.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: BTreeMap<String, String>,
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

/// The view feature naming a notation other than the language's own,
/// e.g. `c4`. Appearance only: the model keeps its types.
pub const NOTATION_KEY: &str = "motif:notation";

/// Archi's attribute for how a view routes its lines
/// (`IDiagramModel.CONNECTION_ROUTER_*`): 0 or absent is straight lines
/// with the bends drawn, 2 is Manhattan.
pub const ROUTER_KEY: &str = "connectionRouterType";
pub const ROUTER_MANHATTAN: &str = "2";

/// The view feature saying what an unnamed line says: `types` (the
/// default) words each relationship by its type ("serves", "realises"),
/// `names` shows only names the lines were given, as Archi does.
pub const LINE_LABELS_KEY: &str = "motif:lineLabels";

impl View {
    /// The notation the view is drawn in, when it is not its language's
    /// own: `Some("c4")` for C4.
    pub fn notation(&self) -> Option<&str> {
        self.features
            .iter()
            .find(|f| f.key == NOTATION_KEY)
            .map(|f| f.value.as_str())
            .filter(|v| !v.is_empty())
    }

    /// Draw the view in another notation, or (`None`) in its own.
    pub fn set_notation(&mut self, notation: Option<&str>) {
        self.features.retain(|f| f.key != NOTATION_KEY);
        if let Some(n) = notation {
            self.features.push(Property {
                key: NOTATION_KEY.into(),
                value: n.into(),
            });
        }
    }

    /// Whether the view is drawn in C4 notation.
    pub fn is_c4(&self) -> bool {
        self.notation() == Some("c4")
    }

    /// Whether an unnamed relationship line says what it is ("serves",
    /// "realises"). On unless the view asks for names only.
    pub fn shows_relationship_types(&self) -> bool {
        !self
            .features
            .iter()
            .any(|f| f.key == LINE_LABELS_KEY && f.value == "names")
    }

    /// Word unnamed lines by their type, or show only given names.
    pub fn set_shows_relationship_types(&mut self, on: bool) {
        self.features.retain(|f| f.key != LINE_LABELS_KEY);
        if !on {
            self.features.push(Property {
                key: LINE_LABELS_KEY.into(),
                value: "names".into(),
            });
        }
    }

    /// Whether lines are drawn Manhattan style: only across and down, with
    /// square bends, round the shapes they do not join. Stored as Archi
    /// stores it (`connectionRouterType` 2), so Archi draws it the same.
    pub fn is_manhattan(&self) -> bool {
        self.style.get(ROUTER_KEY).map(String::as_str) == Some(ROUTER_MANHATTAN)
    }

    /// Draw lines Manhattan style, or straight with their own bends.
    pub fn set_manhattan(&mut self, on: bool) {
        if on {
            self.style
                .insert(ROUTER_KEY.into(), ROUTER_MANHATTAN.into());
        } else {
            self.style.remove(ROUTER_KEY);
        }
    }

    pub fn new(id: impl Into<ObjectId>, ty: TypeRef, name: impl Into<String>) -> Self {
        View {
            id: id.into(),
            ty,
            name: name.into(),
            viewpoint: None,
            documentation: String::new(),
            style: BTreeMap::new(),
            representation: Representation::Notation,
            packs: vec![],
            texts: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            label: None,
            children: vec![],
            locked: false,
        }
    }

    /// Whether a shape is drawn as a picture (or a domain symbol): its own
    /// choice if it has one, otherwise the view's representation. A choice
    /// of a symbol from a domain symbol set (`symbol_sets`) is the element's
    /// identity, not a look, so it never turns a notation view into
    /// pictures.
    pub fn shows_picture(&self, shape: &ViewObject) -> bool {
        match &shape.picture {
            Some(PictureChoice::Notation) => false,
            Some(PictureChoice::PackImage { .. })
                if self.representation == Representation::Notation =>
            {
                !shape.picture_is_symbol()
            }
            Some(_) => true,
            None => self.representation != Representation::Notation,
        }
    }

    /// A shape anywhere on the view, for changing it.
    pub fn object_mut(&mut self, id: &ObjectId) -> Option<&mut ViewObject> {
        fn walk<'a>(objs: &'a mut [ViewObject], id: &ObjectId) -> Option<&'a mut ViewObject> {
            for o in objs {
                if &o.id == id {
                    return Some(o);
                }
                if let Some(f) = walk(&mut o.children, id) {
                    return Some(f);
                }
            }
            None
        }
        walk(&mut self.children, id)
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

    /// Every line on the view, in document order, each followed by the
    /// lines that start at it.
    pub fn connections(&self) -> Vec<&ViewConnection> {
        fn walk<'a>(lines: &'a [ViewConnection], out: &mut Vec<&'a ViewConnection>) {
            for l in lines {
                out.push(l);
                walk(&l.connections, out);
            }
        }
        let mut out = vec![];
        for o in self.objects() {
            walk(&o.connections, &mut out);
        }
        out
    }

    /// Remove shapes showing or linking to any of `concepts` (with what they
    /// contain) and lines showing any of them, then lines left without an end.
    /// Returns whether anything changed.
    pub fn strip(&mut self, concepts: &HashSet<ObjectId>) -> bool {
        let mut changed = false;
        retain_objects(
            &mut self.children,
            &mut |o| {
                !o.concept.as_ref().is_some_and(|c| concepts.contains(c))
                    && !o.view_ref.as_ref().is_some_and(|v| concepts.contains(v))
            },
            &mut |l| {
                !l.relationship
                    .as_ref()
                    .is_some_and(|r| concepts.contains(r))
            },
            &mut changed,
        );
        // Lines may end on lines, so repeat until nothing dangles.
        loop {
            let mut ends: HashSet<ObjectId> = self.objects().iter().map(|o| o.id.clone()).collect();
            ends.extend(self.connections().iter().map(|c| c.id.clone()));
            let mut removed = false;
            retain_objects(
                &mut self.children,
                &mut |_| true,
                &mut |l| ends.contains(&l.source) && ends.contains(&l.target),
                &mut removed,
            );
            if !removed {
                break;
            }
            changed = true;
        }
        changed
    }
}

/// Keep the shapes and lines that pass, recursively; a removed shape takes
/// what it contains and the lines that start at it.
fn retain_objects(
    objs: &mut Vec<ViewObject>,
    keep: &mut dyn FnMut(&ViewObject) -> bool,
    keep_line: &mut dyn FnMut(&ViewConnection) -> bool,
    changed: &mut bool,
) {
    let before = objs.len();
    objs.retain(|o| keep(o));
    *changed |= objs.len() != before;
    for o in objs.iter_mut() {
        retain_lines(&mut o.connections, keep_line, changed);
        retain_objects(&mut o.children, keep, keep_line, changed);
    }
}

fn retain_lines(
    lines: &mut Vec<ViewConnection>,
    keep: &mut dyn FnMut(&ViewConnection) -> bool,
    changed: &mut bool,
) {
    let before = lines.len();
    lines.retain(|l| keep(l));
    *changed |= lines.len() != before;
    for l in lines.iter_mut() {
        retain_lines(&mut l.connections, keep, changed);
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
