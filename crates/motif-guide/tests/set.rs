//! The design set: one design about a whole system, many outputs.

use motif_guide::design::{self, Design};
use motif_guide::pack::scope_pack;
use motif_guide::set::{self, State};
use motif_model::security::Actor;
use std::sync::Arc;

fn actor() -> Actor {
    Actor::person("test")
}

#[test]
fn the_sample_owes_a_set_of_outputs_from_one_model() {
    let a = actor();
    let m = motif_guide::sample::sample(Arc::new(motif_archimate::registry()), &a).unwrap();
    let d = Design::read(&m).unwrap();
    let keys: Vec<&str> = d.outputs.iter().map(|o| o.key.as_str()).collect();
    assert_eq!(keys, ["hld", "soap", "tom", "lld", "lld.fraud-scoring"]);
    assert_eq!(d.active, "hld");

    let rows = set::plan(&m, &a, &d);
    let state = |pack: &str| rows.iter().find(|r| r.pack == pack).unwrap().state.clone();
    assert_eq!(state("hld"), State::Working);
    assert_eq!(state("dd"), State::NotOwed("from D3".into()));
    // M13 Service design is selected and the design is D2: owed, not started.
    assert_eq!(state("sdp"), State::Owed);
    let fraud = rows
        .iter()
        .find(|r| {
            r.output
                .as_ref()
                .is_some_and(|o| o.key == "lld.fraud-scoring")
        })
        .unwrap();
    assert_eq!(fraud.part.as_deref(), Some("Fraud scoring"));
    let tailoring = set::tailoring(&rows);
    assert!(tailoring
        .iter()
        .any(|t| t.starts_with("Detailed Design: not owed, from D3")));
    assert!(tailoring
        .iter()
        .any(|t| t.contains("Low-Level Design for Fraud scoring: added: a partner team builds")));

    // The system and its parts.
    let sys = set::system_of(&m, &a, &d).unwrap();
    let parts: Vec<(usize, &str)> = set::parts(&m, &a, &sys.id)
        .into_iter()
        .map(|(n, c)| (n, c.name.as_str()))
        .collect();
    assert_eq!(
        parts,
        [
            (1, "Claim intake"),
            (1, "Fraud scoring"),
            (2, "Fraud rules"),
            (2, "Risk model"),
            (1, "Notifications")
        ]
    );

    // The system LLD reads what the HLA placed, plus the products.
    let lld = scope_pack("lld").unwrap();
    let on = d.on("lld");
    let secs = design::sections(&m, &a, &lld, &on);
    let names = |id: &str| -> Vec<String> {
        secs.iter()
            .find(|s| s.plan.def.id == id)
            .unwrap()
            .elements
            .iter()
            .map(|c| c.name.clone())
            .collect()
    };
    assert!(names("software").contains(&"Claim intake".to_string()));
    assert!(names("platform").contains(&"PostgreSQL 16".to_string()));
    assert_eq!(secs[0].key, "lld/realise");
    // M9 AI is not selected: the AI section is struck out with the reason.
    let ai = secs.iter().find(|s| s.plan.def.id == "ai").unwrap();
    assert!(!ai.plan.owed());
    // The words written for the LLD are on its own view.
    let realise = &secs[0];
    assert!(realise.item_words("2.3").starts_with("RR-01"));

    // The part's LLD is fed only what belongs to Fraud scoring.
    let part = d.on("lld.fraud-scoring");
    let psecs = design::sections(&m, &a, &lld, &part);
    let sw: Vec<&str> = psecs
        .iter()
        .find(|s| s.plan.def.id == "software")
        .unwrap()
        .elements
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert!(
        sw.contains(&"Fraud scoring") && sw.contains(&"Risk model"),
        "{sw:?}"
    );
    assert!(!sw.contains(&"Claim intake"));
    assert!(psecs[0].item_words("2.1").contains("Fraud rules"));
    // The HLA is unchanged by the other outputs: its sections keep plain keys.
    let hld = scope_pack("hld").unwrap();
    let h = design::sections(&m, &a, &hld, &d);
    assert_eq!(h[0].key, "method");
    assert!(h[0].view.is_some());
}

#[test]
fn tars_rule_picks_the_documents() {
    let docs = &set::data().documents;
    let owed = |depth: u8, mods: &[&str]| -> Vec<&str> {
        let mods: Vec<String> = mods.iter().map(|s| s.to_string()).collect();
        docs.iter()
            .filter(|k| set::rule(k, depth, &mods).owed)
            .map(|k| k.letter.as_str())
            .collect()
    };
    assert_eq!(owed(1, &["M7"]), ["A"]);
    assert_eq!(owed(2, &["M1", "M7"]), ["A", "B"]);
    assert_eq!(
        owed(4, &["M1", "M7", "M13", "M17"]),
        ["A", "B", "C", "H", "D"]
    );
    // Business analysis alone owes no system documents.
    assert_eq!(owed(2, &["M7", "M14"]), ["E"]);
    assert_eq!(owed(2, &["M7", "M15", "M1"]), ["F", "A", "B"]);
}

#[test]
fn striking_and_adding_outputs() {
    let a = actor();
    let mut m = motif_guide::sample::sample(Arc::new(motif_archimate::registry()), &a).unwrap();
    let d = Design::read(&m).unwrap();
    m.apply(
        &a,
        vec![set::strike_output(
            &m,
            &d,
            "soap",
            "Strategy agreed elsewhere",
        )],
    )
    .unwrap();
    let d = Design::read(&m).unwrap();
    assert_eq!(
        d.outputs[1].struck.as_deref(),
        Some("Strategy agreed elsewhere")
    );
    // Putting it back keeps everything.
    let back = set::add_output(&m, &a, &d, "soap", None, None);
    m.apply(&a, back).unwrap();
    assert!(Design::read(&m).unwrap().outputs[1].struck.is_none());
    // A Detailed Design has no pack yet: it is listed, not workable.
    let rows = set::plan(&m, &a, &Design::read(&m).unwrap());
    assert!(!rows.iter().find(|r| r.pack == "dd").unwrap().workable);
}
