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

#[test]
fn the_insurance_extension_draws_archisurance_and_every_kit_checks() {
    let (m, a) = archisurance();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extensions/insurance");
    let mut packs = motif_pack::builtin(m.registry());
    packs.push(motif_pack::Pack::load(&dir, m.registry()).unwrap());
    let images = motif_pack::Images::new(packs);
    for (p, k, kit) in images
        .kits()
        .into_iter()
        .filter(|(p, ..)| *p == "insurance")
    {
        assert_eq!(ov1::check(kit, &images), Vec::<String>::new(), "{p}/{k}");
    }
    let v = view(&m, &a, "Business Process View");
    let d = ov1::for_view(&m, &a, &v, &images).expect("the insurance kit fits");
    assert_eq!(d.kit.1, "ov1-insurance-claims");
    let spotted: Vec<String> = d.spots.iter().map(|(id, _)| name(&m, &a, id)).collect();
    for want in ["Insurer", "Register", "Pay"] {
        assert!(spotted.iter().any(|n| n == want), "{want} in {spotted:?}");
    }
}

#[test]
fn a_kit_that_needs_missing_pictures_is_reported_and_not_used() {
    let (m, a) = archisurance();
    let mut images = images(&m);
    let mut broken = images
        .kits()
        .into_iter()
        .find(|(p, ..)| *p == "claims")
        .unwrap()
        .2
        .clone();
    broken["items"][0]["p"] = "hangar".into();
    broken["kit"] = "broken".into();
    let problems = ov1::check(&broken, &images);
    assert_eq!(problems, ["item 0: unknown picture \"hangar\""]);
    // Only the drawable kit is ranked.
    images.add_kit("broken", broken);
    let v = view(&m, &a, "Business Process View");
    let ranked = ov1::rank(&m, &a, &v, &images);
    assert!(ranked.iter().all(|r| r.1 != "broken"), "{ranked:?}");
}

#[test]
fn an_ov1_view_of_places_and_people_borrows_their_activities_from_bundled_packs() {
    // Only the packs that come with Motif: no shared folder, no extension.
    let bytes =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/relief.archimate"))
            .unwrap();
    let a = Actor::person("andy");
    let m = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &a).unwrap();
    let images = motif_pack::Images::new(motif_pack::builtin(m.registry()));
    let v = view(&m, &a, "OV-1 Concept");
    let d = ov1::for_view(&m, &a, &v, &images).expect("a disaster relief kit fits");
    assert_eq!(d.kit.0, "naf", "{:?}", d.kit);
    assert!(d.kit.1.contains("crisis-response"), "{:?}", d.kit);
    // The view holds no processes; the ones its things do are the steps.
    for step in ["Assess damage", "Deliver aid by sea", "Treat casualties"] {
        assert!(d.svg.contains(step), "{step} in the key");
    }
}
