//! Derived relationships, by the derivation rules of ArchiMate 3.2,
//! Appendix B: valid derivations DR 1 to DR 8 (B.2) and potential
//! derivations PDR 1 to PDR 11 (B.3). PDR 12 needs a Grouping and is not
//! applied. A route is folded pair by pair from its start; the result must
//! also be a relationship the metamodel allows between its endpoints, which
//! is how the restrictions of B.4 are applied (Archi's `relationships.xml`
//! already reflects them).

use crate::{Category, Graph, Kind, Node, Step};
use motif_meta::Registry;

/// How sure a derivation is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Certainty {
    /// Only potential-derivation rules (B.3) were needed somewhere: it may
    /// hold, and should be confirmed by someone.
    Potential,
    /// Only valid-derivation rules (B.2): it holds in any model.
    Valid,
}

/// A relationship implied by a route.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Derived {
    pub kind: Kind,
    pub source: Node,
    pub target: Node,
    pub certainty: Certainty,
    /// The rules applied, in order, e.g. `["DR 2", "DR 3"]`.
    pub rules: Vec<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum V {
    A,
    B,
    C,
}

/// A derivation rule: p(p.0, p.1):S and q(q.0, q.1):T give r(r.0, r.1):U
/// where U = result(S, T).
struct Rule {
    name: &'static str,
    valid: bool,
    p: (V, V),
    q: (V, V),
    r: (V, V),
    result: fn(Kind, Kind) -> Option<Kind>,
}

fn structural(k: Kind) -> bool {
    k.category() == Category::Structural
}
fn dependency(k: Kind) -> bool {
    k.category() == Category::Dependency
}
fn dynamic(k: Kind) -> bool {
    k.category() == Category::Dynamic
}

/// Weakest to strongest, as B.2 orders structural relationships.
fn structural_rank(k: Kind) -> usize {
    [
        Kind::Realization,
        Kind::Assignment,
        Kind::Aggregation,
        Kind::Composition,
    ]
    .iter()
    .position(|x| *x == k)
    .unwrap_or(0)
}

/// Weakest to strongest, as B.3 orders dependency relationships.
fn dependency_rank(k: Kind) -> usize {
    [
        Kind::Association,
        Kind::Influence,
        Kind::Access,
        Kind::Serving,
    ]
    .iter()
    .position(|x| *x == k)
    .unwrap_or(0)
}

use V::{A, B, C};

const RULES: &[Rule] = &[
    Rule {
        name: "DR 1",
        valid: true,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| (s == Kind::Specialization && t == Kind::Specialization).then_some(s),
    },
    Rule {
        name: "DR 2",
        valid: true,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| {
            (structural(s) && structural(t)).then(|| {
                if structural_rank(s) <= structural_rank(t) {
                    s
                } else {
                    t
                }
            })
        },
    },
    Rule {
        name: "DR 3",
        valid: true,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| (structural(s) && dependency(t)).then_some(t),
    },
    Rule {
        name: "DR 4",
        valid: true,
        p: (A, B),
        q: (C, B),
        r: (C, A),
        result: |s, t| (structural(s) && dependency(t)).then_some(t),
    },
    Rule {
        name: "DR 5",
        valid: true,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| (structural(s) && dynamic(t)).then_some(t),
    },
    Rule {
        name: "DR 6",
        valid: true,
        p: (A, B),
        q: (C, B),
        r: (C, A),
        result: |s, t| (structural(s) && t == Kind::Flow).then_some(t),
    },
    Rule {
        name: "DR 7",
        valid: true,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| (s == Kind::Triggering && structural(t)).then_some(s),
    },
    Rule {
        name: "DR 8",
        valid: true,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| (s == Kind::Triggering && t == Kind::Triggering).then_some(s),
    },
    Rule {
        name: "PDR 1",
        valid: false,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| {
            (s == Kind::Specialization && (structural(t) || dependency(t) || dynamic(t)))
                .then_some(t)
        },
    },
    Rule {
        name: "PDR 2",
        valid: false,
        p: (A, B),
        q: (C, B),
        r: (C, A),
        result: |s, t| {
            (s == Kind::Specialization && (structural(t) || dependency(t) || dynamic(t)))
                .then_some(t)
        },
    },
    Rule {
        name: "PDR 3",
        valid: false,
        p: (A, B),
        q: (A, C),
        r: (B, C),
        result: |s, t| {
            (s == Kind::Specialization && (structural(t) || dependency(t) || dynamic(t)))
                .then_some(t)
        },
    },
    Rule {
        name: "PDR 4",
        valid: false,
        p: (A, B),
        q: (C, A),
        r: (C, B),
        result: |s, t| {
            (s == Kind::Specialization && (structural(t) || dependency(t) || dynamic(t)))
                .then_some(t)
        },
    },
    Rule {
        name: "PDR 5",
        valid: false,
        p: (A, B),
        q: (C, A),
        r: (C, B),
        result: |s, t| (structural(s) && dependency(t)).then_some(t),
    },
    Rule {
        name: "PDR 6",
        valid: false,
        p: (A, B),
        q: (A, C),
        r: (B, C),
        result: |s, t| (structural(s) && dependency(t)).then_some(t),
    },
    Rule {
        name: "PDR 7",
        valid: false,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| {
            (dependency(s) && dependency(t)).then(|| {
                if dependency_rank(s) <= dependency_rank(t) {
                    s
                } else {
                    t
                }
            })
        },
    },
    Rule {
        name: "PDR 8",
        valid: false,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| (s == Kind::Flow && structural(t)).then_some(s),
    },
    Rule {
        name: "PDR 9",
        valid: false,
        p: (A, B),
        q: (A, C),
        r: (B, C),
        result: |s, t| (structural(s) && dynamic(t)).then_some(t),
    },
    Rule {
        name: "PDR 10",
        valid: false,
        p: (A, B),
        q: (B, C),
        r: (A, C),
        result: |s, t| (s == Kind::Flow && t == Kind::Flow).then_some(s),
    },
    Rule {
        name: "PDR 11",
        valid: false,
        p: (A, B),
        q: (C, B),
        r: (A, C),
        result: |s, t| (s == Kind::Triggering && structural(t)).then_some(s),
    },
];

/// A relationship as (source, target, kind).
type Arrow = (Node, Node, Kind);

/// Bind p and q to a rule's pattern; returns the derived arrow if the
/// pattern fits and the result joins `ends`.
fn apply(rule: &Rule, p: Arrow, q: Arrow, ends: (Node, Node)) -> Option<Arrow> {
    let mut bind: [Option<Node>; 3] = [None; 3];
    let slot = |v: V| match v {
        A => 0,
        B => 1,
        C => 2,
    };
    for (v, n) in [
        (rule.p.0, p.0),
        (rule.p.1, p.1),
        (rule.q.0, q.0),
        (rule.q.1, q.1),
    ] {
        match bind[slot(v)] {
            None => bind[slot(v)] = Some(n),
            Some(m) if m == n => {}
            _ => return None,
        }
    }
    let [Some(a), Some(b), Some(c)] = bind else {
        return None;
    };
    if a == b || b == c || a == c {
        return None;
    }
    let kind = (rule.result)(p.2, q.2)?;
    let get = |v: V| [a, b, c][slot(v)];
    let r = (get(rule.r.0), get(rule.r.1));
    let joins = (r.0 == ends.0 && r.1 == ends.1) || (r.0 == ends.1 && r.1 == ends.0);
    joins.then_some((r.0, r.1, kind))
}

/// Combine two relationships sharing one element, valid rules first.
fn combine(x: Arrow, y: Arrow, ends: (Node, Node)) -> Option<(Arrow, &'static Rule)> {
    for valid in [true, false] {
        for rule in RULES.iter().filter(|r| r.valid == valid) {
            for (p, q) in [(x, y), (y, x)] {
                if let Some(r) = apply(rule, p, q, ends) {
                    return Some((r, rule));
                }
            }
        }
    }
    None
}

/// The relationship a route implies between its first and last element, if
/// the derivation rules give one the metamodel allows.
pub fn derive(g: &Graph, registry: &Registry, route: &[Step]) -> Option<Derived> {
    let first = route.first()?;
    let start = first.from;
    let arrow = |s: &Step| {
        let r = g.rel(s.rel);
        (r.source, r.target, r.kind)
    };
    let mut cur = arrow(first);
    if cur.2 == Kind::Other {
        return None;
    }
    let mut certainty = Certainty::Valid;
    let mut rules = vec![];
    for s in &route[1..] {
        let next = arrow(s);
        if next.2 == Kind::Other {
            return None;
        }
        let (r, rule) = combine(cur, next, (start, s.to))?;
        if !rule.valid {
            certainty = Certainty::Potential;
        }
        rules.push(rule.name);
        cur = r;
    }
    let (source, target, kind) = cur;
    // B.4 restrictions, via the metamodel's own relationship table.
    let ty = kind.type_ref()?;
    registry
        .check_relationship(&ty, &g.node(source).ty, &g.node(target).ty)
        .ok()?;
    Some(Derived {
        kind,
        source,
        target,
        certainty,
        rules,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fold a chain from `start`, as [`derive`] does with a route.
    fn run(chain: &[(Node, Node, Kind)], start: Node) -> Option<(Arrow, Vec<&'static str>)> {
        let mut cur = chain[0];
        let mut names = vec![];
        for &next in &chain[1..] {
            let far = if next.0 == cur.0 || next.0 == cur.1 {
                next.1
            } else {
                next.0
            };
            let (r, rule) = combine(cur, next, (start, far))?;
            names.push(rule.name);
            cur = r;
        }
        Some((cur, names))
    }

    #[test]
    fn dr2_takes_the_weakest_structural() {
        // Example 39: assignment, composition, realization gives realization.
        let chain = [
            (0, 1, Kind::Assignment),
            (1, 2, Kind::Composition),
            (2, 3, Kind::Realization),
        ];
        let ((s, t, k), rules) = run(&chain, 0).unwrap();
        assert_eq!((s, t, k), (0, 3, Kind::Realization));
        assert_eq!(rules, ["DR 2", "DR 2"]);
    }

    #[test]
    fn dr4_moves_a_dependency_back_along_structure() {
        // a composes b (a -> b), c serves b: c serves a.
        let chain = [(0, 1, Kind::Composition), (2, 1, Kind::Serving)];
        let ((s, t, k), rules) = run(&chain, 0).unwrap();
        assert_eq!((s, t, k), (2, 0, Kind::Serving));
        assert_eq!(rules, ["DR 4"]);
    }

    #[test]
    fn example_47_triggering_through_structure() {
        // Sales Department assigned to Selling, Selling triggers Invoicing,
        // Invoicing composed of Billing: Sales Department triggers Billing.
        let chain = [
            (0, 1, Kind::Assignment),
            (1, 2, Kind::Triggering),
            (2, 3, Kind::Composition),
        ];
        let ((s, t, k), rules) = run(&chain, 0).unwrap();
        assert_eq!((s, t, k), (0, 3, Kind::Triggering));
        assert_eq!(rules, ["DR 5", "DR 7"]);
    }

    #[test]
    fn opposing_dependencies_do_not_derive() {
        // a serves b, c serves b: nothing follows about a and c.
        let chain = [(0, 1, Kind::Serving), (2, 1, Kind::Serving)];
        assert!(run(&chain, 0).is_none());
    }
}
