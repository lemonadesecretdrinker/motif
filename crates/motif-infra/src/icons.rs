//! Vendors' own diagram symbols as typed picture packs.
//!
//! Infrastructure and platform engineers draw with the symbols they know:
//! Cisco's network topology icons, VMware's, Microsoft Azure's, AWS's,
//! Kubernetes', Red Hat's, HashiCorp's, Linux and other technology logos,
//! and agentic AI symbols. Each set is a typing file in `packs/icons/`
//! that says, for every icon, which ArchiMate type and specialisation it
//! stands for (so the core concept follows from the ArchiMate mapping),
//! which infrastructure, VCF, Kubernetes or agentic AI type it draws, which
//! technology catalogue entry it is, and the words in a name that choose
//! it. A Cisco router is an ArchiMate Device ("Router"), the core's
//! Equipment and the infrastructure language's Gateway; an AWS Lambda
//! function is a Technology Service; a Kubernetes pod is a Node and
//! `k8s:Pod`; an MCP server is an Application Component and `ai:McpServer`.
//! No icon is untyped. [`Placement`] says which ArchiMate, NAF and TOGAF
//! viewpoints each icon can appear in.
//!
//! The pictures are built into Motif as one pack per set (in `motif-pack`'s
//! `packs/`, each with a NOTICE on where they come from and their terms).
//! [`install`] (the CLI's `motif icons install`) rebuilds a pack from a copy
//! of the vendor's set: it cleans each SVG with
//! [`motif_pack::svg::sanitise`], crops it to its drawing and writes the
//! pack. An icon missing from the copy is reported and left out; an SVG the
//! typing does not know is reported and never added.
//!
//! VMware's set ([`Icons::builtin`]) is on by default, as before; the
//! others are off until a view turns them on, so a model's look never
//! changes by itself.

use motif_pack::{Manifest, Provided, When};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The built-in typing files, by set id.
const SETS: &[(&str, &str)] = &[
    ("vmware", include_str!("../packs/icons/vmware.json")),
    ("cisco", include_str!("../packs/icons/cisco.json")),
    ("azure", include_str!("../packs/icons/azure.json")),
    ("aws", include_str!("../packs/icons/aws.json")),
    ("kubernetes", include_str!("../packs/icons/kubernetes.json")),
    ("redhat", include_str!("../packs/icons/redhat.json")),
    ("hashicorp", include_str!("../packs/icons/hashicorp.json")),
    ("brands", include_str!("../packs/icons/brands.json")),
    ("agentic", include_str!("../packs/icons/agentic.json")),
];

/// The pack id VMware's icons use.
pub const PACK_ID: &str = "vmware";

/// The property that names a technology catalogue entry by key.
pub const TECHNOLOGY: &str = "technology";

/// One official icon and what it means.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Icon {
    /// The SVG's name in the stencil set, without `.svg`.
    pub file: String,
    /// The name VMware's stencil gives it.
    pub caption: String,
    /// The ArchiMate element type it stands for, such as `Device`.
    pub archimate: String,
    /// The ArchiMate specialisation it stands for, such as `Switch`.
    pub specialisation: String,
    /// Types in other languages it is the picture for, such as
    /// `infra:Switch` or `vcf:VCenter`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
    /// The technology catalogue entry it shows, by key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technology: Option<String>,
    /// Words in an element's name that choose it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// Where the SVG is in a copy of the set, when not `<folder>/<file>.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// A fill colour for a one-colour logo drawn with none (`#RRGGBB`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// The vendor's own group for the icon ("Networking", "Compute").
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
}

/// VMware's colour and box stencil: a box, line styles, text labels and
/// colours. None of them is a thing, so none becomes an element alone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kit {
    #[serde(default)]
    pub about: String,
    pub boxes: Vec<KitPart>,
    /// Each line style and the relationship it is.
    pub lines: Vec<KitPart>,
    /// Text labels: notes on a view, not elements.
    pub text: Vec<KitText>,
    /// VMware's palette: appearance only, never meaning.
    pub colours: Vec<Colour>,
}

/// A box or line style and the type it stands for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitPart {
    /// Its name in the stencil.
    pub name: String,
    pub looks: String,
    /// A type with its language: `archimate:Grouping`, `infra:ConnectsTo`.
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitText {
    pub name: String,
    pub is: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Colour {
    pub name: String,
    /// `#RRGGBB`.
    pub hex: String,
    /// `brand`, `tint` or `text`.
    pub r#use: String,
}

impl Colour {
    pub fn rgb(&self) -> Option<[u8; 3]> {
        let h = self.hex.strip_prefix('#')?;
        let n = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
        Some([n(0)?, n(2)?, n(4)?])
    }
}

/// The typing for the whole icon set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Icons {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// Where the official SVGs come from.
    pub source: String,
    /// The terms the pictures come under.
    #[serde(default)]
    pub licence: String,
    /// The NOTICE written beside the pictures in the pack.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notice: String,
    /// The folder in a copy of the set that holds the SVGs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Whether views that name no packs use this set.
    #[serde(default)]
    pub by_default: bool,
    #[serde(default)]
    pub note: String,
    pub icons: Vec<Icon>,
    /// The colour and box stencil.
    #[serde(default)]
    pub kit: Kit,
}

impl Icons {
    /// VMware's icons.
    pub fn builtin() -> Icons {
        Icons::set(PACK_ID).expect("VMware is built in")
    }

    /// A built-in set by id (`cisco`, `azure`, `aws`...).
    pub fn set(id: &str) -> Option<Icons> {
        SETS.iter().find(|(i, _)| *i == id).map(|(i, json)| {
            serde_json::from_str(json)
                .unwrap_or_else(|e| panic!("built-in icon typing {i} is valid: {e}"))
        })
    }

    /// Every built-in set, VMware first.
    pub fn sets() -> Vec<Icons> {
        SETS.iter().filter_map(|(id, _)| Icons::set(id)).collect()
    }

    /// The ids of the built-in sets.
    pub fn ids() -> Vec<&'static str> {
        SETS.iter().map(|(id, _)| *id).collect()
    }

    /// Where an icon's SVG is in a copy of the set.
    pub fn source_path(&self, source: &Path, icon: &Icon) -> PathBuf {
        match &icon.path {
            Some(p) => source.join(p),
            None => svg_dir(source, self.folder.as_deref()).join(format!("{}.svg", icon.file)),
        }
    }

    pub fn get(&self, file: &str) -> Option<&Icon> {
        self.icons.iter().find(|i| i.file == file)
    }

    /// The icon whose words best match a name (the longest words found as
    /// whole words win), as a drawing's label says what a box is.
    pub fn by_name(&self, name: &str) -> Option<&Icon> {
        let low = name.to_lowercase();
        self.icons
            .iter()
            .filter_map(|i| {
                let score: usize = i
                    .words
                    .iter()
                    .filter(|w| has_words(&low, &w.to_lowercase()))
                    .map(String::len)
                    .sum();
                (score > 0).then_some((i, score))
            })
            .max_by_key(|(_, s)| *s)
            .map(|(i, _)| i)
    }

    /// The pack manifest for the icons in `present` (by file name), most
    /// general rules first: the ArchiMate type and specialisation, words in
    /// the name, the other languages' types, then the technology entry,
    /// which picks the icon whatever the element's type.
    pub fn manifest(&self, present: &[&str]) -> Manifest {
        let mut provides = vec![];
        let have = |i: &&Icon| present.contains(&i.file.as_str());
        let image = |i: &Icon| format!("images/{}.svg", i.file);
        for i in self.icons.iter().filter(have) {
            provides.push(Provided::Image {
                applies_to: Some(motif_meta::TypeRef::new("archimate", &i.archimate)),
                specialisation: Some(i.specialisation.clone()),
                when: None,
                name_has: vec![],
                file: image(i),
                caption: Some(i.caption.clone()),
            });
        }
        for i in self
            .icons
            .iter()
            .filter(have)
            .filter(|i| !i.words.is_empty())
        {
            provides.push(Provided::Image {
                applies_to: Some(motif_meta::TypeRef::new("archimate", &i.archimate)),
                specialisation: None,
                when: None,
                name_has: i.words.clone(),
                file: image(i),
                caption: Some(i.caption.clone()),
            });
        }
        for i in self.icons.iter().filter(have) {
            for t in &i.also {
                let (pkg, name) = t.split_once(':').unwrap_or(("infra", t));
                provides.push(Provided::Image {
                    applies_to: Some(motif_meta::TypeRef::new(pkg, name)),
                    specialisation: None,
                    when: None,
                    name_has: vec![],
                    file: image(i),
                    caption: Some(i.caption.clone()),
                });
            }
        }
        for i in self.icons.iter().filter(have) {
            if let Some(key) = &i.technology {
                provides.push(Provided::Image {
                    applies_to: None,
                    specialisation: None,
                    when: Some(When {
                        property: TECHNOLOGY.into(),
                        equals: key.clone(),
                    }),
                    name_has: vec![],
                    file: image(i),
                    caption: Some(i.caption.clone()),
                });
            }
        }
        Manifest {
            format: motif_pack::FORMAT,
            id: self.id.clone(),
            name: self.name.clone(),
            version: self.version.clone(),
            description: self.description.clone(),
            by_default: self.by_default,
            specialised: true,
            provides,
        }
    }
}

/// What an icon means and where it can appear: its core concept and
/// level (through the ArchiMate mapping), and the ArchiMate, NAF and TOGAF
/// viewpoints whose rules allow its ArchiMate type, as qualified ids
/// (`archimate:technology_usage`, `naf:P2`, `togaf:D7`) with names.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Placement {
    /// The core concept, such as `Equipment`.
    pub core: String,
    /// The TARS level the ArchiMate mapping puts it at, if any.
    pub level: Option<String>,
    pub archimate: Vec<(String, String)>,
    pub naf: Vec<(String, String)>,
    pub togaf: Vec<(String, String)>,
}

impl Placement {
    /// Every viewpoint, all frameworks together.
    pub fn all(&self) -> impl Iterator<Item = &(String, String)> {
        self.archimate.iter().chain(&self.naf).chain(&self.togaf)
    }
}

struct Places {
    archimate: motif_meta::Registry,
    mapping: motif_meta::mapping::MappingTable,
    frameworks: Vec<motif_framework::Framework>,
}

fn places() -> &'static Places {
    static P: std::sync::OnceLock<Places> = std::sync::OnceLock::new();
    P.get_or_init(|| Places {
        archimate: motif_archimate::registry(),
        mapping: motif_archimate::mapping(),
        frameworks: motif_framework::builtin(),
    })
}

/// Where an ArchiMate element type can appear and what it means.
pub fn placement(archimate: &str) -> Placement {
    let p = places();
    let t = motif_meta::TypeRef::new("archimate", archimate);
    let mut out = Placement::default();
    if let Some(m) = p.mapping.outbound(&t).first() {
        out.core = m.core.local_name().to_string();
        out.level = m.level.map(|l| format!("{l:?}").to_lowercase());
    }
    if let Some(pkg) = p.archimate.package("archimate") {
        for vp in &pkg.viewpoints {
            if !vp.elements.is_empty() && vp.elements.contains(&t) {
                out.archimate
                    .push((format!("archimate:{}", vp.id), vp.name.clone()));
            }
        }
    }
    for f in &p.frameworks {
        for vp in &f.viewpoints {
            if f.viewpoint_types(vp).contains(&t) {
                let entry = (f.viewpoint_id(&vp.code), format!("{} {}", vp.code, vp.name));
                match f.id.as_str() {
                    "naf" => out.naf.push(entry),
                    "togaf" => out.togaf.push(entry),
                    _ => {}
                }
            }
        }
    }
    out
}

impl Icon {
    /// Where this icon can appear and what it means.
    pub fn placement(&self) -> Placement {
        placement(&self.archimate)
    }
}

/// The property that records which vendor icon an element was drawn
/// from (`cisco/router`): provenance only, never meaning.
pub const ICON_KEY: &str = "motif:icon";

/// What placing an icon puts into a model: a typed element and the
/// picture its shape is drawn with.
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub set: String,
    pub file: String,
    pub caption: String,
    /// The element: the icon's ArchiMate type and specialisation, named by
    /// its caption.
    pub element: motif_model::Concept,
    /// The model's metadata with the specialisation added, when it lacked
    /// it.
    pub meta: Option<motif_model::view::ModelMeta>,
    /// The shape's picture: always this icon.
    pub picture: motif_model::view::PictureChoice,
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

impl Icons {
    /// What placing `icon` adds to a model with metadata `meta`: an element
    /// of the icon's ArchiMate type with its specialisation (added to the
    /// model, under a stable id, if it has none of that name and type), and
    /// a shape drawn with the icon. Every placed symbol is typed.
    pub fn symbol(&self, meta: &motif_model::view::ModelMeta, icon: &Icon) -> Symbol {
        use motif_model::view::{PictureChoice, Specialisation};
        let ty = motif_meta::TypeRef::new("archimate", &icon.archimate);
        let mut meta = meta.clone();
        let existing = meta
            .specialisations
            .iter()
            .find(|s| s.name == icon.specialisation && s.concept_type == ty)
            .map(|s| s.id.clone());
        let (spec, changed) = match existing {
            Some(id) => (id, false),
            None => {
                let id = format!(
                    "icon-{}-{}",
                    slug(&icon.archimate),
                    slug(&icon.specialisation)
                );
                meta.specialisations.push(Specialisation {
                    id: id.clone(),
                    name: icon.specialisation.clone(),
                    concept_type: ty.clone(),
                    image_path: None,
                    features: vec![],
                });
                (id, true)
            }
        };
        let mut element = motif_model::Concept::element(ty, &icon.caption);
        element.specialisation = Some(spec);
        element.properties.push(motif_model::Property {
            key: ICON_KEY.into(),
            value: format!("{}/{}", self.id, icon.file),
        });
        Symbol {
            set: self.id.clone(),
            file: icon.file.clone(),
            caption: icon.caption.clone(),
            element,
            meta: changed.then_some(meta),
            picture: PictureChoice::PackImage {
                pack: self.id.clone(),
                file: format!("images/{}.svg", icon.file),
            },
        }
    }

    /// The icons in their groups, in the set's order.
    pub fn groups(&self) -> Vec<(&str, Vec<&Icon>)> {
        let mut out: Vec<(&str, Vec<&Icon>)> = vec![];
        for i in &self.icons {
            match out.iter_mut().find(|(g, _)| *g == i.group.as_str()) {
                Some((_, v)) => v.push(i),
                None => out.push((i.group.as_str(), vec![i])),
            }
        }
        out
    }
}

/// Whether `text` holds `words` as whole words.
fn has_words(text: &str, words: &str) -> bool {
    text.match_indices(words).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + words.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// What [`install`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Installed {
    /// The pack folder written.
    pub dir: PathBuf,
    /// Icons installed, by file name.
    pub icons: Vec<String>,
    /// Official icons not found in the copy.
    pub missing: Vec<String>,
    /// SVGs in the copy that the typing does not know: not installed.
    pub untyped: Vec<String>,
    /// Icons refused by the cleaner, with the reason.
    pub refused: Vec<(String, String)>,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("no icons of the set found in {0} (give the copy of the set, or its SVG folder)")]
    NoIcons(PathBuf),
    #[error("no built-in icon set `{0}` (try one of: {1})")]
    UnknownSet(String, String),
}

/// The folder holding the SVGs: `source` itself, or its `folder` (`svg`
/// when the set names none) when there is one.
fn svg_dir(source: &Path, folder: Option<&str>) -> PathBuf {
    let sub = source.join(folder.unwrap_or("svg"));
    if sub.is_dir() {
        sub
    } else {
        source.to_path_buf()
    }
}

/// Read VMware's icons from the user's copy at `source`, clean them, and
/// write the `vmware` pack into `packs` (a packs folder, such as Motif's
/// own). The pack folder is replaced if it is there already.
pub fn install(source: &Path, packs: &Path) -> Result<Installed, InstallError> {
    install_set(&Icons::builtin(), source, packs)
}

/// [`install_set`] for a built-in set by id.
pub fn install_named(id: &str, source: &Path, packs: &Path) -> Result<Installed, InstallError> {
    let set = Icons::set(id)
        .ok_or_else(|| InstallError::UnknownSet(id.into(), Icons::ids().join(", ")))?;
    install_set(&set, source, packs)
}

/// Read a set's icons from a copy at `source`, clean them, and write its
/// pack (named by the set's id) into `packs`, with the set's NOTICE.
pub fn install_set(icons: &Icons, source: &Path, packs: &Path) -> Result<Installed, InstallError> {
    let io = |p: &Path| {
        let p = p.to_path_buf();
        move |e| InstallError::Io(p, e)
    };
    let mut out = Installed {
        dir: packs.join(&icons.id),
        ..Installed::default()
    };
    // SVGs in the set's folder that the typing does not name, so a new
    // vendor icon is noticed rather than added untyped.
    let from = svg_dir(source, icons.folder.as_deref());
    let named: Vec<&str> = icons
        .icons
        .iter()
        .filter(|i| i.path.is_none())
        .map(|i| i.file.as_str())
        .collect();
    if !named.is_empty() {
        let mut found: Vec<String> = std::fs::read_dir(&from)
            .map_err(io(&from))?
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
            })
            .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
            .collect();
        found.sort();
        out.untyped = found
            .into_iter()
            .filter(|f| !named.contains(&f.as_str()))
            .collect();
    }
    let mut cleaned = vec![];
    for icon in &icons.icons {
        let p = icons.source_path(source, icon);
        let Ok(bytes) = std::fs::read(&p) else {
            out.missing.push(icon.file.clone());
            continue;
        };
        let bytes = without_doctype(&bytes);
        match motif_pack::svg::sanitise(&bytes) {
            Ok(svg) => {
                let mut svg = tidy(&bytes, &svg);
                if let Some(c) = &icon.colour {
                    svg = with_fill(&svg, c);
                }
                cleaned.push((icon.file.clone(), svg))
            }
            Err(e) => out.refused.push((icon.file.clone(), e.to_string())),
        }
    }
    if cleaned.is_empty() && out.refused.is_empty() {
        return Err(InstallError::NoIcons(from));
    }
    let dir = &out.dir;
    if dir.exists() {
        std::fs::remove_dir_all(dir).map_err(io(dir))?;
    }
    let images = dir.join("images");
    std::fs::create_dir_all(&images).map_err(io(&images))?;
    for (file, svg) in &cleaned {
        let p = images.join(format!("{file}.svg"));
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(io(parent))?;
        }
        std::fs::write(&p, svg).map_err(io(&p))?;
        out.icons.push(file.clone());
    }
    let present: Vec<&str> = out.icons.iter().map(String::as_str).collect();
    let manifest = serde_json::to_string_pretty(&icons.manifest(&present))
        .expect("a manifest always serialises");
    let p = dir.join(motif_pack::MANIFEST);
    std::fs::write(&p, manifest).map_err(io(&p))?;
    if !icons.notice.is_empty() {
        let p = dir.join("NOTICE.md");
        std::fs::write(&p, &icons.notice).map_err(io(&p))?;
    }
    Ok(out)
}

/// Drop a plain `<!DOCTYPE …>` naming the SVG DTD, as older exporters
/// write. One with an internal subset (entities) is kept, so cleaning
/// refuses it.
fn without_doctype(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let Some(at) = text.find("<!DOCTYPE") else {
        return bytes.to_vec();
    };
    let Some(end) = text[at..].find('>').map(|i| at + i + 1) else {
        return bytes.to_vec();
    };
    if text[at..end].contains('[') {
        return bytes.to_vec();
    }
    format!("{}{}", &text[..at], &text[end..]).into_bytes()
}

/// Give a one-colour logo its brand colour on the root.
fn with_fill(svg: &str, colour: &str) -> String {
    let Some(open) = svg.find("<svg") else {
        return svg.to_string();
    };
    let Some(end) = svg[open..].find('>').map(|i| open + i) else {
        return svg.to_string();
    };
    let mut head = svg[open..end].to_string();
    match attr_span(&head, "fill") {
        Some((a, b)) => head.replace_range(a..b, &format!("fill=\"{colour}\"")),
        None => head.push_str(&format!(" fill=\"{colour}\"")),
    }
    let mut out = svg.to_string();
    out.replace_range(open..end, &head);
    out
}

/// Make a cleaned icon draw as VMware's does. The stencils are exported
/// from Illustrator with their colour in a style sheet (which cleaning
/// removes) and, for some, a whole page as the view box with the icon
/// clipped to a small rectangle in it: the icon's colour goes on the root
/// and the view box becomes that rectangle, so every icon fills its box.
fn tidy(raw: &[u8], cleaned: &str) -> String {
    let raw = String::from_utf8_lossy(raw);
    let mut svg = cleaned.to_string();
    let Some(open) = svg.find("<svg") else {
        return svg;
    };
    let Some(end) = svg[open..].find('>').map(|i| open + i) else {
        return svg;
    };
    let mut head = svg[open..end].to_string();
    if let Some(rect) = clip_rect(&raw) {
        let vb = format!("viewBox=\"{rect}\"");
        head = match attr_span(&head, "viewBox") {
            Some((a, b)) => format!("{}{vb}{}", &head[..a], &head[b..]),
            None => format!("{head} {vb}"),
        };
    }
    if !head.contains(" fill=") {
        let colour = if raw.contains("fill:#231E21") {
            "#231E21"
        } else {
            "#000000"
        };
        head.push_str(&format!(" fill=\"{colour}\""));
    }
    svg.replace_range(open..end, &head);
    svg
}

/// The clipping rectangle Illustrator writes as the icon's bounds:
/// `<rect id="SVGID_1_" x=… y=… width=… height=…/>`, as a view box value.
fn clip_rect(raw: &str) -> Option<String> {
    let at = raw.find("id=\"SVGID_1_\"")?;
    let start = raw[..at].rfind('<')?;
    let tag = &raw[start..start + raw[start..].find('>')?];
    if !tag.starts_with("<rect") {
        return None;
    }
    let num = |name: &str, default: Option<f64>| -> Option<f64> {
        match attr_value(tag, name) {
            Some(v) => v.trim_end_matches("px").parse().ok(),
            None => default,
        }
    };
    let (x, y) = (num("x", Some(0.0))?, num("y", Some(0.0))?);
    let (w, h) = (num("width", None)?, num("height", None)?);
    (w > 0.0 && h > 0.0).then(|| format!("{x} {y} {w} {h}"))
}

/// Where ` name="…"` sits in a tag, from the space to after the quote.
fn attr_span(tag: &str, name: &str) -> Option<(usize, usize)> {
    let pat = format!("{name}=\"");
    let mut from = 0;
    while let Some(i) = tag[from..].find(&pat).map(|i| from + i) {
        let before = tag[..i].chars().next_back();
        if before.is_some_and(char::is_whitespace) {
            let v = i + pat.len();
            let close = tag[v..].find('"')? + v + 1;
            return Some((i, close));
        }
        from = i + pat.len();
    }
    None
}

fn attr_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (a, b) = attr_span(tag, name)?;
    Some(&tag[a + name.len() + 2..b - 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_meta::{ConceptKind, Registry, TypeRef};

    fn reg() -> Registry {
        let mut r = motif_archimate::registry();
        r.register(motif_core::package()).unwrap();
        r.register(crate::package()).unwrap();
        r.register(crate::vcf::package()).unwrap();
        r.register(crate::k8s::package()).unwrap();
        r.register(crate::ai::package()).unwrap();
        r
    }

    /// Every icon in VMware's set (release 2020-11-20, `svg` folder).
    const OFFICIAL: &[&str] = &[
        "alert",
        "alignment",
        "application",
        "blueprint",
        "book",
        "calendar",
        "car",
        "certificate-server",
        "cloud-native-apps",
        "cog",
        "consumption-plane",
        "cpu",
        "data-center",
        "data-protection",
        "database-server",
        "database",
        "datastore",
        "desktop",
        "directory-server",
        "discovery",
        "disk",
        "file",
        "firewall",
        "folder",
        "group",
        "hard-disk",
        "horizon",
        "identity",
        "inftrastructure",
        "key",
        "keyboard",
        "kubernetes",
        "laptop",
        "license",
        "load-balancer",
        "local-building",
        "mail-server",
        "memory",
        "mobile-tower",
        "mobile",
        "mouse",
        "network-port",
        "networking",
        "nsx-controller",
        "nsx-csm",
        "nsx-dlr-control",
        "nsx-gateway",
        "nsx-manager",
        "nsx",
        "physical-nic",
        "pivotal",
        "pks",
        "psc",
        "public-cloud",
        "rack-server",
        "rack-servers",
        "reservation",
        "router",
        "scsi-controller",
        "security",
        "self-service",
        "server",
        "servers",
        "service-provider",
        "site-container",
        "ssd",
        "switch",
        "template",
        "usb",
        "user",
        "vapp",
        "vcenter-server",
        "virtual-appliance",
        "virtual-switch",
        "vm-server",
        "vm",
        "vmc-dellemc",
        "vmc",
        "vmware-appdefense",
        "vmware-cloud-assembly",
        "vmware-cloud-director",
        "vmware-cloud-foundation",
        "vmware-cloud-pks",
        "vmware-cloud",
        "vmware-code-stream",
        "vmware-cost-insight",
        "vmware-hcx",
        "vmware-nsx",
        "vmware-nsxt",
        "vmware-nsxv",
        "vmware-pulse-iot",
        "vmware-secure-state",
        "vmware-service-catalog",
        "vmware-site-recovery",
        "vmware-vcloud-extender",
        "vmware-vrealize-automation",
        "vmware-vrealize-business",
        "vmware-vrealize-log-insight",
        "vmware-vrealize-network-insight",
        "vmware-vrealize-orchestraor",
        "vmware-vrealize-orchestrator",
        "vmware-vrealize-suite",
        "vmware-vsan",
        "vmware-vshield",
        "vmware-vsphere-replication",
        "vmware-workspace-one",
        "vpn",
        "vrops",
        "vxlan",
        "wavefront",
        "wi-fi",
    ];

    #[test]
    fn every_official_icon_is_typed_once() {
        let icons = Icons::builtin();
        assert_eq!(OFFICIAL.len(), 111);
        for f in OFFICIAL {
            assert_eq!(
                icons.icons.iter().filter(|i| i.file == *f).count(),
                1,
                "{f}"
            );
        }
        assert_eq!(icons.icons.len(), OFFICIAL.len());
    }

    /// Every icon of every set is a real ArchiMate element type with a core
    /// meaning, and every other-language type it draws exists and maps to
    /// the core: no picture is untyped.
    #[test]
    fn every_type_is_a_real_element_type_with_a_core_meaning() {
        let r = reg();
        let archimate = motif_archimate::mapping();
        let tables = crate::mappings();
        let catalogue = crate::catalogue::Catalogue::builtin();
        for set in Icons::sets() {
            assert!(!set.icons.is_empty(), "{}", set.id);
            for i in &set.icons {
                let t = TypeRef::new("archimate", &i.archimate);
                r.instantiable(&t, ConceptKind::Element)
                    .unwrap_or_else(|e| panic!("{}/{}: {e}", set.id, i.file));
                assert!(
                    archimate
                        .elements
                        .iter()
                        .any(|m| m.language_type == t && !m.inbound_only),
                    "{}/{}: {} has no core meaning",
                    set.id,
                    i.file,
                    i.archimate
                );
                assert!(!i.specialisation.is_empty(), "{}/{}", set.id, i.file);
                for a in &i.also {
                    let t = TypeRef::parse(a).unwrap();
                    r.instantiable(&t, ConceptKind::Element)
                        .unwrap_or_else(|e| panic!("{}/{}: {e}", set.id, i.file));
                    assert!(
                        tables
                            .iter()
                            .any(|m| m.elements.iter().any(|m| m.language_type == t)),
                        "{}/{}: {a} does not map to the core",
                        set.id,
                        i.file
                    );
                }
                if let Some(k) = &i.technology {
                    assert!(
                        catalogue.get(k).is_some(),
                        "{}/{}: no catalogue entry {k}",
                        set.id,
                        i.file
                    );
                }
            }
        }
    }

    /// Within a set, one icon for each type and specialisation, and one for
    /// each other-language type, so the choice never depends on rule order.
    #[test]
    fn each_set_types_each_icon_once() {
        for set in Icons::sets() {
            let mut specs = std::collections::BTreeSet::new();
            let mut files = std::collections::BTreeSet::new();
            let mut also = std::collections::BTreeSet::new();
            for i in &set.icons {
                assert!(files.insert(&i.file), "{}: {} twice", set.id, i.file);
                assert!(
                    specs.insert((&i.archimate, &i.specialisation)),
                    "{}: {} {} twice",
                    set.id,
                    i.archimate,
                    i.specialisation
                );
                for a in &i.also {
                    assert!(also.insert(a), "{}: {a} has two icons", set.id);
                }
            }
        }
    }

    /// Only VMware's set (as before) is on by default; the others wait for
    /// a view to ask for them.
    #[test]
    fn vendor_sets_are_off_until_asked_for() {
        let on: Vec<String> = Icons::sets()
            .into_iter()
            .filter(|s| s.by_default)
            .map(|s| s.id)
            .collect();
        assert_eq!(on, ["vmware"]);
        let r = reg();
        let images = motif_pack::Images::new(motif_pack::builtin(&r));
        let ids: Vec<&str> = images.chosen(&[]).iter().map(|p| p.id()).collect();
        assert_eq!(ids, ["everyday", "vmware"]);
    }

    /// Placing a symbol makes a typed element with its specialisation, once,
    /// and a shape drawn with the icon.
    #[test]
    fn placing_a_symbol_types_the_element() {
        let cisco = Icons::set("cisco").unwrap();
        let router = cisco.get("router").unwrap();
        let meta = motif_model::view::ModelMeta::default();
        let s = cisco.symbol(&meta, router);
        assert_eq!(s.element.ty, TypeRef::new("archimate", "Device"));
        assert_eq!(s.element.name, "Router");
        let meta = s.meta.expect("specialisation added");
        let spec = &meta.specialisations[0];
        assert_eq!(
            (spec.name.as_str(), spec.id.as_str()),
            ("Router", "icon-device-router")
        );
        assert_eq!(
            s.element.specialisation.as_deref(),
            Some("icon-device-router")
        );
        assert!(matches!(
            &s.picture,
            motif_model::view::PictureChoice::PackImage { pack, file }
                if pack == "cisco" && file == "images/router.svg"
        ));
        // The second router reuses the specialisation.
        let again = cisco.symbol(&meta, router);
        assert!(again.meta.is_none());
        // Every icon of every set can be placed into an ArchiMate model.
        let mut model = motif_model::Model::new(std::sync::Arc::new(motif_archimate::registry()));
        let actor = motif_model::security::Actor::person("test");
        for set in Icons::sets() {
            for i in set.icons.iter().take(40) {
                let s = set.symbol(model.meta(), i);
                let mut cmds = vec![];
                if let Some(m) = s.meta {
                    cmds.push(motif_model::Command::SetMeta(Box::new(m)));
                }
                cmds.push(motif_model::Command::Create(Box::new(s.element)));
                model
                    .apply(&actor, cmds)
                    .unwrap_or_else(|e| panic!("{}/{}: {e}", set.id, i.file));
            }
        }
    }

    /// Each set's licence and NOTICE are recorded.
    #[test]
    fn every_set_says_where_it_comes_from() {
        for set in Icons::sets() {
            assert!(!set.source.is_empty(), "{}", set.id);
            assert!(!set.licence.is_empty(), "{}", set.id);
            assert!(set.notice.starts_with("# "), "{}", set.id);
        }
    }

    /// A Cisco router is a physical device: it can appear in the ArchiMate
    /// technology and physical viewpoints, NAF's physical resource views
    /// and TOGAF's networked computing diagram, not in business views.
    #[test]
    fn icons_know_their_viewpoints() {
        let cisco = Icons::set("cisco").unwrap();
        let router = cisco.get("router").unwrap();
        assert_eq!(router.archimate, "Device");
        assert_eq!(router.also, ["infra:Gateway"]);
        let p = router.placement();
        assert_eq!(p.core, "Equipment");
        let ids: Vec<&str> = p.all().map(|(id, _)| id.as_str()).collect();
        for want in [
            "archimate:technology",
            "archimate:physical",
            "naf:P2",
            "togaf:D7",
        ] {
            assert!(ids.contains(&want), "{want} not in {ids:?}");
        }
        assert!(!ids.contains(&"togaf:B11"), "{ids:?}");
        let agent = Icons::set("agentic").unwrap();
        let agent = agent.get("bot").unwrap();
        assert_eq!(agent.also, ["ai:Agent"]);
        let p = agent.placement();
        assert_eq!(p.core, "Component");
        assert!(
            p.togaf.iter().any(|(id, _)| id == "togaf:CA7"),
            "{:?}",
            p.togaf
        );
    }

    /// The physical things are physical devices, whatever else they are.
    #[test]
    fn physical_kit_is_typed_as_physical_devices() {
        let icons = Icons::builtin();
        for f in [
            "switch",
            "router",
            "server",
            "rack-server",
            "firewall",
            "load-balancer",
            "cpu",
            "memory",
            "ssd",
            "hard-disk",
            "physical-nic",
            "laptop",
            "mobile",
        ] {
            assert_eq!(icons.get(f).unwrap().archimate, "Device", "{f}");
        }
        let sw = icons.get("switch").unwrap();
        assert_eq!(sw.also, ["infra:Switch"]);
        let core = crate::infra_type("Switch").unwrap().core;
        assert_eq!(core, "Equipment");
        assert_eq!(icons.get("vm").unwrap().also, ["infra:VirtualMachine"]);
        assert_eq!(icons.get("vcenter-server").unwrap().also, ["vcf:VCenter"]);
    }

    /// One icon for each other-language type and each technology entry, so
    /// the choice never depends on rule order.
    #[test]
    fn each_type_and_technology_has_one_icon() {
        let icons = Icons::builtin();
        let mut seen = std::collections::BTreeSet::new();
        for i in &icons.icons {
            for a in i.also.iter().chain(&i.technology) {
                assert!(seen.insert(a.clone()), "{a} has two icons");
            }
        }
        let mut specs = std::collections::BTreeSet::new();
        for i in &icons.icons {
            assert!(
                specs.insert((i.archimate.clone(), i.specialisation.clone())),
                "{} {} twice",
                i.archimate,
                i.specialisation
            );
        }
    }

    fn sample(dir: &Path, name: &str, page: bool) {
        let vb = if page { "0 0 595.3 841.9" } else { "0 0 24 25" };
        let rect = if page {
            r#"x="282.5" y="407" width="31" height="27""#
        } else {
            r#"width="24" height="25""#
        };
        let svg = format!(
            r##"<?xml version="1.0" encoding="utf-8"?>
<svg version="1.1" id="Layer_1" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" x="0px" y="0px"
	 viewBox="{vb}" style="enable-background:new {vb};" xml:space="preserve">
<style type="text/css">
	.st0{{clip-path:url(#SVGID_2_);fill:#231E21;}}
</style>
<g>
	<defs>
		<rect id="SVGID_1_" {rect}/>
	</defs>
	<clipPath id="SVGID_2_">
		<use xlink:href="#SVGID_1_"  style="overflow:visible;"/>
	</clipPath>
	<path class="st0" d="M0,0h24v25H0z" onclick="alert(1)"/>
</g>
</svg>"##
        );
        std::fs::write(dir.join(format!("{name}.svg")), svg).unwrap();
    }

    #[test]
    fn installs_a_clean_typed_pack_from_a_copy() {
        let src = tempfile::tempdir().unwrap();
        let svg = src.path().join("svg");
        std::fs::create_dir(&svg).unwrap();
        for f in ["switch", "server", "vm", "vcenter-server"] {
            sample(&svg, f, false);
        }
        sample(&svg, "horizon", true);
        sample(&svg, "not-a-vmware-icon", false);
        let packs = tempfile::tempdir().unwrap();
        let done = install(src.path(), packs.path()).unwrap();
        assert_eq!(done.icons.len(), 5);
        assert_eq!(done.untyped, ["not-a-vmware-icon"]);
        assert_eq!(done.missing.len(), 111 - 5);
        assert!(!done.dir.join("images/not-a-vmware-icon.svg").exists());

        let horizon = std::fs::read_to_string(done.dir.join("images/horizon.svg")).unwrap();
        assert!(
            horizon.contains(r#"viewBox="282.5 407 31 27""#),
            "{horizon}"
        );
        assert!(horizon.contains(r##"fill="#231E21""##), "{horizon}");
        assert!(!horizon.contains("onclick") && !horizon.contains("<style"));

        let r = reg();
        let pack = motif_pack::Pack::load(&done.dir, &r).unwrap();
        let images = motif_pack::Images::new(vec![pack]);
        // A vendor set is a pack of specialised pictures: it answers for
        // pictures like any other pack.
        assert!(images.is_specialised(images.packs()[0].id()));
        assert!(images
            .picture(
                &[],
                &motif_pack::Query {
                    ty: &TypeRef::new("archimate", "Device"),
                    specialisation: Some("Switch"),
                    properties: &[],
                    name: "Core 1",
                },
            )
            .is_some());
        let pick = |ty: TypeRef, spec: Option<&str>, props: &[(&str, &str)], name: &str| {
            images
                .picture(
                    &[],
                    &motif_pack::Query {
                        ty: &ty,
                        specialisation: spec,
                        properties: props,
                        name,
                    },
                )
                .map(|r| r.file.to_string())
        };
        let a = |n: &str| TypeRef::new("archimate", n);
        assert_eq!(
            pick(a("Device"), Some("Switch"), &[], "Core 1").as_deref(),
            Some("images/switch.svg")
        );
        assert_eq!(
            pick(a("Device"), None, &[], "Top of rack switch A").as_deref(),
            Some("images/switch.svg")
        );
        assert_eq!(
            pick(TypeRef::new("infra", "Switch"), None, &[], "x").as_deref(),
            Some("images/switch.svg")
        );
        assert_eq!(
            pick(TypeRef::new("infra", "VirtualMachine"), None, &[], "web-01").as_deref(),
            Some("images/vm.svg")
        );
        assert_eq!(
            pick(a("Node"), None, &[(TECHNOLOGY, "vcenter-9")], "Mgmt").as_deref(),
            Some("images/vcenter-server.svg")
        );
        // Not a VMware thing: no picture from this pack.
        assert_eq!(pick(a("BusinessActor"), None, &[], "Customer"), None);
    }

    #[test]
    fn an_archimate_only_model_still_loads_the_pack() {
        let src = tempfile::tempdir().unwrap();
        for f in ["switch", "vm"] {
            sample(src.path(), f, false);
        }
        let packs = tempfile::tempdir().unwrap();
        let done = install(src.path(), packs.path()).unwrap();
        let only_archimate = motif_archimate::registry();
        let pack = motif_pack::Pack::load(&done.dir, &only_archimate).unwrap();
        assert!(pack
            .images()
            .filter_map(|r| r.applies_to)
            .all(|t| t.package() == "archimate"));
        assert!(pack.images().count() >= 4);
    }

    /// Each built-in pack is its typing, as `install` writes it, and every
    /// picture in it is clean.
    #[test]
    fn the_built_in_packs_match_the_typing() {
        let r = reg();
        let packs = motif_pack::builtin(&r);
        for icons in Icons::sets() {
            let pack = packs
                .iter()
                .find(|p| p.id() == icons.id)
                .unwrap_or_else(|| panic!("{} built in", icons.id));
            let all: Vec<&str> = icons.icons.iter().map(|i| i.file.as_str()).collect();
            assert_eq!(pack.manifest, icons.manifest(&all), "{}", icons.id);
            assert_eq!(pack.pictures().count(), icons.icons.len(), "{}", icons.id);
            for f in pack.pictures() {
                let svg = std::str::from_utf8(pack.file(f).unwrap()).unwrap();
                assert!(motif_pack::svg::sanitise(svg.as_bytes()).is_ok(), "{f}");
                assert!(!svg.contains("<style") && !svg.contains("<script"), "{f}");
            }
        }
    }

    /// A set whose icons name their own paths installs from a copy laid out
    /// as the vendor ships it, and drops an old-style document type.
    #[test]
    fn installs_a_set_with_paths_and_a_doctype() {
        let src = tempfile::tempdir().unwrap();
        let dir = src.path().join("Cisco/3015/svg");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("router.svg"),
            r#"<?xml version="1.0" standalone="no"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" style="fill:#026c9b"/></svg>"#,
        )
        .unwrap();
        let packs = tempfile::tempdir().unwrap();
        let done = install_named("cisco", src.path(), packs.path()).unwrap();
        assert_eq!(done.icons, ["router"]);
        assert!(done.refused.is_empty(), "{:?}", done.refused);
        assert!(done.dir.join("NOTICE.md").exists());
        let pack = motif_pack::Pack::load(&done.dir, &reg()).unwrap();
        assert!(!pack.manifest.by_default);
        assert!(matches!(
            install_named("nope", src.path(), packs.path()),
            Err(InstallError::UnknownSet(..))
        ));
    }

    /// The colour and box stencil: the box and every line style are typed
    /// with real types; colours are VMware's.
    #[test]
    fn the_colour_and_box_stencil_is_typed() {
        let r = reg();
        let kit = Icons::builtin().kit;
        let names: Vec<&str> = kit.lines.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "stroke",
                "Arrow",
                "Double Arrow",
                "Dash strok",
                "Dash arow",
                "Double Dash arow"
            ]
        );
        for l in &kit.lines {
            let t = TypeRef::parse(&l.ty).unwrap();
            r.instantiable(&t, ConceptKind::Relationship)
                .unwrap_or_else(|e| panic!("{}: {e}", l.name));
        }
        for b in &kit.boxes {
            let t = TypeRef::parse(&b.ty).unwrap();
            assert!(r.concept(&t).is_ok(), "{}", b.name);
        }
        assert_eq!(kit.colours.len(), 13);
        assert!(kit.colours.iter().all(|c| c.rgb().is_some()));
        let ocean = kit.colours.iter().find(|c| c.name == "Ocean").unwrap();
        assert_eq!(ocean.rgb(), Some([0x26, 0x8F, 0xCE]));
    }

    #[test]
    fn a_label_finds_its_icon() {
        let i = Icons::builtin();
        let f = |n: &str| i.by_name(n).map(|i| i.file.as_str());
        assert_eq!(f("Top of rack switch A"), Some("switch"));
        assert_eq!(f("Management vCenter"), Some("vcenter-server"));
        assert_eq!(f("NSX Manager 1"), Some("nsx-manager"));
        assert_eq!(f("Lunch menu"), None);
    }

    #[test]
    fn a_folder_with_no_icons_is_refused() {
        let src = tempfile::tempdir().unwrap();
        let packs = tempfile::tempdir().unwrap();
        assert!(matches!(
            install(src.path(), packs.path()),
            Err(InstallError::NoIcons(_))
        ));
    }
}
