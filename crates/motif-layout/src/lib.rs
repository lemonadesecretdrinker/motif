//! Automatic layout.
//!
//! Engines sit behind [`LayoutEngine`] and take options under ELK's names
//! (`elk.algorithm`, `elk.direction`, `elk.spacing.nodeNode`...), so the
//! Eclipse Layout Kernel can be plugged in later, in-process or as a
//! service, without changing callers. Milestone 1 ships [`Layered`], a small
//! built-in layered layout that needs nothing external.
//!
//! Layout only moves shapes and drops bendpoints: it returns a new view to
//! apply with `Command::ReplaceView`, so it is undoable like any edit.

use motif_model::view::{Bounds, View, ViewObject};
use motif_model::ObjectId;
use std::collections::{BTreeMap, HashMap, HashSet};

/// ELK option names used by Motif.
pub mod options {
    pub const ALGORITHM: &str = "elk.algorithm";
    /// `RIGHT`, `LEFT`, `DOWN` or `UP`.
    pub const DIRECTION: &str = "elk.direction";
    pub const NODE_SPACING: &str = "elk.spacing.nodeNode";
    pub const LAYER_SPACING: &str = "elk.layered.spacing.nodeNodeBetweenLayers";
    pub const PADDING: &str = "elk.padding";
}

pub type LayoutOptions = BTreeMap<String, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: ObjectId,
    pub width: f64,
    pub height: f64,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub id: ObjectId,
    pub source: ObjectId,
    pub target: ObjectId,
}

/// The graph handed to an engine: nested nodes and the edges between them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Positions relative to each node's parent, as Archi stores them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placement {
    pub nodes: HashMap<ObjectId, (f64, f64, f64, f64)>,
}

#[derive(Debug, thiserror::Error)]
pub enum LayoutError {
    #[error("option `{key}`: `{value}` is not valid")]
    BadOption { key: String, value: String },
    #[error("layout engine failed: {0}")]
    Engine(String),
}

pub trait LayoutEngine: Send + Sync {
    /// The `elk.algorithm` value this engine answers to.
    fn id(&self) -> &str;
    fn layout(&self, graph: &Graph, options: &LayoutOptions) -> Result<Placement, LayoutError>;
}

/// The graph of a view: shapes as nodes (nested as on the view), lines
/// between shapes as edges. Lines ending on lines are left to the engine's
/// routing and not used for placement.
pub fn graph_of(view: &View) -> Graph {
    fn node(o: &ViewObject) -> Node {
        let b = o.bounds.clone().unwrap_or_default();
        let size = |v: Option<i32>, d: f64| v.filter(|v| *v > 0).map_or(d, f64::from);
        Node {
            id: o.id.clone(),
            width: size(b.width, 120.0),
            height: size(b.height, 55.0),
            children: o.children.iter().map(node).collect(),
        }
    }
    let shapes: HashSet<&ObjectId> = view.objects().iter().map(|o| &o.id).collect();
    Graph {
        nodes: view.children.iter().map(node).collect(),
        edges: view
            .connections()
            .into_iter()
            .filter(|c| shapes.contains(&c.source) && shapes.contains(&c.target))
            .map(|c| Edge {
                id: c.id.clone(),
                source: c.source.clone(),
                target: c.target.clone(),
            })
            .collect(),
    }
}

/// A copy of the view with shapes moved to their placement and bendpoints
/// cleared, since old bends no longer fit. Its lines are drawn Manhattan
/// style from then on, so they go round the shapes in their new places.
pub fn apply(view: &View, placement: &Placement) -> View {
    fn place(objs: &mut [ViewObject], p: &Placement) {
        for o in objs {
            if let Some(&(x, y, w, h)) = p.nodes.get(&o.id) {
                o.bounds = Some(Bounds {
                    x: Some(x.round() as i32),
                    y: Some(y.round() as i32),
                    width: Some(w.round() as i32),
                    height: Some(h.round() as i32),
                });
            }
            for c in &mut o.connections {
                c.bendpoints.clear();
            }
            place(&mut o.children, p);
        }
    }
    let mut v = view.clone();
    place(&mut v.children, placement);
    v.set_manhattan(true);
    v
}

/// Where a view's top level is a stack of containers (a Layered view's
/// layer groups), keep them stacked in their old order after a layout,
/// so the view still reads top to bottom. Each container keeps the
/// arrangement the layout gave its contents. Other views are left as laid.
pub fn keep_stack(before: &View, after: &mut View) {
    const GAP: i32 = 24;
    let old: HashMap<&ObjectId, Bounds> = before
        .children
        .iter()
        .map(|o| (&o.id, o.bounds.clone().unwrap_or_default()))
        .collect();
    let mut tops: Vec<(Bounds, usize)> = after
        .children
        .iter()
        .enumerate()
        .filter_map(|(i, o)| Some((old.get(&o.id)?.clone(), i)))
        .collect();
    if tops.len() < 2 || after.children.iter().any(|o| o.children.is_empty()) {
        return;
    }
    tops.sort_by_key(|(b, _)| (b.y.unwrap_or(0), b.x.unwrap_or(0)));
    // Stacked: each starts below the one before.
    let stacked = tops.windows(2).all(|w| {
        let (a, b) = (&w[0].0, &w[1].0);
        b.y.unwrap_or(0) + 4 >= a.y.unwrap_or(0) + a.height.unwrap_or(0)
    });
    if !stacked {
        return;
    }
    // A layer reads across: what the layout stacked in one column (shapes
    // with no lines between them) goes into a row.
    let was: HashMap<ObjectId, (i32, i32)> = before
        .objects()
        .iter()
        .map(|o| {
            let b = o.bounds.clone().unwrap_or_default();
            (o.id.clone(), (b.x.unwrap_or(0), b.y.unwrap_or(0)))
        })
        .collect();
    for (_, i) in &tops {
        row_up(&mut after.children[*i], &was);
    }
    let x = tops
        .iter()
        .map(|(b, _)| b.x.unwrap_or(0))
        .min()
        .unwrap_or(0);
    let mut y = tops[0].0.y.unwrap_or(0);
    for (_, i) in tops {
        let b = after.children[i].bounds.get_or_insert_with(Bounds::default);
        b.x = Some(x);
        b.y = Some(y);
        y += b.height.unwrap_or(0) + GAP;
    }
}

/// Lay a container's shapes in one row when the layout put them in one
/// column or one row, and size the container round them.
/// Shapes keep the left-to-right order they had before.
fn row_up(o: &mut ViewObject, was: &HashMap<ObjectId, (i32, i32)>) {
    const PAD: i32 = 12;
    const TITLE: i32 = 28;
    const GAP: i32 = 16;
    for c in &mut o.children {
        row_up(c, was);
    }
    if o.children.len() < 2 {
        return;
    }
    let left = |c: &ViewObject| c.bounds.as_ref().and_then(|b| b.x).unwrap_or(0);
    let lo = o.children.iter().map(left).min().unwrap_or(0);
    let hi = o.children.iter().map(left).max().unwrap_or(0);
    let narrowest = o
        .children
        .iter()
        .map(|c| c.bounds.as_ref().and_then(|b| b.width).unwrap_or(120))
        .min()
        .unwrap_or(120);
    let rows: HashSet<i32> = o
        .children
        .iter()
        .map(|c| c.bounds.as_ref().and_then(|b| b.y).unwrap_or(0))
        .collect();
    // One column (every shape on its own row, left edges close) becomes a
    // row; one row is put back in its old order.
    let column = hi - lo < narrowest && rows.len() == o.children.len();
    let top = |c: &ViewObject| c.bounds.as_ref().and_then(|b| b.y).unwrap_or(0);
    let bottom = |c: &ViewObject| top(c) + c.bounds.as_ref().and_then(|b| b.height).unwrap_or(55);
    // One row: every shape level with every other.
    let row = o.children.iter().map(top).max() < o.children.iter().map(bottom).min();
    if !column && !row {
        return;
    }
    // Reading order before: rows of about a shape's height, then across.
    o.children.sort_by_key(|c| {
        let now = c.bounds.as_ref().and_then(|b| b.y).unwrap_or(0);
        was.get(&c.id)
            .map_or((i32::MAX, 0, now), |&(x, y)| (y.div_euclid(40), x, now))
    });
    let (mut x, mut tall) = (PAD, 0);
    for c in &mut o.children {
        let b = c.bounds.get_or_insert_with(Bounds::default);
        b.x = Some(x);
        b.y = Some(TITLE);
        x += b.width.unwrap_or(120) + GAP;
        tall = tall.max(b.height.unwrap_or(55));
    }
    let b = o.bounds.get_or_insert_with(Bounds::default);
    b.width = Some(x - GAP + PAD);
    b.height = Some(TITLE + tall + PAD);
}

/// A layered (Sugiyama-style) layout: shapes are ranked along the edges,
/// ordered within each rank to reduce crossings, and containers are sized
/// around what they hold.
#[derive(Clone, Copy, Debug, Default)]
pub struct Layered;

#[derive(Clone, Copy, PartialEq)]
enum Direction {
    Right,
    Left,
    Down,
    Up,
}

struct Settings {
    direction: Direction,
    node_gap: f64,
    layer_gap: f64,
    padding: f64,
}

fn number(options: &LayoutOptions, key: &str, default: f64) -> Result<f64, LayoutError> {
    match options.get(key) {
        None => Ok(default),
        Some(v) => v
            .trim_start_matches('[')
            .split([',', ']', '='])
            .find_map(|p| p.trim().parse().ok())
            .ok_or_else(|| LayoutError::BadOption {
                key: key.into(),
                value: v.clone(),
            }),
    }
}

impl LayoutEngine for Layered {
    fn id(&self) -> &str {
        "layered"
    }

    fn layout(&self, graph: &Graph, options: &LayoutOptions) -> Result<Placement, LayoutError> {
        if let Some(a) = options.get(options::ALGORITHM) {
            let a = a.trim_start_matches("org.eclipse.elk.");
            if a != "layered" {
                return Err(LayoutError::BadOption {
                    key: options::ALGORITHM.into(),
                    value: a.into(),
                });
            }
        }
        let direction = match options.get(options::DIRECTION).map(String::as_str) {
            None | Some("RIGHT") | Some("UNDEFINED") => Direction::Right,
            Some("LEFT") => Direction::Left,
            Some("DOWN") => Direction::Down,
            Some("UP") => Direction::Up,
            Some(v) => {
                return Err(LayoutError::BadOption {
                    key: options::DIRECTION.into(),
                    value: v.into(),
                })
            }
        };
        let s = Settings {
            direction,
            node_gap: number(options, options::NODE_SPACING, 30.0)?,
            layer_gap: number(options, options::LAYER_SPACING, 80.0)?,
            padding: number(options, options::PADDING, 12.0)?,
        };
        // Edges between nested shapes act between the top-level ancestors
        // within each container.
        let mut parent: HashMap<&ObjectId, &ObjectId> = HashMap::new();
        fn parents<'a>(
            ns: &'a [Node],
            p: Option<&'a ObjectId>,
            out: &mut HashMap<&'a ObjectId, &'a ObjectId>,
        ) {
            for n in ns {
                if let Some(p) = p {
                    out.insert(&n.id, p);
                }
                parents(&n.children, Some(&n.id), out);
            }
        }
        parents(&graph.nodes, None, &mut parent);
        let mut out = Placement::default();
        place_level(
            &graph.nodes,
            graph,
            &parent,
            &s,
            (s.padding, s.padding),
            &mut out,
        );
        Ok(out)
    }
}

/// Lay out siblings; returns the size of the area they take.
fn place_level(
    nodes: &[Node],
    graph: &Graph,
    parent: &HashMap<&ObjectId, &ObjectId>,
    s: &Settings,
    origin: (f64, f64),
    out: &mut Placement,
) -> (f64, f64) {
    if nodes.is_empty() {
        return (0.0, 0.0);
    }
    // Size containers from their contents first.
    let mut sizes: Vec<(f64, f64)> = vec![];
    for n in nodes {
        if n.children.is_empty() {
            sizes.push((n.width, n.height));
        } else {
            // Room for the container's label; more when it holds
            // containers, whose own headers (pictures sit above the box)
            // must clear it.
            let top = if n.children.iter().any(|c| !c.children.is_empty()) {
                48.0
            } else {
                24.0
            };
            let (w, h) = place_level(&n.children, graph, parent, s, (s.padding, top), out);
            sizes.push(((w + 2.0 * s.padding).max(120.0), h + top + s.padding));
        }
    }
    // Map every shape to the sibling that contains it.
    let index: HashMap<&ObjectId, usize> =
        nodes.iter().enumerate().map(|(i, n)| (&n.id, i)).collect();
    let sibling = |id: &ObjectId| -> Option<usize> {
        let mut cur = id;
        loop {
            if let Some(&i) = index.get(cur) {
                return Some(i);
            }
            cur = parent.get(cur)?;
        }
    };
    let mut succ: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    for e in &graph.edges {
        if let (Some(a), Some(b)) = (sibling(&e.source), sibling(&e.target)) {
            if a != b && !succ[a].contains(&b) {
                succ[a].push(b);
            }
        }
    }
    let horizontal = matches!(s.direction, Direction::Right | Direction::Left);
    // Along = the direction of flow; across = within a layer.
    let along: Vec<f64> = sizes
        .iter()
        .map(|&(w, h)| if horizontal { w } else { h })
        .collect();
    let across: Vec<f64> = sizes
        .iter()
        .map(|&(w, h)| if horizontal { h } else { w })
        .collect();
    // Shapes joined by lines form groups laid out one by one, side by
    // side; shapes with no lines go in a grid after them, out of the way.
    let n = nodes.len();
    let mut adj: Vec<Vec<usize>> = vec![vec![]; n];
    for (v, ws) in succ.iter().enumerate() {
        for &w in ws {
            adj[v].push(w);
            adj[w].push(v);
        }
    }
    let mut seen = vec![false; n];
    let mut groups: Vec<Vec<usize>> = vec![];
    for start in 0..n {
        if seen[start] {
            continue;
        }
        let mut g = vec![];
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(v) = stack.pop() {
            g.push(v);
            for &w in &adj[v] {
                if !seen[w] {
                    seen[w] = true;
                    stack.push(w);
                }
            }
        }
        g.sort_unstable();
        groups.push(g);
    }
    let (mut linked, lone): (Vec<Vec<usize>>, Vec<Vec<usize>>) =
        groups.into_iter().partition(|g| g.len() > 1);
    linked.sort_by_key(|g| std::cmp::Reverse(g.len()));
    let lone: Vec<usize> = lone.into_iter().flatten().collect();

    // (shape, along, across) of each shape's corner, then the extent.
    let mut placed: Vec<(usize, f64, f64)> = vec![];
    let (mut used_across, mut used_along) = (0.0_f64, 0.0_f64);
    for g in &linked {
        let (block, ext_along, ext_across) = layered_block(g, &succ, &along, &across, s);
        let start = if used_across > 0.0 {
            used_across + s.layer_gap
        } else {
            0.0
        };
        for (i, a, c) in block {
            placed.push((i, a, start + c));
        }
        used_across = start + ext_across;
        used_along = used_along.max(ext_along);
    }
    // Flowing up or left: mirror along the flow.
    if matches!(s.direction, Direction::Left | Direction::Up) {
        for p in &mut placed {
            p.1 = used_along - p.1 - along[p.0];
        }
    }
    // From here on in plain x and y.
    let mut boxes: Vec<(usize, f64, f64)> = placed
        .into_iter()
        .map(|(i, a, c)| if horizontal { (i, a, c) } else { (i, c, a) })
        .collect();
    let (mut width, mut height) = if horizontal {
        (used_along, used_across)
    } else {
        (used_across, used_along)
    };
    if !lone.is_empty() {
        // Shapes with no lines fill rows below the rest, each row as tall as
        // its tallest shape, so one big shape (a container) does not make
        // every slot big. Rows are as wide as the rest, or roughly square
        // when there is nothing else.
        let area: f64 = lone
            .iter()
            .map(|&i| (sizes[i].0 + s.node_gap) * (sizes[i].1 + s.node_gap))
            .sum();
        let widest = lone.iter().map(|&i| sizes[i].0).fold(0.0, f64::max);
        let target = if width > 0.0 {
            width.max(widest)
        } else {
            (area.sqrt() * 2.0).max(widest)
        };
        let top = if height > 0.0 {
            height + s.layer_gap
        } else {
            0.0
        };
        let (mut x, mut y, mut row_h) = (0.0_f64, top, 0.0_f64);
        for &i in &lone {
            let (w, h) = sizes[i];
            if x > 0.0 && x + w > target {
                y += row_h + s.node_gap;
                x = 0.0;
                row_h = 0.0;
            }
            boxes.push((i, x, y));
            x += w + s.node_gap;
            row_h = row_h.max(h);
            width = width.max(x - s.node_gap);
        }
        height = y + row_h;
    }
    for (i, x, y) in boxes {
        out.nodes.insert(
            nodes[i].id.clone(),
            (origin.0 + x, origin.1 + y, sizes[i].0, sizes[i].1),
        );
    }
    (width, height)
}

/// One group of joined shapes, Sugiyama style: rank along the lines, add
/// stand-ins where a line skips ranks (so it gets a clear lane and counts
/// in the crossings), order each rank to cut crossings, then line shapes up
/// with what they join. Returns each shape's (along, across) corner and the
/// group's extent along and across.
fn layered_block(
    group: &[usize],
    succ: &[Vec<usize>],
    along: &[f64],
    across: &[f64],
    s: &Settings,
) -> (Vec<(usize, f64, f64)>, f64, f64) {
    let local: HashMap<usize, usize> = group.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    let m = group.len();
    let mut lsucc: Vec<Vec<usize>> = vec![vec![]; m];
    for (k, &i) in group.iter().enumerate() {
        for w in &succ[i] {
            if let Some(&lw) = local.get(w) {
                lsucc[k].push(lw);
            }
        }
    }
    let mut rank = ranks(&lsucc);
    // A shape that only starts lines sits just before the nearest shape it
    // leads to, not at the very start, so its lines stay short.
    let mut preds = vec![0usize; m];
    for ws in &lsucc {
        for &w in ws {
            preds[w] += 1;
        }
    }
    for v in 0..m {
        if preds[v] == 0 {
            if let Some(r) = lsucc[v]
                .iter()
                .filter(|&&w| rank[w] > rank[v])
                .map(|&w| rank[w])
                .min()
            {
                rank[v] = r - 1;
            }
        }
    }
    let layers_n = rank.iter().max().map_or(0, |r| r + 1);
    // Nodes: shapes 0..m, then stand-ins.
    let mut layer_of: Vec<usize> = rank.clone();
    let mut down: Vec<Vec<usize>> = vec![vec![]; m];
    let mut up: Vec<Vec<usize>> = vec![vec![]; m];
    let link = |a: usize, b: usize, down: &mut Vec<Vec<usize>>, up: &mut Vec<Vec<usize>>| {
        down[a].push(b);
        up[b].push(a);
    };
    for v in 0..m {
        for &w in &lsucc[v] {
            let (a, b) = match rank[v].cmp(&rank[w]) {
                std::cmp::Ordering::Less => (v, w),
                std::cmp::Ordering::Greater => (w, v),
                std::cmp::Ordering::Equal => continue,
            };
            let mut prev = a;
            for r in rank[a] + 1..rank[b] {
                let d = layer_of.len();
                layer_of.push(r);
                down.push(vec![]);
                up.push(vec![]);
                link(prev, d, &mut down, &mut up);
                prev = d;
            }
            link(prev, b, &mut down, &mut up);
        }
    }
    let total = layer_of.len();
    let real = |v: usize| v < m;
    // First order: depth first from the first rank, so joined shapes start
    // near each other.
    let mut layers: Vec<Vec<usize>> = vec![vec![]; layers_n];
    let mut visited = vec![false; total];
    let mut roots: Vec<usize> = (0..total).filter(|&v| up[v].is_empty()).collect();
    roots.sort_by_key(|&v| layer_of[v]);
    for r in roots {
        let mut stack = vec![r];
        while let Some(v) = stack.pop() {
            if visited[v] {
                continue;
            }
            visited[v] = true;
            layers[layer_of[v]].push(v);
            for &w in down[v].iter().rev() {
                stack.push(w);
            }
        }
    }
    for v in 0..total {
        if !visited[v] {
            layers[layer_of[v]].push(v);
        }
    }
    order_ranks(&mut layers, &down, &up);

    // Across: centres, lined up with what each joins, never closer than
    // the gap. Stand-ins are thin lanes.
    let width = |v: usize| if real(v) { across[group[v]] } else { 0.0 };
    let gap = |a: usize, b: usize| {
        if real(a) && real(b) {
            s.node_gap
        } else {
            s.node_gap / 2.0
        }
    };
    let mut centre = vec![0.0; total];
    for l in &layers {
        let mut x = 0.0;
        for (k, &v) in l.iter().enumerate() {
            if k > 0 {
                x += gap(l[k - 1], v);
            }
            centre[v] = x + width(v) / 2.0;
            x += width(v);
        }
    }
    let settle = |l: &[usize], centre: &mut Vec<f64>, nbrs: &dyn Fn(usize) -> Vec<usize>| {
        let mut want = vec![];
        let mut weight = vec![];
        for &v in l {
            let mut ps: Vec<f64> = nbrs(v).iter().map(|&u| centre[u]).collect();
            ps.sort_by(f64::total_cmp);
            want.push(if ps.is_empty() {
                centre[v]
            } else if ps.len() % 2 == 1 {
                ps[ps.len() / 2]
            } else {
                (ps[ps.len() / 2 - 1] + ps[ps.len() / 2]) / 2.0
            });
            // Long lines stay straight; shapes with many lines hold firm.
            weight.push(if real(v) {
                1.0 + ps.len() as f64 * 0.5
            } else {
                4.0
            });
        }
        let sep: Vec<f64> = l
            .windows(2)
            .map(|w| (width(w[0]) + width(w[1])) / 2.0 + gap(w[0], w[1]))
            .collect();
        for (v, x) in l.iter().zip(spaced_fit(&want, &weight, &sep)) {
            centre[*v] = x;
        }
    };
    for round in 0..12 {
        let both = round == 11;
        for l in layers.iter().skip(1) {
            let f = |v: usize| {
                if both {
                    up[v].iter().chain(&down[v]).copied().collect()
                } else {
                    up[v].clone()
                }
            };
            settle(l, &mut centre, &f);
        }
        for l in layers.iter().rev().skip(1) {
            let f = |v: usize| {
                if both {
                    up[v].iter().chain(&down[v]).copied().collect()
                } else {
                    down[v].clone()
                }
            };
            settle(l, &mut centre, &f);
        }
    }
    let left = (0..total)
        .map(|v| centre[v] - width(v) / 2.0)
        .fold(f64::INFINITY, f64::min);
    let right = (0..total)
        .map(|v| centre[v] + width(v) / 2.0)
        .fold(f64::NEG_INFINITY, f64::max);
    // Along: each rank as thick as its thickest shape.
    let thickness: Vec<f64> = layers
        .iter()
        .map(|l| {
            l.iter()
                .filter(|&&v| real(v))
                .map(|&v| along[group[v]])
                .fold(0.0, f64::max)
        })
        .collect();
    let mut out = vec![];
    let mut pos = 0.0;
    for (li, l) in layers.iter().enumerate() {
        for &v in l.iter().filter(|&&v| real(v)) {
            let i = group[v];
            out.push((
                i,
                pos + (thickness[li] - along[i]) / 2.0,
                centre[v] - across[i] / 2.0 - left,
            ));
        }
        pos += thickness[li];
        if li + 1 < layers.len() {
            pos += s.layer_gap;
        }
    }
    (out, pos, right - left)
}

/// Positions as close as can be to `want` (weighted least squares), in
/// order, each at least `sep[i]` after the one before: isotonic regression
/// by pooling adjacent violators.
fn spaced_fit(want: &[f64], weight: &[f64], sep: &[f64]) -> Vec<f64> {
    let n = want.len();
    let mut off = vec![0.0; n];
    for i in 1..n {
        off[i] = off[i - 1] + sep[i - 1];
    }
    // Pools of (total weight, weighted sum, count).
    let mut pools: Vec<(f64, f64, usize)> = vec![];
    for i in 0..n {
        pools.push((weight[i], weight[i] * (want[i] - off[i]), 1));
        while pools.len() > 1 {
            let (b, a) = (pools[pools.len() - 1], pools[pools.len() - 2]);
            if a.1 / a.0 > b.1 / b.0 {
                pools.pop();
                let last = pools.len() - 1;
                pools[last] = (a.0 + b.0, a.1 + b.1, a.2 + b.2);
            } else {
                break;
            }
        }
    }
    let mut out = vec![];
    for (w, sum, count) in pools {
        for _ in 0..count {
            let i = out.len();
            out.push(sum / w + off[i]);
        }
    }
    out
}

/// Order every rank to cut crossings: barycentre sweeps down and up, each
/// followed by swapping neighbours while that removes crossings, keeping
/// the best order seen.
fn order_ranks(layers: &mut [Vec<usize>], down: &[Vec<usize>], up: &[Vec<usize>]) {
    let total = down.len();
    let mut best = layers.to_vec();
    let mut fewest = all_crossings(layers, down, total);
    for round in 0..8 {
        let downward = round % 2 == 0;
        let idx: Vec<usize> = if downward {
            (1..layers.len()).collect()
        } else {
            (0..layers.len().saturating_sub(1)).rev().collect()
        };
        for li in idx {
            let reference = if downward { li - 1 } else { li + 1 };
            let mut pos = vec![f64::NAN; total];
            for (p, &v) in layers[reference].iter().enumerate() {
                pos[v] = p as f64;
            }
            let here = layers[li].len().max(1) as f64;
            let there = layers[reference].len().max(1) as f64;
            let mut keyed: Vec<(f64, usize, usize)> = layers[li]
                .iter()
                .enumerate()
                .map(|(k, &v)| {
                    let nb = if downward { &up[v] } else { &down[v] };
                    let ps: Vec<f64> = nb.iter().map(|&u| pos[u]).filter(|p| !p.is_nan()).collect();
                    let key = if ps.is_empty() {
                        k as f64 * there / here
                    } else {
                        ps.iter().sum::<f64>() / ps.len() as f64
                    };
                    (key, k, v)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            layers[li] = keyed.into_iter().map(|(_, _, v)| v).collect();
        }
        transpose(layers, down, up, total);
        let c = all_crossings(layers, down, total);
        if c < fewest {
            fewest = c;
            best = layers.to_vec();
        }
        if fewest == 0 {
            break;
        }
    }
    layers.clone_from_slice(&best);
}

/// Swap neighbours in a rank while that removes crossings.
fn transpose(layers: &mut [Vec<usize>], down: &[Vec<usize>], up: &[Vec<usize>], total: usize) {
    let mut pos = vec![0usize; total];
    for _ in 0..12 {
        let mut better = false;
        for li in 0..layers.len() {
            for l in layers.iter() {
                for (p, &v) in l.iter().enumerate() {
                    pos[v] = p;
                }
            }
            // Crossings between the lines of u and of v, u left of v.
            let cross = |u: usize, v: usize, pos: &[usize]| -> usize {
                let mut c = 0;
                for nb in [&up, &down] {
                    for &a in &nb[u] {
                        for &b in &nb[v] {
                            if pos[a] > pos[b] {
                                c += 1;
                            }
                        }
                    }
                }
                c
            };
            for k in 0..layers[li].len().saturating_sub(1) {
                let (u, v) = (layers[li][k], layers[li][k + 1]);
                if cross(v, u, &pos) < cross(u, v, &pos) {
                    layers[li].swap(k, k + 1);
                    pos[u] = k + 1;
                    pos[v] = k;
                    better = true;
                }
            }
        }
        if !better {
            break;
        }
    }
}

fn all_crossings(layers: &[Vec<usize>], down: &[Vec<usize>], total: usize) -> usize {
    let mut pos = vec![0usize; total];
    for l in layers {
        for (p, &v) in l.iter().enumerate() {
            pos[v] = p;
        }
    }
    let mut c = 0;
    for l in layers {
        let es: Vec<(usize, usize)> = l
            .iter()
            .flat_map(|&v| down[v].iter().map(move |&w| (v, w)))
            .map(|(v, w)| (pos[v], pos[w]))
            .collect();
        for i in 0..es.len() {
            for j in i + 1..es.len() {
                let (a, b) = (es[i], es[j]);
                if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                    c += 1;
                }
            }
        }
    }
    c
}

/// Longest-path ranks, ignoring edges that close a cycle.
fn ranks(succ: &[Vec<usize>]) -> Vec<usize> {
    let n = succ.len();
    // Depth-first search to drop back edges.
    let mut state = vec![0u8; n];
    let mut dag: Vec<Vec<usize>> = vec![vec![]; n];
    fn dfs(v: usize, succ: &[Vec<usize>], state: &mut [u8], dag: &mut [Vec<usize>]) {
        state[v] = 1;
        for &w in &succ[v] {
            match state[w] {
                0 => {
                    dag[v].push(w);
                    dfs(w, succ, state, dag);
                }
                2 => dag[v].push(w),
                _ => {} // back edge
            }
        }
        state[v] = 2;
    }
    for v in 0..n {
        if state[v] == 0 {
            dfs(v, succ, &mut state, &mut dag);
        }
    }
    let mut rank = vec![0usize; n];
    // Relax in topological order (reverse post-order via repeated passes;
    // graphs on a view are small).
    let mut changed = true;
    while changed {
        changed = false;
        for v in 0..n {
            for &w in &dag[v] {
                if rank[w] < rank[v] + 1 {
                    rank[w] = rank[v] + 1;
                    changed = true;
                }
            }
        }
    }
    rank
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str) -> Node {
        Node {
            id: id.into(),
            width: 100.0,
            height: 50.0,
            children: vec![],
        }
    }

    fn edge(a: &str, b: &str) -> Edge {
        Edge {
            id: format!("{a}-{b}").as_str().into(),
            source: a.into(),
            target: b.into(),
        }
    }

    #[test]
    fn a_chain_flows_in_the_chosen_direction_without_overlaps() {
        let g = Graph {
            nodes: vec![node("a"), node("b"), node("c"), node("d")],
            edges: vec![
                edge("a", "b"),
                edge("b", "c"),
                edge("a", "d"),
                edge("c", "a"),
            ],
        };
        let p = Layered.layout(&g, &LayoutOptions::new()).unwrap();
        let x = |id: &str| p.nodes[&ObjectId::from(id)].0;
        assert!(
            x("a") < x("b") && x("b") < x("c"),
            "flows right despite the cycle"
        );
        let mut down = LayoutOptions::new();
        down.insert(options::DIRECTION.into(), "DOWN".into());
        let p = Layered.layout(&g, &down).unwrap();
        let y = |id: &str| p.nodes[&ObjectId::from(id)].1;
        assert!(y("a") < y("b"));
        // No two boxes overlap.
        let boxes: Vec<_> = p.nodes.values().collect();
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                let apart =
                    a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn containers_grow_around_their_contents() {
        let mut group = node("g");
        group.children = vec![node("x"), node("y")];
        let g = Graph {
            nodes: vec![group, node("z")],
            edges: vec![edge("x", "y"), edge("y", "z")],
        };
        let p = Layered.layout(&g, &LayoutOptions::new()).unwrap();
        let (gx, _, gw, _) = p.nodes[&ObjectId::from("g")];
        let (zx, ..) = p.nodes[&ObjectId::from("z")];
        assert!(gw > 200.0, "group holds two boxes side by side");
        assert!(
            gx + gw <= zx,
            "edge from inside the group ranks the group before z"
        );
    }

    #[test]
    fn ranks_are_ordered_so_lines_do_not_cross() {
        // a1 -> b2 and a2 -> b1, plus a long line a1 -> c1 past rank b:
        // a good order has no crossings at all.
        let g = Graph {
            nodes: ["a1", "a2", "b1", "b2", "c1"].map(node).to_vec(),
            edges: vec![
                edge("a1", "b2"),
                edge("a2", "b1"),
                edge("b1", "c1"),
                edge("b2", "c1"),
                edge("a1", "c1"),
            ],
        };
        let mut down = LayoutOptions::new();
        down.insert(options::DIRECTION.into(), "DOWN".into());
        let p = Layered.layout(&g, &down).unwrap();
        let x = |id: &str| p.nodes[&ObjectId::from(id)].0;
        assert_eq!(
            x("a1") < x("a2"),
            x("b2") < x("b1"),
            "a1-b2 and a2-b1 would cross"
        );
    }

    #[test]
    fn shapes_with_no_lines_wait_in_a_grid_after_the_rest() {
        let mut nodes: Vec<Node> = ["a", "b", "c"].map(node).to_vec();
        nodes.extend(["x", "y", "z", "w", "v"].map(node));
        let g = Graph {
            nodes,
            edges: vec![edge("a", "b"), edge("b", "c")],
        };
        let mut down = LayoutOptions::new();
        down.insert(options::DIRECTION.into(), "DOWN".into());
        let p = Layered.layout(&g, &down).unwrap();
        let y = |id: &str| p.nodes[&ObjectId::from(id)].1;
        let x = |id: &str| p.nodes[&ObjectId::from(id)].0;
        for lone in ["x", "y", "z", "w", "v"] {
            assert!(y(lone) > y("c"), "{lone} sits below the chain");
        }
        // The chain is one straight column.
        assert!((x("a") - x("b")).abs() < 0.5 && (x("b") - x("c")).abs() < 0.5);
    }

    #[test]
    fn shapes_of_any_size_never_overlap_and_stay_in_their_container() {
        let sized = |id: &str, w: f64| Node {
            width: w,
            ..node(id)
        };
        let mut fleet = node("fleet");
        fleet.children = vec![
            sized("ops", 90.0),
            sized("auto", 300.0),
            sized("a", 520.0),
            sized("b", 260.0),
            sized("c", 410.0),
        ];
        let g = Graph {
            nodes: vec![fleet, sized("out", 200.0)],
            edges: vec![edge("a", "b"), edge("c", "b"), edge("ops", "out")],
        };
        let p = Layered.layout(&g, &LayoutOptions::new()).unwrap();
        let r = |id: &str| p.nodes[&ObjectId::from(id)];
        let (fx, fy, fw, fh) = r("fleet");
        let kids = ["ops", "auto", "a", "b", "c"];
        for k in kids {
            let (x, y, w, h) = r(k);
            // Children are placed relative to their container.
            assert!(
                x >= 0.0 && y >= 0.0 && x + w <= fw && y + h <= fh,
                "{k} outside"
            );
        }
        for (i, a) in kids.iter().enumerate() {
            for b in &kids[i + 1..] {
                let (a, b) = (r(a), r(b));
                let apart =
                    a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
        let (ox, oy, ..) = r("out");
        let apart = ox >= fx + fw || oy >= fy + fh;
        assert!(apart, "out overlaps the fleet");
    }

    #[test]
    fn spaced_fit_keeps_order_and_gaps() {
        let got = spaced_fit(&[0.0, 0.0, 100.0], &[1.0, 1.0, 1.0], &[50.0, 50.0]);
        assert!((got[1] - got[0] - 50.0).abs() < 1e-9);
        assert!(got[2] - got[1] >= 50.0 - 1e-9);
        assert!((got[0] + got[1]) / 2.0 - 0.0 < 1e-9, "{got:?}");
    }

    #[test]
    fn unknown_options_are_refused() {
        let mut o = LayoutOptions::new();
        o.insert(options::ALGORITHM.into(), "org.eclipse.elk.force".into());
        assert!(Layered.layout(&Graph::default(), &o).is_err());
    }
}
