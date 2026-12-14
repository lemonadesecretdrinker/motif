//! What one Lens window is looking at, and the moves a person (or an agent)
//! can make. The app, the command line and tests drive the same session.

use crate::{derive, Certainty, Edge, Flow, Graph, Grow, Impact, Layer, Lens, Node, Step};
use motif_meta::Registry;
use std::collections::{BTreeSet, HashSet};

/// Most elements an impact or route picture shows; the nearest are kept.
pub const MAX_SHOWN: usize = 48;
/// Most entries kept in the trail of centres.
pub const TRAIL: usize = 8;

#[derive(Clone, Debug)]
pub enum Mode {
    /// Growing outwards from the centre by hand.
    Explore,
    /// What breaks if the centre fails, or what it relies on.
    Impact(Impact),
    /// Every shortest route from `from` to `to`; `pick` is the one in focus.
    Route {
        from: Node,
        to: Node,
        routes: Vec<Vec<Step>>,
        pick: usize,
    },
}

#[derive(Clone, Debug)]
pub struct Session {
    pub centre: Node,
    pub shown: BTreeSet<Node>,
    pub lens: Lens,
    pub grow: Grow,
    pub hidden: HashSet<Layer>,
    pub mode: Mode,
    /// Earlier centres, oldest first; the last is the current centre.
    pub trail: Vec<Node>,
    pub selected: Option<Node>,
    /// Draw "made of", "groups" and "assigned to" as one box inside
    /// another instead of a line (see [`crate::layout::nesting`]).
    pub nest: bool,
    /// Draw lines across and down, round the boxes they do not join.
    pub manhattan: bool,
}

impl Session {
    pub fn new(g: &Graph, centre: Node) -> Session {
        let mut s = Session {
            centre,
            shown: BTreeSet::new(),
            lens: Lens::ALL,
            grow: Grow::Both,
            hidden: HashSet::new(),
            mode: Mode::Explore,
            trail: vec![centre],
            selected: Some(centre),
            nest: false,
            manhattan: false,
        };
        s.reset_shown(g);
        s
    }

    fn reset_shown(&mut self, g: &Graph) {
        self.shown = std::iter::once(self.centre)
            .chain(
                g.grow(self.centre, self.lens, self.grow, &self.hidden)
                    .into_iter()
                    .map(|r| r.node),
            )
            .collect();
    }

    /// Make `n` the centre, showing it and its neighbours.
    pub fn focus(&mut self, g: &Graph, n: Node) {
        self.centre = n;
        self.selected = Some(n);
        self.mode = Mode::Explore;
        if let Some(i) = self.trail.iter().position(|t| *t == n) {
            self.trail.truncate(i + 1);
        } else {
            self.trail.push(n);
            if self.trail.len() > TRAIL {
                self.trail.remove(0);
            }
        }
        self.reset_shown(g);
    }

    /// Show the next ring around `n` only.
    pub fn grow_at(&mut self, g: &Graph, n: Node) {
        for r in g.grow(n, self.lens, self.grow, &self.hidden) {
            self.shown.insert(r.node);
        }
        self.selected = Some(n);
    }

    /// The "+N" on a shown element; nothing outside explore mode.
    pub fn more(&self, g: &Graph, n: Node) -> usize {
        match self.mode {
            Mode::Explore => {
                let shown: HashSet<Node> = self.shown.iter().copied().collect();
                g.more(n, &shown, self.lens, self.grow, &self.hidden)
            }
            _ => 0,
        }
    }

    pub fn impact(&mut self, g: &Graph, n: Node, flow: Flow) {
        let mut imp = g.impact(n, self.lens, flow, 6);
        let mut keep = vec![n];
        keep.extend(imp.affected(g).into_iter().take(MAX_SHOWN - 1));
        let keep_set: HashSet<Node> = keep.iter().copied().collect();
        imp.steps.retain(|k, _| keep_set.contains(k));
        imp.reached_by.retain(|k, _| keep_set.contains(k));
        self.centre = n;
        self.selected = Some(n);
        self.shown = keep.into_iter().collect();
        self.mode = Mode::Impact(imp);
    }

    /// Show the shortest routes from `from` to `to`. Returns false, changing
    /// nothing, when there is none.
    pub fn route(&mut self, g: &Graph, from: Node, to: Node) -> bool {
        let routes = g.routes(from, to, self.lens, 10, 6);
        if routes.is_empty() {
            return false;
        }
        self.shown = routes
            .iter()
            .flat_map(|r| std::iter::once(r[0].from).chain(r.iter().map(|s| s.to)))
            .collect();
        self.centre = from;
        self.selected = Some(to);
        self.mode = Mode::Route {
            from,
            to,
            routes,
            pick: 0,
        };
        true
    }

    /// Show the next (or previous) of several equally short routes.
    pub fn next_route(&mut self, forward: bool) {
        if let Mode::Route { routes, pick, .. } = &mut self.mode {
            let n = routes.len();
            *pick = if forward {
                (*pick + 1) % n
            } else {
                (*pick + n - 1) % n
            };
        }
    }

    pub fn back_to_explore(&mut self, g: &Graph) {
        let c = self.centre;
        self.mode = Mode::Explore;
        self.centre = c;
        self.reset_shown(g);
    }

    /// Re-run the current question after the lens, direction or hidden
    /// layers changed. Explore keeps what was shown where it still connects.
    pub fn refresh(&mut self, g: &Graph) {
        match self.mode.clone() {
            Mode::Explore => {
                let before = std::mem::take(&mut self.shown);
                self.reset_shown(g);
                let candidates: HashSet<Node> = before
                    .into_iter()
                    .filter(|n| !self.hidden.contains(&g.node(*n).layer))
                    .chain(self.shown.iter().copied())
                    .collect();
                // Keep earlier elements that still touch something shown.
                let edges = g.edges_among(&candidates, self.lens, &self.hidden);
                let mut touched: HashSet<Node> = HashSet::from([self.centre]);
                for e in &edges {
                    let (a, b) = ends(g, e);
                    touched.insert(a);
                    touched.insert(b);
                }
                self.shown = candidates
                    .into_iter()
                    .filter(|n| touched.contains(n))
                    .collect();
            }
            Mode::Impact(i) => self.impact(g, i.start, i.flow),
            Mode::Route { from, to, .. } => {
                if !self.route(g, from, to) {
                    self.back_to_explore(g);
                }
            }
        }
    }

    pub fn toggle_layer(&mut self, g: &Graph, layer: Layer) -> bool {
        if g.node(self.centre).layer == layer && !self.hidden.contains(&layer) {
            return false;
        }
        if !self.hidden.remove(&layer) {
            self.hidden.insert(layer);
        }
        self.refresh(g);
        true
    }

    /// Lines to draw between shown elements.
    pub fn edges(&self, g: &Graph) -> Vec<Edge> {
        let shown: HashSet<Node> = self.shown.iter().copied().collect();
        let hidden = match self.mode {
            Mode::Explore => self.hidden.clone(),
            _ => HashSet::new(),
        };
        g.edges_among(&shown, self.lens, &hidden)
    }

    /// Relationships that carry the current question: the impact tree or
    /// the picked route. Empty while exploring.
    pub fn highlighted(&self) -> HashSet<crate::Rel> {
        match &self.mode {
            Mode::Explore => HashSet::new(),
            Mode::Impact(i) => i.reached_by.values().copied().collect(),
            Mode::Route { routes, pick, .. } => routes[*pick].iter().map(|s| s.rel).collect(),
        }
    }

    /// Elements on the picked route, for dimming the rest.
    pub fn on_route(&self) -> Option<HashSet<Node>> {
        match &self.mode {
            Mode::Route { routes, pick, .. } => {
                Some(routes[*pick].iter().flat_map(|s| [s.from, s.to]).collect())
            }
            _ => None,
        }
    }

    /// A plain-language account of what is on screen, written from the query
    /// result. An agent replaces this with its own words, citing the same
    /// elements.
    pub fn explain(&self, g: &Graph, registry: &Registry) -> Vec<String> {
        let name = |n: Node| g.node(n).name.clone();
        match &self.mode {
            Mode::Explore => {
                let n = self.shown.len().saturating_sub(1);
                vec![format!(
                    "{} has {n} neighbour{} shown. Click +N on any element to grow that branch, or double-click one to make it the centre.",
                    name(self.centre),
                    if n == 1 { "" } else { "s" }
                )]
            }
            Mode::Impact(imp) => {
                let hit = imp.affected(g);
                if hit.is_empty() {
                    return vec![match imp.flow {
                        Flow::Downstream => format!(
                            "Nothing relies on {} through the relationships shown.",
                            name(imp.start)
                        ),
                        Flow::Upstream => format!(
                            "{} relies on nothing through the relationships shown.",
                            name(imp.start)
                        ),
                    }];
                }
                let far = hit.iter().map(|n| imp.steps[n]).max().unwrap_or(0);
                let mut by_layer: Vec<(Layer, usize)> = vec![];
                for n in &hit {
                    let l = g.node(*n).layer;
                    match by_layer.iter_mut().find(|(x, _)| *x == l) {
                        Some((_, c)) => *c += 1,
                        None => by_layer.push((l, 1)),
                    }
                }
                by_layer.sort();
                let layers = by_layer
                    .iter()
                    .map(|(l, c)| format!("{c} {}", l.name().to_lowercase()))
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut out = vec![match imp.flow {
                    Flow::Downstream => format!(
                        "If {} stops working, {} elements are affected within {far} steps ({layers}).",
                        name(imp.start),
                        hit.len()
                    ),
                    Flow::Upstream => format!(
                        "{} relies on {} elements within {far} steps ({layers}).",
                        name(imp.start),
                        hit.len()
                    ),
                }];
                if imp.flow == Flow::Downstream {
                    let facing = |n: &&Node| {
                        let t = g.node(**n).ty.local_name();
                        matches!(
                            t,
                            "BusinessService" | "BusinessRole" | "BusinessActor" | "Product"
                        )
                    };
                    if let Some(&f) = hit.iter().find(facing) {
                        let route = imp.route_to(g, f);
                        let chain = std::iter::once(imp.start)
                            .chain(route.iter().map(|s| s.to))
                            .map(name)
                            .collect::<Vec<_>>()
                            .join(" → ");
                        out.push(format!(
                            "The first customer-facing effect is {}, {} steps away: {chain}.",
                            name(f),
                            imp.steps[&f]
                        ));
                    }
                } else {
                    let tech: Vec<String> = hit
                        .iter()
                        .filter(|n| g.node(**n).layer == Layer::Technology)
                        .take(4)
                        .map(|n| name(*n))
                        .collect();
                    if !tech.is_empty() {
                        out.push(format!("Its technology dependencies: {}.", tech.join(", ")));
                    }
                }
                out
            }
            Mode::Route {
                routes,
                pick,
                from,
                to,
                ..
            } => {
                let r = &routes[*pick];
                let mut out = vec![format!(
                    "{} to {}: {} step{}{}. {}.",
                    name(*from),
                    name(*to),
                    r.len(),
                    if r.len() == 1 { "" } else { "s" },
                    if routes.len() > 1 {
                        format!(", route {} of {} equally short", pick + 1, routes.len())
                    } else {
                        String::new()
                    },
                    g.describe(r)
                )];
                out.push(match derive(g, registry, r) {
                    Some(d) => format!(
                        "Derived: {} {} {}. {}",
                        name(d.source),
                        d.kind.verb().0,
                        name(d.target),
                        match d.certainty {
                            Certainty::Valid => format!("This is a valid derivation ({}), so it can be drawn as a derived line.", rules(&d.rules)),
                            Certainty::Potential => format!("This is only a potential derivation ({}), so someone should confirm it.", rules(&d.rules)),
                        }
                    ),
                    None => "No relationship can be derived: the route only shows the two are connected.".into(),
                });
                out
            }
        }
    }
}

fn rules(r: &[&str]) -> String {
    if r.is_empty() {
        "it is a direct relationship".into()
    } else {
        format!("ArchiMate 3.2 rules {}", r.join(", "))
    }
}

/// The two ends of a line.
pub fn ends(g: &Graph, e: &Edge) -> (Node, Node) {
    match e {
        Edge::Direct(r) => (g.rel(*r).source, g.rel(*r).target),
        Edge::Via { a, b, .. } => (*a, *b),
    }
}

impl Session {
    /// The picture as an ordinary ArchiMate view, laid out where Lens put
    /// things: every shown element, and every shown relationship between
    /// two of them. "Via" links are left out because they are not
    /// relationships. Create it with `Command::CreateView`.
    pub fn to_view(
        &self,
        g: &Graph,
        placement: &crate::Placement,
        size: crate::BoxSize,
        name: &str,
    ) -> motif_model::view::View {
        use motif_model::view::{Bounds, View, ViewConnection, ViewObject};
        use motif_model::ObjectId;
        let t = motif_archimate::t;
        let shown: Vec<Node> = self
            .shown
            .iter()
            .copied()
            .filter(|n| !g.node(*n).is_relationship && placement.at.contains_key(n))
            .collect();
        // Each box's top-left corner, from its centre and size.
        let corner = |n: Node| {
            let (x, y) = placement.at[&n];
            let (w, h) = placement.box_of(n, size);
            (x - w / 2.0, y - h / 2.0)
        };
        let top = |n: &Node| !placement.parent.contains_key(n);
        let x0 = shown
            .iter()
            .filter(|n| top(n))
            .map(|n| corner(*n).0)
            .fold(f64::MAX, f64::min);
        let y0 = shown
            .iter()
            .filter(|n| top(n))
            .map(|n| corner(*n).1)
            .fold(f64::MAX, f64::min);
        // Shape ids carry the view's id, so saving twice never repeats one.
        let view_id = ObjectId::new();
        let shape_id = |n: Node| ObjectId(format!("{}-{}", view_id, g.node(n).id));
        let mut objects: std::collections::HashMap<Node, ViewObject> = shown
            .iter()
            .map(|&n| {
                let (x, y) = corner(n);
                // Archi keeps a nested shape's place relative to its holder.
                let (ox, oy) = match placement.parent.get(&n) {
                    Some(p) => corner(*p),
                    None => (x0 - 24.0, y0 - 24.0),
                };
                let (w, h) = placement.box_of(n, size);
                let o = ViewObject {
                    id: shape_id(n),
                    ty: t("DiagramObject"),
                    name: String::new(),
                    bounds: Some(Bounds {
                        x: Some((x - ox).round() as i32),
                        y: Some((y - oy).round() as i32),
                        width: Some(w.round() as i32),
                        height: Some(h.round() as i32),
                    }),
                    concept: Some(g.node(n).id.clone()),
                    view_ref: None,
                    style: Default::default(),
                    picture: None,
                    texts: Default::default(),
                    properties: vec![],
                    features: vec![],
                    children: vec![],
                    connections: vec![],
                };
                (n, o)
            })
            .collect();
        for e in self.edges(g) {
            let Edge::Direct(r) = e else { continue };
            let rel = g.rel(r);
            if !objects.contains_key(&rel.target) {
                continue;
            }
            // The nesting already says it, as in Archi.
            if placement.nested_pair(rel.source, rel.target) {
                continue;
            }
            let Some(o) = objects.get_mut(&rel.source) else {
                continue;
            };
            o.connections.push(ViewConnection {
                id: ObjectId(format!("{}-{}", view_id, rel.id)),
                ty: t("Connection"),
                name: String::new(),
                source: shape_id(rel.source),
                target: shape_id(rel.target),
                relationship: Some(rel.id.clone()),
                bendpoints: vec![],
                style: Default::default(),
                texts: Default::default(),
                properties: vec![],
                features: vec![],
                connections: vec![],
            });
        }
        // Put nested shapes inside their holders, deepest first.
        let mut nested: Vec<Node> = shown.iter().copied().filter(|n| !top(n)).collect();
        nested.sort_by_key(|n| std::cmp::Reverse(placement.depth_of(*n)));
        for n in nested {
            let p = placement.parent[&n];
            if let Some(o) = objects.remove(&n) {
                if let Some(holder) = objects.get_mut(&p) {
                    holder.children.push(o);
                }
            }
        }
        let objects: Vec<ViewObject> = shown.iter().filter_map(|n| objects.remove(n)).collect();
        let mut v = View::new(view_id.clone(), t("ArchimateDiagramModel"), name);
        v.documentation = format!("Saved from Lens, centred on {}.", g.node(self.centre).name);
        v.children = objects;
        v
    }
}
