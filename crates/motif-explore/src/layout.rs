//! Where Lens puts things. Orbit rings elements by distance from the centre;
//! Layers stacks them by ArchiMate layer; Depth lifts the orbit into 3D,
//! one floor per layer; a route is laid out as a spine.
//! Coordinates are box centres, y growing downwards. In Depth, `at` is the
//! position on the element's floor and `levels` says how high each floor is.

use crate::session::{ends, Mode, Session};
use crate::{Graph, Layer, Node};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement {
    Orbit,
    Layers,
    /// The orbit in 3D: each layer is a floor, stacked with Motivation at
    /// the top and Implementation at the bottom.
    Depth,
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
}

/// Rings are flattened a little so wide boxes fit a wide window.
const SQUASH: f64 = 0.82;

pub fn place(g: &Graph, s: &Session, arrangement: Arrangement, size: BoxSize) -> Placement {
    match (&s.mode, arrangement) {
        (Mode::Route { .. }, Arrangement::Depth) => lift(g, s, spine(s, size), size),
        (Mode::Route { .. }, _) => spine(s, size),
        (_, Arrangement::Layers) => layers(g, s, size),
        (_, Arrangement::Orbit) => orbit(g, s, size),
        (_, Arrangement::Depth) => lift(g, s, orbit(g, s, size), size),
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

fn neighbours(g: &Graph, s: &Session) -> HashMap<Node, Vec<Node>> {
    let mut nb: HashMap<Node, Vec<Node>> = s.shown.iter().map(|n| (*n, vec![])).collect();
    for e in s.edges(g) {
        let (a, b) = ends(g, &e);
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

fn rings_of(g: &Graph, s: &Session, nb: &HashMap<Node, Vec<Node>>) -> HashMap<Node, usize> {
    if let Mode::Impact(i) = &s.mode {
        return i.steps.clone();
    }
    let mut d = HashMap::from([(s.centre, 0usize)]);
    let mut q = VecDeque::from([s.centre]);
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
    for &n in &s.shown {
        d.entry(n).or_insert(far + 1);
    }
    let _ = g;
    d
}

fn orbit(g: &Graph, s: &Session, size: BoxSize) -> Placement {
    let nb = neighbours(g, s);
    let ring_of = rings_of(g, s, &nb);
    let mut rings: BTreeMap<usize, Vec<Node>> = BTreeMap::new();
    for (&n, &k) in &ring_of {
        if s.shown.contains(&n) {
            rings.entry(k).or_default().push(n);
        }
    }
    let mut at = HashMap::from([(s.centre, (0.0, 0.0))]);
    let mut angle: HashMap<Node, f64> = HashMap::from([(s.centre, 0.0)]);
    let mut radii = vec![];
    let mut prev_r = 0.0f64;
    let tau = std::f64::consts::TAU;
    for (&k, ring) in rings.iter_mut() {
        if k == 0 {
            continue;
        }
        let r = (k as f64 * (size.w + 60.0))
            .max(prev_r + size.h * 3.2)
            .max(ring.len() as f64 * (size.w + 26.0) / tau);
        prev_r = r;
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
            let gap = (size.w + 20.0) / r;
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
        bands: vec![],
        levels: vec![],
    }
}

fn layers(g: &Graph, s: &Session, size: BoxSize) -> Placement {
    let nb = neighbours(g, s);
    let mut rows: BTreeMap<Layer, Vec<Node>> = BTreeMap::new();
    for &n in &s.shown {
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
    let step = size.w + 28.0;
    let mut x: HashMap<Node, f64> = HashMap::new();
    let place_row = |row: &[Node], x: &mut HashMap<Node, f64>| {
        let half = (row.len() as f64 - 1.0) / 2.0;
        for (i, n) in row.iter().enumerate() {
            x.insert(*n, (i as f64 - half) * step);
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
    const PER_LINE: usize = 8;
    let line_h = size.h * 1.7;
    let gap = size.h * 1.1;
    let mut at = HashMap::new();
    let mut bands = vec![];
    let mut top = 0.0;
    for (l, row) in rows.iter() {
        let lines: Vec<&[Node]> = row.chunks(PER_LINE).collect();
        let band_h = lines.len() as f64 * line_h + size.h * 0.6;
        for (li, line) in lines.iter().enumerate() {
            let y = top + size.h * 0.3 + line_h * (li as f64 + 0.5);
            let half = (line.len() as f64 - 1.0) / 2.0;
            for (i, n) in line.iter().enumerate() {
                // A single line keeps its barycentre spacing; wrapped lines are packed.
                let x_at = if lines.len() == 1 {
                    x[n]
                } else {
                    (i as f64 - half) * step
                };
                at.insert(*n, (x_at, y));
            }
        }
        bands.push((*l, top + band_h / 2.0, band_h));
        top += band_h + gap;
    }
    Placement {
        at,
        rings: vec![],
        bands,
        levels: vec![],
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
        rings: vec![],
        bands: vec![],
        levels: vec![],
    }
}
