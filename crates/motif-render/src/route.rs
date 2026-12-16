//! Manhattan lines: lines drawn only across and down, with square bends,
//! that go round the shapes they do not join.
//!
//! A view asks for them with Archi's own setting (`connectionRouterType`
//! 2, see [`View::is_manhattan`](motif_model::view::View)), so a view keeps
//! them through Archi and back. Each line is routed on an orthogonal grid
//! made from the shapes' edges (kept [`MARGIN`] clear of every shape) by a
//! shortest-path search that charges for length, for each bend, for each
//! crossing of a line already placed and for running on top of one. Lines
//! that still share a stretch are then pulled apart a few points
//! ([`nudge`]), so each can be followed by eye.
//!
//! The router only decides the points of a line. Meaning, style, heads and
//! labels stay where they are, so pictures, C4, SysML and the rest get
//! Manhattan lines the same way.

use crate::{Item, Point, Rect};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// How far a line likes to keep from a shape it passes. It comes closer
/// only to get through a narrow gap, and pays for it.
pub const MARGIN: f64 = 12.0;
/// How close a line may come to a shape it passes.
const CLEAR: f64 = 4.0;
/// What each point of running within [`MARGIN`] of a shape costs.
const NEAR: f64 = 1.0;
/// What one bend costs, in points of length.
const BEND: f64 = 36.0;
/// What crossing a line already placed costs.
const CROSS: f64 = 60.0;
/// What each point of running on top of another line costs.
const OVERLAP: f64 = 4.0;
/// What each point a line's end sits away from the middle of a side costs.
const OFF_CENTRE: f64 = 0.2;
/// Line ends keep this far from a shape's corners.
const INSET: f64 = 8.0;
/// How far apart lines sharing a stretch are pulled.
const SPACING: f64 = 12.0;

/// Where a line ends: on a shape's edge, or at a point (on another line).
#[derive(Clone, Copy, Debug)]
pub enum End {
    Rect(Rect),
    Point(Point),
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    horizontal: bool,
    at: f64,
    lo: f64,
    hi: f64,
}

/// Routes lines one by one, remembering those already placed so later ones
/// avoid crossing or running on top of them.
#[derive(Default)]
pub struct Router {
    placed: Vec<Seg>,
}

const RIGHT: u8 = 0;
const LEFT: u8 = 1;
const DOWN: u8 = 2;
const UP: u8 = 3;
/// A start at a point, where a line may leave in any direction.
const ANY: u8 = 4;

fn opposite(d: u8) -> u8 {
    match d {
        RIGHT => LEFT,
        LEFT => RIGHT,
        DOWN => UP,
        UP => DOWN,
        _ => ANY,
    }
}

#[derive(PartialEq)]
struct Open {
    f: f64,
    state: usize,
}
impl Eq for Open {}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f).then(o.state.cmp(&self.state))
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

fn inflate(r: &Rect, m: f64) -> Rect {
    Rect {
        x: r.x - m,
        y: r.y - m,
        w: r.w + 2.0 * m,
        h: r.h + 2.0 * m,
    }
}

fn tidy(v: &mut Vec<f64>) {
    v.sort_by(f64::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.5);
}

/// Indices `i` with `lo < v[i] < hi`.
fn strictly(v: &[f64], lo: f64, hi: f64) -> std::ops::Range<usize> {
    let a = v.partition_point(|x| *x <= lo + 0.01);
    let b = v.partition_point(|x| *x < hi - 0.01);
    a..b.max(a)
}

/// Which way a point on a shape's edge faces, if it is on a side away from
/// the corners.
fn side_of(r: &Rect, x: f64, y: f64) -> Option<u8> {
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let along_x = x >= r.x + INSET.min(r.w / 2.0) && x <= r.x + r.w - INSET.min(r.w / 2.0);
    let along_y = y >= r.y + INSET.min(r.h / 2.0) && y <= r.y + r.h - INSET.min(r.h / 2.0);
    if near(y, r.y) && along_x {
        Some(UP)
    } else if near(y, r.y + r.h) && along_x {
        Some(DOWN)
    } else if near(x, r.x) && along_y {
        Some(LEFT)
    } else if near(x, r.x + r.w) && along_y {
        Some(RIGHT)
    } else {
        None
    }
}

fn on_edge(r: &Rect, x: f64, y: f64) -> bool {
    let inside = |v: f64, a: f64, b: f64| v >= a - 0.01 && v <= b + 0.01;
    inside(x, r.x, r.x + r.w)
        && inside(y, r.y, r.y + r.h)
        && ((x - r.x).abs() < 0.01
            || (x - r.x - r.w).abs() < 0.01
            || (y - r.y).abs() < 0.01
            || (y - r.y - r.h).abs() < 0.01)
}

fn off_centre(r: &Rect, x: f64, y: f64, d: u8) -> f64 {
    let c = r.centre();
    match d {
        UP | DOWN => (x - c.x).abs() * OFF_CENTRE,
        _ => (y - c.y).abs() * OFF_CENTRE,
    }
}

impl Router {
    pub fn new() -> Self {
        Self::default()
    }

    /// The points of a line from `s` to `t` that keeps clear of `avoid`,
    /// with only square bends; `None` when there is no such line (the
    /// ends overlap, or one is walled in). The line is remembered.
    pub fn route(&mut self, s: End, t: End, avoid: &[Rect]) -> Option<Vec<Point>> {
        let points = self.search(s, t, avoid)?;
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            if (a.y - b.y).abs() < 0.01 {
                self.placed.push(Seg {
                    horizontal: true,
                    at: a.y,
                    lo: a.x.min(b.x),
                    hi: a.x.max(b.x),
                });
            } else {
                self.placed.push(Seg {
                    horizontal: false,
                    at: a.x,
                    lo: a.y.min(b.y),
                    hi: a.y.max(b.y),
                });
            }
        }
        Some(points)
    }

    fn search(&self, s: End, t: End, avoid: &[Rect]) -> Option<Vec<Point>> {
        if let (End::Rect(a), End::Rect(b)) = (s, t) {
            if a.overlaps(&b) {
                return None;
            }
        }
        let obs: Vec<Rect> = avoid.iter().map(|r| inflate(r, CLEAR)).collect();
        // Lines keep a margin from their own ends too, once they have left
        // them, so they do not run along a shape's edge.
        let mut soft: Vec<Rect> = avoid.iter().map(|r| inflate(r, MARGIN)).collect();
        for e in [s, t] {
            if let End::Rect(r) = e {
                soft.push(inflate(&r, MARGIN));
            }
        }
        // Grid lines: the shapes' margins, the ends' sides and middles,
        // and the middle of every gap, so lines can run down channels.
        let (mut xs, mut ys) = (vec![], vec![]);
        for o in obs.iter().chain(&soft) {
            xs.extend([o.x, o.x + o.w]);
            ys.extend([o.y, o.y + o.h]);
        }
        let ends = |e: &End, xs: &mut Vec<f64>, ys: &mut Vec<f64>| match e {
            End::Rect(r) => {
                let c = r.centre();
                xs.extend([r.x, r.x + r.w, c.x]);
                ys.extend([r.y, r.y + r.h, c.y]);
            }
            End::Point(p) => {
                xs.push(p.x);
                ys.push(p.y);
            }
        };
        ends(&s, &mut xs, &mut ys);
        ends(&t, &mut xs, &mut ys);
        // Where the two ends face each other, a straight line can join them.
        if let (End::Rect(a), End::Rect(b)) = (s, t) {
            let (lo, hi) = (a.x.max(b.x), (a.x + a.w).min(b.x + b.w));
            if hi - lo > 2.0 * INSET {
                xs.push((lo + hi) / 2.0);
            }
            let (lo, hi) = (a.y.max(b.y), (a.y + a.h).min(b.y + b.h));
            if hi - lo > 2.0 * INSET {
                ys.push((lo + hi) / 2.0);
            }
        }
        // A point end lines up with the other end's middle when it can.
        for (e, o) in [(s, t), (t, s)] {
            if let (End::Point(p), End::Rect(r)) = (e, o) {
                if p.x > r.x + INSET && p.x < r.x + r.w - INSET {
                    xs.push(p.x);
                }
                if p.y > r.y + INSET && p.y < r.y + r.h - INSET {
                    ys.push(p.y);
                }
            }
        }
        tidy(&mut xs);
        tidy(&mut ys);
        let (x0, x1) = (xs[0], xs[xs.len() - 1]);
        let (y0, y1) = (ys[0], ys[ys.len() - 1]);
        let mids = |v: &[f64]| -> Vec<f64> {
            v.windows(2)
                .filter(|w| w[1] - w[0] > 2.0 * CLEAR)
                .map(|w| (w[0] + w[1]) / 2.0)
                .collect()
        };
        let (mx, my) = (mids(&xs), mids(&ys));
        xs.extend(mx);
        ys.extend(my);
        // A ring round everything, so a line can always go round the outside.
        xs.extend([x0 - 2.0 * MARGIN, x1 + 2.0 * MARGIN]);
        ys.extend([y0 - 2.0 * MARGIN, y1 + 2.0 * MARGIN]);
        tidy(&mut xs);
        tidy(&mut ys);

        let (nx, ny) = (xs.len(), ys.len());
        let node = |i: usize, j: usize| i + j * nx;
        let mut blocked = vec![false; nx * ny];
        // Horizontal edge (i,j)-(i+1,j) is hblock[i + j*nx]; vertical
        // edge (i,j)-(i,j+1) is vblock[i + j*nx].
        let mut hblock = vec![false; nx * ny];
        let mut vblock = vec![false; nx * ny];
        let mut wall = |r: &Rect| {
            let (ri, rj) = (strictly(&xs, r.x, r.x + r.w), strictly(&ys, r.y, r.y + r.h));
            for j in rj.clone() {
                for i in ri.clone() {
                    blocked[node(i, j)] = true;
                }
            }
            // Edges whose middle is inside.
            let ei = xs.partition_point(|x| *x < r.x - 0.01)
                ..xs.partition_point(|x| *x < r.x + r.w - 0.01);
            for j in rj.clone() {
                for i in ei.clone() {
                    if i + 1 < nx {
                        hblock[node(i, j)] = true;
                    }
                }
            }
            let ej = ys.partition_point(|y| *y < r.y - 0.01)
                ..ys.partition_point(|y| *y < r.y + r.h - 0.01);
            for i in ri {
                for j in ej.clone() {
                    if j + 1 < ny {
                        vblock[node(i, j)] = true;
                    }
                }
            }
        };
        for o in &obs {
            wall(o);
        }
        for e in [s, t] {
            if let End::Rect(r) = e {
                wall(&r);
            }
        }
        // Extra cost on each edge for crossing or running on lines placed.
        let mut hcost = vec![0.0; nx * ny];
        let mut vcost = vec![0.0; nx * ny];
        // Running close by a shape costs a little, so lines keep a margin
        // where there is room for one.
        for r in &soft {
            let rj = strictly(&ys, r.y, r.y + r.h);
            let ei = xs.partition_point(|x| *x < r.x - 0.01)
                ..xs.partition_point(|x| *x < r.x + r.w - 0.01);
            for j in rj {
                for i in ei.clone() {
                    if i + 1 < nx {
                        hcost[node(i, j)] += NEAR * (xs[i + 1] - xs[i]);
                    }
                }
            }
            let ri = strictly(&xs, r.x, r.x + r.w);
            let ej = ys.partition_point(|y| *y < r.y - 0.01)
                ..ys.partition_point(|y| *y < r.y + r.h - 0.01);
            for i in ri {
                for j in ej.clone() {
                    if j + 1 < ny {
                        vcost[node(i, j)] += NEAR * (ys[j + 1] - ys[j]);
                    }
                }
            }
        }
        let col = |x: f64| xs.partition_point(|v| *v <= x + 0.01).checked_sub(1);
        let row = |y: f64| ys.partition_point(|v| *v <= y + 0.01).checked_sub(1);
        for p in &self.placed {
            if p.horizontal {
                // Crosses vertical edges in rows around `at`.
                if let Some(j) = row(p.at) {
                    for i in strictly(&xs, p.lo, p.hi) {
                        if (ys[j] - p.at).abs() < 0.5 {
                            // Runs along row j: horizontal edges on it overlap.
                            continue;
                        }
                        if j + 1 < ny {
                            vcost[node(i, j)] += CROSS;
                        }
                    }
                    if (ys[j] - p.at).abs() < 0.5 {
                        for i in 0..nx.saturating_sub(1) {
                            let (a, b) = (xs[i].max(p.lo), xs[i + 1].min(p.hi));
                            if b > a {
                                hcost[node(i, j)] += OVERLAP * (b - a);
                            }
                        }
                        // Vertical edges through row j at interior columns cross it.
                        for i in strictly(&xs, p.lo, p.hi) {
                            if j + 1 < ny {
                                vcost[node(i, j)] += CROSS / 2.0;
                            }
                            if j > 0 {
                                vcost[node(i, j - 1)] += CROSS / 2.0;
                            }
                        }
                    }
                }
            } else if let Some(i) = col(p.at) {
                for j in strictly(&ys, p.lo, p.hi) {
                    if (xs[i] - p.at).abs() < 0.5 {
                        continue;
                    }
                    if i + 1 < nx {
                        hcost[node(i, j)] += CROSS;
                    }
                }
                if (xs[i] - p.at).abs() < 0.5 {
                    for j in 0..ny.saturating_sub(1) {
                        let (a, b) = (ys[j].max(p.lo), ys[j + 1].min(p.hi));
                        if b > a {
                            vcost[node(i, j)] += OVERLAP * (b - a);
                        }
                    }
                    for j in strictly(&ys, p.lo, p.hi) {
                        if i + 1 < nx {
                            hcost[node(i, j)] += CROSS / 2.0;
                        }
                        if i > 0 {
                            hcost[node(i - 1, j)] += CROSS / 2.0;
                        }
                    }
                }
            }
        }

        // Starts and goals.
        let at = |e: &End| -> Vec<(usize, u8, f64)> {
            let mut v = vec![];
            match e {
                End::Rect(r) => {
                    for (j, &y) in ys.iter().enumerate() {
                        for (i, &x) in xs.iter().enumerate() {
                            if let Some(d) = side_of(r, x, y) {
                                v.push((node(i, j), d, off_centre(r, x, y, d)));
                            }
                        }
                    }
                }
                End::Point(p) => {
                    let i = xs.iter().position(|x| (x - p.x).abs() < 0.5);
                    let j = ys.iter().position(|y| (y - p.y).abs() < 0.5);
                    if let (Some(i), Some(j)) = (i, j) {
                        v.push((node(i, j), ANY, 0.0));
                    }
                }
            }
            v
        };
        let starts = at(&s);
        let goals = at(&t);
        let mut goal_of = vec![None::<(u8, f64)>; nx * ny];
        for &(n, d, c) in &goals {
            goal_of[n] = Some((d, c));
        }
        let mut start_of = vec![None::<u8>; nx * ny];
        for &(n, d, _) in &starts {
            start_of[n] = Some(d);
        }
        // A point end may sit within another shape's margin.
        for &(n, _, _) in starts.iter().chain(&goals) {
            blocked[n] = false;
        }
        let on_end = |e: &End, n: usize| match e {
            End::Rect(r) => on_edge(r, xs[n % nx], ys[n / nx]),
            End::Point(_) => false,
        };
        let h = |n: usize| -> f64 {
            let (x, y) = (xs[n % nx], ys[n / nx]);
            match t {
                End::Rect(r) => {
                    (r.x - x).max(0.0).max(x - r.x - r.w) + (r.y - y).max(0.0).max(y - r.y - r.h)
                }
                End::Point(p) => (p.x - x).abs() + (p.y - y).abs(),
            }
        };

        let states = nx * ny * 5;
        let mut g = vec![f64::INFINITY; states];
        let mut prev = vec![usize::MAX; states];
        let mut heap = BinaryHeap::new();
        for &(n, d, c) in &starts {
            let st = n * 5 + d as usize;
            if c < g[st] {
                g[st] = c;
                heap.push(Open {
                    f: c + h(n),
                    state: st,
                });
            }
        }
        let mut best: Option<(f64, usize)> = None;
        while let Some(Open { f, state }) = heap.pop() {
            if best.is_some_and(|(b, _)| f >= b) {
                break;
            }
            let (n, d) = (state / 5, (state % 5) as u8);
            let gs = g[state];
            if f > gs + h(n) + 1e-6 {
                continue;
            }
            if let Some((gd, c)) = goal_of[n] {
                if gd == ANY || opposite(gd) == d {
                    let total = gs + c;
                    if best.map_or(true, |(b, _)| total < b) {
                        best = Some((total, state));
                    }
                    continue;
                }
            }
            // Leaving a start: only straight out from its side.
            let leaving = start_of[n].filter(|_| prev[state] == usize::MAX);
            let (i, j) = (n % nx, n / nx);
            let moves: [(u8, Option<usize>, f64, f64); 4] = [
                (
                    RIGHT,
                    (i + 1 < nx && !hblock[n]).then(|| node(i + 1, j)),
                    if i + 1 < nx { xs[i + 1] - xs[i] } else { 0.0 },
                    hcost[n],
                ),
                (
                    LEFT,
                    (i > 0 && !hblock[node(i.saturating_sub(1), j)]).then(|| node(i - 1, j)),
                    if i > 0 { xs[i] - xs[i - 1] } else { 0.0 },
                    if i > 0 { hcost[node(i - 1, j)] } else { 0.0 },
                ),
                (
                    DOWN,
                    (j + 1 < ny && !vblock[n]).then(|| node(i, j + 1)),
                    if j + 1 < ny { ys[j + 1] - ys[j] } else { 0.0 },
                    vcost[n],
                ),
                (
                    UP,
                    (j > 0 && !vblock[node(i, j.saturating_sub(1))]).then(|| node(i, j - 1)),
                    if j > 0 { ys[j] - ys[j - 1] } else { 0.0 },
                    if j > 0 { vcost[node(i, j - 1)] } else { 0.0 },
                ),
            ];
            for (nd, to, len, extra) in moves {
                let Some(m) = to else { continue };
                if blocked[m] {
                    continue;
                }
                if let Some(sd) = leaving {
                    if sd != ANY && nd != sd {
                        continue;
                    }
                } else if d != ANY && nd == opposite(d) {
                    continue;
                }
                // Never slide along the start's edge, and reach the end's
                // edge only head on.
                if on_end(&s, m) {
                    continue;
                }
                if on_end(&t, m) {
                    match goal_of[m] {
                        Some((gd, _)) if gd == ANY || opposite(gd) == nd => {}
                        _ => continue,
                    }
                }
                let bend = if d == ANY || d == nd || leaving.is_some() {
                    0.0
                } else {
                    BEND
                };
                let ng = gs + len + extra + bend;
                let st = m * 5 + nd as usize;
                if ng < g[st] {
                    g[st] = ng;
                    prev[st] = state;
                    heap.push(Open {
                        f: ng + h(m),
                        state: st,
                    });
                }
            }
        }
        let (_, mut st) = best?;
        let mut pts = vec![];
        loop {
            let n = st / 5;
            pts.push(Point {
                x: xs[n % nx],
                y: ys[n / nx],
            });
            if prev[st] == usize::MAX {
                break;
            }
            st = prev[st];
        }
        pts.reverse();
        Some(simplify(pts))
    }
}

/// Drop points in the middle of straight runs.
fn simplify(pts: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = vec![];
    for p in pts {
        if out
            .last()
            .is_some_and(|q| (q.x - p.x).abs() < 0.01 && (q.y - p.y).abs() < 0.01)
        {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let straight = ((a.x - b.x).abs() < 0.01 && (b.x - p.x).abs() < 0.01)
                || ((a.y - b.y).abs() < 0.01 && (b.y - p.y).abs() < 0.01);
            if straight {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// A line to nudge: its points, the shapes its ends sit on (to keep the
/// ends on them), and whether other lines end on it (then it stays put).
pub struct Nudged<'a> {
    pub points: &'a mut Vec<Point>,
    pub source: Option<Rect>,
    pub target: Option<Rect>,
    pub fixed: bool,
}

/// Pull apart lines that run on top of one another, a few points each way,
/// keeping their ends on their shapes.
pub fn nudge(lines: &mut [Nudged], shapes: &[Rect]) {
    for horizontal in [true, false] {
        // (line, segment, at, lo, hi)
        let mut segs: Vec<(usize, usize, f64, f64, f64)> = vec![];
        for (k, l) in lines.iter().enumerate() {
            for (i, w) in l.points.windows(2).enumerate() {
                let (a, b) = (w[0], w[1]);
                let flat = (a.y - b.y).abs() < 0.01;
                let upright = (a.x - b.x).abs() < 0.01;
                if horizontal && flat && !upright {
                    segs.push((k, i, a.y, a.x.min(b.x), a.x.max(b.x)));
                } else if !horizontal && upright && !flat {
                    segs.push((k, i, a.x, a.y.min(b.y), a.y.max(b.y)));
                }
            }
        }
        segs.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.3.total_cmp(&b.3)));
        // Groups: stretches closer than the spacing whose spans overlap,
        // joined in chains.
        let n_segs = segs.len();
        let mut root: Vec<usize> = (0..n_segs).collect();
        fn find(r: &mut [usize], x: usize) -> usize {
            let mut x = x;
            while r[x] != x {
                r[x] = r[r[x]];
                x = r[x];
            }
            x
        }
        for i in 0..n_segs {
            for j in i + 1..n_segs {
                if segs[j].2 - segs[i].2 >= SPACING - 0.5 {
                    break;
                }
                let overlap = segs[i].4.min(segs[j].4) - segs[i].3.max(segs[j].3);
                if overlap > 0.5 && segs[i].0 != segs[j].0 {
                    let (a, b) = (find(&mut root, i), find(&mut root, j));
                    root[a] = b;
                }
            }
        }
        let mut by_root: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for i in 0..n_segs {
            let r = find(&mut root, i);
            by_root.entry(r).or_default().push(i);
        }
        for g in by_root.into_values() {
            // (line, segment, where it is now)
            let mut members: Vec<(usize, usize, f64)> = g
                .iter()
                .map(|&k| (segs[k].0, segs[k].1, segs[k].2))
                .collect();
            members.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
            members.dedup_by_key(|m| m.0);
            if members.len() < 2 {
                continue;
            }
            // Order across the stretch by where each line comes from and
            // goes to, so they do not cross on leaving it.
            let side = |&(k, s, _): &(usize, usize, f64)| -> f64 {
                let p = &lines[k].points;
                let before = if s > 0 { Some(p[s - 1]) } else { None };
                let after = p.get(s + 2).copied();
                let here = p[s];
                let v = |q: Point| {
                    if horizontal {
                        q.y - here.y
                    } else {
                        q.x - here.x
                    }
                };
                let a = before.map_or(0.0, v).signum();
                let b = after.map_or(0.0, v).signum();
                a + b
            };
            members.sort_by(|a, b| {
                side(a)
                    .total_cmp(&side(b))
                    .then(a.2.total_cmp(&b.2))
                    .then(a.0.cmp(&b.0))
            });
            let n = members.len();
            let step = SPACING.min(2.0 * (MARGIN - CLEAR) / (n - 1) as f64);
            let base = members.iter().map(|m| m.2).sum::<f64>() / n as f64;
            let mut want: Vec<f64> = (0..n)
                .map(|m| base + (m as f64 - (n as f64 - 1.0) / 2.0) * step)
                .collect();
            if let Some(f) = members.iter().position(|&(k, _, _)| lines[k].fixed) {
                let o = want[f] - members[f].2;
                want.iter_mut().for_each(|v| *v -= o);
            }
            let offs: Vec<f64> = members.iter().zip(&want).map(|(m, w)| w - m.2).collect();
            for (&(k, s, _), off) in members.iter().zip(offs) {
                if off.abs() < 0.01 || lines[k].fixed {
                    continue;
                }
                let l = &mut lines[k];
                let last = l.points.len() - 2;
                let mut ok = true;
                let shift = |p: Point| {
                    if horizontal {
                        Point { y: p.y + off, ..p }
                    } else {
                        Point { x: p.x + off, ..p }
                    }
                };
                // An end that moves must stay on its side of its shape.
                if s == 0 {
                    if let Some(r) = l.source {
                        let q = shift(l.points[0]);
                        ok &= side_of(&r, q.x, q.y).is_some();
                    }
                }
                if s == last {
                    if let Some(r) = l.target {
                        let q = shift(l.points[s + 1]);
                        ok &= side_of(&r, q.x, q.y).is_some();
                    }
                }
                if (s == 0 && l.source.is_none()) || (s == last && l.target.is_none()) {
                    ok = false; // ends on a line: keep it there
                }
                // Never into a shape the stretch was not already in.
                if ok {
                    let (a, b) = (l.points[s], l.points[s + 1]);
                    let (na, nb) = (shift(a), shift(b));
                    ok = !shapes.iter().any(|r| {
                        let inner = inflate(r, -1.0);
                        segment_hits(na, nb, &inner) && !segment_hits(a, b, &inner)
                    });
                }
                if ok {
                    l.points[s] = shift(l.points[s]);
                    l.points[s + 1] = shift(l.points[s + 1]);
                }
            }
        }
    }
}

/// How tidy a scene's lines are: crossings between lines, lines passing
/// through shapes they do not join, and bends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quality {
    pub crossings: usize,
    pub through_shapes: usize,
    pub bends: usize,
    /// Pairs of lines that run on top of each other for a stretch.
    pub overlaps: usize,
}

/// Measure a scene. A line "passes through" a shape when it enters the
/// inside of a box that is neither of its ends nor holds one of them.
pub fn quality(items: &[Item], ends: &dyn Fn(&crate::ObjectId) -> Vec<crate::ObjectId>) -> Quality {
    let boxes: Vec<(&crate::ObjectId, Rect)> = items
        .iter()
        .filter_map(|i| match i {
            Item::Box { id, rect, .. } => Some((id, *rect)),
            _ => None,
        })
        .collect();
    let lines: Vec<(&crate::ObjectId, &Vec<Point>)> = items
        .iter()
        .filter_map(|i| match i {
            Item::Line { id, points, .. } => Some((id, points)),
            _ => None,
        })
        .collect();
    let mut q = Quality::default();
    for (id, pts) in &lines {
        q.bends += pts.len().saturating_sub(2);
        let skip = ends(id);
        for (bid, r) in &boxes {
            if skip.contains(bid) {
                continue;
            }
            let inner = inflate(r, -2.0);
            if pts.windows(2).any(|w| segment_hits(w[0], w[1], &inner)) {
                q.through_shapes += 1;
            }
        }
    }
    for a in 0..lines.len() {
        for b in a + 1..lines.len() {
            let shared = lines[a].1.windows(2).any(|s| {
                lines[b].1.windows(2).any(|t| {
                    let flat = |p: &[Point]| (p[0].y - p[1].y).abs() < 0.01;
                    let upright = |p: &[Point]| (p[0].x - p[1].x).abs() < 0.01;
                    let span = |lo: f64, hi: f64, c: f64, d: f64| {
                        lo.max(c.min(d)) < hi.min(c.max(d)) - 2.0
                    };
                    (flat(s)
                        && flat(t)
                        && (s[0].y - t[0].y).abs() < 2.0
                        && span(s[0].x.min(s[1].x), s[0].x.max(s[1].x), t[0].x, t[1].x))
                        || (upright(s)
                            && upright(t)
                            && (s[0].x - t[0].x).abs() < 2.0
                            && span(s[0].y.min(s[1].y), s[0].y.max(s[1].y), t[0].y, t[1].y))
                })
            });
            if shared {
                q.overlaps += 1;
            }
            for s in lines[a].1.windows(2) {
                for t in lines[b].1.windows(2) {
                    if proper_cross(s[0], s[1], t[0], t[1]) {
                        q.crossings += 1;
                    }
                }
            }
        }
    }
    q
}

/// [`quality`] for a view's scene: a line may pass into its own ends
/// (following lines that end on lines) and every shape holding one.
pub fn view_quality(scene: &crate::Scene, v: &motif_model::view::View) -> Quality {
    quality(&scene.items, &|id| line_ends(v, id))
}

/// The shapes a line may pass into: its ends (following lines that end on
/// lines) and every shape holding one of them.
pub fn line_ends(v: &motif_model::view::View, id: &crate::ObjectId) -> Vec<crate::ObjectId> {
    let conns = v.connections();
    let parent = crate::parents(v);
    let mut out = vec![];
    let mut todo = vec![id.clone()];
    let mut seen = std::collections::HashSet::new();
    while let Some(l) = todo.pop() {
        if !seen.insert(l.clone()) {
            continue;
        }
        let Some(c) = conns.iter().find(|c| c.id == l) else {
            continue;
        };
        for e in [&c.source, &c.target] {
            if conns.iter().any(|x| &x.id == e) {
                todo.push(e.clone());
                continue;
            }
            let mut cur = Some(e);
            while let Some(x) = cur {
                out.push(x.clone());
                cur = parent.get(x);
            }
        }
    }
    out
}

fn segment_hits(a: Point, b: Point, r: &Rect) -> bool {
    // Liang-Barsky clip.
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let mut t0: f64 = 0.0;
    let mut t1: f64 = 1.0;
    for (p, q) in [
        (-dx, a.x - r.x),
        (dx, r.x + r.w - a.x),
        (-dy, a.y - r.y),
        (dy, r.y + r.h - a.y),
    ] {
        if p.abs() < 1e-9 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    t1 - t0 > 1e-6
}

fn proper_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let cross =
        |o: Point, p: Point, q: Point| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    d1 * d2 < -1e-6 && d3 * d4 < -1e-6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    fn orthogonal(p: &[Point]) -> bool {
        p.windows(2)
            .all(|w| (w[0].x - w[1].x).abs() < 0.01 || (w[0].y - w[1].y).abs() < 0.01)
    }

    #[test]
    fn facing_shapes_are_joined_by_a_straight_line() {
        let (a, b) = (r(0.0, 0.0, 100.0, 50.0), r(0.0, 200.0, 100.0, 50.0));
        let p = Router::new()
            .route(End::Rect(a), End::Rect(b), &[])
            .unwrap();
        assert_eq!(p.len(), 2, "{p:?}");
        assert_eq!(p[0], Point { x: 50.0, y: 50.0 });
        assert_eq!(p[1], Point { x: 50.0, y: 200.0 });
    }

    #[test]
    fn a_line_goes_round_a_shape_in_its_way() {
        let (a, b) = (r(0.0, 0.0, 100.0, 50.0), r(0.0, 300.0, 100.0, 50.0));
        let wall = r(-20.0, 120.0, 140.0, 60.0);
        let p = Router::new()
            .route(End::Rect(a), End::Rect(b), &[wall])
            .unwrap();
        assert!(orthogonal(&p), "{p:?}");
        assert!(
            !p.windows(2).any(|w| segment_hits(w[0], w[1], &wall)),
            "{p:?} goes through the wall"
        );
    }

    #[test]
    fn a_second_line_avoids_crossing_the_first() {
        let mut router = Router::new();
        let a = r(0.0, 0.0, 80.0, 40.0);
        let b = r(300.0, 0.0, 80.0, 40.0);
        let c = r(150.0, -150.0, 80.0, 40.0);
        let d = r(150.0, 150.0, 80.0, 40.0);
        let ab = router.route(End::Rect(a), End::Rect(b), &[c, d]).unwrap();
        // c to d must cross a-b somewhere (a and b sit either side); but a
        // line from c to a should not.
        let ca = router.route(End::Rect(c), End::Rect(a), &[b, d]).unwrap();
        let crossings = ab
            .windows(2)
            .flat_map(|s| {
                ca.windows(2)
                    .map(move |t| proper_cross(s[0], s[1], t[0], t[1]))
            })
            .filter(|x| *x)
            .count();
        assert_eq!(crossings, 0, "{ab:?} / {ca:?}");
    }

    #[test]
    fn shared_stretches_are_pulled_apart() {
        let mut a = vec![
            Point { x: 0.0, y: 0.0 },
            Point { x: 0.0, y: 50.0 },
            Point { x: 100.0, y: 50.0 },
            Point { x: 100.0, y: 100.0 },
        ];
        let mut b = vec![
            Point { x: 10.0, y: 0.0 },
            Point { x: 10.0, y: 50.0 },
            Point { x: 120.0, y: 50.0 },
            Point { x: 120.0, y: 100.0 },
        ];
        nudge(
            &mut [
                Nudged {
                    points: &mut a,
                    source: None,
                    target: None,
                    fixed: false,
                },
                Nudged {
                    points: &mut b,
                    source: None,
                    target: None,
                    fixed: false,
                },
            ],
            &[],
        );
        assert!((a[1].y - b[1].y).abs() >= 4.0, "{a:?} {b:?}");
        assert!(orthogonal(&a) && orthogonal(&b));
    }
}
