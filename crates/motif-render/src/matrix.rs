//! Many-to-many relationships as a matrix. Where one relationship type
//! joins several elements to several others on a view (serving, flow,
//! access...), its lines cross and bundle into a knot. A matrix says the
//! same thing with no lines: one row per source, one column per target, a
//! dot where they are related. The matrix is read from the model each time,
//! so it is always current.

use crate::{esc, n, text_width};
use motif_meta::TypeRef;
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Model, ObjectId};
use std::collections::{BTreeSet, HashMap, HashSet};

/// A relationship type worth a matrix needs at least this many lines,
/// between at least this many sources and targets.
const LINES: usize = 6;
const ENDS: usize = 3;

/// One relationship type's lines on a view, as a matrix.
#[derive(Clone, Debug)]
pub struct Matrix {
    pub ty: TypeRef,
    /// Sources and targets, by element: (id, name), in reading order.
    pub rows: Vec<(ObjectId, String)>,
    pub cols: Vec<(ObjectId, String)>,
    /// (row, column) pairs that are related.
    pub cells: BTreeSet<(usize, usize)>,
    /// The view's lines this matrix stands for.
    pub lines: HashSet<ObjectId>,
}

/// The relationship types on a view that join many to many, busiest first.
pub fn many_to_many(model: &Model, actor: &Actor, v: &View) -> Vec<Matrix> {
    // Shape positions, so rows and columns read as the view does.
    let mut at: HashMap<ObjectId, (f64, f64)> = HashMap::new();
    fn walk(
        objs: &[motif_model::view::ViewObject],
        base: (f64, f64),
        at: &mut HashMap<ObjectId, (f64, f64)>,
    ) {
        for o in objs {
            let b = o.bounds.clone().unwrap_or_default();
            let here = (
                base.0 + b.x.unwrap_or(0) as f64,
                base.1 + b.y.unwrap_or(0) as f64,
            );
            if let Some(c) = &o.concept {
                at.entry(c.clone()).or_insert((here.1, here.0));
            }
            walk(&o.children, here, at);
        }
    }
    walk(&v.children, (0.0, 0.0), &mut at);
    let mut by_type: HashMap<TypeRef, Vec<(ObjectId, ObjectId, ObjectId)>> = HashMap::new();
    for l in v.connections() {
        let Some(r) = l
            .relationship
            .as_ref()
            .and_then(|r| model.get(actor, r).ok())
        else {
            continue;
        };
        let Some(e) = &r.endpoints else { continue };
        let ends_are_elements = [&e.source, &e.target].iter().all(|id| {
            model
                .get(actor, id)
                .is_ok_and(|c| c.endpoints.is_none() && c.ty.local_name() != "Junction")
        });
        if ends_are_elements {
            by_type.entry(r.ty.clone()).or_default().push((
                l.id.clone(),
                e.source.clone(),
                e.target.clone(),
            ));
        }
    }
    let name = |id: &ObjectId| {
        model
            .get(actor, id)
            .map(|c| c.name.clone())
            .unwrap_or_default()
    };
    let order = |ids: HashSet<ObjectId>| {
        let mut v: Vec<(ObjectId, String)> = ids
            .into_iter()
            .map(|id| {
                let n = name(&id);
                (id, n)
            })
            .collect();
        v.sort_by(|a, b| {
            let pa = at.get(&a.0).copied().unwrap_or((f64::MAX, f64::MAX));
            let pb = at.get(&b.0).copied().unwrap_or((f64::MAX, f64::MAX));
            pa.partial_cmp(&pb)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        v
    };
    let mut out: Vec<Matrix> = by_type
        .into_iter()
        .filter_map(|(ty, ls)| {
            let sources: HashSet<ObjectId> = ls.iter().map(|l| l.1.clone()).collect();
            let targets: HashSet<ObjectId> = ls.iter().map(|l| l.2.clone()).collect();
            let fan_out = sources
                .iter()
                .any(|s| ls.iter().filter(|l| &l.1 == s).count() > 1);
            let fan_in = targets
                .iter()
                .any(|t| ls.iter().filter(|l| &l.2 == t).count() > 1);
            if ls.len() < LINES
                || sources.len() < ENDS
                || targets.len() < ENDS
                || !fan_out
                || !fan_in
            {
                return None;
            }
            let rows = order(sources);
            let cols = order(targets);
            let ri: HashMap<&ObjectId, usize> =
                rows.iter().enumerate().map(|(i, r)| (&r.0, i)).collect();
            let ci: HashMap<&ObjectId, usize> =
                cols.iter().enumerate().map(|(i, c)| (&c.0, i)).collect();
            let cells = ls.iter().map(|l| (ri[&l.1], ci[&l.2])).collect();
            let lines = ls.iter().map(|l| l.0.clone()).collect();
            Some(Matrix {
                ty,
                rows,
                cols,
                cells,
                lines,
            })
        })
        .collect();
    out.sort_by(|a, b| b.lines.len().cmp(&a.lines.len()).then(a.ty.cmp(&b.ty)));
    out
}

/// What a matrix's relationship says, for its title ("serves").
pub fn verb(ty: &TypeRef) -> String {
    let r =
        motif_model::Concept::relationship(ty.clone(), ObjectId("a".into()), ObjectId("b".into()));
    crate::verb(&r).to_string()
}

/// A matrix as an SVG table: sources down the side, targets across the
/// top (names written upwards), a dot where they are related.
pub fn svg(m: &Matrix) -> String {
    stacked(std::slice::from_ref(m))
}

/// Several matrices as one SVG, one above the other, with a frame round
/// them: what a view shows in place of those lines.
pub fn stacked(ms: &[Matrix]) -> String {
    let parts: Vec<(String, f64, f64)> = ms.iter().map(table).collect();
    let w = parts.iter().map(|p| p.1).fold(0.0, f64::max);
    let h: f64 = parts.iter().map(|p| p.2).sum();
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}" width="{}" height="{}" font-family="Helvetica, Arial, sans-serif"><rect x="0.5" y="0.5" width="{}" height="{}" fill="#ffffff" stroke="#c7c7cf"/>"##,
        n(w),
        n(h),
        n(w),
        n(h),
        n(w - 1.0),
        n(h - 1.0)
    );
    let mut y = 0.0;
    for (body, _, ph) in parts {
        s.push_str(&format!(
            r##"<g transform="translate(0 {})">{}</g>"##,
            n(y),
            body
        ));
        y += ph;
    }
    s.push_str("</svg>\n");
    s
}

/// One matrix's drawing, with its width and height.
fn table(m: &Matrix) -> (String, f64, f64) {
    const SIZE: f64 = 12.0;
    const CELL: f64 = 22.0;
    const PAD: f64 = 12.0;
    let left = m
        .rows
        .iter()
        .map(|r| text_width(&r.1, SIZE))
        .fold(60.0, f64::max)
        + PAD;
    let top = m
        .cols
        .iter()
        .map(|c| text_width(&c.1, SIZE))
        .fold(60.0, f64::max)
        * 0.72
        + PAD
        + 24.0;
    // Column names lean right as they rise, so the widest reach decides
    // the width.
    let reach = m
        .cols
        .iter()
        .enumerate()
        .map(|(i, c)| CELL * (i as f64 + 0.5) + 4.0 + text_width(&c.1, SIZE) * 0.72)
        .fold(CELL * m.cols.len() as f64, f64::max);
    let w = left + PAD + reach + PAD;
    let h = top + CELL * m.rows.len() as f64 + 2.0 * PAD;
    let mut s = String::new();
    s.push_str(&format!(
        r##"<text x="{}" y="{}" font-size="13" font-weight="bold" fill="#1d1d1f">A dot: the row {} the column</text>"##,
        n(PAD),
        n(PAD + 10.0),
        esc(&verb(&m.ty)),
    ));
    for (i, (_, name)) in m.cols.iter().enumerate() {
        let x = left + PAD + CELL * (i as f64 + 0.5);
        s.push_str(&format!(
            r##"<text transform="translate({} {}) rotate(-45)" font-size="{}" fill="#1d1d1f">{}</text>"##,
            n(x + 4.0),
            n(top - 6.0),
            n(SIZE),
            esc(name)
        ));
    }
    for (j, (_, name)) in m.rows.iter().enumerate() {
        let y = top + CELL * j as f64;
        if j % 2 == 0 {
            s.push_str(&format!(
                r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#f3f3f6"/>"##,
                n(PAD),
                n(y),
                n(left + CELL * m.cols.len() as f64),
                n(CELL)
            ));
        }
        s.push_str(&format!(
            r##"<text x="{}" y="{}" font-size="{}" fill="#1d1d1f" text-anchor="end">{}</text>"##,
            n(left),
            n(y + CELL / 2.0 + SIZE * 0.35),
            n(SIZE),
            esc(name)
        ));
    }
    for i in 0..=m.cols.len() {
        let x = left + PAD + CELL * i as f64;
        s.push_str(&format!(
            r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#dcdce2"/>"##,
            n(x),
            n(top),
            n(x),
            n(top + CELL * m.rows.len() as f64)
        ));
    }
    for (r, c) in &m.cells {
        s.push_str(&format!(
            r##"<circle cx="{}" cy="{}" r="5.5" fill="#0a66d8"/>"##,
            n(left + PAD + CELL * (*c as f64 + 0.5)),
            n(top + CELL * (*r as f64 + 0.5))
        ));
    }
    (s, w, h)
}
