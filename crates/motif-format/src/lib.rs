//! The on-disk model format: a folder that Git versions directly, with one
//! small file per object so Git merges object by object and diffs read cleanly.
//!
//! ```text
//! model/
//!   motif.json              manifest: model id and name, metamodel packages, codecs
//!   model.json              model-level details: purpose, folders, specialisations
//!   elements/<id>.json      one file per element
//!   relationships/<id>.json one file per relationship
//!   views/<id>.json         one file per view, with its shapes and lines
//!   assets/<path>           images, byte for byte
//! ```
//!
//! Objects are written and read through an [`ObjectCodec`]. Milestone 1 ships
//! [`JsonCodec`]; a ZTDF codec will later wrap labelled objects in encrypted
//! envelopes without changing anything above this layer.

pub mod provenance;

use motif_meta::ConceptKind;
use motif_model::security::{Actor, SecurityLabel};
use motif_model::view::{ModelMeta, View};
use motif_model::{Command, Concept, Model, ModelError};
pub use provenance::{provenance, Provenance};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const MANIFEST: &str = "motif.json";
pub const FORMAT_VERSION: u32 = 1;
const ELEMENTS: &str = "elements";
const RELATIONSHIPS: &str = "relationships";
const VIEWS: &str = "views";
const ASSETS: &str = "assets";
const META: &str = "model.json";

#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path}: {source}")]
    Json {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("{0}: not a Motif model (no {MANIFEST})")]
    NotAModel(PathBuf),
    #[error("model format version {0} is newer than this build supports ({FORMAT_VERSION})")]
    TooNew(u32),
    #[error("model needs metamodel package `{prefix}` {version}, which is not loaded")]
    MissingPackage { prefix: String, version: String },
    #[error("model needs `{prefix}` {needed}, but {loaded} is loaded")]
    PackageVersion {
        prefix: String,
        needed: String,
        loaded: String,
    },
    #[error("no codec for `{0}` files")]
    UnknownCodec(String),
    #[error("relationships with missing endpoints: {0:?}")]
    DanglingRelationships(Vec<String>),
    #[error(transparent)]
    Model(#[from] ModelError),
}

/// Encodes and decodes one object file. Codecs are chosen per object, so a
/// labelled object can be sealed while the rest of the model stays plain.
pub trait ObjectCodec: Send + Sync {
    /// Stable identifier recorded in the manifest, e.g. `json` or `ztdf`.
    fn id(&self) -> &str;
    /// File extension for objects written with this codec.
    fn extension(&self) -> &str;
    fn encode(&self, concept: &Concept, label: Option<&SecurityLabel>) -> Result<Vec<u8>, String>;
    fn decode(&self, bytes: &[u8]) -> Result<Concept, String>;
}

/// Plain, deterministic, pretty-printed JSON with a trailing newline.
#[derive(Clone, Copy, Debug, Default)]
pub struct JsonCodec;

impl ObjectCodec for JsonCodec {
    fn id(&self) -> &str {
        "json"
    }
    fn extension(&self) -> &str {
        "json"
    }
    fn encode(&self, concept: &Concept, _: Option<&SecurityLabel>) -> Result<Vec<u8>, String> {
        let mut out = serde_json::to_vec_pretty(concept).map_err(|e| e.to_string())?;
        out.push(b'\n');
        Ok(out)
    }
    fn decode(&self, bytes: &[u8]) -> Result<Concept, String> {
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackageRef {
    pub prefix: String,
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub packages: Vec<PackageRef>,
    /// Codecs used by object files in this model.
    pub codecs: BTreeSet<String>,
}

/// Reads and writes model folders. Holds the available codecs and the rule
/// for which codec seals which object.
pub struct Store {
    codecs: Vec<Box<dyn ObjectCodec>>,
    choose: Box<dyn Fn(&Concept) -> usize + Send + Sync>,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            codecs: vec![Box::new(JsonCodec)],
            choose: Box::new(|_| 0),
        }
    }
}

impl Store {
    /// Add a codec and the rule for choosing among all registered codecs
    /// (by index, in registration order).
    pub fn with_codec(
        mut self,
        codec: Box<dyn ObjectCodec>,
        choose: impl Fn(&Concept) -> usize + Send + Sync + 'static,
    ) -> Self {
        self.codecs.push(codec);
        self.choose = Box::new(choose);
        self
    }

    /// Write every object the actor can read. Files for objects that no
    /// longer exist are removed, so the folder mirrors the model exactly.
    pub fn save(&self, model: &Model, actor: &Actor, dir: &Path) -> Result<(), FormatError> {
        let meta = model.meta();
        let mut used_codecs = BTreeSet::new();
        let mut written: HashSet<PathBuf> = HashSet::new();
        for sub in [ELEMENTS, RELATIONSHIPS, VIEWS, ASSETS] {
            mkdir(&dir.join(sub))?;
        }
        for c in model.visible(actor) {
            let codec = &self.codecs[(self.choose)(c).min(self.codecs.len() - 1)];
            let sub = if c.endpoints.is_some() {
                RELATIONSHIPS
            } else {
                ELEMENTS
            };
            let path = dir
                .join(sub)
                .join(format!("{}.{}", file_stem(&c.id.0), codec.extension()));
            let bytes = codec
                .encode(c, c.label.as_ref())
                .map_err(|e| FormatError::UnknownCodec(format!("{}: {e}", codec.id())))?;
            write_if_changed(&path, &bytes)?;
            used_codecs.insert(codec.id().to_string());
            written.insert(path);
        }
        // Views are plain JSON for now; a sealing codec for labelled views
        // arrives with ZTDF.
        for v in model.visible_views(actor) {
            let path = dir.join(VIEWS).join(format!("{}.json", file_stem(&v.id.0)));
            write_if_changed(&path, &to_json(&path, v)?)?;
            written.insert(path);
        }
        for (rel, bytes) in model.images() {
            let path = dir.join(ASSETS).join(rel);
            if let Some(parent) = path.parent() {
                mkdir(parent)?;
            }
            write_if_changed(&path, bytes)?;
            written.insert(path);
        }
        for sub in [ELEMENTS, RELATIONSHIPS, VIEWS, ASSETS] {
            for entry in walk(&dir.join(sub))? {
                if !written.contains(&entry) {
                    fs::remove_file(&entry).map_err(|e| io(&entry, e))?;
                }
            }
        }
        let mpath = dir.join(META);
        write_if_changed(&mpath, &to_json(&mpath, meta)?)?;
        let manifest = Manifest {
            format: FORMAT_VERSION,
            id: meta.id.clone(),
            name: meta.name.clone(),
            packages: used_packages(model, actor)
                .map(|p| PackageRef {
                    prefix: p.prefix.clone(),
                    version: p.version.clone(),
                })
                .collect(),
            codecs: used_codecs,
        };
        let path = dir.join(MANIFEST);
        write_if_changed(&path, &to_json(&path, &manifest)?)
    }

    /// Load a model folder into an empty model. Every object passes the same
    /// validation and policy checks as an interactive edit.
    pub fn load(&self, model: &mut Model, actor: &Actor, dir: &Path) -> Result<(), FormatError> {
        let mpath = dir.join(MANIFEST);
        if !mpath.exists() {
            return Err(FormatError::NotAModel(dir.to_path_buf()));
        }
        let manifest: Manifest =
            serde_json::from_slice(&read(&mpath)?).map_err(|e| json(&mpath, e))?;
        if manifest.format > FORMAT_VERSION {
            return Err(FormatError::TooNew(manifest.format));
        }
        for p in &manifest.packages {
            match model.registry().package(&p.prefix) {
                None => {
                    return Err(FormatError::MissingPackage {
                        prefix: p.prefix.clone(),
                        version: p.version.clone(),
                    })
                }
                Some(loaded) if loaded.version != p.version => {
                    return Err(FormatError::PackageVersion {
                        prefix: p.prefix.clone(),
                        needed: p.version.clone(),
                        loaded: loaded.version.clone(),
                    })
                }
                _ => {}
            }
        }

        let mut elements = Vec::new();
        let mut relationships = Vec::new();
        for (sub, out) in [
            (ELEMENTS, &mut elements),
            (RELATIONSHIPS, &mut relationships),
        ] {
            for path in read_dir(&dir.join(sub))? {
                out.push(self.decode(&path)?);
            }
        }
        // Relationships can connect to relationships, so add them once their
        // endpoints exist.
        let mut ordered: Vec<Concept> = elements;
        let mut known: HashSet<_> = ordered.iter().map(|c| c.id.clone()).collect();
        let mut pending = relationships;
        while !pending.is_empty() {
            let before = pending.len();
            let (ready, rest): (Vec<_>, Vec<_>) = pending.into_iter().partition(|r| {
                let e = r
                    .endpoints
                    .as_ref()
                    .expect("relationship files carry endpoints");
                known.contains(&e.source) && known.contains(&e.target)
            });
            known.extend(ready.iter().map(|c| c.id.clone()));
            ordered.extend(ready);
            pending = rest;
            if pending.len() == before {
                return Err(FormatError::DanglingRelationships(
                    pending.into_iter().map(|c| c.id.0).collect(),
                ));
            }
        }
        let mut commands: Vec<Command> = ordered
            .into_iter()
            .map(|c| Command::Create(Box::new(c)))
            .collect();
        for path in read_dir(&dir.join(VIEWS))? {
            let v: View = serde_json::from_slice(&read(&path)?).map_err(|e| json(&path, e))?;
            commands.push(Command::CreateView(Box::new(v)));
        }
        let assets = dir.join(ASSETS);
        for path in walk(&assets)? {
            let rel = path
                .strip_prefix(&assets)
                .expect("walked under assets")
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let bytes: Arc<[u8]> = read(&path)?.into();
            commands.push(Command::SetImage {
                path: rel,
                bytes: Some(bytes),
            });
        }
        let mpath = dir.join(META);
        let mut meta: ModelMeta = if mpath.exists() {
            serde_json::from_slice(&read(&mpath)?).map_err(|e| json(&mpath, e))?
        } else {
            ModelMeta::default()
        };
        // The manifest is authoritative for identity.
        meta.id = manifest.id;
        meta.name = manifest.name;
        commands.push(Command::SetMeta(Box::new(meta)));
        model.apply(actor, commands)?;
        model.clear_history();
        Ok(())
    }

    fn decode(&self, path: &Path) -> Result<Concept, FormatError> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let codec = self
            .codecs
            .iter()
            .find(|c| c.extension() == ext)
            .ok_or_else(|| FormatError::UnknownCodec(ext.to_string()))?;
        codec
            .decode(&read(path)?)
            .map_err(|e| FormatError::UnknownCodec(format!("{}: {e}", path.display())))
    }
}

/// Which folder objects of a kind live in. Shapes and lines live inside
/// their view's file.
pub fn folder_for(kind: ConceptKind) -> Option<&'static str> {
    match kind {
        ConceptKind::Element => Some(ELEMENTS),
        ConceptKind::Relationship => Some(RELATIONSHIPS),
        ConceptKind::Diagram => Some(VIEWS),
        ConceptKind::DiagramObject | ConceptKind::DiagramConnection => None,
    }
}

/// File names are ids with anything outside `[A-Za-z0-9._-]` percent-encoded.
pub fn file_stem(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for b in id.bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(b, b'.' | b'_' | b'-') && !(out.is_empty() && b == b'.')
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn io(path: &Path, source: std::io::Error) -> FormatError {
    FormatError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn json(path: &Path, source: serde_json::Error) -> FormatError {
    FormatError::Json {
        path: path.to_path_buf(),
        source,
    }
}

fn to_json<T: Serialize>(path: &Path, value: &T) -> Result<Vec<u8>, FormatError> {
    let mut out = serde_json::to_vec_pretty(value).map_err(|e| json(path, e))?;
    out.push(b'\n');
    Ok(out)
}

/// Every file under `path`, recursively, sorted.
fn walk(path: &Path) -> Result<Vec<PathBuf>, FormatError> {
    let mut out = read_dir(path)?;
    if path.is_dir() {
        for entry in fs::read_dir(path).map_err(|e| io(path, e))? {
            let p = entry.map_err(|e| io(path, e))?.path();
            if p.is_dir() {
                out.extend(walk(&p)?);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn mkdir(path: &Path) -> Result<(), FormatError> {
    fs::create_dir_all(path).map_err(|e| io(path, e))
}

fn read(path: &Path) -> Result<Vec<u8>, FormatError> {
    fs::read(path).map_err(|e| io(path, e))
}

fn read_dir(path: &Path) -> Result<Vec<PathBuf>, FormatError> {
    if !path.exists() {
        return Ok(vec![]);
    }
    let mut out: Vec<PathBuf> = fs::read_dir(path)
        .map_err(|e| io(path, e))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .collect();
    out.sort();
    Ok(out)
}

/// Leave untouched files alone so Git and file watchers see only real changes.
fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), FormatError> {
    if fs::read(path).ok().as_deref() == Some(bytes) {
        return Ok(());
    }
    fs::write(path, bytes).map_err(|e| io(path, e))
}

/// The packages a model actually uses: the types of its concepts and views
/// (with their supertypes) and the packages of qualified viewpoints such as
/// `naf:C1`. The manifest lists only these, so a model saved by a tool that
/// loads many languages (the CLI) still opens where only some are loaded.
fn used_packages<'m>(
    model: &'m Model,
    actor: &Actor,
) -> impl Iterator<Item = &'m Arc<motif_meta::MetamodelPackage>> {
    let registry = model.registry();
    let mut prefixes = BTreeSet::new();
    let mut types: Vec<motif_meta::TypeRef> = Vec::new();
    for c in model.visible(actor) {
        types.push(c.ty.clone());
    }
    for v in model.visible_views(actor) {
        types.push(v.ty.clone());
        if let Some(vp) = &v.viewpoint {
            if let Some((prefix, _)) = vp.split_once(':') {
                prefixes.insert(prefix.to_string());
            }
        }
    }
    let mut seen = HashSet::new();
    while let Some(ty) = types.pop() {
        if !seen.insert(ty.clone()) {
            continue;
        }
        prefixes.insert(ty.package().to_string());
        if let Ok(c) = registry.concept(&ty) {
            types.extend(c.supertypes.iter().cloned());
        }
    }
    registry
        .packages()
        .filter(move |p| prefixes.contains(&p.prefix))
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_archimate::t;
    use motif_meta::{Registry, Value};
    use motif_model::view::{Folder, PictureChoice, Representation, ViewObject};
    use motif_model::Property;
    use std::collections::BTreeMap;

    fn registry() -> Arc<Registry> {
        Arc::new(motif_archimate::registry())
    }

    fn sample(actor: &Actor) -> Model {
        let mut m = Model::new(registry());
        let mut app = Concept::element(t("ApplicationComponent"), "CRM").with_id("app/1");
        app.documentation = "Customer relationship management".into();
        app.properties = vec![Property {
            key: "owner".into(),
            value: "Sales".into(),
        }];
        let data = Concept::element(t("DataObject"), "Customer").with_id("data-1");
        let mut access =
            Concept::relationship(t("AccessRelationship"), app.id.clone(), data.id.clone())
                .with_id("rel-1");
        access
            .attributes
            .insert("accessType".into(), Value::String("read".into()));
        let note = Concept::element(t("BusinessActor"), "Auditor").with_id("actor-1");
        // An association attached to a relationship.
        let assoc = Concept::relationship(
            t("AssociationRelationship"),
            note.id.clone(),
            access.id.clone(),
        )
        .with_id("rel-2");
        let mut view = View::new("view-1", t("ArchimateDiagramModel"), "Applications");
        view.representation = Representation::Pictures;
        view.packs = vec!["everyday".into()];
        view.children.push(ViewObject {
            id: "shape-1".into(),
            ty: t("DiagramObject"),
            name: String::new(),
            bounds: None,
            concept: Some(data.id.clone()),
            view_ref: None,
            style: BTreeMap::from([("fillColor".into(), "#ffffb5".into())]),
            picture: Some(PictureChoice::PackImage {
                pack: "app6".into(),
                file: "assets/forward-base-friend.svg".into(),
            }),
            texts: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            children: vec![],
            connections: vec![],
        });
        let meta = ModelMeta {
            id: "m1".into(),
            name: "Sample".into(),
            purpose: "Testing".into(),
            folders: vec![Folder {
                id: "f1".into(),
                name: "Business".into(),
                kind: Some("business".into()),
                documentation: String::new(),
                properties: vec![],
                features: vec![],
                folders: vec![],
                items: vec!["actor-1".into()],
            }],
            ..Default::default()
        };
        let mut commands: Vec<Command> = [app, data, access, note, assoc]
            .into_iter()
            .map(|c| Command::Create(Box::new(c)))
            .collect();
        commands.push(Command::CreateView(Box::new(view)));
        commands.push(Command::SetMeta(Box::new(meta)));
        commands.push(Command::SetImage {
            path: "images/logo.png".into(),
            bytes: Some(Arc::from(&b"\x89PNG fake"[..])),
        });
        m.apply(actor, commands).unwrap();
        m
    }

    #[test]
    fn save_then_load_round_trips() {
        let actor = Actor::person("andy");
        let m = sample(&actor);
        let dir = tempfile::tempdir().unwrap();
        Store::default().save(&m, &actor, dir.path()).unwrap();
        assert!(dir.path().join("elements/app%2F1.json").exists());
        assert!(dir.path().join("views/view-1.json").exists());
        assert!(dir.path().join("assets/images/logo.png").exists());

        let mut loaded = Model::new(registry());
        Store::default()
            .load(&mut loaded, &actor, dir.path())
            .unwrap();
        assert_eq!(loaded.len(), m.len());
        for c in m.visible(&actor) {
            assert_eq!(loaded.get(&actor, &c.id).unwrap(), c);
        }
        for v in m.visible_views(&actor) {
            assert_eq!(loaded.view(&actor, &v.id).unwrap(), v);
        }
        assert_eq!(loaded.meta(), m.meta());
        assert_eq!(loaded.images(), m.images());
        assert!(loaded.history().is_empty());
    }

    #[test]
    fn saving_twice_is_byte_identical_and_removes_stale_files() {
        let actor = Actor::person("andy");
        let mut m = sample(&actor);
        let dir = tempfile::tempdir().unwrap();
        let store = Store::default();
        store.save(&m, &actor, dir.path()).unwrap();
        let snapshot = |d: &Path| -> Vec<(PathBuf, Vec<u8>)> {
            walk(d)
                .unwrap()
                .into_iter()
                .map(|p| (p.clone(), fs::read(&p).unwrap()))
                .collect()
        };
        let first = snapshot(dir.path());
        store.save(&m, &actor, dir.path()).unwrap();
        assert_eq!(first, snapshot(dir.path()));

        m.apply(
            &actor,
            vec![
                Command::Delete {
                    id: "data-1".into(),
                },
                Command::DeleteView {
                    id: "view-1".into(),
                },
                Command::SetImage {
                    path: "images/logo.png".into(),
                    bytes: None,
                },
            ],
        )
        .unwrap();
        store.save(&m, &actor, dir.path()).unwrap();
        for gone in [
            "elements/data-1.json",
            "relationships/rel-1.json",
            "views/view-1.json",
            "assets/images/logo.png",
        ] {
            assert!(!dir.path().join(gone).exists(), "{gone} left behind");
        }
    }

    #[test]
    fn loading_rejects_illegal_content() {
        let actor = Actor::person("andy");
        let dir = tempfile::tempdir().unwrap();
        Store::default()
            .save(&sample(&actor), &actor, dir.path())
            .unwrap();
        // Hand-edit a relationship into an illegal one.
        let p = dir.path().join("relationships/rel-1.json");
        let text = fs::read_to_string(&p)
            .unwrap()
            .replace("AccessRelationship", "CompositionRelationship");
        fs::write(&p, text).unwrap();
        let mut m = Model::new(registry());
        assert!(Store::default().load(&mut m, &actor, dir.path()).is_err());
        assert!(m.is_empty());
    }

    #[test]
    fn file_stems_are_safe() {
        assert_eq!(file_stem("id-abc_1.2"), "id-abc_1.2");
        assert_eq!(file_stem("a/b c"), "a%2Fb%20c");
        assert_eq!(file_stem(".hidden"), "%2Ehidden");
    }
}
