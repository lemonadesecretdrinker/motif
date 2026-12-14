//! Publish a model: one report that holds every view, drawn, with words
//! that say what the view shows, and every matrix the model can give.
//!
//! Nothing here is typed twice. The words come from the model: the view's
//! viewpoint (why the view exists and who it is for), what the view holds,
//! which layers it joins, what is at its centre, and what the model knows
//! about these elements that the view does not draw. The author's own
//! description of a view comes first when there is one.
//!
//! The matrices come in four families:
//! - **Relationship matrices**: one for each relationship type between
//!   each pair of layers (application support, CRUD, responsibility,
//!   traceability, deployment, decomposition, interaction N²...). Rows and
//!   columns hold every element of the types in play, so an empty row is
//!   a finding, not a gap in the picture.
//! - **Derived matrices**: what the model implies across layers, by the
//!   valid derivation rules of ArchiMate 3.2 (Appendix B), with the route
//!   for each mark.
//! - **Coverage matrices**: where each element appears, what each view
//!   covers, how the layers join, which relationship types join which
//!   element types.
//! - **Property matrices**: the properties each element carries.
//!
//! [`Report::to_html`] writes one page that opens in any browser, prints
//! to PDF and needs no other files.

mod html;
mod viewpoints;

use motif_explore::{Certainty, Graph, Kind, Layer, Node, Step};
use motif_meta::{Registry, TypeRef};
use motif_model::security::Actor;
use motif_model::view::{Folder, View, ViewObject};
use motif_model::{Model, ObjectId};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// What to put in a report.
#[derive(Clone, Debug)]
pub struct Options {
    /// Title in place of the model's name.
    pub title: Option<String>,
    /// Add the derived matrices (ArchiMate derivation rules).
    pub derived: bool,
    /// Add the matrices at all.
    pub matrices: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            title: None,
            derived: true,
            matrices: true,
        }
    }
}

/// The published model.
#[derive(Clone, Debug)]
pub struct Report {
    pub title: String,
    /// The model's own purpose text.
    pub purpose: String,
    /// The model at a glance, in sentences.
    pub summary: Vec<String>,
    /// Elements per layer (or language), in layer order.
    pub layers: Vec<(String, usize)>,
    /// Relationships per type, most first.
    pub kinds: Vec<(String, usize)>,
    pub views: Vec<ViewPart>,
    pub matrices: Vec<Grid>,
    pub catalogue: Vec<Entry>,
    /// What the model leaves open, in sentences.
    pub gaps: Vec<String>,
}

/// One view of the report.
#[derive(Clone, Debug)]
pub struct ViewPart {
    pub id: ObjectId,
    pub anchor: String,
    pub name: String,
    /// The folder the view sits in, as a path ("Views / Business").
    pub folder: String,
    /// The viewpoint's name, when the view has one.
    pub viewpoint: Option<String>,
    /// The author's own description of the view.
    pub note: String,
    /// What the view shows, in paragraphs, written from the model.
    pub about: Vec<String>,
    /// Questions the view answers, from its viewpoint.
    pub answers: Vec<String>,
    /// Everything the view says, one sentence for each line or nesting.
    pub says: Vec<String>,
    /// What the model knows between these elements that the view does not draw.
    pub not_drawn: Vec<String>,
    /// The view's elements: (name, type, description).
    pub elements: Vec<(String, String, String)>,
    /// Matrices that hold this view's relationships: (anchor, title).
    pub matrices: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    Relationship,
    Derived,
    Coverage,
    Property,
}

impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Family::Relationship => "Relationship matrices",
            Family::Derived => "Derived matrices",
            Family::Coverage => "Coverage matrices",
            Family::Property => "Property matrices",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Family::Relationship => "Each matrix holds one relationship type between two layers. Rows and columns hold every element of the types in play. An empty row or column shows an element with no such relationship.",
            Family::Derived => "Each matrix holds relationships that the model implies but does not state. Motif finds them with the valid derivation rules of ArchiMate 3.2 (Appendix B). Each mark gives the route it comes from.",
            Family::Coverage => "These matrices show how the model is spread: where each element appears, what each view covers, and how the layers and types join.",
            Family::Property => "These matrices show the properties that each element carries.",
        }
    }
}

/// A matrix: rows, columns and the marks between them.
#[derive(Clone, Debug)]
pub struct Grid {
    pub anchor: String,
    pub family: Family,
    pub title: String,
    /// What the matrix shows and how to read it, in paragraphs.
    pub about: Vec<String>,
    /// What the rows and the columns are, for the corner cell.
    pub row_label: String,
    pub col_label: String,
    pub rows: Vec<Head>,
    pub cols: Vec<Head>,
    pub cells: BTreeMap<(usize, usize), Cell>,
    /// What the matrix shows that needs attention.
    pub findings: Vec<String>,
    /// The marks and what they mean.
    pub legend: Vec<(String, String)>,
    /// For a relationship matrix: (relationship type, source layer, target layer).
    pub joins: Option<(String, String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub name: String,
    /// The type (or other kind) in words.
    pub kind: String,
    /// Where the report says more about it.
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub mark: String,
    /// The full statement, shown on hover.
    pub note: String,
}

/// One element in the catalogue.
#[derive(Clone, Debug)]
pub struct Entry {
    pub anchor: String,
    pub name: String,
    pub kind: String,
    pub layer: String,
    pub description: String,
    /// Views it appears in: (anchor, name).
    pub views: Vec<(String, String)>,
    /// Its relationships, as sentences.
    pub relations: Vec<String>,
}

/// The views to show, in the order the model's folders hold them.
fn ordered_views<'a>(model: &'a Model, actor: &'a Actor) -> Vec<(&'a View, String)> {
    let visible: Vec<&View> = model.visible_views(actor).collect();
    let by_id: HashMap<&ObjectId, &View> = visible.iter().map(|v| (&v.id, *v)).collect();
    let mut out: Vec<(&View, String)> = vec![];
    let mut seen: HashSet<&ObjectId> = HashSet::new();
    fn walk<'a>(
        f: &'a Folder,
        path: &str,
        by_id: &HashMap<&ObjectId, &'a View>,
        seen: &mut HashSet<&'a ObjectId>,
        out: &mut Vec<(&'a View, String)>,
    ) {
        let here = if path.is_empty() {
            f.name.clone()
        } else {
            format!("{path} / {}", f.name)
        };
        for id in &f.items {
            if let Some(v) = by_id.get(id) {
                if seen.insert(&v.id) {
                    out.push((v, here.clone()));
                }
            }
        }
        for sub in &f.folders {
            walk(sub, &here, by_id, seen, out);
        }
    }
    for f in &model.meta().folders {
        walk(f, "", &by_id, &mut seen, &mut out);
    }
    for v in visible {
        if seen.insert(&v.id) {
            out.push((v, String::new()));
        }
    }
    out
}

/// A layer, or for types outside ArchiMate's layers, their language.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Group {
    order: usize,
    name: String,
}

fn group(registry: &Registry, ty: &TypeRef) -> Group {
    match Layer::of(registry, ty) {
        Layer::Other if ty.package() != motif_archimate::PREFIX => {
            let name = registry
                .package(ty.package())
                .map(|p| p.name.clone())
                .unwrap_or_else(|| ty.package().to_uppercase());
            Group { order: 100, name }
        }
        Layer::Other => Group {
            order: 99,
            name: "Other".into(),
        },
        l => Group {
            order: Layer::ALL.iter().position(|x| *x == l).unwrap_or(99),
            name: l.name().into(),
        },
    }
}

/// A type's name in words, lower case for use in a sentence: "business actor".
pub fn type_words(ty: &TypeRef) -> String {
    motif_render::type_words(ty)
}

fn lower(s: &str) -> String {
    // Keep acronyms ("API", "VLAN") as they are.
    s.split(' ')
        .map(|w| {
            if w.chars().skip(1).any(|c| c.is_uppercase()) {
                w.to_string()
            } else {
                w.to_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn plural(word: &str, n: usize) -> String {
    if n == 1
        || ["software", "equipment", "material", "data", "information"]
            .iter()
            .any(|w| word.ends_with(w))
    {
        return word.to_string();
    }
    if word.ends_with('y') && !word.ends_with("ey") && !word.ends_with("ay") {
        format!("{}ies", &word[..word.len() - 1])
    } else if word.ends_with('s') || word.ends_with("ch") || word.ends_with('x') {
        format!("{word}es")
    } else {
        format!("{word}s")
    }
}

fn count(n: usize, word: &str) -> String {
    format!("{n} {}", plural(word, n))
}

/// "a, b and c".
fn list(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{} and {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

/// At most `max` names, then "and N more".
fn some(names: &[String], max: usize) -> String {
    if names.len() <= max {
        list(names)
    } else {
        let mut head: Vec<String> = names[..max].to_vec();
        head.push(format!("{} more", names.len() - max));
        list(&head)
    }
}

fn slug(prefix: &str, s: &str, used: &mut HashSet<String>) -> String {
    let mut base: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    let base = format!("{prefix}-{}", base.trim_matches('-'));
    let mut out = base.clone();
    let mut n = 2;
    while !used.insert(out.clone()) {
        out = format!("{base}-{n}");
        n += 1;
    }
    out
}

/// The verb for a relationship, from its source, in a sentence.
fn verb(g: &Graph, r: usize) -> String {
    let info = g.rel(r);
    if info.kind == Kind::Other {
        return format!("is related ({}) to", lower(&type_words(&info.ty)));
    }
    if info.kind == Kind::Access && info.access.is_none() {
        // Archi leaves its default, write, out of the file.
        return "writes".into();
    }
    info.verb_from(info.source).to_string()
}

fn kind_name(ty: &TypeRef) -> String {
    let w = type_words(ty);
    w.strip_suffix(" Relationship").unwrap_or(&w).to_string()
}

/// One statement: "Customer (business actor) is assigned to Insurant (business role)."
fn statement(g: &Graph, r: usize) -> String {
    let info = g.rel(r);
    let s = g.node(info.source);
    let t = g.node(info.target);
    let mut out = format!(
        "{} ({}) {} {} ({})",
        s.name,
        lower(&type_words(&s.ty)),
        verb(g, r),
        t.name,
        lower(&type_words(&t.ty))
    );
    if !info.name.trim().is_empty() {
        out.push_str(&format!(", named \"{}\"", info.name.trim()));
    }
    out.push('.');
    out
}

/// What a relationship type says between layers, for the words under a view.
fn meaning(kind: Kind) -> &'static str {
    match kind {
        Kind::Serving => "which elements give services to which",
        Kind::Realization => "which elements make which real",
        Kind::Assignment => "who or what does the work",
        Kind::Access => "which behaviour reads or writes which data",
        Kind::Flow => "what passes from one element to the next",
        Kind::Triggering => "which step starts the next",
        Kind::Composition => "what each element is made of",
        Kind::Aggregation => "what each element groups",
        Kind::Influence => "what affects which motivation",
        Kind::Association => "other links between them",
        Kind::Specialization => "which element is a kind of which",
        Kind::Other => "how they relate",
    }
}

/// Build the report. `actor` decides what may be read: what the actor may
/// not read is never drawn, counted or named.
pub fn publish(model: &Model, actor: &Actor, opts: &Options) -> Report {
    let registry = model.registry();
    let q = model.query(actor);
    let g = Graph::new(&q, registry);
    let views = ordered_views(model, actor);

    let elements: Vec<Node> = (0..g.len())
        .filter(|&n| !g.node(n).is_relationship)
        .collect();
    let groups: HashMap<Node, Group> = elements
        .iter()
        .map(|&n| (n, group(registry, &g.node(n).ty)))
        .collect();

    // Anchors.
    let mut used = HashSet::new();
    let view_anchor: HashMap<ObjectId, String> = views
        .iter()
        .map(|(v, _)| (v.id.clone(), slug("view", &v.name, &mut used)))
        .collect();
    let el_anchor: HashMap<Node, String> = elements
        .iter()
        .map(|&n| (n, slug("el", &g.node(n).name, &mut used)))
        .collect();

    // Where each element appears.
    let mut appears: HashMap<Node, Vec<usize>> = HashMap::new();
    for (i, (v, _)) in views.iter().enumerate() {
        let mut here: BTreeSet<Node> = BTreeSet::new();
        for o in v.objects() {
            if let Some(n) = o.concept.as_ref().and_then(|c| g.lookup(c)) {
                if !g.node(n).is_relationship {
                    here.insert(n);
                }
            }
        }
        for n in here {
            appears.entry(n).or_default().push(i);
        }
    }

    let mut matrices: Vec<Grid> = vec![];
    if opts.matrices {
        matrices.extend(relationship_grids(
            &g, registry, &elements, &groups, &el_anchor, &mut used,
        ));
        if opts.derived {
            matrices.extend(derived_grids(&g, registry, &groups, &el_anchor, &mut used));
        }
        matrices.extend(coverage_grids(
            &g,
            model,
            &views,
            &elements,
            &groups,
            &appears,
            &el_anchor,
            &view_anchor,
            &mut used,
        ));
        matrices.extend(property_grids(
            model, actor, &g, &elements, &el_anchor, &mut used,
        ));
    }

    let view_parts: Vec<ViewPart> = views
        .iter()
        .map(|(v, folder)| {
            view_part(
                &g,
                registry,
                v,
                folder,
                &view_anchor,
                &appears,
                &matrices,
                &groups,
            )
        })
        .collect();

    // Counts.
    let mut layer_count: BTreeMap<Group, usize> = BTreeMap::new();
    for n in &elements {
        *layer_count.entry(groups[n].clone()).or_default() += 1;
    }
    let mut kind_count: BTreeMap<String, usize> = BTreeMap::new();
    for r in g.rels() {
        *kind_count.entry(kind_name(&r.ty)).or_default() += 1;
    }
    let mut kinds: Vec<(String, usize)> = kind_count.into_iter().collect();
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let layers: Vec<(String, usize)> = layer_count
        .iter()
        .map(|(k, n)| (k.name.clone(), *n))
        .collect();

    let title = opts
        .title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| {
            if model.meta().name.trim().is_empty() {
                "Model report".into()
            } else {
                model.meta().name.clone()
            }
        });

    let unused: Vec<Node> = elements
        .iter()
        .copied()
        .filter(|n| !appears.contains_key(n))
        .collect();
    let undocumented = elements
        .iter()
        .filter(|&&n| {
            model
                .get(actor, &g.node(n).id)
                .map(|c| c.documentation.trim().is_empty())
                .unwrap_or(true)
        })
        .count();

    let mut summary = vec![format!(
        "The model holds {}, {} and {}.",
        count(elements.len(), "element"),
        count(g.rels().len(), "relationship"),
        count(views.len(), "view")
    )];
    if let Some((name, n)) = layers.iter().max_by_key(|(_, n)| *n) {
        let spread: Vec<String> = layers.iter().map(|(l, n)| format!("{l} ({n})")).collect();
        summary.push(format!(
            "The elements are in these layers: {}. The {} layer has the most elements ({}).",
            list(&spread),
            name,
            n
        ));
    }
    if let Some((k, n)) = kinds.first() {
        summary.push(format!(
            "The most frequent relationship type is {} ({} of {}).",
            lower(k),
            n,
            g.rels().len()
        ));
    }
    if opts.matrices {
        let mut fam: BTreeMap<Family, usize> = BTreeMap::new();
        for m in &matrices {
            *fam.entry(m.family).or_default() += 1;
        }
        let parts: Vec<String> = fam
            .iter()
            .map(|(f, n)| format!("{} {}", n, lower(f.name())))
            .collect();
        summary.push(format!(
            "This report draws every view and gives {}: {}.",
            count(matrices.len(), "matrix").replace("matrixes", "matrices"),
            list(&parts)
        ));
    }

    let mut gaps = vec![];
    if !unused.is_empty() {
        let names: Vec<String> = unused.iter().map(|&n| g.node(n).name.clone()).collect();
        gaps.push(format!(
            "{} {} in no view: {}.",
            count(unused.len(), "element"),
            if unused.len() == 1 { "is" } else { "are" },
            some(&names, 12)
        ));
    }
    if undocumented > 0 {
        gaps.push(format!(
            "{} of the {} elements have no description.",
            undocumented,
            elements.len()
        ));
    }
    let bare_views: Vec<String> = views
        .iter()
        .filter(|(v, _)| v.documentation.trim().is_empty())
        .map(|(v, _)| v.name.clone())
        .collect();
    if !bare_views.is_empty() {
        gaps.push(format!(
            "{} of the {} views have no description of their own: {}. This report writes one from the model, but only the author can say why the view exists.",
            bare_views.len(),
            views.len(),
            some(&bare_views, 8)
        ));
    }
    let drawn: HashSet<&ObjectId> = views
        .iter()
        .flat_map(|(v, _)| {
            v.connections()
                .into_iter()
                .filter_map(|c| c.relationship.as_ref())
        })
        .collect();
    let undrawn = g.rels().iter().filter(|r| !drawn.contains(&r.id)).count();
    if undrawn > 0 {
        gaps.push(format!(
            "{} of the {} relationships are drawn as a line in no view. Some of them show as nesting; the others are in the matrices only.",
            undrawn,
            g.rels().len()
        ));
    }
    let empty_rows: usize = matrices
        .iter()
        .filter(|m| m.family == Family::Relationship)
        .map(|m| m.findings.len())
        .sum();
    if empty_rows > 0 {
        gaps.push(format!(
            "The relationship matrices hold {} that need attention. Each matrix lists its own.",
            count(empty_rows, "finding")
        ));
    }

    // Catalogue.
    let mut sorted = elements.clone();
    sorted.sort_by(|a, b| {
        groups[a]
            .cmp(&groups[b])
            .then_with(|| type_words(&g.node(*a).ty).cmp(&type_words(&g.node(*b).ty)))
            .then_with(|| {
                g.node(*a)
                    .name
                    .to_lowercase()
                    .cmp(&g.node(*b).name.to_lowercase())
            })
    });
    let catalogue = sorted
        .iter()
        .map(|&n| {
            let info = g.node(n);
            let description = model
                .get(actor, &info.id)
                .map(|c| c.documentation.trim().to_string())
                .unwrap_or_default();
            let mut relations: Vec<String> =
                g.touching(n).iter().map(|&r| statement(&g, r)).collect();
            relations.sort();
            relations.dedup();
            Entry {
                anchor: el_anchor[&n].clone(),
                name: info.name.clone(),
                kind: type_words(&info.ty),
                layer: groups[&n].name.clone(),
                description,
                views: appears
                    .get(&n)
                    .map(|vs| {
                        vs.iter()
                            .map(|&i| {
                                let v = views[i].0;
                                (view_anchor[&v.id].clone(), v.name.clone())
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                relations,
            }
        })
        .collect();

    Report {
        title,
        purpose: model.meta().purpose.trim().to_string(),
        summary,
        layers,
        kinds,
        views: view_parts,
        matrices,
        catalogue,
        gaps,
    }
}

/// Every concept a view shows, its nesting, and its drawn lines.
struct Shown {
    elements: Vec<Node>,
    /// (outer, inner) element pairs from nesting.
    nested: Vec<(Node, Node)>,
    drawn: BTreeSet<usize>,
}

fn shown(g: &Graph, v: &View) -> Shown {
    let mut elements = vec![];
    let mut nested = vec![];
    fn walk(
        g: &Graph,
        objs: &[ViewObject],
        outer: Option<Node>,
        elements: &mut Vec<Node>,
        nested: &mut Vec<(Node, Node)>,
    ) {
        for o in objs {
            let me = o
                .concept
                .as_ref()
                .and_then(|c| g.lookup(c))
                .filter(|&n| !g.node(n).is_relationship);
            if let Some(n) = me {
                if !elements.contains(&n) {
                    elements.push(n);
                }
                if let Some(out) = outer {
                    nested.push((out, n));
                }
            }
            walk(g, &o.children, me.or(outer), elements, nested);
        }
    }
    walk(g, &v.children, None, &mut elements, &mut nested);
    let index: HashMap<&ObjectId, usize> = g
        .rels()
        .iter()
        .enumerate()
        .map(|(i, r)| (&r.id, i))
        .collect();
    let drawn = v
        .connections()
        .iter()
        .filter_map(|c| c.relationship.as_ref().and_then(|r| index.get(r).copied()))
        .collect();
    Shown {
        elements,
        nested,
        drawn,
    }
}

#[allow(clippy::too_many_arguments)]
fn view_part(
    g: &Graph,
    registry: &Registry,
    v: &View,
    folder: &str,
    view_anchor: &HashMap<ObjectId, String>,
    appears: &HashMap<Node, Vec<usize>>,
    matrices: &[Grid],
    groups: &HashMap<Node, Group>,
) -> ViewPart {
    let s = shown(g, v);
    let on: HashSet<Node> = s.elements.iter().copied().collect();
    let mut about = vec![];
    let mut answers = vec![];

    // Why the view exists.
    let vp_id = v.viewpoint.as_deref().filter(|x| !x.is_empty());
    let vp = vp_id.and_then(|id| registry.view_viewpoint(v.ty.package(), id));
    let vp_name = vp.map(|p| p.name.clone());
    let own = vp_id.and_then(|id| {
        if v.ty.package() == motif_archimate::PREFIX && !id.contains(':') {
            viewpoints::archimate(id)
        } else {
            None
        }
    });
    let mut layer_names: Vec<Group> = s.elements.iter().map(|n| groups[n].clone()).collect();
    layer_names.sort();
    layer_names.dedup();
    let layer_words = list(
        &layer_names
            .iter()
            .map(|l| l.name.clone())
            .collect::<Vec<_>>(),
    );
    match (&vp_name, own) {
        (Some(name), Some(p)) => {
            about.push(format!(
                "This view uses the {name} viewpoint. It {}. It is for {}.",
                p.shows, p.for_whom
            ));
            answers.extend(p.answers.iter().map(|a| a.to_string()));
        }
        (Some(name), None) => {
            let vp = vp.expect("named");
            let mut p = format!("This view uses the {name} viewpoint.");
            if !vp.stakeholders.is_empty() {
                p.push_str(&format!(" It is for {}.", list(&vp.stakeholders)));
            }
            about.push(p);
            answers.extend(vp.concerns.iter().cloned());
        }
        (None, _) if s.elements.is_empty() => {
            about.push("This view has no viewpoint and holds no model elements.".into());
        }
        (None, _) => {
            about.push(format!(
                "This view has no set viewpoint. It shows elements from the {layer_words} {}.",
                if layer_names.len() == 1 {
                    "layer"
                } else {
                    "layers"
                }
            ));
        }
    }

    // What it holds.
    if !s.elements.is_empty() {
        let mut by_type: BTreeMap<String, usize> = BTreeMap::new();
        for n in &s.elements {
            *by_type
                .entry(lower(&type_words(&g.node(*n).ty)))
                .or_default() += 1;
        }
        let mut types: Vec<(String, usize)> = by_type.into_iter().collect();
        types.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let words: Vec<String> = types.iter().map(|(t, n)| count(*n, t)).collect();
        let mut p = format!(
            "It shows {}: {}.",
            count(s.elements.len(), "element"),
            some(&words, 6)
        );
        if !s.drawn.is_empty() {
            let mut by_kind: BTreeMap<String, usize> = BTreeMap::new();
            for &r in &s.drawn {
                *by_kind.entry(lower(&kind_name(&g.rel(r).ty))).or_default() += 1;
            }
            let mut ks: Vec<(String, usize)> = by_kind.into_iter().collect();
            ks.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            let words: Vec<String> = ks.iter().map(|(k, n)| format!("{n} {k}")).collect();
            p.push_str(&format!(
                " It draws {}: {}.",
                count(s.drawn.len(), "relationship"),
                list(&words)
            ));
        }
        about.push(p);
    }

    // Nesting, as real relationships.
    let mut says: Vec<String> = s.drawn.iter().map(|&r| statement(g, r)).collect();
    let mut nest_rels: BTreeSet<usize> = BTreeSet::new();
    let mut loose_nesting = 0;
    for &(outer, inner) in &s.nested {
        let found = g.touching(outer).iter().copied().find(|&r| {
            let i = g.rel(r);
            (i.source == outer && i.target == inner) || (i.source == inner && i.target == outer)
        });
        match found {
            Some(r) if !s.drawn.contains(&r) => {
                if nest_rels.insert(r) {
                    says.push(format!(
                        "{} sits inside {}: {}",
                        g.node(inner).name,
                        g.node(outer).name,
                        statement(g, r)
                    ));
                }
            }
            Some(_) => {}
            None => loose_nesting += 1,
        }
    }
    if !nest_rels.is_empty() {
        about.push(format!(
            "{} {} inside other shapes. Each nesting stands for a relationship in the model, so the view needs no line for it.",
            count(nest_rels.len(), "shape"),
            if nest_rels.len() == 1 { "sits" } else { "sit" }
        ));
    }
    if loose_nesting > 0 {
        about.push(format!(
            "{} {} inside another shape with no relationship in the model to say why. Add the relationship, or take the shape out.",
            count(loose_nesting, "shape"),
            if loose_nesting == 1 { "sits" } else { "sit" }
        ));
    }

    // What it says between the layers.
    let mut across: BTreeMap<(Kind, Group, Group), usize> = BTreeMap::new();
    for r in s.drawn.iter().chain(nest_rels.iter()) {
        let i = g.rel(*r);
        if g.node(i.source).is_relationship || g.node(i.target).is_relationship {
            continue;
        }
        let (a, b) = (&groups[&i.source], &groups[&i.target]);
        if a != b && i.kind != Kind::Other {
            *across.entry((i.kind, a.clone(), b.clone())).or_default() += 1;
        }
    }
    let mut across: Vec<_> = across.into_iter().collect();
    across.sort_by_key(|x| std::cmp::Reverse(x.1));
    for ((k, a, b), n) in across.iter().take(3) {
        about.push(format!(
            "{} {} {} from the {} layer to the {} layer. {} {}.",
            n,
            lower(&kind_name(
                &k.type_ref()
                    .unwrap_or_else(|| motif_archimate::t("Association"))
            )),
            if *n == 1 {
                "relationship goes"
            } else {
                "relationships go"
            },
            a.name,
            b.name,
            if *n == 1 { "It shows" } else { "They show" },
            meaning(*k)
        ));
    }

    // What is at its centre.
    let mut degree: HashMap<Node, usize> = HashMap::new();
    for r in s.drawn.iter().chain(nest_rels.iter()) {
        let i = g.rel(*r);
        *degree.entry(i.source).or_default() += 1;
        *degree.entry(i.target).or_default() += 1;
    }
    if let Some((&n, &d)) = degree
        .iter()
        .filter(|(n, _)| !g.node(**n).is_relationship)
        .max_by(|a, b| {
            a.1.cmp(b.1)
                .then_with(|| g.node(*b.0).name.cmp(&g.node(*a.0).name))
        })
    {
        if d >= 3 {
            about.push(format!(
                "{} ({}) is at the centre of this view. It has {} here.",
                g.node(n).name,
                lower(&type_words(&g.node(n).ty)),
                count(d, "relationship")
            ));
        }
    }

    // What the view leaves out.
    let mut not_drawn: Vec<String> = vec![];
    let mut seen = HashSet::new();
    for &n in &s.elements {
        for &r in g.touching(n) {
            let i = g.rel(r);
            if on.contains(&i.source)
                && on.contains(&i.target)
                && !s.drawn.contains(&r)
                && !nest_rels.contains(&r)
                && seen.insert(r)
            {
                not_drawn.push(statement(g, r));
            }
        }
    }
    if !not_drawn.is_empty() {
        about.push(format!(
            "The model holds {} between these elements that the view does not draw. They are listed below the view.",
            count(not_drawn.len(), "more relationship")
        ));
    }
    let only_here: Vec<String> = s
        .elements
        .iter()
        .filter(|n| appears.get(n).is_some_and(|v| v.len() == 1))
        .map(|&n| g.node(n).name.clone())
        .collect();
    if !only_here.is_empty() && only_here.len() < s.elements.len() {
        about.push(format!(
            "{} {} in this view only: {}.",
            count(only_here.len(), "element"),
            if only_here.len() == 1 {
                "appears"
            } else {
                "appear"
            },
            some(&only_here, 6)
        ));
    }

    // Matrices that hold its relationships.
    let mut keys: HashSet<(String, String, String)> = HashSet::new();
    for r in s.drawn.iter().chain(nest_rels.iter()) {
        let i = g.rel(*r);
        if g.node(i.source).is_relationship || g.node(i.target).is_relationship {
            continue;
        }
        keys.insert((
            i.ty.as_str().to_string(),
            groups[&i.source].name.clone(),
            groups[&i.target].name.clone(),
        ));
    }
    let matrices: Vec<(String, String)> = matrices
        .iter()
        .filter(|m| m.family == Family::Relationship)
        .filter(|m| m.joins.as_ref().is_some_and(|k| keys.contains(k)))
        .map(|m| (m.anchor.clone(), m.title.clone()))
        .collect();

    let elements = s
        .elements
        .iter()
        .map(|&n| {
            let info = g.node(n);
            (info.name.clone(), type_words(&info.ty), String::new())
        })
        .collect();

    ViewPart {
        id: v.id.clone(),
        anchor: view_anchor[&v.id].clone(),
        name: v.name.clone(),
        folder: folder.to_string(),
        viewpoint: vp_name,
        note: v.documentation.trim().to_string(),
        about,
        answers,
        says,
        not_drawn,
        elements,
        matrices,
    }
}

/// The name and purpose of a relationship matrix, by what it joins.
fn relationship_title(kind: Kind, ty: &TypeRef, a: &Group, b: &Group) -> (String, String) {
    let same = a == b;
    let (an, bn) = (a.name.as_str(), b.name.as_str());
    let kn = kind_name(ty);
    let named = |s: &str| format!("{s}: {kn}, {an} to {bn}");
    match kind {
        Kind::Access => (
            if same {
                format!("CRUD matrix: {an} behaviour and data")
            } else {
                format!("CRUD matrix: {an} behaviour on {bn} data")
            },
            "It shows which behaviour reads and writes which data (create, read, update, delete). Use it to find data that nothing writes, data that nothing reads, and data that many writers share.".into(),
        ),
        Kind::Serving if an == "Application" && bn == "Business" => (
            named("Application support matrix"),
            "It shows which applications support which business behaviour and actors. Business work with no mark has no application support in the model.".into(),
        ),
        Kind::Serving if an == "Technology" && bn == "Application" => (
            named("Technology support matrix"),
            "It shows which technology services and nodes the applications rely on.".into(),
        ),
        Kind::Serving | Kind::Flow | Kind::Triggering if same => (
            format!("Interaction matrix (N²): {kn} in the {an} layer"),
            format!("It shows the {} between elements in the same layer. Read a row to see what an element sends or gives; read a column to see what it receives. Marks on both sides of the diagonal show a two-way dependency.", lower(&kn)),
        ),
        Kind::Serving => (
            named("Service dependency matrix"),
            "It shows which elements give services to which.".into(),
        ),
        Kind::Realization if bn == "Motivation" => (
            named("Requirements traceability matrix"),
            "It shows which elements make the goals, outcomes, principles and requirements real. A requirement with no mark has nothing to meet it.".into(),
        ),
        Kind::Realization if bn == "Strategy" => (
            named("Capability realisation matrix"),
            "It shows which elements make the capabilities and value streams real.".into(),
        ),
        Kind::Realization if an == "Implementation" => (
            named("Delivery matrix"),
            "It shows what the work packages and deliverables make real. An element with no mark has no work to deliver it.".into(),
        ),
        Kind::Realization => (
            named("Realisation matrix"),
            "It shows which elements make which real, from the more concrete to the more abstract. Use it to trace a design down the layers.".into(),
        ),
        Kind::Assignment if an == "Technology" || an == "Physical" => (
            named("Deployment matrix"),
            "It shows what runs on which technology.".into(),
        ),
        Kind::Assignment if an == "Implementation" || bn == "Implementation" => (
            named("Work allocation matrix"),
            "It shows who does which work.".into(),
        ),
        Kind::Assignment => (
            named("Responsibility matrix"),
            "It shows who or what does which behaviour: the active structure in the rows, the work in the columns. Work with no mark has nobody to do it.".into(),
        ),
        Kind::Composition | Kind::Aggregation => (
            named("Decomposition matrix"),
            format!("It shows what each element {}. Rows are the wholes; columns are the parts.", if kind == Kind::Composition { "is made of" } else { "groups" }),
        ),
        Kind::Influence => (
            named("Influence matrix"),
            "It shows which elements affect which. A mark gives the strength of the influence when the model has one.".into(),
        ),
        Kind::Association => (
            named("Association matrix"),
            "It shows the links that carry no stated direction or meaning. Many associations can show a place where a more exact relationship would say more.".into(),
        ),
        Kind::Specialization => (
            named("Specialisation matrix"),
            "It shows which element is a kind of which.".into(),
        ),
        Kind::Flow | Kind::Triggering => (
            named(if kind == Kind::Flow { "Flow matrix" } else { "Trigger matrix" }),
            "It shows what passes, or which step starts which, across layers.".into(),
        ),
        Kind::Other => (
            format!("{kn}: {an} to {bn}"),
            format!("It shows the {} relationships between these elements.", lower(&kn)),
        ),
    }
}

fn head_of(g: &Graph, n: Node, el_anchor: &HashMap<Node, String>) -> Head {
    Head {
        name: g.node(n).name.clone(),
        kind: type_words(&g.node(n).ty),
        link: el_anchor.get(&n).cloned(),
    }
}

fn sort_nodes(g: &Graph, nodes: &mut [Node]) {
    nodes.sort_by(|a, b| {
        type_words(&g.node(*a).ty)
            .cmp(&type_words(&g.node(*b).ty))
            .then_with(|| {
                g.node(*a)
                    .name
                    .to_lowercase()
                    .cmp(&g.node(*b).name.to_lowercase())
            })
            .then_with(|| a.cmp(b))
    });
}

/// Rows times columns above this keeps only the rows and columns with a mark.
const BIG: usize = 40_000;

fn access_mark(a: Option<&str>) -> &'static str {
    match a {
        Some("read") => "R",
        Some("readwrite") => "RW",
        Some("access") => "A",
        _ => "W",
    }
}

fn merge_access(old: &str, new: &str) -> String {
    let r = old.contains('R') || new.contains('R');
    let w = old.contains('W') || new.contains('W');
    match (r, w) {
        (true, true) => "RW".into(),
        (true, false) => "R".into(),
        (false, true) => "W".into(),
        _ => "A".into(),
    }
}

fn relationship_grids(
    g: &Graph,
    registry: &Registry,
    elements: &[Node],
    groups: &HashMap<Node, Group>,
    el_anchor: &HashMap<Node, String>,
    used: &mut HashSet<String>,
) -> Vec<Grid> {
    // (type, source group, target group) -> relationships
    let mut keyed: BTreeMap<(Group, Group, String), Vec<usize>> = BTreeMap::new();
    for (i, r) in g.rels().iter().enumerate() {
        if g.node(r.source).is_relationship || g.node(r.target).is_relationship {
            continue;
        }
        keyed
            .entry((
                groups[&r.source].clone(),
                groups[&r.target].clone(),
                r.ty.as_str().to_string(),
            ))
            .or_default()
            .push(i);
    }
    let _ = registry;
    let mut out = vec![];
    for ((a, b, ty), rels) in keyed {
        let ty = TypeRef::parse(&ty).expect("type");
        let kind = Kind::of(&ty);
        let n2 = a == b && matches!(kind, Kind::Serving | Kind::Flow | Kind::Triggering);
        let src_types: BTreeSet<&TypeRef> =
            rels.iter().map(|&r| &g.node(g.rel(r).source).ty).collect();
        let tgt_types: BTreeSet<&TypeRef> =
            rels.iter().map(|&r| &g.node(g.rel(r).target).ty).collect();
        let (mut rows, mut cols): (Vec<Node>, Vec<Node>) = if n2 {
            let all: Vec<Node> = elements
                .iter()
                .copied()
                .filter(|n| {
                    let t = &g.node(*n).ty;
                    src_types.contains(t) || tgt_types.contains(t)
                })
                .collect();
            (all.clone(), all)
        } else {
            (
                elements
                    .iter()
                    .copied()
                    .filter(|n| groups[n] == a && src_types.contains(&g.node(*n).ty))
                    .collect(),
                elements
                    .iter()
                    .copied()
                    .filter(|n| groups[n] == b && tgt_types.contains(&g.node(*n).ty))
                    .collect(),
            )
        };
        let mut trimmed = false;
        if rows.len() * cols.len() > BIG {
            let srcs: HashSet<Node> = rels.iter().map(|&r| g.rel(r).source).collect();
            let tgts: HashSet<Node> = rels.iter().map(|&r| g.rel(r).target).collect();
            rows.retain(|n| srcs.contains(n) || (n2 && tgts.contains(n)));
            cols.retain(|n| tgts.contains(n) || (n2 && srcs.contains(n)));
            trimmed = true;
        }
        sort_nodes(g, &mut rows);
        sort_nodes(g, &mut cols);
        let ri: HashMap<Node, usize> = rows.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let ci: HashMap<Node, usize> = cols.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let mut cells: BTreeMap<(usize, usize), Cell> = BTreeMap::new();
        for &r in &rels {
            let info = g.rel(r);
            let (Some(&x), Some(&y)) = (ri.get(&info.source), ci.get(&info.target)) else {
                continue;
            };
            let mark = match kind {
                Kind::Access => access_mark(info.access.as_deref()).to_string(),
                Kind::Influence if !info.name.trim().is_empty() && info.name.trim().len() <= 3 => {
                    info.name.trim().to_string()
                }
                _ => "●".into(),
            };
            let note = statement(g, r);
            cells
                .entry((x, y))
                .and_modify(|c| {
                    if kind == Kind::Access {
                        c.mark = merge_access(&c.mark, &mark);
                    }
                    c.note.push(' ');
                    c.note.push_str(&note);
                })
                .or_insert(Cell { mark, note });
        }
        let (title, purpose) = relationship_title(kind, &ty, &a, &b);
        let words = |ts: &BTreeSet<&TypeRef>| -> String {
            let w: Vec<String> = ts
                .iter()
                .map(|t| lower(&plural(&type_words(t), 2)))
                .collect();
            list(&w)
        };
        let mut about = vec![purpose];
        let verb_words = match kind {
            Kind::Other => format!("is related ({}) to", lower(&kn(&ty))),
            Kind::Access => "reads or writes".into(),
            _ => kind.verb().0.to_string(),
        };
        if n2 {
            about.push(format!(
                "Rows and columns are the same {}. A mark means: the row {} the column.",
                words(&src_types.union(&tgt_types).copied().collect()),
                verb_words
            ));
        } else {
            about.push(format!(
                "Rows are {} in the {} layer. Columns are {} in the {} layer. A mark means: the row {} the column.",
                words(&src_types),
                a.name,
                words(&tgt_types),
                b.name,
                verb_words
            ));
        }
        about.push(format!(
            "It holds {} between {} and {}.",
            count(rels.len(), "relationship"),
            count(rows.len(), "row"),
            count(cols.len(), "column")
        ));
        if trimmed {
            about.push(
                "The matrix is large, so it keeps only the rows and columns that have a mark."
                    .into(),
            );
        }
        let mut findings = vec![];
        let empty_rows: Vec<String> = rows
            .iter()
            .enumerate()
            .filter(|(i, _)| !cells.keys().any(|(x, _)| x == i))
            .map(|(_, n)| g.node(*n).name.clone())
            .collect();
        let empty_cols: Vec<String> = cols
            .iter()
            .enumerate()
            .filter(|(i, _)| !cells.keys().any(|(_, y)| y == i))
            .map(|(_, n)| g.node(*n).name.clone())
            .collect();
        if !empty_rows.is_empty() && !n2 {
            findings.push(format!(
                "{} of {} rows have no mark: {}.",
                empty_rows.len(),
                rows.len(),
                some(&empty_rows, 10)
            ));
        }
        if !empty_cols.is_empty() && !n2 {
            findings.push(format!(
                "{} of {} columns have no mark: {}.",
                empty_cols.len(),
                cols.len(),
                some(&empty_cols, 10)
            ));
        }
        if n2 {
            let two_way: Vec<String> = cells
                .keys()
                .filter(|(x, y)| x < y && cells.contains_key(&(*y, *x)))
                .map(|(x, y)| format!("{} and {}", g.node(rows[*x]).name, g.node(rows[*y]).name))
                .collect();
            if !two_way.is_empty() {
                findings.push(format!("Two-way: {}.", some(&two_way, 8)));
            }
        }
        if kind == Kind::Access {
            let col_has = |y: usize, c: char| {
                cells
                    .iter()
                    .any(|((_, yy), cell)| *yy == y && cell.mark.contains(c))
            };
            let unwritten: Vec<String> = (0..cols.len())
                .filter(|&y| {
                    cells.keys().any(|(_, yy)| *yy == y)
                        && !col_has(y, 'W')
                        && !cells.iter().any(|((_, yy), c)| *yy == y && c.mark == "A")
                })
                .map(|y| g.node(cols[y]).name.clone())
                .collect();
            if !unwritten.is_empty() {
                findings.push(format!("Read but never written: {}.", some(&unwritten, 10)));
            }
            let unread: Vec<String> = (0..cols.len())
                .filter(|&y| {
                    cells.keys().any(|(_, yy)| *yy == y)
                        && !col_has(y, 'R')
                        && !cells.iter().any(|((_, yy), c)| *yy == y && c.mark == "A")
                })
                .map(|y| g.node(cols[y]).name.clone())
                .collect();
            if !unread.is_empty() {
                findings.push(format!("Written but never read: {}.", some(&unread, 10)));
            }
        }
        let legend = match kind {
            Kind::Access => vec![
                ("R".to_string(), "reads".to_string()),
                ("W".into(), "writes".into()),
                ("RW".into(), "reads and writes".into()),
                ("A".into(), "accesses (no read or write stated)".into()),
            ],
            _ => vec![(
                "●".to_string(),
                format!("the row {} the column", verb_words),
            )],
        };
        out.push(Grid {
            anchor: slug("matrix", &title, used),
            family: Family::Relationship,
            title,
            about,
            row_label: if n2 { "From".into() } else { a.name.clone() },
            col_label: if n2 { "To".into() } else { b.name.clone() },
            rows: rows.iter().map(|&n| head_of(g, n, el_anchor)).collect(),
            cols: cols.iter().map(|&n| head_of(g, n, el_anchor)).collect(),
            cells,
            findings,
            legend,
            joins: Some((ty.as_str().to_string(), a.name.clone(), b.name.clone())),
        });
    }
    out
}

fn kn(ty: &TypeRef) -> String {
    kind_name(ty)
}

/// A derived relationship's route (the elements between) and the rules applied.
type Route = (Vec<Node>, Vec<&'static str>);

/// Routes longer than this are not followed for derivation.
const DERIVE_STEPS: usize = 3;
/// Stop after this many routes, so a large model stays quick.
const DERIVE_BUDGET: usize = 400_000;

fn derived_grids(
    g: &Graph,
    registry: &Registry,
    groups: &HashMap<Node, Group>,
    el_anchor: &HashMap<Node, String>,
    used: &mut HashSet<String>,
) -> Vec<Grid> {
    // Direct relationships, to leave out what the model already states.
    let direct: HashSet<(Node, Node, Kind)> = g
        .rels()
        .iter()
        .map(|r| (r.source, r.target, r.kind))
        .collect();
    let follow = |k: Kind| {
        !matches!(
            k,
            Kind::Association | Kind::Specialization | Kind::Influence | Kind::Other
        )
    };
    // (source, target, kind) -> (route names, rules)
    let mut found: BTreeMap<(Node, Node, Kind), Route> = BTreeMap::new();
    let mut budget = DERIVE_BUDGET;
    for start in 0..g.len() {
        if g.node(start).is_relationship || !groups.contains_key(&start) {
            continue;
        }
        let mut stack: Vec<Vec<Step>> = vec![vec![]];
        while let Some(path) = stack.pop() {
            if budget == 0 {
                break;
            }
            let at = path.last().map(|s| s.to).unwrap_or(start);
            if path.len() >= 2 {
                budget -= 1;
                if let Some(d) = motif_explore::derive(g, registry, &path) {
                    if d.certainty == Certainty::Valid
                        && d.source == start
                        && d.target != start
                        && !g.node(d.target).is_relationship
                        && groups.get(&d.target) != groups.get(&start)
                        && !direct.contains(&(d.source, d.target, d.kind))
                    {
                        let via: Vec<Node> = path[..path.len() - 1].iter().map(|s| s.to).collect();
                        found
                            .entry((d.source, d.target, d.kind))
                            .or_insert((via, d.rules.clone()));
                    }
                }
            }
            if path.len() >= DERIVE_STEPS {
                continue;
            }
            for &r in g.touching(at) {
                let info = g.rel(r);
                if info.source != at || !follow(info.kind) {
                    continue;
                }
                let to = info.target;
                if to == start || path.iter().any(|s| s.to == to) || g.node(to).is_relationship {
                    continue;
                }
                let mut next = path.clone();
                next.push(Step {
                    rel: r,
                    from: at,
                    to,
                });
                stack.push(next);
            }
        }
    }
    type Found = (Node, Node, Vec<Node>, Vec<&'static str>);
    let mut keyed: BTreeMap<(Kind, Group, Group), Vec<Found>> = BTreeMap::new();
    for ((s, t, k), (via, rules)) in found {
        keyed
            .entry((k, groups[&s].clone(), groups[&t].clone()))
            .or_default()
            .push((s, t, via, rules));
    }
    let mut out = vec![];
    for ((kind, a, b), items) in keyed {
        let mut rows: Vec<Node> = items
            .iter()
            .map(|i| i.0)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut cols: Vec<Node> = items
            .iter()
            .map(|i| i.1)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        sort_nodes(g, &mut rows);
        sort_nodes(g, &mut cols);
        let ri: HashMap<Node, usize> = rows.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let ci: HashMap<Node, usize> = cols.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let mut cells = BTreeMap::new();
        for (s, t, via, rules) in &items {
            let names: Vec<String> = via.iter().map(|n| g.node(*n).name.clone()).collect();
            cells.insert(
                (ri[s], ci[t]),
                Cell {
                    mark: "◆".into(),
                    note: format!(
                        "{} {} {} by way of {} ({}).",
                        g.node(*s).name,
                        kind.verb().0,
                        g.node(*t).name,
                        list(&names),
                        rules.join(", ")
                    ),
                },
            );
        }
        let verb_words = kind.verb().0;
        let title = format!(
            "Derived {}: {} to {}",
            lower(&kind.type_ref().map(|t| kind_name(&t)).unwrap_or_default()),
            a.name,
            b.name
        );
        out.push(Grid {
            anchor: slug("derived", &title, used),
            family: Family::Derived,
            about: vec![
                format!(
                    "The model does not state these relationships, but its other relationships imply them. A mark means: the row {} the column, by way of other elements. Hover over a mark to see the route and the rules.",
                    verb_words
                ),
                format!(
                    "It holds {} that no relationship in the model states directly. Motif follows routes of up to {} steps and keeps only valid derivations.",
                    count(items.len(), "derived relationship"),
                    DERIVE_STEPS
                ),
            ],
            title,
            row_label: a.name.clone(),
            col_label: b.name.clone(),
            rows: rows.iter().map(|&n| head_of(g, n, el_anchor)).collect(),
            cols: cols.iter().map(|&n| head_of(g, n, el_anchor)).collect(),
            cells,
            findings: vec![],
            legend: vec![(
                "◆".into(),
                format!("the row {verb_words} the column, by way of other elements"),
            )],
                    joins: None,
        });
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn coverage_grids(
    g: &Graph,
    model: &Model,
    views: &[(&View, String)],
    elements: &[Node],
    groups: &HashMap<Node, Group>,
    appears: &HashMap<Node, Vec<usize>>,
    el_anchor: &HashMap<Node, String>,
    view_anchor: &HashMap<ObjectId, String>,
    used: &mut HashSet<String>,
) -> Vec<Grid> {
    let registry = model.registry();
    let _ = registry;
    let mut out = vec![];
    let view_heads: Vec<Head> = views
        .iter()
        .map(|(v, _)| Head {
            name: v.name.clone(),
            kind: "View".into(),
            link: view_anchor.get(&v.id).cloned(),
        })
        .collect();

    // Element by view, one matrix for each layer so each stays readable.
    let mut by_group: BTreeMap<Group, Vec<Node>> = BTreeMap::new();
    for &n in elements {
        by_group.entry(groups[&n].clone()).or_default().push(n);
    }
    for (grp, mut nodes) in by_group.clone() {
        sort_nodes(g, &mut nodes);
        let mut cells = BTreeMap::new();
        for (x, n) in nodes.iter().enumerate() {
            for &y in appears.get(n).map(|v| v.as_slice()).unwrap_or(&[]) {
                cells.insert(
                    (x, y),
                    Cell {
                        mark: "●".into(),
                        note: format!("{} appears in {}.", g.node(*n).name, views[y].0.name),
                    },
                );
            }
        }
        let missing: Vec<String> = nodes
            .iter()
            .filter(|n| !appears.contains_key(n))
            .map(|n| g.node(*n).name.clone())
            .collect();
        let mut findings = vec![];
        if !missing.is_empty() {
            findings.push(format!(
                "{} of {} elements appear in no view: {}.",
                missing.len(),
                nodes.len(),
                some(&missing, 10)
            ));
        }
        let title = format!("Where {} elements appear", grp.name);
        out.push(Grid {
            anchor: slug("coverage", &title, used),
            family: Family::Coverage,
            title,
            about: vec![format!(
                "Rows are the {} elements of the {} layer. Columns are the views. A mark means: the view shows the element. Use it to find elements that no view shows, and to see which views a change to an element touches.",
                nodes.len(),
                grp.name
            )],
            row_label: grp.name.clone(),
            col_label: "View".into(),
            rows: nodes.iter().map(|&n| head_of(g, n, el_anchor)).collect(),
            cols: view_heads.clone(),
            cells,
            findings,
            legend: vec![("●".into(), "the view shows the element".into())],
                    joins: None,
        });
    }

    // View by layer.
    let layer_list: Vec<Group> = by_group.keys().cloned().collect();
    let mut cells = BTreeMap::new();
    for (x, (v, _)) in views.iter().enumerate() {
        let mut per: BTreeMap<usize, usize> = BTreeMap::new();
        let mut here = HashSet::new();
        for o in v.objects() {
            if let Some(n) = o.concept.as_ref().and_then(|c| g.lookup(c)) {
                if g.node(n).is_relationship || !here.insert(n) {
                    continue;
                }
                if let Some(y) = layer_list.iter().position(|l| *l == groups[&n]) {
                    *per.entry(y).or_default() += 1;
                }
            }
        }
        for (y, n) in per {
            cells.insert(
                (x, y),
                Cell {
                    mark: n.to_string(),
                    note: format!(
                        "{} shows {} from the {} layer.",
                        v.name,
                        count(n, "element"),
                        layer_list[y].name
                    ),
                },
            );
        }
    }
    let one_layer: Vec<String> = (0..views.len())
        .filter(|x| cells.keys().filter(|(a, _)| a == x).count() == 1)
        .map(|x| views[x].0.name.clone())
        .collect();
    let title = "What each view covers".to_string();
    out.push(Grid {
        anchor: slug("coverage", &title, used),
        family: Family::Coverage,
        title,
        about: vec![
            "Rows are the views. Columns are the layers. A number gives how many elements of that layer the view shows. Use it to see which views join layers and which stay in one.".into(),
        ],
        row_label: "View".into(),
        col_label: "Layer".into(),
        rows: view_heads.clone(),
        cols: layer_list
            .iter()
            .map(|l| Head { name: l.name.clone(), kind: "Layer".into(), link: None })
            .collect(),
        cells,
        findings: if one_layer.is_empty() {
            vec![]
        } else {
            vec![format!("{} stay in one layer: {}.", count(one_layer.len(), "view"), some(&one_layer, 10))]
        },
        legend: vec![("n".into(), "number of elements of the layer in the view".into())],
            joins: None,
    });

    // Layer by layer.
    let mut lc: BTreeMap<(usize, usize), BTreeMap<String, usize>> = BTreeMap::new();
    for r in g.rels() {
        if g.node(r.source).is_relationship || g.node(r.target).is_relationship {
            continue;
        }
        let x = layer_list.iter().position(|l| *l == groups[&r.source]);
        let y = layer_list.iter().position(|l| *l == groups[&r.target]);
        if let (Some(x), Some(y)) = (x, y) {
            *lc.entry((x, y))
                .or_default()
                .entry(lower(&kind_name(&r.ty)))
                .or_default() += 1;
        }
    }
    let cells = lc
        .iter()
        .map(|(&(x, y), ks)| {
            let total: usize = ks.values().sum();
            let parts: Vec<String> = ks.iter().map(|(k, n)| format!("{n} {k}")).collect();
            (
                (x, y),
                Cell {
                    mark: total.to_string(),
                    note: format!(
                        "{} from {} to {}: {}.",
                        count(total, "relationship"),
                        layer_list[x].name,
                        layer_list[y].name,
                        list(&parts)
                    ),
                },
            )
        })
        .collect();
    let layer_heads: Vec<Head> = layer_list
        .iter()
        .map(|l| Head {
            name: l.name.clone(),
            kind: "Layer".into(),
            link: None,
        })
        .collect();
    let title = "How the layers join".to_string();
    out.push(Grid {
        anchor: slug("coverage", &title, used),
        family: Family::Coverage,
        title,
        about: vec![
            "Rows are the source layers. Columns are the target layers. A number gives how many relationships go from the row's layer to the column's. The diagonal holds the relationships inside a layer. Hover over a number to see the relationship types.".into(),
        ],
        row_label: "From".into(),
        col_label: "To".into(),
        rows: layer_heads.clone(),
        cols: layer_heads,
        cells,
        findings: vec![],
        legend: vec![("n".into(), "number of relationships".into())],
            joins: None,
    });

    // Element type by element type.
    let mut tt: BTreeMap<(String, String), BTreeMap<String, usize>> = BTreeMap::new();
    for r in g.rels() {
        if g.node(r.source).is_relationship || g.node(r.target).is_relationship {
            continue;
        }
        *tt.entry((
            type_words(&g.node(r.source).ty),
            type_words(&g.node(r.target).ty),
        ))
        .or_default()
        .entry(kind_name(&r.ty))
        .or_default() += 1;
    }
    let src: Vec<String> = tt
        .keys()
        .map(|k| k.0.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let tgt: Vec<String> = tt
        .keys()
        .map(|k| k.1.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let cells = tt
        .iter()
        .map(|((s, t), ks)| {
            let x = src.iter().position(|a| a == s).unwrap();
            let y = tgt.iter().position(|a| a == t).unwrap();
            let marks: Vec<String> = ks.keys().map(|k| short(k).to_string()).collect();
            let parts: Vec<String> = ks
                .iter()
                .map(|(k, n)| format!("{n} {}", lower(k)))
                .collect();
            (
                (x, y),
                Cell {
                    mark: marks.join(" "),
                    note: format!("{} to {}: {}.", s, t, list(&parts)),
                },
            )
        })
        .collect();
    let kinds_used: BTreeSet<String> = tt.values().flat_map(|k| k.keys().cloned()).collect();
    let title = "Which relationship types join which element types".to_string();
    out.push(Grid {
        anchor: slug("coverage", &title, used),
        family: Family::Coverage,
        title,
        about: vec![
            "Rows are the source element types. Columns are the target element types. A cell gives the relationship types the model uses between them. Use it to check that the model uses the metamodel the same way everywhere.".into(),
        ],
        row_label: "Source type".into(),
        col_label: "Target type".into(),
        rows: src.iter().map(|s| Head { name: s.clone(), kind: "Type".into(), link: None }).collect(),
        cols: tgt.iter().map(|s| Head { name: s.clone(), kind: "Type".into(), link: None }).collect(),
        cells,
        findings: vec![],
        legend: kinds_used
            .iter()
            .map(|k| (short(k).to_string(), k.clone()))
            .collect(),
            joins: None,
    });
    out
}

/// A short mark for a relationship type.
fn short(kind: &str) -> String {
    match kind {
        "Composition" => "Co".into(),
        "Aggregation" => "Ag".into(),
        "Assignment" => "As".into(),
        "Realization" => "Re".into(),
        "Serving" => "Se".into(),
        "Access" => "Ac".into(),
        "Influence" => "In".into(),
        "Association" => "Assoc".into(),
        "Triggering" => "Tr".into(),
        "Flow" => "Fl".into(),
        "Specialization" => "Sp".into(),
        other => other.split(' ').filter_map(|w| w.chars().next()).collect(),
    }
}

fn property_grids(
    model: &Model,
    actor: &Actor,
    g: &Graph,
    elements: &[Node],
    el_anchor: &HashMap<Node, String>,
    used: &mut HashSet<String>,
) -> Vec<Grid> {
    let mut rows: Vec<Node> = vec![];
    let mut keys: BTreeSet<String> = BTreeSet::new();
    let mut vals: HashMap<(Node, String), String> = HashMap::new();
    for &n in elements {
        let Ok(c) = model.get(actor, &g.node(n).id) else {
            continue;
        };
        if c.properties.is_empty() {
            continue;
        }
        rows.push(n);
        for p in &c.properties {
            keys.insert(p.key.clone());
            vals.entry((n, p.key.clone()))
                .and_modify(|v| {
                    v.push_str("; ");
                    v.push_str(&p.value);
                })
                .or_insert_with(|| p.value.clone());
        }
    }
    if rows.is_empty() {
        return vec![];
    }
    sort_nodes(g, &mut rows);
    let keys: Vec<String> = keys.into_iter().collect();
    let mut cells = BTreeMap::new();
    for (x, n) in rows.iter().enumerate() {
        for (y, k) in keys.iter().enumerate() {
            if let Some(v) = vals.get(&(*n, k.clone())) {
                let mark: String = if v.chars().count() > 24 {
                    format!("{}…", v.chars().take(23).collect::<String>())
                } else {
                    v.clone()
                };
                cells.insert(
                    (x, y),
                    Cell {
                        mark,
                        note: format!("{}: {} = {}", g.node(*n).name, k, v),
                    },
                );
            }
        }
    }
    let mut findings = vec![];
    for (y, k) in keys.iter().enumerate() {
        let have = cells.keys().filter(|(_, yy)| *yy == y).count();
        if have * 2 >= rows.len() && have < rows.len() {
            findings.push(format!(
                "\"{}\" is set on {} of the {} elements with properties.",
                k,
                have,
                rows.len()
            ));
        }
    }
    let title = "Element properties".to_string();
    vec![Grid {
        anchor: slug("properties", &title, used),
        family: Family::Property,
        title,
        about: vec![format!(
            "Rows are the {} elements that carry properties. Columns are the property keys. A cell gives the value. Hover over a cell to see all of a long value.",
            rows.len()
        )],
        row_label: "Element".into(),
        col_label: "Property".into(),
        rows: rows.iter().map(|&n| head_of(g, n, el_anchor)).collect(),
        cols: keys
            .iter()
            .map(|k| Head { name: k.clone(), kind: "Property".into(), link: None })
            .collect(),
        cells,
        findings,
        legend: vec![],
            joins: None,
    }]
}

/// Make an SVG safe to place many times in one page: its own ids get a prefix.
pub fn scoped_svg(svg: &str, prefix: &str) -> String {
    let s = svg.trim_start();
    let s = match s.strip_prefix("<?xml") {
        Some(rest) => rest
            .split_once("?>")
            .map(|x| x.1)
            .unwrap_or(rest)
            .trim_start(),
        None => s,
    };
    s.replace("id=\"pic", &format!("id=\"{prefix}pic"))
        .replace("href=\"#pic", &format!("href=\"#{prefix}pic"))
}

pub use html::STYLE;
