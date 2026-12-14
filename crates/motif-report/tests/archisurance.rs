use motif_model::security::Actor;
use motif_report::{publish, Family, Options};
use std::collections::HashSet;
use std::sync::Arc;

fn model() -> (motif_model::Model, Actor) {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let actor = Actor::person("andy");
    let m = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor).unwrap();
    (m, actor)
}

#[test]
fn every_view_is_drawn_and_explained() {
    let (m, a) = model();
    let r = publish(&m, &a, &Options::default());
    assert_eq!(r.views.len(), m.visible_views(&a).count());
    for v in &r.views {
        assert!(!v.about.is_empty(), "{} has words", v.name);
    }
    let layered = r.views.iter().find(|v| v.name == "Layered View").unwrap();
    assert_eq!(layered.viewpoint.as_deref(), Some("Layered"));
    assert!(layered.about[0].contains("several layers"));
    // Nesting with no relationship behind it is called out.
    assert!(layered
        .about
        .iter()
        .any(|p| p.contains("9 shapes sit inside another shape with no relationship")));
    // Every drawn line becomes a sentence.
    assert!(layered.says.len() >= 28);
    // The view points to the matrices that hold its lines.
    assert!(layered
        .matrices
        .iter()
        .any(|(_, t)| t.starts_with("Technology support matrix")));
}

#[test]
fn relationship_matrices_cover_every_relationship() {
    let (m, a) = model();
    let r = publish(&m, &a, &Options::default());
    let marks: usize = r
        .matrices
        .iter()
        .filter(|g| g.family == Family::Relationship)
        .map(|g| g.cells.len())
        .sum();
    // Every element-to-element relationship is a mark (pairs with two
    // relationships of one type share a cell).
    let rels = m.query(&a).relationships().count();
    assert!(
        marks > rels * 9 / 10 && marks <= rels,
        "{marks} marks for {rels} relationships"
    );
    let crud = r
        .matrices
        .iter()
        .find(|g| g.title == "CRUD matrix: Application behaviour and data")
        .unwrap();
    // Rows hold every element of the types in play, marked or not.
    assert!(crud.rows.iter().any(|h| h.name == "CRM System"));
    assert!(crud
        .findings
        .iter()
        .any(|f| f.starts_with("Read but never written: Insurance Request Data")));
    let support = r
        .matrices
        .iter()
        .find(|g| g.title.starts_with("Application support matrix"))
        .unwrap();
    assert!(!support.cells.is_empty());
}

#[test]
fn derived_matrices_add_only_what_the_model_does_not_state() {
    let (m, a) = model();
    let r = publish(&m, &a, &Options::default());
    let derived: Vec<_> = r
        .matrices
        .iter()
        .filter(|g| g.family == Family::Derived)
        .collect();
    assert!(!derived.is_empty());
    for g in &derived {
        for c in g.cells.values() {
            assert!(
                c.note.contains("by way of") && c.note.contains("DR"),
                "{}",
                c.note
            );
        }
    }
    let none = publish(
        &m,
        &a,
        &Options {
            derived: false,
            ..Default::default()
        },
    );
    assert!(none.matrices.iter().all(|g| g.family != Family::Derived));
}

#[test]
fn html_is_one_page_with_unique_ids() {
    let (m, a) = model();
    let r = publish(&m, &a, &Options::default());
    let figure = |v: &motif_model::ObjectId| {
        motif_render::scene(&m, &a, v)
            .ok()
            .map(|s| motif_render::svg(&s))
    };
    let html = r.to_html(&figure, "");
    assert_eq!(html.matches("<figure").count(), r.views.len());
    assert_eq!(
        html.matches("<section class=\"matrix\"").count(),
        r.matrices.len()
    );
    let mut seen = HashSet::new();
    for part in html.split(" id=\"").skip(1) {
        let id = part.split('"').next().unwrap();
        assert!(seen.insert(id.to_string()), "id {id} used twice");
    }
    // Every link inside the page lands.
    for part in html.split("href=\"#").skip(1) {
        let id = part.split('"').next().unwrap();
        assert!(seen.contains(id), "link to #{id} goes nowhere");
    }
    // Same model, same page: reports diff cleanly in Git.
    assert_eq!(
        html,
        publish(&m, &a, &Options::default()).to_html(&figure, "")
    );
}
