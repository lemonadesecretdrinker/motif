//! Writes C4 views of Archisurance as SVG: a landscape, and a context and
//! container view of each software system with something inside.
//! `cargo run -p motif-render --example c4_views -- <out dir>`

use motif_model::security::Actor;
use motif_model::Command;
use std::sync::Arc;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let actor = Actor::person("example");
    let mut m = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor).unwrap();
    let mut wanted = vec![("landscape".to_string(), None)];
    for diagram in ["context", "container"] {
        for (id, _) in motif_render::c4::focus_choices(&m, &actor, diagram).unwrap() {
            wanted.push((diagram.to_string(), Some(id)));
        }
    }
    for (diagram, focus) in wanted {
        let Ok(v) = motif_render::c4::view(&m, &actor, &diagram, focus.as_ref()) else {
            continue;
        };
        if v.children.len() < 2 {
            continue;
        }
        let id = v.id.clone();
        let file = v
            .name
            .to_lowercase()
            .replace([':', ' '], "-")
            .replace("--", "-");
        m.apply(&actor, vec![Command::CreateView(Box::new(v))])
            .unwrap();
        let svg = motif_render::svg(&motif_render::scene(&m, &actor, &id).unwrap());
        std::fs::write(format!("{out}/{file}.svg"), svg).unwrap();
        println!("{file}.svg");
    }
}
