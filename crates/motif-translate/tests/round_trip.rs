use motif_meta::{Registry, Value};
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, Property};
use motif_translate::{StepKind, Translator};
use std::sync::Arc;

fn registry() -> Arc<Registry> {
    let mut r = Registry::new();
    r.register(motif_core::package()).unwrap();
    r.register(motif_archimate::package()).unwrap();
    r.register(motif_sysml::package()).unwrap();
    Arc::new(r)
}

fn translator(r: &Arc<Registry>) -> Translator {
    Translator::new(
        r.clone(),
        [motif_archimate::mapping(), motif_sysml::mapping()],
    )
}

fn a(n: &str) -> motif_meta::TypeRef {
    motif_archimate::t(n)
}
fn s(n: &str) -> motif_meta::TypeRef {
    motif_sysml::t(n)
}

/// A small claims-handling model that touches every ArchiMate layer.
pub fn claims(r: &Arc<Registry>, actor: &Actor) -> Model {
    let el = |ty: &str, id: &str, name: &str| Concept::element(a(ty), name).with_id(id);
    let rel = |ty: &str, id: &str, s: &str, t: &str| {
        Concept::relationship(a(ty), s.into(), t.into()).with_id(id)
    };
    let mut access = rel("AccessRelationship", "r4", "handle", "claim");
    access
        .attributes
        .insert("accessType".into(), Value::String("write".into()));
    let mut influence = rel("InfluenceRelationship", "r9", "settle", "faster");
    influence
        .attributes
        .insert("strength".into(), Value::String("++".into()));
    let mut junction = el("Junction", "j", "");
    junction
        .attributes
        .insert("type".into(), Value::String("or".into()));
    let mut customer = el("BusinessActor", "customer", "Customer");
    customer.documentation = "Anyone holding a policy".into();
    customer.properties.push(Property {
        key: "owner".into(),
        value: "Claims ops".into(),
    });
    let items = vec![
        customer,
        junction,
        el("BusinessRole", "claimant", "Claimant"),
        el("BusinessProcess", "handle", "Handle claim"),
        el("BusinessObject", "claim", "Claim"),
        el("Contract", "policy", "Motor policy"),
        el("BusinessService", "claims-svc", "Claims handling"),
        el("ApplicationComponent", "system", "Claims System"),
        el("ApplicationService", "register", "Claim registration"),
        el("ApplicationInterface", "api", "Claims API"),
        el("Node", "server", "Claims server"),
        el("Requirement", "settle", "Settle within 5 days"),
        el("Goal", "faster", "Faster claims"),
        el("Capability", "cap", "Claims management"),
        el("BusinessProcess", "settle-step", "Settle claim"),
        rel("AssignmentRelationship", "r1", "customer", "claimant"),
        rel("AssignmentRelationship", "r2", "claimant", "handle"),
        rel("RealizationRelationship", "r3", "handle", "claims-svc"),
        access,
        rel("ServingRelationship", "r5", "register", "handle"),
        rel("RealizationRelationship", "r6", "system", "register"),
        rel("ServingRelationship", "r7", "server", "system"),
        rel("RealizationRelationship", "r8", "handle", "settle"),
        influence,
        rel("CompositionRelationship", "r10", "system", "api"),
        rel("FlowRelationship", "r11", "register", "claims-svc"),
        rel("RealizationRelationship", "r12", "handle", "cap"),
        rel("TriggeringRelationship", "r13", "handle", "j"),
        rel("TriggeringRelationship", "r14", "j", "settle-step"),
    ];
    let mut m = Model::new(r.clone());
    m.apply(
        actor,
        items
            .into_iter()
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
fn archimate_to_sysml_and_back_is_lossless() {
    let r = registry();
    let actor = Actor::person("test");
    let tr = translator(&r);
    let original = claims(&r, &actor);

    let there = tr.translate(&original, &actor, "sysml");
    println!("{}", there.report);
    assert_eq!(
        there.report.of_kind("not shown").count(),
        0,
        "{}",
        there.report
    );
    let sysml = there
        .into_model(r.clone(), &actor)
        .expect("SysML model validates");
    assert!(sysml.visible(&actor).all(|c| c.ty.package() == "sysml"));

    // The access type has no home in SysML: it rides along as residue.
    let dep = sysml.visible(&actor).find(|c| c.id.0 == "r4").unwrap();
    assert!(dep
        .properties
        .iter()
        .any(|p| p.key == "archimate:accessType" && p.value == "write"));

    let back = tr.translate(&sysml, &actor, "archimate");
    println!("{}", back.report);
    let back = back
        .into_model(r.clone(), &actor)
        .expect("ArchiMate model validates");
    assert_eq!(sorted(&original, &actor), sorted(&back, &actor));
}

#[test]
fn layer_hints_decide_sysml_parts() {
    let r = registry();
    let actor = Actor::person("test");
    let part = |id: &str, name: &str, layer: Option<&str>| {
        let mut c = Concept::element(s("PartUsage"), name).with_id(id);
        if let Some(l) = layer {
            c.properties.push(Property {
                key: motif_sysml::LAYER_KEY.into(),
                value: l.into(),
            });
        }
        c
    };
    let items = vec![
        part("app", "Claims System", Some("software")),
        part("srv", "Claims server", Some("platform")),
        part("team", "Claims team", Some("organisation")),
        part("thing", "Mystery box", None),
        Concept::element(s("ActionUsage"), "register claim").with_id("act"),
        Concept::relationship(s("Perform"), "app".into(), "act".into()).with_id("p1"),
    ];
    let mut m = Model::new(r.clone());
    m.apply(
        &actor,
        items
            .into_iter()
            .map(|c| Command::Create(Box::new(c)))
            .collect(),
    )
    .unwrap();

    let t = translator(&r).translate(&m, &actor, "archimate");
    println!("{}", t.report);
    let ty = |id: &str| {
        t.concepts
            .iter()
            .find(|c| c.id.0 == id)
            .unwrap()
            .ty
            .local_name()
            .to_string()
    };
    assert_eq!(ty("app"), "ApplicationComponent");
    assert_eq!(ty("srv"), "Node");
    assert_eq!(ty("team"), "BusinessActor");
    assert_eq!(ty("p1"), "AssignmentRelationship");

    let mystery = t.report.steps.iter().find(|s| s.id.0 == "thing").unwrap();
    match &mystery.kind {
        StepKind::NeedsHint { default, options } => {
            assert_eq!(default, "Component");
            assert!(
                options
                    .iter()
                    .any(|o| o.starts_with("sysml:layer = hardware")),
                "{options:?}"
            );
        }
        k => panic!("expected a hint request, got {k:?}"),
    }
    t.into_model(r, &actor).expect("ArchiMate model validates");
}

#[test]
fn archimate_lifts_to_the_core() {
    let r = registry();
    let actor = Actor::person("test");
    let original = claims(&r, &actor);
    let t = translator(&r).translate(&original, &actor, "core");
    println!("{}", t.report);
    let sys = t.concepts.iter().find(|c| c.id.0 == "system").unwrap();
    assert_eq!(sys.ty, motif_core::t("Component"));
    assert!(sys
        .properties
        .iter()
        .any(|p| p.key == motif_core::LEVEL_KEY && p.value == "logical"));
}

#[test]
fn the_technology_domain_axis_survives_every_language() {
    let r = registry();
    let actor = Actor::person("test");
    let tr = translator(&r);
    let mut original = claims(&r, &actor);
    let server = original
        .visible(&actor)
        .find(|c| c.id.0 == "server")
        .unwrap()
        .clone();
    let mut properties = server.properties.clone();
    properties.push(Property {
        key: motif_core::DOMAIN_KEY.into(),
        value: "vmw".into(),
    });
    original
        .apply(
            &actor,
            vec![Command::SetProperties {
                id: server.id.clone(),
                properties,
            }],
        )
        .unwrap();
    for lang in ["sysml", "core"] {
        let t = tr.translate(&original, &actor, lang);
        let s = t.concepts.iter().find(|c| c.id.0 == "server").unwrap();
        assert!(
            s.properties
                .iter()
                .any(|p| p.key == motif_core::DOMAIN_KEY && p.value == "vmw"),
            "{lang}"
        );
    }
}
