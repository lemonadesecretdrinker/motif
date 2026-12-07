//! Relationship exploration for Lens, the command line and agents.
//!
//! A [`Graph`] is an indexed snapshot of what one actor may read, built
//! through [`motif_model::query::Query`] so security labels apply: an object
//! the actor cannot read is never a node, an edge or a hop.
//!
//! On top of it:
//! - [`Graph::grow`]: the elements one step from an element, filtered by
//!   [`Lens`] and by meaning-based [`Grow`] direction, stepping through
//!   hidden layers and reporting what was hidden.
//! - [`Graph::edges_among`]: the relationships to draw between shown
//!   elements, plus "via" links through hidden ones.
//! - [`Graph::impact`]: what relies on an element (downstream) or what it
//!   relies on (upstream), with the route to each.
//! - [`Graph::routes`]: every shortest route between two elements.
//! - [`derive`]: the relationship a route implies, by the ArchiMate 3.2
//!   derivation rules (Appendix B), checked against the metamodel.
//!
//! Archi's Visualiser (`com.archimatetool.zest`) offers one global depth,
//! source/target direction and type filters that leave islands; this crate is
//! what replaces it.

pub mod derive;
pub mod layout;
pub mod session;

use motif_meta::{Registry, TypeRef};
use motif_model::query::Query;
use motif_model::ObjectId;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

pub use derive::{derive, Certainty, Derived};
pub use layout::{place, Arrangement, BoxSize, Placement};
pub use session::{Mode, Session};

/// Index of a node in a [`Graph`].
pub type Node = usize;
/// Index of a relationship in a [`Graph`].
pub type Rel = usize;

/// The ArchiMate relationship types, plus anything from another metamodel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Composition,
    Aggregation,
    Assignment,
    Realization,
    Serving,
    Access,
    Influence,
    Association,
    Triggering,
    Flow,
    Specialization,
    Other,
}

/// ArchiMate's relationship categories (section 5 of the specification).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Structural,
    Dependency,
    Dynamic,
    Specialization,
    Other,
}

impl Kind {
    pub fn of(ty: &TypeRef) -> Kind {
        if ty.package() != motif_archimate::PREFIX {
            return Kind::Other;
        }
        match ty.local_name() {
            "CompositionRelationship" => Kind::Composition,
            "AggregationRelationship" => Kind::Aggregation,
            "AssignmentRelationship" => Kind::Assignment,
            "RealizationRelationship" => Kind::Realization,
            "ServingRelationship" => Kind::Serving,
            "AccessRelationship" => Kind::Access,
            "InfluenceRelationship" => Kind::Influence,
            "AssociationRelationship" => Kind::Association,
            "TriggeringRelationship" => Kind::Triggering,
            "FlowRelationship" => Kind::Flow,
            "SpecializationRelationship" => Kind::Specialization,
            _ => Kind::Other,
        }
    }

    pub fn type_ref(self) -> Option<TypeRef> {
        let n = match self {
            Kind::Composition => "CompositionRelationship",
            Kind::Aggregation => "AggregationRelationship",
            Kind::Assignment => "AssignmentRelationship",
            Kind::Realization => "RealizationRelationship",
            Kind::Serving => "ServingRelationship",
            Kind::Access => "AccessRelationship",
            Kind::Influence => "InfluenceRelationship",
            Kind::Association => "AssociationRelationship",
            Kind::Triggering => "TriggeringRelationship",
            Kind::Flow => "FlowRelationship",
            Kind::Specialization => "SpecializationRelationship",
            Kind::Other => return None,
        };
        Some(motif_archimate::t(n))
    }

    pub fn category(self) -> Category {
        match self {
            Kind::Composition | Kind::Aggregation | Kind::Assignment | Kind::Realization => {
                Category::Structural
            }
            Kind::Serving | Kind::Access | Kind::Influence | Kind::Association => {
                Category::Dependency
            }
            Kind::Triggering | Kind::Flow => Category::Dynamic,
            Kind::Specialization => Category::Specialization,
            Kind::Other => Category::Other,
        }
    }

    /// Lens's grouping for the toolbar: association has its own lens because
    /// it says nothing about reliance.
    pub fn lens(self) -> Lens {
        match self {
            Kind::Association | Kind::Other => Lens::ASSOCIATION,
            Kind::Composition | Kind::Aggregation | Kind::Specialization => Lens::STRUCTURE,
            Kind::Triggering | Kind::Flow => Lens::BEHAVIOUR,
            Kind::Assignment
            | Kind::Realization
            | Kind::Serving
            | Kind::Access
            | Kind::Influence => Lens::DEPENDENCY,
        }
    }

    /// Present-tense verb for "source <verb> target", and its passive form.
    pub fn verb(self) -> (&'static str, &'static str) {
        match self {
            Kind::Composition => ("is composed of", "is part of"),
            Kind::Aggregation => ("aggregates", "is aggregated in"),
            Kind::Assignment => ("is assigned to", "has assigned"),
            Kind::Realization => ("realizes", "is realized by"),
            Kind::Serving => ("serves", "is served by"),
            Kind::Access => ("accesses", "is accessed by"),
            Kind::Influence => ("influences", "is influenced by"),
            Kind::Association => ("is associated with", "is associated with"),
            Kind::Triggering => ("triggers", "is triggered by"),
            Kind::Flow => ("flows to", "receives a flow from"),
            Kind::Specialization => ("specialises", "is specialised by"),
            Kind::Other => ("is related to", "is related to"),
        }
    }
}

/// Which relationship groups to follow. Combine with `|`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lens(u8);

impl Lens {
    pub const DEPENDENCY: Lens = Lens(1);
    pub const STRUCTURE: Lens = Lens(2);
    pub const BEHAVIOUR: Lens = Lens(4);
    pub const ASSOCIATION: Lens = Lens(8);
    pub const ALL: Lens = Lens(15);

    pub fn contains(self, other: Lens) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }

    pub fn follows(self, kind: Kind) -> bool {
        self.contains(kind.lens())
    }

    /// Parse a comma-separated list: dependency, structure, behaviour,
    /// association, all.
    pub fn parse(s: &str) -> Result<Lens, String> {
        let mut l = Lens(0);
        for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            l = l | match part.to_lowercase().as_str() {
                "dependency" | "dep" => Lens::DEPENDENCY,
                "structure" | "struct" => Lens::STRUCTURE,
                "behaviour" | "behavior" | "dynamic" => Lens::BEHAVIOUR,
                "association" => Lens::ASSOCIATION,
                "all" => Lens::ALL,
                other => return Err(format!("unknown lens {other:?}")),
            };
        }
        if l.0 == 0 {
            Err("no lens given".into())
        } else {
            Ok(l)
        }
    }
}

impl std::ops::BitOr for Lens {
    type Output = Lens;
    fn bitor(self, o: Lens) -> Lens {
        Lens(self.0 | o.0)
    }
}

/// ArchiMate layers (and domains outside the core), from the metamodel's
/// abstract layer types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layer {
    Motivation,
    Strategy,
    Business,
    Application,
    Technology,
    Physical,
    Implementation,
    Other,
}

impl Layer {
    pub const ALL: [Layer; 8] = [
        Layer::Motivation,
        Layer::Strategy,
        Layer::Business,
        Layer::Application,
        Layer::Technology,
        Layer::Physical,
        Layer::Implementation,
        Layer::Other,
    ];

    pub fn of(registry: &Registry, ty: &TypeRef) -> Layer {
        const ROOTS: [(&str, Layer); 7] = [
            ("MotivationElement", Layer::Motivation),
            ("StrategyElement", Layer::Strategy),
            ("BusinessElement", Layer::Business),
            ("ApplicationElement", Layer::Application),
            ("TechnologyElement", Layer::Technology),
            ("PhysicalElement", Layer::Physical),
            ("ImplementationMigrationElement", Layer::Implementation),
        ];
        let ancestry = registry.ancestry(ty);
        // Physical elements are also technology elements in Archi's Ecore,
        // so test the more specific root first.
        if ancestry.contains(&motif_archimate::t("PhysicalElement")) {
            return Layer::Physical;
        }
        ROOTS
            .iter()
            .find(|(root, _)| ancestry.contains(&motif_archimate::t(root)))
            .map(|(_, l)| *l)
            .unwrap_or(Layer::Other)
    }

    pub fn name(self) -> &'static str {
        match self {
            Layer::Motivation => "Motivation",
            Layer::Strategy => "Strategy",
            Layer::Business => "Business",
            Layer::Application => "Application",
            Layer::Technology => "Technology",
            Layer::Physical => "Physical",
            Layer::Implementation => "Implementation",
            Layer::Other => "Other",
        }
    }

    pub fn parse(s: &str) -> Option<Layer> {
        let s = s.to_lowercase();
        Layer::ALL
            .into_iter()
            .find(|l| l.name().to_lowercase() == s || (s == "tech" && *l == Layer::Technology))
    }
}

/// Which way to grow, by meaning rather than by source and target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grow {
    Both,
    /// What the element relies on.
    Needs,
    /// What relies on the element.
    NeededBy,
}

/// Which way impact travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// What relies on the start, directly or indirectly: what breaks if it fails.
    Downstream,
    /// What the start relies on.
    Upstream,
}

#[derive(Clone, Debug)]
pub struct NodeInfo {
    pub id: ObjectId,
    pub ty: TypeRef,
    pub name: String,
    pub layer: Layer,
    /// Relationships can be endpoints of other relationships in ArchiMate 3;
    /// they appear here as nodes too, which Archi's Visualiser drops.
    pub is_relationship: bool,
}

#[derive(Clone, Debug)]
pub struct RelInfo {
    pub id: ObjectId,
    pub ty: TypeRef,
    pub kind: Kind,
    pub name: String,
    pub source: Node,
    pub target: Node,
    /// `write`, `read`, `access` or `readwrite` for access relationships.
    pub access: Option<String>,
}

impl RelInfo {
    pub fn other(&self, n: Node) -> Node {
        if self.source == n {
            self.target
        } else {
            self.source
        }
    }

    /// The `(provider, dependent)` pair: the dependent relies on the provider.
    ///
    /// Serving, realization, assignment, triggering and flow: the target
    /// relies on the source. Access: the behaviour relies on the data.
    /// Composition and aggregation: the whole relies on its parts.
    /// Association, influence and specialization carry no reliance.
    pub fn reliance(&self) -> Option<(Node, Node)> {
        match self.kind {
            Kind::Serving
            | Kind::Realization
            | Kind::Assignment
            | Kind::Triggering
            | Kind::Flow => Some((self.source, self.target)),
            Kind::Access | Kind::Composition | Kind::Aggregation => {
                Some((self.target, self.source))
            }
            _ => None,
        }
    }

    /// The verb from `from`'s side, e.g. "serves" or "is served by".
    pub fn verb_from(&self, from: Node) -> &'static str {
        let forward = self.source == from;
        if self.kind == Kind::Access {
            let (a, p) = match self.access.as_deref() {
                Some("write") => ("writes", "is written by"),
                Some("read") => ("reads", "is read by"),
                Some("readwrite") => ("reads and writes", "is read and written by"),
                _ => ("accesses", "is accessed by"),
            };
            return if forward { a } else { p };
        }
        let (a, p) = self.kind.verb();
        if forward {
            a
        } else {
            p
        }
    }
}

/// One element reached by [`Graph::grow`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub node: Node,
    /// Hidden elements stepped through to get here; empty for a direct link.
    pub via: Vec<Node>,
}

/// A line to draw between two shown elements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edge {
    Direct(Rel),
    /// Connected through hidden elements, named so nothing is lost silently.
    Via {
        a: Node,
        b: Node,
        through: BTreeSet<Node>,
    },
}

/// The result of [`Graph::impact`].
#[derive(Clone, Debug)]
pub struct Impact {
    pub start: Node,
    pub flow: Flow,
    /// Steps from the start, for every element reached (the start is 0).
    pub steps: HashMap<Node, usize>,
    /// The relationship each element was reached by.
    pub reached_by: HashMap<Node, Rel>,
}

impl Impact {
    /// Reached elements, nearest first, the start left out.
    pub fn affected(&self, g: &Graph) -> Vec<Node> {
        let mut v: Vec<Node> = self
            .steps
            .keys()
            .copied()
            .filter(|n| *n != self.start)
            .collect();
        v.sort_by(|a, b| {
            self.steps[a]
                .cmp(&self.steps[b])
                .then_with(|| g.node(*a).name.cmp(&g.node(*b).name))
        });
        v
    }

    /// The route from the start to `n`, as steps.
    pub fn route_to(&self, g: &Graph, n: Node) -> Vec<Step> {
        let mut out = vec![];
        let mut cur = n;
        while let Some(&r) = self.reached_by.get(&cur) {
            let prev = g.rel(r).other(cur);
            out.push(Step {
                rel: r,
                from: prev,
                to: cur,
            });
            cur = prev;
        }
        out.reverse();
        out
    }
}

/// One hop of a route: `from` and `to` are joined by `rel`, in either direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub rel: Rel,
    pub from: Node,
    pub to: Node,
}

/// An indexed snapshot of a model as one actor may read it.
pub struct Graph {
    nodes: Vec<NodeInfo>,
    rels: Vec<RelInfo>,
    adj: Vec<Vec<Rel>>,
    index: HashMap<ObjectId, Node>,
}

impl Graph {
    pub fn new(q: &Query<'_>, registry: &Registry) -> Graph {
        let mut g = Graph {
            nodes: vec![],
            rels: vec![],
            adj: vec![],
            index: HashMap::new(),
        };
        for c in q.concepts() {
            let n = g.nodes.len();
            g.index.insert(c.id.clone(), n);
            g.nodes.push(NodeInfo {
                id: c.id.clone(),
                ty: c.ty.clone(),
                name: c.name.clone(),
                layer: Layer::of(registry, &c.ty),
                is_relationship: c.endpoints.is_some(),
            });
            g.adj.push(vec![]);
        }
        for c in q.relationships() {
            let e = c.endpoints.as_ref().expect("relationship");
            let (Some(&s), Some(&t)) = (g.index.get(&e.source), g.index.get(&e.target)) else {
                // An endpoint the actor cannot read: leave the line out.
                continue;
            };
            let r = g.rels.len();
            g.rels.push(RelInfo {
                id: c.id.clone(),
                ty: c.ty.clone(),
                kind: Kind::of(&c.ty),
                name: c.name.clone(),
                source: s,
                target: t,
                access: match c.attributes.get("accessType") {
                    Some(motif_meta::Value::String(v)) => Some(v.clone()),
                    _ => None,
                },
            });
            g.adj[s].push(r);
            g.adj[t].push(r);
        }
        g
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node(&self, n: Node) -> &NodeInfo {
        &self.nodes[n]
    }

    pub fn rel(&self, r: Rel) -> &RelInfo {
        &self.rels[r]
    }

    pub fn rels(&self) -> &[RelInfo] {
        &self.rels
    }

    /// Relationships touching `n`.
    pub fn touching(&self, n: Node) -> &[Rel] {
        &self.adj[n]
    }

    pub fn lookup(&self, id: &ObjectId) -> Option<Node> {
        self.index.get(id).copied()
    }

    /// Elements (not relationships) with exactly this name, ignoring case.
    /// Elements with this name, ignoring case and runs of spaces, best
    /// connected first.
    pub fn named(&self, name: &str) -> Vec<Node> {
        let n = loose(name);
        let mut found: Vec<Node> = (0..self.nodes.len())
            .filter(|&i| !self.nodes[i].is_relationship && loose(&self.nodes[i].name) == n)
            .collect();
        found.sort_by_key(|&i| (std::cmp::Reverse(self.touching(i).len()), i));
        found
    }

    /// Whether `n` is outside every hidden layer.
    fn is_shown(&self, n: Node, hidden: &HashSet<Layer>) -> bool {
        !hidden.contains(&self.nodes[n].layer)
    }

    fn grow_ok(&self, r: &RelInfo, from: Node, dir: Grow) -> bool {
        match dir {
            Grow::Both => true,
            Grow::Needs => r.reliance().is_some_and(|(_, dep)| dep == from),
            Grow::NeededBy => r.reliance().is_some_and(|(prov, _)| prov == from),
        }
    }

    /// The elements one step from `n`, following `lens` in direction `dir`.
    /// An element in a hidden layer is stepped through (once) and reported
    /// in [`Reach::via`].
    pub fn grow(&self, n: Node, lens: Lens, dir: Grow, hidden: &HashSet<Layer>) -> Vec<Reach> {
        let mut out: Vec<Reach> = vec![];
        let mut add = |node: Node, via: Option<Node>| {
            if let Some(r) = out.iter_mut().find(|r| r.node == node) {
                if r.via.is_empty() {
                    return;
                }
                match via {
                    None => r.via.clear(),
                    Some(v) if !r.via.contains(&v) => r.via.push(v),
                    _ => {}
                }
            } else {
                out.push(Reach {
                    node,
                    via: via.into_iter().collect(),
                });
            }
        };
        for &r in &self.adj[n] {
            let rel = &self.rels[r];
            if !lens.follows(rel.kind) || !self.grow_ok(rel, n, dir) {
                continue;
            }
            let o = rel.other(n);
            if o == n {
                continue;
            }
            if self.is_shown(o, hidden) {
                add(o, None);
                continue;
            }
            for &r2 in &self.adj[o] {
                let rel2 = &self.rels[r2];
                let o2 = rel2.other(o);
                if lens.follows(rel2.kind) && o2 != n && self.is_shown(o2, hidden) {
                    add(o2, Some(o));
                }
            }
        }
        out.sort_by_key(|r| r.node);
        out
    }

    /// How many elements [`Graph::grow`] would add that are not yet shown:
    /// the "+N" on a node.
    pub fn more(
        &self,
        n: Node,
        shown: &HashSet<Node>,
        lens: Lens,
        dir: Grow,
        hidden: &HashSet<Layer>,
    ) -> usize {
        self.grow(n, lens, dir, hidden)
            .iter()
            .filter(|r| !shown.contains(&r.node))
            .count()
    }

    /// The lines to draw between shown elements: every followed relationship
    /// between two of them, plus a [`Edge::Via`] for each pair joined only
    /// through one hidden element.
    pub fn edges_among(
        &self,
        shown: &HashSet<Node>,
        lens: Lens,
        hidden: &HashSet<Layer>,
    ) -> Vec<Edge> {
        let mut out = vec![];
        let mut direct: HashSet<(Node, Node)> = HashSet::new();
        for (i, r) in self.rels.iter().enumerate() {
            if lens.follows(r.kind) && shown.contains(&r.source) && shown.contains(&r.target) {
                out.push(Edge::Direct(i));
                direct.insert((r.source.min(r.target), r.source.max(r.target)));
            }
        }
        let mut via: std::collections::BTreeMap<(Node, Node), BTreeSet<Node>> = Default::default();
        let mut sorted: Vec<Node> = shown.iter().copied().collect();
        sorted.sort();
        for v in sorted {
            for &r in &self.adj[v] {
                let rel = &self.rels[r];
                let h = rel.other(v);
                if !lens.follows(rel.kind) || self.is_shown(h, hidden) {
                    continue;
                }
                for &r2 in &self.adj[h] {
                    let rel2 = &self.rels[r2];
                    let w = rel2.other(h);
                    if lens.follows(rel2.kind) && w > v && shown.contains(&w) {
                        via.entry((v, w)).or_default().insert(h);
                    }
                }
            }
        }
        out.extend(
            via.into_iter()
                .map(|((a, b), through)| Edge::Via { a, b, through }),
        );
        out
    }

    /// What relies on `start` ([`Flow::Downstream`]) or what it relies on
    /// ([`Flow::Upstream`]), up to `max_steps` away, by [`RelInfo::reliance`].
    pub fn impact(&self, start: Node, lens: Lens, flow: Flow, max_steps: usize) -> Impact {
        let mut steps = HashMap::from([(start, 0)]);
        let mut reached_by = HashMap::new();
        let mut q = VecDeque::from([start]);
        while let Some(n) = q.pop_front() {
            let d = steps[&n];
            if d >= max_steps {
                continue;
            }
            for &r in &self.adj[n] {
                let rel = &self.rels[r];
                if !lens.follows(rel.kind) {
                    continue;
                }
                let Some((prov, dep)) = rel.reliance() else {
                    continue;
                };
                let next = match flow {
                    Flow::Downstream if prov == n => dep,
                    Flow::Upstream if dep == n => prov,
                    _ => continue,
                };
                if let std::collections::hash_map::Entry::Vacant(e) = steps.entry(next) {
                    e.insert(d + 1);
                    reached_by.insert(next, r);
                    q.push_back(next);
                }
            }
        }
        Impact {
            start,
            flow,
            steps,
            reached_by,
        }
    }

    /// Every shortest route from `a` to `b` following `lens` in any
    /// direction, at most `max_len` steps and `limit` routes, in a stable
    /// order.
    pub fn routes(
        &self,
        a: Node,
        b: Node,
        lens: Lens,
        max_len: usize,
        limit: usize,
    ) -> Vec<Vec<Step>> {
        if a == b {
            return vec![];
        }
        let mut dist = HashMap::from([(a, 0usize)]);
        let mut parents: HashMap<Node, Vec<(Node, Rel)>> = HashMap::new();
        let mut q = VecDeque::from([a]);
        while let Some(n) = q.pop_front() {
            let d = dist[&n];
            if n == b || d >= max_len {
                continue;
            }
            for &r in &self.adj[n] {
                let rel = &self.rels[r];
                if !lens.follows(rel.kind) {
                    continue;
                }
                let o = rel.other(n);
                match dist.get(&o) {
                    None => {
                        dist.insert(o, d + 1);
                        parents.insert(o, vec![(n, r)]);
                        q.push_back(o);
                    }
                    Some(&od) if od == d + 1 => parents.get_mut(&o).unwrap().push((n, r)),
                    _ => {}
                }
            }
        }
        if !dist.contains_key(&b) {
            return vec![];
        }
        let mut out = vec![];
        let mut acc = vec![];
        self.unwind(a, b, &parents, &mut acc, &mut out, limit);
        out
    }

    fn unwind(
        &self,
        a: Node,
        n: Node,
        parents: &HashMap<Node, Vec<(Node, Rel)>>,
        acc: &mut Vec<Step>,
        out: &mut Vec<Vec<Step>>,
        limit: usize,
    ) {
        if out.len() >= limit {
            return;
        }
        if n == a {
            out.push(acc.iter().rev().copied().collect());
            return;
        }
        for &(p, r) in &parents[&n] {
            acc.push(Step {
                rel: r,
                from: p,
                to: n,
            });
            self.unwind(a, p, parents, acc, out, limit);
            acc.pop();
        }
    }

    /// A route in words: "A serves B; B is realized by C".
    pub fn describe(&self, route: &[Step]) -> String {
        route
            .iter()
            .map(|s| {
                format!(
                    "{} {} {}",
                    self.nodes[s.from].name,
                    self.rels[s.rel].verb_from(s.from),
                    self.nodes[s.to].name
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// A name for matching: lower case, with runs of white space as one space.
pub fn loose(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
