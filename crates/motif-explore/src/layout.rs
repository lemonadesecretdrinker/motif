//! Where Lens puts things. Orbit rings elements by distance from the centre;
//! Layers stacks them by ArchiMate layer; Depth lifts the orbit into 3D,
//! one floor per layer; a route is laid out as a spine.
//! Flow is the diagram views' own automatic layout (layered, cutting
//! crossings), so Lens arranges as a view's "Arrange Automatically" does.
//! Coordinates are box centres, y growing downwards. In Depth, `at` is the
//! position on the element's floor and `levels` says how high each floor is.
//!
//! With nesting on ([`Session::nest`]), an element that another is made
//! of, groups or is assigned to is drawn inside it, as in Archi: nesting
//! always stands for a relationship the model has, and that line is not
//! drawn. The layouts then place the outermost boxes, each sized round
//! what it holds.

use crate::session::{ends, Mode, Session};
use crate::{Edge, Graph, Kind, Layer, Node};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement {
    Orbit,
    Layers,
    /// The orbit in 3D: each layer is a floor, stacked with Motivation at
    /// the top and Implementation at the bottom.
    Depth,
    /// The diagram views' automatic layout: left to right along the
    /// relationships, ordered to cut crossings, nesting kept.
    Flow,
}

#[derive(Clone, Copy, Debug)]
pub struct BoxSize {
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Placement {
    /// Centre of each shown element.
    pub at: HashMap<Node, (f64, f64)>,
    /// Orbit rings around the centre, as (x radius, y radius).
    pub rings: Vec<(f64, f64)>,
    /// Layer bands, as (layer, centre y, band height).
    pub bands: Vec<(Layer, f64, f64)>,
    /// In Depth, each shown layer's floor height, highest first.
    pub levels: Vec<(Layer, f64)>,
    /// Size of each box that differs from the usual one: those that hold
    /// nested elements.
    pub size: HashMap<Node, (f64, f64)>,
    /// The element each nested element is drawn inside.
    pub parent: HashMap<Node, Node>,
}

impl Placement {
    /// How high an element's floor is, in Depth.
    pub fn height(&self, layer: Layer) -> f64 {
        self.levels
            .iter()
            .find(|(l, _)| *l == layer)
            .map(|(_, h)| *h)
            .unwrap_or(0.0)
    }

    /// The box size of `n`.
    pub fn box_of(&self, n: Node, size: BoxSize) -> (f64, f64) {
        self.size.get(&n).copied().unwrap_or((size.w, size.h))
    }

    /// Whether `a` and `b` are drawn one inside the other, directly.
    pub fn nested_pair(&self, a: Node, b: Node) -> bool {
        self.parent.get(&a) == Some(&b) || self.parent.get(&b) == Some(&a)
    }

    /// How many boxes up `n` sits: 0 at the top level.
    pub fn depth_of(&self, n: Node) -> usize {
        let mut d = 0;
        let mut cur = n;
        while let Some(&p) = self.parent.get(&cur) {
            d += 1;
            cur = p;
        }
        d
    }
}

/// Room for a holding box's name above what it holds.
pub const NEST_TITLE: f64 = 28.0;
/// Room round nested elements inside their box.
pub const NEST_PAD: f64 = 12.0;
const NEST_GAP: f64 = 14.0;
/// Nested elements sit in rows of at most this many.
const NEST_COLS: usize = 3;

/// Which shown elements are drawn inside which, when nesting is on:
/// "made of", "groups" and "assigned to", whole or holder outside, as in
/// Archi. Each element sits in one box only, the strongest tie first, and
/// never inside itself. In Layers both must be in the same layer, so the
/// bands still hold; 3D and routes do not nest.
pub fn nesting(g: &Graph, s: &Session, arrangement: Arrangement) -> HashMap<Node, Node> {
    let mut parent = HashMap::new();
    if !s.nest || arrangement == Arrangement::Depth || matches!(s.mode, Mode::Route { .. }) {
        return parent;
    }
    let mut ties: Vec<(u8, Node, Node)> = s
        .edges(g)
        .into_iter()
        .filter_map(|e| match e {
            Edge::Direct(r) => Some(g.rel(r)),
            Edge::Via { .. } => None,
        })
        .filter_map(|r| {
            let rank = match r.kind {
                Kind::Composition => 0,
                Kind::Aggregation => 1,
                Kind::Assignment => 2,
                _ => return None,
            };
            (r.source != r.target).then_some((rank, r.source, r.target))
        })
        .filter(|(_, p, c)| {
            arrangement != Arrangement::Layers || g.node(*p).layer == g.node(*c).layer
        })
        .collect();
    ties.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| g.node(a.1).name.cmp(&g.node(b.1).name))
            .then_with(|| g.node(a.2).name.cmp(&g.node(b.2).name))
            .then(a.1.cmp(&b.1))
            .then(a.2.cmp(&b.2))
    });
    for (_, p, c) in ties {
        if parent.contains_key(&c) {
            continue;
        }
        // No loops: the holder may not sit inside what it would hold.
        let mut cur = Some(p);
        let mut looped = false;
        while let Some(x) = cur {
            if x == c {
                looped = true;
                break;
            }
            cur = parent.get(&x).copied();
        }
        if !looped {
            parent.insert(c, p);
        }
    }
    parent
}

/// The outermost boxes, their sizes and where nested elements sit
/// relative to the centre of the outermost box that holds them.
struct Blocks {
    parent: HashMap<Node, Node>,
    roots: BTreeSet<Node>,
    size: HashMap<Node, (f64, f64)>,
    offset: HashMap<Node, (f64, f64)>,
    root_of: HashMap<Node, Node>,
}

impl Blocks {
    fn new(g: &Graph, s: &Session, parent: HashMap<Node, Node>, size: BoxSize) -> Blocks {
        let mut kids: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
        for (&c, &p) in &parent {
            kids.entry(p).or_default().push(c);
        }
        for v in kids.values_mut() {
            v.sort_by(|a, b| {
                let (na, nb) = (g.node(*a), g.node(*b));
                na.ty
                    .local_name()
                    .cmp(nb.ty.local_name())
                    .then_with(|| na.name.cmp(&nb.name))
                    .then(a.cmp(b))
            });
        }
        let mut b = Blocks {
            roots: s
                .shown
                .iter()
                .copied()
                .filter(|n| !parent.contains_key(n))
                .collect(),
            parent,
            size: HashMap::new(),
            offset: HashMap::new(),
            root_of: HashMap::new(),
        };
        let roots: Vec<Node> = b.roots.iter().copied().collect();
        for r in roots {
            b.measure(g, r, &kids, size);
            b.settle(r, r, (0.0, 0.0), &kids);
        }
        b
    }

    /// Size `n` round what it holds, and place its contents relative to
    /// its centre.
    fn measure(
        &mut self,
        g: &Graph,
        n: Node,
        kids: &BTreeMap<Node, Vec<Node>>,
        size: BoxSize,
    ) -> (f64, f64) {
        let Some(list) = kids.get(&n) else {
            return (size.w, size.h);
        };
        let sizes: Vec<(Node, (f64, f64))> = list
            .iter()
            .map(|&c| (c, self.measure(g, c, kids, size)))
            .collect();
        let rows: Vec<&[(Node, (f64, f64))]> = sizes.chunks(NEST_COLS).collect();
        let row_w = |r: &[(Node, (f64, f64))]| {
            r.iter().map(|(_, (w, _))| w).sum::<f64>() + NEST_GAP * (r.len() as f64 - 1.0)
        };
        let row_h = |r: &[(Node, (f64, f64))]| r.iter().map(|(_, (_, h))| *h).fold(0.0, f64::max);
        let inner_w = rows.iter().map(|r| row_w(r)).fold(0.0, f64::max);
        let inner_h =
            rows.iter().map(|r| row_h(r)).sum::<f64>() + NEST_GAP * (rows.len() as f64 - 1.0);
        // Wide enough for the holder's name on one line, as near as text
        // can be guessed without the font.
        let name = g.node(n).name.chars().count() as f64 * 6.8 + 2.0 * NEST_PAD;
        let w = (inner_w + 2.0 * NEST_PAD).max(size.w).max(name);
        let h = NEST_TITLE + inner_h + NEST_PAD;
        let mut y = -h / 2.0 + NEST_TITLE;
        for r in rows {
            let mut x = -row_w(r) / 2.0;
            let rh = row_h(r);
            for (c, (cw, _)) in r {
                self.offset.insert(*c, (x + cw / 2.0, y + rh / 2.0));
                x += cw + NEST_GAP;
            }
            y += rh + NEST_GAP;
        }
        self.size.insert(n, (w, h));
        (w, h)
    }

    /// Turn offsets from each parent's centre into offsets from the root's.
    fn settle(&mut self, n: Node, root: Node, at: (f64, f64), kids: &BTreeMap<Node, Vec<Node>>) {
        self.root_of.insert(n, root);
        if n != root {
            self.offset.insert(n, at);
        }
        for &c in kids.get(&n).into_iter().flatten() {
            let o = self.offset.get(&c).copied().unwrap_or((0.0, 0.0));
            self.settle(c, root, (at.0 + o.0, at.1 + o.1), kids);
        }
    }

    fn root(&self, n: Node) -> Node {
        self.root_of.get(&n).copied().unwrap_or(n)
    }

    fn width(&self, n: Node, size: BoxSize) -> f64 {
        self.size.get(&n).map_or(size.w, |s| s.0)
    }

    fn height(&self, n: Node, size: BoxSize) -> f64 {
        self.size.get(&n).map_or(size.h, |s| s.1)
    }

    /// Put nested elements where their outermost box now is, and record
    /// sizes and parents on the placement.
    fn finish(self, mut p: Placement) -> Placement {
        for (&n, &(dx, dy)) in &self.offset {
            if let Some(&(x, y)) = p.at.get(&self.root(n)) {
                p.at.insert(n, (x + dx, y + dy));
            }
        }
        p.size = self.size;
        p.parent = self.parent;
        p
    }
}

/// Rings are flattened a little so wide boxes fit a wide window.
const SQUASH: f64 = 0.82;

pub fn place(g: &Graph, s: &Session, arrangement: Arrangement, size: BoxSize) -> Placement {
    let parent = nesting(g, s, arrangement);
    match (&s.mode, arrangement) {
        (Mode::Route { .. }, Arrangement::Depth) => lift(g, s, spine(s, size), size),
        (Mode::Route { .. }, _) => spine(s, size),
        (_, Arrangement::Flow) => flow(g, s, parent, size),
        (_, Arrangement::Layers) => {
            let b = Blocks::new(g, s, parent, size);
            let p = layers(g, s, &b, size);
            b.finish(p)
        }
        (_, Arrangement::Orbit) => {
            let b = Blocks::new(g, s, parent, size);
            let p = orbit(g, s, &b, size);
            b.finish(p)
        }
        (_, Arrangement::Depth) => {
            let b = Blocks::new(g, s, HashMap::new(), size);
            lift(g, s, orbit(g, s, &b, size), size)
        }
    }
}

/// The diagram views' automatic layout over what Lens shows.
fn flow(g: &Graph, s: &Session, parent: HashMap<Node, Node>, size: BoxSize) -> Placement {
    use motif_layout::{Edge as LEdge, Graph as LGraph, LayoutEngine, Node as LNode};
    let mut kids: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    for (&c, &p) in &parent {
        kids.entry(p).or_default().push(c);
    }
    let key = |n: Node| motif_model::ObjectId(format!("n{n}"));
    fn node(
        n: Node,
        kids: &BTreeMap<Node, Vec<Node>>,
        size: BoxSize,
        key: &dyn Fn(Node) -> motif_model::ObjectId,
    ) -> LNode {
        LNode {
            id: key(n),
            width: size.w,
            height: size.h,
            children: kids
                .get(&n)
                .into_iter()
                .flatten()
                .map(|c| node(*c, kids, size, key))
                .collect(),
        }
    }
    let lg = LGraph {
        nodes: s
            .shown
            .iter()
            .filter(|n| !parent.contains_key(n))
            .map(|n| node(*n, &kids, size, &key))
            .collect(),
        edges: s
            .edges(g)
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let (a, b) = ends(g, e);
                (a != b && parent.get(&a) != Some(&b) && parent.get(&b) != Some(&a)).then(|| {
                    LEdge {
                        id: motif_model::ObjectId(format!("e{i}")),
                        source: key(a),
                        target: key(b),
                    }
                })
            })
            .collect(),
    };
    let mut options = motif_layout::LayoutOptions::new();
    options.insert(motif_layout::options::DIRECTION.into(), "RIGHT".into());
    options.insert(motif_layout::options::NODE_SPACING.into(), "28".into());
    options.insert(motif_layout::options::LAYER_SPACING.into(), "70".into());
    let Ok(laid) = motif_layout::Layered.layout(&lg, &options) else {
        let b = Blocks::new(g, s, parent, size);
        let p = layers(g, s, &b, size);
        return b.finish(p);
    };
    // Positions come relative to each parent's corner: add them up.
    let mut at = HashMap::new();
    let mut sizes = HashMap::new();
    fn walk(
        n: Node,
        corner: (f64, f64),
        kids: &BTreeMap<Node, Vec<Node>>,
        laid: &motif_layout::Placement,
        key: &dyn Fn(Node) -> motif_model::ObjectId,
        at: &mut HashMap<Node, (f64, f64)>,
        sizes: &mut HashMap<Node, (f64, f64)>,
    ) {
        let Some(&(x, y, w, h)) = laid.nodes.get(&key(n)) else {
            return;
        };
        let (x, y) = (corner.0 + x, corner.1 + y);
        at.insert(n, (x + w / 2.0, y + h / 2.0));
        if kids.contains_key(&n) {
            sizes.insert(n, (w, h));
        }
        for &c in kids.get(&n).into_iter().flatten() {
            walk(c, (x, y), kids, laid, key, at, sizes);
        }
    }
    for &n in s.shown.iter().filter(|n| !parent.contains_key(n)) {
        walk(n, (0.0, 0.0), &kids, &laid, &key, &mut at, &mut sizes);
    }
    // Centre on the centre element, as the other layouts do.
    if let Some(&(cx, cy)) = at.get(&s.centre) {
        for v in at.values_mut() {
            v.0 -= cx;
            v.1 -= cy;
        }
    }
    Placement {
        at,
        size: sizes,
        parent,
        ..Placement::default()
    }
}

/// Give each shown layer a floor, evenly spaced and centred on zero.
fn lift(g: &Graph, s: &Session, mut p: Placement, size: BoxSize) -> Placement {
    let mut present: Vec<Layer> = s.shown.iter().map(|n| g.node(*n).layer).collect();
    present.sort();
    present.dedup();
    // A floor is seen at a slant, which squeezes it front to back, so give
    // the orbit back its full depth (and a little more).
    for v in p.at.values_mut() {
        v.1 *= 1.25 / SQUASH;
    }
    p.rings.clear();
    // Floors far enough apart that, seen at a slant, they hardly overlap.
    let extent =
        p.at.values()
            .map(|(x, y)| x.abs().max(y.abs()))
            .fold(0.0f64, f64::max);
    let step = (size.h * 6.0).max(extent * 0.55);
    let mid = (present.len() as f64 - 1.0) / 2.0;
    p.levels = present
        .into_iter()
        .enumerate()
        .map(|(i, l)| (l, (mid - i as f64) * step))
        .collect();
    p.bands.clear();
    p
}

/// Who each outermost box is tied to, through anything it holds.
fn neighbours(g: &Graph, s: &Session, b: &Blocks) -> HashMap<Node, Vec<Node>> {
    let mut nb: HashMap<Node, Vec<Node>> = b.roots.iter().map(|n| (*n, vec![])).collect();
    for e in s.edges(g) {
        let (a, c) = ends(g, &e);
        let (a, b) = (b.root(a), b.root(c));
        if a != b {
            nb.entry(a).or_default().push(b);
            nb.entry(b).or_default().push(a);
        }
    }
    for v in nb.values_mut() {
        v.sort();
        v.dedup();
    }
    nb
}

fn rings_of(
    g: &Graph,
    s: &Session,
    b: &Blocks,
    nb: &HashMap<Node, Vec<Node>>,
) -> HashMap<Node, usize> {
    let centre = b.root(s.centre);
    if let Mode::Impact(i) = &s.mode {
        // A box sits on the ring of the nearest thing it holds.
        let mut d: HashMap<Node, usize> = HashMap::new();
        for (&n, &k) in &i.steps {
            let r = b.root(n);
            let e = d.entry(r).or_insert(k);
            *e = (*e).min(k);
        }
        d.insert(centre, 0);
        let far = d.values().max().copied().unwrap_or(0);
        for &n in &b.roots {
            d.entry(n).or_insert(far + 1);
        }
        return d;
    }
    let mut d = HashMap::from([(centre, 0usize)]);
    let mut q = VecDeque::from([centre]);
    while let Some(n) = q.pop_front() {
        let next = d[&n] + 1;
        for &o in nb.get(&n).into_iter().flatten() {
            if let std::collections::hash_map::Entry::Vacant(e) = d.entry(o) {
                e.insert(next);
                q.push_back(o);
            }
        }
    }
    let far = d.values().max().copied().unwrap_or(0);
    for &n in &b.roots {
        d.entry(n).or_insert(far + 1);
    }
    let _ = g;
    d
}

fn orbit(g: &Graph, s: &Session, b: &Blocks, size: BoxSize) -> Placement {
    let nb = neighbours(g, s, b);
    let ring_of = rings_of(g, s, b, &nb);
    let centre = b.root(s.centre);
    let mut rings: BTreeMap<usize, Vec<Node>> = BTreeMap::new();
    for (&n, &k) in &ring_of {
        if b.roots.contains(&n) {
            rings.entry(k).or_default().push(n);
        }
    }
    let mut at = HashMap::from([(centre, (0.0, 0.0))]);
    let mut angle: HashMap<Node, f64> = HashMap::from([(centre, 0.0)]);
    let mut radii = vec![];
    let mut prev_r = 0.0f64;
    let (mut prev_w, mut prev_h) = (b.width(centre, size), b.height(centre, size));
    let tau = std::f64::consts::TAU;
    for (&k, ring) in rings.iter_mut() {
        if k == 0 {
            continue;
        }
        // Rings keep clear of the one inside, however big its boxes.
        let wmax = ring
            .iter()
            .map(|n| b.width(*n, size))
            .fold(size.w, f64::max);
        let hmax = ring
            .iter()
            .map(|n| b.height(*n, size))
            .fold(size.h, f64::max);
        let around: f64 = ring.iter().map(|n| b.width(*n, size) + 26.0).sum();
        let r = (k as f64 * (size.w + 60.0))
            .max(prev_r + size.h * 3.2)
            .max(prev_r + (prev_h + hmax) / 2.0 + size.h * 2.2)
            .max(prev_r + (prev_w + wmax) / 2.0 + 40.0)
            .max(around / tau);
        prev_r = r;
        prev_w = wmax;
        prev_h = hmax;
        radii.push((r, r * SQUASH));
        let mut want: Vec<(Node, f64)> = if k == 1 {
            ring.sort_by(|a, b| {
                let (na, nb_) = (g.node(*a), g.node(*b));
                na.layer
                    .cmp(&nb_.layer)
                    .then_with(|| na.ty.local_name().cmp(nb_.ty.local_name()))
                    .then_with(|| na.name.cmp(&nb_.name))
            });
            ring.iter()
                .enumerate()
                .map(|(i, n)| (*n, -tau / 4.0 + i as f64 * tau / ring.len() as f64))
                .collect()
        } else {
            let mut w: Vec<(Node, f64)> = ring
                .iter()
                .map(|n| {
                    let (mut sx, mut sy, mut c) = (0.0, 0.0, 0);
                    for o in nb.get(n).into_iter().flatten() {
                        if ring_of.get(o) == Some(&(k - 1)) {
                            if let Some(a) = angle.get(o) {
                                sx += a.cos();
                                sy += a.sin();
                                c += 1;
                            }
                        }
                    }
                    (*n, if c > 0 { sy.atan2(sx) } else { 0.0 })
                })
                .collect();
            w.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            let gap = (ring
                .iter()
                .map(|n| b.width(*n, size))
                .fold(size.w, f64::max)
                + 20.0)
                / r;
            if w.len() as f64 * gap >= tau {
                let start = w[0].1;
                let n = w.len() as f64;
                for (i, x) in w.iter_mut().enumerate() {
                    x.1 = start + i as f64 * tau / n;
                }
            } else {
                for i in 1..w.len() {
                    if w[i].1 < w[i - 1].1 + gap {
                        w[i].1 = w[i - 1].1 + gap;
                    }
                }
                let last = w.len() - 1;
                let over = w[last].1 - (w[0].1 + tau - gap);
                if over > 0.0 && last > 0 {
                    for (i, x) in w.iter_mut().enumerate() {
                        x.1 -= over * i as f64 / last as f64;
                    }
                }
            }
            w
        };
        for (n, a) in want.drain(..) {
            angle.insert(n, a);
            at.insert(n, (a.cos() * r, a.sin() * r * SQUASH));
        }
    }
    Placement {
        at,
        rings: radii,
        ..Placement::default()
    }
}

fn layers(g: &Graph, s: &Session, b: &Blocks, size: BoxSize) -> Placement {
    let nb = neighbours(g, s, b);
    let mut rows: BTreeMap<Layer, Vec<Node>> = BTreeMap::new();
    for &n in &b.roots {
        rows.entry(g.node(n).layer).or_default().push(n);
    }
    for row in rows.values_mut() {
        row.sort_by(|a, b| {
            let (na, nb_) = (g.node(*a), g.node(*b));
            na.ty
                .local_name()
                .cmp(nb_.ty.local_name())
                .then_with(|| na.name.cmp(&nb_.name))
        });
    }
    const GAP: f64 = 28.0;
    let w = |n: &Node| b.width(*n, size);
    let mut x: HashMap<Node, f64> = HashMap::new();
    // Boxes side by side, centred on zero, each as wide as it is.
    let place_row = |row: &[Node], x: &mut HashMap<Node, f64>| {
        let total: f64 = row.iter().map(|n| w(n) + GAP).sum::<f64>() - GAP;
        let mut cur = -total / 2.0;
        for n in row {
            x.insert(*n, cur + w(n) / 2.0);
            cur += w(n) + GAP;
        }
    };
    for row in rows.values() {
        place_row(row, &mut x);
    }
    let keys: Vec<Layer> = rows.keys().copied().collect();
    // Barycentre sweeps down and up, ordering each row by its links to others.
    for it in 0..6 {
        let order: Vec<Layer> = if it % 2 == 0 {
            keys.clone()
        } else {
            keys.iter().rev().copied().collect()
        };
        for l in order {
            let row = rows.get_mut(&l).unwrap();
            let key: HashMap<Node, f64> = row
                .iter()
                .map(|n| {
                    let os: Vec<f64> = nb
                        .get(n)
                        .into_iter()
                        .flatten()
                        .filter(|o| g.node(**o).layer != l)
                        .map(|o| x[o])
                        .collect();
                    let k = if os.is_empty() {
                        x[n]
                    } else {
                        os.iter().sum::<f64>() / os.len() as f64
                    };
                    (*n, k)
                })
                .collect();
            row.sort_by(|a, b| key[a].total_cmp(&key[b]).then(a.cmp(b)));
            place_row(row, &mut x);
        }
    }
    // Long rows wrap onto more lines within their band, keeping order.
    let most = 8.0 * (size.w + GAP);
    let gap = size.h * 1.1;
    let mut at = HashMap::new();
    let mut bands = vec![];
    let mut top = 0.0;
    for (l, row) in rows.iter() {
        let mut lines: Vec<Vec<Node>> = vec![vec![]];
        let mut used = 0.0;
        for n in row {
            let take = w(n) + GAP;
            let line = lines.last_mut().unwrap();
            if !line.is_empty() && used + take > most {
                lines.push(vec![*n]);
                used = take;
            } else {
                line.push(*n);
                used += take;
            }
        }
        let single = lines.len() == 1;
        let mut y = top + size.h * 0.3;
        for line in &lines {
            let tall = line
                .iter()
                .map(|n| b.height(*n, size))
                .fold(size.h, f64::max);
            let line_h = tall + size.h * 0.7;
            // A single line keeps its barycentre spacing; wrapped lines are packed.
            let mut packed = HashMap::new();
            if !single {
                place_row(line, &mut packed);
            }
            for n in line {
                let x_at = if single { x[n] } else { packed[n] };
                at.insert(*n, (x_at, y + line_h / 2.0));
            }
            y += line_h;
        }
        let band_h = y - top + size.h * 0.3;
        bands.push((*l, top + band_h / 2.0, band_h));
        top += band_h + gap;
    }
    Placement {
        at,
        bands,
        ..Placement::default()
    }
}

fn spine(s: &Session, size: BoxSize) -> Placement {
    let Mode::Route { routes, pick, .. } = &s.mode else {
        return Placement::default();
    };
    let mut at = HashMap::new();
    let longest = routes.iter().map(|r| r.len()).max().unwrap_or(0) as f64;
    let step = size.w + 64.0;
    // The picked route runs straight; the others bow above and below it.
    let mut order: Vec<usize> = vec![*pick];
    order.extend((0..routes.len()).filter(|i| i != pick));
    let mut used: HashSet<Node> = HashSet::new();
    for (k, &ri) in order.iter().enumerate() {
        let r = &routes[ri];
        let ids: Vec<Node> = std::iter::once(r[0].from)
            .chain(r.iter().map(|s| s.to))
            .collect();
        let off = if k == 0 {
            0.0
        } else {
            let lane = k.div_ceil(2) as f64;
            if k % 2 == 1 {
                -lane
            } else {
                lane
            }
        } * size.h
            * 2.4;
        let last = ids.len() - 1;
        for (i, n) in ids.into_iter().enumerate() {
            if used.insert(n) {
                let y = if i == 0 || i == last { 0.0 } else { off };
                at.insert(n, ((i as f64 - longest / 2.0) * step, y));
            }
        }
    }
    Placement {
        at,
        ..Placement::default()
    }
}
