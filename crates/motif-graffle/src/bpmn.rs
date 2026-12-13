//! BPMN 2.0 XML in and out of a Motif model.
//!
//! Reading a `.bpmn` file types every pool, lane, task, event, gateway and
//! flow in BPMN, then translates them through the baseline core into the
//! model's language (ArchiMate for an Archi model), as the BPMN palette
//! does. The diagram becomes one view drawn in BPMN notation; nesting on
//! it is always a real relationship (a task in a lane is in that lane).
//!
//! Writing goes the other way: the view's elements are translated into
//! BPMN and written with their drawing (BPMN DI), so Camunda Modeler,
//! bpmn.io and other BPMN tools open the file as laid out in Motif.

use motif_bpmn::xml::{self, Bounds as XBounds, DiEdge, DiShape, Diagram};
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::view::ModelMeta;
use motif_model::view::{Bendpoint, Bounds, View, ViewConnection, ViewObject};
use motif_model::{Command, Concept, Model, ObjectId, Property};
use motif_render::notation::{self, Notation};
use motif_render::{Item, Rect};
use motif_translate::StepKind;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// What reading a BPMN file did.
#[derive(Clone, Debug, Default)]
pub struct BpmnReport {
    /// The view made.
    pub view: ObjectId,
    /// How many elements and relationships went into the model.
    pub elements: usize,
    pub relationships: usize,
    /// What the file held that Motif has no type for.
    pub skipped: Vec<String>,
    /// Joins the model's language could only keep as a stand-in.
    pub stand_ins: Vec<String>,
}

/// Height of the band a pool names itself in, at its top.
const BAND: f64 = 24.0;
/// Width of the band BPMN tools name a horizontal pool in, at its left.
const SIDE_BAND: f64 = 30.0;
/// Room under a small figure for its name.
const NAME_ROOM: f64 = 32.0;
/// Width of the box a small figure's name may use.
const NAME_W: f64 = 120.0;

fn bpmn(n: &str) -> TypeRef {
    motif_bpmn::t(n)
}

fn small(ty: &str) -> bool {
    matches!(
        ty,
        "StartEvent"
            | "IntermediateEvent"
            | "EndEvent"
            | "Gateway"
            | "DataObject"
            | "DataStore"
            | "Message"
    )
}

/// Read a BPMN file into a new ArchiMate model.
pub fn import(xml: &str, name: &str) -> Result<(Model, BpmnReport), String> {
    let actor = Actor::person("motif");
    let mut model = Model::new(Arc::new(motif_archimate::registry()));
    let meta = ModelMeta {
        id: ObjectId::new().0,
        name: name.to_string(),
        ..Default::default()
    };
    model
        .apply(&actor, vec![Command::SetMeta(Box::new(meta))])
        .map_err(|e| e.to_string())?;
    let report = import_into(&mut model, &actor, xml, None)?;
    model.clear_history();
    Ok((model, report))
}

/// Read a BPMN file into `model`: its elements and relationships, typed in
/// the model's language, and one view of the diagram in BPMN notation.
pub fn import_into(
    model: &mut Model,
    actor: &Actor,
    xml: &str,
    view_name: Option<&str>,
) -> Result<BpmnReport, String> {
    let mut d = xml::read(xml)?;
    // Ids from the file that the model already uses get new ones.
    let mut remap: HashMap<ObjectId, ObjectId> = HashMap::new();
    for c in &d.concepts {
        if model.get(actor, &c.id).is_ok() {
            remap.insert(c.id.clone(), ObjectId::new());
        }
    }
    let fix = |id: &mut ObjectId| {
        if let Some(n) = remap.get(id) {
            *id = n.clone();
        }
    };
    for c in &mut d.concepts {
        fix(&mut c.id);
        if let Some(e) = &mut c.endpoints {
            fix(&mut e.source);
            fix(&mut e.target);
        }
    }
    for s in &mut d.shapes {
        fix(&mut s.id);
    }
    for e in &mut d.edges {
        fix(&mut e.id);
    }

    // 1. Typed in BPMN, keeping only what BPMN allows.
    let reg = crate::registry_with(model.registry());
    let mut bm = Model::new(reg.clone());
    let mut skipped = d.skipped.clone();
    let types: HashMap<ObjectId, TypeRef> = d
        .concepts
        .iter()
        .filter(|c| c.endpoints.is_none())
        .map(|c| (c.id.clone(), c.ty.clone()))
        .collect();
    let mut cmds = vec![];
    for c in d.concepts.iter().filter(|c| c.endpoints.is_none()) {
        cmds.push(Command::Create(Box::new(c.clone())));
    }
    let name_of = |id: &ObjectId| {
        d.concepts
            .iter()
            .find(|c| &c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_default()
    };
    for c in d.concepts.iter().filter(|c| c.endpoints.is_some()) {
        let e = c.endpoints.as_ref().unwrap();
        let (Some(s), Some(t)) = (types.get(&e.source), types.get(&e.target)) else {
            continue;
        };
        if reg.check_relationship(&c.ty, s, t).is_err()
            || motif_bpmn::refused(c.ty.local_name(), s.local_name(), t.local_name()).is_some()
        {
            skipped.push(format!(
                "{} from '{}' to '{}': not allowed in BPMN",
                motif_bpmn::line_label(c.ty.local_name()),
                name_of(&e.source),
                name_of(&e.target)
            ));
            continue;
        }
        cmds.push(Command::Create(Box::new(c.clone())));
    }
    bm.apply(actor, cmds).map_err(|e| e.to_string())?;

    // 2. Into the model's language.
    let lang = crate::native::model_language(model);
    let t = crate::translator(reg).translate(&bm, actor, lang);
    let mut stand_ins = vec![];
    // A process holding an event or a piece of data says no more than the
    // flows and lanes do; where the model's language has no way to say it,
    // it is left out rather than kept as a bare association.
    let mut implied: HashSet<ObjectId> = HashSet::new();
    for s in &t.report.steps {
        let rel = bm.get(actor, &s.id).ok().filter(|c| c.endpoints.is_some());
        match (&s.kind, rel) {
            (StepKind::StandIn { .. }, Some(c)) if c.ty == bpmn("Contains") => {
                implied.insert(c.id.clone());
            }
            (StepKind::StandIn { core, used }, Some(c)) => {
                let e = c.endpoints.as_ref().unwrap();
                let n = |id: &ObjectId| {
                    bm.get(actor, id)
                        .map(|x| format!("{} '{}'", x.ty.local_name(), x.name))
                        .unwrap_or_default()
                };
                stand_ins.push(format!(
                    "{} {} {}: no {core}, {used} stands in",
                    n(&e.source),
                    c.ty.local_name(),
                    n(&e.target)
                ));
            }
            (StepKind::NotShown { reason }, _) => skipped.push(format!("{}: {reason}", s.name)),
            _ => {}
        }
    }
    let out: Vec<Concept> = t
        .concepts
        .into_iter()
        .filter(|c| c.ty.package() == lang && !implied.contains(&c.id))
        .collect();
    let mut cmds: Vec<Command> = out
        .iter()
        .filter(|c| c.endpoints.is_none())
        .chain(out.iter().filter(|c| c.endpoints.is_some()))
        .cloned()
        .map(|c| Command::Create(Box::new(c)))
        .collect();
    let in_model: HashMap<ObjectId, &Concept> = out.iter().map(|c| (c.id.clone(), c)).collect();
    let elements = out.iter().filter(|c| c.endpoints.is_none()).count();
    let relationships = out.len() - elements;

    // 3. The view.
    let view = view_of(&d, &bm, actor, &in_model, view_name);
    let view_id = view.id.clone();
    cmds.push(Command::CreateView(Box::new(view)));
    model.apply(actor, cmds).map_err(|e| e.to_string())?;
    Ok(BpmnReport {
        view: view_id,
        elements,
        relationships,
        skipped,
        stand_ins,
    })
}

/// The box a shape gets in Motif: a small figure gets room for its name
/// under it; a pool gets a band at its top for its name.
fn motif_box(ty: &str, b: &XBounds) -> XBounds {
    if small(ty) {
        let w = b.w.max(NAME_W);
        XBounds {
            x: b.x + b.w / 2.0 - w / 2.0,
            y: b.y - 2.0,
            w,
            h: b.h + NAME_ROOM,
        }
    } else if ty == "Participant" {
        XBounds {
            y: b.y - BAND,
            h: b.h + BAND,
            ..*b
        }
    } else {
        *b
    }
}

/// The nesting relationships BPMN draws as one shape inside another:
/// (holder type, held type, relationship).
fn nests(holder: &str, held: &str, bm: &Model, h: &ObjectId, c: &ObjectId) -> bool {
    let rel = match (holder, held) {
        ("Participant", "Lane") => "LaneSet",
        ("Lane", "Lane") => "Contains",
        ("Lane", _) => "LaneMembership",
        ("SubProcess", _) => "Contains",
        _ => return false,
    };
    bm.relationships_of(h).any(|r| {
        r.ty == bpmn(rel)
            && r.endpoints
                .as_ref()
                .is_some_and(|e| &e.source == h && &e.target == c)
    })
}

fn view_of(
    d: &Diagram,
    bm: &Model,
    actor: &Actor,
    in_model: &HashMap<ObjectId, &Concept>,
    name: Option<&str>,
) -> View {
    let ty_of = |id: &ObjectId| {
        bm.get(actor, id)
            .map(|c| c.ty.local_name().to_string())
            .unwrap_or_default()
    };
    let shapes: Vec<&DiShape> = d
        .shapes
        .iter()
        .filter(|s| in_model.contains_key(&s.id))
        .collect();
    let boxes: HashMap<&ObjectId, XBounds> = shapes
        .iter()
        .map(|s| (&s.id, motif_box(&ty_of(&s.id), &s.bounds)))
        .collect();
    // Each shape's holder: the smallest shape around its middle that holds
    // it by a relationship.
    let mut holder: HashMap<&ObjectId, &ObjectId> = HashMap::new();
    for s in &shapes {
        let (cx, cy) = s.bounds.centre();
        let ty = ty_of(&s.id);
        let best = shapes
            .iter()
            .filter(|h| h.id != s.id && h.bounds.contains(cx, cy))
            .filter(|h| nests(&ty_of(&h.id), &ty, bm, &h.id, &s.id))
            .min_by(|a, b| {
                (a.bounds.w * a.bounds.h)
                    .partial_cmp(&(b.bounds.w * b.bounds.h))
                    .unwrap()
            });
        if let Some(h) = best {
            holder.insert(&s.id, &h.id);
        }
    }
    let shape_ids: HashMap<&ObjectId, ObjectId> =
        shapes.iter().map(|s| (&s.id, ObjectId::new())).collect();
    // Draw order: pools, then lanes, then the rest, each in file order.
    let rank = |id: &ObjectId| match ty_of(id).as_str() {
        "Participant" => 0,
        "Lane" => 1,
        "SubProcess" => 2,
        _ => 3,
    };
    fn build(
        at: Option<&ObjectId>,
        shapes: &[&DiShape],
        holder: &HashMap<&ObjectId, &ObjectId>,
        boxes: &HashMap<&ObjectId, XBounds>,
        shape_ids: &HashMap<&ObjectId, ObjectId>,
        rank: &dyn Fn(&ObjectId) -> i32,
    ) -> Vec<ViewObject> {
        let origin = at.map(|a| (boxes[a].x, boxes[a].y)).unwrap_or((0.0, 0.0));
        let mut mine: Vec<&&DiShape> = shapes
            .iter()
            .filter(|s| holder.get(&s.id).copied() == at)
            .collect();
        mine.sort_by_key(|s| rank(&s.id));
        mine.into_iter()
            .map(|s| {
                let b = boxes[&s.id];
                let mut o = ViewObject {
                    id: shape_ids[&s.id].clone(),
                    ty: motif_archimate::t("DiagramObject"),
                    name: String::new(),
                    bounds: Some(Bounds {
                        x: Some((b.x - origin.0).round() as i32),
                        y: Some((b.y - origin.1).round() as i32),
                        width: Some(b.w.round() as i32),
                        height: Some(b.h.round() as i32),
                    }),
                    concept: Some(s.id.clone()),
                    view_ref: None,
                    style: BTreeMap::new(),
                    picture: None,
                    texts: BTreeMap::new(),
                    properties: vec![],
                    features: vec![],
                    children: vec![],
                    connections: vec![],
                };
                if s.expanded {
                    o.features.push(Property {
                        key: "bpmn:expanded".into(),
                        value: "true".into(),
                    });
                }
                o.children = build(Some(&s.id), shapes, holder, boxes, shape_ids, rank);
                o
            })
            .collect()
    }
    let mut v = View::new(
        ObjectId::new(),
        motif_archimate::t("ArchimateDiagramModel"),
        name.map(str::to_string).unwrap_or_else(|| {
            if d.name.is_empty() {
                "Process".into()
            } else {
                d.name.clone()
            }
        }),
    );
    v.set_notation(Notation::Bpmn.key());
    // BPMN flows run across and down, with square bends.
    v.set_manhattan(true);
    v.children = build(None, &shapes, &holder, &boxes, &shape_ids, &rank);

    // Lines, with their bends.
    let centre = |id: &ObjectId| boxes.get(id).map(|b| b.centre());
    for e in &d.edges {
        let Some(rel) = in_model.get(&e.id) else {
            continue;
        };
        let Some(ends) = &rel.endpoints else { continue };
        let (Some(s), Some(t)) = (shape_ids.get(&ends.source), shape_ids.get(&ends.target)) else {
            continue;
        };
        let (Some(sc), Some(tc)) = (centre(&ends.source), centre(&ends.target)) else {
            continue;
        };
        // The model's relationship may run the other way (data read).
        let src = d
            .concepts
            .iter()
            .find(|c| c.id == e.id)
            .and_then(|c| c.endpoints.as_ref())
            .map(|x| x.source.clone());
        let mut pts = e.points.clone();
        if src.as_ref() != Some(&ends.source) {
            pts.reverse();
        }
        // A line ends at a pool where it meets it, not at its middle: keep
        // that end as a bend.
        let big = |_: &ObjectId| false;
        let from = if big(&ends.source) { 0 } else { 1 };
        let to = if big(&ends.target) {
            pts.len()
        } else {
            pts.len().saturating_sub(1)
        };
        let inner = if to > from { &pts[from..to] } else { &[][..] };
        let bendpoints = inner
            .iter()
            .map(|(x, y)| Bendpoint {
                start_x: Some((x - sc.0).round() as i32),
                start_y: Some((y - sc.1).round() as i32),
                end_x: Some((x - tc.0).round() as i32),
                end_y: Some((y - tc.1).round() as i32),
            })
            .collect();
        let line = ViewConnection {
            id: ObjectId::new(),
            ty: motif_archimate::t("Connection"),
            name: String::new(),
            source: s.clone(),
            target: t.clone(),
            relationship: Some(e.id.clone()),
            bendpoints,
            style: BTreeMap::new(),
            texts: BTreeMap::new(),
            properties: vec![],
            features: vec![],
            connections: vec![],
        };
        if let Some(o) = v.object_mut(s) {
            o.connections.push(line);
        }
    }
    v
}

// ---------------------------------------------------------------------------
// Writing

/// Write a view as BPMN 2.0 XML. Its elements are translated into BPMN;
/// what BPMN has no type for is left out and named in the second value.
pub fn export(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
) -> Result<(String, Vec<String>), String> {
    let v = model
        .visible_views(actor)
        .find(|v| &v.id == view)
        .ok_or("no such view")?
        .clone();
    let scene =
        motif_render::scene_in(model, actor, view, Notation::Bpmn).map_err(|e| e.to_string())?;
    let reg = crate::registry_with(model.registry());
    let tr = crate::translator(reg);
    let t = tr.translate(model, actor, motif_bpmn::PREFIX);
    let as_bpmn: HashMap<ObjectId, Concept> = t
        .concepts
        .into_iter()
        .filter(|c| c.ty.package() == motif_bpmn::PREFIX)
        .map(|c| (c.id.clone(), c))
        .collect();

    // Shapes: where each is drawn, and what holds it.
    let mut concept_of: HashMap<ObjectId, ObjectId> = HashMap::new(); // shape -> concept
    let mut holder: HashMap<ObjectId, ObjectId> = HashMap::new(); // concept -> holder concept
    let mut holds: HashSet<ObjectId> = HashSet::new();
    fn walk(
        objs: &[ViewObject],
        up: Option<&ObjectId>,
        concept_of: &mut HashMap<ObjectId, ObjectId>,
        holder: &mut HashMap<ObjectId, ObjectId>,
        holds: &mut HashSet<ObjectId>,
    ) {
        for o in objs {
            let next = match &o.concept {
                Some(c) => {
                    concept_of.insert(o.id.clone(), c.clone());
                    if let Some(u) = up {
                        holder.insert(c.clone(), u.clone());
                        holds.insert(u.clone());
                    }
                    Some(c)
                }
                None => up,
            };
            walk(&o.children, next, concept_of, holder, holds);
        }
    }
    walk(&v.children, None, &mut concept_of, &mut holder, &mut holds);
    let rects: HashMap<ObjectId, Rect> = scene
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Box { id, rect, .. } => concept_of.get(id).map(|c| (c.clone(), *rect)),
            _ => None,
        })
        .rev() // An element drawn twice is written where it is first drawn.
        .collect();

    let mut left_out = vec![];
    let mut concepts: Vec<Concept> = vec![];
    let mut on_view: HashSet<ObjectId> = HashSet::new();
    for c in concept_of.values() {
        if !on_view.insert(c.clone()) {
            continue;
        }
        match as_bpmn.get(c) {
            Some(x) => {
                let mut x = x.clone();
                // A process drawn as a plain box is a task in BPMN.
                if x.ty == bpmn("Process") && !holds.contains(c) {
                    x.ty = bpmn("Task");
                }
                // A task drawn holding others is an open sub-process.
                if x.ty == bpmn("Task") && holds.contains(c) {
                    x.ty = bpmn("SubProcess");
                    x.attributes.clear();
                }
                concepts.push(x);
            }
            None => {
                if let Ok(m) = model.get(actor, c) {
                    left_out.push(format!("{} ({})", m.name, motif_render::type_words(&m.ty)));
                }
            }
        }
    }
    let ty: HashMap<ObjectId, TypeRef> = concepts
        .iter()
        .map(|c| (c.id.clone(), c.ty.clone()))
        .collect();
    let kept: HashSet<ObjectId> = ty.keys().cloned().collect();
    // Every BPMN relationship between them.
    for c in as_bpmn.values() {
        if let Some(e) = &c.endpoints {
            if kept.contains(&e.source) && kept.contains(&e.target) {
                concepts.push(c.clone());
            }
        }
    }
    // What the drawing says that the model does not: a task in a lane is
    // in that lane, and work in a pool is in that pool's process.
    let has = |concepts: &[Concept], rel: &str, s: &ObjectId, t: &ObjectId| {
        concepts.iter().any(|c| {
            c.ty == bpmn(rel)
                && c.endpoints
                    .as_ref()
                    .is_some_and(|e| &e.source == s && &e.target == t)
        })
    };
    let is = |id: &ObjectId, n: &str| ty.get(id) == Some(&bpmn(n));
    let flow_node = |id: &ObjectId| {
        ty.get(id).is_some_and(|t| {
            !matches!(
                t.local_name(),
                "Participant" | "Lane" | "Process" | "DataObject" | "DataStore" | "Message"
            )
        })
    };
    let mut extra = vec![];
    let pool_of = |mut id: ObjectId| {
        while let Some(h) = holder.get(&id) {
            if is(h, "Participant") {
                return Some(h.clone());
            }
            id = h.clone();
        }
        None
    };
    let mut process_of: HashMap<ObjectId, ObjectId> = HashMap::new();
    for c in &concepts {
        if c.ty == bpmn("Executes") {
            let e = c.endpoints.as_ref().unwrap();
            if is(&e.target, "Process") {
                process_of.insert(e.source.clone(), e.target.clone());
            }
        }
    }
    for id in kept.iter().filter(|i| is(i, "Participant")) {
        if !process_of.contains_key(id) {
            let p = ObjectId(format!("Process_{}", xml::xml_id(id)));
            let name = concepts
                .iter()
                .find(|c| &c.id == id)
                .map(|c| c.name.clone())
                .unwrap_or_default();
            extra.push(Concept::element(bpmn("Process"), name).with_id(p.clone()));
            extra.push(
                Concept::relationship(bpmn("Executes"), id.clone(), p.clone())
                    .with_id(format!("Executes_{}", xml::xml_id(id))),
            );
            process_of.insert(id.clone(), p);
        }
    }
    for id in &kept {
        let Some(h) = holder.get(id) else { continue };
        if is(h, "Lane") && flow_node(id) && !has(&concepts, "LaneMembership", h, id) {
            extra.push(Concept::relationship(
                bpmn("LaneMembership"),
                h.clone(),
                id.clone(),
            ));
        }
        if is(h, "Participant") && is(id, "Lane") && !has(&concepts, "LaneSet", h, id) {
            extra.push(Concept::relationship(
                bpmn("LaneSet"),
                h.clone(),
                id.clone(),
            ));
        }
        if is(h, "Lane") && is(id, "Lane") && !has(&concepts, "Contains", h, id) {
            extra.push(Concept::relationship(
                bpmn("Contains"),
                h.clone(),
                id.clone(),
            ));
        }
        if is(h, "SubProcess") && flow_node(id) && !has(&concepts, "Contains", h, id) {
            extra.push(Concept::relationship(
                bpmn("Contains"),
                h.clone(),
                id.clone(),
            ));
        }
    }
    // Work in a pool goes in the pool's process, unless something holds it.
    let contained: HashSet<ObjectId> = concepts
        .iter()
        .chain(extra.iter())
        .filter(|c| c.ty == bpmn("Contains"))
        .filter_map(|c| c.endpoints.as_ref().map(|e| e.target.clone()))
        .collect();
    for id in &kept {
        let item = flow_node(id) || is(id, "DataObject") || is(id, "DataStore");
        if !item || contained.contains(id) {
            continue;
        }
        if holder.get(id).is_some_and(|h| is(h, "SubProcess")) {
            continue;
        }
        if let Some(p) = pool_of(id.clone()).and_then(|pool| process_of.get(&pool).cloned()) {
            extra.push(Concept::relationship(bpmn("Contains"), p, id.clone()));
        }
    }
    concepts.extend(extra);

    // Where each is drawn, as BPMN tools expect it.
    let mut shapes = vec![];
    let xb = |r: &Rect| XBounds {
        x: r.x,
        y: r.y,
        w: r.w,
        h: r.h,
    };
    for c in concepts.iter().filter(|c| c.endpoints.is_none()) {
        let Some(r) = rects.get(&c.id) else { continue };
        let n = c.ty.local_name();
        let mut b = xb(r);
        if let Some(f) = notation::bpmn_figure(n, r) {
            b = xb(&f);
        }
        shapes.push(DiShape {
            id: c.id.clone(),
            bounds: b,
            expanded: holds.contains(&c.id),
        });
    }
    // Pools: the name band goes to the left, as BPMN tools draw it, and
    // lanes fill the rest of the pool.
    let descendants = |pool: &ObjectId| -> Vec<ObjectId> {
        kept.iter()
            .filter(|i| pool_of((*i).clone()).as_ref() == Some(pool))
            .cloned()
            .collect()
    };
    let at = |shapes: &Vec<DiShape>, id: &ObjectId| shapes.iter().position(|s| &s.id == id);
    for pool in kept.iter().filter(|i| is(i, "Participant")) {
        let Some(pi) = at(&shapes, pool) else {
            continue;
        };
        let inside = descendants(pool);
        let mut p = shapes[pi].bounds;
        let top = inside
            .iter()
            .filter_map(|i| at(&shapes, i).map(|k| shapes[k].bounds.y))
            .fold(f64::INFINITY, f64::min);
        if top >= p.y + BAND {
            p.y += BAND;
            p.h -= BAND;
        }
        let left = inside
            .iter()
            .filter_map(|i| at(&shapes, i).map(|k| shapes[k].bounds.x))
            .fold(f64::INFINITY, f64::min);
        if left.is_finite() && left < p.x + SIDE_BAND {
            let grow = p.x + SIDE_BAND - left;
            p.x -= grow;
            p.w += grow;
        }
        shapes[pi].bounds = p;
        // Lanes, top first, tile the pool below its band.
        let mut lanes: Vec<usize> = inside
            .iter()
            .filter(|i| is(i, "Lane") && holder.get(*i) == Some(pool))
            .filter_map(|i| at(&shapes, i))
            .collect();
        lanes.sort_by(|a, b| {
            shapes[*a]
                .bounds
                .y
                .partial_cmp(&shapes[*b].bounds.y)
                .unwrap()
        });
        // Each lane runs from where the one above ends to where the next
        // begins; the last to the pool's foot.
        let n = lanes.len();
        let tops: Vec<f64> = lanes.iter().map(|li| shapes[*li].bounds.y).collect();
        for (k, li) in lanes.into_iter().enumerate() {
            let top = if k == 0 { p.y } else { shapes[li].bounds.y };
            let foot = if k + 1 == n { p.y + p.h } else { tops[k + 1] };
            let l = &mut shapes[li].bounds;
            l.x = p.x + SIDE_BAND;
            l.w = p.w - SIDE_BAND;
            l.y = top;
            l.h = foot - top;
        }
    }

    // Lines, as drawn.
    let rel_of: HashMap<ObjectId, ObjectId> = v
        .connections()
        .into_iter()
        .filter_map(|l| l.relationship.clone().map(|r| (l.id.clone(), r)))
        .collect();
    let mut edges = vec![];
    for i in &scene.items {
        if let Item::Line { id, points, .. } = i {
            let Some(r) = rel_of.get(id) else { continue };
            // A relationship drawn twice is written once.
            if edges.iter().any(|e: &DiEdge| &e.id == r) {
                continue;
            }
            let Some(c) = concepts.iter().find(|c| &c.id == r) else {
                continue;
            };
            let mut pts: Vec<(f64, f64)> = points.iter().map(|p| (p.x, p.y)).collect();
            // The BPMN relationship may run the other way from the line.
            let line_src = v
                .connections()
                .into_iter()
                .find(|l| &l.id == id)
                .and_then(|l| concept_of.get(&l.source).cloned());
            if c.endpoints.as_ref().map(|e| &e.source) != line_src.as_ref() {
                pts.reverse();
            }
            edges.push(DiEdge {
                id: r.clone(),
                points: pts,
            });
        }
    }
    let d = Diagram {
        name: v.name.clone(),
        concepts,
        shapes,
        edges,
        skipped: vec![],
    };
    Ok((xml::write(&d), left_out))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../tests/data/claim.bpmn");

    #[test]
    fn a_bpmn_file_becomes_typed_archimate_and_back() {
        let (m, r) = import(SAMPLE, "Claims").unwrap();
        assert!(r.elements > 15, "{r:?}");
        assert!(r.stand_ins.is_empty(), "{:?}", r.stand_ins);
        let a = Actor::person("t");
        // Every element is ArchiMate, every relationship legal.
        for c in m.visible(&a) {
            assert_eq!(c.ty.package(), "archimate", "{}", c.name);
            if let Some(e) = &c.endpoints {
                let (s, t) = (m.get(&a, &e.source).unwrap(), m.get(&a, &e.target).unwrap());
                assert!(m.registry().check_relationship(&c.ty, &s.ty, &t.ty).is_ok());
            }
        }
        let task = m.visible(&a).find(|c| c.name == "Assess claim").unwrap();
        assert_eq!(task.ty, motif_archimate::t("BusinessProcess"));
        // Out again: the same tasks, events, gateways and flows.
        let (out, left) = export(&m, &a, &r.view).unwrap();
        assert!(left.is_empty(), "{left:?}");
        let back = xml::read(&out).unwrap();
        let count = |d: &Diagram, n: &str| d.concepts.iter().filter(|c| c.ty == bpmn(n)).count();
        let first = xml::read(SAMPLE).unwrap();
        for n in [
            "Task",
            "StartEvent",
            "EndEvent",
            "Gateway",
            "SequenceFlow",
            "MessageFlow",
            "Lane",
            "Participant",
            "DataObject",
            "DataStore",
        ] {
            assert_eq!(count(&back, n), count(&first, n), "{n}");
        }
        assert_eq!(back.shapes.len(), first.shapes.len());
        assert_eq!(back.edges.len(), first.edges.len());
    }
}
