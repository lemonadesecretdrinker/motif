//! Contain rather than connect. A line saying one element is made of,
//! groups or is assigned to another can be drawn as the one inside the
//! other instead, so a busy view loses the line and gains a picture of who
//! holds what. Only relationships already in the model become nesting (so
//! nesting always means something, as in Archi), the line stays on the
//! view for Archi and is hidden while the child sits inside, and the view
//! is one undo step away from how it was.
//!
//! A child goes into a parent only when that parent is its one holder on
//! the view, and only when it has at most one other line (moving a shape
//! with many lines would stretch them across the view); the rest stay as
//! they are. Children line up in a grid inside their parent, the
//! parent grows to hold them, and shapes beside and below move along to
//! make room. Plain groups left empty are taken away.

use crate::EditError;
use motif_model::security::Actor;
use motif_model::view::{Bounds, View, ViewObject};
use motif_model::{Command, Model, ObjectId};
use std::collections::{HashMap, HashSet};

/// The relationships drawn as nesting, best first. Each reads as "the
/// source holds the target".
pub const CONTAIN_TYPES: [&str; 3] = [
    "CompositionRelationship",
    "AggregationRelationship",
    "AssignmentRelationship",
];

/// Padding inside a parent; room for its name at the top; space between
/// children.
const PAD: i32 = 12;
const TITLE: i32 = 28;
const GAP: i32 = 12;
/// A parent's children go in rows of at most this many.
const COLUMNS: usize = 3;

/// One line drawn as nesting instead.
#[derive(Clone, Debug, PartialEq)]
pub struct Contained {
    pub parent: ObjectId,
    pub child: ObjectId,
    pub relationship: ObjectId,
    pub parent_shape: ObjectId,
    pub child_shape: ObjectId,
}

/// What [`contain`] would do: the nesting it makes and the commands.
#[derive(Debug, Default)]
pub struct Plan {
    pub nested: Vec<Contained>,
    /// Plain groups emptied and taken away.
    pub emptied: usize,
    pub commands: Vec<Command>,
}

/// The lines on a view that could be drawn as nesting, one parent per
/// child.
pub fn candidates(model: &Model, actor: &Actor, v: &View) -> Vec<Contained> {
    let types: Vec<_> = CONTAIN_TYPES
        .iter()
        .map(|t| motif_archimate::t(t))
        .collect();
    let shapes: HashMap<&ObjectId, &ViewObject> =
        v.objects().into_iter().map(|o| (&o.id, o)).collect();
    let element = |shape: &ObjectId| {
        let o = shapes.get(shape)?;
        let c = model.get(actor, o.concept.as_ref()?).ok()?;
        (c.endpoints.is_none() && c.ty.local_name() != "Junction").then(|| c.id.clone())
    };
    let mut found: Vec<(usize, Contained)> = vec![];
    for l in v.connections() {
        let Some(rid) = &l.relationship else { continue };
        let Ok(r) = model.get(actor, rid) else {
            continue;
        };
        let Some(rank) = types.iter().position(|t| t == &r.ty) else {
            continue;
        };
        let (Some(p), Some(c)) = (element(&l.source), element(&l.target)) else {
            continue;
        };
        if l.source == l.target || holds(&v.children, &l.target, &l.source) {
            continue;
        }
        // Already inside an element: that nesting already means something
        // (it may be this very relationship), so it stays where it is.
        let held_by_element = parent_of(&v.children, &l.target)
            .and_then(|p| shapes.get(&p).and_then(|o| o.concept.clone()))
            .is_some();
        if held_by_element {
            continue;
        }
        found.push((
            rank,
            Contained {
                parent: p,
                child: c,
                relationship: rid.clone(),
                parent_shape: l.source.clone(),
                child_shape: l.target.clone(),
            },
        ));
    }
    // A child with two holders on the view (say, a role in two
    // collaborations) belongs to neither more than the other: it stays out,
    // with its lines.
    let mut holders: HashMap<ObjectId, HashSet<ObjectId>> = HashMap::new();
    for (_, c) in &found {
        holders
            .entry(c.child_shape.clone())
            .or_default()
            .insert(c.parent_shape.clone());
    }
    found.retain(|(_, c)| holders[&c.child_shape].len() == 1);
    // Moving a shape with lines elsewhere would stretch those lines across
    // the view: only shapes with at most one other line move.
    let lines = v.connections();
    found.retain(|(_, c)| {
        let mut inside: HashSet<&ObjectId> = HashSet::new();
        if let Some(o) = shapes.get(&c.child_shape) {
            fn all<'a>(o: &'a ViewObject, out: &mut HashSet<&'a ObjectId>) {
                out.insert(&o.id);
                for k in &o.children {
                    all(k, out);
                }
            }
            all(o, &mut inside);
        }
        let others = lines
            .iter()
            .filter(|l| l.relationship.as_ref() != Some(&c.relationship))
            .filter(|l| inside.contains(&l.source) != inside.contains(&l.target))
            .count();
        others <= 1
    });
    found.sort_by_key(|f| f.0);
    // One parent per child, and no loops.
    let mut chosen: Vec<Contained> = vec![];
    let mut parent_of_child: HashMap<ObjectId, ObjectId> = HashMap::new();
    for (_, c) in found {
        if parent_of_child.contains_key(&c.child_shape) {
            continue;
        }
        let mut up = Some(c.parent_shape.clone());
        let mut looped = false;
        while let Some(s) = up {
            if s == c.child_shape {
                looped = true;
                break;
            }
            up = parent_of_child.get(&s).cloned();
        }
        if looped {
            continue;
        }
        parent_of_child.insert(c.child_shape.clone(), c.parent_shape.clone());
        chosen.push(c);
    }
    chosen
}

/// Draw the given lines as nesting (see [`candidates`]).
pub fn contain(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    chosen: Vec<Contained>,
) -> Result<Plan, EditError> {
    let mut v = model.view(actor, view)?.clone();
    if chosen.is_empty() {
        return Ok(Plan::default());
    }
    let mut before: HashMap<ObjectId, Box4> = HashMap::new();
    boxes(&v.children, &mut before);
    let before_groups: HashSet<ObjectId> = v
        .objects()
        .into_iter()
        .filter(|o| o.concept.is_none() && !o.children.is_empty())
        .map(|o| o.id.clone())
        .collect();
    let kids: HashMap<ObjectId, Vec<ObjectId>> = chosen.iter().fold(HashMap::new(), |mut m, c| {
        m.entry(c.parent_shape.clone())
            .or_default()
            .push(c.child_shape.clone());
        m
    });
    // Children keep their reading order: top to bottom, left to right.
    let at = |v: &View, s: &ObjectId| absolute(&v.children, s).unwrap_or((0, 0));
    let mut moving: Vec<(ObjectId, Vec<ObjectId>)> = kids.into_iter().collect();
    // Deepest parents first, so a child that is a parent too is full when
    // it moves.
    let depth = |s: &ObjectId| {
        let mut d = 0;
        let mut up = s.clone();
        while let Some(p) = chosen.iter().find(|c| c.child_shape == up) {
            d += 1;
            up = p.parent_shape.clone();
        }
        d
    };
    moving.sort_by_key(|(p, _)| std::cmp::Reverse(depth(p)));
    for (parent, mut children) in moving {
        children.sort_by_key(|c| {
            let (x, y) = at(&v, c);
            (y, x)
        });
        let taken: Vec<ViewObject> = children
            .iter()
            .filter_map(|c| take(&mut v.children, c))
            .collect();
        let p = find_mut(&mut v.children, &parent)
            .ok_or_else(|| EditError::NotOnView(parent.clone()))?;
        let pb = p.bounds.clone().unwrap_or_default();
        let (pw, ph) = (size(pb.width, 120), size(pb.height, 55));
        // Below what it already holds.
        let mut top = TITLE;
        for c in &p.children {
            let b = c.bounds.clone().unwrap_or_default();
            top = top.max(b.y.unwrap_or(0) + size(b.height, 55) + GAP);
        }
        let cols = COLUMNS.min(taken.len()).max(1);
        let col_w = taken
            .iter()
            .map(|o| size(o.bounds.as_ref().and_then(|b| b.width), 120))
            .max()
            .unwrap_or(120);
        let (mut right, mut bottom) = (pw, ph);
        let mut row_h = 0;
        let mut y = top;
        for (i, mut o) in taken.into_iter().enumerate() {
            let col = i % cols;
            if col == 0 && i > 0 {
                y += row_h + GAP;
                row_h = 0;
            }
            let b = o.bounds.get_or_insert_with(Bounds::default);
            let (w, h) = (size(b.width, 120), size(b.height, 55));
            let x = PAD + col as i32 * (col_w + GAP);
            b.x = Some(x);
            b.y = Some(y);
            b.width = Some(w);
            b.height = Some(h);
            row_h = row_h.max(h);
            right = right.max(x + w + PAD);
            bottom = bottom.max(y + h + PAD);
            p.children.push(o);
        }
        let b = p.bounds.get_or_insert_with(Bounds::default);
        b.width = Some(right);
        b.height = Some(bottom);
    }
    // Plain groups this emptied go.
    let mut emptied = 0;
    drop_empty(&mut v.children, &before_groups, &mut emptied);
    settle(&mut v.children, &before);
    Ok(Plan {
        nested: chosen,
        emptied,
        commands: vec![Command::ReplaceView(Box::new(v))],
    })
}

fn size(v: Option<i32>, d: i32) -> i32 {
    v.filter(|v| *v > 0).unwrap_or(d)
}

fn drop_empty(objs: &mut Vec<ViewObject>, were_full: &HashSet<ObjectId>, n: &mut usize) {
    for o in objs.iter_mut() {
        drop_empty(&mut o.children, were_full, n);
    }
    let gone: Vec<Box4> = objs
        .iter()
        .filter(|o| {
            o.concept.is_none()
                && o.ty.local_name() == "Group"
                && o.children.is_empty()
                && o.connections.is_empty()
                && were_full.contains(&o.id)
        })
        .map(rect_of)
        .collect();
    if gone.is_empty() {
        return;
    }
    let before = objs.len();
    objs.retain(|o| {
        !(o.concept.is_none()
            && o.ty.local_name() == "Group"
            && o.children.is_empty()
            && o.connections.is_empty()
            && were_full.contains(&o.id))
    });
    *n += before - objs.len();
    // Close the gap a group leaves when nothing else shares its rows.
    for (_, gy, _, gh) in gone {
        let band = (gy, gy + gh + GAP as f64);
        let shares = objs
            .iter()
            .map(rect_of)
            .any(|(_, y, _, h)| y < band.1 && y + h > band.0);
        if shares {
            continue;
        }
        for o in objs.iter_mut() {
            let (_, y, _, _) = rect_of(o);
            if y >= band.1 - 1.0 {
                let b = o.bounds.get_or_insert_with(Bounds::default);
                b.y = Some((y - (band.1 - band.0)).round() as i32);
            }
        }
    }
}

type Box4 = (f64, f64, f64, f64);

fn rect_of(o: &ViewObject) -> Box4 {
    let b = o.bounds.clone().unwrap_or_default();
    (
        b.x.unwrap_or(0) as f64,
        b.y.unwrap_or(0) as f64,
        size(b.width, 120) as f64,
        size(b.height, 55) as f64,
    )
}

/// Every shape's box before the change, relative to its parent.
fn boxes(objs: &[ViewObject], out: &mut HashMap<ObjectId, Box4>) {
    for o in objs {
        out.insert(o.id.clone(), rect_of(o));
        boxes(&o.children, out);
    }
}

/// Holders grow to hold what is in them, and shapes beside and below a
/// shape that grew move along to make room, at every level. Room is made
/// at the gap between columns (or rows), for everything past it, so
/// columns and rows stay lined up.
fn settle(objs: &mut [ViewObject], before: &HashMap<ObjectId, Box4>) {
    for o in objs.iter_mut() {
        settle(&mut o.children, before);
        if o.children.is_empty() {
            continue;
        }
        let (_, _, w, h) = rect_of(o);
        let (mut nw, mut nh) = (w, h);
        for c in &o.children {
            let (x, y, cw, ch) = rect_of(c);
            nw = nw.max(x + cw + PAD as f64);
            nh = nh.max(y + ch + PAD as f64);
        }
        let b = o.bounds.get_or_insert_with(Bounds::default);
        b.width = Some(nw.round() as i32);
        b.height = Some(nh.round() as i32);
    }
    let n = objs.len();
    // (where it was, where it is now)
    let was: Vec<Box4> = objs
        .iter()
        .map(|o| {
            let now = rect_of(o);
            before
                .get(&o.id)
                .map(|b| (now.0, now.1, b.2, b.3))
                .unwrap_or(now)
        })
        .collect();
    let mut now: Vec<Box4> = objs.iter().map(rect_of).collect();
    let gap = GAP as f64;
    let dx = room(
        n,
        |i| was[i].0,
        |a, b| {
            let (ra, rb) = (was[a], was[b]);
            let (ea, eb) = (now[a], now[b]);
            let beside = ra.0 + ra.2 <= rb.0 + 1.0;
            let row = ea.1 < eb.1 + eb.3 && eb.1 < ea.1 + ea.3;
            (beside && row).then_some(ea.0 + ea.2 + gap - eb.0)
        },
    );
    for (i, d) in dx.iter().enumerate() {
        now[i].0 += d;
    }
    let dy = room(
        n,
        |i| was[i].1,
        |a, b| {
            let (ra, rb) = (was[a], was[b]);
            let (ea, eb) = (now[a], now[b]);
            let below = ra.1 + ra.3 <= rb.1 + 1.0;
            let column = ea.0 < eb.0 + eb.2 && eb.0 < ea.0 + ea.2;
            (below && column).then_some(ea.1 + ea.3 + gap - eb.1)
        },
    );
    for (i, d) in dy.iter().enumerate() {
        now[i].1 += d;
    }
    for (o, r) in objs.iter_mut().zip(now) {
        let b = o.bounds.get_or_insert_with(Bounds::default);
        b.x = Some(r.0.round() as i32);
        b.y = Some(r.1.round() as i32);
    }
}

/// How far each shape moves along one axis. `at(i)` is where shape `i`
/// starts; `need(a, b)` is how much further `b` must be from `a`. Room is
/// made at `b`'s start, for every shape from there on, and shared where
/// gaps line up.
fn room(
    n: usize,
    at: impl Fn(usize) -> f64,
    need: impl Fn(usize, usize) -> Option<f64>,
) -> Vec<f64> {
    let mut pairs: Vec<(usize, usize, f64)> = vec![];
    for a in 0..n {
        for b in 0..n {
            if a != b {
                if let Some(d) = need(a, b).filter(|d| *d > 0.0) {
                    pairs.push((a, b, d));
                }
            }
        }
    }
    pairs.sort_by(|x, y| at(x.1).total_cmp(&at(y.1)));
    let mut breaks: Vec<(f64, f64)> = vec![];
    for (a, b, d) in pairs {
        let (lo, hi) = (at(a), at(b));
        let have: f64 = breaks
            .iter()
            .filter(|(p, _)| *p > lo && *p <= hi)
            .map(|(_, e)| e)
            .sum();
        if d <= have {
            continue;
        }
        let more = d - have;
        match breaks.iter_mut().find(|(p, _)| (*p - hi).abs() < 2.0) {
            Some(bk) => bk.1 += more,
            None => breaks.push((hi, more)),
        }
    }
    (0..n)
        .map(|i| {
            breaks
                .iter()
                .filter(|(p, _)| *p <= at(i) + 1.0)
                .map(|(_, e)| e)
                .sum()
        })
        .collect()
}

fn absolute(objs: &[ViewObject], id: &ObjectId) -> Option<(i32, i32)> {
    for o in objs {
        let b = o.bounds.clone().unwrap_or_default();
        let (x, y) = (b.x.unwrap_or(0), b.y.unwrap_or(0));
        if &o.id == id {
            return Some((x, y));
        }
        if let Some((cx, cy)) = absolute(&o.children, id) {
            return Some((x + cx, y + cy));
        }
    }
    None
}

fn parent_of(objs: &[ViewObject], id: &ObjectId) -> Option<ObjectId> {
    for o in objs {
        if o.children.iter().any(|c| &c.id == id) {
            return Some(o.id.clone());
        }
        if let Some(p) = parent_of(&o.children, id) {
            return Some(p);
        }
    }
    None
}

/// Whether `outer` holds `inner`, at any depth.
fn holds(objs: &[ViewObject], outer: &ObjectId, inner: &ObjectId) -> bool {
    fn inside(objs: &[ViewObject], id: &ObjectId) -> bool {
        objs.iter().any(|o| &o.id == id || inside(&o.children, id))
    }
    objs.iter()
        .any(|o| (&o.id == outer && inside(&o.children, inner)) || holds(&o.children, outer, inner))
}

fn take(objs: &mut Vec<ViewObject>, id: &ObjectId) -> Option<ViewObject> {
    if let Some(i) = objs.iter().position(|o| &o.id == id) {
        return Some(objs.remove(i));
    }
    objs.iter_mut().find_map(|o| take(&mut o.children, id))
}

fn find_mut<'a>(objs: &'a mut [ViewObject], id: &ObjectId) -> Option<&'a mut ViewObject> {
    for o in objs {
        if &o.id == id {
            return Some(o);
        }
        if let Some(f) = find_mut(&mut o.children, id) {
            return Some(f);
        }
    }
    None
}
