//! Lens's questions, asked of Archi's Archisurance model.

use motif_explore::{derive, Certainty, Edge, Flow, Graph, Grow, Kind, Layer, Lens};
use motif_model::security::Actor;
use motif_model::Model;
use std::collections::HashSet;
use std::sync::Arc;

fn model() -> Model {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    );
    let bytes = std::fs::read(path).unwrap();
    motif_archi::import(
        &bytes,
        Arc::new(motif_archimate::registry()),
        &Actor::person("andy"),
    )
    .unwrap()
}

fn graph(m: &Model) -> Graph {
    let a = Actor::person("andy");
    Graph::new(&m.query(&a), m.registry())
}

fn one(g: &Graph, name: &str) -> usize {
    let v = g.named(name);
    assert_eq!(v.len(), 1, "{name}: {v:?}");
    v[0]
}

fn names(g: &Graph, ns: impl IntoIterator<Item = usize>) -> Vec<String> {
    let mut v: Vec<String> = ns.into_iter().map(|n| g.node(n).name.clone()).collect();
    v.sort();
    v
}

#[test]
fn layers_come_from_the_metamodel() {
    let m = model();
    let g = graph(&m);
    assert_eq!(g.node(one(&g, "Mainframe")).layer, Layer::Technology);
    assert_eq!(
        g.node(one(&g, "Policy Data Management")).layer,
        Layer::Application
    );
    assert_eq!(g.node(one(&g, "Handle Claim")).layer, Layer::Business);
    assert_eq!(g.node(g.named("Customer")[0]).layer, Layer::Business);
}

#[test]
fn grows_one_element_at_a_time_by_meaning() {
    let m = model();
    let g = graph(&m);
    let pdm = one(&g, "Policy Data Management");
    let none = HashSet::new();
    let all = g.grow(pdm, Lens::ALL, Grow::Both, &none);
    assert_eq!(all.len(), 7);
    assert!(all.iter().all(|r| r.via.is_empty()));

    // What it needs: the technology services serving it and the data it uses.
    let needs = names(
        &g,
        g.grow(pdm, Lens::ALL, Grow::Needs, &none)
            .iter()
            .map(|r| r.node),
    );
    assert!(
        needs.contains(&"Claim Files Service".to_string()),
        "{needs:?}"
    );
    assert!(
        needs.contains(&"Insurance Policy Data".to_string()),
        "{needs:?}"
    );
    // What needs it: what it serves or realizes.
    let needed = names(
        &g,
        g.grow(pdm, Lens::ALL, Grow::NeededBy, &none)
            .iter()
            .map(|r| r.node),
    );
    assert!(
        needed.contains(&"Customer data mutation Service".to_string()),
        "{needed:?}"
    );
    assert!(
        !needed.iter().any(|n| needs.contains(n)),
        "{needs:?} / {needed:?}"
    );

    let shown: HashSet<usize> = all.iter().map(|r| r.node).chain([pdm]).collect();
    assert_eq!(g.more(pdm, &shown, Lens::ALL, Grow::Both, &none), 0);
}

#[test]
fn hidden_layers_leave_named_via_links() {
    let m = model();
    let g = graph(&m);
    let pdm = one(&g, "Policy Data Management");
    let hidden = HashSet::from([Layer::Technology]);
    let reach = g.grow(pdm, Lens::ALL, Grow::Both, &hidden);
    let via: Vec<_> = reach.iter().filter(|r| !r.via.is_empty()).collect();
    assert!(!via.is_empty());
    assert!(via
        .iter()
        .all(|r| r.via.iter().all(|h| g.node(*h).layer == Layer::Technology)));
    assert!(reach
        .iter()
        .all(|r| g.node(r.node).layer != Layer::Technology));

    let shown: HashSet<usize> = reach.iter().map(|r| r.node).chain([pdm]).collect();
    let edges = g.edges_among(&shown, Lens::ALL, &hidden);
    assert!(edges
        .iter()
        .any(|e| matches!(e, Edge::Via { through, .. } if !through.is_empty())));
}

#[test]
fn impact_finds_customer_facing_effects() {
    let m = model();
    let g = graph(&m);
    let mainframe = one(&g, "Mainframe");
    let down = g.impact(mainframe, Lens::ALL, Flow::Downstream, 6);
    let hit = names(&g, down.affected(&g));
    assert!(hit.contains(&"Claim Files Service".to_string()), "{hit:?}");
    assert!(hit.contains(&"CRM System".to_string()), "{hit:?}");
    let ias = one(&g, "Insurance Application Service");
    let route = down.route_to(&g, ias);
    assert_eq!(route.first().unwrap().from, mainframe);
    assert_eq!(route.last().unwrap().to, ias);
    assert_eq!(route.len(), down.steps[&ias]);

    let crs = one(&g, "Claim Registration Service");
    let up = g.impact(crs, Lens::ALL, Flow::Upstream, 6);
    assert!(up.steps.contains_key(&mainframe));
    assert!(up.steps.contains_key(&one(&g, "Handle Claim")));
}

#[test]
fn routes_and_derivation() {
    let m = model();
    let g = graph(&m);
    let insurant = one(&g, "Insurant");
    let mainframe = one(&g, "Mainframe");
    let routes = g.routes(insurant, mainframe, Lens::ALL, 8, 10);
    assert!(!routes.is_empty());
    let len = routes[0].len();
    assert!(routes.iter().all(|r| r.len() == len));
    for r in &routes {
        assert_eq!(r[0].from, insurant);
        assert_eq!(r.last().unwrap().to, mainframe);
        for w in r.windows(2) {
            assert_eq!(w[0].to, w[1].from);
        }
    }
    // The route through the claim registration chain derives "Mainframe serves Insurant".
    let served: Vec<_> = routes
        .iter()
        .filter_map(|r| derive(&g, m.registry(), r))
        .filter(|d| d.kind == Kind::Serving && d.source == mainframe && d.target == insurant)
        .collect();
    assert!(
        !served.is_empty(),
        "{:?}",
        routes.iter().map(|r| g.describe(r)).collect::<Vec<_>>()
    );
    // Two serving relationships in line are only a potential derivation in
    // ArchiMate 3.2 (PDR 7), so the whole chain is potential.
    let d = &served[0];
    assert_eq!(d.certainty, Certainty::Potential, "{:?}", d.rules);
    assert_eq!(d.rules[0], "DR 3", "{:?}", d.rules);
    assert!(d.rules.contains(&"PDR 7"), "{:?}", d.rules);
}

#[test]
fn structural_chains_derive_the_weakest() {
    let m = model();
    let g = graph(&m);
    // Mainframe realizes Claim Files Service (realization); a one-step route is itself.
    let mainframe = one(&g, "Mainframe");
    let cfs = one(&g, "Claim Files Service");
    let r = g.routes(mainframe, cfs, Lens::ALL, 3, 5);
    let d = derive(&g, m.registry(), &r[0]).unwrap();
    assert_eq!(d.kind, Kind::Realization);
    assert!(d.rules.is_empty());
}

#[test]
fn unreadable_objects_are_never_hops() {
    // The graph is built through Query: a model with an object the actor
    // cannot read must not show it. With the default allow-all policy every
    // concept is present.
    let m = model();
    let g = graph(&m);
    assert_eq!(g.len(), m.query(&Actor::person("andy")).concepts().count());
}
