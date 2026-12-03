//! A Lens session on Archisurance: the moves a person makes, and where
//! things land.

use motif_explore::{place, Arrangement, BoxSize, Flow, Graph, Layer, Mode, Session};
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

fn no_overlaps(p: &motif_explore::Placement) {
    let pts: Vec<_> = p.at.values().collect();
    for i in 0..pts.len() {
        for j in i + 1..pts.len() {
            let (a, b) = (pts[i], pts[j]);
            let apart = (a.0 - b.0).abs() >= SIZE.w || (a.1 - b.1).abs() >= SIZE.h;
            assert!(apart, "boxes at {a:?} and {b:?} overlap");
        }
    }
}

#[test]
fn explore_grow_and_trail() {
    let m = model();
    let a = Actor::person("andy");
    let g = Graph::new(&m.query(&a), m.registry());
    let pdm = g.named("Policy Data Management")[0];
    let mut s = Session::new(&g, pdm);
    assert_eq!(s.shown.len(), 8);
    let ipd = g.named("Insurance Policy Data")[0];
    let more = s.more(&g, ipd);
    assert!(more > 0);
    s.grow_at(&g, ipd);
    assert_eq!(s.shown.len(), 8 + more);
    assert_eq!(s.more(&g, ipd), 0);

    for arr in [Arrangement::Orbit, Arrangement::Layers] {
        let p = place(&g, &s, arr, SIZE);
        assert_eq!(p.at.len(), s.shown.len());
        assert_eq!(
            p.at[&pdm],
            if arr == Arrangement::Orbit {
                (0.0, 0.0)
            } else {
                p.at[&pdm]
            }
        );
        no_overlaps(&p);
    }

    s.focus(&g, ipd);
    s.focus(&g, pdm);
    assert_eq!(s.trail, vec![pdm]);
}

#[test]
fn hiding_a_layer_keeps_the_centre() {
    let m = model();
    let a = Actor::person("andy");
    let g = Graph::new(&m.query(&a), m.registry());
    let pdm = g.named("Policy Data Management")[0];
    let mut s = Session::new(&g, pdm);
    assert!(!s.toggle_layer(&g, Layer::Application));
    assert!(s.toggle_layer(&g, Layer::Technology));
    assert!(s
        .shown
        .iter()
        .all(|n| g.node(*n).layer != Layer::Technology));
    assert!(s
        .edges(&g)
        .iter()
        .any(|e| matches!(e, motif_explore::Edge::Via { .. })));
}

#[test]
fn impact_and_route_pictures() {
    let m = model();
    let a = Actor::person("andy");
    let g = Graph::new(&m.query(&a), m.registry());
    let mainframe = g.named("Mainframe")[0];
    let mut s = Session::new(&g, mainframe);
    s.impact(&g, mainframe, Flow::Downstream);
    assert!(matches!(s.mode, Mode::Impact(_)));
    assert_eq!(s.shown.len(), 32);
    assert!(!s.highlighted().is_empty());
    let text = s.explain(&g, m.registry()).join(" ");
    assert!(
        text.contains("If Mainframe stops working, 31 elements"),
        "{text}"
    );
    no_overlaps(&place(&g, &s, Arrangement::Layers, SIZE));
    no_overlaps(&place(&g, &s, Arrangement::Orbit, SIZE));

    let insurant = g.named("Insurant")[0];
    assert!(s.route(&g, insurant, mainframe));
    let p = place(&g, &s, Arrangement::Orbit, SIZE);
    assert_eq!(p.at.len(), s.shown.len());
    assert_eq!(p.at[&insurant].1, 0.0);
    let text = s.explain(&g, m.registry()).join(" ");
    assert!(
        text.contains("Derived: Mainframe serves Insurant"),
        "{text}"
    );
    s.next_route(true);
    if let Mode::Route { pick, routes, .. } = &s.mode {
        assert_eq!(*pick, 1 % routes.len());
    }
    s.back_to_explore(&g);
    assert!(matches!(s.mode, Mode::Explore));
}

#[test]
fn saves_as_a_valid_view() {
    let mut m = model();
    let a = Actor::person("andy");
    let view = {
        let g = Graph::new(&m.query(&a), m.registry());
        let pdm = g.named("Policy Data Management")[0];
        let mut s = Session::new(&g, pdm);
        s.grow_at(&g, g.named("Insurance Policy Data")[0]);
        let p = place(&g, &s, Arrangement::Orbit, SIZE);
        let v = s.to_view(&g, &p, SIZE, "Explore: Policy Data Management");
        assert_eq!(v.objects().len(), s.shown.len());
        assert!(!v.connections().is_empty());
        v
    };
    let id = view.id.clone();
    m.apply(&a, vec![motif_model::Command::CreateView(Box::new(view))])
        .unwrap();
    assert_eq!(
        m.view(&a, &id).unwrap().name,
        "Explore: Policy Data Management"
    );
}

#[test]
fn depth_stacks_layers_as_floors() {
    let m = model();
    let a = Actor::person("andy");
    let g = Graph::new(&m.query(&a), m.registry());
    let mut s = Session::new(&g, g.named("Mainframe")[0]);
    s.impact(&g, g.named("Mainframe")[0], Flow::Downstream);
    let flat = place(&g, &s, Arrangement::Orbit, SIZE);
    let p = place(&g, &s, Arrangement::Depth, SIZE);
    // Each floor keeps the orbit's arrangement, deepened front to back.
    for (n, (x, _)) in &p.at {
        assert_eq!(*x, flat.at[n].0);
    }
    let order: Vec<Layer> = p.levels.iter().map(|l| l.0).collect();
    assert_eq!(
        order,
        vec![Layer::Business, Layer::Application, Layer::Technology]
    );
    // Highest first, evenly spaced, centred on zero.
    assert!(p.levels.windows(2).all(|w| w[0].1 > w[1].1));
    assert!((p.levels[0].1 + p.levels[2].1).abs() < 1e-9);
    assert!(p.height(Layer::Motivation) == 0.0);
}
