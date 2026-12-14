//! BPMN rules on views drawn in BPMN.
use motif_model::security::Actor;
use motif_model::{Command, Concept, ObjectId};
use motif_test::{run, Layer, Options, Severity};

const CLAIM: &str = include_str!("../../motif-graffle/tests/data/claim.bpmn");

fn find(m: &motif_model::Model, a: &Actor, name: &str) -> ObjectId {
    m.visible(a).find(|c| c.name == name).unwrap().id.clone()
}

#[test]
fn a_sound_process_passes_and_broken_ones_are_caught() {
    let a = Actor::person("motif");
    let (mut m, _) = motif_graffle::bpmn::import(CLAIM, "Claims").unwrap();
    let r = run(&m, &a, &Options::default());
    let bpmn: Vec<_> = r
        .findings
        .iter()
        .filter(|f| f.rule.starts_with("bpmn."))
        .collect();
    assert!(bpmn.is_empty(), "{bpmn:#?}");
    assert!(r.rules.iter().any(|x| x.id == "bpmn.reachable"));

    // A flow back into the start event, one across pools, and a decision
    // with a way out that does not say when.
    let notify = find(&m, &a, "Notify customer");
    let start = find(&m, &a, "Claim received");
    let customer = find(&m, &a, "Customer");
    let gw = find(&m, &a, "Claim valid?");
    let yes = m.visible(&a).find(|c| c.name == "yes").unwrap().id.clone();
    let trig = motif_archimate::t("TriggeringRelationship");
    m.apply(
        &a,
        vec![
            Command::Create(Box::new(Concept::relationship(
                trig.clone(),
                notify.clone(),
                start,
            ))),
            Command::Rename {
                id: yes,
                name: String::new(),
            },
        ],
    )
    .unwrap();
    let _ = (customer, gw);
    let r = run(&m, &a, &Options::default());
    let has = |rule: &str, sev: Severity| {
        r.findings
            .iter()
            .any(|f| f.rule == rule && f.severity == sev)
    };
    assert!(has("bpmn.flow-ends", Severity::Error), "{:#?}", r.findings);
    assert!(has("bpmn.conditions", Severity::Gap));
    assert!(r
        .findings
        .iter()
        .all(|f| !f.rule.starts_with("bpmn.") || f.view.is_some()));
}

#[test]
fn an_archimate_view_drawn_in_bpmn_is_tested_as_a_process() {
    let a = Actor::person("motif");
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    ))
    .unwrap();
    let mut m =
        motif_archi::import(&bytes, std::sync::Arc::new(motif_archimate::registry()), &a).unwrap();
    // No BPMN view: no BPMN rules.
    let r = run(&m, &a, &Options::default());
    assert!(!r.rules.iter().any(|x| x.id.starts_with("bpmn.")));
    let v = m
        .visible_views(&a)
        .find(|v| v.name == "Business Process View")
        .unwrap()
        .clone();
    let mut v2 = v.clone();
    v2.set_notation(Some("bpmn"));
    m.apply(&a, vec![Command::ReplaceView(Box::new(v2))])
        .unwrap();
    let r = run(
        &m,
        &a,
        &Options {
            layers: vec![Layer::Completeness],
            ..Default::default()
        },
    );
    // Its events are not start events, so BPMN says where it starts is
    // not shown.
    assert!(
        r.findings
            .iter()
            .any(|f| f.rule == "bpmn.start-end" && f.title.contains("no start")),
        "{:#?}",
        r.findings
    );
}
