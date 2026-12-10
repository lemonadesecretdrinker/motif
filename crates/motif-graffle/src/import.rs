//! OmniGraffle drawings into typed Motif models.
//!
//! Every shape and line gets a type before anything else happens. The
//! model is put together in the baseline core, where relationships are
//! checked, and only then translated into the language asked for. Nothing
//! is left untyped: free text becomes a note on the view (notes are not
//! model elements), and a line that does not join two typed shapes is
//! reported and left out.

use crate::drawing::{Drawing, Line, Rect, Shape, Sheet};
use crate::keys;
use crate::rules::{Rules, ShapeFacts, Style};
use motif_meta::{ConceptKind, Registry, TypeRef, Value};
use motif_model::security::Actor;
use motif_model::view::{Bounds, ModelMeta, View, ViewConnection, ViewObject};
use motif_model::{Command, Concept, Endpoints, Model, ModelError, ObjectId, Property};
use motif_render::notation::keys as look;
use motif_translate::StepKind;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

#[derive(Clone, Debug)]
pub struct ImportOptions {
    /// The language the model is made in: `archimate`, `c4`, `infra`,
    /// `sysml`, `bpmn`, `vcf` or `core`.
    pub language: String,
    pub rules: Rules,
    /// The model's name; the file's name when not given.
    pub name: Option<String>,
}

impl Default for ImportOptions {
    fn default() -> Self {
        ImportOptions {
            language: motif_archimate::PREFIX.into(),
            rules: Rules::builtin(),
            name: None,
        }
    }
}

impl ImportOptions {
    pub fn language(language: &str) -> Self {
        ImportOptions {
            language: language.into(),
            ..Default::default()
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error(transparent)]
    File(#[from] crate::file::FileError),
    #[error("`{0}` is not a language Motif knows")]
    Language(String),
    #[error("the model did not validate: {0}")]
    Model(#[from] ModelError),
}

/// How a shape or line got its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    /// The type Motif wrote on it when it was exported.
    Saved,
    /// A type the author gave it in OmniGraffle's data (`type = Node`).
    Declared { key: String },
    /// Words on the shape: `[Container: Java]`, `«Node»`.
    Words { text: String },
    /// A drawing rule: a colour, a shape, an arrow, words on a line.
    Rule { why: String },
    /// A shape inside another: the relationship the nesting stands for.
    Nesting { why: String },
}

impl How {
    /// Whether a person should look at it: the type is a reading of the
    /// drawing, not something written down.
    pub fn needs_review(&self) -> bool {
        matches!(self, How::Rule { .. } | How::Nesting { .. })
    }

    pub fn label(&self) -> String {
        match self {
            How::Saved => "saved by Motif".into(),
            How::Declared { key } => format!("given in the shape's data ({key})"),
            How::Words { text } => format!("words on it: {text}"),
            How::Rule { why } => format!("drawing rule: {why}"),
            How::Nesting { why } => format!("nesting: {why}"),
        }
    }
}

/// One shape or line and the type it ended with.
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    pub sheet: String,
    /// OmniGraffle's number for the graphic.
    pub graphic: i64,
    pub name: String,
    /// The type it was read as, before translation.
    pub read_as: TypeRef,
    /// The type in the model.
    pub ty: TypeRef,
    pub how: How,
    /// A note on what changed on the way: a relationship the rules did not
    /// allow, a stand-in type.
    pub note: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ImportReport {
    pub language: String,
    pub elements: Vec<Typed>,
    pub relationships: Vec<Typed>,
    /// Free text kept as notes on views.
    pub notes: usize,
    /// Shapes shown more than once, joined into one element: name → count.
    pub joined: BTreeMap<String, usize>,
    /// Left out, with the reason: reason → what.
    pub left_out: BTreeMap<String, Vec<String>>,
    /// The translation from the core, step by step.
    pub translation: Option<motif_translate::Report>,
}

impl ImportReport {
    fn leave(&mut self, why: impl Into<String>, what: impl Into<String>) {
        self.left_out
            .entry(why.into())
            .or_default()
            .push(what.into());
    }

    /// Shapes and lines typed by reading the drawing rather than by a type
    /// written on them.
    pub fn to_review(&self) -> impl Iterator<Item = &Typed> {
        self.elements
            .iter()
            .chain(&self.relationships)
            .filter(|t| t.how.needs_review() || t.note.is_some())
    }

    pub fn counts(&self) -> BTreeMap<&'static str, usize> {
        let mut m = BTreeMap::new();
        for t in self.elements.iter().chain(&self.relationships) {
            let k = match t.how {
                How::Saved => "saved by Motif",
                How::Declared { .. } => "given in data",
                How::Words { .. } => "from words",
                How::Rule { .. } => "from drawing rules",
                How::Nesting { .. } => "from nesting",
            };
            *m.entry(k).or_default() += 1;
        }
        m
    }
}

impl fmt::Display for ImportReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{} elements and {} relationships, typed in {}; {} notes.",
            self.elements.len(),
            self.relationships.len(),
            self.language,
            self.notes
        )?;
        for (k, n) in self.counts() {
            writeln!(f, "  {n} {k}")?;
        }
        let review: Vec<&Typed> = self.to_review().collect();
        if !review.is_empty() {
            writeln!(f, "To review ({}):", review.len())?;
            for t in review {
                let name = if t.name.is_empty() {
                    "(no name)"
                } else {
                    &t.name
                };
                write!(
                    f,
                    "  {} #{} {name}: {} ({})",
                    t.sheet,
                    t.graphic,
                    t.ty,
                    t.how.label()
                )?;
                if let Some(n) = &t.note {
                    write!(f, "; {n}")?;
                }
                writeln!(f)?;
            }
        }
        for (name, n) in &self.joined {
            writeln!(f, "Joined: {name} is drawn {n} times and is one element.")?;
        }
        for (why, what) in &self.left_out {
            writeln!(f, "Left out ({}): {why}. {}", what.len(), what.join(", "))?;
        }
        Ok(())
    }
}

/// A typed model read from a drawing, and how each part was typed.
#[derive(Debug)]
pub struct Imported {
    pub model: Model,
    pub report: ImportReport,
}

// ---------------------------------------------------------------------------
// Reading types

/// Words from `«Application Component»` or `application component` as a
/// type name: `ApplicationComponent`.
fn camel(words: &str) -> String {
    words
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect::<String>(),
                None => String::new(),
            }
        })
        .collect()
}

/// A type named by a person: `c4:Container`, `Node`, `application component`.
/// Unqualified names are looked for in the target language, then the core,
/// then every other language.
pub fn resolve(
    registry: &Registry,
    name: &str,
    language: &str,
    kind: ConceptKind,
) -> Option<TypeRef> {
    let name = name.trim();
    let ok = |t: &TypeRef| registry.instantiable(t, kind).is_ok();
    if let Ok(t) = TypeRef::parse(name) {
        if name.contains(':') {
            return ok(&t).then_some(t);
        }
    }
    let local = camel(name);
    if local.is_empty() {
        return None;
    }
    let mut order = vec![language.to_string(), motif_core::PREFIX.to_string()];
    for p in registry.packages() {
        if !order.contains(&p.prefix) {
            order.push(p.prefix.clone());
        }
    }
    let suffixes: &[&str] = if kind == ConceptKind::Relationship {
        &["", "Relationship"]
    } else {
        &[""]
    };
    for prefix in &order {
        let Some(pkg) = registry.package(prefix) else {
            continue;
        };
        for s in suffixes {
            let want = format!("{local}{s}");
            if let Some(t) = pkg
                .concepts
                .keys()
                .find(|k| k.local_name().eq_ignore_ascii_case(&want))
            {
                if ok(t) {
                    return Some(t.clone());
                }
            }
        }
    }
    None
}

/// What the words on a shape say about it.
#[derive(Default)]
struct Read {
    ty: Option<TypeRef>,
    cue: Option<String>,
    name: String,
    description: String,
    technology: Option<String>,
    external: bool,
}

/// C4's kind line: `[Container: Java and Spring]`.
fn c4_kind(kind: &str) -> Option<(&'static str, bool)> {
    let k = kind.trim().to_lowercase();
    let (external, k) = match k.strip_prefix("external ") {
        Some(rest) => (true, rest.to_string()),
        None => (false, k),
    };
    let t = match k.as_str() {
        "person" | "user" | "actor" => "Person",
        "software system" | "system" => "SoftwareSystem",
        "container" => "Container",
        "database" | "data store" | "datastore" => "DataStore",
        "queue" | "message queue" => "MessageQueue",
        "web application" | "web app" | "single-page application" | "spa" => "WebApplication",
        "component" => "Component",
        "deployment node" => "DeploymentNode",
        "infrastructure node" => "InfrastructureNode",
        "software system instance" => "SoftwareSystemInstance",
        "container instance" => "ContainerInstance",
        _ => return None,
    };
    Some((t, external))
}

fn read_words(text: &str, registry: &Registry, language: &str) -> Read {
    let mut r = Read::default();
    let mut before = vec![];
    let mut after = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if r.ty.is_none() {
            if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let (kind, tech) = match inner.split_once(':') {
                    Some((k, t)) => (k, Some(t.trim().to_string())),
                    None => (inner, None),
                };
                if let Some((t, ext)) = c4_kind(kind) {
                    r.ty = Some(motif_c4::t(t));
                    r.technology = tech.filter(|t| !t.is_empty());
                    r.external = ext;
                    r.cue = Some(line.to_string());
                    continue;
                }
            }
            let stereo = line
                .strip_prefix('«')
                .and_then(|l| l.strip_suffix('»'))
                .or_else(|| line.strip_prefix("<<").and_then(|l| l.strip_suffix(">>")));
            if let Some(s) = stereo {
                if let Some(t) = resolve(registry, s, language, ConceptKind::Element) {
                    r.ty = Some(t);
                    r.cue = Some(line.to_string());
                    continue;
                }
            }
        }
        if r.cue.is_some() {
            after.push(line);
        } else {
            before.push(line);
        }
    }
    // Words after C4's kind line describe the element; the name is above it.
    if r.cue.as_deref().is_some_and(|c| c.starts_with('[')) {
        r.name = before.join(" ");
        r.description = after.join(" ");
    } else {
        before.extend(after);
        r.name = before.join(" ");
    }
    r
}

fn value_text(v: &Value) -> String {
    match v {
        Value::Boolean(b) => b.to_string(),
        Value::Integer(i) => i.to_string(),
        Value::String(s) => s.clone(),
    }
}

fn parse_value(s: &str) -> Value {
    match s {
        "true" => Value::Boolean(true),
        "false" => Value::Boolean(false),
        _ => s
            .parse()
            .map(Value::Integer)
            .unwrap_or_else(|_| Value::String(s.into())),
    }
}

// ---------------------------------------------------------------------------
// The import

/// An element being put together from the shapes that show it.
struct Element {
    id: ObjectId,
    ty: TypeRef,
    how: How,
    name: String,
    documentation: String,
    properties: Vec<Property>,
    attributes: BTreeMap<String, Value>,
    specialisation: Option<String>,
    /// (sheet, graphic) of the first shape.
    first: (usize, i64),
}

/// A relationship being put together from lines and nesting.
struct Relation {
    id: ObjectId,
    source: ObjectId,
    target: ObjectId,
    /// An exact type, or a core family.
    ty: TypeRef,
    how: How,
    name: String,
    documentation: String,
    properties: Vec<Property>,
    attributes: BTreeMap<String, Value>,
    first: (usize, i64),
    note: Option<String>,
}

/// What a shape on a sheet became.
#[derive(Clone)]
enum Placed {
    Element(ObjectId),
    Note,
}

fn sheet_style(sheet: &Sheet, rules: &Rules) -> Style {
    let c4 = sheet.shapes.iter().any(|s| {
        s.value(keys::TYPE).is_some_and(|t| t.starts_with("c4:"))
            || s.text.lines().any(|l| {
                let l = l.trim();
                l.starts_with('[')
                    && l.ends_with(']')
                    && c4_kind(l[1..l.len() - 1].split(':').next().unwrap_or("")).is_some()
            })
    });
    if c4 {
        return Style::C4;
    }
    // VMware's brand colours (not its pale tints, which sit near
    // ArchiMate's), on a sheet Motif did not write.
    let vmware = sheet.shapes.iter().all(|s| s.value(keys::TYPE).is_none())
        && sheet.shapes.iter().any(|s| {
            rules
                .palette_colour("vmware", s.fill)
                .is_some_and(|c| !c.starts_with("Secondary"))
        });
    if vmware {
        return Style::Vmware;
    }
    let archimate = sheet.shapes.iter().any(|s| {
        s.value(keys::TYPE)
            .is_some_and(|t| t.starts_with("archimate:"))
            || (rules.layer(s.fill).is_some() && s.fill != Some((255, 255, 255)))
    });
    if archimate {
        Style::ArchiMate
    } else {
        Style::Plain
    }
}

/// The VMware icon typing, read once.
fn vmware_icons() -> &'static motif_infra::icons::Icons {
    static ICONS: std::sync::OnceLock<motif_infra::icons::Icons> = std::sync::OnceLock::new();
    ICONS.get_or_init(motif_infra::icons::Icons::builtin)
}

/// For each shape, the smallest other shape that holds it.
fn parents(shapes: &[&Shape]) -> HashMap<i64, i64> {
    let mut out = HashMap::new();
    for s in shapes {
        let holder = shapes
            .iter()
            .filter(|o| {
                o.id != s.id && o.bounds.area() > s.bounds.area() && o.bounds.contains(&s.bounds)
            })
            .min_by(|a, b| a.bounds.area().total_cmp(&b.bounds.area()));
        if let Some(h) = holder {
            out.insert(s.id, h.id);
        }
    }
    out
}

fn split_data(
    data: &[(String, String)],
    registry: &Registry,
    ty: &TypeRef,
) -> (Vec<Property>, BTreeMap<String, Value>, Option<String>) {
    let mut props = vec![];
    let mut attrs = BTreeMap::new();
    let mut spec = None;
    let defined: HashSet<String> = registry
        .properties(ty)
        .into_iter()
        .map(|p| p.name.clone())
        .collect();
    for (k, v) in data {
        if [
            keys::ID,
            keys::TYPE,
            keys::SHAPE,
            keys::NESTING,
            keys::MEANING,
        ]
        .contains(&k.as_str())
            || keys::DECLARED.contains(&k.as_str())
        {
            continue;
        }
        if k == keys::SPECIALISATION {
            spec = Some(v.clone());
            continue;
        }
        if let Some(a) = k.strip_prefix(keys::ATTR) {
            let value = parse_value(v);
            if defined.contains(a) && registry.check_value(ty, a, &value).is_ok() {
                attrs.insert(a.to_string(), value);
                continue;
            }
            // Not this type's: kept under its language, as translation does.
            props.push(Property {
                key: format!("{}:{a}", ty.package()),
                value: v.clone(),
            });
            continue;
        }
        props.push(Property {
            key: k.clone(),
            value: v.clone(),
        });
    }
    (props, attrs, spec)
}

/// Nesting the model had with no relationship behind it.
const PLAIN: &str = "motif:plain";

const NESTING_FAMILIES: [&str; 4] = ["Composition", "Aggregation", "Assignment", "Realisation"];

/// Read a drawing into a typed model.
pub fn import(drawing: &Drawing, options: &ImportOptions) -> Result<Imported, ImportError> {
    let registry = crate::registry();
    let language = options.language.as_str();
    if registry.package(language).is_none() {
        return Err(ImportError::Language(language.into()));
    }
    let actor = Actor::person("motif-graffle");
    let rules = &options.rules;
    let mut report = ImportReport {
        language: registry
            .package(language)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| language.into()),
        ..Default::default()
    };

    // 1. Type every shape.
    let mut elements: Vec<Element> = vec![];
    let mut by_key: HashMap<String, usize> = HashMap::new();
    let mut placed: Vec<HashMap<i64, Placed>> = vec![];
    let mut drawn: HashMap<ObjectId, usize> = HashMap::new();
    for (si, sheet) in drawing.sheets.iter().enumerate() {
        let mut here = HashMap::new();
        let shapes: Vec<&Shape> = sheet.shapes.iter().collect();
        let holder = parents(&shapes);
        let holds: HashSet<i64> = holder.values().copied().collect();
        let style = sheet_style(sheet, rules);
        for s in &sheet.shapes {
            let saved = s.value(keys::TYPE).and_then(|t| TypeRef::parse(t).ok());
            // Notes and groups Motif wrote stay notes and groups.
            if let Some(t) = &saved {
                if registry.instantiable(t, ConceptKind::DiagramObject).is_ok() {
                    here.insert(s.id, Placed::Note);
                    report.notes += 1;
                    continue;
                }
            }
            let words = read_words(&s.text, &registry, language);
            let mut found: Option<(TypeRef, How)> = saved
                .filter(|t| registry.instantiable(t, ConceptKind::Element).is_ok())
                .map(|t| (t, How::Saved));
            if found.is_none() {
                found = keys::DECLARED.iter().find_map(|k| {
                    let v = s.value(k)?;
                    resolve(&registry, v, language, ConceptKind::Element).map(|t| {
                        (
                            t,
                            How::Declared {
                                key: format!("{k} = {v}"),
                            },
                        )
                    })
                });
            }
            if found.is_none() {
                if let (Some(t), Some(cue)) = (&words.ty, &words.cue) {
                    let mut t = t.clone();
                    // A C4 container drawn as a cylinder is its data store.
                    if t == motif_c4::t("Container") && s.shape.eq_ignore_ascii_case("Cylinder") {
                        t = motif_c4::t("DataStore");
                    }
                    found = Some((t, How::Words { text: cue.clone() }));
                }
            }
            // On a VMware drawing, a box whose words name a VMware icon
            // ("ESXi host 01") is what that icon stands for.
            if found.is_none() && style == Style::Vmware {
                found = vmware_icons().by_name(&s.text).and_then(|i| {
                    let t = TypeRef::new("archimate", &i.archimate);
                    registry
                        .instantiable(&t, ConceptKind::Element)
                        .is_ok()
                        .then(|| {
                            (
                                t,
                                How::Words {
                                    text: format!("VMware {}", i.caption),
                                },
                            )
                        })
                });
            }
            if found.is_none() && s.is_free_text() {
                if s.text.trim().is_empty() {
                    report.leave(
                        "a shape with no words, fill or outline is decoration",
                        format!("{} #{}", sheet.title, s.id),
                    );
                } else {
                    here.insert(s.id, Placed::Note);
                    report.notes += 1;
                }
                continue;
            }
            if found.is_none() {
                let facts = ShapeFacts {
                    shape: s,
                    holds: holds.contains(&s.id),
                    style,
                };
                found = rules.shape(&facts).and_then(|r| {
                    TypeRef::parse(&r.ty)
                        .ok()
                        .filter(|t| registry.instantiable(t, ConceptKind::Element).is_ok())
                        .map(|t| (t, How::Rule { why: r.why.clone() }))
                });
            }
            let Some((ty, how)) = found else {
                report.leave(
                    "no rule gave the shape a type (add one to the drawing rules)",
                    format!("{} #{} {}", sheet.title, s.id, s.text.replace('\n', " ")),
                );
                continue;
            };
            let name = if how == How::Saved {
                // C4 drawings put the kind and description under the name.
                if words.cue.as_deref().is_some_and(|c| c.starts_with('[')) {
                    words.name.clone()
                } else {
                    s.text.trim().to_string()
                }
            } else {
                words.name.clone()
            };
            let key = match s.value(keys::ID) {
                Some(id) => format!("id {id}"),
                None if !name.is_empty() => format!("{ty} {}", name.to_lowercase()),
                None => format!("shape {si} {}", s.id),
            };
            let at = match by_key.get(&key) {
                Some(&i) => {
                    // Shapes Motif wrote say which element they show; only
                    // those matched by name and type are worth a mention.
                    if s.value(keys::ID).is_none() {
                        *drawn.entry(elements[i].id.clone()).or_insert(1) += 1;
                    }
                    i
                }
                None => {
                    let (mut properties, mut attributes, specialisation) =
                        split_data(&s.data, &registry, &ty);
                    if let Some(tech) = &words.technology {
                        if registry
                            .properties(&ty)
                            .iter()
                            .any(|p| p.name == "technology")
                        {
                            attributes.insert("technology".into(), Value::String(tech.clone()));
                        } else {
                            properties.push(Property {
                                key: "technology".into(),
                                value: tech.clone(),
                            });
                        }
                    }
                    if words.external
                        && registry
                            .properties(&ty)
                            .iter()
                            .any(|p| p.name == "external")
                    {
                        attributes.insert("external".into(), Value::Boolean(true));
                    }
                    let mut documentation = s.notes.clone();
                    if !words.description.is_empty() && how != How::Saved {
                        if !documentation.is_empty() {
                            documentation.push_str("\n\n");
                        }
                        documentation.push_str(&words.description);
                    }
                    let id = s
                        .value(keys::ID)
                        .map(ObjectId::from)
                        .unwrap_or_else(|| ObjectId::from(format!("graffle-{si}-{}", s.id)));
                    elements.push(Element {
                        id,
                        ty,
                        how,
                        name,
                        documentation,
                        properties,
                        attributes,
                        specialisation,
                        first: (si, s.id),
                    });
                    by_key.insert(key, elements.len() - 1);
                    elements.len() - 1
                }
            };
            here.insert(s.id, Placed::Element(elements[at].id.clone()));
        }
        placed.push(here);
    }
    for (id, n) in &drawn {
        if let Some(e) = elements.iter().find(|e| &e.id == id) {
            let name = if e.name.is_empty() {
                e.ty.local_name().to_string()
            } else {
                e.name.clone()
            };
            report.joined.insert(name, *n);
        }
    }

    // 2. Every element on the core.
    let tr = crate::translator(registry.clone());
    let mut src = Model::new(registry.clone());
    let mut commands = vec![];
    for e in &elements {
        let mut c = Concept::element(e.ty.clone(), e.name.clone()).with_id(e.id.clone());
        c.documentation = e.documentation.clone();
        c.properties = e.properties.clone();
        c.attributes = e.attributes.clone();
        commands.push(Command::Create(Box::new(c)));
    }
    src.apply(&actor, commands)?;
    let to_core = tr.translate(&src, &actor, motif_core::PREFIX);
    let mut core_of: HashMap<ObjectId, Concept> = HashMap::new();
    for c in to_core.concepts {
        core_of.insert(c.id.clone(), c);
    }
    for s in &to_core.report.steps {
        if let StepKind::NotShown { reason } = &s.kind {
            report.leave(
                format!("no place in the baseline metamodel ({reason})"),
                s.name.clone(),
            );
        }
    }

    // 3. Type every line, as a core relation family.
    let core_rel = |family: &str| motif_core::t(family);
    let tables: HashMap<String, motif_meta::mapping::MappingTable> = crate::tables()
        .into_iter()
        .map(|t| (t.language.clone(), t))
        .collect();
    let mut relations: Vec<Relation> = vec![];
    let mut rel_keys: HashMap<String, usize> = HashMap::new();
    for (si, sheet) in drawing.sheets.iter().enumerate() {
        let style = sheet_style(sheet, rules);
        for l in &sheet.lines {
            let end = |g: Option<i64>| -> Option<&Placed> { placed[si].get(&g?) };
            let what = || {
                let l2 = if l.label.is_empty() {
                    String::new()
                } else {
                    format!(" \"{}\"", l.label)
                };
                format!("{} line #{}{l2}", sheet.title, l.id)
            };
            let (Some(a), Some(b)) = (end(l.tail), end(l.head)) else {
                report.leave(
                    "a line must join two shapes at both ends to be a relationship",
                    what(),
                );
                continue;
            };
            let (Placed::Element(a), Placed::Element(b)) = (a.clone(), b.clone()) else {
                // To or from a note: drawn on the view, with no meaning.
                continue;
            };
            if !core_of.contains_key(&a) || !core_of.contains_key(&b) {
                continue;
            }
            let saved = l
                .value(keys::TYPE)
                .and_then(|t| TypeRef::parse(t).ok())
                .filter(|t| registry.instantiable(t, ConceptKind::Relationship).is_ok());
            let declared = || {
                keys::DECLARED.iter().find_map(|k| {
                    let v = l.value(k)?;
                    resolve(&registry, v, language, ConceptKind::Relationship).map(|t| {
                        (
                            t,
                            How::Declared {
                                key: format!("{k} = {v}"),
                            },
                        )
                    })
                })
            };
            // A relationship an earlier trip had to keep as an association,
            // back in a language that can say what it was.
            let was = l
                .value(keys::WAS)
                .and_then(|t| TypeRef::parse(t).ok())
                .filter(|t| t.package() == language);
            let saved = was.clone().or(saved);
            let (ty, how, reversed) = match saved.map(|t| (t, How::Saved)).or_else(declared) {
                Some((t, how)) => (t, how, false),
                None => match rules.line(l, style) {
                    Some(r) => {
                        let t = TypeRef::parse(&r.family)
                            .ok()
                            .filter(|_| r.family.contains(':'))
                            .unwrap_or_else(|| core_rel(&r.family));
                        (t, How::Rule { why: r.why.clone() }, r.reversed)
                    }
                    None => (
                        core_rel("Association"),
                        How::Rule {
                            why: "a line".into(),
                        },
                        false,
                    ),
                },
            };
            let (source, target) = if reversed { (b, a) } else { (a, b) };
            let id = l
                .value(keys::ID)
                .map(ObjectId::from)
                .unwrap_or_else(|| ObjectId::from(format!("graffle-{si}-{}", l.id)));
            let key = match l.value(keys::ID) {
                Some(id) => format!("id {id}"),
                None => format!("{source} {target} {ty}"),
            };
            if rel_keys.contains_key(&key) {
                continue;
            }
            let (mut properties, attributes, _) = split_data(&l.data, &registry, &ty);
            if was.is_some() {
                properties.retain(|p| p.key != keys::WAS);
            }
            relations.push(Relation {
                id,
                source,
                target,
                ty,
                how,
                name: if l.value(keys::TYPE).is_some() || l.label.is_empty() {
                    l.value("name")
                        .map(str::to_string)
                        .unwrap_or_else(|| l.label.clone())
                } else {
                    l.label.clone()
                },
                documentation: l.notes.clone(),
                properties,
                attributes,
                first: (si, l.id),
                note: None,
            });
            rel_keys.insert(key, relations.len() - 1);
        }
    }

    // Lines between the same two shapes, either way round, for nesting.
    let joined: HashSet<(ObjectId, ObjectId)> = relations
        .iter()
        .flat_map(|r| {
            [
                (r.source.clone(), r.target.clone()),
                (r.target.clone(), r.source.clone()),
            ]
        })
        .collect();

    // 4. Shapes inside shapes: the relationship the nesting stands for.
    let mut nest_rel: Vec<HashMap<i64, Option<ObjectId>>> = vec![];
    for (si, sheet) in drawing.sheets.iter().enumerate() {
        let mut out = HashMap::new();
        let shapes: Vec<&Shape> = sheet
            .shapes
            .iter()
            .filter(|s| matches!(placed[si].get(&s.id), Some(Placed::Element(_))))
            .collect();
        for (child, parent) in parents(&shapes) {
            let (Some(Placed::Element(c)), Some(Placed::Element(p))) =
                (placed[si].get(&child), placed[si].get(&parent))
            else {
                continue;
            };
            if c == p || !core_of.contains_key(c) || !core_of.contains_key(p) {
                out.insert(child, None);
                continue;
            }
            if joined.contains(&(p.clone(), c.clone())) {
                let r = relations.iter().find(|r| {
                    (&r.source == p && &r.target == c) || (&r.source == c && &r.target == p)
                });
                out.insert(child, r.map(|r| r.id.clone()));
                continue;
            }
            let shape = sheet.shape(child).unwrap();
            // Motif wrote that the model nests these with no relationship
            // (as Archi models may): kept as it was.
            if shape.value(keys::NESTING) == Some(keys::NO_RELATIONSHIP) {
                out.insert(child, Some(ObjectId::from(PLAIN)));
                continue;
            }
            let saved = shape.value(keys::NESTING).and_then(|v| {
                let mut w = v.split_whitespace();
                let id = ObjectId::from(w.next()?);
                let ty = TypeRef::parse(w.next()?).ok()?;
                let outward = w.next() != Some("child-parent");
                Some((id, ty, outward))
            });
            if let Some(r) = relations
                .iter()
                .find(|r| (&r.source == p && &r.target == c) || (&r.source == c && &r.target == p))
            {
                out.insert(child, Some(r.id.clone()));
                continue;
            }
            if let Some((id, ..)) = &saved {
                if relations.iter().any(|r| &r.id == id) {
                    out.insert(child, Some(id.clone()));
                    continue;
                }
            }
            let (id, ty, how, source, target) = match saved {
                Some((id, ty, true)) => (id, ty, How::Saved, p.clone(), c.clone()),
                Some((id, ty, false)) => (id, ty, How::Saved, c.clone(), p.clone()),
                None => {
                    let pc = &core_of[p].ty;
                    let cc = &core_of[c].ty;
                    let allowed = registry.allowed_relations(pc, cc);
                    let Some(f) = NESTING_FAMILIES
                        .iter()
                        .find(|f| allowed.contains(&core_rel(f)))
                    else {
                        out.insert(child, None);
                        report.leave(
                            "drawn inside a shape it can have no relationship with, so not nested",
                            format!(
                                "{} in {}",
                                elements
                                    .iter()
                                    .find(|e| &e.id == c)
                                    .map(|e| e.name.as_str())
                                    .unwrap_or(""),
                                elements
                                    .iter()
                                    .find(|e| &e.id == p)
                                    .map(|e| e.name.as_str())
                                    .unwrap_or("")
                            ),
                        );
                        continue;
                    };
                    (
                        ObjectId::from(format!("graffle-{si}-{child}-in-{parent}")),
                        core_rel(f),
                        How::Nesting {
                            why: format!("{} inside it", f.to_lowercase()),
                        },
                        p.clone(),
                        c.clone(),
                    )
                }
            };
            relations.push(Relation {
                id: id.clone(),
                source,
                target,
                ty,
                how,
                name: String::new(),
                documentation: String::new(),
                properties: vec![],
                attributes: BTreeMap::new(),
                first: (si, child),
                note: None,
            });
            out.insert(child, Some(id));
        }
        nest_rel.push(out);
    }

    // 5. Relationships in the core, checked against its rules.
    let mut core_model = Model::new(registry.clone());
    let mut commands: Vec<Command> = core_of
        .values()
        .cloned()
        .map(|c| Command::Create(Box::new(c)))
        .collect();
    commands.sort_by(|a, b| match (a, b) {
        (Command::Create(x), Command::Create(y)) => x.id.0.cmp(&y.id.0),
        _ => std::cmp::Ordering::Equal,
    });
    let association = core_rel("Association");
    let mut exact: HashMap<ObjectId, TypeRef> = HashMap::new();
    // Relationships already in the language asked for are checked by that
    // language's own rules once their ends are typed, not by the core's.
    let mut direct: Vec<ObjectId> = vec![];
    for r in &mut relations {
        if r.ty.package() == language && language != motif_core::PREFIX {
            direct.push(r.id.clone());
            continue;
        }
        let (mut family, mut source, mut target) =
            (r.ty.clone(), r.source.clone(), r.target.clone());
        if family.package() != motif_core::PREFIX {
            exact.insert(r.id.clone(), r.ty.clone());
            let m = tables
                .get(family.package())
                .and_then(|t| t.relation_outbound(&family).into_iter().next().cloned());
            match m {
                Some(m) => {
                    if m.reversed {
                        std::mem::swap(&mut source, &mut target);
                    }
                    family = m.core.clone();
                }
                None => family = association.clone(),
            }
        }
        let (s, t) = (&core_of[&source].ty, &core_of[&target].ty);
        if !registry.allowed_relations(s, t).contains(&family) {
            r.note = Some(format!(
                "drawn as {}, which the core does not allow from {} to {}; kept as association",
                family.local_name(),
                s.local_name(),
                t.local_name()
            ));
            // Kept, so a later trip into a language that allows it restores it.
            let was = exact.remove(&r.id).unwrap_or(family.clone());
            r.properties.push(Property {
                key: keys::WAS.into(),
                value: was.to_string(),
            });
            family = association.clone();
            // The drawing's direction.
            source = r.source.clone();
            target = r.target.clone();
        }
        let mut c = Concept::relationship(family, source, target).with_id(r.id.clone());
        c.name = r.name.clone();
        c.documentation = r.documentation.clone();
        c.properties = r.properties.clone();
        // Attributes ride along under their language, as translation keeps them.
        for (k, v) in &r.attributes {
            c.properties.push(Property {
                key: format!("{}:{k}", r.ty.package()),
                value: value_text(v),
            });
        }
        commands.push(Command::Create(Box::new(c)));
    }
    core_model.apply(&actor, commands)?;

    // 6. Into the language asked for.
    let mut out: Vec<Concept> = if language == motif_core::PREFIX {
        core_model.visible(&actor).cloned().collect()
    } else {
        let t = tr.translate(&core_model, &actor, language);
        let mut concepts = t.concepts;
        let have: HashSet<ObjectId> = concepts.iter().map(|c| c.id.clone()).collect();
        let types: HashMap<ObjectId, TypeRef> = concepts
            .iter()
            .map(|c| (c.id.clone(), c.ty.clone()))
            .collect();
        let ttable = tables.get(language);
        for s in &t.report.steps {
            if have.contains(&s.id) {
                continue;
            }
            let Ok(c) = core_model.get(&actor, &s.id) else {
                continue;
            };
            let Some(e) = &c.endpoints else {
                report.leave(
                    format!("{} has no place for it", report.language),
                    s.name.clone(),
                );
                continue;
            };
            // A relationship the language has no way to say: its plainest one.
            let (Some(st), Some(tt)) = (types.get(&e.source), types.get(&e.target)) else {
                continue;
            };
            let plain = ttable.and_then(|tb| {
                tb.relation_inbound(&association).into_iter().find_map(|m| {
                    let (a, b) = if m.reversed { (tt, st) } else { (st, tt) };
                    registry
                        .allowed_relations(a, b)
                        .contains(&m.language_type)
                        .then(|| (m.language_type.clone(), m.reversed))
                })
            });
            match plain {
                Some((ty, rev)) => {
                    let mut x = c.clone();
                    x.ty = ty;
                    if rev {
                        x.endpoints = Some(Endpoints {
                            source: e.target.clone(),
                            target: e.source.clone(),
                        });
                    }
                    x.properties.push(Property {
                        key: motif_core::CORE_KEY.into(),
                        value: c.ty.to_string(),
                    });
                    if let Some(r) = relations.iter_mut().find(|r| r.id == c.id) {
                        r.note = Some(format!(
                            "{} cannot say {} here; kept as {}",
                            report.language,
                            c.ty.local_name(),
                            x.ty.local_name()
                        ));
                    }
                    concepts.push(x);
                }
                None => report.leave(
                    format!("{} cannot relate these", report.language),
                    s.name.clone(),
                ),
            }
        }
        report.translation = Some(t.report);
        concepts
    };

    // Types written in the target language stay exactly as written, where
    // every relationship stays legal.
    let mut types: HashMap<ObjectId, TypeRef> =
        out.iter().map(|c| (c.id.clone(), c.ty.clone())).collect();
    for e in elements.iter().filter(|e| e.ty.package() == language) {
        let Some(now) = types.get(&e.id) else {
            continue;
        };
        if now == &e.ty {
            continue;
        }
        let mut trial = types.clone();
        trial.insert(e.id.clone(), e.ty.clone());
        let legal = out.iter().all(|r| match &r.endpoints {
            Some(x) if x.source == e.id || x.target == e.id => registry
                .allowed_relations(&trial[&x.source], &trial[&x.target])
                .contains(&r.ty),
            _ => true,
        });
        if legal {
            types = trial;
        }
    }
    for c in &mut out {
        if c.endpoints.is_none() {
            if let Some(t) = types.get(&c.id) {
                if t != &c.ty {
                    c.ty = t.clone();
                    c.properties.retain(|p| {
                        p.key != motif_core::CORE_KEY && p.key != format!("{language}:type")
                    });
                }
            }
        }
    }
    for c in &mut out {
        let (Some(e), Some(want)) = (&c.endpoints, exact.get(&c.id)) else {
            continue;
        };
        if want.package() != language || want == &c.ty {
            continue;
        }
        let (Some(st), Some(tt)) = (types.get(&e.source), types.get(&e.target)) else {
            continue;
        };
        if registry.allowed_relations(st, tt).contains(want) {
            c.ty = want.clone();
            c.properties.retain(|p| p.key != motif_core::CORE_KEY);
        }
    }
    // Relationships written in the language asked for, between their ends'
    // final types.
    let plain = tables.get(language).and_then(|tb| {
        tb.relation_inbound(&association)
            .into_iter()
            .next()
            .map(|m| (m.language_type.clone(), m.reversed))
    });
    for id in &direct {
        let r = relations.iter_mut().find(|r| &r.id == id).unwrap();
        let (Some(st), Some(tt)) = (types.get(&r.source), types.get(&r.target)) else {
            continue;
        };
        let mut c = Concept::relationship(r.ty.clone(), r.source.clone(), r.target.clone())
            .with_id(r.id.clone());
        c.name = r.name.clone();
        c.documentation = r.documentation.clone();
        c.properties = r.properties.clone();
        c.attributes = r
            .attributes
            .iter()
            .filter(|(k, v)| registry.check_value(&r.ty, k, v).is_ok())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        if !registry.allowed_relations(st, tt).contains(&r.ty) {
            let Some((p, rev)) = plain.clone() else {
                report.leave(
                    format!("{} cannot relate these", report.language),
                    r.name.clone(),
                );
                continue;
            };
            let (a, b) = if rev { (tt, st) } else { (st, tt) };
            if !registry.allowed_relations(a, b).contains(&p) {
                report.leave(
                    format!("{} cannot relate these", report.language),
                    r.name.clone(),
                );
                continue;
            }
            r.note = Some(format!(
                "{} is not allowed from {} to {}; kept as {}",
                r.ty.local_name(),
                st.local_name(),
                tt.local_name(),
                p.local_name()
            ));
            c.properties.push(Property {
                key: keys::WAS.into(),
                value: r.ty.to_string(),
            });
            c.ty = p;
            c.attributes.clear();
            if rev {
                c.endpoints = Some(Endpoints {
                    source: r.target.clone(),
                    target: r.source.clone(),
                });
            }
        }
        out.push(c);
    }

    // Attributes the element had in its own language, where they still fit.
    for c in &mut out {
        let own = elements
            .iter()
            .find(|e| e.id == c.id)
            .map(|e| (&e.ty, &e.attributes))
            .or_else(|| {
                relations
                    .iter()
                    .find(|r| r.id == c.id)
                    .map(|r| (&r.ty, &r.attributes))
            });
        if let Some((ty, attrs)) = own {
            for (k, v) in attrs {
                if !c.attributes.contains_key(k) && registry.check_value(&c.ty, k, v).is_ok() {
                    c.attributes.insert(k.clone(), v.clone());
                    c.properties
                        .retain(|p| p.key != format!("{}:{k}", ty.package()));
                }
            }
        }
    }

    // 7. The model, with specialisations.
    let mut model = Model::new(registry.clone());
    let mut meta = ModelMeta {
        id: format!("graffle-{}", std::process::id()),
        name: drawing
            .data
            .iter()
            .find(|(k, _)| k == keys::MODEL)
            .map(|(_, v)| v.clone())
            .or_else(|| options.name.clone())
            .unwrap_or_else(|| "OmniGraffle drawing".into()),
        ..Default::default()
    };
    let mut specs: HashMap<(TypeRef, String), String> = HashMap::new();
    for c in &mut out {
        let Some(e) = elements.iter().find(|e| e.id == c.id) else {
            continue;
        };
        let Some(name) = &e.specialisation else {
            continue;
        };
        let key = (c.ty.clone(), name.clone());
        let id = specs
            .entry(key)
            .or_insert_with(|| format!("spec-{}-{}", c.ty.local_name(), camel(name)))
            .clone();
        if !meta.specialisations.iter().any(|s| s.id == id) {
            meta.specialisations
                .push(motif_model::view::Specialisation {
                    id: id.clone(),
                    name: name.clone(),
                    concept_type: c.ty.clone(),
                    image_path: None,
                    features: vec![],
                });
        }
        c.specialisation = Some(id);
    }
    out.sort_by_key(|c| c.endpoints.is_some());
    let mut commands = vec![Command::SetMeta(Box::new(meta))];
    commands.extend(out.iter().cloned().map(|c| Command::Create(Box::new(c))));
    model.apply(&actor, commands)?;

    // The report: how each element and relationship got its type.
    let ty_of = |id: &ObjectId| model.get(&actor, id).ok().map(|c| c.ty.clone());
    for e in &elements {
        let Some(ty) = ty_of(&e.id) else { continue };
        let note = report.translation.as_ref().and_then(|t| {
            t.steps
                .iter()
                .find(|s| s.id == e.id)
                .and_then(|s| match &s.kind {
                    StepKind::StandIn { core, used } => Some(format!(
                        "{} has no {core}; {used} stands in",
                        report.language
                    )),
                    StepKind::NeedsHint { default, .. } => {
                        Some(format!("could be several types; {default} used"))
                    }
                    _ => None,
                })
        });
        report.elements.push(Typed {
            sheet: drawing.sheets[e.first.0].title.clone(),
            graphic: e.first.1,
            name: e.name.clone(),
            read_as: e.ty.clone(),
            ty,
            how: e.how.clone(),
            note: note.filter(|_| e.ty.package() != language),
        });
    }
    for r in &relations {
        let Some(ty) = ty_of(&r.id) else { continue };
        let name = |id: &ObjectId| {
            model
                .get(&actor, id)
                .map(|c| c.name.clone())
                .unwrap_or_default()
        };
        report.relationships.push(Typed {
            sheet: drawing.sheets[r.first.0].title.clone(),
            graphic: r.first.1,
            name: format!(
                "{} {} {}",
                name(&r.source),
                ty.local_name(),
                name(&r.target)
            ),
            read_as: r.ty.clone(),
            ty,
            how: r.how.clone(),
            note: r.note.clone().or_else(|| {
                report.translation.as_ref().and_then(|t| {
                    t.steps
                        .iter()
                        .find(|s| s.id == r.id)
                        .and_then(|s| match &s.kind {
                            StepKind::StandIn { core, used } => Some(format!(
                                "{} has no {core} here; {used} stands in",
                                report.language
                            )),
                            _ => None,
                        })
                })
            }),
        });
    }

    // 8. One view per canvas.
    let mut views = vec![];
    for (si, sheet) in drawing.sheets.iter().enumerate() {
        let v = view_of(
            sheet,
            &placed[si],
            &nest_rel[si],
            &model,
            &actor,
            language,
            si,
        );
        views.push(Command::CreateView(Box::new(v)));
    }
    model.apply(&actor, views)?;
    model.clear_history();
    Ok(Imported { model, report })
}

fn bounds_of(r: &Rect, origin: (f64, f64)) -> Bounds {
    Bounds {
        x: Some((r.x - origin.0).round() as i32),
        y: Some((r.y - origin.1).round() as i32),
        width: Some(r.w.round() as i32),
        height: Some(r.h.round() as i32),
    }
}

fn hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn view_of(
    sheet: &Sheet,
    placed: &HashMap<i64, Placed>,
    nested: &HashMap<i64, Option<ObjectId>>,
    model: &Model,
    actor: &Actor,
    language: &str,
    si: usize,
) -> View {
    let value = |k: &str| {
        sheet
            .data
            .iter()
            .find(|(x, _)| x == k)
            .map(|(_, v)| v.clone())
    };
    let id = value(keys::ID).unwrap_or_else(|| format!("graffle-view-{si}"));
    let mut v = View::new(
        id,
        motif_archimate::t("ArchimateDiagramModel"),
        sheet.title.clone(),
    );
    if let Some(vp) = value(keys::VIEWPOINT) {
        if model
            .registry()
            .viewpoint(motif_archimate::PREFIX, &vp)
            .is_some()
        {
            v.viewpoint = Some(vp);
        }
    }
    let c4 = language == motif_c4::PREFIX || value(keys::NOTATION).as_deref() == Some("c4");
    // A sheet Motif wrote keeps the notation it was drawn in. A drawing
    // made in OmniGraffle opens as drawn (its own shapes, colours and
    // arrows), and can be switched to any other notation.
    let from_motif =
        value(keys::ID).is_some() || sheet.shapes.iter().any(|s| s.value(keys::SHAPE).is_some());
    if c4 {
        v.set_notation(Some("c4"));
    } else if let Some(n) = value(keys::NOTATION) {
        v.set_notation(Some(&n));
    } else if !from_motif {
        v.set_notation(Some("graffle"));
    }
    // Which shapes become view objects, and their ids.
    let mut ids: HashMap<i64, ObjectId> = HashMap::new();
    let mut used: HashSet<String> = HashSet::new();
    for s in &sheet.shapes {
        let keep = match placed.get(&s.id) {
            Some(Placed::Element(c)) => model.get(actor, c).is_ok(),
            Some(Placed::Note) => true,
            None => false,
        };
        if !keep {
            continue;
        }
        let mut id = s
            .value(keys::SHAPE)
            .map(str::to_string)
            .unwrap_or_else(|| format!("graffle-{si}-shape-{}", s.id));
        if !used.insert(id.clone()) {
            id = format!("graffle-{si}-shape-{}", s.id);
            used.insert(id.clone());
        }
        ids.insert(s.id, ObjectId::from(id));
    }
    // Nesting: only where it means a relationship (or holds a note).
    let kept: Vec<&Shape> = sheet
        .shapes
        .iter()
        .filter(|s| ids.contains_key(&s.id))
        .collect();
    let geo = parents(&kept);
    let mut parent: HashMap<i64, i64> = HashMap::new();
    for (c, p) in geo {
        let holder_is_element = matches!(placed.get(&p), Some(Placed::Element(_)));
        let ok = match placed.get(&c) {
            Some(Placed::Note) => true,
            Some(Placed::Element(_)) => {
                holder_is_element
                    && nested
                        .get(&c)
                        .and_then(|r| r.as_ref())
                        .is_some_and(|r| r.0 == PLAIN || model.get(actor, r).is_ok())
            }
            None => false,
        };
        if ok {
            parent.insert(c, p);
        }
    }
    let make = |s: &Shape, origin: (f64, f64)| -> ViewObject {
        let (ty, concept, texts, name) = match placed.get(&s.id) {
            Some(Placed::Element(c)) => (
                motif_archimate::t("DiagramObject"),
                Some(c.clone()),
                BTreeMap::new(),
                String::new(),
            ),
            _ => {
                let saved = s
                    .value(keys::TYPE)
                    .and_then(|t| TypeRef::parse(t).ok())
                    .filter(|t| t == &motif_archimate::t("Group"));
                match saved {
                    Some(g) => (g, None, BTreeMap::new(), s.text.clone()),
                    None => (
                        motif_archimate::t("Note"),
                        None,
                        BTreeMap::from([("content".to_string(), s.text.clone())]),
                        String::new(),
                    ),
                }
            }
        };
        let mut style = BTreeMap::new();
        if let Some(f) = s.fill {
            if concept.is_none() || !c4 {
                style.insert("fillColor".to_string(), hex(f));
            }
        }
        if let Some(c) = s.stroke_colour {
            style.insert("lineColor".to_string(), hex(c));
        }
        if concept.is_none() && s.fill.is_none() && !s.stroke {
            style.insert("borderType".to_string(), "2".into());
        }
        if let Some(c) = s.text_colour {
            style.insert("fontColor".to_string(), hex(c));
        }
        // The shape's look in the drawing, for the OmniGraffle notation.
        let mut features = vec![feature(look::SHAPE, &s.shape)];
        if s.rounded {
            features.push(feature(look::ROUNDED, "true"));
        }
        if s.dashed {
            features.push(feature(look::DASHED, "true"));
        }
        ViewObject {
            id: ids[&s.id].clone(),
            ty,
            name,
            bounds: Some(bounds_of(&s.bounds, origin)),
            concept,
            view_ref: None,
            style,
            picture: None,
            texts,
            properties: vec![],
            features,
            children: vec![],
            connections: vec![],
        }
    };
    // Build from the outside in.
    fn build(
        at: Option<i64>,
        sheet: &Sheet,
        parent: &HashMap<i64, i64>,
        ids: &HashMap<i64, ObjectId>,
        make: &dyn Fn(&Shape, (f64, f64)) -> ViewObject,
    ) -> Vec<ViewObject> {
        let origin = at
            .and_then(|p| sheet.shape(p))
            .map(|s| (s.bounds.x, s.bounds.y))
            .unwrap_or((0.0, 0.0));
        sheet
            .shapes
            .iter()
            .filter(|s| ids.contains_key(&s.id) && parent.get(&s.id).copied() == at)
            .map(|s| {
                let mut o = make(s, origin);
                o.children = build(Some(s.id), sheet, parent, ids, make);
                o
            })
            .collect()
    }
    v.children = build(None, sheet, &parent, &ids, &make);

    // Lines: relationships, and plain lines to or from notes.
    for l in &sheet.lines {
        let (Some(a), Some(b)) = (
            l.tail.and_then(|t| ids.get(&t)),
            l.head.and_then(|h| ids.get(&h)),
        ) else {
            continue;
        };
        let (pa, pb) = (placed.get(&l.tail.unwrap()), placed.get(&l.head.unwrap()));
        let lid = l
            .value(keys::SHAPE)
            .map(ObjectId::from)
            .unwrap_or_else(|| ObjectId::from(format!("graffle-{si}-line-{}", l.id)));
        let conn = match (pa, pb) {
            (Some(Placed::Element(x)), Some(Placed::Element(y))) => {
                // The relationship this line was read as (or the one
                // joining the same two elements).
                let rel = l
                    .value(keys::ID)
                    .map(ObjectId::from)
                    .filter(|id| model.get(actor, id).is_ok())
                    .or_else(|| {
                        let id = ObjectId::from(format!("graffle-{si}-{}", l.id));
                        model.get(actor, &id).is_ok().then_some(id)
                    })
                    .or_else(|| {
                        model
                            .relationships_of(x)
                            .find(|r| {
                                r.endpoints.as_ref().is_some_and(|e| {
                                    (&e.source == x && &e.target == y)
                                        || (&e.source == y && &e.target == x)
                                })
                            })
                            .map(|r| r.id.clone())
                    });
                let Some(rel) = rel else { continue };
                let Ok(r) = model.get(actor, &rel) else {
                    continue;
                };
                let e = r.endpoints.as_ref().unwrap();
                let forward = &e.source == x;
                let (s, t) = if forward { (a, b) } else { (b, a) };
                ViewConnection {
                    id: lid,
                    ty: motif_archimate::t("Connection"),
                    name: String::new(),
                    source: s.clone(),
                    target: t.clone(),
                    relationship: Some(rel),
                    bendpoints: vec![],
                    style: line_style(l),
                    texts: BTreeMap::new(),
                    properties: vec![],
                    features: line_look(l, forward),
                    connections: vec![],
                }
            }
            (Some(_), Some(_)) => ViewConnection {
                id: lid,
                ty: motif_archimate::t("DiagramModelConnection"),
                name: l.label.clone(),
                source: a.clone(),
                target: b.clone(),
                relationship: None,
                bendpoints: vec![],
                style: line_style(l),
                texts: BTreeMap::new(),
                properties: vec![],
                features: line_look(l, true),
                connections: vec![],
            },
            _ => continue,
        };
        if v.connections().iter().any(|c| c.id == conn.id) {
            continue;
        }
        let src = conn.source.clone();
        if let Some(o) = v.object_mut(&src) {
            o.connections.push(conn);
        }
    }
    v
}

fn feature(key: &str, value: &str) -> motif_model::Property {
    motif_model::Property {
        key: key.into(),
        value: value.into(),
    }
}

/// A line's colour and width in the drawing.
fn line_style(l: &Line) -> BTreeMap<String, String> {
    let mut style = BTreeMap::new();
    if let Some(c) = l.colour {
        style.insert("lineColor".to_string(), hex(c));
    }
    if let Some(w) = l.width {
        style.insert("lineWidth".to_string(), format!("{}", w.round().max(1.0)));
    }
    style
}

/// A line's arrows and dashes in the drawing, for the OmniGraffle
/// notation. `forward` is false when the relationship runs from the line's
/// head to its tail, so the ends swap.
fn line_look(l: &Line, forward: bool) -> Vec<motif_model::Property> {
    let (head, tail) = if forward {
        (&l.head_arrow, &l.tail_arrow)
    } else {
        (&l.tail_arrow, &l.head_arrow)
    };
    vec![
        feature(look::HEAD, head),
        feature(look::TAIL, tail),
        feature(look::PATTERN, &l.pattern.to_string()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_people_type_resolve() {
        let r = crate::registry();
        let el = ConceptKind::Element;
        assert_eq!(
            resolve(&r, "application component", "archimate", el),
            Some(motif_archimate::t("ApplicationComponent"))
        );
        assert_eq!(
            resolve(&r, "c4:Container", "archimate", el),
            Some(motif_c4::t("Container"))
        );
        assert_eq!(
            resolve(&r, "Process", "c4", el),
            Some(motif_core::t("Process"))
        );
        assert_eq!(
            resolve(&r, "serving", "archimate", ConceptKind::Relationship),
            Some(motif_archimate::t("ServingRelationship"))
        );
        assert_eq!(resolve(&r, "nonsense thing", "archimate", el), None);
    }

    #[test]
    fn words_on_shapes() {
        let r = crate::registry();
        let w = read_words(
            "Internet Banking\n[Container: Java and Spring MVC]\nDelivers content",
            &r,
            "c4",
        );
        assert_eq!(w.ty, Some(motif_c4::t("Container")));
        assert_eq!(w.name, "Internet Banking");
        assert_eq!(w.technology.as_deref(), Some("Java and Spring MVC"));
        assert_eq!(w.description, "Delivers content");
        let w = read_words("«Application Component»\nCRM", &r, "archimate");
        assert_eq!(w.ty, Some(motif_archimate::t("ApplicationComponent")));
        assert_eq!(w.name, "CRM");
        let w = read_words("Customer\n[External Person]", &r, "c4");
        assert!(w.external);
    }
}
