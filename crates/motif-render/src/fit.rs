//! Room for every name.
//!
//! Views drawn in other tools often have boxes too small for their names,
//! and names under pictures run into their neighbours. Before a view is
//! drawn, each shape is given the size its name needs (wider first, then
//! taller; words never break), each shape holding others grows to hold
//! them, and the shapes beside and below move along to make room. Columns
//! and rows stay lined up: room is made at the gap between columns (or
//! rows), for everything past it.
//!
//! This changes how the view is drawn, not the model: the saved bounds stay
//! as they are, and connections follow their ends.

use crate::{picture_square, text_width, wrap, Point, Rect, DEFAULT_H, DEFAULT_W};
use motif_model::view::{PictureChoice, View, ViewObject};
use motif_model::{security::Actor, Model, ObjectId};
use std::collections::HashMap;

/// Size names are fitted at: the size the app and exports draw them at.
const SIZE: f64 = 12.0;
/// Padding inside a box, each side.
const PAD: f64 = 7.0;
/// The column on the right of a box its type icon sits in, beside the name.
const ICON: f64 = 16.0;
/// Size titles of groups and holders are drawn at, a little bolder.
const TITLE: f64 = 13.0;
/// Space kept between shapes when making room.
const GAP: f64 = 12.0;
/// How far a box may widen before it grows taller instead.
const WIDEN: f64 = 1.6;
/// The width a name under a picture wraps at, at least.
pub(crate) const PICTURE_NAME_W: f64 = 96.0;

/// Each shape's box, relative to its parent as bounds are, after making
/// room for names.
pub(crate) fn fit(
    model: &Model,
    actor: &Actor,
    view: &View,
    texts: &HashMap<ObjectId, String>,
) -> HashMap<ObjectId, Rect> {
    let mut out = HashMap::new();
    level(model, actor, view, texts, &view.children, &mut out);
    out.into_iter().map(|(id, (r, _))| (id, r)).collect()
}

/// Text starting with this grows its box taller only (a C4 person, whose
/// head takes the top of the box).
pub(crate) const TALLER: char = '\u{1}';

/// The saved box of a shape, relative to its parent.
pub(crate) fn saved(o: &ViewObject) -> Rect {
    let b = o.bounds.clone().unwrap_or_default();
    let dim = |v: Option<i32>, d: f64| match v {
        Some(v) if v > 0 => v as f64,
        _ => d,
    };
    let junction = o.concept.is_some() && o.ty.local_name() == "Junction";
    let (dw, dh) = if junction {
        (15.0, 15.0)
    } else {
        (DEFAULT_W, DEFAULT_H)
    };
    Rect {
        x: b.x.unwrap_or(0) as f64,
        y: b.y.unwrap_or(0) as f64,
        w: dim(b.width, dw),
        h: dim(b.height, dh),
    }
}

/// Fit one level of shapes (and, first, what they hold). Returns nothing;
/// the boxes go into `out`.
fn level(
    model: &Model,
    actor: &Actor,
    view: &View,
    texts: &HashMap<ObjectId, String>,
    objs: &[ViewObject],
    out: &mut HashMap<ObjectId, (Rect, Rect)>,
) {
    // (saved box, fitted box, what it draws over), relative to the parent.
    let mut boxes: Vec<(Rect, Rect, Rect)> = Vec::with_capacity(objs.len());
    for o in objs {
        level(model, actor, view, texts, &o.children, out);
        let r = saved(o);
        let before = r;
        let concept = o.concept.as_ref().and_then(|id| model.get(actor, id).ok());
        let junction = concept.is_some_and(|c| c.ty.local_name() == "Junction");
        // A shape's text as drawn: its name, or more (C4 adds its kind).
        let text = texts
            .get(&o.id)
            .cloned()
            .unwrap_or_else(|| name(model, actor, o));
        let holds = !o.children.is_empty();
        let picture = concept.is_some()
            && view.shows_picture(o)
            && o.picture != Some(PictureChoice::Notation)
            && !o.children.iter().any(|c| c.concept.is_some());
        let (r, e) = if junction {
            (r, r)
        } else if holds {
            let r = holder(r, o, out, &text);
            (r, r)
        } else if picture {
            (r, picture_footprint(r, &text))
        } else if o.ty.local_name() == "Group" {
            let r = Rect {
                w: r.w.max(text_width(&text, TITLE) + 4.0 * PAD + 2.0),
                ..r
            };
            (r, r)
        } else {
            // C4 people: text under a head, so grow taller, not wider.
            let r = match text.strip_prefix(TALLER) {
                Some(t) => {
                    let w = r.w.max(words(t) + 2.0 * PAD + ICON);
                    Rect {
                        w,
                        h: r.h.max(needs(t, w)),
                        ..r
                    }
                }
                None => notation(r, &text),
            };
            (r, r)
        };
        boxes.push((before, r, e));
    }
    make_room(&mut boxes);
    for (o, (_, r, e)) in objs.iter().zip(boxes) {
        out.insert(o.id.clone(), (r, e));
    }
}

/// The text a shape shows.
fn name(model: &Model, actor: &Actor, o: &ViewObject) -> String {
    if let Some(c) = o.concept.as_ref().and_then(|id| model.get(actor, id).ok()) {
        return c.name.clone();
    }
    let text = o
        .texts
        .get("content")
        .cloned()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| o.name.clone());
    match (&o.view_ref, text.is_empty()) {
        (Some(r), true) => model
            .view(actor, r)
            .map(|v| v.name.clone())
            .unwrap_or_default(),
        _ => text,
    }
}

/// A box holding other shapes grows to hold them (as fitted), with its
/// title.
fn holder(
    r: Rect,
    o: &ViewObject,
    fitted: &mut HashMap<ObjectId, (Rect, Rect)>,
    text: &str,
) -> Rect {
    let mut w = r.w.max(text_width(text, TITLE) + 2.0 * PAD + ICON + 4.0);
    let mut h = r.h;
    // The title sits at the top left: what the box holds starts below it,
    // so no child ever covers its holder's name.
    let title = if text.trim().is_empty() {
        0.0
    } else {
        wrap(text, w - 2.0 * PAD - ICON, TITLE).len() as f64 * TITLE * 1.25 + PAD
    };
    let top = o
        .children
        .iter()
        .filter_map(|c| fitted.get(&c.id).map(|(_, e)| e.y))
        .fold(f64::INFINITY, f64::min);
    if top.is_finite() && top < title {
        let dy = title - top;
        for c in &o.children {
            if let Some((r, e)) = fitted.get_mut(&c.id) {
                r.y += dy;
                e.y += dy;
            }
        }
    }
    for c in &o.children {
        // What each draws over, names under pictures included.
        if let Some((_, cr)) = fitted.get(&c.id) {
            w = w.max(cr.x + cr.w + PAD);
            h = h.max(cr.y + cr.h + PAD);
        }
    }
    Rect { w, h, ..r }
}

/// A box in notation: wide enough for its longest word, then wider (up to
/// a point) or taller until the whole name fits beside its type icon, at
/// the size it is drawn.
pub(crate) fn notation(r: Rect, text: &str) -> Rect {
    if text.trim().is_empty() {
        return r;
    }
    let mut w = r.w.max(words(text) + 2.0 * PAD + ICON);
    let widest = (r.w * WIDEN).max(w);
    while needs(text, w) > r.h && w + 10.0 <= widest {
        w += 10.0;
    }
    Rect {
        w,
        h: r.h.max(needs(text, w)),
        ..r
    }
}

/// A box that keeps its width and grows taller (from its centre) until its
/// name fits, for layouts that place boxes by their centres, such as Lens.
pub fn taller(r: Rect, text: &str) -> Rect {
    if text.trim().is_empty() {
        return r;
    }
    let w = r.w.max(words(text) + 2.0 * PAD + ICON);
    let h = r.h.max(needs(text, w));
    Rect {
        x: r.x - (w - r.w) / 2.0,
        y: r.y - (h - r.h) / 2.0,
        w,
        h,
    }
}

/// The widest word of a name.
fn words(text: &str) -> f64 {
    text.split_whitespace()
        .map(|w| text_width(w, SIZE))
        .fold(0.0, f64::max)
}

/// The height a name needs in a box `w` wide.
fn needs(text: &str, w: f64) -> f64 {
    wrap(text, w - 2.0 * PAD - ICON, SIZE).len() as f64 * SIZE * 1.25 + 2.0 * PAD
}

/// What a picture and the name under it cover.
pub fn picture_footprint(r: Rect, text: &str) -> Rect {
    let sq = picture_square(r);
    if text.trim().is_empty() {
        return sq;
    }
    let lines = picture_name(r, text);
    let w = lines
        .iter()
        .map(|l| text_width(l, SIZE))
        .fold(0.0, f64::max);
    let c = sq.x + sq.w / 2.0;
    let x = (c - w / 2.0).min(sq.x);
    let right = (c + w / 2.0).max(sq.x + sq.w);
    Rect {
        x,
        y: sq.y,
        w: right - x,
        h: sq.h + 2.0 + lines.len() as f64 * SIZE * 1.25 + 2.0,
    }
}

/// The name under a picture, in lines: wrapped at the shape's width (or a
/// little wider), and never inside a word.
pub(crate) fn picture_name(r: Rect, text: &str) -> Vec<String> {
    let longest = text
        .split_whitespace()
        .map(|w| text_width(w, SIZE))
        .fold(0.0, f64::max);
    wrap(text, r.w.max(PICTURE_NAME_W).max(longest), SIZE)
}

/// Move shapes right, then down, so what each draws over keeps clear of its
/// neighbours. Shapes that already overlapped are left to it.
fn make_room(boxes: &mut [(Rect, Rect, Rect)]) {
    let n = boxes.len();
    // Across: for each pair side by side whose drawings share a row.
    let saved: Vec<Rect> = boxes.iter().map(|b| b.0).collect();
    let drawn: Vec<Rect> = boxes.iter().map(|b| b.2).collect();
    let shift = room(
        n,
        |i| saved[i].x,
        |a, b| {
            let (ra, rb) = (saved[a], saved[b]);
            let (ea, eb) = (drawn[a], drawn[b]);
            let beside = ra.x + ra.w <= rb.x + 1.0;
            let row = ea.y < eb.y + eb.h && eb.y < ea.y + ea.h;
            (beside && row).then_some(ea.x + ea.w + GAP - eb.x)
        },
    );
    for (i, b) in boxes.iter_mut().enumerate() {
        b.1.x += shift[i];
        b.2.x += shift[i];
    }
    // Down: for each pair one above the other whose drawings share a column.
    let drawn: Vec<Rect> = boxes.iter().map(|b| b.2).collect();
    let shift = room(
        n,
        |i| saved[i].y,
        |a, b| {
            let (ra, rb) = (saved[a], saved[b]);
            let (ea, eb) = (drawn[a], drawn[b]);
            let below = ra.y + ra.h <= rb.y + 1.0;
            let column = ea.x < eb.x + eb.w && eb.x < ea.x + ea.w;
            (below && column).then_some(ea.y + ea.h + GAP - eb.y)
        },
    );
    for (i, b) in boxes.iter_mut().enumerate() {
        b.1.y += shift[i];
        b.2.y += shift[i];
    }
}

/// How far each shape moves along one axis. `at(i)` is where shape `i`
/// starts; `need(a, b)` is how much further `b` must be from `a` (if `b`
/// comes after `a` and they meet). Room is made at `b`'s start, for every
/// shape from there on, and shared where gaps line up.
fn room(
    n: usize,
    at: impl Fn(usize) -> f64,
    need: impl Fn(usize, usize) -> Option<f64>,
) -> Vec<f64> {
    let mut pairs: Vec<(usize, usize, f64)> = vec![];
    for a in 0..n {
        for b in 0..n {
            if a != b {
                if let Some(d) = need(a, b) {
                    if d > 0.0 {
                        pairs.push((a, b, d));
                    }
                }
            }
        }
    }
    pairs.sort_by(|x, y| at(x.1).total_cmp(&at(y.1)));
    // Breaks: (position, extra room from there on).
    let mut breaks: Vec<(f64, f64)> = vec![];
    let between = |breaks: &[(f64, f64)], lo: f64, hi: f64| -> f64 {
        breaks
            .iter()
            .filter(|(p, _)| *p > lo && *p <= hi)
            .map(|(_, e)| e)
            .sum()
    };
    for (a, b, d) in pairs {
        let (lo, hi) = (at(a), at(b));
        let have = between(&breaks, lo, hi);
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

/// The point a fraction `t` of the way along a polyline (two points or more).
fn along(points: &[Point]) -> impl Fn(f64) -> Point + '_ {
    let lens: Vec<f64> = points
        .windows(2)
        .map(|s| ((s[1].x - s[0].x).powi(2) + (s[1].y - s[0].y).powi(2)).sqrt())
        .collect();
    let total: f64 = lens.iter().sum();
    move |t: f64| {
        let mut d = t * total;
        for (i, l) in lens.iter().enumerate() {
            if d <= *l || i == lens.len() - 1 {
                let f = if *l > 0.0 { (d / l).min(1.0) } else { 0.0 };
                return Point {
                    x: points[i].x + f * (points[i + 1].x - points[i].x),
                    y: points[i].y + f * (points[i + 1].y - points[i].y),
                };
            }
            d -= l;
        }
        points[points.len() - 1]
    }
}

/// Where a line's label can sit: the first spot along it, from the middle
/// out, where the label covers no shape and no other label.
pub(crate) fn label_spot(points: &[Point], w: f64, h: f64, taken: &[Rect]) -> Option<Point> {
    spot_within(points, w, h, taken, 3)
}

/// As [`label_spot`], but only on the line or just beside it, so a word
/// that says what the line is never floats away from it.
pub(crate) fn label_spot_near(points: &[Point], w: f64, h: f64, taken: &[Rect]) -> Option<Point> {
    spot_within(points, w, h, taken, 1)
}

fn spot_within(points: &[Point], w: f64, h: f64, taken: &[Rect], tiers: usize) -> Option<Point> {
    if points.len() < 2 {
        return None;
    }
    let at = along(points);
    candidates(&at, h, tiers)
        .into_iter()
        .map(|p| (p, box_at(p, w, h)))
        .find(|(_, r)| !taken.iter().any(|o| o.overlaps(r)))
        .map(|(p, _)| p)
}

fn box_at(p: Point, w: f64, h: f64) -> Rect {
    Rect {
        x: p.x - w / 2.0,
        y: p.y - h / 2.0,
        w,
        h,
    }
}

/// Spots along a line for its label, best first: on the line near its
/// middle, then just beside it on either side.
fn candidates(at: &dyn Fn(f64) -> Point, h: f64, tiers: usize) -> Vec<Point> {
    let ts = [0.5, 0.4, 0.6, 0.3, 0.7, 0.22, 0.78, 0.15, 0.85, 0.08, 0.92];
    let mut out: Vec<Point> = ts.iter().map(|t| at(*t)).collect();
    for t in ts {
        // The line's direction here, to step off it at right angles.
        let (a, b) = (at((t - 0.02).max(0.0)), at((t + 0.02).min(1.0)));
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = if len > 0.0 {
            (-dy / len, dx / len)
        } else {
            (0.0, 1.0)
        };
        let p = at(t);
        for step in [h * 0.85, h * 1.7, h * 2.6].into_iter().take(tiers) {
            for side in [1.0, -1.0] {
                out.push(Point {
                    x: p.x + nx * step * side,
                    y: p.y + ny * step * side,
                });
            }
        }
    }
    out
}

/// Where a label that must be shown goes when nowhere is clear: the spot
/// it overlaps least, counting overlap with `soft` (such as the band a
/// holder's name sits in) at a third.
pub(crate) fn least_crowded(
    points: &[Point],
    w: f64,
    h: f64,
    taken: &[Rect],
    soft: &[Rect],
) -> Option<Point> {
    if points.len() < 2 {
        return None;
    }
    let at = along(points);
    let area = |r: &Rect, o: &Rect| {
        let x = (r.x + r.w).min(o.x + o.w) - r.x.max(o.x);
        let y = (r.y + r.h).min(o.y + o.h) - r.y.max(o.y);
        x.max(0.0) * y.max(0.0)
    };
    let overlap = |r: &Rect| -> f64 {
        taken.iter().map(|o| area(r, o)).sum::<f64>()
            + soft.iter().map(|o| area(r, o) / 3.0).sum::<f64>()
    };
    candidates(&at, h, 3)
        .into_iter()
        .map(|p| (p, overlap(&box_at(p, w, h))))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(p, _)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn boxes_grow_to_their_names_without_breaking_words() {
        let small = r(0.0, 0.0, 120.0, 55.0);
        assert_eq!(notation(small, "Customer"), small);
        let long = notation(
            small,
            "Integrated urgent and emergency care clinical assessment service",
        );
        let lines = wrap(
            "Integrated urgent and emergency care clinical assessment service",
            long.w - 2.0 * PAD,
            SIZE,
        );
        assert!(lines.len() as f64 * SIZE * 1.25 + 2.0 * PAD <= long.h);
        assert!(long.w <= 120.0 * WIDEN + 0.1);
        let word = notation(small, "Supercalifragilisticexpialidocious");
        assert!(word.w >= text_width("Supercalifragilisticexpialidocious", SIZE) + 2.0 * PAD);
    }

    #[test]
    fn neighbours_move_along_and_columns_stay_lined_up() {
        // Two rows of two; the top-left box grows wider and taller.
        let same = |b: Rect| (b, b, b);
        let mut boxes = vec![
            same(r(0.0, 0.0, 120.0, 55.0)),
            same(r(140.0, 0.0, 120.0, 55.0)),
            same(r(0.0, 80.0, 120.0, 55.0)),
            same(r(140.0, 80.0, 120.0, 55.0)),
        ];
        let grown = r(0.0, 0.0, 200.0, 100.0);
        boxes[0].1 = grown;
        boxes[0].2 = grown;
        make_room(&mut boxes);
        for i in 0..4 {
            for j in 0..4 {
                if i != j {
                    assert!(!boxes[i].2.overlaps(&boxes[j].2), "{i} {j}: {boxes:?}");
                }
            }
        }
        // The right column moved together, and the bottom row.
        assert_eq!(boxes[1].1.x, boxes[3].1.x);
        assert_eq!(boxes[2].1.y, boxes[3].1.y);
    }

    #[test]
    fn line_labels_keep_off_shapes() {
        let line = [Point { x: 0.0, y: 0.0 }, Point { x: 200.0, y: 0.0 }];
        let mid = label_spot(&line, 40.0, 14.0, &[]).unwrap();
        assert_eq!((mid.x, mid.y), (100.0, 0.0));
        let blocked = r(70.0, -10.0, 60.0, 20.0);
        let p = label_spot(&line, 40.0, 14.0, &[blocked]).unwrap();
        assert!(!blocked.overlaps(&r(p.x - 20.0, -7.0, 40.0, 14.0)));
        // With the line itself covered, the label steps beside it.
        let over = r(-10.0, -10.0, 220.0, 20.0);
        let beside = label_spot(&line, 40.0, 14.0, &[over]).unwrap();
        assert!(!over.overlaps(&r(beside.x - 20.0, beside.y - 7.0, 40.0, 14.0)));
        let all = r(-10.0, -60.0, 220.0, 120.0);
        assert!(label_spot(&line, 40.0, 14.0, &[all]).is_none());
        // A label that must show goes where it overlaps least.
        assert!(least_crowded(&line, 40.0, 14.0, &[all], &[]).is_some());
    }

    /// Every name fits its box as the app draws it (beside the type icon,
    /// at 12px), on every view, wherever the saved box was too small.
    #[test]
    fn every_archisurance_name_fits_as_drawn() {
        use motif_model::security::Actor;
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../motif-archi/tests/data/Archisurance.archimate"),
        )
        .unwrap();
        let a = Actor::person("andy");
        let m = motif_archi::import(&bytes, std::sync::Arc::new(motif_archimate::registry()), &a)
            .unwrap();
        let fits = |r: &Rect, text: &str| {
            words(text) + 2.0 * PAD + ICON <= r.w + 0.5 && needs(text, r.w) <= r.h + 0.5
        };
        let (mut boxes, mut tight) = (0, 0);
        for v in m.visible_views(&a) {
            for o in v.objects() {
                let named = o.concept.is_some() && o.children.is_empty();
                let text = name(&m, &a, o);
                if named && !text.trim().is_empty() && o.ty.local_name() != "Junction" {
                    boxes += 1;
                    tight += usize::from(!fits(&saved(o), &text));
                }
            }
            let scene = crate::scene_as(
                &m,
                &a,
                &v.id,
                &motif_pack::Images::new(vec![]),
                Some(motif_model::view::Representation::Notation),
            )
            .unwrap();
            let holders: Vec<&ObjectId> = v
                .objects()
                .into_iter()
                .filter(|o| !o.children.is_empty() || o.concept.is_none())
                .map(|o| &o.id)
                .collect();
            for i in &scene.items {
                if let crate::Item::Box {
                    id,
                    rect,
                    label: Some(l),
                    look: crate::Look::Figure,
                    ..
                } = i
                {
                    if !holders.contains(&id) && !l.text.trim().is_empty() {
                        assert!(fits(rect, &l.text), "{}: {:?} in {rect:?}", v.name, l.text);
                    }
                }
            }
        }
        // Archisurance's own boxes are often too small for their names.
        assert!(tight > 10, "{tight} of {boxes}");
        eprintln!("{tight} of {boxes} saved boxes were too small for their names");
    }
}
