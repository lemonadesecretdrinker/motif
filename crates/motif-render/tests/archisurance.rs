use motif_model::security::Actor;
use std::sync::Arc;

#[test]
fn every_archisurance_view_renders_to_valid_svg() {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let actor = Actor::person("andy");
    let model = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor).unwrap();
    let mut rendered = 0;
    for v in model.visible_views(&actor) {
        let scene = motif_render::scene(&model, &actor, &v.id).unwrap();
        assert_eq!(
            scene.items.len(),
            v.objects().len() + v.connections().len(),
            "{}: every shape and line is drawn",
            v.name
        );
        let svg = motif_render::svg(&scene);
        // Well-formed XML.
        let mut r = quick_xml::Reader::from_str(&svg);
        loop {
            match r.read_event() {
                Ok(quick_xml::events::Event::Eof) => break,
                Ok(_) => {}
                Err(e) => panic!("{}: bad SVG: {e}", v.name),
            }
        }
        // Deterministic.
        assert_eq!(
            svg,
            motif_render::svg(&motif_render::scene(&model, &actor, &v.id).unwrap())
        );
        rendered += 1;
    }
    assert!(rendered >= 17);
}
