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
/// cleared, since old bends no longer fit.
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
            node_gap: number(options, options::NODE_SPACING, 20.0)?,
            layer_gap: number(options, options::LAYER_SPACING, 50.0)?,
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
            let top = 24.0; // room for the container's label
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
    let rank = ranks(&succ);
    let layers = rank.iter().max().map_or(0, |m| m + 1);
    let mut by_layer: Vec<Vec<usize>> = vec![vec![]; layers];
    for (i, r) in rank.iter().enumerate() {
        by_layer[*r].push(i);
    }
    order_layers(&mut by_layer, &succ);
    // A long layer wraps into several shorter ones side by side, closer
    // together than layers are, so unconnected shapes form a grid rather
    // than one long row. `tight[i]` marks a layer that continues the one
    // before it.
    let mut wrapped: Vec<Vec<usize>> = vec![];
    let mut tight: Vec<bool> = vec![];
    // Shapes with no lines at all go to the far side of a wrapped layer, so
    // the connected ones sit next to the layer they connect to.
    let mut linked = vec![false; nodes.len()];
    for (v, ws) in succ.iter().enumerate() {
        if !ws.is_empty() {
            linked[v] = true;
        }
        for &w in ws {
            linked[w] = true;
        }
    }
    let last = by_layer.len().saturating_sub(1);
    for (li, layer) in by_layer.into_iter().enumerate() {
        let per = wrap_at(layer.len());
        let (on, off): (Vec<usize>, Vec<usize>) = layer.iter().partition(|&&v| linked[v]);
        let first = li == 0 && last > 0;
        let layer: Vec<usize> = if layer.len() <= per {
            layer
        } else if first {
            off.into_iter().chain(on).collect()
        } else {
            on.into_iter().chain(off).collect()
        };
        // The first layer fills its rows from the end, so its last row (next
        // to the following layer) is full.
        let mut chunks: Vec<&[usize]> = vec![];
        let mut rest: &[usize] = &layer;
        if first && layer.len() % per != 0 {
            let (a, b) = rest.split_at(layer.len() % per);
            chunks.push(a);
            rest = b;
        }
        chunks.extend(rest.chunks(per));
        for (k, chunk) in chunks.into_iter().enumerate() {
            wrapped.push(chunk.to_vec());
            tight.push(k > 0);
        }
    }
    let by_layer = wrapped;
    let layers = by_layer.len();
    let gap_before = |li: usize| if tight[li] { s.node_gap } else { s.layer_gap };

    let horizontal = matches!(s.direction, Direction::Right | Direction::Left);
    // Along = the direction of flow; across = within a layer.
    let along = |i: usize| if horizontal { sizes[i].0 } else { sizes[i].1 };
    let across = |i: usize| if horizontal { sizes[i].1 } else { sizes[i].0 };
    let thickness: Vec<f64> = by_layer
        .iter()
        .map(|l| l.iter().map(|&i| along(i)).fold(0.0, f64::max))
        .collect();
    let breadth: Vec<f64> = by_layer
        .iter()
        .map(|l| {
            l.iter().map(|&i| across(i)).sum::<f64>() + s.node_gap * (l.len().max(1) - 1) as f64
        })
        .collect();
    let total_along = thickness.iter().sum::<f64>() + (1..layers).map(gap_before).sum::<f64>();
    let total_across = breadth.iter().copied().fold(0.0, f64::max);

    let mut pos_along = 0.0;
    for (li, layer) in by_layer.iter().enumerate() {
        let mut pos_across = (total_across - breadth[li]) / 2.0;
        for &i in layer {
            let a = match s.direction {
                Direction::Right | Direction::Down => pos_along + (thickness[li] - along(i)) / 2.0,
                Direction::Left | Direction::Up => {
                    total_along - pos_along - thickness[li] + (thickness[li] - along(i)) / 2.0
                }
            };
            let (x, y) = if horizontal {
                (a, pos_across)
            } else {
                (pos_across, a)
            };
            out.nodes.insert(
                nodes[i].id.clone(),
                (origin.0 + x, origin.1 + y, sizes[i].0, sizes[i].1),
            );
            pos_across += across(i) + s.node_gap;
        }
        pos_along += thickness[li]
            + if li + 1 < layers {
                gap_before(li + 1)
            } else {
                0.0
            };
    }
    if horizontal {
        (total_along, total_across)
    } else {
        (total_across, total_along)
    }
}

/// How many shapes a layer of `n` holds before wrapping: about the square
/// root, so a set of unconnected shapes comes out roughly square, and never
/// fewer than four.
fn wrap_at(n: usize) -> usize {
    ((n as f64).sqrt().ceil() as usize).max(4)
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

/// Order each layer by the average position of its neighbours in the
/// layer before it (the barycentre heuristic), sweeping down and then up a
/// few times, and keep the order with the fewest crossings.
fn order_layers(layers: &mut [Vec<usize>], succ: &[Vec<usize>]) {
    let mut preds: HashMap<usize, Vec<usize>> = HashMap::new();
    for (v, ws) in succ.iter().enumerate() {
        for &w in ws {
            preds.entry(w).or_default().push(v);
        }
    }
    let empty: Vec<usize> = vec![];
    let succs = |v: usize| succ.get(v).unwrap_or(&empty);
    let reorder = |layer: &mut Vec<usize>, fixed: &[usize], down: bool| {
        let pos: HashMap<usize, f64> = fixed
            .iter()
            .enumerate()
            .map(|(p, &v)| (v, p as f64))
            .collect();
        let old: HashMap<usize, f64> = layer
            .iter()
            .enumerate()
            .map(|(p, &v)| (v, p as f64))
            .collect();
        let key = |v: usize| -> f64 {
            let near: &[usize] = if down {
                preds.get(&v).map(Vec::as_slice).unwrap_or(&[])
            } else {
                succs(v)
            };
            let ps: Vec<f64> = near.iter().filter_map(|u| pos.get(u)).copied().collect();
            if ps.is_empty() {
                // No neighbours there: keep its place, scaled to the other layer.
                old[&v] * fixed.len().max(1) as f64 / layer.len().max(1) as f64
            } else {
                ps.iter().sum::<f64>() / ps.len() as f64
            }
        };
        let mut keyed: Vec<(f64, usize, usize)> = layer
            .iter()
            .enumerate()
            .map(|(i, &v)| (key(v), i, v))
            .collect();
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        *layer = keyed.into_iter().map(|(_, _, v)| v).collect();
    };
    let mut best = layers.to_vec();
    let mut fewest = crossings(layers, succ);
    for _ in 0..6 {
        for li in 1..layers.len() {
            let (before, rest) = layers.split_at_mut(li);
            reorder(&mut rest[0], &before[li - 1], true);
        }
        for li in (0..layers.len().saturating_sub(1)).rev() {
            let (here, after) = layers.split_at_mut(li + 1);
            reorder(&mut here[li], &after[0], false);
        }
        let c = crossings(layers, succ);
        if c < fewest {
            fewest = c;
            best = layers.to_vec();
        }
    }
    layers.clone_from_slice(&best);
}

/// Edge crossings between neighbouring layers.
fn crossings(layers: &[Vec<usize>], succ: &[Vec<usize>]) -> usize {
    let mut total = 0;
    for li in 1..layers.len() {
        let upper: HashMap<usize, usize> = layers[li - 1]
            .iter()
            .enumerate()
            .map(|(p, &v)| (v, p))
            .collect();
        let lower: HashMap<usize, usize> = layers[li]
            .iter()
            .enumerate()
            .map(|(p, &v)| (v, p))
            .collect();
        let mut es: Vec<(usize, usize)> = vec![];
        for (&v, &pu) in &upper {
            for w in succ.get(v).into_iter().flatten() {
                if let Some(&pl) = lower.get(w) {
                    es.push((pu, pl));
                }
            }
        }
        for i in 0..es.len() {
            for j in i + 1..es.len() {
                let (a, b) = (es[i], es[j]);
                if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                    total += 1;
                }
            }
        }
    }
    total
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
    fn unknown_options_are_refused() {
        let mut o = LayoutOptions::new();
        o.insert(options::ALGORITHM.into(), "org.eclipse.elk.force".into());
        assert!(Layered.layout(&Graph::default(), &o).is_err());
    }
}
