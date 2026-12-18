//! Views shown as pictures: the same typed shapes, drawn from image packs.

use motif_model::security::Actor;
use motif_model::view::{PictureChoice, Representation};
use motif_model::{Command, Model, ObjectId};
use motif_render::{Item, Look, PictureSource};
use std::sync::Arc;

fn archisurance() -> (Model, Actor) {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let actor = Actor::person("andy");
    let model = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor).unwrap();
    (model, actor)
}

fn layered(m: &Model, a: &Actor) -> ObjectId {
    m.visible_views(a)
        .find(|v| v.name == "Layered View")
        .unwrap()
        .id
        .clone()
}

fn edit_view(
    m: &mut Model,
    a: &Actor,
    id: &ObjectId,
    f: impl FnOnce(&mut motif_model::view::View),
) {
    let mut v = m.view(a, id).unwrap().clone();
    f(&mut v);
    m.apply(a, vec![Command::ReplaceView(Box::new(v))]).unwrap();
}

fn looks(scene: &motif_render::Scene) -> Vec<(&ObjectId, &Look)> {
    scene
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Box { id, look, .. } => Some((id, look)),
            _ => None,
        })
        .collect()
}

fn look_of<'s>(scene: &'s motif_render::Scene, shape: &str) -> &'s Look {
    looks(scene)
        .into_iter()
        .find(|(id, _)| id.0 == shape)
        .unwrap()
        .1
}

#[test]
fn flipping_a_view_changes_only_how_it_is_drawn() {
    let (mut m, a) = archisurance();
    let images = images(&m);
    let id = layered(&m, &a);
    let before = motif_render::scene_with(&m, &a, &id, &images).unwrap();
    assert!(looks(&before).iter().all(|(_, l)| **l == Look::Figure));

    let concepts_before: Vec<_> = m.visible(&a).cloned().collect();
    edit_view(&mut m, &a, &id, |v| {
        v.representation = Representation::Pictures
    });
    // The model's concepts are untouched.
    assert_eq!(concepts_before, m.visible(&a).cloned().collect::<Vec<_>>());

    let after = motif_render::scene_with(&m, &a, &id, &images).unwrap();
    assert_eq!(before.items.len(), after.items.len());
    // Every element is a picture from Everyday, or from the VMware icons
    // where its type and name say it is one (a Unix server), or a region
    // if it holds shapes; the groups are regions; each box still shows its
    // type.
    for (item_b, item_a) in before.items.iter().zip(&after.items) {
        if let (
            Item::Box { shows: s1, .. },
            Item::Box {
                shows: s2, look, ..
            },
        ) = (item_b, item_a)
        {
            assert_eq!(s1, s2);
            match look {
                Look::Picture(p) | Look::Region(Some(p)) => assert!(matches!(
                    &p.source,
                    Some(PictureSource::Pack { pack, .. })
                        if pack == "everyday" || pack == "vmware"
                )),
                Look::Region(None) => assert_eq!(s2.local_name(), "Group"),
                other => panic!("{s2}: {other:?}"),
            }
        }
    }
    // The Mainframe holds its system software: a region with a badge.
    assert!(matches!(look_of(&after, "4131"), Look::Region(Some(_))));
    // CICS, DBMS and Message Queuing were stacked tightly; the Mainframe
    // makes room, so their names go underneath and nothing overlaps.
    match look_of(&after, "4133") {
        Look::Picture(p) => assert!(!p.name_beside),
        other => panic!("{other:?}"),
    }
    // Client has room: name underneath.
    match look_of(&after, "4071") {
        Look::Picture(p) => {
            assert!(!p.name_beside);
            assert_eq!(p.caption.as_deref(), Some("Person"));
        }
        other => panic!("{other:?}"),
    }
    // Lines between pictures are soft, and keep their direction.
    let soft = after
        .items
        .iter()
        .filter(|i| matches!(i, Item::Line { width, .. } if *width == 1.6))
        .count();
    assert!(soft > 20, "{soft}");

    // Each picture is embedded once in the SVG and used where it appears.
    let svg = motif_render::svg(&after);
    let defs = svg.matches("<image id=\"pic").count();
    let uses = svg.matches("<use href=\"#pic").count();
    assert!(defs >= 8 && uses > defs, "{defs} {uses}");
    let mut r = quick_xml::Reader::from_str(&svg);
    loop {
        match r.read_event() {
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(e) => panic!("bad SVG: {e}"),
        }
    }
}

/// The built-in packs, then a few of ArchiSense's APP-6 symbols.
fn images(m: &Model) -> motif_pack::Images {
    let mut packs = motif_pack::builtin(m.registry());
    let app6 =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../motif-pack/tests/data/app6");
    packs.push(motif_pack::Pack::load(&app6, m.registry()).unwrap());
    motif_pack::Images::new(packs)
}

#[test]
fn shapes_can_override_their_view() {
    let (mut m, a) = archisurance();
    let images = images(&m);
    let id = layered(&m, &a);
    edit_view(&mut m, &a, &id, |v| {
        v.object_mut(&ObjectId("4071".into())).unwrap().picture = Some(PictureChoice::Picture);
        v.object_mut(&ObjectId("4072".into())).unwrap().picture = Some(PictureChoice::PackImage {
            pack: "app6".into(),
            file: "assets/forward-base-friend.svg".into(),
        });
    });
    let s = motif_render::scene_with(&m, &a, &id, &images).unwrap();
    assert!(matches!(look_of(&s, "4071"), Look::Picture(_)));
    match look_of(&s, "4072") {
        Look::Picture(p) => assert_eq!(
            p.source,
            Some(PictureSource::Pack {
                pack: "app6".into(),
                file: "assets/forward-base-friend.svg".into()
            })
        ),
        other => panic!("{other:?}"),
    }
    assert_eq!(*look_of(&s, "4094"), Look::Figure);

    // In a pictures view, one shape can stay in notation.
    edit_view(&mut m, &a, &id, |v| {
        v.representation = Representation::Pictures;
        v.object_mut(&ObjectId("4094".into())).unwrap().picture = Some(PictureChoice::Notation);
    });
    let s = motif_render::scene_with(&m, &a, &id, &images).unwrap();
    assert_eq!(*look_of(&s, "4094"), Look::Figure);
    assert!(matches!(look_of(&s, "4095"), Look::Picture(_)));
}

#[test]
fn views_choose_their_packs_and_missing_pictures_keep_their_figure() {
    let (mut m, a) = archisurance();
    let images = images(&m);
    let id = layered(&m, &a);
    // The APP-6 pack has no picture for a plain Business Actor: it keeps
    // its ArchiMate figure, as with a vendor set that lacks a picture.
    edit_view(&mut m, &a, &id, |v| {
        v.representation = Representation::Pictures;
        v.packs = vec!["app6".into()];
    });
    let s = motif_render::scene_with(&m, &a, &id, &images).unwrap();
    assert_eq!(*look_of(&s, "4071"), Look::Figure);
    // Asked to be a picture by hand, it is a token naming its type, so
    // nothing looks untyped.
    edit_view(&mut m, &a, &id, |v| {
        v.object_mut(&ObjectId("4071".into())).unwrap().picture = Some(PictureChoice::Picture);
    });
    let s = motif_render::scene_with(&m, &a, &id, &images).unwrap();
    match look_of(&s, "4071") {
        Look::Picture(p) => {
            assert_eq!(p.source, None);
            assert_eq!(p.href, None);
        }
        other => panic!("{other:?}"),
    }
    let svg = motif_render::svg(&s);
    let client = &svg[svg.find(r#"<g id="4071""#).unwrap()..];
    let client = &client[..client.find("</g>").unwrap()];
    assert!(client.contains(">Business</tspan>") && client.contains(">Actor</tspan>"));
}

#[test]
fn archi_fill_images_are_kept() {
    let (mut m, a) = archisurance();
    let id = layered(&m, &a);
    m.apply(
        &a,
        vec![Command::SetImage {
            path: "images/client.png".into(),
            bytes: Some(Arc::from(&[1u8, 2, 3][..])),
        }],
    )
    .unwrap();
    edit_view(&mut m, &a, &id, |v| {
        let o = v.object_mut(&ObjectId("4071".into())).unwrap();
        o.style.insert("imagePosition".into(), "9".into());
        o.style.insert("imageSource".into(), "1".into());
        o.style
            .insert("imagePath".into(), "images/client.png".into());
    });
    let images = images(&m);
    // In notation, as Archi draws it: the image fills the figure.
    let s = motif_render::scene_with(&m, &a, &id, &images).unwrap();
    match look_of(&s, "4071") {
        Look::Filled(p) => assert_eq!(
            p.source,
            Some(PictureSource::Model {
                path: "images/client.png".into()
            })
        ),
        other => panic!("{other:?}"),
    }
    // In pictures, it is the picture, ahead of any pack.
    edit_view(&mut m, &a, &id, |v| {
        v.representation = Representation::Pictures
    });
    let s = motif_render::scene_with(&m, &a, &id, &images).unwrap();
    match look_of(&s, "4071") {
        Look::Picture(p) => assert!(matches!(p.source, Some(PictureSource::Model { .. }))),
        other => panic!("{other:?}"),
    }
}

#[test]
fn elements_have_pictures_outside_views() {
    let (m, a) = archisurance();
    let images = images(&m);
    let concept = |name: &str| {
        m.visible(&a)
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name}"))
            .clone()
    };
    let (source, href, _) = motif_render::concept_picture(&m, &images, &concept("Client")).unwrap();
    assert_eq!(
        source,
        PictureSource::Pack {
            pack: "everyday".into(),
            file: "images/business-actor.svg".into()
        }
    );
    assert!(href.starts_with("data:image/svg+xml;base64,"));
}

#[test]
fn lines_to_nested_shapes_are_hidden_as_in_archi() {
    let (mut m, a) = archisurance();
    let view = m
        .visible_views(&a)
        .find(|v| v.name == "Business Cooperation View")
        .unwrap()
        .clone();
    // Handle Claim holds Pay on this view; relate them and draw the line.
    let shape_of = |name: &str| {
        view.objects()
            .into_iter()
            .find(|o| {
                o.concept
                    .as_ref()
                    .is_some_and(|c| m.get(&a, c).is_ok_and(|c| c.name == name))
            })
            .map(|o| (o.id.clone(), o.concept.clone().unwrap()))
            .unwrap()
    };
    let (outer, handle) = shape_of("Handle Claim");
    let (inner, pay) = shape_of("Pay");
    assert!(motif_render::nesting_line(&view, &outer, &inner));
    let r = motif_model::Concept::relationship(
        motif_archimate::t("CompositionRelationship"),
        handle,
        pay,
    );
    let rid = r.id.clone();
    m.apply(&a, vec![Command::Create(Box::new(r))]).unwrap();
    let line = ObjectId::new();
    edit_view(&mut m, &a, &view.id, |v| {
        v.object_mut(&outer)
            .unwrap()
            .connections
            .push(motif_model::view::ViewConnection {
                id: line.clone(),
                ty: motif_archimate::t("Connection"),
                name: String::new(),
                source: outer.clone(),
                target: inner.clone(),
                relationship: Some(rid),
                bendpoints: vec![],
                style: Default::default(),
                texts: Default::default(),
                properties: vec![],
                features: vec![],
                connections: vec![],
            })
    });
    let scene = motif_render::scene(&m, &a, &view.id).unwrap();
    assert!(!scene
        .items
        .iter()
        .any(|i| matches!(i, Item::Line { id, .. } if *id == line)));
}

#[test]
fn many_to_many_lines_read_as_a_matrix() {
    let (m, a) = archisurance();
    let v = m
        .visible_views(&a)
        .find(|v| v.name == "Business Process View")
        .expect("Business Process View");
    let all = motif_render::matrix::many_to_many(&m, &a, v);
    let access = all
        .iter()
        .find(|x| x.ty.local_name() == "AccessRelationship")
        .expect("access lines join many to many");
    // Two lines for the same pair make one dot.
    assert!(access.cells.len() <= access.lines.len() && access.cells.len() >= 6);
    assert!(access.rows.len() >= 3 && access.cols.len() >= 3);
    // Rows follow the view left to right: the process steps in order.
    let rows: Vec<&str> = access.rows.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(rows, ["Register", "Accept", "Valuate", "Pay"]);
    let svg = motif_render::matrix::svg(access);
    assert_eq!(svg.matches("<circle").count(), access.cells.len());
    assert!(svg.contains("Damage Claim"));
    // A view whose lines are one to one has no matrix.
    let few = m
        .visible_views(&a)
        .find(|v| v.name == "Organisation Tree View")
        .expect("Organisation Tree View");
    assert!(motif_render::matrix::many_to_many(&m, &a, few).is_empty());
}

#[test]
fn arranging_a_layered_view_keeps_its_layers_stacked() {
    use motif_layout::LayoutEngine;
    let (m, a) = archisurance();
    let v = m.view(&a, &layered(&m, &a)).unwrap().clone();
    let mut options = motif_layout::LayoutOptions::new();
    options.insert(motif_layout::options::DIRECTION.into(), "RIGHT".into());
    let p = motif_layout::Layered
        .layout(&motif_layout::graph_of(&v), &options)
        .unwrap();
    let mut new = motif_layout::apply(&v, &p);
    motif_layout::keep_stack(&v, &mut new);
    let top = |view: &motif_model::view::View| {
        let mut t: Vec<(i32, String)> = view
            .children
            .iter()
            .map(|o| {
                (
                    o.bounds.as_ref().and_then(|b| b.y).unwrap_or(0),
                    o.id.0.clone(),
                )
            })
            .collect();
        t.sort();
        t.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
    };
    // Same layers, same order, top to bottom, none overlapping.
    assert_eq!(top(&v), top(&new));
    let mut spans: Vec<(i32, i32)> = new
        .children
        .iter()
        .map(|o| {
            let b = o.bounds.clone().unwrap_or_default();
            (b.y.unwrap_or(0), b.y.unwrap_or(0) + b.height.unwrap_or(0))
        })
        .collect();
    spans.sort();
    assert!(spans.windows(2).all(|w| w[1].0 >= w[0].1));
    // Each layer keeps its shapes' left-to-right order.
    let across = |o: &motif_model::view::ViewObject| {
        let mut c: Vec<(i32, i32, String)> = o
            .children
            .iter()
            .map(|c| {
                let b = c.bounds.clone().unwrap_or_default();
                (b.y.unwrap_or(0) / 40, b.x.unwrap_or(0), c.id.0.clone())
            })
            .collect();
        c.sort();
        c.into_iter().map(|t| t.2).collect::<Vec<_>>()
    };
    for o in &v.children {
        let n = new.children.iter().find(|x| x.id == o.id).unwrap();
        let mut now: Vec<(i32, String)> = n
            .children
            .iter()
            .map(|c| {
                (
                    c.bounds.as_ref().and_then(|b| b.x).unwrap_or(0),
                    c.id.0.clone(),
                )
            })
            .collect();
        now.sort();
        let now: Vec<String> = now.into_iter().map(|t| t.1).collect();
        assert_eq!(across(o), now, "{} reordered", o.name);
    }
    // Layers read across: no layer is much taller than it is wide.
    assert!(new.children.iter().all(|o| {
        let b = o.bounds.clone().unwrap_or_default();
        b.width.unwrap_or(0) >= b.height.unwrap_or(0)
    }));
}

#[test]
fn any_scene_can_be_drawn_as_pictures() {
    let (m, a) = archisurance();
    let id = layered(&m, &a);
    let mut s = motif_render::scene(&m, &a, &id).unwrap();
    // Lens keys boxes by concept; a view keys them by shape, so rekey.
    let v = m.view(&a, &id).unwrap();
    for i in &mut s.items {
        if let Item::Box { id, .. } = i {
            if let Some(c) = v
                .objects()
                .into_iter()
                .find(|o| o.id == *id)
                .and_then(|o| o.concept.clone())
            {
                *id = c;
            }
        }
    }
    motif_render::as_pictures(&mut s, &m, &a, &images(&m));
    let boxes: Vec<&Look> = s
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Box { id, look, .. } if m.get(&a, id).is_ok_and(|c| c.endpoints.is_none()) => {
                Some(look)
            }
            _ => None,
        })
        .collect();
    assert!(boxes.len() > 20);
    assert!(boxes
        .iter()
        .all(|l| matches!(l, Look::Picture(p) if p.name_beside)));
}
