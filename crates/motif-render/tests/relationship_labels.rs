//! Lines say what their relationship is, and carry its cardinality.

use motif_model::cardinality::{self, Ends, Kind};
use motif_model::security::Actor;
use motif_model::{Command, ObjectId};
use motif_render::{Item, TYPE_INK};
use std::sync::Arc;

fn archisurance(actor: &Actor) -> motif_model::Model {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), actor).unwrap()
}

fn view(m: &motif_model::Model, a: &Actor, name: &str) -> ObjectId {
    m.visible_views(a)
        .find(|v| v.name == name)
        .unwrap()
        .id
        .clone()
}

/// The line showing relationship `rel`: its label text and colour, and ends.
fn line(
    scene: &motif_render::Scene,
    m: &motif_model::Model,
    a: &Actor,
    v: &ObjectId,
    rel: &str,
) -> (Option<(String, motif_render::Colour)>, [Option<String>; 2]) {
    let vw = m.view(a, v).unwrap();
    let conn = vw
        .connections()
        .into_iter()
        .find(|c| c.relationship.as_ref().map(|r| r.0.as_str()) == Some(rel))
        .unwrap()
        .id
        .clone();
    scene
        .items
        .iter()
        .find_map(|i| match i {
            Item::Line {
                id, label, ends, ..
            } if *id == conn => Some((
                label.as_ref().map(|l| (l.text.clone(), l.colour)),
                ends.clone(),
            )),
            _ => None,
        })
        .unwrap()
}

#[test]
fn unnamed_lines_say_their_type_and_ends_show_cardinality() {
    let a = Actor::person("andy");
    let mut m = archisurance(&a);
    let v = view(&m, &a, "Information Structure View");
    // 816: Insurance Policy has (aggregation) Insurance Request.
    // 814: Insurance Policy has Damage Claim. 810: Customer File made of Insurance Policy.
    for (id, ends) in [
        ("816", Ends::of_kind(Kind::ManyToMany)),
        ("814", Ends::of_kind(Kind::OneToMany)),
        (
            "810",
            Ends::new(None, cardinality::Cardinality::parse("1..*")),
        ),
    ] {
        let c = m.get(&a, &ObjectId::from(id)).unwrap().clone();
        let properties = cardinality::with_ends(&c.properties, ends);
        m.apply(
            &a,
            vec![Command::SetProperties {
                id: c.id.clone(),
                properties,
            }],
        )
        .unwrap();
    }
    let scene = motif_render::scene(&m, &a, &v).unwrap();
    let (_, ends) = line(&scene, &m, &a, &v, "816");
    assert_eq!(ends, [Some("0..*".into()), Some("0..*".into())]);
    // The composition's whole end is implied: a part has one whole.
    let (_, ends) = line(&scene, &m, &a, &v, "810");
    assert_eq!(ends, [Some("1".into()), Some("1..*".into())]);
    // An unnamed line says its type, lighter than a name.
    let (label, _) = line(&scene, &m, &a, &v, "808");
    assert_eq!(label, Some(("made of".into(), TYPE_INK)));
    // A line with no cardinality declared shows none, even a composition.
    let (_, ends) = line(&scene, &m, &a, &v, "812");
    assert_eq!(ends, [None, None]);
    let svg = motif_render::svg(&scene);
    assert!(svg.contains(r#"class="cardinality""#));
    assert!(svg.contains(">1..*</text>"));

    // Names only, as Archi: the type words go, the cardinality stays.
    let mut vw = m.view(&a, &v).unwrap().clone();
    vw.set_shows_relationship_types(false);
    m.apply(&a, vec![Command::ReplaceView(Box::new(vw))])
        .unwrap();
    let scene = motif_render::scene(&m, &a, &v).unwrap();
    let (label, _) = line(&scene, &m, &a, &v, "808");
    assert_eq!(label, None);
    let (_, ends) = line(&scene, &m, &a, &v, "810");
    assert_eq!(ends[1].as_deref(), Some("1..*"));
}

#[test]
fn end_spots_part_on_short_lines() {
    use motif_render::{end_spots, Point};
    let long = [Point { x: 0.0, y: 0.0 }, Point { x: 200.0, y: 0.0 }];
    let ends = [Some("0..*".to_string()), Some("1".to_string())];
    let [s, t] = end_spots(&long, &ends);
    let (s, t) = (s.unwrap(), t.unwrap());
    // Above a level line, near each end.
    assert!(s.y < 0.0 && t.y < 0.0 && s.x < 30.0 && t.x > 170.0);
    let short = [Point { x: 0.0, y: 0.0 }, Point { x: 30.0, y: 0.0 }];
    let [s, t] = end_spots(&short, &ends);
    // Too close to share a side: the target's goes below.
    assert!(s.unwrap().y < 0.0 && t.unwrap().y > 0.0);
}
