//! Import and export of Archi `.archimate` models, plain XML or zipped with
//! images.
//!
//! Import is strict about meaning and open about appearance. Every concept
//! must have a type Motif knows and only the attributes ArchiMate defines, so
//! nothing untyped enters a model; anything Motif does not understand is
//! refused with a message naming the object. Appearance attributes on views,
//! shapes and lines (colours, fonts, alignment and so on) are kept as they
//! are, so a model exported again matches the original.
//!
//! The one thing not kept verbatim is `targetConnections`, which Archi derives
//! from the lines on a view; export derives it the same way.

mod xml;

pub use xml::Node;

use motif_meta::{ConceptKind, Registry, TypeRef, Value};
use motif_model::security::Actor;
use motif_model::view::{
    Bendpoint, Bounds, Folder, ModelMeta, PictureChoice, Representation, Specialisation, View,
    ViewConnection, ViewObject,
};
use motif_model::{Command, Concept, Endpoints, Model, ModelError, ObjectId, Property};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::sync::Arc;

pub const ARCHI_NS: &str = "http://www.archimatetool.com/archimate";
pub const CANVAS_NS: &str = "http://www.archimatetool.com/archimate/canvas";
const XSI_NS: &str = "http://www.w3.org/2001/XMLSchema-instance";
/// The model version Archi writes today.
pub const ARCHI_MODEL_VERSION: &str = "5.0.0";
const MODEL_XML: &str = "model.xml";

#[derive(Debug, thiserror::Error)]
pub enum ArchiError {
    #[error("not an Archi model: {0}")]
    NotArchi(String),
    #[error("this model was saved by a newer version of Archi (model version {0}); Motif reads model versions 4 and 5")]
    TooNew(String),
    #[error("this model was saved by a version of Archi older than 4 (model version {0}); open and save it in a current Archi first")]
    TooOld(String),
    #[error("{at}: {message}")]
    Unsupported { at: String, message: String },
    #[error("could not read the XML: {0}")]
    Xml(String),
    #[error("could not read the archive: {0}")]
    Zip(String),
    #[error("{} relationship(s) break ArchiMate's rules:\n  {}", .0.len(), .0.join("\n  "))]
    BrokenRelationships(Vec<String>),
    #[error("the model is not valid: {0}")]
    Model(#[from] ModelError),
}

fn unsupported(at: impl Into<String>, message: impl Into<String>) -> ArchiError {
    ArchiError::Unsupported {
        at: at.into(),
        message: message.into(),
    }
}

// ---------------------------------------------------------------------------
// Types

/// Archi's notation classes and the Motif types they become.
const NOTATION: &[(&str, &str, &str)] = &[
    (
        ARCHI_NS,
        "ArchimateDiagramModel",
        "archimate:ArchimateDiagramModel",
    ),
    (ARCHI_NS, "DiagramObject", "archimate:DiagramObject"),
    (ARCHI_NS, "Group", "archimate:Group"),
    (ARCHI_NS, "Note", "archimate:Note"),
    (
        ARCHI_NS,
        "DiagramModelReference",
        "archimate:DiagramModelReference",
    ),
    (ARCHI_NS, "DiagramModelImage", "archimate:DiagramModelImage"),
    (ARCHI_NS, "Connection", "archimate:Connection"),
    (
        ARCHI_NS,
        "DiagramModelConnection",
        "archimate:DiagramModelConnection",
    ),
    (ARCHI_NS, "SketchModel", "sketch:SketchModel"),
    (ARCHI_NS, "SketchModelSticky", "sketch:Sticky"),
    (ARCHI_NS, "SketchModelActor", "sketch:Actor"),
    (CANVAS_NS, "CanvasModel", "canvas:CanvasModel"),
    (CANVAS_NS, "CanvasModelBlock", "canvas:Block"),
    (CANVAS_NS, "CanvasModelSticky", "canvas:Sticky"),
    (CANVAS_NS, "CanvasModelImage", "canvas:Image"),
    (CANVAS_NS, "CanvasModelConnection", "canvas:Connection"),
];

/// The type of a line written without `xsi:type`.
const DEFAULT_LINE: &str = "archimate:DiagramModelConnection";

fn to_motif(ns: &str, local: &str) -> TypeRef {
    NOTATION
        .iter()
        .find(|(n, l, _)| *n == ns && *l == local)
        .map(|(_, _, m)| TypeRef::parse(m).expect("valid notation type"))
        .unwrap_or_else(|| motif_archimate::t(local))
}

/// The Archi namespace and class for a Motif type.
fn to_archi(ty: &TypeRef) -> Result<(&'static str, String), ArchiError> {
    if let Some((ns, l, _)) = NOTATION.iter().find(|(_, _, m)| *m == ty.as_str()) {
        return Ok((ns, l.to_string()));
    }
    if ty.package() == "archimate" {
        return Ok((ARCHI_NS, ty.local_name().to_string()));
    }
    Err(unsupported(
        ty.as_str(),
        "this type has no equivalent in Archi",
    ))
}

// ---------------------------------------------------------------------------
// Reading

/// Property recording a relationship's type before [`ImportOptions::repair`]
/// turned it into an association.
pub const REPAIRED_FROM: &str = "motif:repaired-from";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImportOptions {
    /// Turn relationships that break ArchiMate's rules into associations,
    /// recording the original type in a [`REPAIRED_FROM`] property. Off by
    /// default: such models are refused with a list of what is wrong.
    pub repair: bool,
}

/// Read a `.archimate` file (plain XML or zipped with images) into a new
/// model. The registry must hold the ArchiMate, sketch and canvas packages
/// (see [`motif_archimate::registry`]).
pub fn import(bytes: &[u8], registry: Arc<Registry>, actor: &Actor) -> Result<Model, ArchiError> {
    import_with(bytes, registry, actor, ImportOptions::default())
}

pub fn import_with(
    bytes: &[u8],
    registry: Arc<Registry>,
    actor: &Actor,
    options: ImportOptions,
) -> Result<Model, ArchiError> {
    let (xml_bytes, images) = if bytes.starts_with(b"PK\x03\x04") {
        unzip(bytes)?
    } else {
        (bytes.to_vec(), BTreeMap::new())
    };
    let root = xml::parse(&xml_bytes).map_err(ArchiError::Xml)?;
    let mut reader = Importer::new(&root, &registry)?;
    let mut meta = reader.model(&root)?;
    meta.folders = std::mem::take(&mut reader.folders);

    let mut concepts = std::mem::take(&mut reader.concepts);
    check_relationships(&registry, &mut concepts, options.repair)?;
    let mut commands = order_concepts(concepts)?;
    commands.extend(
        reader
            .views
            .drain(..)
            .map(|v| Command::CreateView(Box::new(v))),
    );
    for (path, bytes) in images {
        commands.push(Command::SetImage {
            path,
            bytes: Some(bytes.into()),
        });
    }
    commands.push(Command::SetMeta(Box::new(meta)));
    let mut model = Model::new(registry);
    model.apply(actor, commands)?;
    model.clear_history();
    Ok(model)
}

/// Find relationships the rules forbid, and either list them or repair them.
fn check_relationships(
    registry: &Registry,
    concepts: &mut [Concept],
    repair: bool,
) -> Result<(), ArchiError> {
    let types: HashMap<ObjectId, TypeRef> = concepts
        .iter()
        .map(|c| (c.id.clone(), c.ty.clone()))
        .collect();
    let association = motif_archimate::t("AssociationRelationship");
    let mut broken = vec![];
    for c in concepts.iter_mut() {
        let Some(e) = &c.endpoints else { continue };
        let (Some(s), Some(t)) = (types.get(&e.source), types.get(&e.target)) else {
            continue; // reported when the relationship is ordered
        };
        if registry.check_relationship(&c.ty, s, t).is_ok() {
            continue;
        }
        let what = format!(
            "`{}`: {} from {} to {}",
            c.id,
            c.ty.local_name(),
            s.local_name(),
            t.local_name()
        );
        if repair && registry.check_relationship(&association, s, t).is_ok() {
            c.properties.push(Property {
                key: REPAIRED_FROM.into(),
                value: c.ty.local_name().into(),
            });
            c.ty = association.clone();
            c.attributes.clear();
        } else {
            broken.push(what);
        }
    }
    if broken.is_empty() {
        Ok(())
    } else {
        Err(ArchiError::BrokenRelationships(broken))
    }
}

/// An archive's `model.xml` and its images by path.
type Unzipped = (Vec<u8>, BTreeMap<String, Vec<u8>>);

fn unzip(bytes: &[u8]) -> Result<Unzipped, ArchiError> {
    let zerr = |e: zip::result::ZipError| ArchiError::Zip(e.to_string());
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(zerr)?;
    let mut xml = None;
    let mut images = BTreeMap::new();
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(zerr)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().to_string();
        let mut data = Vec::new();
        f.read_to_end(&mut data)
            .map_err(|e| ArchiError::Zip(e.to_string()))?;
        if name == MODEL_XML {
            xml = Some(data);
        } else if name.starts_with("images/") && motif_model::image_path_ok(&name) {
            images.insert(name, data);
        } else {
            return Err(unsupported(
                format!("archive entry `{name}`"),
                "Archi archives hold only model.xml and images/",
            ));
        }
    }
    let xml = xml.ok_or_else(|| ArchiError::Zip(format!("no {MODEL_XML} in the archive")))?;
    Ok((xml, images))
}

/// Elements first, then relationships once their ends exist (relationships
/// may connect to relationships).
fn order_concepts(concepts: Vec<Concept>) -> Result<Vec<Command>, ArchiError> {
    let ids: HashSet<ObjectId> = concepts.iter().map(|c| c.id.clone()).collect();
    let (mut ready, mut pending): (Vec<_>, Vec<_>) =
        concepts.into_iter().partition(|c| c.endpoints.is_none());
    let mut known: HashSet<ObjectId> = ready.iter().map(|c| c.id.clone()).collect();
    while !pending.is_empty() {
        let before = pending.len();
        let (now, later): (Vec<_>, Vec<_>) = pending.into_iter().partition(|r| {
            let e = r.endpoints.as_ref().expect("relationship");
            known.contains(&e.source) && known.contains(&e.target)
        });
        known.extend(now.iter().map(|c| c.id.clone()));
        ready.extend(now);
        pending = later;
        if pending.len() == before {
            let r = &pending[0];
            let e = r.endpoints.as_ref().expect("relationship");
            let missing = if ids.contains(&e.source) {
                &e.target
            } else {
                &e.source
            };
            return Err(unsupported(
                format!("relationship `{}`", r.id),
                format!(
                    "its end `{missing}` is not in the model, or the relationships form a loop"
                ),
            ));
        }
    }
    Ok(ready
        .into_iter()
        .map(|c| Command::Create(Box::new(c)))
        .collect())
}

/// Attributes of one XML element, ticked off as they are read.
struct Attrs<'a> {
    node: &'a Node,
    used: Vec<bool>,
}

impl<'a> Attrs<'a> {
    fn new(node: &'a Node) -> Self {
        Attrs {
            node,
            used: vec![false; node.attrs.len()],
        }
    }

    fn take(&mut self, key: &str) -> Option<String> {
        let i = self.node.attrs.iter().position(|(k, _)| k == key)?;
        self.used[i] = true;
        Some(self.node.attrs[i].1.clone())
    }

    fn require(&mut self, key: &str, at: &str) -> Result<String, ArchiError> {
        self.take(key)
            .ok_or_else(|| unsupported(at, format!("missing `{key}`")))
    }

    fn rest(self) -> impl Iterator<Item = (&'a String, &'a String)> {
        self.node
            .attrs
            .iter()
            .zip(self.used)
            .filter(|(_, used)| !used)
            .map(|((k, v), _)| (k, v))
    }

    /// Refuse anything not read.
    fn finish(self, at: &str) -> Result<(), ArchiError> {
        match self.rest().next() {
            Some((k, _)) => Err(unsupported(at, format!("unknown attribute `{k}`"))),
            None => Ok(()),
        }
    }
}

struct Importer<'r> {
    registry: &'r Registry,
    /// Namespace prefixes declared on the root.
    prefixes: HashMap<String, String>,
    xsi_type: String,
    concepts: Vec<Concept>,
    views: Vec<View>,
    folders: Vec<Folder>,
}

fn property(n: &Node, at: &str, key_attr: &str) -> Result<Property, ArchiError> {
    let mut a = Attrs::new(n);
    let p = Property {
        key: a.take(key_attr).unwrap_or_default(),
        value: a.take("value").unwrap_or_default(),
    };
    a.finish(at)?;
    Ok(p)
}

fn text(n: &Node) -> String {
    n.text.clone().unwrap_or_default()
}

/// An element holding only text, such as `documentation` or `content`.
fn is_text(n: &Node) -> bool {
    n.attrs.is_empty() && n.children.is_empty()
}

fn int(v: &str, at: &str) -> Result<i32, ArchiError> {
    v.parse()
        .map_err(|_| unsupported(at, format!("`{v}` is not a whole number")))
}

impl<'r> Importer<'r> {
    fn new(root: &Node, registry: &'r Registry) -> Result<Self, ArchiError> {
        let prefixes: HashMap<String, String> = root
            .attrs
            .iter()
            .filter_map(|(k, v)| k.strip_prefix("xmlns:").map(|p| (p.to_string(), v.clone())))
            .collect();
        let (prefix, local) = root.name.split_once(':').unwrap_or(("", &root.name));
        let ns = prefixes.get(prefix).map(String::as_str).unwrap_or("");
        if local != "model" || ns != ARCHI_NS {
            return Err(ArchiError::NotArchi(format!(
                "the root element is `{}` in namespace `{ns}`, expected `model` in `{ARCHI_NS}`",
                root.name
            )));
        }
        let xsi = prefixes
            .iter()
            .find(|(_, v)| *v == XSI_NS)
            .map(|(k, _)| k.clone())
            .unwrap_or_else(|| "xsi".into());
        Ok(Importer {
            registry,
            prefixes,
            xsi_type: format!("{xsi}:type"),
            concepts: vec![],
            views: vec![],
            folders: vec![],
        })
    }

    /// Resolve `xsi:type`, e.g. `archimate:BusinessActor`.
    fn type_of(&self, a: &mut Attrs, at: &str) -> Result<Option<TypeRef>, ArchiError> {
        let Some(qname) = a.take(&self.xsi_type) else {
            return Ok(None);
        };
        let (prefix, local) = qname
            .split_once(':')
            .ok_or_else(|| unsupported(at, format!("type `{qname}` has no namespace")))?;
        let ns = self.prefixes.get(prefix).ok_or_else(|| {
            unsupported(at, format!("namespace prefix `{prefix}` is not declared"))
        })?;
        if ns != ARCHI_NS && ns != CANVAS_NS {
            return Err(unsupported(at, format!("unknown namespace `{ns}`")));
        }
        let ty = to_motif(ns, local);
        if self.registry.concept(&ty).is_err() {
            return Err(unsupported(
                at,
                format!("`{qname}` is not a type Motif knows"),
            ));
        }
        Ok(Some(ty))
    }

    fn model(&mut self, root: &Node) -> Result<ModelMeta, ArchiError> {
        let at = "model";
        let mut a = Attrs::new(root);
        let version = a.take("version");
        check_version(version.as_deref())?;
        let mut meta = ModelMeta {
            id: a.take("id").unwrap_or_default(),
            name: a.take("name").unwrap_or_default(),
            source_version: version,
            ..Default::default()
        };
        a.take(&self.xsi_type);
        for (k, _) in a.rest() {
            if !k.starts_with("xmlns:") {
                return Err(unsupported(at, format!("unknown attribute `{k}`")));
            }
        }
        for c in &root.children {
            match c.name.as_str() {
                "folder" => {
                    let f = self.folder(c)?;
                    self.folders.push(f);
                }
                "purpose" if is_text(c) => meta.purpose = text(c),
                "property" => meta.properties.push(property(c, at, "key")?),
                "feature" => meta.features.push(property(c, at, "name")?),
                "profile" => meta.specialisations.push(self.profile(c)?),
                "metadata" => {
                    for e in &c.children {
                        if e.name != "entry" {
                            return Err(unsupported(
                                "model metadata",
                                format!("unknown `{}`", e.name),
                            ));
                        }
                        meta.metadata.push(property(e, "model metadata", "key")?);
                    }
                }
                other => return Err(unsupported(at, format!("unknown element `{other}`"))),
            }
        }
        Ok(meta)
    }

    fn profile(&self, n: &Node) -> Result<Specialisation, ArchiError> {
        let mut a = Attrs::new(n);
        let id = a.require("id", "specialisation")?;
        let at = format!("specialisation `{id}`");
        let concept_type = a.require("conceptType", &at)?;
        let s = Specialisation {
            name: a.take("name").unwrap_or_default(),
            concept_type: motif_archimate::t(&concept_type),
            image_path: a.take("imagePath"),
            features: n
                .children
                .iter()
                .map(|c| match c.name.as_str() {
                    "feature" => property(c, &at, "name"),
                    other => Err(unsupported(&at, format!("unknown element `{other}`"))),
                })
                .collect::<Result<_, _>>()?,
            id,
        };
        a.finish(&at)?;
        if self.registry.concept(&s.concept_type).is_err() {
            return Err(unsupported(
                at,
                format!("unknown concept type `{concept_type}`"),
            ));
        }
        Ok(s)
    }

    fn folder(&mut self, n: &Node) -> Result<Folder, ArchiError> {
        let mut a = Attrs::new(n);
        let id = a.require("id", "folder")?;
        let at = format!("folder `{id}`");
        let mut f = Folder {
            name: a.take("name").unwrap_or_default(),
            kind: a.take("type"),
            documentation: String::new(),
            properties: vec![],
            features: vec![],
            folders: vec![],
            items: vec![],
            id,
        };
        a.finish(&at)?;
        for c in &n.children {
            match c.name.as_str() {
                "folder" => f.folders.push(self.folder(c)?),
                "element" => f.items.push(self.element(c)?),
                "documentation" if is_text(c) => f.documentation = text(c),
                "property" => f.properties.push(property(c, &at, "key")?),
                "feature" => f.features.push(property(c, &at, "name")?),
                other => return Err(unsupported(&at, format!("unknown element `{other}`"))),
            }
        }
        Ok(f)
    }

    /// A concept or a view.
    fn element(&mut self, n: &Node) -> Result<ObjectId, ArchiError> {
        let mut a = Attrs::new(n);
        let id = ObjectId(a.require("id", "element")?);
        let at = format!("element `{id}`");
        let ty = self
            .type_of(&mut a, &at)?
            .ok_or_else(|| unsupported(&at, "missing type"))?;
        let kind = self.registry.concept(&ty).expect("checked").kind;
        match kind {
            ConceptKind::Element | ConceptKind::Relationship => {
                let c = self.concept(n, a, id.clone(), ty, kind, &at)?;
                self.concepts.push(c);
            }
            ConceptKind::Diagram => {
                let v = self.view(n, a, id.clone(), ty, &at)?;
                self.views.push(v);
            }
            _ => {
                return Err(unsupported(
                    at,
                    format!("`{ty}` belongs on a view, not in a folder"),
                ))
            }
        }
        Ok(id)
    }

    fn concept(
        &self,
        n: &Node,
        mut a: Attrs,
        id: ObjectId,
        ty: TypeRef,
        kind: ConceptKind,
        at: &str,
    ) -> Result<Concept, ArchiError> {
        let mut c = Concept::element(ty.clone(), a.take("name").unwrap_or_default()).with_id(id);
        if kind == ConceptKind::Relationship {
            c.endpoints = Some(Endpoints {
                source: ObjectId(a.require("source", at)?),
                target: ObjectId(a.require("target", at)?),
            });
        }
        c.specialisation = a.take("profiles");
        for def in self.registry.properties(&ty) {
            let Some(raw) = a.take(&def.name) else {
                continue;
            };
            let value = match (ty.local_name(), def.name.as_str()) {
                ("AccessRelationship", "accessType") => {
                    let i = int(&raw, at)? as usize;
                    let lit = motif_archimate::ACCESS_TYPES
                        .get(i)
                        .ok_or_else(|| unsupported(at, format!("unknown access type {raw}")))?;
                    Value::String(lit.to_string())
                }
                _ => match &def.value_type {
                    motif_meta::ValueType::Boolean => Value::Boolean(raw == "true"),
                    motif_meta::ValueType::Integer => Value::Integer(int(&raw, at)?.into()),
                    _ => Value::String(raw),
                },
            };
            // Archi leaves defaults out; so does Motif.
            if def.default.as_ref() != Some(&value) {
                c.attributes.insert(def.name.clone(), value);
            }
        }
        a.finish(at)?;
        for ch in &n.children {
            match ch.name.as_str() {
                "documentation" if is_text(ch) => c.documentation = text(ch),
                "property" => c.properties.push(property(ch, at, "key")?),
                "feature" => c.features.push(property(ch, at, "name")?),
                other => return Err(unsupported(at, format!("unknown element `{other}`"))),
            }
        }
        Ok(c)
    }

    fn view(
        &self,
        n: &Node,
        mut a: Attrs,
        id: ObjectId,
        ty: TypeRef,
        at: &str,
    ) -> Result<View, ArchiError> {
        let mut v = View::new(id, ty, a.take("name").unwrap_or_default());
        v.viewpoint = a.take("viewpoint").filter(|s| !s.is_empty());
        v.style = a.rest().map(|(k, v)| (k.clone(), v.clone())).collect();
        for c in &n.children {
            match c.name.as_str() {
                "child" => v.children.push(self.shape(c, at)?),
                "documentation" if is_text(c) => v.documentation = text(c),
                "property" => v.properties.push(property(c, at, "key")?),
                "feature" => v.features.push(property(c, at, "name")?),
                _ if is_text(c) => {
                    v.texts.insert(c.name.clone(), text(c));
                }
                other => return Err(unsupported(at, format!("unknown element `{other}`"))),
            }
        }
        if let Some(vp) = take_feature(&mut v.features, F_VIEWPOINT) {
            v.viewpoint = Some(vp);
        }
        if let Some(r) = take_feature(&mut v.features, F_REPRESENTATION)
            .as_deref()
            .and_then(Representation::parse)
        {
            v.representation = r;
        }
        if let Some(p) = take_feature(&mut v.features, F_PACKS) {
            v.packs = p
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
        }
        Ok(v)
    }

    fn shape(&self, n: &Node, view_at: &str) -> Result<ViewObject, ArchiError> {
        let mut a = Attrs::new(n);
        let id = ObjectId(a.require("id", view_at)?);
        let at = format!("{view_at}, shape `{id}`");
        let ty = self
            .type_of(&mut a, &at)?
            .ok_or_else(|| unsupported(&at, "missing type"))?;
        let mut o = ViewObject {
            name: a.take("name").unwrap_or_default(),
            concept: a.take("archimateElement").map(ObjectId),
            view_ref: a.take("model").map(ObjectId),
            bounds: None,
            style: BTreeMap::new(),
            picture: None,
            texts: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            children: vec![],
            connections: vec![],
            id,
            ty,
        };
        a.take("targetConnections");
        o.style = a.rest().map(|(k, v)| (k.clone(), v.clone())).collect();
        for c in &n.children {
            match c.name.as_str() {
                "bounds" => o.bounds = Some(bounds(c, &at)?),
                "child" => o.children.push(self.shape(c, view_at)?),
                "sourceConnection" => o.connections.push(self.line(c, view_at)?),
                "property" => o.properties.push(property(c, &at, "key")?),
                "feature" => o.features.push(property(c, &at, "name")?),
                _ if is_text(c) => {
                    o.texts.insert(c.name.clone(), text(c));
                }
                other => return Err(unsupported(at, format!("unknown element `{other}`"))),
            }
        }
        if let Some(i) = o.features.iter().position(|f| f.key == F_PICTURE) {
            // A value this build does not know stays as a plain feature.
            if let Some(p) = picture_from(&o.features[i].value) {
                o.picture = Some(p);
                o.features.remove(i);
            }
        }
        Ok(o)
    }

    fn line(&self, n: &Node, view_at: &str) -> Result<ViewConnection, ArchiError> {
        let mut a = Attrs::new(n);
        let id = ObjectId(a.require("id", view_at)?);
        let at = format!("{view_at}, line `{id}`");
        let ty = self
            .type_of(&mut a, &at)?
            .unwrap_or_else(|| TypeRef::parse(DEFAULT_LINE).expect("valid"));
        let mut l = ViewConnection {
            name: a.take("name").unwrap_or_default(),
            source: ObjectId(a.require("source", &at)?),
            target: ObjectId(a.require("target", &at)?),
            relationship: a.take("archimateRelationship").map(ObjectId),
            bendpoints: vec![],
            style: BTreeMap::new(),
            texts: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            connections: vec![],
            id,
            ty,
        };
        a.take("targetConnections");
        l.style = a.rest().map(|(k, v)| (k.clone(), v.clone())).collect();
        for c in &n.children {
            match c.name.as_str() {
                "bendpoint" => l.bendpoints.push(bendpoint(c, &at)?),
                "sourceConnection" => l.connections.push(self.line(c, view_at)?),
                "property" => l.properties.push(property(c, &at, "key")?),
                "feature" => l.features.push(property(c, &at, "name")?),
                _ if is_text(c) => {
                    l.texts.insert(c.name.clone(), text(c));
                }
                other => return Err(unsupported(at, format!("unknown element `{other}`"))),
            }
        }
        Ok(l)
    }
}

fn bounds(n: &Node, at: &str) -> Result<Bounds, ArchiError> {
    let mut a = Attrs::new(n);
    let mut get = |k: &str| a.take(k).map(|v| int(&v, at)).transpose();
    let b = Bounds {
        x: get("x")?,
        y: get("y")?,
        width: get("width")?,
        height: get("height")?,
    };
    a.finish(at)?;
    Ok(b)
}

fn bendpoint(n: &Node, at: &str) -> Result<Bendpoint, ArchiError> {
    let mut a = Attrs::new(n);
    let mut get = |k: &str| a.take(k).map(|v| int(&v, at)).transpose();
    let b = Bendpoint {
        start_x: get("startX")?,
        start_y: get("startY")?,
        end_x: get("endX")?,
        end_y: get("endY")?,
    };
    a.finish(at)?;
    Ok(b)
}

fn check_version(version: Option<&str>) -> Result<(), ArchiError> {
    let v = version.unwrap_or("");
    let major: Option<u32> = v.split('.').next().and_then(|m| m.parse().ok());
    match major {
        Some(m) if m > 5 => Err(ArchiError::TooNew(v.into())),
        Some(m) if m >= 4 => Ok(()),
        _ => Err(ArchiError::TooOld(if v.is_empty() {
            "none".into()
        } else {
            v.into()
        })),
    }
}

// ---------------------------------------------------------------------------
// Writing

/// Write the model as Archi reads it: plain XML, or a zip with `model.xml`
/// and `images/` when the model has images. Only what the actor may read is
/// written. Concepts and views not filed in a folder go into Archi's
/// standard top-level folders.
pub fn export(model: &Model, actor: &Actor) -> Result<Vec<u8>, ArchiError> {
    let root = export_xml(model, actor)?;
    let xml = xml::write(&root);
    let images: Vec<_> = model.images().iter().collect();
    if images.is_empty() {
        return Ok(xml);
    }
    let zerr = |e: zip::result::ZipError| ArchiError::Zip(e.to_string());
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    w.start_file(MODEL_XML, opts).map_err(zerr)?;
    w.write_all(&xml)
        .map_err(|e| ArchiError::Zip(e.to_string()))?;
    for (path, bytes) in images {
        w.start_file(path.as_str(), opts).map_err(zerr)?;
        w.write_all(bytes)
            .map_err(|e| ArchiError::Zip(e.to_string()))?;
    }
    Ok(w.finish().map_err(zerr)?.into_inner())
}

/// The model as an Archi XML tree.
pub fn export_xml(model: &Model, actor: &Actor) -> Result<Node, ArchiError> {
    let meta = model.meta();
    let concepts: HashMap<&ObjectId, &Concept> = model.visible(actor).map(|c| (&c.id, c)).collect();
    let views: HashMap<&ObjectId, &View> = model.visible_views(actor).map(|v| (&v.id, v)).collect();

    let mut uses_canvas = false;
    for v in views.values() {
        uses_canvas |= v.ty.package() == "canvas";
    }
    let mut root = Node::new("archimate:model")
        .with("xmlns:xsi", XSI_NS)
        .with("xmlns:archimate", ARCHI_NS);
    if uses_canvas {
        root.set("xmlns:canvas", CANVAS_NS);
    }
    if !meta.name.is_empty() {
        root.set("name", &meta.name);
    }
    if !meta.id.is_empty() {
        root.set("id", &meta.id);
    }
    root.set(
        "version",
        meta.source_version
            .as_deref()
            .unwrap_or(ARCHI_MODEL_VERSION),
    );

    // File everything into folders; unfiled objects go to the standard ones.
    let mut folders = meta.folders.clone();
    let mut filed = HashSet::new();
    fn collect<'a>(fs: &'a [Folder], out: &mut HashSet<&'a ObjectId>) {
        for f in fs {
            out.extend(f.items.iter());
            collect(&f.folders, out);
        }
    }
    collect(&meta.folders, &mut filed);
    let mut unfiled: Vec<(&'static str, ObjectId)> = vec![];
    for c in model.visible(actor) {
        if !filed.contains(&c.id) {
            unfiled.push((default_folder(model.registry(), c), c.id.clone()));
        }
    }
    for v in model.visible_views(actor) {
        if !filed.contains(&v.id) {
            unfiled.push(("diagrams", v.id.clone()));
        }
    }
    for (kind, id) in unfiled {
        let i = match folders.iter().position(|f| f.kind.as_deref() == Some(kind)) {
            Some(i) => i,
            None => {
                folders.push(Folder {
                    id: ObjectId::new().0,
                    name: folder_name(kind).into(),
                    kind: Some(kind.into()),
                    documentation: String::new(),
                    properties: vec![],
                    features: vec![],
                    folders: vec![],
                    items: vec![],
                });
                folders.len() - 1
            }
        };
        folders[i].items.push(id);
    }

    let w = Writer {
        concepts,
        views,
        registry: model.registry(),
    };
    for f in &folders {
        root.children.push(w.folder(f)?);
    }
    features(&mut root, &meta.features);
    if !meta.purpose.is_empty() {
        root.children
            .push(Node::text_node("purpose", &meta.purpose));
    }
    properties(&mut root, &meta.properties);
    if !meta.metadata.is_empty() {
        let mut m = Node::new("metadata");
        for p in &meta.metadata {
            m.children.push(
                Node::new("entry")
                    .with("key", &p.key)
                    .with("value", &p.value),
            );
        }
        root.children.push(m);
    }
    for s in &meta.specialisations {
        let mut p = Node::new("profile")
            .with("name", &s.name)
            .with("id", &s.id)
            .with("conceptType", s.concept_type.local_name());
        if let Some(i) = &s.image_path {
            p.set("imagePath", i);
        }
        features(&mut p, &s.features);
        root.children.push(p);
    }
    Ok(root)
}

/// Archi's standard top-level folder for a concept.
fn default_folder(registry: &Registry, c: &Concept) -> &'static str {
    if c.endpoints.is_some() {
        return "relations";
    }
    let is = |layer: &str| registry.is_a(&c.ty, &motif_archimate::t(layer));
    if is("StrategyElement") {
        "strategy"
    } else if is("BusinessElement") {
        "business"
    } else if is("ApplicationElement") {
        "application"
    } else if is("TechnologyElement") || is("PhysicalElement") {
        "technology"
    } else if is("MotivationElement") {
        "motivation"
    } else if is("ImplementationMigrationElement") {
        "implementation_migration"
    } else {
        "other"
    }
}

fn folder_name(kind: &str) -> &'static str {
    match kind {
        "strategy" => "Strategy",
        "business" => "Business",
        "application" => "Application",
        "technology" => "Technology & Physical",
        "motivation" => "Motivation",
        "implementation_migration" => "Implementation & Migration",
        "relations" => "Relations",
        "diagrams" => "Views",
        _ => "Other",
    }
}

fn properties(n: &mut Node, ps: &[Property]) {
    for p in ps {
        n.children.push(
            Node::new("property")
                .with("key", &p.key)
                .with("value", &p.value),
        );
    }
}

/// Archi features that carry Motif's picture settings.
const F_REPRESENTATION: &str = "motif:representation";
const F_PACKS: &str = "motif:packs";
const F_PICTURE: &str = "motif:picture";
/// A framework viewpoint (`naf:L2`): Archi only knows ArchiMate's own, so
/// it travels as a feature Archi keeps.
const F_VIEWPOINT: &str = "motif:viewpoint";

fn feature(key: &str, value: &str) -> Property {
    Property {
        key: key.into(),
        value: value.into(),
    }
}

fn take_feature(fs: &mut Vec<Property>, key: &str) -> Option<String> {
    let i = fs.iter().position(|f| f.key == key)?;
    Some(fs.remove(i).value)
}

/// `notation`, `picture` or `pack:<pack id>/<file in pack>`.
fn picture_from(s: &str) -> Option<PictureChoice> {
    match s {
        "notation" => Some(PictureChoice::Notation),
        "picture" => Some(PictureChoice::Picture),
        _ => {
            let (pack, file) = s.strip_prefix("pack:")?.split_once('/')?;
            (!pack.is_empty() && !file.is_empty()).then(|| PictureChoice::PackImage {
                pack: pack.into(),
                file: file.into(),
            })
        }
    }
}

fn picture_to(p: &PictureChoice) -> String {
    match p {
        PictureChoice::Notation => "notation".into(),
        PictureChoice::Picture => "picture".into(),
        PictureChoice::PackImage { pack, file } => format!("pack:{pack}/{file}"),
    }
}

fn features(n: &mut Node, fs: &[Property]) {
    for f in fs {
        n.children.push(
            Node::new("feature")
                .with("name", &f.key)
                .with("value", &f.value),
        );
    }
}

fn texts(n: &mut Node, ts: &BTreeMap<String, String>) {
    for (k, v) in ts {
        n.children.push(Node::text_node(k, v));
    }
}

fn style(n: &mut Node, s: &BTreeMap<String, String>) {
    for (k, v) in s {
        n.set(k, v);
    }
}

fn qname(ty: &TypeRef) -> Result<String, ArchiError> {
    let (ns, local) = to_archi(ty)?;
    let prefix = if ns == CANVAS_NS {
        "canvas"
    } else {
        "archimate"
    };
    Ok(format!("{prefix}:{local}"))
}

struct Writer<'m> {
    concepts: HashMap<&'m ObjectId, &'m Concept>,
    views: HashMap<&'m ObjectId, &'m View>,
    registry: &'m Registry,
}

impl Writer<'_> {
    fn folder(&self, f: &Folder) -> Result<Node, ArchiError> {
        let mut n = Node::new("folder");
        if !f.name.is_empty() {
            n.set("name", &f.name);
        }
        n.set("id", &f.id);
        if let Some(k) = &f.kind {
            n.set("type", k);
        }
        features(&mut n, &f.features);
        if !f.documentation.is_empty() {
            n.children
                .push(Node::text_node("documentation", &f.documentation));
        }
        properties(&mut n, &f.properties);
        for sub in &f.folders {
            n.children.push(self.folder(sub)?);
        }
        for id in &f.items {
            // Items the actor may not read are left out.
            if let Some(c) = self.concepts.get(id) {
                n.children.push(self.concept(c)?);
            } else if let Some(v) = self.views.get(id) {
                n.children.push(self.view(v)?);
            }
        }
        Ok(n)
    }

    fn concept(&self, c: &Concept) -> Result<Node, ArchiError> {
        let mut n = Node::new("element").with("xsi:type", qname(&c.ty)?);
        if !c.name.is_empty() {
            n.set("name", &c.name);
        }
        n.set("id", &c.id.0);
        if let Some(e) = &c.endpoints {
            n.set("source", &e.source.0);
            n.set("target", &e.target.0);
        }
        for def in self.registry.properties(&c.ty) {
            let Some(v) = c.attributes.get(&def.name) else {
                continue;
            };
            if def.default.as_ref() == Some(v) {
                continue;
            }
            let raw = match (c.ty.local_name(), def.name.as_str(), v) {
                ("AccessRelationship", "accessType", Value::String(s)) => {
                    motif_archimate::ACCESS_TYPES
                        .iter()
                        .position(|l| l == s)
                        .unwrap_or(0)
                        .to_string()
                }
                (_, _, Value::String(s)) => s.clone(),
                (_, _, Value::Integer(i)) => i.to_string(),
                (_, _, Value::Boolean(b)) => b.to_string(),
            };
            n.set(&def.name, raw);
        }
        if let Some(p) = &c.specialisation {
            n.set("profiles", p);
        }
        if !c.documentation.is_empty() {
            n.children
                .push(Node::text_node("documentation", &c.documentation));
        }
        properties(&mut n, &c.properties);
        features(&mut n, &c.features);
        Ok(n)
    }

    fn view(&self, v: &View) -> Result<Node, ArchiError> {
        let mut n = Node::new("element").with("xsi:type", qname(&v.ty)?);
        if !v.name.is_empty() {
            n.set("name", &v.name);
        }
        n.set("id", &v.id.0);
        if let Some(vp) = v.viewpoint.as_ref().filter(|vp| !vp.contains(':')) {
            n.set("viewpoint", vp);
        }
        style(&mut n, &v.style);
        // Lines ending at each shape or line, in document order.
        let mut incoming: HashMap<&ObjectId, Vec<&str>> = HashMap::new();
        for l in v.connections() {
            incoming.entry(&l.target).or_default().push(&l.id.0);
        }
        for o in &v.children {
            n.children.push(self.shape(o, &incoming)?);
        }
        if !v.documentation.is_empty() {
            n.children
                .push(Node::text_node("documentation", &v.documentation));
        }
        properties(&mut n, &v.properties);
        // Archi keeps features it does not know, so pictures survive a
        // round trip through Archi.
        let mut fs = v.features.clone();
        if v.representation != Representation::Notation {
            fs.push(feature(F_REPRESENTATION, v.representation.key()));
        }
        if !v.packs.is_empty() {
            fs.push(feature(F_PACKS, &v.packs.join(",")));
        }
        if let Some(vp) = v.viewpoint.as_ref().filter(|vp| vp.contains(':')) {
            fs.push(feature(F_VIEWPOINT, vp));
        }
        features(&mut n, &fs);
        texts(&mut n, &v.texts);
        Ok(n)
    }

    fn shape(
        &self,
        o: &ViewObject,
        incoming: &HashMap<&ObjectId, Vec<&str>>,
    ) -> Result<Node, ArchiError> {
        let mut n = Node::new("child").with("xsi:type", qname(&o.ty)?);
        n.set("id", &o.id.0);
        if !o.name.is_empty() {
            n.set("name", &o.name);
        }
        if let Some(t) = incoming.get(&o.id) {
            n.set("targetConnections", t.join(" "));
        }
        if let Some(c) = &o.concept {
            n.set("archimateElement", &c.0);
        }
        if let Some(r) = &o.view_ref {
            n.set("model", &r.0);
        }
        style(&mut n, &o.style);
        if let Some(b) = &o.bounds {
            let mut bn = Node::new("bounds");
            for (k, v) in [
                ("x", b.x),
                ("y", b.y),
                ("width", b.width),
                ("height", b.height),
            ] {
                if let Some(v) = v {
                    bn.set(k, v.to_string());
                }
            }
            n.children.push(bn);
        }
        for l in &o.connections {
            n.children.push(self.line(l, incoming)?);
        }
        for c in &o.children {
            n.children.push(self.shape(c, incoming)?);
        }
        properties(&mut n, &o.properties);
        let mut fs = o.features.clone();
        if let Some(p) = &o.picture {
            fs.push(feature(F_PICTURE, &picture_to(p)));
        }
        features(&mut n, &fs);
        texts(&mut n, &o.texts);
        Ok(n)
    }

    fn line(
        &self,
        l: &ViewConnection,
        incoming: &HashMap<&ObjectId, Vec<&str>>,
    ) -> Result<Node, ArchiError> {
        let mut n = Node::new("sourceConnection");
        if l.ty.as_str() != DEFAULT_LINE {
            n.set("xsi:type", qname(&l.ty)?);
        }
        n.set("id", &l.id.0);
        if !l.name.is_empty() {
            n.set("name", &l.name);
        }
        if let Some(t) = incoming.get(&l.id) {
            n.set("targetConnections", t.join(" "));
        }
        n.set("source", &l.source.0);
        n.set("target", &l.target.0);
        if let Some(r) = &l.relationship {
            n.set("archimateRelationship", &r.0);
        }
        style(&mut n, &l.style);
        for b in &l.bendpoints {
            let mut bn = Node::new("bendpoint");
            for (k, v) in [
                ("startX", b.start_x),
                ("startY", b.start_y),
                ("endX", b.end_x),
                ("endY", b.end_y),
            ] {
                if let Some(v) = v {
                    bn.set(k, v.to_string());
                }
            }
            n.children.push(bn);
        }
        for c in &l.connections {
            n.children.push(self.line(c, incoming)?);
        }
        properties(&mut n, &l.properties);
        features(&mut n, &l.features);
        texts(&mut n, &l.texts);
        Ok(n)
    }
}

// ---------------------------------------------------------------------------
// Comparing

/// A normal form for comparing Archi documents: namespace declarations
/// dropped, attributes sorted, `targetConnections` compared as a set, and
/// children grouped by element name (order is kept within a name, where it
/// carries meaning).
pub fn canonical(n: &Node) -> Node {
    let mut attrs: Vec<(String, String)> = n
        .attrs
        .iter()
        .filter(|(k, _)| !k.starts_with("xmlns:"))
        .map(|(k, v)| {
            if k == "targetConnections" {
                let mut ids: Vec<&str> = v.split_whitespace().collect();
                ids.sort_unstable();
                (k.clone(), ids.join(" "))
            } else {
                (k.clone(), v.clone())
            }
        })
        .collect();
    attrs.sort();
    let mut children: Vec<Node> = n.children.iter().map(canonical).collect();
    children.sort_by(|a, b| a.name.cmp(&b.name));
    Node {
        name: n.name.clone(),
        attrs,
        children,
        text: n.text.clone().filter(|t| !t.is_empty()),
    }
}

/// The first difference between two canonical trees, as a readable path.
pub fn first_difference(a: &Node, b: &Node) -> Option<String> {
    fn walk(a: &Node, b: &Node, path: &str) -> Option<String> {
        let here = format!(
            "{path}/{}{}",
            a.name,
            a.attr("id").map(|i| format!("[{i}]")).unwrap_or_default()
        );
        if a.name != b.name {
            return Some(format!("{here}: element `{}` vs `{}`", a.name, b.name));
        }
        if a.attrs != b.attrs {
            return Some(format!("{here}: attributes {:?} vs {:?}", a.attrs, b.attrs));
        }
        if a.text != b.text {
            return Some(format!("{here}: text {:?} vs {:?}", a.text, b.text));
        }
        for (x, y) in a.children.iter().zip(&b.children) {
            if let Some(d) = walk(x, y, &here) {
                return Some(d);
            }
        }
        if a.children.len() != b.children.len() {
            let names = |n: &Node| {
                n.children
                    .iter()
                    .map(|c| c.name.clone())
                    .collect::<Vec<_>>()
            };
            return Some(format!("{here}: children {:?} vs {:?}", names(a), names(b)));
        }
        None
    }
    walk(&canonical(a), &canonical(b), "")
}

/// Parse a plain or zipped `.archimate` file into its XML tree.
pub fn read_tree(bytes: &[u8]) -> Result<Node, ArchiError> {
    let xml = if bytes.starts_with(b"PK\x03\x04") {
        unzip(bytes)?.0
    } else {
        bytes.to_vec()
    };
    xml::parse(&xml).map_err(ArchiError::Xml)
}
