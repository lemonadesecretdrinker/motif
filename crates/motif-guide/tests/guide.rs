use motif_guide::checks::{fix_commands, CardKind};
use motif_guide::design::{self, Design};
use motif_guide::{catalogue, checks, document, sample::sample, scope_pack, Status};
use motif_model::security::Actor;
use motif_model::{Command, Model};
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
    assert_eq!(c.scopes.len(), 40);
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
            "method",
            "context",
            "concept",
            "logical",
            "security",
            "data",
            "migration",
            "raid",
            "trace"
        ]
    );
    // Template A's numbers stay put whatever is owed.
    let plan = hld.plan(1, &t(&["exp"]));
    let numbers: Vec<_> = plan
        .iter()
        .filter_map(|p| p.number.map(|n| (p.def.id.as_str(), n)))
        .collect();
    assert_eq!(
        numbers,
        [
            ("method", 2),
            ("context", 3),
            ("concept", 4),
            ("logical", 5),
            ("security", 6),
            ("trace", 10)
        ]
    );
    // Ticking "another organisation" owes the collaboration statement, 2.5.
    let method = hld.section("method").unwrap();
    let c = method.items.iter().find(|i| i.reference == "2.5").unwrap();
    assert!(!c.owed(2, &t(&["data"])));
    assert!(c.owed(2, &t(&["part"])));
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
    let purpose = secs.iter().find(|s| s.plan.def.id == "method").unwrap();
    let chips = motif_guide::prose::pieces(purpose.prose(), &purpose.elements);
    let chip_count = chips
        .iter()
        .filter(|p| matches!(p, motif_guide::prose::Piece::Chip { .. }))
        .count();
    assert_eq!(chip_count, 2);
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
        titles.contains(&"R3 is a Must with no way to check it"),
        "{titles:#?}"
    );
    assert!(
        titles.contains(&"Score fraud risk: nobody answers for it"),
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
    assert!(md.starts_with("# ArchiSurance online claims: High-Level Architecture"));
    assert!(md.contains("| Version | 0.3 draft |"));
    assert!(
        md.contains("Items left out: 2.5 Collaboration statement (its triggers are not ticked)")
    );
    assert!(md.contains("## 5. Logical architecture"));
    assert!(md.contains("### 5.6 Quality attribute requirements"));
    assert!(md.contains("| Keep fraud losses low | Fraud losses as a share of payouts | 1.4% | Open | Finance director |"));
    assert!(md.contains("| Score fraud risk | Fraud analyst (R), Claims handler (I) |"));
    assert!(md.contains("## Still open ("));
    assert!(md.contains("- Keep fraud losses low (Goal) is placeholder"));
    // Each section's model view is drawn in the document.
    let figures: Vec<&str> = doc
        .blocks
        .iter()
        .filter_map(|b| match b {
            motif_guide::publish::Block::Figure { caption, .. } => Some(caption.as_str()),
            _ => None,
        })
        .collect();
    assert!(figures.len() >= 3, "{figures:?}");
    assert!(figures[0].starts_with("Figure 1. "));
    assert!(md.contains("![Figure 1. "));
    assert!(md.contains("](figures/figure-1.svg)"));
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
    // Ticking "another organisation" owes the collaboration statement,
    // 2.5, in the section that is already there.
    let mut t = d.triggers.clone();
    t.push("part".into());
    let more = design::start(&m, &a, &hld, "", &d.brief, &t);
    assert_eq!(more.len(), 1);
}

#[test]
fn surfaces_read_and_change_the_model() {
    use motif_guide::surface;
    let mut m = model();
    let a = actor();
    let hld = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    let secs = design::sections(&m, &a, &hld, &d);
    let logical = secs.iter().find(|s| s.plan.def.id == "logical").unwrap();
    let item = |r: &str| *logical.items.iter().find(|i| i.reference == r).unwrap();
    let reqs = logical.sub(item("5.6"));
    let cols = surface::moscow(&reqs);
    let names = |i: usize| cols[i].iter().map(|r| r.name.as_str()).collect::<Vec<_>>();
    assert_eq!(names(0), ["R1", "R2", "R3"]);
    assert_eq!(names(3), ["R6"]);
    assert_eq!(cols[2][0].verify.as_deref(), Some("Demonstration"));

    let roles = logical.sub(item("5.2"));
    let grid = surface::raci(&m, &roles);
    assert_eq!(grid.roles.len(), 4);
    let score = grid
        .rows
        .iter()
        .find(|r| r.name == "Score fraud risk")
        .unwrap();
    assert_eq!(score.problem.as_deref(), Some("Nobody answers for it"));
    let fraud = grid
        .roles
        .iter()
        .position(|(_, n)| n == "Fraud analyst")
        .unwrap();
    assert_eq!(score.cells[fraud].as_deref(), Some("R"));
    let finance = grid.roles[3].0.clone();
    let score_id = score.id.clone();
    let view = roles.view.unwrap().clone();
    let context = secs.iter().find(|s| s.plan.def.id == "context").unwrap();
    let a32 = *context.items.iter().find(|i| i.reference == "3.2").unwrap();
    assert_eq!(surface::goals(&context.sub(a32)).len(), 3);

    // Moving R3 to Should, and checking R5 by test instead.
    let r3 = m.visible(&a).find(|c| c.name == "R3").unwrap().clone();
    let r5 = m.visible(&a).find(|c| c.name == "R5").unwrap().clone();
    m.apply(
        &a,
        vec![surface::set_priority(&r3, 1), surface::next_verify(&r5)],
    )
    .unwrap();
    // Finance: blank -> R (a new assignment, drawn on the view) -> A.
    let cmds = surface::cycle_raci(&m, &a, &view, &finance, &score_id);
    assert!(cmds.iter().any(|c| matches!(c, Command::ReplaceView(_))));
    m.apply(&a, cmds).unwrap();
    let view = m.view(&a, &view.id).unwrap().clone();
    let cmds = surface::cycle_raci(&m, &a, &view, &finance, &score_id);
    m.apply(&a, cmds).unwrap();

    let secs = design::sections(&m, &a, &hld, &d);
    let logical = secs.iter().find(|s| s.plan.def.id == "logical").unwrap();
    let item = |r: &str| *logical.items.iter().find(|i| i.reference == r).unwrap();
    let cols = surface::moscow(&logical.sub(item("5.6")));
    assert!(cols[1].iter().any(|r| r.name == "R3"));
    assert_eq!(
        cols[2].iter().find(|r| r.name == "R5").unwrap().verify,
        None
    );
    let grid = surface::raci(&m, &logical.sub(item("5.2")));
    let score = grid
        .rows
        .iter()
        .find(|r| r.name == "Score fraud risk")
        .unwrap();
    assert_eq!(score.cells[3].as_deref(), Some("A"));
    assert_eq!(score.problem, None);
    let view_id = view.id.clone();
    // C, I, then blank removes the assignment.
    for _ in 0..3 {
        let view = m.view(&a, &view_id).unwrap().clone();
        let cmds = surface::cycle_raci(&m, &a, &view, &finance, &score_id);
        m.apply(&a, cmds).unwrap();
    }
    let secs = design::sections(&m, &a, &hld, &d);
    let logical = secs.iter().find(|s| s.plan.def.id == "logical").unwrap();
    let a52 = *logical.items.iter().find(|i| i.reference == "5.2").unwrap();
    let grid = surface::raci(&m, &logical.sub(a52));
    let score = grid
        .rows
        .iter()
        .find(|r| r.name == "Score fraud risk")
        .unwrap();
    assert_eq!(score.cells[3], None);
}

mod partner {
    use super::*;
    use motif_ai::{AiError, ChatProvider, ChatRequest, ChatResponse, Hosting, Part, StopReason};
    use motif_guide::partner::{self, INTENT_TOOL};
    use std::sync::Mutex;

    /// A provider that answers with what it is given and keeps the request.
    struct Canned {
        reply: Vec<Part>,
        seen: Mutex<Option<ChatRequest>>,
    }

    impl ChatProvider for Canned {
        fn id(&self) -> &str {
            "canned"
        }
        fn hosting(&self) -> Hosting {
            Hosting::OnPremises
        }
        fn send(&self, request: &ChatRequest) -> Result<ChatResponse, AiError> {
            *self.seen.lock().unwrap() = Some(request.clone());
            Ok(ChatResponse {
                content: self.reply.clone(),
                stop: StopReason::EndTurn,
                model: "canned".into(),
            })
        }
    }

    #[test]
    fn rules_read_a_description_without_a_provider() {
        let c = catalogue();
        let i = partner::guess_intent(
            "Replace the call centre's claims system with an online portal for customers, with payments.",
            &c,
        );
        assert_eq!(i.scope, "hld");
        assert!(i.triggers.contains(&"brown".to_string()));
        assert!(i.triggers.contains(&"cust".to_string()));
        assert!(i.triggers.contains(&"data".to_string()));
        assert_eq!(i.name, "Replace the call centre's claims system");
        let s = partner::guess_intent("Our five-year strategy and vision for the group", &c);
        assert_eq!(s.scope, "soap");
    }

    #[test]
    fn a_provider_chooses_the_scope_and_bad_answers_are_dropped() {
        let c = catalogue();
        let packs = motif_guide::pack::scope_packs();
        let p = Canned {
            reply: vec![Part::ToolCall {
                id: "1".into(),
                name: INTENT_TOOL.into(),
                input: serde_json::json!({
                    "scope": "tom",
                    "triggers": ["part", "made-up"],
                    "name": "Claims operating model",
                    "why": "It changes how claims work end to end."
                }),
            }],
            seen: Mutex::new(None),
        };
        let i =
            partner::ask_intent(&p, "How claims should work after the merger", &c, &packs).unwrap();
        assert_eq!(i.scope, "tom");
        assert_eq!(i.triggers, ["part"]);
        assert_eq!(i.name, "Claims operating model");
        let req = p.seen.lock().unwrap().clone().unwrap();
        assert_eq!(req.tools[0].name, INTENT_TOOL);
    }

    #[test]
    fn drafting_a_section_sends_its_elements_and_keeps_text_only() {
        let m = model();
        let a = actor();
        let hld = scope_pack("hld").unwrap();
        let d = Design::read(&m).unwrap();
        let secs = design::sections(&m, &a, &hld, &d);
        let req = partner::prose_request(&m, &d, &secs, "logical").unwrap();
        let prompt = match &req.messages[0].content[0] {
            Part::Text { text } => text.clone(),
            _ => unreachable!(),
        };
        assert!(prompt.contains("- Claim intake (Application Component"));
        assert!(prompt.contains("must stay product-free"));
        assert!(prompt.contains("Introduction and method: This design adds"));
        // The method's items for the section are in the ask.
        assert!(prompt.contains("5.1 Logical node structure"));
        let p = Canned {
            reply: vec![Part::Text {
                text: "## Logical\nThe Claim portal hands claims to Claim intake.".into(),
            }],
            seen: Mutex::new(None),
        };
        let text = partner::ask_prose(&p, &req).unwrap();
        assert_eq!(text, "The Claim portal hands claims to Claim intake.");
    }
}

#[test]
fn strategy_joins_the_design_and_shares_its_goals() {
    use motif_guide::surface::{board, set_column, ROADMAP_BOARD, SWOT_BOARD};
    let (mut m, a) = (model(), actor());
    let d = Design::read(&m).unwrap();
    assert_eq!(d.scope, "hld");
    assert_eq!(d.scopes(), ["hld", "soap", "tom"].map(String::from));
    let soap = scope_pack("soap").unwrap();
    assert_eq!(d.depth_in(&soap), 2);
    let secs = design::sections(&m, &a, &soap, &d);
    let ids: Vec<&str> = secs
        .iter()
        .filter(|s| s.view.is_some())
        .map(|s| s.plan.def.id.as_str())
        .collect();
    assert_eq!(ids, ["vision", "swot", "ends", "ways", "means", "roadmap"]);
    assert!(secs[0].view.unwrap().name.starts_with("Strategy: "));

    // The HLD's goals sit in the strategy's ends too.
    let ends = &secs[2];
    assert!(ends
        .elements
        .iter()
        .any(|c| c.name == "Settle simple claims faster"));

    let swot = board(&secs[1], &SWOT_BOARD);
    assert_eq!(
        swot.iter().map(Vec::len).collect::<Vec<_>>(),
        [2, 2, 2, 2, 0]
    );
    let road = board(&secs[5], &ROADMAP_BOARD);
    assert_eq!(road.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1, 0]);

    // The unanswered threat is a gap.
    let cards = checks::checks(&m, &a, &soap, &d, true);
    assert!(
        cards
            .iter()
            .any(|c| c.title.contains("Digital-first insurers")),
        "{:?}",
        cards.iter().map(|c| &c.title).collect::<Vec<_>>()
    );
    assert!(!cards.iter().any(|c| c.title.contains("Rising fraud")));

    // Moving a card moves it on the board.
    let later = secs[5]
        .elements
        .iter()
        .find(|c| c.name == "Claim portal pilot")
        .unwrap();
    let cmd = set_column(later, &ROADMAP_BOARD, 2);
    m.apply(&a, vec![cmd]).unwrap();
    let secs = design::sections(&m, &a, &soap, &d);
    let road = board(&secs[5], &ROADMAP_BOARD);
    assert_eq!(road.iter().map(Vec::len).collect::<Vec<_>>(), [1, 2, 2, 0]);
}

#[test]
fn the_library_lists_built_in_packs_and_the_gaps() {
    use motif_guide::library::{library, Kind};
    let lib = library(&catalogue());
    for k in Kind::ALL {
        assert!(lib.iter().any(|e| e.kind == k), "{k:?}");
    }
    let hld = lib.iter().find(|e| e.key == "scope/hld").unwrap();
    assert!(hld.source.contains("\"id\": \"hld\""));
    assert!(!hld.to_write);
    let soap = lib.iter().find(|e| e.key == "method/soap").unwrap();
    assert!(soap.source.contains("swot"), "{}", soap.source);
    assert!(lib.iter().any(|e| e.key == "technique/swot"));
    let mut keys: Vec<&str> = lib.iter().map(|e| e.key.as_str()).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), lib.len(), "keys are unique");
}

#[test]
fn every_scope_type_and_sample_link_is_in_the_metamodel() {
    use motif_meta::ConceptKind;
    let registry = motif_archimate::registry();
    for pack in motif_guide::pack::scope_packs() {
        for s in &pack.sections {
            for t in &s.types {
                assert!(
                    registry
                        .instantiable(&motif_archimate::t(t), ConceptKind::Element)
                        .is_ok(),
                    "{}/{}: {t} is not an element type",
                    pack.id,
                    s.id
                );
            }
        }
    }
    // Every relationship in the sample is one the language allows.
    let (m, a) = (model(), actor());
    for r in m.visible(&a).filter(|c| c.endpoints.is_some()) {
        let e = r.endpoints.as_ref().unwrap();
        let (s, t) = (m.get(&a, &e.source).unwrap(), m.get(&a, &e.target).unwrap());
        assert!(
            registry.allowed_relations(&s.ty, &t.ty).contains(&r.ty),
            "{} {} {}",
            s.name,
            r.ty.local_name(),
            t.name
        );
    }
}

#[test]
fn tom_shares_the_strategy_and_reads_its_surfaces() {
    use motif_guide::surface::{canvas, heatmap, plateaus, set_level, set_plateau, value_streams};
    let (mut m, a) = (model(), actor());
    let d = Design::read(&m).unwrap();
    let tom = scope_pack("tom").unwrap();
    assert_eq!(d.depth_in(&tom), 2);
    let secs = design::sections(&m, &a, &tom, &d);
    let ids: Vec<&str> = secs
        .iter()
        .filter(|s| s.view.is_some())
        .map(|s| s.plan.def.id.as_str())
        .collect();
    assert_eq!(
        ids,
        ["drivers", "streams", "capabilities", "canvas", "transition"]
    );
    assert!(secs[0].view.unwrap().name.starts_with("TOM: "));

    // The strategy's goals and capabilities are the TOM's.
    let soap = scope_pack("soap").unwrap();
    let strategy = design::sections(&m, &a, &soap, &d);
    let cm = strategy[3]
        .elements
        .iter()
        .find(|c| c.name == "Claims management")
        .unwrap();
    assert!(secs[2].elements.iter().any(|c| c.id == cm.id));
    assert!(secs[0]
        .elements
        .iter()
        .any(|c| c.name == "Digitise claim intake"));

    let (stages, loose) = value_streams(&m, &secs[1]);
    assert_eq!(stages.len(), 4);
    assert!(stages.iter().all(|s| !s.capabilities.is_empty()));
    assert!(loose.is_empty());

    let heat = heatmap(&m, &a, &secs[2]);
    let da = heat.iter().find(|r| r.name == "Damage assessment").unwrap();
    assert_eq!((da.today, da.target, da.gap()), (Some(1), Some(4), 3));
    assert!(da.open());
    let cmr = heat.iter().find(|r| r.name == "Claims management").unwrap();
    assert_eq!(cmr.closed_by, ["Claim portal pilot"]);

    let rows = canvas(&secs[3]);
    assert_eq!(rows.len(), 9);
    assert_eq!(rows[0].target.len(), 4);
    assert_eq!(rows[0].note.as_deref(), Some("Phone and post, nine days"));
    assert_eq!(rows[1].today.len(), 1);
    assert_eq!(rows[1].target.len(), 2);

    let road = plateaus(&m, &secs[4]);
    assert_eq!(road.plateaus.len(), 3);
    assert_eq!(
        road.work.iter().map(Vec::len).collect::<Vec<_>>(),
        [0, 2, 3, 1]
    );

    let cards = checks::checks(&m, &a, &tom, &d, false);
    assert!(!cards.iter().any(|c| c.kind == CardKind::Depends));
    assert!(cards
        .iter()
        .any(|c| c.title.starts_with("Damage assessment must rise 3 levels")));
    assert!(cards
        .iter()
        .any(|c| c.title == "1 piece of work lands in no plateau"));

    // Dragging work onto a plateau is a realisation in the model.
    let onboarding = road.work[3][0].id.clone();
    let pilot = road.plateaus[1].id.clone();
    let view = secs[4].view.unwrap().clone();
    let cmds = set_plateau(&m, &a, &view, &onboarding, Some(&pilot));
    m.apply(&a, cmds).unwrap();
    let secs = design::sections(&m, &a, &tom, &d);
    let road = plateaus(&m, &secs[4]);
    assert_eq!(
        road.work.iter().map(Vec::len).collect::<Vec<_>>(),
        [0, 3, 3, 0]
    );
    // Moving it on drops the old link.
    let target = road.plateaus[2].id.clone();
    let view = secs[4].view.unwrap().clone();
    let cmds = set_plateau(&m, &a, &view, &onboarding, Some(&target));
    m.apply(&a, cmds).unwrap();
    let secs = design::sections(&m, &a, &tom, &d);
    let road = plateaus(&m, &secs[4]);
    assert_eq!(
        road.work.iter().map(Vec::len).collect::<Vec<_>>(),
        [0, 2, 4, 0]
    );

    // Closing the gap: a level change shows at once.
    let c = m.get(&a, &da.id).unwrap().clone();
    m.apply(&a, vec![set_level(&c, design::LEVEL, 4)]).unwrap();
    let secs = design::sections(&m, &a, &tom, &d);
    assert_eq!(
        heatmap(&m, &a, &secs[2])
            .iter()
            .find(|r| r.name == "Damage assessment")
            .unwrap()
            .gap(),
        0
    );
}

#[test]
fn a_tom_without_a_strategy_asks_for_one() {
    let a = actor();
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let tom = scope_pack("tom").unwrap();
    let start = design::start(&m, &a, &tom, "Claims TOM", "", &[]);
    m.apply(&a, start).unwrap();
    let d = Design::read(&m).unwrap();
    let cards = checks::checks(&m, &a, &tom, &d, false);
    let dep = cards.iter().find(|c| c.kind == CardKind::Depends).unwrap();
    assert_eq!(dep.title, "A TOM builds on a strategy");
    assert_eq!(
        dep.actions[0].fix,
        motif_guide::checks::Fix::AddScope("soap".into())
    );
}

#[test]
fn a_roadmap_work_package_starts_its_own_hld() {
    use motif_guide::handoff::{self, hld_of, link_work, parent_of, start_hld};
    let (mut m, a) = (model(), actor());
    let pilot = m
        .visible(&a)
        .find(|c| c.name == "Claim portal pilot")
        .unwrap()
        .clone();
    let h = handoff::handoff(&m, &a, &pilot.id);
    let name = |id: &motif_model::ObjectId| m.get(&a, id).unwrap().name.clone();
    let caps: Vec<String> = h.capabilities.iter().map(name).collect();
    assert_eq!(caps, ["Claims management", "Customer communication"]);
    assert_eq!(name(h.plateau.as_ref().unwrap()), "Pilot, mid 2027");
    let goals: Vec<String> = h.goals.iter().map(name).collect();
    assert!(
        goals.contains(&"Digitise claim intake".to_string()),
        "{goals:?}"
    );

    let child = start_hld(&m, &a, &pilot.id, "../claims").unwrap();
    let d = Design::read(&child).unwrap();
    assert_eq!(d.scope, "hld");
    assert_eq!(child.meta().name, "Claim portal pilot");
    assert_eq!(
        parent_of(&child),
        Some(("../claims".to_string(), pilot.id.clone()))
    );
    // The same elements, by id, typed as they were.
    let w = child.get(&a, &pilot.id).unwrap();
    assert_eq!(w.ty.local_name(), "WorkPackage");
    assert_eq!(design::prop(&w.properties, handoff::REF), Some("../claims"));
    let hld = scope_pack("hld").unwrap();
    let secs = design::sections(&child, &a, &hld, &d);
    let method = secs.iter().find(|s| s.plan.def.id == "method").unwrap();
    assert!(method.prose().contains("landing in Pilot, mid 2027"));
    let goal_sec = secs.iter().find(|s| s.plan.def.id == "context").unwrap();
    assert!(goal_sec.elements.iter().any(|c| c.id == pilot.id));
    assert!(goal_sec
        .elements
        .iter()
        .any(|c| c.name == "Digitise claim intake"));
    // Carried relationships are the parent's, and legal.
    for r in child.visible(&a).filter(|c| c.endpoints.is_some()) {
        assert!(m.get(&a, &r.id).is_ok());
    }

    // The parent remembers it.
    m.apply(&a, vec![link_work(&pilot, "../claims-pilot")])
        .unwrap();
    assert_eq!(
        hld_of(m.get(&a, &pilot.id).unwrap()),
        Some("../claims-pilot")
    );
    assert_eq!(
        handoff::folder_name("ArchiSurance online claims", "Claim portal pilot"),
        "archisurance-online-claims-claim-portal-pilot"
    );
}

#[test]
fn the_model_feeds_the_document_by_default() {
    let a = actor();
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    ))
    .unwrap();
    let mut m = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &a).unwrap();
    let hld = scope_pack("hld").unwrap();
    let start = design::start(&m, &a, &hld, "", "", &["data".to_string()]);
    m.apply(&a, start).unwrap();
    let d = Design::read(&m).unwrap();
    let secs = design::sections(&m, &a, &hld, &d);
    let logical = secs.iter().find(|s| s.plan.def.id == "logical").unwrap();
    // Nothing is placed yet, and still the model's applications are there.
    assert!(logical.view.unwrap().children.is_empty());
    assert!(logical.elements.len() > 5, "{}", logical.elements.len());
    assert_eq!(logical.fed.len(), logical.elements.len());
    let words = motif_guide::prose::from_model(
        &m,
        &a,
        &logical.elements,
        &motif_guide::ste::Rules::new(80),
    );
    assert!(!words.is_empty());
    eprintln!("{words}");
    // They keep to the design's Simplified Technical English limits.
    let rules = d.rules();
    assert_eq!(rules.strength, 80, "80% by default");
    let long: Vec<_> = rules
        .check(&words)
        .into_iter()
        .filter(|f| {
            matches!(
                f.rule,
                motif_guide::ste::Rule::Long | motif_guide::ste::Rule::Paragraph
            )
        })
        .collect();
    assert!(long.is_empty(), "{long:?}");
    // The document prints them, in words and in its table.
    let doc = document(&m, &a, &hld, &d, None);
    let text = format!("{:?}", doc.blocks);
    assert!(text.contains(&logical.elements[0].name));

    // Placing them puts them on the section's diagram; they stay in the
    // section, now placed.
    let cmds = design::place_fed(&m, &a, logical);
    let n = logical.elements.len();
    m.apply(&a, cmds).unwrap();
    let secs = design::sections(&m, &a, &hld, &d);
    let logical = secs.iter().find(|s| s.plan.def.id == "logical").unwrap();
    assert_eq!(logical.elements.len(), n);
    assert!(logical.placeable().is_empty());
    assert!(!logical.view.unwrap().connections().is_empty());
}

#[test]
fn ste_strength_is_set_per_design_and_checks_own_words() {
    let a = actor();
    let mut m = sample(Arc::new(motif_archimate::registry()), &a).unwrap();
    let hld = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    assert_eq!(d.ste, 80);
    // Write words that break the rules into the purpose section.
    let v = design::section_view(&m, &a, "method").unwrap().clone();
    m.apply(
        &a,
        vec![design::set_prose(
            &v,
            "We utilise the portal in order to commence each claim. The claim is stored by Claim intake.",
        )],
    )
    .unwrap();
    let cards = checks(&m, &a, &hld, &d, false);
    let card = cards
        .iter()
        .find(|c| c.kind == CardKind::Writing && c.section.as_deref() == Some("method"))
        .expect("an STE card for purpose");
    let fix = card
        .actions
        .iter()
        .find(|x| matches!(x.fix, motif_guide::Fix::Simplify(_)))
        .expect("a simpler-words fix");
    let cmds = fix_commands(&m, &a, &fix.fix);
    m.apply(&a, cmds).unwrap();
    let v = design::section_view(&m, &a, "method").unwrap();
    assert!(
        v.documentation
            .starts_with("We use the portal to start each claim."),
        "{}",
        v.documentation
    );
    // At 0% nothing is checked, and the document says which rules it keeps.
    m.apply(&a, vec![design::set_ste(&m, 0)]).unwrap();
    let d = Design::read(&m).unwrap();
    assert!(!checks(&m, &a, &hld, &d, false)
        .iter()
        .any(|c| c.kind == CardKind::Writing));
    m.apply(&a, vec![design::set_ste(&m, 100)]).unwrap();
    let d = Design::read(&m).unwrap();
    let doc = document(&m, &a, &hld, &d, None);
    assert!(format!("{:?}", doc.control).contains("Simplified Technical English, 100%"));
}

#[test]
fn sections_owe_what_tars_says_and_blank_is_not_yes() {
    let a = actor();
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../motif-archi/tests/data/Archisurance.archimate"
    ))
    .unwrap();
    let mut m = motif_archi::import(&bytes, Arc::new(motif_archimate::registry()), &a).unwrap();
    let hld = scope_pack("hld").unwrap();
    m.apply(
        &a,
        design::start(&m, &a, &hld, "", "", &["data".to_string()]),
    )
    .unwrap();
    let d = Design::read(&m).unwrap();
    let secs = design::sections(&m, &a, &hld, &d);
    // Template A's sections, each with its numbered items.
    let refs = |id: &str| -> Vec<String> {
        secs.iter()
            .find(|s| s.plan.def.id == id)
            .unwrap()
            .items
            .iter()
            .map(|i| i.reference.clone())
            .collect()
    };
    assert_eq!(refs("method"), ["2.1", "2.3", "2.4"]);
    assert_eq!(refs("context"), ["3.1", "3.2", "3.3", "3.4", "3.5", "3.6"]);
    assert_eq!(refs("concept"), ["4.1", "4.2", "4.3", "4.4"]);
    // Words-only items are never written by the model.
    let context = secs.iter().find(|s| s.plan.def.id == "context").unwrap();
    let a31 = context
        .answers()
        .into_iter()
        .find(|a| a.item.reference == "3.1")
        .unwrap();
    assert!(!a31.stated());
    // Each unstated item is a gap, with the method's questions.
    let cards = checks(&m, &a, &hld, &d, false);
    let problem = cards
        .iter()
        .find(|c| c.title == "3.1 Problem statement is not stated")
        .expect("a gap for 3.1");
    assert!(problem.body.contains("What can the operator not do today?"));
    // The model answers the logical items it can, and the rest stay open.
    let logical = secs.iter().find(|s| s.plan.def.id == "logical").unwrap();
    let answers = logical.answers();
    let nodes = answers.iter().find(|a| a.item.reference == "5.1").unwrap();
    assert!(nodes.stated() && nodes.words.is_empty());
    let interfaces = answers.iter().find(|a| a.item.reference == "5.4").unwrap();
    assert!(!interfaces.stated(), "Archisurance has no interfaces");
    // The document shows each item under its number, and open ones as open.
    let doc = document(&m, &a, &hld, &d, None);
    let text = doc.to_markdown();
    assert!(text.contains("### 3.1 Problem statement"));
    assert!(text.contains("*Not stated yet. What can the operator not do today?*"));
    assert!(text.contains("### 5.1 Logical node structure"));
    // Writing the item answers it.
    let v = design::section_view(&m, &a, "context").unwrap().clone();
    m.apply(
        &a,
        vec![design::set_item_words(
            &v,
            "3.1",
            "Customers cannot file a claim outside office hours.",
        )],
    )
    .unwrap();
    let cards = checks(&m, &a, &hld, &d, false);
    assert!(!cards.iter().any(|c| c.title.starts_with("3.1 ")));
    let doc = document(&m, &a, &hld, &d, None).to_markdown();
    assert!(doc.contains("Customers cannot file a claim outside office hours."));
    // Items above the depth are left out, and the tailoring says so.
    assert!(doc.contains("Items left out:") || d.depth >= 2);
}

#[test]
fn an_assumption_needs_an_owner_and_a_date() {
    let a = actor();
    let mut m = model();
    // An assumption nobody owns, anywhere in the model: it feeds 3.6.
    let c =
        motif_model::Concept::element(motif_archimate::t("Constraint"), "Photos are under 10 MB");
    m.apply(&a, vec![Command::Create(Box::new(c))]).unwrap();
    let hld = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    let cards = checks(&m, &a, &hld, &d, false);
    let on: Vec<&str> = cards
        .iter()
        .filter(|c| c.title.starts_with("3.6 Constraints and assumptions:"))
        .map(|c| c.title.as_str())
        .collect();
    assert_eq!(
        on,
        [
            "3.6 Constraints and assumptions: owner not given: Photos are under 10 MB.",
            "3.6 Constraints and assumptions: confirm-by date not given: Photos are under 10 MB."
        ]
    );
}

#[test]
fn the_document_exports_as_one_web_page() {
    let a = actor();
    let m = model();
    let hld = scope_pack("hld").unwrap();
    let d = Design::read(&m).unwrap();
    let doc = document(&m, &a, &hld, &d, None);
    let html = doc.to_html(&|_| Some("<svg></svg>".into()));
    assert!(html.starts_with("<!doctype html>"));
    assert!(
        html.contains("<h2>2. Introduction and method</h2>"),
        "{html}"
    );
    assert!(html.contains("<figure><svg></svg>"));
    assert!(!html.contains("<script"));
}

#[test]
fn document_control_is_section_one_when_the_method_starts_at_two() {
    let a = actor();
    let m = model();
    let hld = scope_pack("hld").unwrap();
    assert_eq!(hld.control_number(), Some(1));
    // Packs numbered from 1 keep document control unnumbered.
    assert_eq!(scope_pack("net-lld").unwrap().control_number(), None);
    assert_eq!(scope_pack("tom").unwrap().control_number(), None);
    let d = Design::read(&m).unwrap();
    let doc = document(&m, &a, &hld, &d, None);
    assert_eq!(
        doc.control_heading().as_deref(),
        Some("1. Document control")
    );
    let md = doc.to_markdown();
    let control = md.find("## 1. Document control").expect("numbered control");
    let first = md.find("## 2. Introduction and method").expect("section 2");
    assert!(control < first);
}

#[test]
fn a_vcf_blueprint_builds_typed_archimate_that_feeds_the_infrastructure_design() {
    let a = actor();
    let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
    let patterns = motif_guide::blueprints::patterns();
    assert_eq!(patterns.len(), 5);
    let idd = scope_pack("idd").expect("the infrastructure design scope is workable");
    assert_eq!(idd.sections.len(), 6);
    let before = m.len();
    let commands = motif_guide::blueprints::add(&m, &a, patterns[2].id).unwrap();
    m.apply(&a, commands).unwrap();
    assert!(m.len() > before + 20, "{}", m.len());
    // Everything is ArchiMate, legal, and remembers what it stands for.
    assert!(m.visible(&a).all(|c| c.ty.package() == "archimate"));
    assert!(m
        .visible(&a)
        .any(|c| c.properties.iter().any(|p| p.key == "vcf:type")));
    // Requirements carry their design quality, as the scope asks.
    assert!(m
        .visible(&a)
        .any(|c| c.properties.iter().any(|p| p.key == "core:quality")));
    for c in m.visible(&a).filter(|c| c.endpoints.is_none()) {
        let fed = idd
            .sections
            .iter()
            .any(|s| s.types.iter().any(|t| t == c.ty.local_name()));
        assert!(fed, "no section takes {} ({})", c.name, c.ty);
    }
    // Hosts, clusters and vCenters are also VMware domain kinds, typed with
    // the domain's specialisations.
    for kind in [
        "VsphereCluster",
        "VCenter",
        "ManagementDomain",
        "VsanDatastore",
    ] {
        let c = m
            .visible(&a)
            .find(|c| {
                c.properties
                    .iter()
                    .any(|p| p.key == "vmw:type" && p.value == kind)
            })
            .unwrap_or_else(|| panic!("no {kind}"));
        let spec = c.specialisation.as_ref().expect("a specialisation");
        assert!(
            m.meta().specialisations.iter().any(|s| &s.id == spec),
            "{kind}"
        );
    }
    // Twice is fine: fresh ids.
    let again = motif_guide::blueprints::add(&m, &a, patterns[2].id).unwrap();
    m.apply(&a, again).unwrap();
}

#[test]
fn a_blueprint_raises_a_change_note_and_lands_on_the_section_diagrams() {
    let a = actor();
    let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
    let idd = scope_pack("idd").unwrap();
    let start = design::start(&m, &a, &idd, "Platform", "A new private cloud", &[]);
    m.apply(&a, start).unwrap();
    assert_eq!(Design::read(&m).unwrap().depth, 1);
    let add = motif_guide::blueprints::add_to_design(&m, &a, "vcf-single-site").unwrap();
    m.apply(&a, add).unwrap();
    let d = Design::read(&m).unwrap();
    assert_eq!(d.depth, 2, "physical design is owed now");
    let place = motif_guide::blueprints::place_all(&m, &a);
    assert!(!place.is_empty());
    m.apply(&a, place).unwrap();
    let secs = design::sections(&m, &a, &idd, &d);
    let logical = secs.iter().find(|s| s.plan.def.id == "logical").unwrap();
    assert!(logical.view.is_some_and(|v| !v.children.is_empty()));
    // Each section's diagram shows what its diagram item takes; the rest
    // (requirements, managers) waits on its boards, as in every scope.
    for id in ["logical", "physical"] {
        let s = secs.iter().find(|s| s.plan.def.id == id).unwrap();
        assert!(s.view.is_some_and(|v| !v.children.is_empty()), "{id}");
        // Groups that hold nothing (decisions read as ArchiMate groupings)
        // stay off the diagram; everything else is placed.
        let left: Vec<_> = s
            .placeable()
            .into_iter()
            .filter(|c| m.get(&a, c).unwrap().ty.local_name() != "Grouping")
            .collect();
        assert!(left.is_empty(), "{id}: all of its diagram placed");
    }
}

#[test]
fn a_network_lld_turns_on_the_network_domain_and_draws_its_views_for_it() {
    let a = actor();
    let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
    let lld = scope_pack("net-lld").unwrap();
    let t = vec!["new-site".to_string(), "wireless".to_string()];
    let start = design::start(&m, &a, &lld, "Site A network", "A new office", &t);
    m.apply(&a, start).unwrap();
    let frame = motif_domain::frame::Frame::read(&m);
    assert_eq!(frame.domains, ["net"]);
    let physical = design::section_view(&m, &a, "physical").unwrap();
    let (d, vp) = motif_domain::palette::domain_view(physical).unwrap();
    assert_eq!((d.id.as_str(), vp.id.as_str()), ("net", "physical"));
    let logical = design::section_view(&m, &a, "logical").unwrap();
    assert_eq!(
        motif_domain::palette::domain_view(logical).unwrap().1.id,
        "logical"
    );
    // The palette on the physical view offers its kinds, nothing logical.
    let labels: Vec<String> = motif_domain::palette::palette(Some(physical), &frame)
        .unwrap()
        .into_iter()
        .flat_map(|g| g.choices)
        .map(|c| c.label)
        .collect();
    assert!(labels.contains(&"Access switch".to_string()), "{labels:?}");
    assert!(!labels.contains(&"VLAN".to_string()));
    // Wi-Fi was ticked, so the wireless section is owed; a single site
    // owes no WAN section.
    assert!(design::section_view(&m, &a, "wireless").is_some());
    assert!(design::section_view(&m, &a, "wan").is_none());
}

#[test]
fn a_vcf_lld_turns_on_the_vmware_domain_and_blueprints_land_as_its_kinds() {
    let a = actor();
    let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
    let lld = scope_pack("vcf-lld").unwrap();
    let t = vec!["new-platform".to_string()];
    let start = design::start(&m, &a, &lld, "Platform", "A new VCF instance", &t);
    m.apply(&a, start).unwrap();
    let frame = motif_domain::frame::Frame::read(&m);
    assert_eq!(frame.domains, ["vmw", "platform"]);
    for (section, vp) in [
        ("physical", "physical"),
        ("platform", "logical"),
        ("network", "network"),
    ] {
        let v = design::section_view(&m, &a, section).unwrap_or_else(|| panic!("{section}"));
        assert_eq!(motif_domain::palette::domain_view(v).unwrap().1.id, vp);
    }
    let p = motif_guide::blueprints::patterns()[0].id;
    m.apply(
        &a,
        motif_guide::blueprints::add_to_design(&m, &a, p).unwrap(),
    )
    .unwrap();
    // The blueprint's clusters are VMware kinds.
    assert!(m.visible(&a).any(|c| c
        .properties
        .iter()
        .any(|p| p.key == "vmw:type" && p.value == "VsphereCluster")));
    // Its lines read in the VMware domain's words.
    let verbs: std::collections::BTreeSet<String> = m
        .visible(&a)
        .filter(|c| c.endpoints.is_some() && !c.name.is_empty())
        .map(|c| c.name.clone())
        .collect();
    assert!(verbs.contains("has"), "{verbs:?}");
}

#[test]
fn a_kubernetes_lld_draws_its_views_for_the_kubernetes_domain() {
    let a = actor();
    let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
    let lld = scope_pack("k8s-lld").unwrap();
    let t = vec!["new-platform".to_string(), "stateful".to_string()];
    m.apply(&a, design::start(&m, &a, &lld, "Platform", "", &t))
        .unwrap();
    assert_eq!(
        motif_domain::frame::Frame::read(&m).domains,
        ["kube", "platform"]
    );
    for (section, vp) in [
        ("clusters", "cluster"),
        ("workloads", "workloads"),
        ("network", "network"),
        ("storage", "storage"),
    ] {
        let v = design::section_view(&m, &a, section).unwrap_or_else(|| panic!("{section}"));
        assert_eq!(motif_domain::palette::domain_view(v).unwrap().1.id, vp);
    }
}

#[test]
fn a_cloud_lld_draws_its_views_for_the_cloud_domain() {
    let a = actor();
    let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
    let lld = scope_pack("cloud-lld").unwrap();
    let t = vec!["landing-zone".to_string()];
    m.apply(&a, design::start(&m, &a, &lld, "Cloud", "", &t))
        .unwrap();
    assert_eq!(
        motif_domain::frame::Frame::read(&m).domains,
        ["cloud", "platform"]
    );
    for (section, vp) in [
        ("landing-zone", "landing-zone"),
        ("network", "network"),
        ("application", "application"),
        ("data", "data"),
        ("automation", "delivery"),
    ] {
        let v = design::section_view(&m, &a, section).unwrap_or_else(|| panic!("{section}"));
        assert_eq!(motif_domain::palette::domain_view(v).unwrap().1.id, vp);
    }
}

#[test]
fn an_ai_design_draws_its_views_for_the_agentic_domain() {
    let a = actor();
    let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
    let pack = scope_pack("ai-design").unwrap();
    let t = vec!["acts".to_string(), "rag".to_string()];
    m.apply(&a, design::start(&m, &a, &pack, "Claims assistant", "", &t))
        .unwrap();
    assert_eq!(motif_domain::frame::Frame::read(&m).domains, ["agent"]);
    for (section, vp) in [
        ("agents", "agents"),
        ("models", "models"),
        ("knowledge", "knowledge"),
        ("governance", "governance"),
    ] {
        let v = design::section_view(&m, &a, section).unwrap_or_else(|| panic!("{section}"));
        assert_eq!(motif_domain::palette::domain_view(v).unwrap().1.id, vp);
    }
}

#[test]
fn domain_outputs_draw_each_section_for_its_domain_viewpoint() {
    let a = actor();
    for id in [
        "sec-design",
        "data-design",
        "ml-design",
        "hpc-design",
        "app-design",
        "devsecops-design",
        "ops-design",
        "control-statement",
    ] {
        let pack = scope_pack(id).unwrap();
        let mut m = Model::new(std::sync::Arc::new(motif_archimate::registry()));
        let t: Vec<String> = pack.triggers.iter().map(|t| t.id.clone()).collect();
        m.apply(&a, design::start(&m, &a, &pack, "Sample", "", &t))
            .unwrap();
        let frame = motif_domain::frame::Frame::read(&m);
        assert_eq!(frame.domains, pack.domains, "{id}");
        let mut drawn = 0;
        for s in pack.sections.iter().filter(|s| s.view.is_some()) {
            let want = s.view.as_deref().unwrap();
            let v = design::section_view(&m, &a, &s.id)
                .unwrap_or_else(|| panic!("{id}: {} has no view", s.id));
            let (d, vp) = motif_domain::palette::domain_view(v).unwrap();
            assert_eq!(format!("{}:{}", d.id, vp.id), want, "{id}: {}", s.id);
            // Each viewpoint's kinds are drawable in the section's types.
            for k in &vp.kinds {
                let kind = d.kind(k).unwrap();
                assert!(
                    s.types.contains(&kind.archimate),
                    "{id}: {} cannot hold {k}",
                    s.id
                );
            }
            drawn += 1;
        }
        assert!(drawn >= 2, "{id}");
    }
}

#[test]
fn a_model_made_without_a_design_is_fitted_to_one_later() {
    use motif_guide::fit;
    let a = actor();
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    // Model first: a free view, no design.
    let (cmd, free) = motif_edit::view::new_view("Sketch", None);
    m.apply(&a, vec![cmd]).unwrap();
    let mut ids = vec![];
    for (i, (ty, name)) in [
        ("ApplicationComponent", "Billing"),
        ("ApplicationService", "Invoicing"),
        ("Goal", "Bill on time"),
        ("Principle", "Buy before build"),
        ("Node", "Billing server"),
    ]
    .iter()
    .enumerate()
    {
        let p = motif_edit::view::add_element(
            &m,
            &a,
            &free,
            &motif_archimate::t(ty),
            name,
            motif_edit::view::Point {
                x: 40.0 + 160.0 * i as f64,
                y: 40.0,
            },
            None,
        )
        .unwrap();
        m.apply(&a, p.commands).unwrap();
        ids.push(p.element);
    }
    assert!(Design::read(&m).is_none());
    // Later: fit it to a high-level design.
    let pack = scope_pack("hld").unwrap();
    m.apply(&a, design::start(&m, &a, &pack, "Billing", "", &[]))
        .unwrap();
    let d = Design::read(&m).unwrap();
    let advice = fit::advise(&m, &a, &pack, &d);
    let placed = |name: &str| advice.places.iter().find(|p| p.name == name).cloned();
    let billing = placed("Billing").expect("Billing is placed");
    assert_eq!(billing.section, "logical");
    assert_eq!(billing.from, vec!["Sketch".to_string()]);
    // A goal is answered in the context section's writing, not drawn.
    let listed = advice.listed.iter().find(|p| p.name == "Bill on time");
    assert_eq!(listed.unwrap().section, "context");
    // The server is technology: no section of an HLD at this depth takes it.
    assert!(advice.unhomed.iter().any(|u| u.name == "Billing server"));
    assert!(!advice.is_fitted());
    let text = advice.lines().join("\n");
    assert!(text.contains("Place in"), "{text}");
    // Applying puts each element on its section's view; types are kept.
    m.apply(&a, fit::apply(&m, &a, &advice)).unwrap();
    let logical = design::section_view(&m, &a, "logical").unwrap();
    let on: Vec<String> = design::elements_on(&m, &a, logical)
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert!(on.contains(&"Billing".to_string()), "{on:?}");
    let again = fit::advise(&m, &a, &pack, &Design::read(&m).unwrap());
    assert!(again.is_fitted(), "{:?}", again.lines());
    // The free view is left as it was.
    assert_eq!(
        design::elements_on(&m, &a, m.view(&a, &free).unwrap()).len(),
        5
    );

    // An element on a section view its viewpoint does not take is moved.
    let concept = design::section_view(&m, &a, "concept").unwrap().id.clone();
    let p = motif_edit::view::add_element(
        &m,
        &a,
        &concept,
        &motif_archimate::t("ApplicationComponent"),
        "Ledger",
        motif_edit::view::Point { x: 400.0, y: 300.0 },
        None,
    )
    .unwrap();
    m.apply(&a, p.commands).unwrap();
    let advice = fit::advise(&m, &a, &pack, &Design::read(&m).unwrap());
    let mv = advice.moves.iter().find(|x| x.name == "Ledger").unwrap();
    assert_eq!(mv.to.as_ref().map(|t| t.0.as_str()), Some("logical"));
    m.apply(&a, fit::apply(&m, &a, &advice)).unwrap();
    let names = |key: &str| -> Vec<String> {
        design::elements_on(&m, &a, design::section_view(&m, &a, key).unwrap())
            .iter()
            .map(|c| c.name.clone())
            .collect()
    };
    assert!(names("logical").contains(&"Ledger".to_string()));
    assert!(!names("concept").contains(&"Ledger".to_string()));
}

#[test]
fn several_scopes_start_together_as_one_step() {
    let a = actor();
    let mut m = Model::new(Arc::new(motif_archimate::registry()));
    let (hld, soap, tom) = (
        scope_pack("hld").unwrap(),
        scope_pack("soap").unwrap(),
        scope_pack("tom").unwrap(),
    );
    let ticked = vec!["data".to_string()];
    let commands = design::start_many(
        &m,
        &a,
        &[&soap, &hld, &tom],
        "Claims",
        "Faster claims",
        &ticked,
    );
    // One meta change, then the views of all three scopes.
    assert_eq!(
        commands
            .iter()
            .filter(|c| matches!(c, Command::SetMeta(_)))
            .count(),
        1
    );
    m.apply(&a, commands).unwrap();
    assert_eq!(m.history().len(), 1);
    let d = Design::read(&m).unwrap();
    assert_eq!(d.scopes(), ["soap", "hld", "tom"].map(String::from));
    assert_eq!(m.meta().name, "Claims");
    assert_eq!(d.brief, "Faster claims");
    for pack in [&soap, &hld, &tom] {
        let secs = design::sections(&m, &a, pack, &d);
        assert!(
            secs.iter()
                .filter(|s| s.plan.owed())
                .all(|s| s.view.is_some()),
            "{} lacks a section view",
            pack.id
        );
    }
    // The same as starting them one at a time.
    let mut one_by_one = Model::new(Arc::new(motif_archimate::registry()));
    for p in [&soap, &hld, &tom] {
        let c = design::start(&one_by_one, &a, p, "Claims", "Faster claims", &ticked);
        one_by_one.apply(&a, c).unwrap();
    }
    let names = |m: &Model| {
        let mut v: Vec<String> = m.visible_views(&a).map(|v| v.name.clone()).collect();
        v.sort();
        v
    };
    assert_eq!(names(&m), names(&one_by_one));
    assert_eq!(m.meta().properties, one_by_one.meta().properties);
}
