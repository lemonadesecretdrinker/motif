use motif_archimate::t;
use motif_edit::view::{self, Point};
use motif_edit::{palette, Document, EditError, Origin};
use motif_model::security::Actor;
use motif_model::ObjectId;
use std::path::PathBuf;
use std::sync::Arc;

fn actor() -> Actor {
    Actor::person("tester")
}

fn registry() -> Arc<motif_meta::Registry> {
    Arc::new(motif_archimate::registry())
}

fn archisurance() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../motif-archi/tests/data/Archisurance.archimate")
}

fn first_view(doc: &Document) -> ObjectId {
    doc.model()
        .visible_views(&actor())
        .next()
        .unwrap()
        .id
        .clone()
}

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

#[test]
fn place_and_connect_typed_elements() {
    let a = actor();
    let mut doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    assert!(!doc.is_dirty());

    let actor_el = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("BusinessActor"),
        "Customer",
        at(20.0, 20.0),
        None,
    )
    .unwrap();
    doc.apply(&a, actor_el.commands).unwrap();
    let role = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("BusinessRole"),
        "Insurant",
        at(200.0, 20.0),
        None,
    )
    .unwrap();
    doc.apply(&a, role.commands).unwrap();
    assert!(doc.is_dirty());

    let legal =
        view::legal_between_shapes(doc.model(), &a, &v, &actor_el.shape, &role.shape).unwrap();
    assert!(legal.contains(&t("AssignmentRelationship")));

    let c = view::connect(
        doc.model(),
        &a,
        &v,
        &actor_el.shape,
        &role.shape,
        &t("AssignmentRelationship"),
    )
    .unwrap();
    assert!(c.created);
    doc.apply(&a, c.commands).unwrap();
    let rel = doc.model().get(&a, &c.relationship).unwrap();
    assert_eq!(rel.ty, t("AssignmentRelationship"));
    let shown = doc.model().view(&a, &v).unwrap().connections().len();
    assert_eq!(shown, 1);

    // Every relationship type the metamodel doesn't allow is refused.
    let forbidden = palette::relationship_types(doc.model().registry())
        .into_iter()
        .find(|r| !legal.contains(r))
        .expect("some relationship is not allowed from actor to role");
    let err = view::connect(
        doc.model(),
        &a,
        &v,
        &actor_el.shape,
        &role.shape,
        &forbidden,
    )
    .unwrap_err();
    assert!(matches!(err, EditError::NotAllowed { .. }), "{err}");
}

#[test]
fn only_element_types_can_be_placed() {
    let a = actor();
    let doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    for bad in ["AssignmentRelationship", "BusinessElement", "NoSuchThing"] {
        let err =
            view::add_element(doc.model(), &a, &v, &t(bad), "x", at(0.0, 0.0), None).unwrap_err();
        assert!(
            matches!(err, EditError::NotAnElementType(_)),
            "{bad}: {err}"
        );
    }
}

#[test]
fn drawing_reuses_an_undrawn_relationship() {
    let a = actor();
    let mut doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    let p = |doc: &Document, ty: &str, x: f64| {
        view::add_element(doc.model(), &a, &v, &t(ty), ty, at(x, 0.0), None).unwrap()
    };
    let s = p(&doc, "ApplicationComponent", 0.0);
    doc.apply(&a, s.commands).unwrap();
    let d = p(&doc, "DataObject", 200.0);
    doc.apply(&a, d.commands).unwrap();
    let first = view::connect(
        doc.model(),
        &a,
        &v,
        &s.shape,
        &d.shape,
        &t("AccessRelationship"),
    )
    .unwrap();
    doc.apply(&a, first.commands).unwrap();
    // Take the line off the view, then draw again: the relationship is reused.
    let off =
        view::remove_from_view(doc.model(), &a, &v, std::slice::from_ref(&first.line)).unwrap();
    doc.apply(&a, off).unwrap();
    assert_eq!(doc.model().view(&a, &v).unwrap().connections().len(), 0);
    assert!(doc.model().get(&a, &first.relationship).is_ok());
    let again = view::connect(
        doc.model(),
        &a,
        &v,
        &s.shape,
        &d.shape,
        &t("AccessRelationship"),
    )
    .unwrap();
    assert!(!again.created);
    assert_eq!(again.relationship, first.relationship);
}

#[test]
fn undo_redo_and_unsaved_state() {
    let a = actor();
    let mut doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    let e = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("Node"),
        "Server",
        at(0.0, 0.0),
        None,
    )
    .unwrap();
    doc.apply(&a, e.commands).unwrap();
    let dir = tempfile::tempdir().unwrap();
    doc.save_as(&a, dir.path()).unwrap();
    assert!(!doc.is_dirty());

    let m = view::move_shapes(
        doc.model(),
        &a,
        &v,
        std::slice::from_ref(&e.shape),
        30.0,
        40.0,
    )
    .unwrap();
    doc.apply(&a, m).unwrap();
    assert!(doc.is_dirty());
    doc.undo(&a).unwrap();
    assert!(!doc.is_dirty(), "undo back to the saved state is clean");
    doc.redo(&a).unwrap();
    assert!(doc.is_dirty());
    doc.undo(&a).unwrap();
    // A different edit from the saved state is dirty, even at the same depth.
    let r = vec![motif_model::Command::Rename {
        id: e.element.clone(),
        name: "Web server".into(),
    }];
    doc.apply(&a, r).unwrap();
    assert!(doc.is_dirty());
    assert!(!doc.can_redo());
    doc.save(&a).unwrap();
    assert!(!doc.is_dirty());

    let reopened = Document::open(dir.path(), registry(), &a).unwrap();
    assert_eq!(
        reopened.model().get(&a, &e.element).unwrap().name,
        "Web server"
    );
    assert_eq!(reopened.origin(), &Origin::Folder(dir.path().to_path_buf()));
}

#[test]
fn archi_files_save_as_folders_and_export_back() {
    let a = actor();
    let mut doc = Document::open(&archisurance(), registry(), &a).unwrap();
    assert!(matches!(doc.origin(), Origin::Archi(_)));
    let v = first_view(&doc);
    let e = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("BusinessService"),
        "Claims triage",
        at(10.0, 10.0),
        None,
    )
    .unwrap();
    doc.apply(&a, e.commands).unwrap();
    assert!(matches!(doc.save(&a), Err(EditError::NeedsLocation(_))));

    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("archisurance");
    doc.save_as(&a, &folder).unwrap();
    assert_eq!(doc.folder(), Some(folder.as_path()));

    let file = dir.path().join("out.archimate");
    doc.export_archi(&a, &file).unwrap();
    let back = Document::open(&file, registry(), &a).unwrap();
    assert_eq!(
        back.model().get(&a, &e.element).unwrap().name,
        "Claims triage"
    );
}

#[test]
fn nested_shapes_use_view_coordinates() {
    let a = actor();
    let mut doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    let outer = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("Node"),
        "Host",
        at(100.0, 100.0),
        None,
    )
    .unwrap();
    doc.apply(&a, outer.commands).unwrap();
    let inner = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("SystemSoftware"),
        "OS",
        at(110.0, 120.0),
        Some(&outer.shape),
    )
    .unwrap();
    doc.apply(&a, inner.commands).unwrap();
    let vw = doc.model().view(&a, &v).unwrap();
    let (p, w, h) = view::shape_rect(vw, &inner.shape).unwrap();
    assert_eq!((p.x, p.y, w, h), (110.0, 120.0, 120.0, 55.0));
    let stored = vw.children[0].children[0].bounds.clone().unwrap();
    assert_eq!((stored.x, stored.y), (Some(10), Some(20)));

    let b = view::set_bounds(
        doc.model(),
        &a,
        &v,
        &inner.shape,
        at(130.0, 140.0),
        80.0,
        40.0,
    )
    .unwrap();
    doc.apply(&a, b).unwrap();
    let vw = doc.model().view(&a, &v).unwrap();
    assert_eq!(
        view::shape_rect(vw, &inner.shape).map(|(p, w, h)| (p.x, p.y, w, h)),
        Some((130.0, 140.0, 80.0, 40.0))
    );

    // Removing the outer shape takes the inner one; the model keeps both.
    let off =
        view::remove_from_view(doc.model(), &a, &v, std::slice::from_ref(&outer.shape)).unwrap();
    doc.apply(&a, off).unwrap();
    assert!(doc.model().view(&a, &v).unwrap().children.is_empty());
    assert!(doc.model().get(&a, &inner.element).is_ok());

    // Deleting from the model removes it everywhere.
    doc.apply(
        &a,
        view::delete_from_model(std::slice::from_ref(&inner.element)),
    )
    .unwrap();
    assert!(doc.model().get(&a, &inner.element).is_err());
}

#[test]
fn palette_offers_every_concrete_element_type_by_layer() {
    let r = registry();
    let groups = palette::element_types(&r);
    let names: Vec<_> = groups.iter().map(|g| g.name).collect();
    assert_eq!(
        names,
        [
            "Strategy",
            "Business",
            "Application",
            "Technology",
            "Motivation",
            "Implementation",
            "Other"
        ]
    );
    let all: Vec<_> = groups.iter().flat_map(|g| g.types.iter()).collect();
    assert!(all.contains(&&t("BusinessActor")));
    assert!(all.contains(&&t("Location")));
    assert!(
        !all.contains(&&t("BusinessElement")),
        "abstract types are not offered"
    );
    for ty in all {
        r.instantiable(ty, motif_meta::ConceptKind::Element)
            .unwrap();
    }
    assert!(palette::relationship_types(&r).contains(&t("ServingRelationship")));
}

#[test]
fn commit_saves_and_commits_only_the_model_folder() {
    let a = actor();
    let repo = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(repo.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.com"]);
    git(&["config", "user.name", "Test"]);
    std::fs::write(repo.path().join("other.txt"), "not the model").unwrap();
    let dir = repo.path().join("model");
    let mut doc = Document::new(registry(), &a, "Committed").unwrap();
    doc.save_as(&a, &dir).unwrap();
    let id = doc.commit(&a, "Add the model").unwrap();
    assert!(id.is_some());
    assert!(!doc.is_dirty());
    let files = git(&["show", "--name-only", "--format=%s", "HEAD"]);
    assert!(files.starts_with("Add the model"));
    assert!(files.contains("model/"));
    assert!(!files.contains("other.txt"));
    // Nothing new: nothing to commit.
    assert_eq!(doc.commit(&a, "Again").unwrap(), None);
    // Outside Git it only saves.
    let plain = tempfile::tempdir().unwrap();
    let mut doc = Document::new(registry(), &a, "Plain").unwrap();
    doc.save_as(&a, plain.path()).unwrap();
    assert_eq!(doc.commit(&a, "x").unwrap(), None);
}

#[test]
fn align_spread_and_select_similar() {
    let a = actor();
    let mut doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    let mut shapes = vec![];
    for (ty, name, x, y) in [
        ("BusinessActor", "A", 20.0, 40.0),
        ("BusinessActor", "B", 230.0, 10.0),
        ("BusinessActor", "C", 300.0, 90.0),
        ("BusinessRole", "R", 600.0, 300.0),
    ] {
        let p = view::add_element(doc.model(), &a, &v, &t(ty), name, at(x, y), None).unwrap();
        doc.apply(&a, p.commands).unwrap();
        shapes.push(p.shape);
    }
    let three = &shapes[..3];
    let rect = |doc: &Document, s: &ObjectId| {
        view::shape_rect(doc.model().view(&a, &v).unwrap(), s).unwrap()
    };
    let c = view::align(doc.model(), &a, &v, three, view::Align::Top).unwrap();
    doc.apply(&a, c).unwrap();
    assert!(three.iter().all(|s| rect(&doc, s).0.y == 10.0));

    let c = view::align(doc.model(), &a, &v, three, view::Align::SpreadAcross).unwrap();
    doc.apply(&a, c).unwrap();
    let xs: Vec<f64> = three.iter().map(|s| rect(&doc, s).0.x).collect();
    let w = rect(&doc, &shapes[0]).1;
    assert_eq!(xs[0], 20.0);
    assert_eq!(xs[2], 300.0);
    assert!(((xs[1] - (xs[0] + w)) - (xs[2] - (xs[1] + w))).abs() <= 1.0);

    let similar = view::similar_shapes(
        doc.model().view(&a, &v).unwrap(),
        &shapes[0],
        doc.model(),
        &a,
    );
    assert_eq!(similar.len(), 3);
    assert!(!similar.contains(&shapes[3]));
    // One shape lines up with nothing.
    assert!(
        view::align(doc.model(), &a, &v, &shapes[3..], view::Align::Left)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn changes_since_open_and_since_commit() {
    use motif_edit::compare::{Baseline, Change};
    let a = actor();
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    if !git(&["init", "-q"]).status.success() {
        return; // No git here: nothing to compare with.
    }
    git(&["config", "user.email", "t@example.com"]);
    git(&["config", "user.name", "T"]);
    let mut doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    let p = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("BusinessActor"),
        "Kept",
        at(20.0, 20.0),
        None,
    )
    .unwrap();
    doc.apply(&a, p.commands).unwrap();
    doc.save_as(&a, &dir.path().join("m")).unwrap();
    assert!(doc.commit(&a, "first").unwrap().is_some());

    let base = doc
        .committed(&a)
        .unwrap()
        .expect("a commit to compare with");
    assert!(base.label.starts_with("since commit "));
    let opened = Baseline::of(doc.model(), &a, "since you opened it");
    let q = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("BusinessRole"),
        "New",
        at(220.0, 20.0),
        None,
    )
    .unwrap();
    doc.apply(&a, q.commands).unwrap();
    let new = doc
        .model()
        .visible(&a)
        .find(|c| c.name == "New")
        .unwrap()
        .id
        .clone();
    for b in [&base, &opened] {
        let (changes, deleted) = b.changes(doc.model(), &a);
        assert_eq!(changes.get(&new), Some(&Change::Added), "{}", b.label);
        assert_eq!(changes.len(), 1, "{}", b.label);
        assert_eq!(deleted, 0);
    }
}

#[test]
fn nesting_stands_for_a_relationship() {
    use motif_edit::nesting::{self, Tie};
    let a = actor();
    let mut doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    let host = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("Node"),
        "Host",
        at(100.0, 100.0),
        None,
    )
    .unwrap();
    doc.apply(&a, host.commands).unwrap();
    let os = view::add_element(
        doc.model(),
        &a,
        &v,
        &t("SystemSoftware"),
        "OS",
        at(400.0, 100.0),
        None,
    )
    .unwrap();
    doc.apply(&a, os.commands).unwrap();
    let vw = doc.model().view(&a, &v).unwrap();
    assert!(nesting::nested(doc.model(), &a, vw).is_empty());

    // Dragged inside the host, it keeps where it is drawn.
    let into = view::move_into(
        doc.model(),
        &a,
        &v,
        std::slice::from_ref(&os.shape),
        -290.0,
        20.0,
        Some(&host.shape),
    )
    .unwrap();
    doc.apply(&a, into).unwrap();
    let vw = doc.model().view(&a, &v).unwrap();
    assert_eq!(view::parent_of(vw, &os.shape), Some(host.shape.clone()));
    assert_eq!(
        view::shape_rect(vw, &os.shape).map(|(p, _, _)| (p.x, p.y)),
        Some((110.0, 120.0))
    );
    // A shape can't go inside what it holds.
    assert!(view::move_into(
        doc.model(),
        &a,
        &v,
        std::slice::from_ref(&host.shape),
        0.0,
        0.0,
        Some(&os.shape)
    )
    .is_err());

    // Nested, but nothing in the model says how: composition is offered
    // first, as in Archi.
    let loose = nesting::unrelated(doc.model(), &a, vw);
    assert_eq!(loose.len(), 1);
    assert_eq!(loose[0].1, t("CompositionRelationship"));
    match nesting::tie(doc.model(), &a, &host.element, &os.element) {
        Tie::Unrelated(c) => assert!(c.contains(&t("AssignmentRelationship"))),
        other => panic!("{other:?}"),
    }
    let assign = vec![(loose[0].0.clone(), t("AssignmentRelationship"))];
    let cmds = nesting::relate(doc.model(), &a, &v, &assign).unwrap();
    doc.apply(&a, cmds).unwrap();
    let vw = doc.model().view(&a, &v).unwrap();
    assert!(nesting::unrelated(doc.model(), &a, vw).is_empty());
    let Tie::Related(r) = nesting::tie(doc.model(), &a, &host.element, &os.element) else {
        panic!("not related");
    };
    assert_eq!(
        doc.model().get(&a, &r).unwrap().ty,
        t("AssignmentRelationship")
    );
    // Its line is on the view, for Archi, and is the nesting's to show.
    let line = vw
        .connections()
        .into_iter()
        .find(|l| l.relationship.as_ref() == Some(&r))
        .unwrap();
    assert!(nesting::line_is_nesting(vw, &line.source, &line.target));

    // Taken back out, the line is an ordinary one again.
    let out = view::move_into(
        doc.model(),
        &a,
        &v,
        std::slice::from_ref(&os.shape),
        300.0,
        0.0,
        None,
    )
    .unwrap();
    doc.apply(&a, out).unwrap();
    let vw = doc.model().view(&a, &v).unwrap();
    assert_eq!(view::parent_of(vw, &os.shape), None);
    assert!(!nesting::line_is_nesting(vw, &host.shape, &os.shape));
    assert_eq!(vw.connections().len(), 1);
}

#[test]
fn archisurance_nesting_is_mostly_unrelated() {
    use motif_edit::nesting;
    let a = actor();
    let doc = Document::open(&archisurance(), registry(), &a).unwrap();
    let m = doc.model();
    let (mut nested, mut loose) = (0, 0);
    for v in m.visible_views(&a) {
        nested += nesting::nested(m, &a, v).len();
        loose += nesting::unrelated(m, &a, v).len();
    }
    // Archisurance predates nested relations in Archi.
    assert!(nested > 50, "{nested}");
    assert!(loose > 40 && loose < nested, "{loose} of {nested}");
}

#[test]
fn lines_that_mean_inside_become_nesting() {
    use motif_edit::{contain, nesting};
    let a = actor();
    let mut doc = Document::new(registry(), &a, "Test").unwrap();
    let v = first_view(&doc);
    let add = |doc: &mut Document, ty: &str, name: &str, x: f64, y: f64| {
        let mut p = view::add_element(doc.model(), &a, &v, &t(ty), name, at(x, y), None).unwrap();
        doc.apply(&a, std::mem::take(&mut p.commands)).unwrap();
        p
    };
    let org = add(&mut doc, "BusinessActor", "Trust", 0.0, 0.0);
    let r1 = add(&mut doc, "BusinessRole", "Paramedic", 0.0, 200.0);
    let r2 = add(&mut doc, "BusinessRole", "Call handler", 200.0, 200.0);
    let other = add(&mut doc, "BusinessActor", "Patient", 200.0, 0.0);
    for (s, tg, ty) in [
        (&org, &r1, "AssignmentRelationship"),
        (&org, &r2, "AssignmentRelationship"),
        (&other, &r1, "ServingRelationship"),
    ] {
        let c = view::connect(doc.model(), &a, &v, &s.shape, &tg.shape, &t(ty)).unwrap();
        doc.apply(&a, c.commands).unwrap();
    }
    let vw = doc.model().view(&a, &v).unwrap();
    let chosen = contain::candidates(doc.model(), &a, vw);
    assert_eq!(chosen.len(), 2);
    let plan = contain::contain(doc.model(), &a, &v, chosen).unwrap();
    doc.apply(&a, plan.commands).unwrap();
    let vw = doc.model().view(&a, &v).unwrap();
    // Both roles sit in the trust, side by side, and its lines are hidden.
    assert_eq!(view::parent_of(vw, &r1.shape), Some(org.shape.clone()));
    assert_eq!(view::parent_of(vw, &r2.shape), Some(org.shape.clone()));
    assert!(nesting::line_is_nesting(vw, &org.shape, &r1.shape));
    assert!(nesting::unrelated(doc.model(), &a, vw).is_empty());
    let rect = |s| view::shape_rect(vw, s).unwrap();
    let (o, ow, oh) = rect(&org.shape);
    for s in [&r1.shape, &r2.shape] {
        let (p, w, h) = rect(s);
        assert!(p.x >= o.x && p.y >= o.y && p.x + w <= o.x + ow && p.y + h <= o.y + oh);
    }
    // The patient moved along to make room, and nothing overlaps.
    let (pp, _, _) = rect(&other.shape);
    assert!(pp.x >= o.x + ow, "{pp:?} {o:?} {ow}");
    // The serving line stays a line; the model is unchanged.
    assert_eq!(vw.connections().len(), 3);
    assert!(contain::candidates(doc.model(), &a, vw).is_empty());
}

#[test]
fn lines_between_the_same_shapes_bow_apart() {
    use motif_model::view::View;
    use motif_model::Concept;
    let (cmd, _) = view::new_view("v", None);
    let motif_model::Command::CreateView(mut v) = cmd else {
        panic!()
    };
    let v: &mut View = &mut v;
    let (a, b) = (ObjectId::new(), ObjectId::new());
    let sa = view::put_shape(v, &a, at(0.0, 0.0), (120, 55), None).unwrap();
    let sb = view::put_shape(v, &b, at(400.0, 0.0), (120, 55), None).unwrap();
    let r1 = Concept::relationship(t("AssociationRelationship"), a.clone(), b.clone());
    let r2 = Concept::relationship(t("AssociationRelationship"), a.clone(), b.clone());
    let l1 = view::put_line(v, &sa, &sb, &r1.id).unwrap();
    // One line stays straight.
    assert!(v.connections().iter().all(|l| l.bendpoints.is_empty()));
    let l2 = view::put_line(v, &sa, &sb, &r2.id).unwrap();
    let bend = |id: &ObjectId| {
        v.connections()
            .into_iter()
            .find(|l| &l.id == id)
            .and_then(|l| l.bendpoints.first().cloned())
            .unwrap()
    };
    // Two lines bow to opposite sides of the straight path.
    let (b1, b2) = (bend(&l1), bend(&l2));
    assert!(b1.start_y.unwrap() * b2.start_y.unwrap() < 0);
}
