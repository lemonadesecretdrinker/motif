//! Picture settings travel through Archi as features, which Archi keeps.

use motif_model::security::Actor;
use motif_model::view::{PictureChoice, Representation};
use motif_model::{Command, ObjectId, Property};
use std::sync::Arc;

#[test]
fn picture_settings_survive_a_round_trip_through_archi() {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let a = Actor::person("andy");
    let r = Arc::new(motif_archimate::registry());
    let mut m = motif_archi::import(&bytes, r.clone(), &a).unwrap();
    let id = m
        .visible_views(&a)
        .find(|v| v.name == "Layered View")
        .unwrap()
        .id
        .clone();
    let mut v = m.view(&a, &id).unwrap().clone();
    v.representation = Representation::Pictures;
    v.packs = vec!["everyday".into(), "app6".into()];
    v.features.push(Property {
        key: "other".into(),
        value: "kept".into(),
    });
    let choices = [
        ("4071", PictureChoice::Notation),
        ("4072", PictureChoice::Picture),
        (
            "4094",
            PictureChoice::PackImage {
                pack: "app6".into(),
                file: "assets/forward-base-friend.svg".into(),
            },
        ),
    ];
    for (shape, c) in &choices {
        v.object_mut(&ObjectId((*shape).into())).unwrap().picture = Some(c.clone());
    }
    m.apply(&a, vec![Command::ReplaceView(Box::new(v.clone()))])
        .unwrap();

    let xml = motif_archi::export(&m, &a).unwrap();
    let text = String::from_utf8_lossy(&xml);
    assert!(text.contains(r#"<feature name="motif:representation" value="pictures"/>"#));
    assert!(text.contains(
        r#"<feature name="motif:picture" value="pack:app6/assets/forward-base-friend.svg"/>"#
    ));

    let back = motif_archi::import(&xml, r, &a).unwrap();
    let w = back.view(&a, &id).unwrap();
    assert_eq!(w.representation, Representation::Pictures);
    assert_eq!(w.packs, v.packs);
    // Motif's settings come back as fields, not as stray features.
    assert_eq!(w.features, v.features);
    for (shape, c) in &choices {
        let o = w.objects().into_iter().find(|o| o.id.0 == *shape).unwrap();
        assert_eq!(o.picture.as_ref(), Some(c));
        assert!(o.features.is_empty());
    }
    assert_eq!(*w, v);
}

#[test]
fn unknown_picture_values_stay_features() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
<archimate:model xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:archimate="http://www.archimatetool.com/archimate" name="m" id="m" version="5.0.0">
  <folder name="Business" id="f1" type="business">
    <element xsi:type="archimate:BusinessActor" name="A" id="e1"/>
  </folder>
  <folder name="Views" id="f2" type="diagrams">
    <element xsi:type="archimate:ArchimateDiagramModel" name="V" id="v1">
      <child xsi:type="archimate:DiagramObject" id="s1" archimateElement="e1">
        <bounds x="10" y="10" width="120" height="55"/>
        <feature name="motif:picture" value="hologram"/>
      </child>
    </element>
  </folder>
</archimate:model>"#;
    let a = Actor::person("andy");
    let m = motif_archi::import(xml, Arc::new(motif_archimate::registry()), &a).unwrap();
    let v = m.view(&a, &ObjectId("v1".into())).unwrap();
    let o = &v.children[0];
    assert_eq!(o.picture, None);
    assert_eq!(o.features[0].value, "hologram");
}
