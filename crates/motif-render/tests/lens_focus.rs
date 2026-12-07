//! Lens in 3D with one floor in focus: the others fade, and the picture
//! fits the floor in focus.

use motif_explore::{place, Arrangement, BoxSize, Flow, Graph, Layer, Session};
use motif_model::security::Actor;
use motif_render::lens::{scene_3d, Camera, SIZE};
use std::sync::Arc;

#[test]
fn focus_fades_other_floors_and_fits_its_own() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    );
    let a = Actor::person("andy");
    let m = motif_archi::import(
        &std::fs::read(path).unwrap(),
        Arc::new(motif_archimate::registry()),
        &a,
    )
    .unwrap();
    let g = Graph::new(&m.query(&a), m.registry());
    let mainframe = g.named("Mainframe")[0];
    let mut s = Session::new(&g, mainframe);
    s.impact(&g, mainframe, Flow::Downstream);
    let size = BoxSize {
        w: SIZE.0,
        h: SIZE.1,
    };
    let p = place(&g, &s, Arrangement::Depth, size);
    let draw = |focus| {
        let mut ls = scene_3d(
            &g,
            &s,
            &p,
            &Default::default(),
            SIZE,
            m.registry(),
            Camera::TILTED,
            focus,
        );
        ls.fit_bounds();
        ls
    };
    let all = draw(None);
    let app = draw(Some(Layer::Application));
    assert!(all.nodes.iter().all(|n| !n.dim));
    for n in &app.nodes {
        let on_floor = g.node(n.node).layer == Layer::Application;
        assert_eq!(n.dim, !on_floor, "{}", g.node(n.node).name);
        assert!(on_floor || n.halo.is_none());
    }
    // Fitting one floor makes the picture smaller, so it opens larger.
    let area = |b: motif_render::Rect| b.w * b.h;
    assert!(area(app.scene.bounds) < area(all.scene.bounds) * 0.6);
    // A layer with no floor is ignored.
    assert_eq!(draw(Some(Layer::Motivation)).focus, None);
}
