//! Build a VCF blueprint and print what Motif makes of it: the registers,
//! the sizing check, the ArchiMate translation report and the C4 view as
//! Structurizr DSL.
//!
//! cargo run -p motif-infra --example vcf_design -- multi-site-one-region

use motif_infra::vcf::{blueprint, Blueprint};
use motif_infra::{register, sizing};
use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::{Command, Model};
use motif_translate::Translator;
use std::sync::Arc;

fn main() {
    let which = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "multi-site-one-region".into());
    let b = Blueprint::ALL
        .into_iter()
        .find(|b| b.id().ends_with(&which))
        .unwrap_or(Blueprint::MultiSiteOneRegion);
    let mut r = Registry::new();
    r.register(motif_core::package()).unwrap();
    r.register(motif_archimate::package()).unwrap();
    r.register(motif_c4::package()).unwrap();
    r.register(motif_infra::package()).unwrap();
    r.register(motif_infra::vcf::package()).unwrap();
    let r = Arc::new(r);
    let actor = Actor::person("example");
    let mut m = Model::new(r.clone());
    let (els, rels): (Vec<_>, Vec<_>) = blueprint(b, "bp")
        .into_iter()
        .partition(|c| c.endpoints.is_none());
    m.apply(
        &actor,
        els.into_iter()
            .chain(rels)
            .map(|c| Command::Create(Box::new(c)))
            .collect(),
    )
    .unwrap();

    println!("# {}\n\n{}\n", b.name(), b.trade_off());
    println!("{}", register::markdown(&m, &actor));
    println!("## Sizing\n");
    for c in sizing::check(&m, &actor) {
        println!(
            "- **{}** ({} hosts, {} usable)",
            c.name, c.hosts, c.usable_hosts
        );
        for l in &c.lines {
            println!("  - {:?}: {}", l.severity, l.message);
        }
    }
    let tr = Translator::new(
        r.clone(),
        [
            motif_archimate::mapping(),
            motif_c4::mapping(),
            motif_infra::mapping(),
            motif_infra::vcf::mapping(),
        ],
    );
    let a = tr.translate(&m, &actor, "archimate");
    println!("\n## To ArchiMate\n\n```\n{}```", a.report);
    let c4 = tr
        .translate(&m, &actor, "c4")
        .into_model(r.clone(), &actor)
        .unwrap();
    println!(
        "\n## As C4 (Structurizr DSL)\n\n```\n{}```",
        motif_c4::to_dsl(&c4, &actor)
    );
}
