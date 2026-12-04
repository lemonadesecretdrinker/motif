//! Archi's own test models: the valid ones import, export and match the
//! original; the invalid ones are refused with a clear reason.

use motif_archi::{
    export, first_difference, import, import_with, read_tree, ArchiError, ImportOptions,
    REPAIRED_FROM,
};
use motif_model::security::Actor;
use std::path::PathBuf;
use std::sync::Arc;

const VALID: &[&str] = &[
    "Archisurance.archimate",
    "Archisurance-xmlexchange.archimate",
    "model_zipped.archimate",
    "modelimporter-test.archimate",
    "reports-test.archimate",
    "testCopySnapshot.archimate",
    "testFindReplace.archimate",
    "testmodel1.archimate",
];

fn data(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name);
    std::fs::read(p).unwrap()
}

fn registry() -> Arc<motif_meta::Registry> {
    Arc::new(motif_archimate::registry())
}

fn andy() -> Actor {
    Actor::person("andy")
}

#[test]
fn valid_models_round_trip() {
    for name in VALID {
        let original = data(name);
        let model = import(&original, registry(), &andy())
            .unwrap_or_else(|e| panic!("{name}: import failed: {e}"));
        let out = export(&model, &andy()).unwrap();
        let a = read_tree(&original).unwrap();
        let b = read_tree(&out).unwrap();
        if let Some(d) = first_difference(&a, &b) {
            panic!("{name}: export differs from the original at {d}");
        }
        assert_eq!(
            out.starts_with(b"PK"),
            original.starts_with(b"PK"),
            "{name}: zipped exactly when the original was"
        );
    }
}

#[test]
fn valid_models_survive_the_motif_folder_format() {
    let store = motif_format::Store::default();
    for name in VALID {
        let original = data(name);
        let model = import(&original, registry(), &andy()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        store.save(&model, &andy(), dir.path()).unwrap();
        let mut loaded = motif_model::Model::new(registry());
        store
            .load(&mut loaded, &andy(), dir.path())
            .unwrap_or_else(|e| panic!("{name}: reload failed: {e}"));
        let out = export(&loaded, &andy()).unwrap();
        if let Some(d) = first_difference(&read_tree(&original).unwrap(), &read_tree(&out).unwrap())
        {
            panic!("{name}: after the folder format, export differs at {d}");
        }
    }
}

#[test]
fn archisurance_has_what_archi_shows() {
    let m = import(&data("Archisurance.archimate"), registry(), &andy()).unwrap();
    let views = m.visible_views(&andy()).count();
    let elements = m.visible(&andy()).filter(|c| c.endpoints.is_none()).count();
    let relationships = m.len() - elements;
    assert!(views >= 17, "{views} views");
    assert!(elements > 100, "{elements} elements");
    assert!(relationships > 150, "{relationships} relationships");
}

#[test]
fn invalid_models_are_refused_with_a_reason() {
    type Expect = fn(&ArchiError) -> bool;
    let cases: &[(&str, Expect)] = &[
        ("compatibility_test1.archimate", |e| {
            matches!(e, ArchiError::TooNew(_))
        }),
        ("compatibility_test2.archimate", |e| {
            matches!(e, ArchiError::NotArchi(_))
        }),
        (
            "compatibility_test3.archimate",
            |e| matches!(e, ArchiError::Unsupported { message, .. } if message.contains("Bogus1")),
        ),
    ];
    for (name, expected) in cases {
        let err = import(&data(name), registry(), &andy()).unwrap_err();
        assert!(expected(&err), "{name}: unexpected error: {err}");
    }
}

#[test]
fn forbidden_relationships_are_listed_or_repaired_on_request() {
    // Archi's delete-handler test model has an access from an artifact to a
    // contract, which ArchiMate 3.2 does not allow.
    let original = data("testDeleteHandler.archimate");
    match import(&original, registry(), &andy()) {
        Err(ArchiError::BrokenRelationships(list)) => {
            assert!(
                list.iter()
                    .any(|l| l.contains("AccessRelationship from Artifact to Contract")),
                "{list:?}"
            )
        }
        other => panic!("expected a list of broken relationships, got {other:?}"),
    }
    let repair = ImportOptions { repair: true };
    let model = import_with(&original, registry(), &andy(), repair).unwrap();
    let actor = andy();
    let repaired: Vec<_> = model
        .visible(&actor)
        .filter(|c| c.properties.iter().any(|p| p.key == REPAIRED_FROM))
        .collect();
    assert!(!repaired.is_empty());
    assert!(repaired
        .iter()
        .all(|c| c.ty == motif_archimate::t("AssociationRelationship")));
    // Everything else comes back as it was.
    let out = read_tree(&export(&model, &andy()).unwrap()).unwrap();
    let diff = first_difference(&read_tree(&original).unwrap(), &out).unwrap();
    assert!(diff.contains("AssociationRelationship"), "{diff}");
}

#[test]
fn the_comparison_notices_changes() {
    let original = read_tree(&data("testmodel1.archimate")).unwrap();
    let mut changed = original.clone();
    let folder = &mut changed.children[0];
    folder.attrs.retain(|(k, _)| k != "name");
    folder.attrs.push(("name".into(), "Renamed".into()));
    assert!(first_difference(&original, &changed).is_some());
    assert!(first_difference(&original, &original).is_none());
}

#[test]
fn models_made_in_motif_export_into_standard_folders() {
    use motif_archimate::t;
    use motif_model::view::{View, ViewObject};
    use motif_model::{Command, Concept, Model};
    let mut m = Model::new(registry());
    let actor = Concept::element(t("BusinessActor"), "Customer");
    let app = Concept::element(t("ApplicationComponent"), "CRM");
    let serves = Concept::relationship(t("ServingRelationship"), app.id.clone(), actor.id.clone());
    let mut view = View::new("v1", t("ArchimateDiagramModel"), "Overview");
    view.children.push(ViewObject {
        id: "s1".into(),
        ty: t("DiagramObject"),
        name: String::new(),
        bounds: None,
        concept: Some(actor.id.clone()),
        view_ref: None,
        style: Default::default(),
        picture: None,
        texts: Default::default(),
        properties: vec![],
        features: vec![],
        children: vec![],
        connections: vec![],
    });
    m.apply(
        &andy(),
        vec![
            Command::Create(Box::new(actor.clone())),
            Command::Create(Box::new(app)),
            Command::Create(Box::new(serves)),
            Command::CreateView(Box::new(view)),
        ],
    )
    .unwrap();
    let out = export(&m, &andy()).unwrap();
    let tree = read_tree(&out).unwrap();
    let kinds: Vec<_> = tree
        .children
        .iter()
        .filter_map(|f| f.attr("type"))
        .collect();
    assert_eq!(kinds, ["business", "application", "relations", "diagrams"]);
    let back = import(&out, registry(), &andy()).unwrap();
    assert_eq!(back.len(), 3);
    assert_eq!(back.get(&andy(), &actor.id).unwrap().name, "Customer");
    assert_eq!(back.visible_views(&andy()).count(), 1);
}
