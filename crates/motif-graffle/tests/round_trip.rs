//! OmniGraffle in and out: a whole Archi model through OmniGraffle and
//! back, a hand-drawn drawing typed by the rules, and the same drawing
//! read into other languages through the core.

use motif_graffle::drawing::{self, Drawing, Line, Rect, Shape, Sheet};
use motif_graffle::{export, import, How, ImportOptions};
use motif_model::security::Actor;
use motif_model::{Concept, Model};
use std::collections::BTreeMap;
use std::sync::Arc;

fn actor() -> Actor {
    Actor::person("test")
}

fn archisurance() -> Model {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    ))
    .unwrap();
    motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor()).unwrap()
}

fn concepts(m: &Model) -> BTreeMap<String, Concept> {
    m.visible(&actor())
        .map(|c| (c.id.to_string(), c.clone()))
        .collect()
}

fn through_graffle(m: &Model, language: &str) -> motif_graffle::Imported {
    let (bytes, report) = export(m, &actor(), &Default::default());
    assert!(report.lost.is_empty(), "{:?}", report.lost);
    let stored = motif_graffle::file::from_bytes(&bytes).unwrap();
    let d = drawing::read(&stored.plist);
    import(&d, &ImportOptions::language(language)).unwrap()
}

#[test]
fn archisurance_goes_to_omnigraffle_and_back_unchanged() {
    let m = archisurance();
    let back = through_graffle(&m, "archimate");
    println!("{}", back.report);
    let (a, b) = (concepts(&m), concepts(&back.model));
    assert_eq!(
        a.len(),
        b.len(),
        "same number of elements and relationships"
    );
    for (id, x) in &a {
        let y = b
            .get(id)
            .unwrap_or_else(|| panic!("{id} {} is missing", x.name));
        assert_eq!(x.ty, y.ty, "{}", x.name);
        assert_eq!(x.name, y.name, "{id}");
        assert_eq!(x.documentation, y.documentation, "{}", x.name);
        assert_eq!(x.endpoints, y.endpoints, "{}", x.name);
        assert_eq!(x.properties, y.properties, "{}", x.name);
        assert_eq!(x.attributes, y.attributes, "{}", x.name);
    }
    // Every element and relationship came back by the type Motif saved.
    assert!(back.report.elements.iter().all(|t| t.how == How::Saved));
    assert!(back
        .report
        .relationships
        .iter()
        .all(|t| t.how == How::Saved));
    // The same views, showing the same things.
    let views = |m: &Model| -> BTreeMap<String, Vec<String>> {
        m.visible_views(&actor())
            .map(|v| {
                let mut shown: Vec<String> = v
                    .objects()
                    .iter()
                    .filter_map(|o| o.concept.as_ref().map(|c| c.to_string()))
                    .collect();
                shown.sort();
                shown.dedup();
                (v.id.to_string(), shown)
            })
            .collect()
    };
    let (va, vb) = (views(&m), views(&back.model));
    for (id, shown) in &va {
        assert_eq!(Some(shown), vb.get(id), "view {id}");
    }
}

#[test]
fn archimate_drawn_in_omnigraffle_comes_back_as_c4_and_core() {
    let m = archisurance();
    let c4 = through_graffle(&m, "c4");
    assert!(c4.model.visible(&actor()).all(|c| c.ty.package() == "c4"));
    assert!(c4.model.visible_views(&actor()).all(|v| v.is_c4()));
    let core = through_graffle(&m, "core");
    assert!(core
        .model
        .visible(&actor())
        .all(|c| c.ty.package() == "core"));
    // Nothing untyped, nothing lost on the way into the core.
    let n = |m: &Model| {
        m.visible(&actor())
            .filter(|c| c.endpoints.is_none())
            .count()
    };
    assert_eq!(n(&core.model), n(&m));
}

fn shape(id: i64, x: f64, y: f64, w: f64, h: f64, text: &str) -> Shape {
    Shape {
        id,
        bounds: Rect { x, y, w, h },
        shape: "Rectangle".into(),
        text: text.into(),
        fill: Some((255, 255, 255)),
        stroke: true,
        ..Default::default()
    }
}

fn line(id: i64, tail: i64, head: i64, head_arrow: &str, label: &str) -> Line {
    Line {
        id,
        tail: Some(tail),
        head: Some(head),
        points: vec![(0.0, 0.0), (10.0, 10.0)],
        head_arrow: head_arrow.into(),
        tail_arrow: "0".into(),
        label: label.into(),
        ..Default::default()
    }
}

/// A drawing made in OmniGraffle by someone who never heard of Motif.
fn hand_drawn() -> Drawing {
    let mut portal = shape(1, 0.0, 0.0, 120.0, 55.0, "Customer portal");
    portal.fill = Some((181, 255, 255));
    let mut pay = shape(2, 200.0, 0.0, 120.0, 55.0, "Take payment");
    pay.fill = Some((181, 255, 255));
    pay.rounded = true;
    let mut db = shape(3, 400.0, 0.0, 120.0, 55.0, "Claims DB");
    db.shape = "Cylinder".into();
    let mut server = shape(4, 0.0, 200.0, 400.0, 200.0, "App server");
    server.fill = Some((201, 231, 183));
    let mut vm = shape(5, 20.0, 240.0, 120.0, 55.0, "VM 1");
    vm.fill = Some((201, 231, 183));
    let mut typed = shape(6, 600.0, 0.0, 120.0, 55.0, "Mainframe");
    typed.data = vec![
        ("type".into(), "Device".into()),
        ("Owner".into(), "IT".into()),
    ];
    let note = Shape {
        fill: None,
        stroke: false,
        ..shape(7, 600.0, 200.0, 100.0, 30.0, "Draft for review")
    };
    let mut c4 = shape(
        8,
        800.0,
        0.0,
        160.0,
        80.0,
        "Mobile app\n[Container: Swift]\nLets people claim",
    );
    c4.notes = "Built in 2025".into();
    Drawing {
        sheets: vec![Sheet {
            title: "Claims".into(),
            shapes: vec![portal, pay, db, server, vm, typed, note, c4],
            lines: vec![
                line(10, 2, 1, "StickArrow", ""),
                line(11, 1, 3, "0", "reads"),
                Line {
                    pattern: 1,
                    ..line(12, 2, 1, "UMLInheritance", "")
                },
                line(13, 1, 99, "StickArrow", "loose"),
            ],
            data: vec![],
        }],
        data: vec![],
    }
}

#[test]
fn a_hand_drawn_drawing_is_typed_by_the_rules() {
    let got = import(&hand_drawn(), &ImportOptions::default()).unwrap();
    println!("{}", got.report);
    let m = &got.model;
    let a = actor();
    let ty = |name: &str| {
        m.visible(&actor())
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name} missing"))
            .ty
            .to_string()
    };
    assert_eq!(ty("Customer portal"), "archimate:ApplicationComponent");
    assert_eq!(ty("Take payment"), "archimate:ApplicationService");
    assert_eq!(ty("App server"), "archimate:Node");
    assert_eq!(ty("Mainframe"), "archimate:Device");
    assert_eq!(ty("Mobile app"), "archimate:ApplicationComponent");
    // The cylinder is a data store (a C4 container kind), which ArchiMate
    // holds as the nearest type and keeps the meaning for the way back.
    assert!(m.visible(&actor()).any(|c| c.name == "Claims DB"));
    let mainframe = m.visible(&a).find(|c| c.name == "Mainframe").unwrap();
    assert!(mainframe
        .properties
        .iter()
        .any(|p| p.key == "Owner" && p.value == "IT"));
    let mobile = m.visible(&a).find(|c| c.name == "Mobile app").unwrap();
    assert!(mobile.documentation.contains("Built in 2025"));
    assert!(mobile.documentation.contains("Lets people claim"));
    // The VM inside the server is held by a relationship, not only drawn there.
    let vm = m.visible(&a).find(|c| c.name == "VM 1").unwrap();
    let server = m.visible(&a).find(|c| c.name == "App server").unwrap();
    assert!(m.relationships_of(&vm.id).any(|r| r
        .endpoints
        .as_ref()
        .is_some_and(|e| e.source == server.id && e.target == vm.id)));
    let view = m.visible_views(&a).next().unwrap();
    let server_shape = view
        .objects()
        .into_iter()
        .find(|o| o.concept.as_ref() == Some(&server.id))
        .unwrap();
    assert_eq!(server_shape.children.len(), 1);
    // Every relationship is legal; the realisation the rules did not allow
    // between those two is kept as the plainest relationship, and said so.
    let rels: Vec<_> = got.report.relationships.iter().collect();
    assert!(rels
        .iter()
        .any(|t| t.ty.local_name() == "ServingRelationship"));
    // Reading a data store that is a component is not an access in the
    // core's rules, so it is kept as an association and listed with why.
    let reads = rels.iter().find(|t| t.graphic == 11).unwrap();
    assert_eq!(reads.ty.local_name(), "AssociationRelationship");
    assert!(reads.note.as_deref().is_some_and(|n| n.contains("Access")));
    // Free text is a note on the view, not an element.
    assert_eq!(got.report.notes, 1);
    assert!(!m.visible(&actor()).any(|c| c.name == "Draft for review"));
    // The loose line is left out, and said so.
    assert!(got.report.left_out.keys().any(|k| k.contains("both ends")));
    // The guesses are listed for review; the declared and saved are not.
    let review: Vec<&str> = got.report.to_review().map(|t| t.name.as_str()).collect();
    assert!(review.contains(&"Customer portal"));
    assert!(!review.contains(&"Mainframe"));
    // Nothing untyped.
    for c in m.visible(&actor()) {
        assert!(m.registry().concept(&c.ty).is_ok(), "{}", c.ty);
    }
}

#[test]
fn the_same_drawing_in_c4() {
    let got = import(&hand_drawn(), &ImportOptions::language("c4")).unwrap();
    println!("{}", got.report);
    let m = &got.model;
    let a = actor();
    let mobile = m.visible(&a).find(|c| c.name == "Mobile app").unwrap();
    assert_eq!(mobile.ty.to_string(), "c4:Container");
    assert_eq!(
        mobile.attributes.get("technology"),
        Some(&motif_meta::Value::String("Swift".into()))
    );
    let db = m.visible(&a).find(|c| c.name == "Claims DB").unwrap();
    assert_eq!(db.ty.to_string(), "c4:DataStore");
}

#[test]
fn exported_shapes_carry_their_meaning() {
    let m = archisurance();
    let (d, _) = motif_graffle::export::drawing(&m, &actor(), &Default::default());
    let s = &d.sheets[0];
    let typed = s.shapes.iter().filter(|x| x.value("motif:id").is_some());
    for x in typed {
        assert!(x.value("motif:type").is_some());
        assert!(
            x.value("motif:meaning")
                .is_some_and(|v| v.starts_with("core:")),
            "{:?}",
            x.data
        );
    }
}

#[test]
fn through_the_core_and_back_restores_archimate() {
    let m = archisurance();
    let core = through_graffle(&m, "core");
    let back = through_graffle(&core.model, "archimate");
    let (a, b) = (concepts(&m), concepts(&back.model));
    let mut differ = vec![];
    for (id, x) in &a {
        match b.get(id) {
            Some(y) if y.ty == x.ty => {}
            Some(y) => differ.push(format!("{} {} -> {}", x.name, x.ty, y.ty)),
            None => differ.push(format!("{} {} missing", x.name, x.ty)),
        }
    }
    assert!(
        differ.is_empty(),
        "{} differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

#[test]
fn a_drawing_opens_as_drawn_and_switches_notation() {
    use motif_render::notation::{Notation, Shape as Drawn};
    use motif_render::{Figure, Head, Item};
    let got = import(&hand_drawn(), &ImportOptions::default()).unwrap();
    let (m, a) = (&got.model, actor());
    let v = m.visible_views(&a).next().unwrap();
    assert_eq!(Notation::of(v), Notation::Graffle, "opens as drawn");
    let figure_of = |scene: &motif_render::Scene, name: &str| {
        let c = m.visible(&a).find(|c| c.name == name).unwrap();
        let o = v
            .objects()
            .into_iter()
            .find(|o| o.concept.as_ref() == Some(&c.id))
            .unwrap();
        scene
            .items
            .iter()
            .find_map(|i| match i {
                Item::Box { id, figure, .. } if *id == o.id => Some(*figure),
                _ => None,
            })
            .unwrap()
    };
    let drawn = motif_render::scene(m, &a, &v.id).unwrap();
    assert_eq!(
        figure_of(&drawn, "Claims DB"),
        Figure::Drawn(Drawn::Cylinder, false)
    );
    assert_eq!(
        figure_of(&drawn, "Take payment"),
        Figure::Drawn(Drawn::Rounded, false)
    );
    // The stick arrow is kept as an open arrow.
    assert!(drawn.items.iter().any(|i| matches!(
        i,
        Item::Line {
            source_head: Head::OpenArrow,
            ..
        } | Item::Line {
            target_head: Head::OpenArrow,
            ..
        }
    )));
    // The same view in ArchiMate and in UML: same shapes, other looks.
    let archimate = motif_render::scene_in(m, &a, &v.id, Notation::Own).unwrap();
    assert!(!matches!(
        figure_of(&archimate, "Claims DB"),
        Figure::Drawn(..)
    ));
    let uml = motif_render::scene_in(m, &a, &v.id, Notation::Uml).unwrap();
    assert!(matches!(figure_of(&uml, "Claims DB"), Figure::Drawn(..)));
    assert_eq!(uml.items.len(), drawn.items.len());
}

/// A drawing made with VMware's stencils: brand-colour boxes, VMware's
/// line styles, a dashed box round other shapes.
fn vmware_drawn() -> Drawing {
    let ocean = Some((38, 143, 206));
    let mut domain = shape(1, 0.0, 0.0, 600.0, 400.0, "Management domain");
    domain.fill = ocean;
    let mut cluster = shape(2, 20.0, 40.0, 400.0, 300.0, "vSphere cluster");
    cluster.dashed = true;
    let host = shape(3, 40.0, 80.0, 120.0, 55.0, "ESXi host 01");
    let vc = shape(4, 200.0, 80.0, 120.0, 55.0, "Management vCenter");
    let sw = shape(5, 700.0, 0.0, 120.0, 55.0, "Top of rack switch A");
    let rt = shape(6, 900.0, 0.0, 120.0, 55.0, "Core router");
    let dr = shape(7, 700.0, 300.0, 120.0, 55.0, "Recovery site storage");
    let both = |id, t, h| Line {
        tail_arrow: "FilledArrow".into(),
        ..line(id, t, h, "FilledArrow", "")
    };
    Drawing {
        sheets: vec![Sheet {
            title: "VCF".into(),
            shapes: vec![domain, cluster, host, vc, sw, rt, dr],
            lines: vec![
                line(10, 3, 5, "0", ""),
                both(11, 5, 6),
                line(12, 4, 3, "FilledArrow", ""),
                Line {
                    pattern: 24,
                    ..line(13, 3, 7, "FilledArrow", "replicates")
                },
            ],
            data: vec![],
        }],
        data: vec![],
    }
}

#[test]
fn a_vmware_drawing_is_typed_in_vmware_style() {
    let got = import(&vmware_drawn(), &ImportOptions::default()).unwrap();
    println!("{}", got.report);
    let m = &got.model;
    let a = actor();
    let ty = |name: &str| {
        m.visible(&a)
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("{name} missing"))
            .ty
            .to_string()
    };
    // Words that name a VMware icon give its type.
    assert_eq!(ty("Top of rack switch A"), "archimate:Device");
    assert_eq!(ty("Core router"), "archimate:Device");
    assert_eq!(ty("ESXi host 01"), "archimate:Node");
    assert_eq!(ty("Management vCenter"), "archimate:SystemSoftware");
    assert_eq!(ty("vSphere cluster"), "archimate:Node");
    // A VMware colour box round other shapes is a grouping.
    assert_eq!(ty("Management domain"), "archimate:Grouping");
    // Each line style is a relationship, legal in ArchiMate.
    let rel = |g: i64| {
        got.report
            .relationships
            .iter()
            .find(|t| t.graphic == g)
            .unwrap_or_else(|| panic!("line {g}"))
            .ty
            .local_name()
            .to_string()
    };
    assert_eq!(rel(10), "AssociationRelationship");
    assert_eq!(rel(11), "AssociationRelationship");
    assert_eq!(rel(12), "FlowRelationship");
    assert_eq!(rel(13), "FlowRelationship");
    let copy = got
        .report
        .relationships
        .iter()
        .find(|t| t.graphic == 13)
        .unwrap();
    assert!(
        format!("{:?}", copy.how).contains("copied"),
        "{:?}",
        copy.how
    );
    for c in m.visible(&a) {
        assert!(m.registry().concept(&c.ty).is_ok(), "{}", c.ty);
    }
}
