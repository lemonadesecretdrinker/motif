//! Translate a small ArchiMate model to SysML v2, print the report and the
//! SysML text, then translate it back and check nothing was lost.
//!
//!     cargo run -p motif-translate --example claims

use motif_meta::{Registry, Value};
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model};
use motif_translate::Translator;
use std::sync::Arc;

fn main() {
    let mut r = Registry::new();
    r.register(motif_core::package()).unwrap();
    r.register(motif_archimate::package()).unwrap();
    r.register(motif_sysml::package()).unwrap();
    let r = Arc::new(r);
    let actor = Actor::person("example");

    let a = motif_archimate::t;
    let el = |ty: &str, id: &str, name: &str| Concept::element(a(ty), name).with_id(id);
    let rel = |ty: &str, id: &str, s: &str, t: &str| {
        Concept::relationship(a(ty), s.into(), t.into()).with_id(id)
    };
    let mut access = rel("AccessRelationship", "r3", "handle", "claim");
    access
        .attributes
        .insert("accessType".into(), Value::String("write".into()));
    let items = vec![
        el("BusinessRole", "claimant", "Claimant"),
        el("BusinessProcess", "handle", "Handle claim"),
        el("BusinessObject", "claim", "Claim"),
        el("ApplicationComponent", "system", "Claims System"),
        el("ApplicationInterface", "api", "Claims API"),
        el("ApplicationService", "register", "Claim registration"),
        el("Node", "server", "Claims server"),
        el("Goal", "faster", "Faster claims"),
        rel("AssignmentRelationship", "r1", "claimant", "handle"),
        rel("ServingRelationship", "r2", "register", "handle"),
        access,
        rel("CompositionRelationship", "r4", "system", "api"),
        rel("RealizationRelationship", "r5", "system", "register"),
        rel("ServingRelationship", "r6", "server", "system"),
    ];
    let mut model = Model::new(r.clone());
    model
        .apply(
            &actor,
            items
                .into_iter()
                .map(|c| Command::Create(Box::new(c)))
                .collect(),
        )
        .unwrap();

    let tr = Translator::new(
        r.clone(),
        [motif_archimate::mapping(), motif_sysml::mapping()],
    );
    let there = tr.translate(&model, &actor, "sysml");
    println!("{}", there.report);
    let sysml = there.into_model(r.clone(), &actor).unwrap();
    println!("{}", motif_sysml::to_text(&sysml, &actor));

    let back = tr.translate(&sysml, &actor, "archimate");
    println!("{}", back.report);
    let back = back.into_model(r, &actor).unwrap();
    let sorted = |m: &Model| {
        let mut v: Vec<Concept> = m.visible(&actor).cloned().collect();
        v.sort_by(|x, y| x.id.0.cmp(&y.id.0));
        v
    };
    println!("round trip lossless: {}", sorted(&model) == sorted(&back));
}
