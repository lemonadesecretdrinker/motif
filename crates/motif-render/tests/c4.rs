//! C4 notation and self-filling C4 views over an ArchiMate model.

use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, ObjectId};
use motif_render::c4::Shape;
use motif_render::{Figure, Head, Item};
use std::sync::Arc;

fn claims_model(actor: &Actor) -> Model {
    let a = motif_archimate::t;
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let mut web = Concept::element(a("ApplicationComponent"), "Claims web").with_id("web");
    web.documentation = "Lets claimants file and follow claims. Built by the claims team.".into();
    web.properties.push(motif_model::Property {
        key: "Technology".into(),
        value: "Rust".into(),
    });
    m.apply(
        actor,
        [
            Concept::element(a("BusinessRole"), "Claimant").with_id("claimant"),
            Concept::element(a("ApplicationComponent"), "Claims").with_id("claims"),
            web,
            Concept::element(a("ApplicationComponent"), "Payments").with_id("pay"),
            Concept::relationship(a("CompositionRelationship"), "claims".into(), "web".into())
                .with_id("n1"),
            Concept::relationship(a("ServingRelationship"), "web".into(), "claimant".into())
                .with_id("s1"),
            Concept::relationship(a("ServingRelationship"), "pay".into(), "web".into())
                .with_id("s2"),
        ]
        .into_iter()
        .map(|c| Command::Create(Box::new(c)))
        .collect(),
    )
    .unwrap();
    m
}

fn box_of<'a>(items: &'a [Item], model: &Model, actor: &Actor, concept: &str) -> &'a Item {
    let v = model.visible_views(actor).next().unwrap();
    let shape = v
        .objects()
        .into_iter()
        .find(|o| o.concept.as_ref().is_some_and(|c| c.0 == concept))
        .map(|o| o.id.clone())
        .unwrap();
    items
        .iter()
        .find(|i| matches!(i, Item::Box { id, .. } if *id == shape))
        .unwrap()
}

#[test]
fn a_container_view_fills_itself_and_draws_in_c4() {
    let actor = Actor::person("test");
    let mut m = claims_model(&actor);
    let choices = motif_render::c4::focus_choices(&m, &actor, "container").unwrap();
    let names: Vec<&str> = choices.iter().map(|(_, n)| n.as_str()).collect();
    assert!(
        names.contains(&"Claims") && names.contains(&"Payments"),
        "{names:?}"
    );

    let v =
        motif_render::c4::view(&m, &actor, "container", Some(&ObjectId::from("claims"))).unwrap();
    assert!(v.is_c4());
    assert_eq!(v.name, "Container: Claims");
    let id = v.id.clone();
    m.apply(&actor, vec![Command::CreateView(Box::new(v))])
        .unwrap();
    let saved = m.view(&actor, &id).unwrap();
    // The system holds its container; the claimant and payments sit outside.
    let claims = saved
        .children
        .iter()
        .find(|o| o.concept.as_ref().is_some_and(|c| c.0 == "claims"))
        .expect("the focus is a top-level boundary");
    assert_eq!(claims.children.len(), 1);
    assert_eq!(saved.children.len(), 3);
    assert_eq!(saved.connections().len(), 2);

    let scene = motif_render::scene(&m, &actor, &id).unwrap();
    let fig = |c: &str| match box_of(&scene.items, &m, &actor, c) {
        Item::Box { figure, label, .. } => (*figure, label.clone().unwrap().text),
        _ => unreachable!(),
    };
    let (f, text) = fig("claims");
    assert_eq!(f, Figure::C4(Shape::Boundary));
    assert_eq!(text, "Claims\n[Software System]");
    let (f, text) = fig("web");
    assert_eq!(f, Figure::C4(Shape::Box));
    assert_eq!(
        text,
        "Claims web\n[Container: Rust]\n\nLets claimants file and follow claims."
    );
    assert_eq!(fig("claimant").0, Figure::C4(Shape::Person));
    assert_eq!(fig("pay").0, Figure::C4(Shape::Box));
    // Serving runs provider to consumer, so the C4 arrow (consumer uses
    // provider) sits at the line's source end.
    for i in &scene.items {
        if let Item::Line {
            source_head,
            target_head,
            label,
            ..
        } = i
        {
            assert_eq!((*source_head, *target_head), (Head::OpenArrow, Head::None));
            assert_eq!(label.as_ref().unwrap().text, "Uses");
        }
    }
    // Every name fits: boxes are laid out at the size their text needs.
    let svg = motif_render::svg(&scene);
    assert!(
        svg.contains("stroke-dasharray=\"7 4\""),
        "a dashed boundary"
    );
    assert!(svg.contains("<circle"), "a person's head");
    // And the model is untouched: still ArchiMate.
    assert_eq!(
        m.get(&actor, &"web".into()).unwrap().ty,
        motif_archimate::t("ApplicationComponent")
    );
}

#[test]
fn every_archisurance_view_draws_in_c4_too() {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let actor = Actor::person("andy");
    let mut m = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor).unwrap();
    let ids: Vec<ObjectId> = m.visible_views(&actor).map(|v| v.id.clone()).collect();
    let mut c4_boxes = 0;
    for id in ids {
        let mut v = m.view(&actor, &id).unwrap().clone();
        v.set_notation(Some("c4"));
        m.apply(&actor, vec![Command::ReplaceView(Box::new(v))])
            .unwrap();
        let scene = motif_render::scene(&m, &actor, &id).unwrap();
        c4_boxes += scene
            .items
            .iter()
            .filter(|i| {
                matches!(
                    i,
                    Item::Box {
                        figure: Figure::C4(_),
                        ..
                    }
                )
            })
            .count();
        let _ = motif_render::svg(&scene);
    }
    assert!(c4_boxes > 20, "{c4_boxes}");
    // A landscape of the whole model.
    let v = motif_render::c4::view(&m, &actor, "landscape", None).unwrap();
    assert!(v.children.len() >= 5, "{}", v.children.len());
}
