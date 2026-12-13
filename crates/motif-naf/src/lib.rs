//! NAF v4 on a Motif model.
//!
//! The framework pack ([`motif_framework::naf`]) says what each viewpoint
//! shows, as ArchiMate types with NAF specialisations and as core concepts.
//! This crate puts it to work on a model:
//! - [`coverage`]: the grid, cell by cell: what the model holds for each
//!   viewpoint, and which views already follow it;
//! - [`view`]: a NAF view built from the model for any viewpoint, governed
//!   by `naf:<code>` so it is checked like any ArchiMate viewpoint. Parts
//!   are drawn inside their wholes (nesting stands for the model's own
//!   composition and aggregation), the operational concept (L2-L3) opens
//!   as a scene from a scene kit, and roadmaps run left to right;
//! - [`taxonomy`], [`ontology`] and [`dictionary`] for the C1, S1, L1, P1
//!   and A8 taxonomies, the L7 and P7 information and data models (as OWL
//!   and SKOS), and A1's dictionary;
//! - [`matrix`] for the mapping viewpoints (C1-S1, L4-P4) and C7;
//! - [`stamp`]: the core meaning NAF gives elements, saved where the
//!   ArchiMate type alone would say something else, so translation into
//!   SysML, C4 or OWL keeps it.

use motif_edit::view::{new_view, put_line, put_shape, Point};
use motif_framework::{Form, Framework, FrameworkViewpoint};
use motif_layout::LayoutEngine;
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::view::{Representation, View};
use motif_model::{Command, Concept, Model, ObjectId, Property};
use motif_onto::{dictionary, owl, taxonomy, Family, Lexicon};
use std::collections::{BTreeSet, HashMap, HashSet};

pub use motif_framework::naf as framework;

#[derive(Debug, thiserror::Error)]
pub enum NafError {
    #[error("NAF has no viewpoint {0}")]
    NoViewpoint(String),
    #[error("the model holds nothing for {0} yet")]
    Empty(String),
    #[error(transparent)]
    Model(#[from] motif_model::ModelError),
    #[error(transparent)]
    Edit(#[from] motif_edit::EditError),
}

/// How far the model goes towards a viewpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Nothing in the model for it.
    Empty,
    /// Some elements, but not yet related (or only one).
    Started,
    /// Elements and relationships: a view can be built.
    Ready,
    /// A view in the model follows it.
    Drawn,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Empty => "empty",
            Status::Started => "started",
            Status::Ready => "ready",
            Status::Drawn => "drawn",
        }
    }
}

/// One grid cell.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub code: String,
    pub name: String,
    pub row: String,
    pub column: Option<String>,
    pub form: Form,
    pub elements: usize,
    pub relationships: usize,
    /// Names of the views governed by this viewpoint.
    pub views: Vec<String>,
    pub status: Status,
}

/// Elements and relationships a viewpoint shows, from the model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub elements: Vec<ObjectId>,
    pub relationships: Vec<ObjectId>,
}

fn spec_name<'a>(model: &'a Model, c: &'a Concept) -> Option<&'a str> {
    c.specialisation.as_ref().map(|id| {
        model
            .meta()
            .specialisations
            .iter()
            .find(|s| &s.id == id)
            .map(|s| s.name.as_str())
            .unwrap_or(id.as_str())
    })
}

/// Whether a relationship is a NAF correspondence (A3): specialised so, or
/// a realisation from one NAF row to another.
fn corresponds(f: &Framework, model: &Model, actor: &Actor, r: &Concept) -> bool {
    if spec_name(model, r) == Some("Correspondence") {
        return true;
    }
    let Some(e) = &r.endpoints else { return false };
    if Family::of(&r.ty) != Family::Realisation {
        return false;
    }
    let level = |id: &ObjectId| {
        model
            .get(actor, id)
            .ok()
            .and_then(|c| f.concept_of(model.meta(), c))
            .and_then(|fc| fc.level)
    };
    matches!((level(&e.source), level(&e.target)), (Some(a), Some(b)) if a != b)
}

/// What the model holds for a viewpoint.
pub fn select(f: &Framework, vp: &FrameworkViewpoint, model: &Model, actor: &Actor) -> Selection {
    let mut out = Selection::default();
    let families: HashSet<TypeRef> = vp.relations.iter().map(|r| f.relation_type(r)).collect();
    // A relationship concept (Needline) counts as its relationship type.
    let rel_concepts: Vec<&str> = vp
        .concepts
        .iter()
        .filter(|id| f.concept(id).is_some_and(|c| c.relationship))
        .map(String::as_str)
        .collect();
    if vp.concepts.is_empty() {
        // A3: the ends of every correspondence.
        let mut ends = BTreeSet::new();
        for r in model.visible(actor) {
            if corresponds(f, model, actor, r) {
                let e = r.endpoints.as_ref().unwrap();
                ends.insert(e.source.clone());
                ends.insert(e.target.clone());
                out.relationships.push(r.id.clone());
            }
        }
        out.elements = model
            .visible(actor)
            .filter(|c| ends.contains(&c.id))
            .map(|c| c.id.clone())
            .collect();
        return out;
    }
    let shown: HashSet<ObjectId> = model
        .visible(actor)
        .filter(|c| c.endpoints.is_none())
        .filter(|c| {
            f.concept_of(model.meta(), c)
                .is_some_and(|fc| vp.concepts.contains(&fc.id))
        })
        .map(|c| c.id.clone())
        .collect();
    out.elements = model
        .visible(actor)
        .filter(|c| shown.contains(&c.id))
        .map(|c| c.id.clone())
        .collect();
    for r in model.visible(actor) {
        let Some(e) = &r.endpoints else { continue };
        if !shown.contains(&e.source) || !shown.contains(&e.target) {
            continue;
        }
        let named = f
            .concept_of(model.meta(), r)
            .is_some_and(|fc| rel_concepts.contains(&fc.id.as_str()));
        if named || families.contains(&r.ty) {
            out.relationships.push(r.id.clone());
        }
    }
    out
}

/// The grid: one cell per viewpoint, in the pack's order.
pub fn coverage(f: &Framework, model: &Model, actor: &Actor) -> Vec<Cell> {
    f.viewpoints
        .iter()
        .map(|vp| {
            let s = select(f, vp, model, actor);
            let id = f.viewpoint_id(&vp.code);
            let views: Vec<String> = model
                .visible_views(actor)
                .filter(|v| v.viewpoint.as_deref() == Some(id.as_str()))
                .map(|v| v.name.clone())
                .collect();
            let status = if !views.is_empty() {
                Status::Drawn
            } else if s.elements.len() >= 2 && !s.relationships.is_empty() {
                Status::Ready
            } else if !s.elements.is_empty() {
                Status::Started
            } else {
                Status::Empty
            };
            Cell {
                code: vp.code.clone(),
                name: vp.name.clone(),
                row: vp.row.clone(),
                column: vp.column.clone(),
                form: vp.form,
                elements: s.elements.len(),
                relationships: s.relationships.len(),
                views,
                status,
            }
        })
        .collect()
}

/// A shape size that fits a name in ArchiMate's figures.
fn size_for(name: &str) -> (i32, i32) {
    let longest = name.split_whitespace().map(str::len).max().unwrap_or(4);
    let chars = name.chars().count();
    // Room for the type icon the app draws beside the name (12px text).
    let w = ((chars as f64 * 7.2) / 1.6 + 64.0).max(longest as f64 * 8.0 + 64.0);
    let w = (w.round() as i32).clamp(140, 240);
    let lines = ((chars as f64 * 7.2) / (w as f64 - 64.0)).ceil().max(1.0) as i32;
    (w, (40 + lines * 15).max(60))
}

/// A NAF view of `code` built from the model, not yet in it. Apply it with
/// [`Command::CreateView`], then [`nest`] to draw parts inside wholes.
pub fn view(f: &Framework, model: &Model, actor: &Actor, code: &str) -> Result<View, NafError> {
    let vp = f
        .viewpoint(code)
        .ok_or_else(|| NafError::NoViewpoint(code.into()))?
        .clone();
    let sel = select(f, &vp, model, actor);
    if sel.elements.is_empty() {
        return Err(NafError::Empty(format!("{} {}", vp.code, vp.name)));
    }
    let id = f.viewpoint_id(&vp.code);
    let (Command::CreateView(v), _) = new_view(&format!("{} {}", vp.code, vp.name), Some(&id))
    else {
        unreachable!("new_view makes a view")
    };
    let mut v = *v;
    v.documentation = vp.purpose.clone();
    v.properties.push(Property {
        key: "naf:viewpoint".into(),
        value: vp.code.clone(),
    });
    let mut shape_of: HashMap<ObjectId, ObjectId> = HashMap::new();
    if vp.form == Form::Taxonomy {
        // A map, not a tree of arrows: each kind and part sits inside its
        // parent, so the nesting carries the relationship and only other
        // relationships are drawn as lines.
        let keep: HashSet<ObjectId> = sel.elements.iter().cloned().collect();
        let tax = taxonomy::build(
            model,
            actor,
            &Lexicon::default(),
            taxonomy::Hierarchy::Both,
            |c| keep.contains(&c.id),
        );
        let tree: HashSet<&ObjectId> = tax.edges.iter().map(|e| &e.3).collect();
        // Loose ends joined by a line sit side by side, so the line is short
        // and crosses nothing.
        let mut near: HashMap<&ObjectId, Vec<&ObjectId>> = HashMap::new();
        let mut ends_of = vec![];
        for r in &sel.relationships {
            if tree.contains(r) {
                continue;
            }
            if let Ok(Some(e)) = model.get(actor, r).map(|c| c.endpoints.clone()) {
                ends_of.push(e);
            }
        }
        for e in &ends_of {
            near.entry(&e.source).or_default().push(&e.target);
            near.entry(&e.target).or_default().push(&e.source);
        }
        let mut roots: Vec<taxonomy::TreeNode> = tax.roots.clone();
        roots.sort_by_key(|r| std::cmp::Reverse(r.count()));
        let (trees, loose): (Vec<_>, Vec<_>) = roots.into_iter().partition(|r| r.count() > 1);
        let mut placed: HashSet<ObjectId> = HashSet::new();
        let mut ordered = trees;
        let by_id: HashMap<ObjectId, taxonomy::TreeNode> =
            loose.iter().map(|r| (r.id.clone(), r.clone())).collect();
        let mut linked_first = loose.clone();
        linked_first.sort_by_key(|r| !near.get(&r.id).is_some_and(|n| !n.is_empty()));
        for r in &linked_first {
            let mut stack = vec![r.id.clone()];
            while let Some(id) = stack.pop() {
                if !by_id.contains_key(&id) || !placed.insert(id.clone()) {
                    continue;
                }
                ordered.push(by_id[&id].clone());
                for n in near.get(&id).into_iter().flatten().rev() {
                    stack.push((*n).clone());
                }
            }
        }
        nested_map(&mut v, &ordered, &mut shape_of)?;
        for r in &sel.relationships {
            if tree.contains(r) {
                continue;
            }
            let c = model.get(actor, r)?;
            let Some(ends) = &c.endpoints else { continue };
            if let (Some(s), Some(t)) = (shape_of.get(&ends.source), shape_of.get(&ends.target)) {
                put_line(&mut v, s, t, r)?;
            }
        }
        return Ok(v);
    }
    for e in &sel.elements {
        let c = model.get(actor, e)?;
        let s = put_shape(&mut v, e, Point { x: 0.0, y: 0.0 }, size_for(&c.name), None)?;
        shape_of.insert(e.clone(), s);
    }
    for r in &sel.relationships {
        let c = model.get(actor, r)?;
        let Some(ends) = &c.endpoints else { continue };
        if let (Some(s), Some(t)) = (shape_of.get(&ends.source), shape_of.get(&ends.target)) {
            put_line(&mut v, s, t, r)?;
        }
    }
    let mut opts = motif_layout::LayoutOptions::new();
    let direction = match vp.form {
        Form::Roadmap => "RIGHT",
        // Kind-of lines run child to parent: parents end up on top.
        Form::Taxonomy | Form::Ontology | Form::Dictionary | Form::Catalogue => "UP",
        _ => "DOWN",
    };
    opts.insert(motif_layout::options::DIRECTION.into(), direction.into());
    opts.insert(motif_layout::options::NODE_SPACING.into(), "40".into());
    opts.insert(motif_layout::options::LAYER_SPACING.into(), "70".into());
    if let Ok(p) = motif_layout::Layered.layout(&motif_layout::graph_of(&v), &opts) {
        v = motif_layout::apply(&v, &p);
    }
    spread_parallel_lines(&mut v);
    if vp.form == Form::Scene {
        // The operational concept opens as a scene: the best scene kit that
        // fits, or plain pictures when none does.
        v.representation = Representation::Pictures;
    }
    Ok(v)
}

/// Two or more lines between the same pair of shapes bow apart, so their
/// lines and labels do not lie on top of each other.
fn spread_parallel_lines(v: &mut View) {
    let centre: HashMap<ObjectId, (f64, f64)> = v
        .children
        .iter()
        .filter_map(|o| {
            let b = o.bounds.as_ref()?;
            let (x, y) = (b.x.unwrap_or(0) as f64, b.y.unwrap_or(0) as f64);
            let (w, h) = (b.width.unwrap_or(120) as f64, b.height.unwrap_or(55) as f64);
            Some((o.id.clone(), (x + w / 2.0, y + h / 2.0)))
        })
        .collect();
    let mut pairs: HashMap<(ObjectId, ObjectId), Vec<ObjectId>> = HashMap::new();
    for o in &v.children {
        for l in &o.connections {
            let key = if l.source <= l.target {
                (l.source.clone(), l.target.clone())
            } else {
                (l.target.clone(), l.source.clone())
            };
            pairs.entry(key).or_default().push(l.id.clone());
        }
    }
    const APART: f64 = 40.0;
    for ((a, b), lines) in pairs {
        if lines.len() < 2 {
            continue;
        }
        let (Some(&pa), Some(&pb)) = (centre.get(&a), centre.get(&b)) else {
            continue;
        };
        let (dx, dy) = (pb.0 - pa.0, pb.1 - pa.1);
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let (nx, ny) = (-dy / len, dx / len);
        let mid = ((pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0);
        let n = lines.len() as f64;
        for (k, id) in lines.iter().enumerate() {
            let off = (k as f64 - (n - 1.0) / 2.0) * APART;
            if off.abs() < 1.0 {
                continue;
            }
            let at = (mid.0 + nx * off, mid.1 + ny * off);
            for o in &mut v.children {
                let Some(l) = o.connections.iter_mut().find(|l| &l.id == id) else {
                    continue;
                };
                let (s, t) = (centre[&l.source], centre[&l.target]);
                l.bendpoints = vec![motif_model::view::Bendpoint {
                    start_x: Some((at.0 - s.0).round() as i32),
                    start_y: Some((at.1 - s.1).round() as i32),
                    end_x: Some((at.0 - t.0).round() as i32),
                    end_y: Some((at.1 - t.1).round() as i32),
                }];
            }
        }
    }
}

const PAD: f64 = 14.0;
const HEADER: f64 = 34.0;
const GAP: f64 = 14.0;

/// Sizes for a nested map: a leaf fits its name; a parent holds its
/// children in rows no wider than `max`.
fn measure(n: &taxonomy::TreeNode, sizes: &mut HashMap<ObjectId, (f64, f64)>) -> (f64, f64) {
    if n.children.is_empty() {
        let (w, h) = size_for(&n.name);
        let s = (w as f64, h as f64);
        sizes.insert(n.id.clone(), s);
        return s;
    }
    let kids: Vec<(f64, f64)> = n.children.iter().map(|c| measure(c, sizes)).collect();
    let (w, h) = rows(&kids, 640.0);
    let own = size_for(&n.name).0 as f64;
    let s = ((w + 2.0 * PAD).max(own), h + HEADER + PAD);
    sizes.insert(n.id.clone(), s);
    s
}

/// The width and height of boxes laid in rows no wider than `max`.
fn rows(boxes: &[(f64, f64)], max: f64) -> (f64, f64) {
    let (mut x, mut y, mut row_h, mut width) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (w, h) in boxes {
        if x > 0.0 && x + w > max {
            y += row_h + GAP;
            x = 0.0;
            row_h = 0.0;
        }
        x += w + GAP;
        row_h = row_h.max(*h);
        width = width.max(x - GAP);
    }
    (width, y + row_h)
}

fn place(
    v: &mut View,
    nodes: &[taxonomy::TreeNode],
    origin: (f64, f64),
    max: f64,
    parent: Option<&ObjectId>,
    sizes: &HashMap<ObjectId, (f64, f64)>,
    shape_of: &mut HashMap<ObjectId, ObjectId>,
) -> Result<(), NafError> {
    let (mut x, mut y, mut row_h) = (0.0f64, 0.0f64, 0.0f64);
    for n in nodes {
        let (w, h) = sizes[&n.id];
        if x > 0.0 && x + w > max {
            y += row_h + GAP;
            x = 0.0;
            row_h = 0.0;
        }
        let at = Point {
            x: origin.0 + x,
            y: origin.1 + y,
        };
        let s = put_shape(v, &n.id, at, (w.round() as i32, h.round() as i32), parent)?;
        shape_of.insert(n.id.clone(), s.clone());
        place(
            v,
            &n.children,
            (at.x + PAD, at.y + HEADER),
            w - 2.0 * PAD,
            Some(&s),
            sizes,
            shape_of,
        )?;
        x += w + GAP;
        row_h = row_h.max(h);
    }
    Ok(())
}

fn nested_map(
    v: &mut View,
    roots: &[taxonomy::TreeNode],
    shape_of: &mut HashMap<ObjectId, ObjectId>,
) -> Result<(), NafError> {
    let mut sizes = HashMap::new();
    for r in roots {
        measure(r, &mut sizes);
    }
    // In the order given: big trees first, then the loose ends.
    place(v, roots, (20.0, 20.0), 1300.0, None, &sizes, shape_of)
}

/// Commands that draw a view's composition and aggregation lines as
/// nesting, once the view is in the model.
pub fn nest(model: &Model, actor: &Actor, view: &ObjectId) -> Result<Vec<Command>, NafError> {
    let v = model.view(actor, view)?;
    let chosen: Vec<_> = motif_edit::contain::candidates(model, actor, v)
        .into_iter()
        .filter(|c| {
            model.get(actor, &c.relationship).is_ok_and(|r| {
                // Parts sit inside their whole; activities inside the node
                // or role assigned to them, as in Archi.
                Family::of(&r.ty).is_part()
                    || r.ty
                        .local_name()
                        .eq_ignore_ascii_case("AssignmentRelationship")
            })
        })
        .collect();
    Ok(motif_edit::contain::contain(model, actor, view, chosen)?.commands)
}

/// Build the view for `code`, add it to the model and nest its parts.
/// Returns the new view's id.
pub fn add_view(
    f: &Framework,
    model: &mut Model,
    actor: &Actor,
    code: &str,
) -> Result<ObjectId, NafError> {
    let mut cmds = vec![];
    let mut meta = model.meta().clone();
    if f.install(&mut meta) > 0 {
        cmds.push(Command::SetMeta(Box::new(meta)));
    }
    let v = view(f, model, actor, code)?;
    let id = v.id.clone();
    let form = f.viewpoint(code).map(|vp| vp.form);
    cmds.push(Command::CreateView(Box::new(v)));
    model.apply(actor, cmds)?;
    if !matches!(form, Some(Form::Scene | Form::Roadmap | Form::Taxonomy)) {
        let nesting = nest(model, actor, &id)?;
        if !nesting.is_empty() {
            model.apply(actor, nesting)?;
        }
    }
    Ok(id)
}

/// Commands that save the core meaning NAF gives elements where the
/// ArchiMate type alone means something else (a NAF node drawn as
/// equipment is a logical performer, a measure drawn as a business object
/// is a measure), and install the NAF specialisations. Nothing else
/// changes.
pub fn stamp(f: &Framework, model: &Model, actor: &Actor) -> Vec<Command> {
    let mut out = vec![];
    let mut meta = model.meta().clone();
    if f.install(&mut meta) > 0 {
        out.push(Command::SetMeta(Box::new(meta)));
    }
    let table = motif_archimate::mapping();
    for c in model.visible(actor) {
        let Some(fc) = f.concept_of(model.meta(), c) else {
            continue;
        };
        let by_type = table
            .outbound(&c.ty)
            .first()
            .map(|m| m.core.local_name().to_string());
        if by_type.as_deref() == Some(fc.core.as_str()) {
            continue;
        }
        let want = format!("core:{}", fc.core);
        let mut props = c.properties.clone();
        if props
            .iter()
            .any(|p| p.key == motif_core::CORE_KEY && p.value == want)
        {
            continue;
        }
        props.retain(|p| p.key != motif_core::CORE_KEY);
        props.push(Property {
            key: motif_core::CORE_KEY.into(),
            value: want,
        });
        out.push(Command::SetProperties {
            id: c.id.clone(),
            properties: props,
        });
    }
    out
}

/// The taxonomy for a taxonomy viewpoint (C1, S1, L1, P1, A8), or the
/// kinds and parts of any viewpoint's elements.
pub fn taxonomy(
    f: &Framework,
    model: &Model,
    actor: &Actor,
    code: &str,
) -> Result<taxonomy::Taxonomy, NafError> {
    let vp = f
        .viewpoint(code)
        .ok_or_else(|| NafError::NoViewpoint(code.into()))?;
    let sel: HashSet<ObjectId> = select(f, vp, model, actor).elements.into_iter().collect();
    Ok(taxonomy::build(
        model,
        actor,
        &Lexicon::default(),
        taxonomy::Hierarchy::Both,
        |c| sel.contains(&c.id),
    ))
}

/// The OWL and SKOS for an information viewpoint (L7, P7, S7), or for any
/// viewpoint's elements.
pub fn ontology(
    f: &Framework,
    model: &Model,
    actor: &Actor,
    code: &str,
) -> Result<(String, owl::Written), NafError> {
    let vp = f
        .viewpoint(code)
        .ok_or_else(|| NafError::NoViewpoint(code.into()))?;
    let sel: HashSet<ObjectId> = select(f, vp, model, actor).elements.into_iter().collect();
    Ok(owl::write(model, actor, &Lexicon::default(), |c| {
        sel.contains(&c.id)
    }))
}

/// A1: the dictionary of every element in the model.
pub fn dictionary(model: &Model, actor: &Actor) -> dictionary::Dictionary {
    dictionary::build(model, actor, &Lexicon::default(), |_| true)
}

/// A mapping viewpoint as a matrix: rows are the first concept's elements,
/// columns the others', a mark where the viewpoint's relationships join them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Matrix {
    pub title: String,
    pub rows: Vec<(ObjectId, String)>,
    pub cols: Vec<(ObjectId, String)>,
    pub cells: BTreeSet<(usize, usize)>,
}

pub fn matrix(f: &Framework, model: &Model, actor: &Actor, code: &str) -> Result<Matrix, NafError> {
    let vp = f
        .viewpoint(code)
        .ok_or_else(|| NafError::NoViewpoint(code.into()))?;
    let sel = select(f, vp, model, actor);
    let first = vp.concepts.first().cloned().unwrap_or_default();
    let mut m = Matrix {
        title: format!("{} {}", vp.code, vp.name),
        ..Default::default()
    };
    for id in &sel.elements {
        let c = model.get(actor, id)?;
        let is_first = f
            .concept_of(model.meta(), c)
            .is_some_and(|fc| fc.id == first);
        if is_first {
            m.rows.push((id.clone(), c.name.clone()));
        } else {
            m.cols.push((id.clone(), c.name.clone()));
        }
    }
    let ri: HashMap<&ObjectId, usize> = m.rows.iter().enumerate().map(|(i, r)| (&r.0, i)).collect();
    let ci: HashMap<&ObjectId, usize> = m.cols.iter().enumerate().map(|(i, r)| (&r.0, i)).collect();
    for r in &sel.relationships {
        let Some(e) = model.get(actor, r)?.endpoints.clone() else {
            continue;
        };
        for (a, b) in [(&e.source, &e.target), (&e.target, &e.source)] {
            if let (Some(i), Some(j)) = (ri.get(a), ci.get(b)) {
                m.cells.insert((*i, *j));
            }
        }
    }
    Ok(m)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The grid as text: one line per row, a mark per cell
/// (`.` empty, `-` started, `o` ready, `#` drawn).
pub fn grid_text(f: &Framework, cells: &[Cell]) -> String {
    let mark = |s: Status| match s {
        Status::Empty => '.',
        Status::Started => '-',
        Status::Ready => 'o',
        Status::Drawn => '#',
    };
    let mut o = format!("{:<38}", "");
    for c in &f.columns {
        o.push_str(&format!("{:^5}", c.code));
    }
    o.push('\n');
    for r in &f.rows {
        o.push_str(&format!("{:<38}", format!("{} {}", r.code, r.name)));
        for c in &f.columns {
            let cell = cells
                .iter()
                .find(|x| x.row == r.code && x.column.as_deref() == Some(c.code.as_str()));
            o.push_str(&format!(
                "{:^5}",
                cell.map(|x| mark(x.status)).unwrap_or(' ')
            ));
        }
        o.push('\n');
    }
    for x in cells.iter().filter(|x| x.column.is_none()) {
        o.push_str(&format!(
            "{:<38}{}\n",
            format!("{} {}", x.code, x.name),
            mark(x.status)
        ));
    }
    o.push_str("\n. empty   - started   o ready to draw   # drawn\n");
    o
}

/// "1 element", "3 elements".
fn count(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// The grid as a page: rows by columns, each cell coloured by how far the
/// model goes, with its counts and views.
pub fn grid_html(f: &Framework, cells: &[Cell], model_name: &str) -> String {
    let cell_html = |x: &Cell| {
        let own = format!("{} {}", x.code, x.name);
        let views = match x.views.len() {
            0 => String::new(),
            1 if x.views[0] == own => "<div class=v>\u{2713} view drawn</div>".to_string(),
            _ => format!("<div class=v>\u{2713} {}</div>", esc(&x.views.join(", "))),
        };
        let form = if x.form == Form::Diagram {
            String::new()
        } else {
            format!("<span class=form>{}</span>", x.form.label())
        };
        format!(
            "<td class={}><div class=code>{}{form}</div><div class=n>{}</div><div class=c>{} \u{b7} {}</div>{views}</td>",
            x.status.label(),
            esc(&x.code),
            esc(&x.name),
            count(x.elements, "element"),
            count(x.relationships, "link")
        )
    };
    let mut head = String::from("<tr><th></th>");
    for c in &f.columns {
        head.push_str(&format!(
            "<th>{}<div class=q>{}</div></th>",
            esc(&c.name),
            esc(&c.concern)
        ));
    }
    head.push_str("</tr>");
    let mut body = String::new();
    for r in &f.rows {
        body.push_str(&format!(
            "<tr><th class=row>{} {}<div class=q>{}</div></th>",
            esc(&r.code),
            esc(&r.name),
            esc(&r.stakeholders)
        ));
        for c in &f.columns {
            match cells
                .iter()
                .find(|x| x.row == r.code && x.column.as_deref() == Some(c.code.as_str()))
            {
                Some(x) => body.push_str(&cell_html(x)),
                None => body.push_str("<td class=none>not used</td>"),
            }
        }
        body.push_str("</tr>");
    }
    let mut maps = String::new();
    for x in cells.iter().filter(|x| x.column.is_none()) {
        maps.push_str(&format!(
            "<table class=map><tr>{}</tr></table>",
            cell_html(x)
        ));
    }
    let count = |s: Status| cells.iter().filter(|c| c.status == s).count();
    format!(
        r#"<!DOCTYPE html><html><head><meta charset=utf-8><title>NAF v4 grid: {m}</title><style>
body{{font:13px/1.35 -apple-system,"Helvetica Neue",Arial,sans-serif;margin:24px;color:#1d1d1f;background:#fbfbfd}}
h1{{font-size:21px;margin:0}} .sub{{color:#6e6e73;margin:4px 0 16px}}
table{{border-collapse:separate;border-spacing:4px}} th{{font-size:12px;text-align:left;vertical-align:bottom;color:#1d1d1f;padding:4px}}
th.row{{vertical-align:middle;width:150px}} .q{{font-weight:400;color:#8e8e93;font-size:10.5px;margin-top:2px}}
td{{width:118px;height:84px;vertical-align:top;border-radius:8px;padding:7px 8px;font-size:12px;border:1px solid #e5e5ea;background:#fff}}
.code{{font-weight:700;font-size:13px}} .n{{font-weight:500}} .c{{color:#6e6e73;font-size:11px;margin-top:3px}} .v{{font-size:10.5px;color:#0b6b3a;margin-top:3px}}
.form{{float:right;font-weight:500;font-size:10px;color:#6a3bb5;background:#f3ecff;border-radius:8px;padding:0 6px}}
td.empty{{background:#f5f5f7;color:#aeaeb2}} td.empty .c{{color:#c7c7cc}} td.started{{background:#fff8e6;border-color:#f3d48b}}
td.ready{{background:#e8f1ff;border-color:#9cc0f5}} td.drawn{{background:#e3f6ea;border-color:#8fd3a8}} td.none{{background:transparent;border:1px dashed #d1d1d6;color:#c7c7cc;text-align:center;vertical-align:middle}}
.key span{{display:inline-block;border-radius:6px;padding:2px 9px;margin-right:6px;border:1px solid #e5e5ea}} .maps{{display:flex;gap:6px;margin-top:6px}} .maps h3{{margin:0}}
</style></head><body><h1>NAF v4 grid: {m}</h1>
<div class=sub>{fw} {ver}. Each cell is a viewpoint, filled from the model: {drawn} drawn, {ready} ready to draw, {started} started, {empty} empty.</div>
<div class=key><span class=k style="background:#e3f6ea">drawn: a view follows it</span><span style="background:#e8f1ff">ready: elements and links to draw</span><span style="background:#fff8e6">started</span><span style="background:#f5f5f7">empty</span></div>
<table>{head}{body}</table>
<h3 style="margin:14px 0 0;font-size:13px">Mapping viewpoints</h3><div class=maps>{maps}</div></body></html>"#,
        m = esc(model_name),
        fw = esc(&f.name),
        ver = esc(&f.version),
        drawn = count(Status::Drawn),
        ready = count(Status::Ready),
        started = count(Status::Started),
        empty = count(Status::Empty),
    )
}

/// The writing standard strength saved with the model (`motif:ste`), 80%
/// when none is saved.
pub fn ste_strength(model: &Model) -> u8 {
    model
        .meta()
        .properties
        .iter()
        .find(|p| p.key == motif_guide::design::STE)
        .and_then(|p| p.value.trim().trim_end_matches('%').parse().ok())
        .unwrap_or(80)
}

/// Check every definition in the dictionary against ASD-STE100 Simplified
/// Technical English at `strength`, adding a note per definition that
/// breaks a rule.
pub fn check_definitions(d: &mut dictionary::Dictionary, strength: u8) {
    let rules = motif_guide::ste::Rules::new(strength);
    if !rules.is_on() {
        return;
    }
    for e in &d.entries {
        if e.definition.is_empty() {
            continue;
        }
        let found = rules.check(&e.definition);
        if found.is_empty() {
            continue;
        }
        let what: Vec<String> = found
            .iter()
            .map(|f| match &f.instead {
                Some(i) => format!("{} (use \u{201c}{i}\u{201d})", f.text),
                None => format!("{}: {}", f.rule.label(), f.text),
            })
            .collect();
        d.findings.push(motif_onto::Finding {
            severity: motif_onto::Severity::Info,
            message: format!(
                "the definition of {} is not Simplified Technical English at {strength}%: {}",
                e.name,
                what.join("; ")
            ),
            elements: vec![e.id.clone()],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn sample() -> (Model, Actor) {
        let mut r = motif_archimate::registry();
        let _ = r.register(motif_core::package());
        let a = Actor::person("t");
        (
            motif_framework::sample::maritime(Arc::new(r), &a).unwrap(),
            a,
        )
    }

    #[test]
    fn a_saved_sample_opens_with_only_archimate_and_naf_loaded() {
        // The CLI loads every language; the app loads ArchiMate and NAF.
        let (mut m, a) = sample();
        let f = framework();
        add_view(&f, &mut m, &a, "C1").unwrap();
        let dir = std::env::temp_dir().join(format!("motif-naf-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        motif_format::Store::default().save(&m, &a, &dir).unwrap();
        let mut back = Model::new(Arc::new(motif_archimate::registry()));
        motif_format::Store::default()
            .load(&mut back, &a, &dir)
            .unwrap();
        assert_eq!(back.visible(&a).count(), m.visible(&a).count());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_sample_fills_most_of_the_grid() {
        let (m, a) = sample();
        let f = framework();
        let cells = coverage(&f, &m, &a);
        let ready: Vec<&str> = cells
            .iter()
            .filter(|c| c.status >= Status::Ready)
            .map(|c| c.code.as_str())
            .collect();
        for code in [
            "C1", "C2", "C3", "C4", "Cr", "S1", "C1-S1", "L2", "L3", "L4", "L7", "L2-L3", "P2",
            "A3", "A8",
        ] {
            assert!(ready.contains(&code), "{code} not ready: {ready:?}");
        }
    }

    #[test]
    fn every_viewpoint_with_content_makes_a_valid_view() {
        let (mut m, a) = sample();
        let f = framework();
        let mut made = 0;
        for vp in f.viewpoints.clone() {
            match add_view(&f, &mut m, &a, &vp.code) {
                Ok(id) => {
                    made += 1;
                    let v = m.view(&a, &id).unwrap();
                    assert_eq!(
                        v.viewpoint.as_deref(),
                        Some(f.viewpoint_id(&vp.code).as_str())
                    );
                    let vpdef = m
                        .registry()
                        .view_viewpoint(v.ty.package(), v.viewpoint.as_ref().unwrap())
                        .unwrap();
                    for o in v.objects() {
                        if let Some(c) = &o.concept {
                            let c = m.get(&a, c).unwrap();
                            assert!(
                                m.registry().viewpoint_allows(vpdef, &c.ty),
                                "{} on {}",
                                c.ty,
                                vp.code
                            );
                        }
                    }
                }
                Err(NafError::Empty(_)) => {}
                Err(e) => panic!("{}: {e}", vp.code),
            }
        }
        assert!(made > 30, "{made}");
        let drawn = coverage(&f, &m, &a)
            .iter()
            .filter(|c| c.status == Status::Drawn)
            .count();
        assert_eq!(drawn, made);
    }

    #[test]
    fn composition_is_drawn_as_nesting() {
        let (mut m, a) = sample();
        let f = framework();
        let id = add_view(&f, &mut m, &a, "C1").unwrap();
        let v = m.view(&a, &id).unwrap();
        let ms = v
            .objects()
            .into_iter()
            .find(|o| {
                o.concept
                    .as_ref()
                    .is_some_and(|c| m.get(&a, c).unwrap().name == "Maritime security")
            })
            .unwrap();
        assert!(ms.children.len() >= 3, "{}", ms.children.len());
    }

    #[test]
    fn stamping_saves_naf_meaning_where_the_type_differs() {
        let (mut m, a) = sample();
        let f = framework();
        let cmds = stamp(&f, &m, &a);
        m.apply(&a, cmds).unwrap();
        let node = m.visible(&a).find(|c| c.name == "Search aircraft").unwrap();
        assert!(node
            .properties
            .iter()
            .any(|p| p.key == "motif:core" && p.value == "core:Role"));
        let cap = m
            .visible(&a)
            .find(|c| c.name == "Search and rescue")
            .unwrap();
        assert!(!cap.properties.iter().any(|p| p.key == "motif:core"));
        // Stamping twice changes nothing.
        assert!(stamp(&f, &m, &a).is_empty());
    }

    #[test]
    fn mapping_viewpoints_read_as_matrices() {
        let (m, a) = sample();
        let mx = matrix(&framework(), &m, &a, "C1-S1").unwrap();
        assert!(!mx.rows.is_empty() && !mx.cols.is_empty());
        assert!(mx.cells.len() >= 3, "{mx:?}");
    }

    #[test]
    fn the_42010_description_names_the_same_viewpoints() {
        let f = framework();
        for (code, ..) in motif_ad::naf::VIEWPOINTS {
            assert!(f.viewpoint(code).is_some(), "{code}");
        }
        for (code, ..) in motif_ad::naf::MAPPINGS {
            assert!(f.viewpoint(code).is_some(), "{code}");
        }
    }
}
