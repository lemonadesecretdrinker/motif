//! Lens arranged as the diagram views are: nesting that stands for a
//! relationship, sized boxes that never overlap, and the views' own
//! automatic layout (Flow).

use motif_explore::{place, Arrangement, BoxSize, Flow, Graph, Placement, Session};
use motif_model::security::Actor;
use motif_model::Model;
use std::sync::Arc;

fn model() -> Model {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    );
    motif_archi::import(
        &std::fs::read(path).unwrap(),
        Arc::new(motif_archimate::registry()),
        &Actor::person("andy"),
    )
    .unwrap()
}

const SIZE: BoxSize = BoxSize { w: 156.0, h: 46.0 };

type R = (f64, f64, f64, f64);

fn rect(p: &Placement, n: motif_explore::Node) -> R {
    let (x, y) = p.at[&n];
    let (w, h) = p.box_of(n, SIZE);
    (x - w / 2.0, y - h / 2.0, w, h)
}

fn overlap(a: R, b: R) -> bool {
    a.0 < b.0 + b.2 - 0.5 && b.0 < a.0 + a.2 - 0.5 && a.1 < b.1 + b.3 - 0.5 && b.1 < a.1 + a.3 - 0.5
}

fn inside(c: R, p: R) -> bool {
    c.0 >= p.0 - 0.5
        && c.1 >= p.1 - 0.5
        && c.0 + c.2 <= p.0 + p.2 + 0.5
        && c.1 + c.3 <= p.1 + p.3 + 0.5
}

/// Nested boxes sit inside their holder; boxes with the same holder (or
/// none) never overlap.
fn tidy(p: &Placement, s: &Session) {
    for (&c, &h) in &p.parent {
        assert!(inside(rect(p, c), rect(p, h)), "{c} is not inside {h}");
    }
    let shown: Vec<_> = s.shown.iter().copied().collect();
    for (i, &a) in shown.iter().enumerate() {
        for &b in &shown[i + 1..] {
            if p.parent.get(&a) == p.parent.get(&b) {
                assert!(!overlap(rect(p, a), rect(p, b)), "{a} and {b} overlap");
            }
        }
    }
}

fn busy(g: &Graph) -> Session {
    let mainframe = g.named("Mainframe")[0];
    let mut s = Session::new(g, mainframe);
    s.impact(g, mainframe, Flow::Downstream);
    s
}

#[test]
fn nesting_off_by_default_and_on_when_asked() {
    let m = model();
    let a = Actor::person("andy");
    let g = Graph::new(&m.query(&a), m.registry());
    let mut s = busy(&g);
    let p = place(&g, &s, Arrangement::Layers, SIZE);
    assert!(p.parent.is_empty());
    s.nest = true;
    for arr in [Arrangement::Layers, Arrangement::Orbit, Arrangement::Flow] {
        let p = place(&g, &s, arr, SIZE);
        assert_eq!(p.at.len(), s.shown.len(), "{arr:?}");
        assert!(!p.parent.is_empty(), "{arr:?} nests nothing");
        // Every nesting is a made-of, groups or assigned-to the model has.
        for (&c, &h) in &p.parent {
            assert!(g.touching(c).iter().any(|r| {
                let r = g.rel(*r);
                r.source == h
                    && r.target == c
                    && matches!(
                        r.kind,
                        motif_explore::Kind::Composition
                            | motif_explore::Kind::Aggregation
                            | motif_explore::Kind::Assignment
                    )
            }));
            if arr == Arrangement::Layers {
                assert_eq!(g.node(c).layer, g.node(h).layer);
            }
        }
        tidy(&p, &s);
    }
    // 3D does not nest.
    assert!(place(&g, &s, Arrangement::Depth, SIZE).parent.is_empty());
}

#[test]
fn flow_lays_out_without_overlaps() {
    let m = model();
    let a = Actor::person("andy");
    let g = Graph::new(&m.query(&a), m.registry());
    let s = busy(&g);
    let p = place(&g, &s, Arrangement::Flow, SIZE);
    assert_eq!(p.at.len(), s.shown.len());
    assert_eq!(p.at[&s.centre], (0.0, 0.0));
    tidy(&p, &s);
}

#[test]
fn layers_without_nesting_stay_tidy() {
    let m = model();
    let a = Actor::person("andy");
    let g = Graph::new(&m.query(&a), m.registry());
    let s = busy(&g);
    for arr in [Arrangement::Layers, Arrangement::Orbit] {
        tidy(&place(&g, &s, arr, SIZE), &s);
    }
}

#[test]
fn saves_nesting_as_nesting() {
    let mut m = model();
    let a = Actor::person("andy");
    let view = {
        let g = Graph::new(&m.query(&a), m.registry());
        let mut s = busy(&g);
        s.nest = true;
        let p = place(&g, &s, Arrangement::Layers, SIZE);
        let v = s.to_view(&g, &p, SIZE, "If Mainframe fails");
        assert_eq!(v.objects().len(), s.shown.len());
        let nested = v
            .objects()
            .iter()
            .filter(|o| !o.children.is_empty())
            .count();
        assert!(nested > 0);
        // No line repeats what a nesting says.
        let parents: std::collections::HashMap<_, _> = v
            .objects()
            .iter()
            .flat_map(|o| o.children.iter().map(move |c| (c.id.clone(), o.id.clone())))
            .collect();
        for c in v.connections() {
            assert_ne!(parents.get(&c.target), Some(&c.source));
            assert_ne!(parents.get(&c.source), Some(&c.target));
        }
        v
    };
    let id = view.id.clone();
    m.apply(&a, vec![motif_model::Command::CreateView(Box::new(view))])
        .unwrap();
    assert!(m.view(&a, &id).is_ok());
}
