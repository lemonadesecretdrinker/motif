//! Any view drawn in SysML v2, UML or OmniGraffle notation.

use motif_model::security::Actor;
use motif_render::notation::{Notation, Shape};
use motif_render::{Figure, Head, Item};
use std::sync::Arc;

fn archisurance(actor: &Actor) -> motif_model::Model {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), actor).unwrap()
}

fn well_formed(svg: &str) {
    let mut r = quick_xml::Reader::from_str(svg);
    loop {
        match r.read_event() {
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(e) => panic!("bad SVG: {e}"),
        }
    }
}

#[test]
fn every_view_draws_in_every_notation() {
    let actor = Actor::person("andy");
    let m = archisurance(&actor);
    if let Ok(dir) = std::env::var("MOTIF_NOTATION_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
    }
    for v in m.visible_views(&actor) {
        for n in Notation::ALL {
            let scene = motif_render::scene_in(&m, &actor, &v.id, n).unwrap();
            assert_eq!(
                scene.items.len(),
                v.objects().len() + v.connections().len(),
                "{} in {}: every shape and line is drawn",
                v.name,
                n.label()
            );
            let svg = motif_render::svg(&scene);
            well_formed(&svg);
            if let Ok(dir) = std::env::var("MOTIF_NOTATION_OUT") {
                let name = format!("{} - {}.svg", v.name.replace('/', "-"), n.label());
                std::fs::write(std::path::Path::new(&dir).join(name), &svg).unwrap();
            }
            if n.drawn_here() {
                // Every element is drawn in the notation, never as ArchiMate.
                for i in &scene.items {
                    if let Item::Box { figure, shows, .. } = i {
                        if shows.package() == "archimate"
                            && !matches!(
                                shows.local_name(),
                                "Junction" | "Group" | "Note" | "DiagramModelReference"
                            )
                        {
                            assert!(
                                matches!(figure, Figure::Drawn(..))
                                    || matches!(figure, Figure::Junction { .. }),
                                "{} in {}: {shows} drawn as {figure:?}",
                                v.name,
                                n.label()
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn uml_shows_types_by_translation() {
    let actor = Actor::person("andy");
    let m = archisurance(&actor);
    let v = m
        .visible_views(&actor)
        .find(|v| v.name.contains("Application Cooperation"))
        .or_else(|| m.visible_views(&actor).next())
        .unwrap();
    let scene = motif_render::scene_in(&m, &actor, &v.id, Notation::Uml).unwrap();
    let mut components = 0;
    for i in &scene.items {
        if let Item::Box { figure, label, .. } = i {
            if *figure == Figure::Drawn(Shape::Component, false) {
                components += 1;
                assert!(!label.as_ref().unwrap().text.contains("«"));
            }
        }
    }
    assert!(components > 0, "application components are UML components");
}

#[test]
fn sysml_lines_carry_keywords_and_heads() {
    let actor = Actor::person("andy");
    let m = archisurance(&actor);
    let mut heads = 0;
    for v in m.visible_views(&actor) {
        let scene = motif_render::scene_in(&m, &actor, &v.id, Notation::SysML).unwrap();
        for i in &scene.items {
            if let Item::Line {
                source_head,
                target_head,
                ..
            } = i
            {
                if *source_head != Head::None || *target_head != Head::None {
                    heads += 1;
                }
            }
        }
    }
    assert!(heads > 50, "most lines have a SysML head ({heads})");
}

#[test]
fn notation_names_round_trip() {
    for n in Notation::ALL {
        assert_eq!(Notation::parse(n.key().unwrap_or("archimate")), n);
    }
    let mut v =
        motif_model::view::View::new("v", motif_archimate::t("ArchimateDiagramModel"), "View");
    v.set_notation(Notation::Uml.key());
    assert_eq!(Notation::of(&v), Notation::Uml);
}
