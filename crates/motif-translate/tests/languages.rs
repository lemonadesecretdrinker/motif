//! C4 and BPMN round trips through ArchiMate and SysML v2.

use motif_meta::{Registry, TypeRef, Value};
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model};
use motif_translate::{StepKind, Translator};
use std::sync::Arc;

fn registry() -> Arc<Registry> {
    let mut r = Registry::new();
    r.register(motif_core::package()).unwrap();
    r.register(motif_archimate::package()).unwrap();
    r.register(motif_sysml::package()).unwrap();
    r.register(motif_c4::package()).unwrap();
    r.register(motif_bpmn::package()).unwrap();
    Arc::new(r)
}

fn translator(r: &Arc<Registry>) -> Translator {
    Translator::new(
        r.clone(),
        [
            motif_archimate::mapping(),
            motif_sysml::mapping(),
            motif_c4::mapping(),
            motif_bpmn::mapping(),
        ],
    )
}

fn build(r: &Arc<Registry>, actor: &Actor, items: Vec<Concept>) -> Model {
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

/// Translate there and back, checking each step validates and nothing is lost.
fn round_trip(r: &Arc<Registry>, actor: &Actor, original: &Model, via: &str, home: &str) -> Model {
    let tr = translator(r);
    let there = tr.translate(original, actor, via);
    println!("{}", there.report);
    assert_eq!(
        there.report.of_kind("not shown").count(),
        0,
        "{}",
        there.report
    );
    let middle = there.into_model(r.clone(), actor).expect("validates");
    let back = tr.translate(&middle, actor, home);
    println!("{}", back.report);
    let back = back.into_model(r.clone(), actor).expect("validates");
    assert_eq!(
        sorted(original, actor),
        sorted(&back, actor),
        "{home} → {via} → {home}"
    );
    middle
}

fn c4(actor: &Actor, r: &Arc<Registry>) -> Model {
    let t = motif_c4::t;
    let el = |ty: &str, id: &str, name: &str| Concept::element(t(ty), name).with_id(id);
    let rel = |ty: &str, id: &str, s: &str, d: &str| {
        Concept::relationship(t(ty), s.into(), d.into()).with_id(id)
    };
    let tech = |mut c: Concept, v: &str| {
        c.attributes
            .insert("technology".into(), Value::String(v.into()));
        c
    };
    let mut customer = el("Person", "customer", "Customer");
    customer
        .attributes
        .insert("external".into(), Value::Boolean(true));
    let mut submits = rel("Uses", "u1", "customer", "web");
    submits.name = "Submits claims using".into();
    build(
        r,
        actor,
        vec![
            customer,
            el("SoftwareSystem", "claims", "Claims System"),
            tech(el("Container", "web", "Web app"), "React"),
            tech(el("DataStore", "db", "Claims database"), "PostgreSQL"),
            el("MessageQueue", "queue", "Claim events"),
            el("Group", "estate", "Insurer estate"),
            el("DeploymentEnvironment", "live", "Live"),
            el("ContainerInstance", "web-1", "Web app"),
            tech(el("Component", "api", "Claims API"), "Rust"),
            tech(el("DeploymentNode", "aws", "AWS"), "EKS"),
            submits,
            tech(rel("Uses", "u2", "api", "db"), "SQL"),
            rel("Contains", "k1", "claims", "web"),
            rel("Contains", "k2", "claims", "db"),
            rel("Contains", "k3", "web", "api"),
            rel("Deploys", "d1", "aws", "web"),
            rel("Contains", "k4", "claims", "queue"),
            rel("Groups", "g1", "estate", "claims"),
            rel("Groups", "g2", "live", "aws"),
            rel("InstanceOf", "i1", "web-1", "web"),
            rel("Deploys", "d2", "aws", "web-1"),
        ],
    )
}

#[test]
fn c4_round_trips_through_archimate_and_sysml() {
    let r = registry();
    let actor = Actor::person("test");
    let original = c4(&actor, &r);
    let archimate = round_trip(&r, &actor, &original, "archimate", "c4");
    // "Uses" runs consumer to provider; serving runs the other way.
    let u2 = archimate.visible(&actor).find(|c| c.id.0 == "u2").unwrap();
    assert_eq!(u2.ty.local_name(), "ServingRelationship");
    assert_eq!(u2.endpoints.as_ref().unwrap().source.0, "db");
    round_trip(&r, &actor, &original, "sysml", "c4");
    println!("{}", motif_c4::to_dsl(&original, &actor));
}

fn bpmn(actor: &Actor, r: &Arc<Registry>) -> Model {
    let t = motif_bpmn::t;
    let el = |ty: &str, id: &str, name: &str| Concept::element(t(ty), name).with_id(id);
    let rel = |ty: &str, id: &str, s: &str, d: &str| {
        Concept::relationship(t(ty), s.into(), d.into()).with_id(id)
    };
    let attr = |mut c: Concept, k: &str, v: &str| {
        c.attributes.insert(k.into(), Value::String(v.into()));
        c
    };
    build(
        r,
        actor,
        vec![
            el("Participant", "insurer", "Insurer"),
            el("Lane", "handler", "Claims handler"),
            el("Process", "proc", "Handle claim"),
            attr(
                el("StartEvent", "start", "Claim received"),
                "trigger",
                "message",
            ),
            attr(el("Task", "assess", "Assess claim"), "taskType", "user"),
            attr(el("Task", "pay", "Pay claim"), "taskType", "service"),
            el("EndEvent", "end", "Claim closed"),
            el("DataObject", "claim", "Claim"),
            el("DataStore", "ledger", "Payments ledger"),
            rel("Executes", "x1", "insurer", "proc"),
            rel("Contains", "c1", "insurer", "handler"),
            rel("Contains", "c2", "proc", "assess"),
            rel("Contains", "c3", "proc", "pay"),
            rel("LaneMembership", "l1", "handler", "assess"),
            rel("SequenceFlow", "f1", "start", "assess"),
            rel("SequenceFlow", "f2", "assess", "pay"),
            rel("SequenceFlow", "f3", "pay", "end"),
            rel("DataInputAssociation", "i1", "claim", "assess"),
            rel("DataOutputAssociation", "o1", "pay", "ledger"),
        ],
    )
}

#[test]
fn bpmn_round_trips_through_archimate_and_sysml() {
    let r = registry();
    let actor = Actor::person("test");
    let original = bpmn(&actor, &r);
    let archimate = round_trip(&r, &actor, &original, "archimate", "bpmn");
    // A data input is access read the other way round.
    let i1 = archimate.visible(&actor).find(|c| c.id.0 == "i1").unwrap();
    assert_eq!(i1.ty.local_name(), "AccessRelationship");
    assert_eq!(i1.endpoints.as_ref().unwrap().source.0, "assess");
    round_trip(&r, &actor, &original, "sysml", "bpmn");
}

#[test]
fn gateways_become_junctions_and_keep_their_kind() {
    let r = registry();
    let actor = Actor::person("test");
    let t = motif_bpmn::t;
    let gateway = |id: &str, name: &str, kind: &str| {
        let mut g = Concept::element(t("Gateway"), name).with_id(id);
        g.attributes
            .insert("gatewayType".into(), Value::String(kind.into()));
        g
    };
    let flow = |id: &str, s: &str, d: &str| {
        Concept::relationship(t("SequenceFlow"), s.into(), d.into()).with_id(id)
    };
    let m = build(
        &r,
        &actor,
        vec![
            Concept::element(t("Task"), "Check claim").with_id("a"),
            gateway("g1", "Valid?", "exclusive"),
            gateway("g2", "Split", "parallel"),
            Concept::element(t("Task"), "Pay").with_id("b"),
            Concept::element(t("Task"), "Notify").with_id("c"),
            flow("f1", "a", "g1"),
            flow("f2", "g1", "g2"),
            flow("f3", "g2", "b"),
            flow("f4", "g2", "c"),
        ],
    );
    let archimate = round_trip(&r, &actor, &m, "archimate", "bpmn");
    let junction = |id: &str| {
        archimate
            .visible(&actor)
            .find(|c| c.id.0 == id)
            .unwrap()
            .clone()
    };
    // Parallel is an "and" junction; exclusive is the nearest ArchiMate
    // has, "or", with the exact BPMN type kept for the way back.
    assert_eq!(
        junction("g2").attributes["type"],
        Value::String("and".into())
    );
    assert_eq!(
        junction("g1").attributes["type"],
        Value::String("or".into())
    );
    assert!(junction("g1")
        .properties
        .iter()
        .any(|p| p.key == "bpmn:gatewayType" && p.value == "exclusive"));
    assert_eq!(junction("f2").ty.local_name(), "TriggeringRelationship");

    let sysml = round_trip(&r, &actor, &m, "sysml", "bpmn");
    let ty = |id: &str| {
        sysml
            .visible(&actor)
            .find(|c| c.id.0 == id)
            .unwrap()
            .ty
            .local_name()
            .to_string()
    };
    assert_eq!(ty("g1"), "DecisionNode");
    assert_eq!(ty("g2"), "ForkNode");
}

#[test]
fn c4_to_bpmn_shows_what_has_no_home() {
    let r = registry();
    let actor = Actor::person("test");
    let out = translator(&r).translate(&c4(&actor, &r), &actor, "bpmn");
    println!("{}", out.report);
    let person = out.concepts.iter().find(|c| c.id.0 == "customer").unwrap();
    assert_eq!(person.ty, TypeRef::new("bpmn", "Lane"));
    // Systems and containers become pools; deployment nodes have no BPMN home.
    assert!(out
        .report
        .steps
        .iter()
        .any(|s| s.id.0 == "aws" && matches!(s.kind, StepKind::NotShown { .. })));
}

#[test]
fn nested_archimate_components_become_systems_containers_and_components() {
    let r = registry();
    let actor = Actor::person("test");
    let a = motif_archimate::t;
    let el = |id: &str| Concept::element(a("ApplicationComponent"), id).with_id(id);
    let nest = |id: &str, s: &str, d: &str| {
        Concept::relationship(a("CompositionRelationship"), s.into(), d.into()).with_id(id)
    };
    let m = build(
        &r,
        &actor,
        vec![
            el("claims"),
            el("web"),
            el("form"),
            el("billing"),
            nest("n1", "claims", "web"),
            nest("n2", "web", "form"),
        ],
    );
    let tr = translator(&r);
    let out = tr.translate(&m, &actor, "c4");
    println!("{}", out.report);
    let c4 = out.into_model(r.clone(), &actor).expect("validates");
    let ty = |id: &str| {
        c4.visible(&actor)
            .find(|c| c.id.0 == id)
            .unwrap()
            .ty
            .local_name()
            .to_string()
    };
    assert_eq!(ty("claims"), "SoftwareSystem");
    assert_eq!(ty("billing"), "SoftwareSystem");
    assert_eq!(ty("web"), "Container");
    assert_eq!(ty("form"), "Component");
    // And back: the grain is kept, so ArchiMate gets the same model.
    let back = tr
        .translate(&c4, &actor, "archimate")
        .into_model(r.clone(), &actor)
        .unwrap();
    assert_eq!(sorted(&m, &actor), sorted(&back, &actor));
}

#[test]
fn c4_views_fill_from_a_translated_archimate_model() {
    let r = registry();
    let actor = Actor::person("test");
    let a = motif_archimate::t;
    let m = build(
        &r,
        &actor,
        vec![
            Concept::element(a("BusinessRole"), "Claimant").with_id("claimant"),
            Concept::element(a("ApplicationComponent"), "Claims").with_id("claims"),
            Concept::element(a("ApplicationComponent"), "Web").with_id("web"),
            Concept::relationship(a("CompositionRelationship"), "claims".into(), "web".into())
                .with_id("n1"),
            Concept::relationship(a("ServingRelationship"), "web".into(), "claimant".into())
                .with_id("s1"),
        ],
    );
    let c4 = translator(&r)
        .translate(&m, &actor, "c4")
        .into_model(r.clone(), &actor)
        .unwrap();
    let vp = r.viewpoint("c4", "container").unwrap();
    let f = motif_model::fill::fill(&c4, &actor, vp, Some(&"claims".into())).unwrap();
    assert_eq!(f.inside, vec!["web".into()]);
    assert_eq!(f.outside, vec!["claimant".into()]);
}
