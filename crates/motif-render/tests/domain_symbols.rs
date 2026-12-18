//! One view, two looks: ArchiMate notation and pictures. Vendor and domain
//! symbols (VMware, Cisco...) are specialised pictures: packs like any
//! other, ticked per view, whose pictures win over a general pack's. A
//! symbol placed on a view is the element's identity, so it shows while its
//! pack is ticked.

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
fn symbols_are_pictures_from_the_ticked_packs() {
    let (m, a, view, server, router, person) = setup();
    let p = Representation::Pictures;
    // The default packs (Motif Everyday, VMware): the server is its VMware
    // picture, the person an everyday one.
    let l = look_as(&m, &a, &view, &server, p, &[]);
    assert_eq!(pack_of(&l).as_deref(), Some("vmware"), "{l:?}");
    let l = look_as(&m, &a, &view, &person, p, &[]);
    assert_eq!(pack_of(&l).as_deref(), Some("everyday"), "{l:?}");
    // Cisco ticked alone: the router is Cisco's router, by its kind.
    let l = look_as(&m, &a, &view, &router, p, &["cisco"]);
    assert_eq!(pack_of(&l).as_deref(), Some("cisco"), "{l:?}");
    // The VMware server is not VMware any more.
    let l = look_as(&m, &a, &view, &server, p, &["cisco"]);
    assert_ne!(pack_of(&l).as_deref(), Some("vmware"), "{l:?}");
    // No general pack ticked: a person keeps its ArchiMate figure, so a
    // view can mix vendor symbols with notation.
    assert_eq!(look_as(&m, &a, &view, &person, p, &["cisco"]), Look::Figure);
    // General and specialised together: the specialised picture wins, and
    // the rest come from the general pack.
    let all = ["everyday", "vmware", "cisco"];
    let l = look_as(&m, &a, &view, &server, p, &all);
    assert_eq!(pack_of(&l).as_deref(), Some("vmware"), "{l:?}");
    let l = look_as(&m, &a, &view, &router, p, &all);
    assert_eq!(pack_of(&l).as_deref(), Some("cisco"), "{l:?}");
    let l = look_as(&m, &a, &view, &person, p, &all);
    assert_eq!(pack_of(&l).as_deref(), Some("everyday"), "{l:?}");
    // Ticked in any order, a specialised pack still wins.
    let l = look_as(&m, &a, &view, &server, p, &["vmware", "everyday"]);
    assert_eq!(pack_of(&l).as_deref(), Some("vmware"), "{l:?}");
}

#[test]
fn an_older_domain_look_reads_as_pictures() {
    assert_eq!(
        Representation::parse("domain"),
        Some(Representation::Pictures)
    );
    let r: Representation = serde_json::from_str("\"domain\"").unwrap();
    assert_eq!(r, Representation::Pictures);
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
    v.representation = Representation::Pictures;
    v.packs = vec!["vmware".into(), "cisco".into()];
    m.apply(&a, vec![Command::ReplaceView(Box::new(v))])
        .unwrap();
    let bytes = motif_archi::export(&m, &a).unwrap();
    let back = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &a).unwrap();
    let w = back.visible_views(&a).find(|w| w.name == "Estate").unwrap();
    assert_eq!(w.representation, Representation::Pictures);
    assert_eq!(w.packs, vec!["vmware".to_string(), "cisco".to_string()]);
}

/// A model built from pictures alone: each picture from the palette makes a
/// typed element, and the view shows it as that picture. Set `MOTIF_SHOTS`
/// to a folder to keep the drawing.
#[test]
fn a_model_can_be_built_from_pictures_alone() {
    let actor = Actor::person("andy");
    let reg = motif_archimate::registry();
    let images = motif_pack::Images::new(motif_pack::builtin(&reg));
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let (cmd, view) = motif_edit::view::new_view("Built from pictures", None);
    m.apply(&actor, vec![cmd]).unwrap();
    let ticked: Vec<String> = ["everyday", "vmware", "cisco"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let palette = images.palette(&ticked);
    let pick = |pack: &str, file: &str| {
        palette
            .iter()
            .find(|e| e.pack == pack && e.file == file)
            .unwrap_or_else(|| panic!("{pack}/{file} is in the palette"))
            .clone()
    };
    let wanted = [
        ("everyday", "images/business-actor.svg", "BusinessActor"),
        (
            "everyday",
            "images/application-component.svg",
            "ApplicationComponent",
        ),
        ("everyday", "images/data-object.svg", "DataObject"),
        ("vmware", "images/vcenter-server.svg", ""),
        ("vmware", "images/vm.svg", ""),
        ("cisco", "images/router.svg", "Device"),
        ("cisco", "images/firewall.svg", ""),
        ("cisco", "images/workgroup_switch.svg", "Device"),
    ];
    let mut v = m.view(&actor, &view).unwrap().clone();
    v.representation = Representation::Pictures;
    v.packs = ticked.clone();
    let mut placed = vec![];
    for (i, (pack, file, ty)) in wanted.iter().enumerate() {
        let entry = pick(pack, file);
        let sym = motif_domain::symbols::from_picture(m.meta(), &entry);
        if !ty.is_empty() {
            assert_eq!(sym.element.ty.local_name(), *ty, "{file}");
        }
        let mut cmds = vec![];
        if let Some(meta) = sym.meta.clone() {
            cmds.push(Command::SetMeta(Box::new(meta)));
        }
        let id = sym.element.id.clone();
        cmds.push(Command::Create(Box::new(sym.element)));
        m.apply(&actor, cmds).unwrap();
        let at = motif_edit::view::Point {
            x: 40.0 + 200.0 * (i % 4) as f64,
            y: 40.0 + 200.0 * (i / 4) as f64,
        };
        let shape = motif_edit::view::put_shape(&mut v, &id, at, (120, 55), None).unwrap();
        placed.push((shape, pack.to_string()));
    }
    m.apply(&actor, vec![Command::ReplaceView(Box::new(v.clone()))])
        .unwrap();
    let scene = motif_render::scene_of(&m, &actor, &v, &images, None).unwrap();
    for (shape, pack) in &placed {
        let look = scene
            .items
            .iter()
            .find_map(|i| match i {
                Item::Box { id, look, .. } if id == shape => Some(look.clone()),
                _ => None,
            })
            .unwrap();
        assert_eq!(pack_of(&look).as_deref(), Some(pack.as_str()), "{look:?}");
    }
    // Every element is typed, so the same view in notation is ArchiMate.
    let mut n = v.clone();
    n.representation = Representation::Notation;
    let notation = motif_render::scene_of(&m, &actor, &n, &images, None).unwrap();
    assert!(notation.items.iter().all(|i| !matches!(
        i,
        Item::Box {
            look: Look::Picture(_),
            ..
        }
    )));
    if let Ok(dir) = std::env::var("MOTIF_SHOTS") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            format!("{dir}/built-from-pictures.svg"),
            motif_render::svg(&scene),
        )
        .unwrap();
        std::fs::write(
            format!("{dir}/built-from-pictures-notation.svg"),
            motif_render::svg(&notation),
        )
        .unwrap();
    }
}
