//! VCF and infrastructure models translate to ArchiMate, C4 and SysML and
//! come back unchanged.

use motif_infra::vcf::{blueprint, Blueprint};
use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model};
use motif_translate::Translator;
use std::sync::Arc;

fn registry() -> Arc<Registry> {
    let mut r = Registry::new();
    r.register(motif_core::package()).unwrap();
    r.register(motif_archimate::package()).unwrap();
    r.register(motif_sysml::package()).unwrap();
    r.register(motif_c4::package()).unwrap();
    r.register(motif_infra::package()).unwrap();
    r.register(motif_infra::vcf::package()).unwrap();
    Arc::new(r)
}

fn translator(r: &Arc<Registry>) -> Translator {
    Translator::new(
        r.clone(),
        [
            motif_archimate::mapping(),
            motif_sysml::mapping(),
            motif_c4::mapping(),
            motif_infra::mapping(),
            motif_infra::vcf::mapping(),
        ],
    )
}

fn build(r: &Arc<Registry>, actor: &Actor, items: Vec<Concept>) -> Model {
    let mut m = Model::new(r.clone());
    let (els, rels): (Vec<_>, Vec<_>) = items.into_iter().partition(|c| c.endpoints.is_none());
    m.apply(
        actor,
        els.into_iter()
            .chain(rels)
            .map(|c| Command::Create(Box::new(c)))
            .collect(),
    )
    .unwrap();
    m
}

fn sorted(m: &Model, actor: &Actor) -> Vec<Concept> {
    let mut v: Vec<Concept> = m.visible(actor).cloned().collect();
    v.sort_by(|x, y| x.id.0.cmp(&y.id.0));
    v
}

#[test]
fn vcf_blueprints_round_trip_through_archimate() {
    let r = registry();
    let actor = Actor::person("t");
    let tr = translator(&r);
    for b in Blueprint::ALL {
        let original = build(&r, &actor, blueprint(b, b.id()));
        let there = tr.translate(&original, &actor, "archimate");
        println!("{}", there.report);
        assert_eq!(
            there.report.of_kind("not shown").count(),
            0,
            "{}",
            there.report
        );
        let middle = there
            .into_model(r.clone(), &actor)
            .expect("valid ArchiMate");
        assert!(middle
            .visible(&actor)
            .all(|c| c.ty.package() == "archimate"));
        let back = tr
            .translate_into(&middle, &actor, &["vcf", "infra", "core"])
            .into_model(r.clone(), &actor)
            .expect("valid again");
        // Back into VCF, the infrastructure and core parts come home to
        // their own languages.
        let home = |m: &Model| {
            let mut v = sorted(m, &actor);
            for c in &mut v {
                c.properties.retain(|p| !p.key.starts_with("motif:"));
            }
            v.into_iter()
                .map(|c| (c.id.0, c.ty.local_name().to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(home(&original), home(&back), "{}", b.name());
    }
}

#[test]
fn vcf_shows_as_c4_deployment_nodes() {
    let r = registry();
    let actor = Actor::person("t");
    let original = build(&r, &actor, blueprint(Blueprint::SingleSite, "s"));
    let out = translator(&r).translate(&original, &actor, "c4");
    println!("{}", out.report);
    let c4 = out.into_model(r.clone(), &actor).expect("valid C4");
    let n = |ty: &str| {
        c4.visible(&actor)
            .filter(|c| c.ty.local_name() == ty)
            .count()
    };
    assert!(n("DeploymentNode") >= 4, "instance, domains, clusters");
    let dsl = motif_c4::to_dsl(&c4, &actor);
    assert!(dsl.contains("deploymentNode \"Instance A\""), "{dsl}");
}
