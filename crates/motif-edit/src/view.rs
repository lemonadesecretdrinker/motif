//! Editing a view. Each function checks the edit against the model and the
//! metamodel and returns the commands that make it, for
//! [`crate::Document::apply`] to run as one undo step.
//!
//! Positions are in view coordinates (as drawn), even for shapes nested in
//! others; they are converted to Archi's parent-relative bounds here.

use crate::EditError;
use motif_meta::{ConceptKind, TypeRef};
use motif_model::security::Actor;
use motif_model::view::{Bounds, View, ViewConnection, ViewObject};
use motif_model::{Command, Concept, Model, ObjectId};
use std::collections::{BTreeMap, HashSet};

/// Notation types for ArchiMate shapes and lines.
pub const SHAPE: &str = "archimate:DiagramObject";
pub const LINE: &str = "archimate:Connection";
/// Archi's default element size.
pub const DEFAULT_SIZE: (i32, i32) = (120, 55);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// A new element placed on a view.
#[derive(Debug)]
pub struct Placed {
    pub commands: Vec<Command>,
    pub element: ObjectId,
    pub shape: ObjectId,
}

/// A relationship drawn between two shapes.
#[derive(Debug)]
pub struct Connected {
    pub commands: Vec<Command>,
    pub relationship: ObjectId,
    pub line: ObjectId,
    /// Whether the relationship was new (false when an existing one of the
    /// same type between the same elements was drawn instead).
    pub created: bool,
}

fn shape_type() -> TypeRef {
    TypeRef::parse(SHAPE).expect("valid notation type")
}

fn line_type() -> TypeRef {
    TypeRef::parse(LINE).expect("valid notation type")
}

/// Create an element of type `ty` and place it on `view` with its top-left
/// corner at `at`, inside `parent` if given.
pub fn add_element(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    ty: &TypeRef,
    name: &str,
    at: Point,
    parent: Option<&ObjectId>,
) -> Result<Placed, EditError> {
    model
        .registry()
        .instantiable(ty, ConceptKind::Element)
        .map_err(|_| EditError::NotAnElementType(ty.to_string()))?;
    let element = Concept::element(ty.clone(), name);
    let id = element.id.clone();
    let (mut commands, shape) = show_inner(model, actor, view, &id, at, parent, None)?;
    commands.insert(0, Command::Create(Box::new(element)));
    Ok(Placed {
        commands,
        element: id,
        shape,
    })
}

/// Place an element that is already in the model on `view`.
pub fn show_element(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    element: &ObjectId,
    at: Point,
    parent: Option<&ObjectId>,
) -> Result<(Vec<Command>, ObjectId), EditError> {
    let c = model.get(actor, element)?;
    if c.endpoints.is_some() {
        return Err(EditError::NoElement);
    }
    show_inner(model, actor, view, element, at, parent, None)
}

fn show_inner(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    element: &ObjectId,
    at: Point,
    parent: Option<&ObjectId>,
    size: Option<(i32, i32)>,
) -> Result<(Vec<Command>, ObjectId), EditError> {
    let mut v = model.view(actor, view)?.clone();
    let id = put_shape(&mut v, element, at, size.unwrap_or(DEFAULT_SIZE), parent)?;
    Ok((vec![Command::ReplaceView(Box::new(v))], id))
}

/// Put a shape showing `element` on a view being built (for edits that
/// stage several changes before making one command). `at` is in view
/// coordinates.
pub fn put_shape(
    v: &mut View,
    element: &ObjectId,
    at: Point,
    (w, h): (i32, i32),
    parent: Option<&ObjectId>,
) -> Result<ObjectId, EditError> {
    let origin = match parent {
        Some(p) => origin_of(v, p).ok_or_else(|| EditError::NotOnView(p.clone()))?,
        None => Point { x: 0.0, y: 0.0 },
    };
    let shape = ViewObject {
        id: ObjectId::new(),
        ty: shape_type(),
        name: String::new(),
        bounds: Some(Bounds {
            x: Some((at.x - origin.x).round() as i32),
            y: Some((at.y - origin.y).round() as i32),
            width: Some(w),
            height: Some(h),
        }),
        concept: Some(element.clone()),
        view_ref: None,
        style: BTreeMap::new(),
        picture: None,
        texts: BTreeMap::new(),
        properties: vec![],
        features: vec![],
        children: vec![],
        connections: vec![],
    };
    let id = shape.id.clone();
    match parent {
        Some(p) => find_mut(&mut v.children, p)
            .ok_or_else(|| EditError::NotOnView(p.clone()))?
            .children
            .push(shape),
        None => v.children.push(shape),
    }
    Ok(id)
}

/// The relationship types ArchiMate allows from one element to another.
pub fn legal_relations(
    model: &Model,
    actor: &Actor,
    source: &ObjectId,
    target: &ObjectId,
) -> Result<Vec<TypeRef>, EditError> {
    let s = model.get(actor, source)?;
    let t = model.get(actor, target)?;
    Ok(model.registry().allowed_relations(&s.ty, &t.ty))
}

/// The relationship types allowed between the elements two shapes show.
pub fn legal_between_shapes(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    source_shape: &ObjectId,
    target_shape: &ObjectId,
) -> Result<Vec<TypeRef>, EditError> {
    let v = model.view(actor, view)?;
    let (s, t) = (element_of(v, source_shape)?, element_of(v, target_shape)?);
    legal_relations(model, actor, &s, &t)
}

fn element_of(v: &View, shape: &ObjectId) -> Result<ObjectId, EditError> {
    v.objects()
        .into_iter()
        .find(|o| &o.id == shape)
        .ok_or_else(|| EditError::NotOnView(shape.clone()))?
        .concept
        .clone()
        .ok_or(EditError::NoElement)
}

/// Draw a relationship of type `relation` between two shapes, creating it
/// unless one of that type already joins the two elements and isn't drawn
/// on this view yet. Refused unless ArchiMate allows it.
pub fn connect(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    source_shape: &ObjectId,
    target_shape: &ObjectId,
    relation: &TypeRef,
) -> Result<Connected, EditError> {
    let v = model.view(actor, view)?;
    let s = element_of(v, source_shape)?;
    let t = element_of(v, target_shape)?;
    let allowed = legal_relations(model, actor, &s, &t)?;
    if !allowed.contains(relation) {
        let name = |id: &ObjectId| {
            model
                .get(actor, id)
                .map(|c| c.ty.local_name().to_string())
                .unwrap_or_default()
        };
        return Err(EditError::NotAllowed {
            relation: relation.local_name().to_string(),
            source_type: name(&s),
            target_type: name(&t),
        });
    }
    let drawn: HashSet<&ObjectId> = v
        .connections()
        .into_iter()
        .filter_map(|c| c.relationship.as_ref())
        .collect();
    let existing = model
        .relationships_of(&s)
        .filter(|r| &r.ty == relation)
        .filter(|r| {
            r.endpoints
                .as_ref()
                .is_some_and(|e| e.source == s && e.target == t)
        })
        .find(|r| !drawn.contains(&r.id))
        .map(|r| r.id.clone());
    let mut commands = vec![];
    let (relationship, created) = match existing {
        Some(id) => (id, false),
        None => {
            let r = Concept::relationship(relation.clone(), s, t);
            let id = r.id.clone();
            commands.push(Command::Create(Box::new(r)));
            (id, true)
        }
    };
    let (mut draw, line) = draw_line(
        model,
        actor,
        view,
        source_shape,
        target_shape,
        &relationship,
    )?;
    commands.append(&mut draw);
    Ok(Connected {
        commands,
        relationship,
        line,
        created,
    })
}

/// Draw an existing relationship between two shapes on a view.
pub fn draw_line(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    source_shape: &ObjectId,
    target_shape: &ObjectId,
    relationship: &ObjectId,
) -> Result<(Vec<Command>, ObjectId), EditError> {
    let mut v = model.view(actor, view)?.clone();
    let id = put_line(&mut v, source_shape, target_shape, relationship)?;
    Ok((vec![Command::ReplaceView(Box::new(v))], id))
}

/// Put a line showing `relationship` between two shapes on a view being
/// built. The relationship itself is not checked here.
pub fn put_line(
    v: &mut View,
    source_shape: &ObjectId,
    target_shape: &ObjectId,
    relationship: &ObjectId,
) -> Result<ObjectId, EditError> {
    if !v.objects().iter().any(|o| &o.id == target_shape) {
        return Err(EditError::NotOnView(target_shape.clone()));
    }
    let line = ViewConnection {
        id: ObjectId::new(),
        ty: line_type(),
        name: String::new(),
        source: source_shape.clone(),
        target: target_shape.clone(),
        relationship: Some(relationship.clone()),
        bendpoints: vec![],
        style: BTreeMap::new(),
        texts: BTreeMap::new(),
        properties: vec![],
        features: vec![],
        connections: vec![],
    };
    let id = line.id.clone();
    find_mut(&mut v.children, source_shape)
        .ok_or_else(|| EditError::NotOnView(source_shape.clone()))?
        .connections
        .push(line);
    spread_lines(v, source_shape, target_shape);
    Ok(id)
}

/// Two or more lines between the same two shapes bow apart, so their
/// lines and labels do not lie on top of each other. Lines between shapes
/// nested inside those two count as well (a flow between two layers and a
/// lineage line between tables inside them run the same way). A single
/// line is left as drawn.
pub fn spread_lines(v: &mut View, a: &ObjectId, b: &ObjectId) {
    fn parents(objs: &[ViewObject], up: Option<&ObjectId>, out: &mut Vec<(ObjectId, ObjectId)>) {
        for o in objs {
            if let Some(p) = up {
                out.push((o.id.clone(), p.clone()));
            }
            parents(&o.children, Some(&o.id), out);
        }
    }
    let mut up = vec![];
    parents(&v.children, None, &mut up);
    let top = |s: &ObjectId| -> ObjectId {
        let mut at = s.clone();
        while let Some((_, p)) = up.iter().find(|(c, _)| *c == at) {
            at = p.clone();
        }
        at
    };
    let (ta, tb) = (top(a), top(b));
    let centre =
        |v: &View, s: &ObjectId| shape_rect(v, s).map(|(p, w, h)| (p.x + w / 2.0, p.y + h / 2.0));
    let (Some(pa), Some(pb)) = (centre(v, &ta), centre(v, &tb)) else {
        return;
    };
    let same_pair = |s: &ObjectId, t: &ObjectId| {
        if ta == tb {
            (s == a && t == b) || (s == b && t == a)
        } else {
            let (x, y) = (top(s), top(t));
            (x == ta && y == tb) || (x == tb && y == ta)
        }
    };
    let lines: Vec<(ObjectId, ObjectId, ObjectId)> = v
        .connections()
        .into_iter()
        .filter(|l| same_pair(&l.source, &l.target))
        .map(|l| (l.id.clone(), l.source.clone(), l.target.clone()))
        .collect();
    if lines.len() < 2 {
        return;
    }
    const APART: f64 = 36.0;
    let (dx, dy) = (pb.0 - pa.0, pb.1 - pa.1);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let (nx, ny) = (-dy / len, dx / len);
    let mid = ((pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0);
    let n = lines.len() as f64;
    for (k, (id, src, tgt)) in lines.iter().enumerate() {
        let off = (k as f64 - (n - 1.0) / 2.0) * APART;
        let at = (mid.0 + nx * off, mid.1 + ny * off);
        let (Some(s), Some(t)) = (centre(v, src), centre(v, tgt)) else {
            continue;
        };
        for owner in [src, tgt] {
            let Some(o) = find_mut(&mut v.children, owner) else {
                continue;
            };
            let Some(l) = o.connections.iter_mut().find(|l| &l.id == id) else {
                continue;
            };
            l.bendpoints = if off.abs() < 1.0 {
                vec![]
            } else {
                vec![motif_model::view::Bendpoint {
                    start_x: Some((at.0 - s.0).round() as i32),
                    start_y: Some((at.1 - s.1).round() as i32),
                    end_x: Some((at.0 - t.0).round() as i32),
                    end_y: Some((at.1 - t.1).round() as i32),
                }]
            };
        }
    }
}

/// Bow apart every group of lines that run between the same two shapes
/// (or shapes nested in them), after a layout has moved the shapes.
pub fn spread_all(v: &mut View) {
    let mut pairs: Vec<(ObjectId, ObjectId)> = vec![];
    for l in v.connections() {
        let p = (l.source.clone(), l.target.clone());
        if !pairs.contains(&p) && !pairs.contains(&(p.1.clone(), p.0.clone())) {
            pairs.push(p);
        }
    }
    for (a, b) in pairs {
        spread_lines(v, &a, &b);
    }
}

/// Move shapes by (dx, dy). Shapes inside a moved shape move with it, so
/// only the outermost of the given shapes are shifted.
pub fn move_shapes(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    shapes: &[ObjectId],
    dx: f64,
    dy: f64,
) -> Result<Vec<Command>, EditError> {
    let mut v = model.view(actor, view)?.clone();
    let wanted: HashSet<&ObjectId> = shapes.iter().collect();
    fn shift(objs: &mut [ViewObject], wanted: &HashSet<&ObjectId>, dx: i32, dy: i32) -> usize {
        let mut n = 0;
        for o in objs {
            if wanted.contains(&o.id) {
                let b = o.bounds.get_or_insert_with(Bounds::default);
                b.x = Some(b.x.unwrap_or(0) + dx);
                b.y = Some(b.y.unwrap_or(0) + dy);
                n += 1;
            } else {
                n += shift(&mut o.children, wanted, dx, dy);
            }
        }
        n
    }
    let moved = shift(
        &mut v.children,
        &wanted,
        dx.round() as i32,
        dy.round() as i32,
    );
    if moved == 0 {
        return match shapes.first() {
            Some(id) => Err(EditError::NotOnView(id.clone())),
            None => Ok(vec![]),
        };
    }
    Ok(vec![Command::ReplaceView(Box::new(v))])
}

/// Move shapes by (dx, dy) and put them inside `into` (another shape) or
/// on the view itself (`None`), keeping where they are drawn. Shapes inside
/// a moved shape go with it. A shape can't go inside itself or what it
/// holds.
pub fn move_into(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    shapes: &[ObjectId],
    dx: f64,
    dy: f64,
    into: Option<&ObjectId>,
) -> Result<Vec<Command>, EditError> {
    let mut v = model.view(actor, view)?.clone();
    // Only the outermost of the given shapes move; the rest go with them.
    let outermost: Vec<ObjectId> = shapes
        .iter()
        .filter(|s| {
            !shapes
                .iter()
                .any(|o| o != *s && holds_deep(&v.children, o, s))
        })
        .cloned()
        .collect();
    if let Some(target) = into {
        if !v.objects().iter().any(|o| &o.id == target) {
            return Err(EditError::NotOnView(target.clone()));
        }
        if outermost
            .iter()
            .any(|s| s == target || holds_deep(&v.children, s, target))
        {
            return Err(EditError::Invalid(
                "a shape can't go inside itself or a shape it holds".into(),
            ));
        }
    }
    let mut moved = vec![];
    for s in &outermost {
        let at = origin_of(&v, s).ok_or_else(|| EditError::NotOnView(s.clone()))?;
        let o = take(&mut v.children, s).ok_or_else(|| EditError::NotOnView(s.clone()))?;
        moved.push((o, at));
    }
    let base = match into {
        Some(t) => origin_of(&v, t).ok_or_else(|| EditError::NotOnView(t.clone()))?,
        None => Point { x: 0.0, y: 0.0 },
    };
    for (mut o, at) in moved {
        let b = o.bounds.get_or_insert_with(Bounds::default);
        b.x = Some((at.x + dx - base.x).round() as i32);
        b.y = Some((at.y + dy - base.y).round() as i32);
        match into {
            Some(t) => find_mut(&mut v.children, t)
                .expect("checked above")
                .children
                .push(o),
            None => v.children.push(o),
        }
    }
    Ok(vec![Command::ReplaceView(Box::new(v))])
}

/// The shape directly holding `shape`, or `None` at the top of the view.
pub fn parent_of(v: &View, shape: &ObjectId) -> Option<ObjectId> {
    fn walk(objs: &[ViewObject], id: &ObjectId) -> Option<ObjectId> {
        for o in objs {
            if o.children.iter().any(|c| &c.id == id) {
                return Some(o.id.clone());
            }
            if let Some(p) = walk(&o.children, id) {
                return Some(p);
            }
        }
        None
    }
    walk(&v.children, shape)
}

/// Whether `outer` holds `inner`, at any depth.
fn holds_deep(objs: &[ViewObject], outer: &ObjectId, inner: &ObjectId) -> bool {
    fn inside(objs: &[ViewObject], id: &ObjectId) -> bool {
        objs.iter().any(|o| &o.id == id || inside(&o.children, id))
    }
    objs.iter().any(|o| {
        (&o.id == outer && inside(&o.children, inner)) || holds_deep(&o.children, outer, inner)
    })
}

fn take(objs: &mut Vec<ViewObject>, id: &ObjectId) -> Option<ViewObject> {
    if let Some(i) = objs.iter().position(|o| &o.id == id) {
        return Some(objs.remove(i));
    }
    objs.iter_mut().find_map(|o| take(&mut o.children, id))
}

/// How to line shapes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Centre,
    Right,
    Top,
    Middle,
    Bottom,
    /// Equal gaps across, keeping the outermost two where they are.
    SpreadAcross,
    /// Equal gaps down, keeping the outermost two where they are.
    SpreadDown,
}

impl Align {
    pub const ALL: [Align; 8] = [
        Align::Left,
        Align::Centre,
        Align::Right,
        Align::Top,
        Align::Middle,
        Align::Bottom,
        Align::SpreadAcross,
        Align::SpreadDown,
    ];
}

/// Line shapes up, or spread them evenly. Shapes with different parents
/// line up on the view as a whole. Fewer than two shapes (three to
/// spread) change nothing.
pub fn align(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    shapes: &[ObjectId],
    how: Align,
) -> Result<Vec<Command>, EditError> {
    let mut v = model.view(actor, view)?.clone();
    type Placed = (ObjectId, f64, f64, f64, f64);
    let mut rects: Vec<Placed> = vec![];
    for id in shapes {
        let (at, w, h) = shape_rect(&v, id).ok_or_else(|| EditError::NotOnView(id.clone()))?;
        rects.push((id.clone(), at.x, at.y, w, h));
    }
    let spread = matches!(how, Align::SpreadAcross | Align::SpreadDown);
    if rects.len() < 2 || (spread && rects.len() < 3) {
        return Ok(vec![]);
    }
    let min = |f: &dyn Fn(&Placed) -> f64| rects.iter().map(f).fold(f64::INFINITY, f64::min);
    let max = |f: &dyn Fn(&Placed) -> f64| rects.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let mut moves: Vec<(ObjectId, f64, f64)> = vec![];
    match how {
        Align::Left => {
            let x = min(&|r| r.1);
            moves = rects.iter().map(|r| (r.0.clone(), x - r.1, 0.0)).collect();
        }
        Align::Right => {
            let x = max(&|r| r.1 + r.3);
            moves = rects
                .iter()
                .map(|r| (r.0.clone(), x - (r.1 + r.3), 0.0))
                .collect();
        }
        Align::Centre => {
            let c = (min(&|r| r.1) + max(&|r| r.1 + r.3)) / 2.0;
            moves = rects
                .iter()
                .map(|r| (r.0.clone(), c - (r.1 + r.3 / 2.0), 0.0))
                .collect();
        }
        Align::Top => {
            let y = min(&|r| r.2);
            moves = rects.iter().map(|r| (r.0.clone(), 0.0, y - r.2)).collect();
        }
        Align::Bottom => {
            let y = max(&|r| r.2 + r.4);
            moves = rects
                .iter()
                .map(|r| (r.0.clone(), 0.0, y - (r.2 + r.4)))
                .collect();
        }
        Align::Middle => {
            let c = (min(&|r| r.2) + max(&|r| r.2 + r.4)) / 2.0;
            moves = rects
                .iter()
                .map(|r| (r.0.clone(), 0.0, c - (r.2 + r.4 / 2.0)))
                .collect();
        }
        Align::SpreadAcross | Align::SpreadDown => {
            let across = how == Align::SpreadAcross;
            let mut sorted = rects.clone();
            sorted.sort_by(|a, b| {
                let (ka, kb) = if across { (a.1, b.1) } else { (a.2, b.2) };
                ka.total_cmp(&kb)
            });
            let size = |r: &Placed| if across { r.3 } else { r.4 };
            let pos = |r: &Placed| if across { r.1 } else { r.2 };
            let first = pos(&sorted[0]);
            let last = sorted.last().expect("three or more");
            let end = pos(last) + size(last);
            let used: f64 = sorted.iter().map(size).sum();
            let gap = (end - first - used) / (sorted.len() - 1) as f64;
            let mut at = first;
            for r in &sorted {
                let d = at - pos(r);
                moves.push(if across {
                    (r.0.clone(), d, 0.0)
                } else {
                    (r.0.clone(), 0.0, d)
                });
                at += size(r) + gap;
            }
        }
    }
    for (id, dx, dy) in moves {
        let (dx, dy) = (dx.round() as i32, dy.round() as i32);
        if dx == 0 && dy == 0 {
            continue;
        }
        let o = find_mut(&mut v.children, &id).ok_or_else(|| EditError::NotOnView(id.clone()))?;
        let b = o.bounds.get_or_insert_with(Bounds::default);
        b.x = Some(b.x.unwrap_or(0) + dx);
        b.y = Some(b.y.unwrap_or(0) + dy);
    }
    Ok(vec![Command::ReplaceView(Box::new(v))])
}

/// The shapes on a view that show the same type of thing as `shape`:
/// elements of one type, or notes, or groups.
pub fn similar_shapes(v: &View, shape: &ObjectId, model: &Model, actor: &Actor) -> Vec<ObjectId> {
    let objs = v.objects();
    let kind = |o: &ViewObject| -> Option<String> {
        match &o.concept {
            Some(c) => model.get(actor, c).ok().map(|c| c.ty.as_str().to_string()),
            None => Some(format!("notation:{}", o.ty.as_str())),
        }
    };
    let Some(want) = objs.iter().find(|o| &o.id == shape).and_then(|o| kind(o)) else {
        return vec![];
    };
    objs.iter()
        .filter(|o| kind(o).as_deref() == Some(want.as_str()))
        .map(|o| o.id.clone())
        .collect()
}

/// Set a shape's position (view coordinates) and size.
pub fn set_bounds(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    shape: &ObjectId,
    at: Point,
    width: f64,
    height: f64,
) -> Result<Vec<Command>, EditError> {
    let mut v = model.view(actor, view)?.clone();
    let parent_origin =
        parent_origin_of(&v, shape).ok_or_else(|| EditError::NotOnView(shape.clone()))?;
    let o = find_mut(&mut v.children, shape).ok_or_else(|| EditError::NotOnView(shape.clone()))?;
    o.bounds = Some(Bounds {
        x: Some((at.x - parent_origin.x).round() as i32),
        y: Some((at.y - parent_origin.y).round() as i32),
        width: Some(width.round().max(10.0) as i32),
        height: Some(height.round().max(10.0) as i32),
    });
    Ok(vec![Command::ReplaceView(Box::new(v))])
}

/// Take shapes and lines off a view, leaving the model unchanged. A
/// removed shape takes what it contains and the lines at it.
pub fn remove_from_view(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    ids: &[ObjectId],
) -> Result<Vec<Command>, EditError> {
    let mut v = model.view(actor, view)?.clone();
    remove_shapes(&mut v, ids);
    Ok(vec![Command::ReplaceView(Box::new(v))])
}

/// Take shapes and lines off a view in hand (see [`remove_from_view`]).
pub fn remove_shapes(v: &mut View, ids: &[ObjectId]) {
    let gone: HashSet<ObjectId> = ids.iter().cloned().collect();
    fn retain(objs: &mut Vec<ViewObject>, gone: &HashSet<ObjectId>) {
        objs.retain(|o| !gone.contains(&o.id));
        for o in objs.iter_mut() {
            retain_lines(&mut o.connections, gone);
            retain(&mut o.children, gone);
        }
    }
    fn retain_lines(lines: &mut Vec<ViewConnection>, gone: &HashSet<ObjectId>) {
        lines.retain(|l| !gone.contains(&l.id));
        for l in lines.iter_mut() {
            retain_lines(&mut l.connections, gone);
        }
    }
    retain(&mut v.children, &gone);
    // Then lines whose ends went with a removed shape.
    v.strip(&HashSet::new());
}

/// Delete elements and relationships from the model. Their relationships
/// and every shape and line showing them, on every view, go too.
pub fn delete_from_model(concepts: &[ObjectId]) -> Vec<Command> {
    concepts
        .iter()
        .map(|id| Command::Delete { id: id.clone() })
        .collect()
}

/// Make a new, empty ArchiMate view.
pub fn new_view(name: &str, viewpoint: Option<&str>) -> (Command, ObjectId) {
    let mut v = View::new(
        ObjectId::new(),
        motif_archimate::t("ArchimateDiagramModel"),
        name,
    );
    v.viewpoint = viewpoint.map(str::to_string);
    let id = v.id.clone();
    (Command::CreateView(Box::new(v)), id)
}

/// A shape's top-left corner and size in view coordinates.
pub fn shape_rect(v: &View, shape: &ObjectId) -> Option<(Point, f64, f64)> {
    let origin = origin_of(v, shape)?;
    let o = v.objects().into_iter().find(|o| &o.id == shape)?;
    let b = o.bounds.clone().unwrap_or_default();
    Some((
        origin,
        b.width.filter(|w| *w > 0).unwrap_or(DEFAULT_SIZE.0) as f64,
        b.height.filter(|h| *h > 0).unwrap_or(DEFAULT_SIZE.1) as f64,
    ))
}

/// A shape's top-left corner in view coordinates.
fn origin_of(v: &View, shape: &ObjectId) -> Option<Point> {
    fn walk(objs: &[ViewObject], id: &ObjectId, base: Point) -> Option<Point> {
        for o in objs {
            let b = o.bounds.clone().unwrap_or_default();
            let here = Point {
                x: base.x + b.x.unwrap_or(0) as f64,
                y: base.y + b.y.unwrap_or(0) as f64,
            };
            if &o.id == id {
                return Some(here);
            }
            if let Some(p) = walk(&o.children, id, here) {
                return Some(p);
            }
        }
        None
    }
    walk(&v.children, shape, Point { x: 0.0, y: 0.0 })
}

/// The top-left corner of the shape containing `shape` (the view's origin
/// for a top-level shape).
fn parent_origin_of(v: &View, shape: &ObjectId) -> Option<Point> {
    fn walk(objs: &[ViewObject], id: &ObjectId, base: Point) -> Option<Point> {
        for o in objs {
            if &o.id == id {
                return Some(base);
            }
            let b = o.bounds.clone().unwrap_or_default();
            let here = Point {
                x: base.x + b.x.unwrap_or(0) as f64,
                y: base.y + b.y.unwrap_or(0) as f64,
            };
            if let Some(p) = walk(&o.children, id, here) {
                return Some(p);
            }
        }
        None
    }
    walk(&v.children, shape, Point { x: 0.0, y: 0.0 })
}

fn find_mut<'a>(objs: &'a mut [ViewObject], id: &ObjectId) -> Option<&'a mut ViewObject> {
    for o in objs {
        if &o.id == id {
            return Some(o);
        }
        if let Some(found) = find_mut(&mut o.children, id) {
            return Some(found);
        }
    }
    None
}
