use motif_edit::view::Point;
use motif_edit::Document;
use motif_library::{patterns, references, PATTERN, REFERENCE};
use motif_model::security::Actor;
use std::sync::Arc;

fn actor() -> Actor {
    Actor::person("tester")
}

#[test]
fn every_pattern_is_valid_archimate() {
    let r = motif_archimate::registry();
    let all = patterns();
    assert!(all.len() >= 5);
    for p in &all {
        p.validate(&r).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            p.elements.iter().all(|e| e.name.starts_with('«')),
            "{}",
            p.id
        );
    }
}

#[test]
fn placing_a_pattern_copies_it_with_its_version() {
    let a = actor();
    let mut doc = Document::new(Arc::new(motif_archimate::registry()), &a, "T").unwrap();
    let v = doc.model().visible_views(&a).next().unwrap().id.clone();
    let p = &patterns()[0];
    let (cmds, ids) = p
        .place(doc.model(), &a, &v, Point { x: 40.0, y: 40.0 })
        .unwrap();
    doc.apply(&a, cmds).unwrap();
    assert_eq!(ids.len(), p.elements.len());
    let view = doc.model().view(&a, &v).unwrap();
    assert_eq!(view.objects().len(), p.elements.len());
    for id in ids.values() {
        let c = doc.model().get(&a, id).unwrap();
        assert!(c
            .properties
            .iter()
            .any(|x| x.key == PATTERN && x.value == format!("{}@{}", p.id, p.version)));
    }
    let lines = doc
        .model()
        .visible(&a)
        .filter(|c| c.endpoints.is_some())
        .count();
    assert_eq!(lines, p.relations.len());
}

#[test]
fn bringing_a_reference_element_twice_keeps_one() {
    let a = actor();
    let reg = Arc::new(motif_archimate::registry());
    let r = &references()[0];
    let refm = r.open(reg.clone(), &a).unwrap();
    let el = refm
        .visible(&a)
        .find(|c| c.endpoints.is_none() && c.name == "Customer")
        .or_else(|| {
            refm.visible(&a)
                .find(|c| c.endpoints.is_none() && !c.name.is_empty())
        })
        .unwrap()
        .id
        .clone();
    let mut doc = Document::new(reg, &a, "T").unwrap();
    let v = doc.model().visible_views(&a).next().unwrap().id.clone();
    let (c1, id1) = r
        .bring(&refm, doc.model(), &a, &v, &el, Point { x: 20.0, y: 20.0 })
        .unwrap();
    doc.apply(&a, c1).unwrap();
    let (c2, id2) = r
        .bring(&refm, doc.model(), &a, &v, &el, Point { x: 220.0, y: 20.0 })
        .unwrap();
    assert_eq!(id1, id2);
    assert!(c2.is_empty(), "already on the view");
    let c = doc.model().get(&a, &id1).unwrap();
    assert!(c
        .properties
        .iter()
        .any(|p| p.key == REFERENCE && p.value.starts_with("archisurance#")));
}
