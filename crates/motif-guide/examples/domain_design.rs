//! A new design for a domain output, saved as an Archi model, for trying
//! the domains in the app. `vcf-lld` also gets a VCF blueprint.
//! `cargo run -p motif-guide --example domain_design -- <scope> <file.archimate>`
//! Scopes: net-lld, vcf-lld, k8s-lld, cloud-lld, ai-design.

use motif_guide::{blueprints, design, scope_pack};
use motif_model::security::Actor;
use motif_model::Model;
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    let scope = args.next().unwrap_or_else(|| "net-lld".into());
    let out = args.next().unwrap_or_else(|| format!("{scope}.archimate"));
    let actor = Actor::person("example");
    let pack = scope_pack(&scope).expect("a built-in scope");
    // Every trigger, so every section is owed.
    let triggers: Vec<String> = pack.triggers.iter().map(|t| t.id.clone()).collect();
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let start = design::start(&m, &actor, &pack, &pack.name, &pack.summary, &triggers);
    m.apply(&actor, start).unwrap();
    if scope == "vcf-lld" {
        let add = blueprints::add_to_design(&m, &actor, "vcf-single-site").unwrap();
        m.apply(&actor, add).unwrap();
        m.apply(&actor, blueprints::place_all(&m, &actor)).unwrap();
    }
    std::fs::write(&out, motif_archi::export(&m, &actor).unwrap()).unwrap();
    println!("{out}");
}
