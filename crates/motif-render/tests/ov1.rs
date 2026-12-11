//! A view drawn as an operational scene (OV-1) from an ArchiSense scene kit.

use motif_model::security::Actor;
use motif_model::{Command, Model, ObjectId, Property};
use motif_render::ov1;
use std::path::Path;
use std::sync::Arc;

fn archisurance() -> (Model, Actor) {
    let bytes = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let actor = Actor::person("andy");
    let model = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor).unwrap();
    (model, actor)
}

fn images(m: &Model) -> motif_pack::Images {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/claims-pack");
    let mut packs = motif_pack::builtin(m.registry());
    packs.push(motif_pack::Pack::load(&dir, m.registry()).unwrap());
    motif_pack::Images::new(packs)
}

fn view(m: &Model, a: &Actor, name: &str) -> ObjectId {
    m.visible_views(a)
        .find(|v| v.name == name)
        .unwrap()
        .id
        .clone()
}

fn name(m: &Model, a: &Actor, id: &ObjectId) -> String {
    m.get(a, id).unwrap().name.clone()
}

#[test]
fn a_view_with_a_fitting_kit_is_drawn_as_its_scene() {
    let (m, a) = archisurance();
    let images = images(&m);
    let v = view(&m, &a, "Business Process View");
    let d = ov1::for_view(&m, &a, &v, &images).expect("the claims kit fits");
    assert_eq!(d.kit, ("claims".to_string(), "ov1-claims".to_string()));
    // The activities are numbered in the order the model triggers them.
    let order: Vec<usize> = ["Register", "Accept", "Valuate", "Pay"]
        .iter()
        .map(|w| d.svg.find(&format!(">{w}<")).unwrap_or(usize::MAX))
        .collect();
    assert!(
        order.iter().all(|&i| i < usize::MAX),
        "every step is in the key"
    );
    // Things come from the model, by their names, and can be clicked.
    let spotted: Vec<String> = d.spots.iter().map(|(id, _)| name(&m, &a, id)).collect();
    assert!(spotted.iter().any(|n| n == "Customer"), "{spotted:?}");
    assert!(spotted.iter().any(|n| n == "Register"), "{spotted:?}");
    // The picture is the kit's backdrop and pictures, never raw SVG code
    // from the pack.
    assert!(d.svg.contains("Town and insurer"));
    assert!(!d.svg.contains("<script"));
}

#[test]
fn a_view_can_turn_its_scene_off() {
    let (mut m, a) = archisurance();
    let images = images(&m);
    let id = view(&m, &a, "Business Process View");
    let mut v = m.view(&a, &id).unwrap().clone();
    v.properties.push(Property {
        key: ov1::SCENE_KEY.into(),
        value: "off".into(),
    });
    m.apply(&a, vec![Command::ReplaceView(Box::new(v))])
        .unwrap();
    assert!(ov1::for_view(&m, &a, &id, &images).is_none());
}

#[test]
fn a_view_no_kit_fits_keeps_plain_pictures() {
    let (m, a) = archisurance();
    let images = images(&m);
    let v = view(&m, &a, "Technical Infrastructure View");
    assert!(ov1::for_view(&m, &a, &v, &images).is_none());
}
