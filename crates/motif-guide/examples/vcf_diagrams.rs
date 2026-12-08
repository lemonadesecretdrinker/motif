//! Draws each VCF 9 blueprint as an infrastructure design would show it:
//! a new design from the infrastructure design scope, the blueprint added,
//! and every section diagram that has something on it written as SVG.
//! `cargo run -p motif-guide --example vcf_diagrams -- <out dir>`

use motif_guide::{blueprints, design, scope_pack};
use motif_model::security::Actor;
use motif_model::Model;
use std::sync::Arc;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let actor = Actor::person("example");
    let idd = scope_pack("idd").expect("built-in scope");
    for p in blueprints::patterns() {
        let mut m = Model::new(Arc::new(motif_archimate::registry()));
        let start = design::start(
            &m,
            &actor,
            &idd,
            p.name,
            p.trade_off,
            &["new-platform".into()],
        );
        m.apply(&actor, start).unwrap();
        m.apply(&actor, blueprints::add_to_design(&m, &actor, p.id).unwrap())
            .unwrap();
        m.apply(&actor, blueprints::place_all(&m, &actor)).unwrap();
        for v in m.visible_views(&actor) {
            if v.children.is_empty() {
                continue;
            }
            let scene = motif_render::scene(&m, &actor, &v.id).unwrap();
            let name = v
                .name
                .to_lowercase()
                .replace(|c: char| !c.is_alphanumeric(), "-");
            let file = format!("{out}/{}-{}.svg", p.id, name.trim_matches('-'));
            std::fs::write(&file, motif_render::svg(&scene)).unwrap();
            println!("{file}");
        }
    }
}
