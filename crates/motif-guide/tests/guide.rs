use motif_guide::checks::{fix_commands, CardKind};
use motif_guide::design::{self, Design};
use motif_guide::{catalogue, checks, document, sample::sample, scope_pack, Status};
use motif_model::security::Actor;
use motif_model::Model;
use std::sync::Arc;

fn actor() -> Actor {
    Actor::person("test")
}

fn model() -> Model {
    sample(Arc::new(motif_archimate::registry()), &actor()).expect("sample builds")
}

#[test]
fn catalogue_has_every_scope_and_the_hld_works() {
    let c = catalogue();
    assert_eq!(c.scopes.len(), 25);
    assert_eq!(c.families.len(), 3);
    for s in &c.scopes {
        assert!(c.families.iter().any(|f| f.id == s.family), "{}", s.id);
    }
    assert!(scope_pack("hld").is_some());
}

#[test]
fn triggers_set_depth_and_the_sections_owed() {
    let hld = scope_pack("hld").unwrap();
    let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(hld.depth_for(["exp"]), 1);
    assert_eq!(hld.depth_for(["data", "cust"]), 2);
    assert_eq!(hld.depth_for(["harm"]), 4);
    let plan = hld.plan(2, &t(&["data"]));
    let owed: Vec<&str> = plan
        .iter()
        .filter(|p| p.owed())
        .map(|p| p.def.id.as_str())
        .collect();
    assert_eq!(
        owed,
        [
            "purpose",
            "stakeholders",
            "goals",
            "requirements",
            "roles",
            "logical",
            "decisions"
        ]
    );
    let plan = hld.plan(4, &t(&["harm", "part"]));
    let numbers: Vec<_> = plan
        .iter()
        .filter_map(|p| p.number.map(|n| (p.def.id.as_str(), n)))
        .collect();
    assert!(numbers.contains(&("collaboration", 8)));
    assert!(numbers.contains(&("safety", 9)));
    assert!(!plan.iter().any(|p| p.def.id == "physical" && p.owed()));
}

#[test]
fn sample_design_reads_back_from_the_model() {
    let m = model();
    let a = actor();
    let d = Design::read(&m).expect("a design");
    assert_eq!(d.scope, "hld");
    assert_eq!(d.depth, 2);
    let hld = scope_pack("hld").unwrap();
    let secs = design::sections(&m, &a, &hld, &d);
    assert!(secs
        .iter()
        .filter(|s| s.plan.owed())
        .all(|s| s.view.is_some()));
    let (done, all) = design::progress(&secs);
    assert!(done > 0 && done < all, "{done} of {all}");
    let purpose = secs.iter().find(|s| s.plan.def.id == "purpose").unwrap();
    let chips = motif_guide::prose::pieces(purpose.prose(), &purpose.elements);
    let chip_count = chips
        .iter()
        .filter(|p| matches!(p, motif_guide::prose::Piece::Chip { .. }))
        .count();
    assert_eq!(chip_count, 3);
}

#[test]
fn partner_finds_each_kind_of_problem_and_fixes_one() {
    let mut m = model();
    let a = actor();
    let hld = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    let cards = checks(&m, &a, &hld, &d, false);
    let titles: Vec<&str> = cards.iter().map(|c| c.title.as_str()).collect();
    assert!(
        titles
            .iter()
            .any(|t| t.contains("nothing answers \"Fraud losses stay predictable\"")),
        "{titles:#?}"
    );
    assert!(
        titles
            .iter()
            .any(|t| t.starts_with("Only the Finance director")),
        "{titles:#?}"
    );
    assert!(
        titles
            .iter()
            .any(|t| *t == "R3 is a Must with no way to check it"),
        "{titles:#?}"
    );
    assert!(
        titles
            .iter()
            .any(|t| *t == "Score fraud risk: nobody answers for it"),
        "{titles:#?}"
    );
    assert!(cards.iter().any(|c| c.kind == CardKind::Guard));

    let raci = cards
        .iter()
        .find(|c| c.title == "Score fraud risk: nobody answers for it")
        .unwrap();
    assert_eq!(raci.actions[0].label, "Make Fraud analyst accountable");
    let cmds = fix_commands(&m, &a, &raci.actions[0].fix);
    m.apply(&a, cmds).unwrap();
    let verify = cards.iter().find(|c| c.title.starts_with("R3 ")).unwrap();
    let cmds = fix_commands(&m, &a, &verify.actions[0].fix);
    m.apply(&a, cmds).unwrap();
    let after = checks(&m, &a, &hld, &d, false);
    assert!(!after.iter().any(|c| c.title.contains("Score fraud risk")));
    assert!(!after.iter().any(|c| c.title.starts_with("R3 ")));
    assert_eq!(after.len(), cards.len() - 2);
}

#[test]
fn publish_renders_tailoring_tables_and_what_is_open() {
    let m = model();
    let a = actor();
    let hld = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    let doc = document(&m, &a, &hld, &d, Some("a41f9c2"));
    let md = doc.to_markdown();
    assert!(md.starts_with("# ArchiSurance online claims: High-Level Design"));
    assert!(md.contains("| Version | 0.3 draft |"));
    assert!(md.contains("Not included: Collaboration statement (no partner organisation)"));
    assert!(md.contains("| Keep fraud losses low | Fraud losses as a share of payouts | 1.4% | Open | Finance director |"));
    assert!(md.contains("| Score fraud risk | Fraud analyst (R), Claims handler (I) |"));
    assert!(md.contains("## Still open ("));
    assert!(md.contains("- Keep fraud losses low (Goal) is placeholder"));
}

#[test]
fn design_survives_a_round_trip_through_archi() {
    let m = model();
    let a = actor();
    let bytes = motif_archi::export(&m, &a).expect("exports");
    let back = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &a).unwrap();
    let d = Design::read(&back).expect("design kept");
    assert_eq!(d, Design::read(&m).unwrap());
    let hld = scope_pack("hld").unwrap();
    let before = document(&m, &a, &hld, &d, None).to_markdown();
    let after = document(&back, &a, &hld, &d, None).to_markdown();
    assert_eq!(before, after);
    let g3 = back
        .visible(&a)
        .find(|c| c.name == "Keep fraud losses low")
        .unwrap();
    assert_eq!(Status::of(g3), Status::Placeholder);
}

#[test]
fn starting_twice_keeps_existing_sections() {
    let m = model();
    let a = actor();
    let hld = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    let again = design::start(&m, &a, &hld, "", &d.brief, &d.triggers);
    assert_eq!(again.len(), 1, "only the meta update");
    // Ticking "another organisation" now owes the collaboration statement.
    let mut t = d.triggers.clone();
    t.push("part".into());
    let more = design::start(&m, &a, &hld, "", &d.brief, &t);
    assert_eq!(more.len(), 2);
}
