//! One view, three looks: ArchiMate notation, domain symbols (VMware,
//! Cisco...) and pictures. A vendor symbol placed on a view is the
//! element's identity, so it shows only when the view shows domain symbols.

use motif_model::security::Actor;
use motif_model::view::{PictureChoice, Representation};
use motif_model::{Command, Concept, Model, ObjectId, Property};
use motif_render::{Item, Look, PictureSource};
use std::sync::Arc;

fn setup() -> (Model, Actor, ObjectId, ObjectId, ObjectId, ObjectId) {
    let actor = Actor::person("andy");
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let (cmd, view) = motif_edit::view::new_view("Estate", None);
    m.apply(&actor, vec![cmd]).unwrap();
    // A VMware server placed from the add menu.
    let icons = motif_infra::icons::Icons::set("vmware").unwrap();
    let sym = icons.symbol(m.meta(), icons.get("server").unwrap());
    let mut cmds = vec![];
    if let Some(meta) = sym.meta.clone() {
        cmds.push(Command::SetMeta(Box::new(meta)));
    }
    let server = sym.element.id.clone();
    cmds.push(Command::Create(Box::new(sym.element.clone())));
    // A router of the network domain, placed with no vendor.
    let mut router = Concept::element(motif_archimate::t("Device"), "Edge router");
    router.properties.push(Property {
        key: motif_domain::kind_key("net"),
        value: "Router".into(),
    });
    let router_id = router.id.clone();
    cmds.push(Command::Create(Box::new(router)));
    // A person, which no symbol set draws.
    let person = Concept::element(motif_archimate::t("BusinessActor"), "Operator");
    let person_id = person.id.clone();
    cmds.push(Command::Create(Box::new(person)));
    m.apply(&actor, cmds).unwrap();
    let mut v = m.view(&actor, &view).unwrap().clone();
    let mut shapes = vec![];
    for (i, id) in [&server, &router_id, &person_id].into_iter().enumerate() {
        let at = motif_edit::view::Point {
            x: 40.0 + 260.0 * i as f64,
            y: 40.0,
        };
        shapes.push(motif_edit::view::put_shape(&mut v, id, at, (120, 55), None).unwrap());
    }
    // As earlier versions placed symbols: the shape pinned to the icon.
    v.object_mut(&shapes[0]).unwrap().picture = Some(sym.picture.clone());
    m.apply(&actor, vec![Command::ReplaceView(Box::new(v))])
        .unwrap();
    (
        m,
        actor,
        view,
        shapes[0].clone(),
        shapes[1].clone(),
        shapes[2].clone(),
    )
}

fn look_as(
    m: &Model,
    a: &Actor,
    view: &ObjectId,
    shape: &ObjectId,
    r: Representation,
    packs: &[&str],
) -> Look {
    let images = motif_pack::Images::new(motif_pack::builtin(m.registry()));
    let mut v = m.view(a, view).unwrap().clone();
    v.representation = r;
    v.packs = packs.iter().map(|s| s.to_string()).collect();
    let scene = motif_render::scene_of(m, a, &v, &images, None).unwrap();
    scene
        .items
        .iter()
        .find_map(|i| match i {
            Item::Box { id, look, .. } if id == shape => Some(look.clone()),
            _ => None,
        })
        .unwrap()
}

fn pack_of(l: &Look) -> Option<String> {
    match l.picture()?.source.as_ref()? {
        PictureSource::Pack { pack, .. } => Some(pack.clone()),
        _ => None,
    }
}

#[test]
fn a_vendor_symbol_is_archimate_in_notation() {
    let (m, a, view, server, router, person) = setup();
    for s in [&server, &router, &person] {
        assert_eq!(
            look_as(&m, &a, &view, s, Representation::Notation, &[]),
            Look::Figure
        );
    }
}

#[test]
fn domain_symbols_come_from_the_chosen_sets() {
    let (m, a, view, server, router, person) = setup();
    // VMware (on by default): the server is its VMware symbol.
    let l = look_as(&m, &a, &view, &server, Representation::Domain, &[]);
    assert_eq!(pack_of(&l).as_deref(), Some("vmware"), "{l:?}");
    // Nothing draws a person as a vendor symbol: ArchiMate it stays.
    assert_eq!(
        look_as(&m, &a, &view, &person, Representation::Domain, &[]),
        Look::Figure
    );
    // Cisco chosen: the router is Cisco's router, by its kind.
    let l = look_as(&m, &a, &view, &router, Representation::Domain, &["cisco"]);
    assert_eq!(pack_of(&l).as_deref(), Some("cisco"), "{l:?}");
    // Cisco only: the VMware server is not VMware any more.
    let l = look_as(&m, &a, &view, &server, Representation::Domain, &["cisco"]);
    assert_ne!(pack_of(&l).as_deref(), Some("vmware"), "{l:?}");
    // Both: each keeps its own.
    let both = ["vmware", "cisco"];
    let l = look_as(&m, &a, &view, &server, Representation::Domain, &both);
    assert_eq!(pack_of(&l).as_deref(), Some("vmware"));
    let l = look_as(&m, &a, &view, &router, Representation::Domain, &both);
    assert_eq!(pack_of(&l).as_deref(), Some("cisco"));
}

#[test]
fn pictures_never_use_symbol_sets() {
    let (m, a, view, server, router, _) = setup();
    for s in [&server, &router] {
        let l = look_as(
            &m,
            &a,
            &view,
            s,
            Representation::Pictures,
            &["vmware", "cisco", "everyday"],
        );
        assert_eq!(pack_of(&l).as_deref(), Some("everyday"), "{l:?}");
    }
}

#[test]
fn a_picture_chosen_by_hand_still_holds() {
    let (mut m, a, view, _, _, person) = setup();
    let mut v = m.view(&a, &view).unwrap().clone();
    v.object_mut(&person).unwrap().picture = Some(PictureChoice::Picture);
    m.apply(&a, vec![Command::ReplaceView(Box::new(v))])
        .unwrap();
    let l = look_as(&m, &a, &view, &person, Representation::Notation, &[]);
    assert_eq!(pack_of(&l).as_deref(), Some("everyday"), "{l:?}");
}

#[test]
fn the_choice_survives_archi() {
    let (mut m, a, view, ..) = setup();
    let mut v = m.view(&a, &view).unwrap().clone();
    v.representation = Representation::Domain;
    v.packs = vec!["vmware".into(), "cisco".into()];
    m.apply(&a, vec![Command::ReplaceView(Box::new(v))])
        .unwrap();
    let bytes = motif_archi::export(&m, &a).unwrap();
    let back = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &a).unwrap();
    let w = back.visible_views(&a).find(|w| w.name == "Estate").unwrap();
    assert_eq!(w.representation, Representation::Domain);
    assert_eq!(w.packs, vec!["vmware".to_string(), "cisco".to_string()]);
}
