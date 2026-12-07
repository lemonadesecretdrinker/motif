//! Draws one Archisurance view in C4 notation as SVG.
//! `cargo run -p motif-render --example c4_redraw -- "<view name>" <out.svg>`

use motif_model::security::Actor;
use motif_model::Command;
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    let name = args.next().expect("a view name");
    let out = args.next().unwrap_or_else(|| "view.svg".into());
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../motif-archi/tests/data/Archisurance.archimate"),
    )
    .unwrap();
    let actor = Actor::person("example");
    let mut m = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &actor).unwrap();
    let mut v = m
        .visible_views(&actor)
        .find(|v| v.name == name)
        .expect("no such view")
        .clone();
    v.set_notation(Some("c4"));
    let id = v.id.clone();
    m.apply(&actor, vec![Command::ReplaceView(Box::new(v))])
        .unwrap();
    let svg = motif_render::svg(&motif_render::scene(&m, &actor, &id).unwrap());
    std::fs::write(out, svg).unwrap();
}
