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
                .is_some_and(|fc| vp.concepts.iter().any(|id| *id == fc.id))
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
    let w = ((chars as f64 * 7.2) / 1.6 + 50.0).max(longest as f64 * 8.0 + 40.0);
    let w = (w.round() as i32).clamp(130, 230);
    let lines = ((chars as f64 * 7.2) / (w as f64 - 40.0)).ceil().max(1.0) as i32;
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
        Form::Taxonomy | Form::Ontology | Form::Dictionary => "UP",
        _ => "DOWN",
    };
    opts.insert(motif_layout::options::DIRECTION.into(), direction.into());
    opts.insert(motif_layout::options::NODE_SPACING.into(), "40".into());
    opts.insert(motif_layout::options::LAYER_SPACING.into(), "70".into());
    if let Ok(p) = motif_layout::Layered.layout(&motif_layout::graph_of(&v), &opts) {
        v = motif_layout::apply(&v, &p);
    }
    if vp.form == Form::Scene {
        // The operational concept opens as a scene: the best scene kit that
        // fits, or plain pictures when none does.
        v.representation = Representation::Pictures;
    }
    Ok(v)
}

/// Commands that draw a view's composition and aggregation lines as
/// nesting, once the view is in the model.
pub fn nest(model: &Model, actor: &Actor, view: &ObjectId) -> Result<Vec<Command>, NafError> {
    let v = model.view(actor, view)?;
    let chosen: Vec<_> = motif_edit::contain::candidates(model, actor, v)
        .into_iter()
        .filter(|c| {
            model
                .get(actor, &c.relationship)
                .is_ok_and(|r| Family::of(&r.ty).is_part())
        })
        .collect();
    Ok(motif_edit::contain::contain(model, actor, view, chosen)?.commands)
}

/// Build the view for `code`, add it to the model and nest its parts.
/// Returns the new view's id.
pub fn add_view(f: &Framework, model: &mut Model, actor: &Actor, code: &str) -> Result<ObjectId, NafError> {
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
    if !matches!(form, Some(Form::Scene | Form::Roadmap)) {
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
pub fn taxonomy(f: &Framework, model: &Model, actor: &Actor, code: &str) -> Result<taxonomy::Taxonomy, NafError> {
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
pub fn ontology(f: &Framework, model: &Model, actor: &Actor, code: &str) -> Result<(String, owl::Written), NafError> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn sample() -> (Model, Actor) {
        let mut r = motif_archimate::registry();
        let _ = r.register(motif_core::package());
        let a = Actor::person("t");
        (motif_framework::sample::maritime(Arc::new(r), &a).unwrap(), a)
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
        for code in ["C1", "C2", "C3", "C4", "Cr", "S1", "C1-S1", "L2", "L3", "L4", "L7", "L2-L3", "P2", "A3", "A8"] {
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
                    assert_eq!(v.viewpoint.as_deref(), Some(f.viewpoint_id(&vp.code).as_str()));
                    let vpdef = m.registry().view_viewpoint(v.ty.package(), v.viewpoint.as_ref().unwrap()).unwrap();
                    for o in v.objects() {
                        if let Some(c) = &o.concept {
                            let c = m.get(&a, c).unwrap();
                            assert!(m.registry().viewpoint_allows(vpdef, &c.ty), "{} on {}", c.ty, vp.code);
                        }
                    }
                }
                Err(NafError::Empty(_)) => {}
                Err(e) => panic!("{}: {e}", vp.code),
            }
        }
        assert!(made > 30, "{made}");
        let drawn = coverage(&f, &m, &a).iter().filter(|c| c.status == Status::Drawn).count();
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
        assert!(!ms.children.is_empty());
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
        let cap = m.visible(&a).find(|c| c.name == "Search and rescue").unwrap();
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
