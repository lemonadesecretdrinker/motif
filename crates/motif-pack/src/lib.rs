//! Packs: folders of extra content described by a `pack.json` manifest.
//!
//! One manifest format serves every kind of pack, so image packs (how a
//! type looks, e.g. a Location drawn as a tent or a vehicle) and report
//! templates install, version and validate the same way. Packs change
//! appearance and output only: they never add types or alter meaning.
//!
//! A picture rule names a type, and may narrow it to a specialisation, a
//! property value, or both. The narrowest matching rule wins; between
//! equally narrow rules, the later pack wins. A rule may leave out the type
//! if it names a property: it then names one picture exactly (a SIDC does)
//! and beats every other rule. Two packs are built in: `everyday`, a picture
//! for every ArchiMate element type, and `vmware`, VMware's diagram icons,
//! each typed by `motif-infra` (see its `icons` module).
//!
//! ArchiSense picture packs load as they are. Their `pack.json` lists
//! `assets`; an asset with `archimate` hints (type and specialisation)
//! becomes a picture rule, narrowed by an `Affiliation` property when it is
//! not the friendly form, and an asset with a `sidc` is also chosen by a
//! `SIDC` property naming it, whatever the element's type. Military
//! pictures (APP-6 symbols) come from ArchiSense's `app6` pack this way.
//! [`shared_dirs`] says where Motif looks for packs shared between models.
//!
//! ```json
//! {
//!   "format": 1,
//!   "id": "field-locations",
//!   "name": "Field locations",
//!   "version": "1.0.0",
//!   "provides": [
//!     { "kind": "image", "applies_to": "archimate:Location",
//!       "specialisation": "Forward base", "file": "images/tent.svg",
//!       "caption": "Tent" },
//!     { "kind": "image", "applies_to": "archimate:Node",
//!       "when": { "property": "Platform", "equals": "Cloud" },
//!       "file": "images/cloud-server.svg" },
//!     { "kind": "report_template", "id": "catalogue", "name": "Catalogue",
//!       "file": "templates/catalogue.html" }
//!   ]
//! }
//! ```

pub mod art;
pub mod svg;

use motif_meta::{Registry, TypeRef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

pub const MANIFEST: &str = "pack.json";
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    /// Stable id, e.g. `field-locations`.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Whether a view that names no packs draws from this one. Vendor
    /// symbol sets (Cisco, Azure, AWS...) are off until a view turns them
    /// on, so thousands of vendor pictures never take over a model's look
    /// by words in names.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub by_default: bool,
    /// A pack of specialised pictures: vendor and domain symbols (VMware,
    /// Cisco, AWS...), each a picture of a narrower thing than a type (a
    /// product, a domain kind). It is a picture pack like any other; the
    /// flag only files it apart in lists and puts it after the general
    /// packs, so its pictures win a tie. Read from `symbols` too, the
    /// word earlier packs used.
    #[serde(default, alias = "symbols", skip_serializing_if = "is_no")]
    pub specialised: bool,
    pub provides: Vec<Provided>,
}

fn is_no(b: &bool) -> bool {
    !*b
}

fn yes() -> bool {
    true
}

fn is_yes(b: &bool) -> bool {
    *b
}

/// A property a concept must have, with this exact value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct When {
    pub property: String,
    pub equals: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Provided {
    /// A picture drawn in place of a type's usual figure.
    Image {
        /// The type it draws. Left out, the rule must name a property, and
        /// applies to any type with that property value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        applies_to: Option<TypeRef>,
        /// Only for concepts with this specialisation, by name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        specialisation: Option<String>,
        /// Only for concepts with this property value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        when: Option<When>,
        /// Only for elements whose name holds one of these words, as
        /// ArchiSense chooses its scene pictures ("ambulance", "gp"). Left
        /// with no type, it applies to the kinds of element a scene shows:
        /// actors, roles, applications, technology, equipment, facilities
        /// and locations. The best-matching name wins.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        name_has: Vec<String>,
        file: String,
        /// What the picture shows, for legends and palettes ("Tent").
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
    },
    /// A report template; its format belongs to the report generator.
    ReportTemplate {
        id: String,
        name: String,
        file: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum PackError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("{0}: {1}")]
    Json(String, serde_json::Error),
    #[error("pack format {0} is newer than this build supports ({FORMAT})")]
    TooNew(u32),
    #[error("pack `{pack}`: {message}")]
    Invalid { pack: String, message: String },
    /// An ArchiSense pack of drawing code or kits only, with no pictures.
    #[error("pack `{0}` has no pictures")]
    NoPictures(String),
}

/// A loaded, checked pack, with its files in memory.
#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    pub manifest: Manifest,
    /// Where it was loaded from; `None` for built-in packs.
    pub dir: Option<PathBuf>,
    files: BTreeMap<String, Arc<[u8]>>,
    /// ArchiSense scene kits and the drawings they place by name.
    pub scenes: Scenes,
}

/// What an ArchiSense pack gives scenes: its kits (as written, JSON) and
/// its drawings by the names kits use for them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scenes {
    pub kits: BTreeMap<String, Arc<serde_json::Value>>,
    pub assets: BTreeMap<String, AssetSpec>,
}

/// A drawing a kit places by name: its file in the pack, its natural width
/// in scene units and which point of it sits on the spot it is placed at.
#[derive(Clone, Debug, PartialEq)]
pub struct AssetSpec {
    pub file: String,
    pub width: Option<f64>,
    pub anchor: Option<String>,
    /// What it shows, for kit authors (and the model drafting a kit).
    pub description: Option<String>,
}

const IMAGE_TYPES: &[&str] = &["svg", "png", "jpg", "jpeg"];

impl Pack {
    /// Load a pack folder and check it against the loaded metamodels: every
    /// image must apply to a known type, and every file must exist inside
    /// the pack.
    pub fn load(dir: &Path, registry: &Registry) -> Result<Pack, PackError> {
        let path = dir.join(MANIFEST);
        let manifest = std::fs::read(&path).map_err(|e| PackError::Io(path.clone(), e))?;
        let origin = path.display().to_string();
        let mut svgs: Vec<String> = std::fs::read_dir(dir.join("assets"))
            .map(|d| {
                d.filter_map(|e| e.ok()?.file_name().into_string().ok())
                    .map(|f| format!("assets/{f}"))
                    .collect()
            })
            .unwrap_or_default();
        svgs.sort();
        let mut pack = Pack::open(
            &manifest,
            |file: &str| {
                let p = dir.join(file);
                (inside(file) && p.is_file())
                    .then(|| std::fs::read(&p).map_err(|e| PackError::Io(p, e)))
                    .transpose()
            },
            &svgs,
            registry,
            &origin,
        )?;
        pack.dir = Some(dir.to_path_buf());
        Ok(pack)
    }

    /// A pack from its manifest, a way to read its files and the files in
    /// its `assets/` folder: Motif's own format or ArchiSense's, with any
    /// scene kits and the drawings they place.
    fn open(
        manifest: &[u8],
        mut read: impl FnMut(&str) -> Result<Option<Vec<u8>>, PackError>,
        assets_folder: &[String],
        registry: &Registry,
        origin: &str,
    ) -> Result<Pack, PackError> {
        let mut pack =
            match archisense::manifest(manifest, registry, origin, |f| read(f).ok().flatten())? {
                Some((m, extra)) => Pack::checked(m, extra, &mut read, registry)?,
                None => Pack::from_bytes(manifest, &mut read, registry, origin)?,
            };
        pack.scenes = archisense::scenes(manifest, assets_folder, |f| read(f).ok().flatten());
        for a in pack.scenes.assets.values() {
            if !pack.files.contains_key(&a.file) && inside(&a.file) {
                if let Ok(Some(bytes)) = read(&a.file) {
                    pack.files.insert(a.file.clone(), Arc::from(bytes));
                }
            }
        }
        Ok(pack)
    }

    /// Build a pack from its manifest and a way to read its files.
    fn from_bytes(
        manifest: &[u8],
        read: impl FnMut(&str) -> Result<Option<Vec<u8>>, PackError>,
        registry: &Registry,
        origin: &str,
    ) -> Result<Pack, PackError> {
        let manifest: Manifest =
            serde_json::from_slice(manifest).map_err(|e| PackError::Json(origin.into(), e))?;
        Pack::checked(manifest, vec![], read, registry)
    }

    /// Check a manifest and read its files, and any extra pictures that no
    /// rule names (they can still be chosen for one shape).
    ///
    /// A rule for a type in a language the registry does not load at all
    /// (a pack typed for ArchiMate and the infrastructure language, read by
    /// an ArchiMate-only model) is left out rather than refused, so the rest
    /// of the pack still draws. A type missing from a loaded language is
    /// still an error.
    fn checked(
        mut manifest: Manifest,
        extra: Vec<String>,
        mut read: impl FnMut(&str) -> Result<Option<Vec<u8>>, PackError>,
        registry: &Registry,
    ) -> Result<Pack, PackError> {
        if manifest.format > FORMAT {
            return Err(PackError::TooNew(manifest.format));
        }
        manifest.provides.retain(|p| match p {
            Provided::Image {
                applies_to: Some(t),
                ..
            } => registry.package(t.package()).is_some(),
            _ => true,
        });
        let bad = |message: String| PackError::Invalid {
            pack: manifest.id.clone(),
            message,
        };
        let mut files = BTreeMap::new();
        for p in &manifest.provides {
            let file = match p {
                Provided::Image {
                    applies_to,
                    when,
                    name_has,
                    file,
                    ..
                } => {
                    match applies_to {
                        Some(t) => {
                            registry.concept(t).map_err(|e| bad(e.to_string()))?;
                        }
                        None if when.is_none() && name_has.is_empty() => {
                            return Err(bad(format!(
                                "`{file}` names neither a type, a property nor words in a name"
                            )))
                        }
                        None => {}
                    }
                    if !is_image(file) {
                        return Err(bad(format!("`{file}` is not an SVG, PNG or JPEG image")));
                    }
                    file
                }
                Provided::ReportTemplate { file, .. } => file,
            };
            if !inside(file) {
                return Err(bad(format!(
                    "`{file}` must be a relative path inside the pack"
                )));
            }
            if files.contains_key(file) {
                continue;
            }
            match read(file)? {
                Some(bytes) => {
                    files.insert(file.clone(), Arc::from(bytes));
                }
                None => return Err(bad(format!("`{file}` is missing"))),
            }
        }
        for file in extra {
            if !files.contains_key(&file) && inside(&file) && is_image(&file) {
                if let Some(bytes) = read(&file)? {
                    files.insert(file, Arc::from(bytes));
                }
            }
        }
        Ok(Pack {
            manifest,
            dir: None,
            files,
            scenes: Scenes::default(),
        })
    }

    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    /// A file the manifest names, such as an image.
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(|b| &**b)
    }

    /// Every picture the pack holds, whether or not a rule names it.
    pub fn pictures(&self) -> impl Iterator<Item = &str> {
        self.files
            .keys()
            .map(String::as_str)
            .filter(|f| is_image(f))
    }

    /// The picture rules, in manifest order.
    pub fn images(&self) -> impl Iterator<Item = Rule<'_>> {
        self.manifest.provides.iter().filter_map(move |p| match p {
            Provided::Image {
                applies_to,
                specialisation,
                when,
                name_has,
                file,
                caption,
            } => Some(Rule {
                pack: &self.manifest.id,
                applies_to: applies_to.as_ref(),
                specialisation: specialisation.as_deref(),
                when: when.as_ref(),
                name_has,
                file,
                caption: caption.as_deref(),
            }),
            Provided::ReportTemplate { .. } => None,
        })
    }
}

fn is_image(file: &str) -> bool {
    let ext = Path::new(file)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    IMAGE_TYPES.contains(&ext.as_str())
}

fn inside(file: &str) -> bool {
    let p = Path::new(file);
    !file.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

static BUILTIN: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/builtin.rs"));

/// The packs that come with Motif: `everyday` first, then the rest by id
/// (the vendor symbol sets).
pub fn builtin(registry: &Registry) -> Vec<Pack> {
    let mut ids: Vec<&str> = BUILTIN.iter().map(|(p, ..)| *p).collect();
    ids.dedup();
    ids.sort_by_key(|id| (*id != "everyday", *id));
    ids.into_iter()
        .filter_map(|id| {
            let file = |name: &str| {
                BUILTIN
                    .iter()
                    .find(|(p, f, _)| *p == id && *f == name)
                    .map(|(.., b)| b.to_vec())
            };
            let manifest = file(MANIFEST)?;
            let assets: Vec<String> = BUILTIN
                .iter()
                .filter(|(p, f, _)| *p == id && f.starts_with("assets/"))
                .map(|(_, f, _)| f.to_string())
                .collect();
            // Built-in packs are checked by the tests; a broken one is a bug.
            Pack::open(&manifest, |f| Ok(file(f)), &assets, registry, id).ok()
        })
        .collect()
}

/// Every pack in the subfolders of `dir` (such as a model's `packs/`
/// folder), in name order. A folder with no `pack.json` is skipped.
pub fn discover(dir: &Path, registry: &Registry) -> Vec<Result<Pack, PackError>> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join(MANIFEST).is_file())
        .collect();
    dirs.sort();
    dirs.iter().map(|d| Pack::load(d, registry)).collect()
}

/// The folders of packs shared by every model, in order: each folder in
/// `MOTIF_PACKS` (separated like `PATH`), then Motif's own packs folder
/// (`~/Library/Application Support/Motif/Packs` on a Mac,
/// `$XDG_DATA_HOME/motif/packs` or `~/.local/share/motif/packs` elsewhere).
/// Point `MOTIF_PACKS` at ArchiSense's `archisense/scenes/packs`, or link
/// that folder into Motif's, to draw with ArchiSense's pictures.
pub fn shared_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("MOTIF_PACKS")
        .map(|v| {
            std::env::split_paths(&v)
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    dirs.extend(own_packs_dir());
    dirs
}

/// Motif's own packs folder, where the user's own pack
/// ([`art::OWN_PACK`]) is kept and other packs can be linked in.
pub fn own_packs_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library/Application Support/Motif/Packs"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|d| !d.is_empty())
            .map(|d| PathBuf::from(d).join("motif/packs"))
            .or_else(|| home.map(|h| h.join(".local/share/motif/packs")))
    }
}

/// Every pack in the shared folders ([`shared_dirs`]). Packs that fail to
/// load are returned as errors, for the caller to report and skip;
/// ArchiSense packs with no pictures (drawing code and kits) are left out.
pub fn shared(registry: &Registry) -> Vec<Result<Pack, PackError>> {
    shared_dirs()
        .iter()
        .flat_map(|d| discover(d, registry))
        .filter(|p| !matches!(p, Err(PackError::NoPictures(_))))
        .collect()
}

/// Reading ArchiSense picture packs.
mod archisense {
    use super::*;

    #[derive(Deserialize)]
    struct SensePack {
        id: String,
        #[serde(default)]
        title: String,
        #[serde(default)]
        version: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        assets: serde_json::Value,
        /// Scene kits, by path inside the pack.
        #[serde(default)]
        kits: Vec<String>,
    }

    /// An ArchiSense pack's kits and named drawings, read in full for
    /// scenes. Drawings in its `assets` folder that the manifest does not
    /// name are named after their file, as ArchiSense names them. Kits
    /// that cannot be read are left out.
    pub fn scenes(
        manifest: &[u8],
        assets_folder: &[String],
        mut read: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> Scenes {
        let mut out = Scenes::default();
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(manifest) else {
            return out;
        };
        if v.get("provides").is_some() || v.get("format").is_some() {
            return out;
        }
        if let Some(a) = v.get("assets").and_then(|a| a.as_object()) {
            for (name, spec) in a {
                let Some(file) = spec.get("file").and_then(|f| f.as_str()) else {
                    continue;
                };
                out.assets.insert(
                    name.clone(),
                    AssetSpec {
                        file: file.to_string(),
                        width: spec.get("width").and_then(|w| w.as_f64()),
                        // A named point, or [x, y] as fractions of the
                        // picture, kept as "x,y".
                        anchor: match spec.get("anchor") {
                            Some(serde_json::Value::String(a)) => Some(a.clone()),
                            Some(serde_json::Value::Array(xy)) => match xy.as_slice() {
                                [x, y] => {
                                    x.as_f64().zip(y.as_f64()).map(|(x, y)| format!("{x},{y}"))
                                }
                                _ => None,
                            },
                            _ => None,
                        },
                        description: spec
                            .get("description")
                            .and_then(|d| d.as_str())
                            .map(str::to_string),
                    },
                );
            }
        }
        let named: std::collections::BTreeSet<String> =
            out.assets.values().map(|a| a.file.clone()).collect();
        for file in assets_folder {
            let Some(f) = file.strip_prefix("assets/") else {
                continue;
            };
            if !f.to_ascii_lowercase().ends_with(".svg") || named.contains(file) {
                continue;
            }
            let stem = f[..f.len() - 4].to_ascii_lowercase();
            let name: String = stem
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("_");
            out.assets.entry(name).or_insert(AssetSpec {
                file: file.clone(),
                width: None,
                anchor: None,
                description: None,
            });
        }
        for k in v
            .get("kits")
            .and_then(|k| k.as_array())
            .into_iter()
            .flatten()
        {
            let Some(path) = k.as_str().filter(|p| inside(p)) else {
                continue;
            };
            let Some(bytes) = read(path) else {
                continue;
            };
            let Ok(kit) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                continue;
            };
            let name = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(path)
                .to_string();
            out.kits.insert(name, Arc::new(kit));
        }
        out
    }

    /// The part of a scene kit that says which picture shows what.
    #[derive(Deserialize)]
    struct Kit {
        #[serde(default)]
        items: Vec<KitItem>,
    }

    #[derive(Deserialize)]
    struct KitItem {
        /// The asset it draws.
        #[serde(default)]
        p: Option<String>,
        /// Words in an element's name that put it here.
        #[serde(default)]
        keywords: Vec<String>,
    }

    #[derive(Deserialize)]
    struct Asset {
        file: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        sidc: Option<String>,
        #[serde(default)]
        affiliation: Option<String>,
        #[serde(default)]
        archimate: Vec<Hint>,
    }

    #[derive(Deserialize)]
    struct Hint {
        #[serde(rename = "type")]
        ty: String,
        #[serde(default)]
        specialisation: Option<String>,
    }

    /// The property that chooses a symbol's hostile, neutral or unknown form.
    pub const AFFILIATION: &str = "Affiliation";
    /// The property that names a symbol exactly.
    pub const SIDC: &str = "SIDC";

    /// An ArchiSense manifest as a Motif one, with the pictures no rule
    /// names; `None` if this is not an ArchiSense manifest. Hints naming a
    /// type this build does not know are left out. `kit` reads a scene kit
    /// by its path in the pack: the words its scene objects match in
    /// element names become rules too, so an element named "Ambulance
    /// fleet" shows the ambulance, as it would in ArchiSense's scene. A kit
    /// that cannot be read is skipped.
    pub fn manifest(
        bytes: &[u8],
        registry: &Registry,
        origin: &str,
        mut kit: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> Result<Option<(Manifest, Vec<String>)>, PackError> {
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| PackError::Json(origin.into(), e))?;
        if value.get("provides").is_some() || value.get("format").is_some() {
            return Ok(None);
        }
        let pack: SensePack =
            serde_json::from_value(value).map_err(|e| PackError::Json(origin.into(), e))?;
        let assets: BTreeMap<String, Asset> = match pack.assets {
            serde_json::Value::Object(_) => serde_json::from_value(pack.assets)
                .map_err(|e| PackError::Json(origin.into(), e))?,
            _ => BTreeMap::new(),
        };
        // A pack of scene kits alone draws with other packs' pictures (and
        // Motif's own drawings); one with neither has nothing for Motif.
        if assets.is_empty() && pack.kits.is_empty() {
            return Err(PackError::NoPictures(pack.id));
        }
        let mut provides = vec![];
        let mut extra = vec![];
        let mut by_words = std::collections::BTreeSet::new();
        for path in &pack.kits {
            let Some(k) = kit(path).and_then(|b| serde_json::from_slice::<Kit>(&b).ok()) else {
                continue;
            };
            for item in k.items {
                let Some(a) = item.p.as_deref().and_then(|p| assets.get(p)) else {
                    continue;
                };
                let words: Vec<String> = item
                    .keywords
                    .into_iter()
                    .map(|w| w.trim().to_lowercase())
                    .filter(|w| !w.is_empty())
                    .collect();
                if words.is_empty() || !by_words.insert((a.file.clone(), words.clone())) {
                    continue;
                }
                provides.push(Provided::Image {
                    applies_to: None,
                    specialisation: None,
                    when: None,
                    name_has: words,
                    file: a.file.clone(),
                    caption: a.description.clone(),
                });
            }
        }
        let worded: std::collections::BTreeSet<String> =
            by_words.into_iter().map(|(f, _)| f).collect();
        for a in assets.values() {
            let mut named = false;
            let when = a
                .affiliation
                .as_deref()
                .filter(|f| !f.eq_ignore_ascii_case("Friend"))
                .map(|f| When {
                    property: AFFILIATION.into(),
                    equals: f.into(),
                });
            for h in &a.archimate {
                let Ok(t) = TypeRef::parse(&format!("archimate:{}", h.ty)) else {
                    continue;
                };
                if registry.concept(&t).is_err() {
                    continue;
                }
                provides.push(Provided::Image {
                    applies_to: Some(t),
                    specialisation: h.specialisation.clone().filter(|s| !s.is_empty()),
                    when: when.clone(),
                    name_has: vec![],
                    file: a.file.clone(),
                    caption: a.description.clone(),
                });
                named = true;
            }
            if let Some(sidc) = a.sidc.as_deref().filter(|s| !s.is_empty()) {
                provides.push(Provided::Image {
                    applies_to: None,
                    specialisation: None,
                    when: Some(When {
                        property: SIDC.into(),
                        equals: sidc.into(),
                    }),
                    name_has: vec![],
                    file: a.file.clone(),
                    caption: a.description.clone(),
                });
                named = true;
            }
            if !named && !worded.contains(&a.file) {
                extra.push(a.file.clone());
            }
        }
        Ok(Some((
            Manifest {
                format: FORMAT,
                name: if pack.title.is_empty() {
                    pack.id.clone()
                } else {
                    pack.title
                },
                id: pack.id,
                version: pack.version,
                description: pack.description,
                by_default: true,
                specialised: false,
                provides,
            },
            extra,
        )))
    }
}

pub use archisense::{AFFILIATION, SIDC};

/// One picture rule from a pack.
/// A picture offered for adding to a model ([`Images::palette`]).
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteEntry<'a> {
    pub pack: &'a str,
    /// From a pack of specialised pictures (vendor or domain symbols).
    pub specialised: bool,
    pub file: &'a str,
    pub caption: Option<&'a str>,
    /// The type the new element gets.
    pub ty: &'a TypeRef,
    /// The specialisation it gets, by name, where the picture names one.
    pub specialisation: Option<&'a str>,
    /// The property it gets, where the picture names one.
    pub when: Option<&'a When>,
}

impl PaletteEntry<'_> {
    /// What to call it in a palette: the picture's caption, else its file.
    pub fn label(&self) -> String {
        match self.caption {
            Some(c) => c.to_string(),
            None => Path::new(self.file)
                .file_stem()
                .map(|s| s.to_string_lossy().replace(['_', '-'], " "))
                .unwrap_or_default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule<'a> {
    pub pack: &'a str,
    /// `None` for a rule that names a property for any type.
    pub applies_to: Option<&'a TypeRef>,
    pub specialisation: Option<&'a str>,
    pub when: Option<&'a When>,
    /// Words the element's name must hold, one at least.
    pub name_has: &'a [String],
    pub file: &'a str,
    pub caption: Option<&'a str>,
}

impl Rule<'_> {
    /// How narrow the rule is: a property named for any type (an exact
    /// choice) beats a property, which beats a specialisation, which beats
    /// words in the name, which beat the type alone.
    fn narrowness(&self) -> u8 {
        8 * (self.applies_to.is_none() && self.when.is_some()) as u8
            + 4 * self.when.is_some() as u8
            + 2 * self.specialisation.is_some() as u8
            + !self.name_has.is_empty() as u8
    }

    /// How well the name matches, as ArchiSense scores it: the matched
    /// words' lengths, ten times over for words in the head of the name
    /// (before "with", "using" and so on). 1 for a rule with no words.
    fn name_score(&self, name: &str) -> usize {
        if self.name_has.is_empty() {
            return 1;
        }
        let head = name_head(name);
        10 * words_score(head, self.name_has) + words_score(name, self.name_has)
    }

    fn matches(&self, q: &Query) -> bool {
        let typed = match self.applies_to {
            Some(t) => t == q.ty,
            None if !self.name_has.is_empty() && self.when.is_none() => {
                SCENE_TYPES.contains(&q.ty.local_name())
            }
            None => true,
        };
        typed
            && self
                .specialisation
                .map_or(true, |s| q.specialisation == Some(s))
            && self.when.map_or(true, |w| {
                q.properties
                    .iter()
                    .any(|(k, v)| *k == w.property && *v == w.equals)
            })
            && (self.name_has.is_empty() || words_score(q.name, self.name_has) > 0)
    }
}

/// The element types a picture chosen by words in a name may stand for:
/// what ArchiSense places in a scene, and locations.
const SCENE_TYPES: &[&str] = &[
    "BusinessActor",
    "BusinessRole",
    "BusinessCollaboration",
    "ApplicationComponent",
    "ApplicationCollaboration",
    "Node",
    "Device",
    "SystemSoftware",
    "TechnologyCollaboration",
    "CommunicationNetwork",
    "Equipment",
    "Facility",
    "DistributionNetwork",
    "Location",
];

/// The head of a name: "A330 Voyager with satellite communications" is a
/// tanker, not a satellite.
fn name_head(name: &str) -> &str {
    let low = name.to_lowercase();
    let mut cut = name.len();
    for w in [
        " with ",
        " using ",
        " carrying ",
        " fitted with ",
        " equipped with ",
        " via ",
    ] {
        if let Some(i) = low.find(w) {
            // Lowercasing can change byte offsets; only cut on a boundary.
            if i < cut && name.is_char_boundary(i) {
                cut = i;
            }
        }
    }
    &name[..cut]
}

/// The total length of the words found in `text` as whole words, ignoring
/// case.
fn words_score(text: &str, words: &[String]) -> usize {
    let t = text.to_lowercase();
    words
        .iter()
        .filter(|w| !w.is_empty())
        .filter(|w| {
            let w = w.to_lowercase();
            t.match_indices(&w).any(|(i, _)| {
                let before = t[..i].chars().next_back();
                let after = t[i + w.len()..].chars().next();
                !before.is_some_and(|c| c.is_ascii_alphanumeric())
                    && !after.is_some_and(|c| c.is_ascii_alphanumeric())
            })
        })
        .map(|w| w.len())
        .sum()
}

/// What a picture is wanted for.
#[derive(Clone, Copy, Debug)]
pub struct Query<'a> {
    pub ty: &'a TypeRef,
    /// The concept's specialisation, by name.
    pub specialisation: Option<&'a str>,
    /// The concept's properties, as key and value.
    pub properties: &'a [(&'a str, &'a str)],
    /// The concept's name, for rules that look for words in it.
    pub name: &'a str,
}

/// Finds pictures for concepts across installed packs.
#[derive(Clone, Debug, Default)]
pub struct Images {
    packs: Vec<Pack>,
}

impl Images {
    /// Packs in install order: when a view names no packs, later ones win.
    pub fn new(packs: Vec<Pack>) -> Self {
        Images { packs }
    }

    pub fn packs(&self) -> &[Pack] {
        &self.packs
    }

    pub fn pack(&self, id: &str) -> Option<&Pack> {
        self.packs.iter().find(|p| p.id() == id)
    }

    /// The packs a view draws from. When the view names packs, those that
    /// are installed, in its order; when it names none, every pack that is
    /// on by default. General packs come first and specialised ones
    /// (vendor and domain symbols) after, so a specialised picture wins
    /// over a general one that matches as narrowly.
    pub fn chosen<'s>(&'s self, view_packs: &[String]) -> Vec<&'s Pack> {
        let mut out: Vec<&Pack> = if view_packs.is_empty() {
            self.packs
                .iter()
                .filter(|p| p.manifest.by_default)
                .collect()
        } else {
            view_packs.iter().filter_map(|id| self.pack(id)).collect()
        };
        // Stable: each kind keeps the view's order.
        out.sort_by_key(|p| p.manifest.specialised);
        out
    }

    /// Whether `id` is a pack of specialised pictures (vendor or domain
    /// symbols) rather than a general picture pack.
    pub fn is_specialised(&self, id: &str) -> bool {
        self.pack(id).is_some_and(|p| p.manifest.specialised)
    }

    /// The specialised packs (vendor and domain symbols) a view draws from.
    pub fn specialised_of<'s>(&'s self, view_packs: &[String]) -> Vec<&'s Pack> {
        self.chosen(view_packs)
            .into_iter()
            .filter(|p| p.manifest.specialised)
            .collect()
    }

    /// The picture for a concept from the view's packs: the narrowest
    /// matching rule, and between equally narrow rules the one from the
    /// later pack (specialised packs come after general ones).
    pub fn picture(&self, view_packs: &[String], q: &Query) -> Option<Rule<'_>> {
        Self::best(self.chosen(view_packs), q)
    }

    /// Every picture a view's packs offer, as things to add to a model: each
    /// creates an element of the picture's type (with its specialisation
    /// and property, where the rule names them). Pictures chosen by words
    /// in names alone name no type, so they are left out.
    pub fn palette(&self, view_packs: &[String]) -> Vec<PaletteEntry<'_>> {
        let mut out = vec![];
        for pack in self.chosen(view_packs) {
            for rule in pack.images() {
                let Some(ty) = rule.applies_to else { continue };
                out.push(PaletteEntry {
                    pack: pack.id(),
                    specialised: pack.manifest.specialised,
                    file: rule.file,
                    caption: rule.caption,
                    ty,
                    specialisation: rule.specialisation,
                    when: rule.when,
                });
            }
        }
        out
    }

    fn best<'s>(packs: Vec<&'s Pack>, q: &Query) -> Option<Rule<'s>> {
        let mut best: Option<(Rule, (u8, usize))> = None;
        for pack in packs {
            for rule in pack.images().filter(|r| r.matches(q)) {
                let key = (rule.narrowness(), rule.name_score(q.name));
                if best.as_ref().map_or(true, |(_, b)| key >= *b) {
                    best = Some((rule, key));
                }
            }
        }
        best.map(|(r, _)| r)
    }

    /// A file from a pack, by the pack's id.
    pub fn file(&self, pack: &str, file: &str) -> Option<&[u8]> {
        self.pack(pack)?.file(file)
    }

    /// Every scene kit the packs hold: (pack id, kit name, kit).
    pub fn kits(&self) -> Vec<(&str, &str, &serde_json::Value)> {
        self.packs
            .iter()
            .flat_map(|p| {
                p.scenes
                    .kits
                    .iter()
                    .map(move |(n, k)| (p.id(), n.as_str(), &**k))
            })
            .collect()
    }

    /// Add a scene kit (a draft, say) to the last pack, for drawing with
    /// it here; nothing is saved. Returns the pack's id, which names the
    /// kit with `name`.
    pub fn add_kit(&mut self, name: &str, kit: serde_json::Value) -> Option<String> {
        let p = self.packs.last_mut()?;
        p.scenes.kits.insert(name.to_string(), Arc::new(kit));
        Some(p.id().to_string())
    }

    /// Every drawing kits can place by name, with the pack it comes from
    /// (later packs win), in name order.
    pub fn scene_assets(&self) -> Vec<(&str, &str, &AssetSpec)> {
        let mut out: BTreeMap<&str, (&str, &AssetSpec)> = BTreeMap::new();
        for p in &self.packs {
            for (n, a) in &p.scenes.assets {
                out.insert(n.as_str(), (p.id(), a));
            }
        }
        out.into_iter().map(|(n, (p, a))| (n, p, a)).collect()
    }

    /// A drawing kits place by name, and its bytes. Later packs win, as in
    /// ArchiSense.
    pub fn asset(&self, name: &str) -> Option<(&AssetSpec, &[u8])> {
        self.packs.iter().rev().find_map(|p| {
            let a = p.scenes.assets.get(name)?;
            Some((a, p.file(&a.file)?))
        })
    }

    /// A pack file as a `data:` URI, for self-contained output such as SVG.
    pub fn data_uri(&self, pack: &str, file: &str) -> Option<String> {
        Some(data_uri(file, self.file(pack, file)?))
    }
}

/// Bytes as a `data:` URI, typed by the file name's extension.
pub fn data_uri(name: &str, bytes: &[u8]) -> String {
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => "image/jpeg",
    };
    format!("data:{mime};base64,{}", base64(bytes))
}

/// The bytes of a base64 `data:` URI, as [`data_uri`] makes them.
pub fn data_uri_bytes(uri: &str) -> Option<Vec<u8>> {
    let (_, b64) = uri.strip_prefix("data:")?.split_once(";base64,")?;
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(b64.len() / 4 * 3);
    for chunk in b64.as_bytes().chunks(4) {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            let v = if c == b'=' { 0 } else { value(c)? };
            n |= (v as u32) << (18 - 6 * i);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..3 - pad.min(2)]);
    }
    Some(out)
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_pack(dir: &Path, manifest: &str) {
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("images/tent.svg"), "<svg/>").unwrap();
        std::fs::write(dir.join("images/site.png"), [1, 2, 3]).unwrap();
        std::fs::write(dir.join("images/cloud.svg"), "<svg/>").unwrap();
        std::fs::write(dir.join(MANIFEST), manifest).unwrap();
    }

    fn q<'a>(ty: &'a TypeRef, spec: Option<&'a str>, props: &'a [(&'a str, &'a str)]) -> Query<'a> {
        Query {
            ty,
            specialisation: spec,
            properties: props,
            name: "",
        }
    }

    #[test]
    fn narrower_rules_win() {
        let t = tempfile::tempdir().unwrap();
        write_pack(
            t.path(),
            r#"{"format":1,"id":"field","name":"Field","version":"1.0.0","provides":[
              {"kind":"image","applies_to":"archimate:Location","file":"images/site.png","caption":"Site"},
              {"kind":"image","applies_to":"archimate:Location","specialisation":"Forward base","file":"images/tent.svg"},
              {"kind":"image","applies_to":"archimate:Location","when":{"property":"Terrain","equals":"Cloud"},"file":"images/cloud.svg"}]}"#,
        );
        let r = motif_archimate::registry();
        let images = Images::new(vec![Pack::load(t.path(), &r).unwrap()]);
        let loc = motif_archimate::t("Location");
        let pic = |spec, props| images.picture(&[], &q(&loc, spec, props)).map(|r| r.file);
        assert_eq!(pic(None, &[]), Some("images/site.png"));
        assert_eq!(pic(Some("Forward base"), &[]), Some("images/tent.svg"));
        assert_eq!(pic(Some("Other"), &[]), Some("images/site.png"));
        assert_eq!(
            pic(Some("Forward base"), &[("Terrain", "Cloud")]),
            Some("images/cloud.svg")
        );
        assert_eq!(pic(None, &[("Terrain", "Sea")]), Some("images/site.png"));
        let node = motif_archimate::t("Node");
        assert!(images.picture(&[], &q(&node, None, &[])).is_none());
        assert_eq!(
            images.data_uri("field", "images/tent.svg").unwrap(),
            "data:image/svg+xml;base64,PHN2Zy8+"
        );
        assert_eq!(
            images.picture(&[], &q(&loc, None, &[])).unwrap().caption,
            Some("Site")
        );
    }

    fn app6(r: &Registry) -> Pack {
        Pack::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/app6"),
            r,
        )
        .unwrap()
    }

    #[test]
    fn views_choose_and_order_packs() {
        let r = motif_archimate::registry();
        let mut packs = builtin(&r);
        packs.push(app6(&r));
        let images = Images::new(packs);
        let loc = motif_archimate::t("Location");
        let base = q(&loc, Some("Forward base"), &[]);
        // Every installed pack: the forward base symbol beats Everyday's map.
        assert_eq!(images.picture(&[], &base).unwrap().pack, "app6");
        // Only Everyday: the map.
        let only = ["everyday".to_string()];
        let p = images.picture(&only, &base).unwrap();
        assert_eq!((p.pack, p.file), ("everyday", "images/location.svg"));
        // Same narrowness: the later pack wins.
        let eq = motif_archimate::t("Equipment");
        let tank = q(&eq, Some("Tank"), &[]);
        let both = ["app6".to_string(), "everyday".to_string()];
        assert_eq!(images.picture(&both, &tank).unwrap().pack, "app6");
        // Unknown pack ids are skipped.
        assert!(images.picture(&["nope".into()], &tank).is_none());
    }

    #[test]
    fn archisense_packs_choose_by_specialisation_affiliation_and_sidc() {
        let r = motif_archimate::registry();
        let pack = app6(&r);
        assert_eq!(pack.manifest.name, "APP-6 military symbols");
        // Every picture is held, including the one no rule names.
        assert_eq!(pack.pictures().count(), 6);
        assert!(pack.file("assets/radar-friend.svg").is_some());
        let images = Images::new(vec![pack]);
        let pic = |ty: &str, spec, props| {
            let t = motif_archimate::t(ty);
            images.picture(&[], &q(&t, spec, props)).map(|r| r.file)
        };
        assert_eq!(
            pic("Equipment", Some("Tank"), &[]),
            Some("assets/tank-friend.svg")
        );
        assert_eq!(
            pic("Equipment", Some("Tank"), &[("Affiliation", "Hostile")]),
            Some("assets/tank-hostile.svg")
        );
        // A friendly symbol stands for every affiliation it has no other form for.
        assert_eq!(
            pic("Equipment", Some("Tank"), &[("Affiliation", "Friend")]),
            Some("assets/tank-friend.svg")
        );
        assert_eq!(
            pic("CommunicationNetwork", Some("Satellite link"), &[]),
            Some("assets/communications-satellite-friend.svg")
        );
        assert_eq!(pic("Equipment", None, &[]), None);
        // A SIDC names its symbol on any element, over every other rule.
        let sidc = [("SIDC", "10061500001202000000")];
        assert_eq!(pic("Node", None, &sidc), Some("assets/tank-hostile.svg"));
        assert_eq!(
            pic("Equipment", Some("Vehicle"), &sidc),
            Some("assets/tank-hostile.svg")
        );
        assert_eq!(
            images
                .picture(&[], &q(&motif_archimate::t("Equipment"), Some("Tank"), &[]))
                .unwrap()
                .caption,
            Some("Tank (friendly)")
        );
    }

    #[test]
    fn archisense_kits_choose_pictures_by_words_in_names() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        std::fs::create_dir_all(d.join("assets")).unwrap();
        std::fs::create_dir_all(d.join("kits")).unwrap();
        for f in ["amb", "gp", "sat", "tanker"] {
            std::fs::write(d.join(format!("assets/{f}.svg")), "<svg/>").unwrap();
        }
        std::fs::write(
            d.join(MANIFEST),
            r#"{"id":"med","title":"Medical","kits":["kits/k.json","kits/missing.json"],"assets":{
                "a":{"file":"assets/amb.svg","description":"Ambulance"},
                "g":{"file":"assets/gp.svg","description":"GP surgery"},
                "s":{"file":"assets/sat.svg"},
                "t":{"file":"assets/tanker.svg"}}}"#,
        )
        .unwrap();
        std::fs::write(
            d.join("kits/k.json"),
            r#"{"items":[
                {"p":"a","keywords":["ambulance","crew"]},
                {"p":"g","keywords":["general practice","gp"]},
                {"p":"s","keywords":["satellite","satellite communications"]},
                {"p":"t","keywords":["voyager","tanker"]},
                {"p":"nope","keywords":["ghost"]},
                {"keywords":["backdrop"]}]}"#,
        )
        .unwrap();
        let r = motif_archimate::registry();
        let images = Images::new([builtin(&r), vec![Pack::load(d, &r).unwrap()]].concat());
        let pick = |ty: &str, name: &str| {
            let ty = motif_archimate::t(ty);
            images
                .picture(
                    &[],
                    &Query {
                        ty: &ty,
                        specialisation: None,
                        properties: &[],
                        name,
                    },
                )
                .map(|r| (r.pack.to_string(), r.file.to_string()))
        };
        let med = |f: &str| Some(("med".to_string(), format!("assets/{f}.svg")));
        assert_eq!(pick("BusinessActor", "NHS Ambulance Trust"), med("amb"));
        assert_eq!(pick("Facility", "General practice"), med("gp"));
        // Whole words only: "GPS" is not a GP.
        assert_eq!(pick("Device", "GPS tracker").unwrap().0, "everyday");
        // The head of the name decides.
        assert_eq!(
            pick("Equipment", "A330 Voyager with satellite communications"),
            med("tanker")
        );
        // Behaviour keeps its type's picture, whatever its name.
        assert_eq!(
            pick("BusinessProcess", "Ambulance response").unwrap().0,
            "everyday"
        );
        // A specialisation or property rule still beats words in a name.
        let rule = Rule {
            pack: "x",
            applies_to: None,
            specialisation: Some("s"),
            when: None,
            name_has: &[],
            file: "f",
            caption: None,
        };
        let words = ["w".to_string()];
        assert!(
            rule.narrowness()
                > Rule {
                    specialisation: None,
                    name_has: &words,
                    ..rule
                }
                .narrowness()
        );
    }

    #[test]
    fn archisense_packs_without_pictures_are_refused() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(
            t.path().join(MANIFEST),
            r#"{"id":"c2","title":"Code only","primitives":"primitives.py","kits":[]}"#,
        )
        .unwrap();
        let r = motif_archimate::registry();
        assert!(matches!(
            Pack::load(t.path(), &r),
            Err(PackError::NoPictures(id)) if id == "c2"
        ));
    }

    #[test]
    fn builtin_packs_load_and_cover_every_element_type() {
        let r = motif_archimate::registry();
        let packs = builtin(&r);
        let ids: Vec<&str> = packs.iter().map(Pack::id).collect();
        assert_eq!(ids[0], "everyday");
        assert!(ids.contains(&"vmware") && ids.contains(&"cisco"), "{ids:?}");
        let images = Images::new(packs);
        let mut missing = vec![];
        for p in r.packages() {
            for t in p.concepts.keys() {
                let element = r.instantiable(t, motif_meta::ConceptKind::Element).is_ok();
                let exempt = ["Junction", "Grouping"].contains(&t.local_name());
                if element
                    && !exempt
                    && images
                        .picture(&["everyday".into()], &q(t, None, &[]))
                        .is_none()
                {
                    missing.push(t.as_str().to_string());
                }
            }
        }
        assert!(missing.is_empty(), "no Everyday picture for {missing:?}");
        for p in images.packs() {
            for rule in p.images() {
                assert!(p.file(rule.file).is_some(), "{}", rule.file);
                assert!(rule.caption.is_some(), "{} has no caption", rule.file);
            }
        }
    }

    #[test]
    fn discover_finds_pack_folders() {
        let t = tempfile::tempdir().unwrap();
        write_pack(
            &t.path().join("b"),
            r#"{"format":1,"id":"b","name":"B","version":"1","provides":[]}"#,
        );
        write_pack(
            &t.path().join("a"),
            r#"{"format":1,"id":"a","name":"A","version":"1","provides":[]}"#,
        );
        std::fs::create_dir(t.path().join("not-a-pack")).unwrap();
        let r = motif_archimate::registry();
        let ids: Vec<String> = discover(t.path(), &r)
            .into_iter()
            .map(|p| p.unwrap().manifest.id)
            .collect();
        assert_eq!(ids, ["a", "b"]);
        assert!(discover(&t.path().join("none"), &r).is_empty());
    }

    #[test]
    fn packs_are_checked() {
        let r = motif_archimate::registry();
        for (bad, why) in [
            (
                r#"{"kind":"image","applies_to":"archimate:Tent","file":"images/tent.svg"}"#,
                "unknown type",
            ),
            (
                r#"{"kind":"image","applies_to":"archimate:Location","file":"../x.svg"}"#,
                "outside",
            ),
            (
                r#"{"kind":"image","applies_to":"archimate:Location","file":"images/none.svg"}"#,
                "missing",
            ),
            (
                r#"{"kind":"image","applies_to":"archimate:Location","file":"pack.json"}"#,
                "not an image",
            ),
            (
                r#"{"kind":"image","file":"images/tent.svg"}"#,
                "neither a type nor a property",
            ),
        ] {
            let t = tempfile::tempdir().unwrap();
            write_pack(
                t.path(),
                &format!(r#"{{"format":1,"id":"p","name":"P","version":"1","provides":[{bad}]}}"#),
            );
            assert!(Pack::load(t.path(), &r).is_err(), "{why}");
        }
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        for bytes in [&b""[..], b"f", b"fo", b"foo", b"<svg/>", &[0, 255, 7, 128]] {
            let uri = data_uri("x.png", bytes);
            assert_eq!(data_uri_bytes(&uri).as_deref(), Some(bytes));
        }
        assert_eq!(data_uri_bytes("data:image/png;base64,@@@@"), None);
    }
}
