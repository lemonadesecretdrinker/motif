//! A worked sample: ArchiSurance online claims as a High-Level Design, the
//! Open Group's teaching case, part way through. It shows every kind of
//! partner check, so the window has something honest to say.

use crate::design::{
    self, with_prop, Design, BASELINE, EVIDENCE, MEASURE, OWNER, PRIORITY, RACI, STATUS, TARGET,
    VERIFY,
};
use crate::pack::ScopePack;
use motif_edit::view::{put_line, put_shape, Point, DEFAULT_SIZE};
use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Concept, Model, ModelError, ObjectId, Property};
use std::collections::HashMap;
use std::sync::Arc;

struct El {
    key: &'static str,
    ty: &'static str,
    name: &'static str,
    section: &'static str,
    status: &'static str,
    props: Vec<(&'static str, &'static str)>,
    doc: &'static str,
}

fn el(
    key: &'static str,
    ty: &'static str,
    name: &'static str,
    section: &'static str,
    status: &'static str,
) -> El {
    El {
        key,
        ty,
        name,
        section,
        status,
        props: vec![],
        doc: "",
    }
}

/// The sample's elements, by section.
fn elements() -> Vec<El> {
    let mut v = vec![
        el("cust", "BusinessActor", "Customer", "method", "proposed"),
        el(
            "svc",
            "BusinessService",
            "Online claims",
            "method",
            "proposed",
        ),
        el(
            "con1",
            "Constraint",
            "Motor and broker-submitted claims",
            "method",
            "proposed",
        ),
        el("st1", "Stakeholder", "Customer", "", "confirmed"),
        el("st2", "Stakeholder", "Claims handler", "", "confirmed"),
        el("st3", "Stakeholder", "Fraud analyst", "", "confirmed"),
        el("st4", "Stakeholder", "Finance director", "", "confirmed"),
        el(
            "c1",
            "Assessment",
            "Claim decided quickly and fairly",
            "method",
            "confirmed",
        ),
        el(
            "c2",
            "Assessment",
            "Less rekeying of claim details",
            "method",
            "confirmed",
        ),
        el(
            "c3",
            "Assessment",
            "Catch fraud before money leaves",
            "method",
            "confirmed",
        ),
        el(
            "c4",
            "Assessment",
            "Fraud losses stay predictable",
            "method",
            "confirmed",
        ),
        El {
            props: vec![
                (MEASURE, "Median settlement time"),
                (BASELINE, "9 days"),
                (TARGET, "2 days"),
                (OWNER, "Claims director"),
            ],
            ..el(
                "g1",
                "Goal",
                "Settle simple claims faster",
                "context",
                "confirmed",
            )
        },
        El {
            props: vec![
                (MEASURE, "Claims satisfaction score"),
                (BASELINE, "71"),
                (TARGET, "80"),
                (OWNER, "Customer director"),
            ],
            ..el(
                "g2",
                "Goal",
                "Customers trust the process",
                "context",
                "proposed",
            )
        },
        El {
            props: vec![
                (MEASURE, "Fraud losses as a share of payouts"),
                (BASELINE, "1.4%"),
                (OWNER, "Finance director"),
            ],
            ..el(
                "g3",
                "Goal",
                "Keep fraud losses low",
                "context",
                "placeholder",
            )
        },
    ];
    let reqs = [
        (
            "Must",
            "When a customer submits a claim, the system shall confirm receipt within one minute.",
            "Test",
        ),
        (
            "Must",
            "The system shall accept up to 20 photos with each claim.",
            "Test",
        ),
        (
            "Must",
            "When a claim is approved, the system shall release payment within one working day.",
            "",
        ),
        (
            "Should",
            "The system shall score each claim for fraud risk before payment.",
            "Analysis",
        ),
        (
            "Could",
            "Customers can message their claims handler from the claim page.",
            "Demonstration",
        ),
        ("Won't", "Video assessment of damage in this release.", ""),
    ];
    const KEYS: [&str; 6] = ["r1", "r2", "r3", "r4", "r5", "r6"];
    const NAMES: [&str; 6] = ["R1", "R2", "R3", "R4", "R5", "R6"];
    for (i, (prio, text, verify)) in reqs.into_iter().enumerate() {
        let mut props = vec![(PRIORITY, prio)];
        if !verify.is_empty() {
            props.push((VERIFY, verify));
        }
        v.push(El {
            props,
            doc: text,
            ..el(KEYS[i], "Requirement", NAMES[i], "", "confirmed")
        });
    }
    for (k, n) in [
        ("ro1", "Customer"),
        ("ro2", "Claims handler"),
        ("ro3", "Fraud analyst"),
        ("ro4", "Finance"),
    ] {
        v.push(el(k, "BusinessRole", n, "logical", "confirmed"));
    }
    for (k, n) in [
        ("a1", "Submit claim"),
        ("a2", "Assess claim"),
        ("a3", "Score fraud risk"),
        ("a4", "Approve payment"),
    ] {
        v.push(el(k, "BusinessProcess", n, "logical", "confirmed"));
    }
    for (k, t, n) in [
        ("ap1", "ApplicationInterface", "Claim portal"),
        ("ap2", "ApplicationComponent", "Claim intake"),
        ("ap4", "ApplicationComponent", "Fraud scoring"),
        ("ap5", "ApplicationService", "Payment release"),
        ("ap3", "DataObject", "Claim store"),
        ("ap6", "ApplicationComponent", "Notifications"),
    ] {
        v.push(el(k, t, n, "logical", "proposed"));
    }
    v.push(El {
        props: vec![(EVIDENCE, "Web is 80% of current contact traffic")],
        doc: "Native apps were considered; a responsive web portal reaches every customer first and costs a third as much.",
        ..el(
            "d1",
            "Assessment",
            "Web first, native apps later",
            "concept",
            "proposed",
        )
    });
    v
}

/// (source, target, relationship, RACI letter).
const RELATIONS: &[(&str, &str, &str, &str)] = &[
    ("st1", "c1", "Association", ""),
    ("st2", "c2", "Association", ""),
    ("st3", "c3", "Association", ""),
    ("st4", "c4", "Association", ""),
    ("c1", "r1", "Association", ""),
    ("c2", "a2", "Association", ""),
    ("c3", "ap4", "Association", ""),
    ("ro1", "a1", "Assignment", "A"),
    ("ro2", "a1", "Assignment", "I"),
    ("ro2", "a2", "Assignment", "A"),
    ("ro3", "a2", "Assignment", "C"),
    ("ro3", "a3", "Assignment", "R"),
    ("ro2", "a3", "Assignment", "I"),
    ("ro2", "a4", "Assignment", "R"),
    ("ro4", "a4", "Assignment", "A"),
    ("ap1", "ap2", "Flow", ""),
    ("ap2", "ap3", "Access", ""),
    ("ap4", "ap2", "Serving", ""),
    ("ap4", "ap5", "Triggering", ""),
    ("ap2", "ap6", "Flow", ""),
];

const PURPOSE: &str = "This design adds Online claims: a Customer files a home or travel claim with photos, follows it as it moves, and gets a simple claim paid within two days. This section sets the boundary and states the problem it solves.";
const LOGICAL: &str = "The Claim portal hands each claim to Claim intake, which stores it in PostgreSQL 16 and calls Fraud scoring over gRPC on port 8443 before Payment release.";
const DECISIONS: &str = "We chose Web first, native apps later.";

/// The sample design as a model.
pub fn sample(registry: Arc<Registry>, actor: &Actor) -> Result<Model, ModelError> {
    let pack = crate::pack::scope_pack("hld").expect("built-in HLD scope");
    let mut model = Model::new(registry);
    let triggers: Vec<String> = ["data", "cust", "brown"].map(String::from).to_vec();
    let mut start = design::start(
        &model,
        actor,
        &pack,
        "ArchiSurance online claims",
        "Let ArchiSurance customers file and track home and travel claims online, with photos, and get simple claims paid within two days.",
        &triggers,
    );
    if let Some(Command::SetMeta(meta)) = start.first_mut() {
        meta.properties = with_prop(&meta.properties, design::VERSION, "0.3");
    }
    model.apply(actor, start)?;
    build(&mut model, actor, &pack)?;
    add_strategy(&mut model, actor)?;
    add_tom(&mut model, actor)?;
    add_set(&mut model, actor)?;
    model.clear_history();
    Ok(model)
}

fn build(model: &mut Model, actor: &Actor, pack: &ScopePack) -> Result<(), ModelError> {
    let els = elements();
    let mut ids: HashMap<&str, ObjectId> = HashMap::new();
    let mut commands = vec![];
    for e in &els {
        let mut c = Concept::element(motif_archimate::t(e.ty), e.name);
        c.documentation = e.doc.to_string();
        c.properties = std::iter::once((STATUS, e.status))
            .chain(e.props.iter().copied())
            .map(|(k, v)| Property {
                key: k.to_string(),
                value: v.to_string(),
            })
            .collect();
        ids.insert(e.key, c.id.clone());
        commands.push(Command::Create(Box::new(c)));
    }
    let mut rels = vec![];
    for (s, t, kind, raci) in RELATIONS {
        let (s, t) = (ids[s].clone(), ids[t].clone());
        let ty = motif_archimate::t(&format!("{kind}Relationship"));
        let mut r = Concept::relationship(ty, s, t);
        if !raci.is_empty() {
            r.properties = vec![Property {
                key: RACI.into(),
                value: (*raci).into(),
            }];
        }
        rels.push(r.id.clone());
        commands.push(Command::Create(Box::new(r)));
    }
    model.apply(actor, commands)?;

    let placed: Vec<(&str, &str)> = els.iter().map(|e| (e.key, e.section)).collect();
    layout(model, actor, pack, &placed, &ids, &rels, &|id| match id {
        "method" => PURPOSE,
        "logical" => LOGICAL,
        "concept" => DECISIONS,
        _ => "",
    })?;
    // What the method asks each section to state. Some stay open, as in
    // any design under way: blank is not yes.
    let mut words = vec![];
    for (section, item, text) in ITEMS {
        if let Some(v) = design::section_view(model, actor, section) {
            let mut v = v.clone();
            if let Some(Command::ReplaceView(nv)) = words
                .iter()
                .rev()
                .find(|c| matches!(c, Command::ReplaceView(x) if x.id == v.id))
            {
                v = (**nv).clone();
            }
            words.push(design::set_item_words(&v, item, text));
        }
    }
    model.apply(actor, words)
}

/// The sample's words for some Template A items: (section, item, words).
const ITEMS: &[(&str, &str, &str)] = &[
    (
        "method",
        "2.1",
        "Inside: Online claims for home and travel cover, from filing a claim to payment of a simple claim. Outside: Motor and broker-submitted claims. The broker desk keeps those.",
    ),
    (
        "context",
        "3.1",
        "Today a Customer reports a claim by phone or by post. A simple claim takes about nine days to settle, and the customer cannot see where the claim is.",
    ),
    (
        "context",
        "3.4",
        "A Customer files a claim on a phone or a laptop, often on the day of the loss, with photos taken at the scene. Customers have no training, and most file one claim in several years. Claims handlers review flagged claims during office hours.",
    ),
    (
        "concept",
        "4.1",
        "Online claims takes each claim on the web, scores it for fraud, and releases payment for a simple claim with no person in the loop.",
    ),
    (
        "concept",
        "4.3",
        "Native apps first: rejected, because they reach fewer customers in the first year. A partner's claims portal: rejected, because we then do not control the fraud check. We chose Web first, native apps later.",
    ),
];

/// Lay each section out in rows, and draw the relationships whose ends
/// share a section. `placed` is (element key, section) pairs.
fn layout(
    model: &mut Model,
    actor: &Actor,
    pack: &ScopePack,
    placed: &[(&str, &str)],
    ids: &HashMap<&str, ObjectId>,
    rels: &[ObjectId],
    prose: &dyn Fn(&str) -> &'static str,
) -> Result<(), ModelError> {
    let mut views = vec![];
    for def in &pack.sections {
        let Some(v) = design::section_view(model, actor, &def.id) else {
            continue;
        };
        let mut v: View = v.clone();
        v.documentation = prose(&def.id).to_string();
        let mut shapes: HashMap<ObjectId, ObjectId> = HashMap::new();
        let mine: Vec<&str> = placed
            .iter()
            .filter(|(_, sec)| *sec == def.id)
            .map(|(k, _)| *k)
            .collect();
        let per_row = if def.id == "logical" { 3 } else { 4 };
        // The canvas reads a part of how we work per row.
        let mut part_rows: Vec<&'static str> = vec![];
        // Ways and means read top down: what we do or have, then the
        // capabilities it builds.
        // Value streams read stages over capabilities, and the roadmap
        // plateaus over the work that reaches them.
        let layered = matches!(def.id.as_str(), "ways" | "means" | "streams" | "transition");
        let mut in_row: HashMap<usize, usize> = HashMap::new();
        let lower = |key: &&str| -> Result<bool, ModelError> {
            Ok(matches!(
                model.get(actor, &ids[key])?.ty.local_name(),
                "Capability" | "WorkPackage" | "Deliverable"
            ))
        };
        let mut upper: usize = 0;
        for key in &mine {
            if !lower(key)? {
                upper += 1;
            }
        }
        let top_rows = upper.div_ceil(4).max(1);
        for (i, key) in mine.iter().enumerate() {
            let (col, row) = if def.id == "canvas" {
                let c = model.get(actor, &ids[key])?;
                let part = crate::surface::part_of(c).unwrap_or("other");
                let row = match part_rows.iter().position(|p| *p == part) {
                    Some(r) => r,
                    None => {
                        part_rows.push(part);
                        part_rows.len() - 1
                    }
                };
                let c = in_row.entry(row).or_default();
                *c += 1;
                ((*c - 1) as f64, row as f64)
            } else if layered {
                let r = usize::from(lower(key)?);
                // Four to a row, the lower layer starting below the upper.
                let c = in_row.entry(r).or_default();
                *c += 1;
                let (col, wrap) = ((*c - 1) % 4, (*c - 1) / 4);
                (col as f64, (r * top_rows + wrap) as f64)
            } else {
                ((i % per_row) as f64, (i / per_row) as f64)
            };
            let at = Point {
                x: 40.0 + col * 180.0,
                y: 40.0 + row * 120.0,
            };
            let id = &ids[key];
            let shape = put_shape(&mut v, id, at, DEFAULT_SIZE, None).map_err(|e| {
                ModelError::InvalidView {
                    view: v.id.clone(),
                    reason: e.to_string(),
                }
            })?;
            shapes.insert(id.clone(), shape);
        }
        for r in rels {
            let c = model.get(actor, r)?;
            let e = c.endpoints.as_ref().expect("relationship");
            if let (Some(s), Some(t)) = (shapes.get(&e.source), shapes.get(&e.target)) {
                put_line(&mut v, s, t, r).map_err(|e| ModelError::InvalidView {
                    view: v.id.clone(),
                    reason: e.to_string(),
                })?;
            }
        }
        views.push(Command::ReplaceView(Box::new(v)));
    }
    model.apply(actor, views)
}

/// A relationship the metamodel allows between the two types. The sample
/// never falls back to a looser link: a wrong kind here is a bug.
fn legal(
    model: &Model,
    kind: &str,
    source: &motif_meta::TypeRef,
    target: &motif_meta::TypeRef,
) -> motif_meta::TypeRef {
    let ty = motif_archimate::t(&format!("{kind}Relationship"));
    assert!(
        model
            .registry()
            .allowed_relations(source, target)
            .contains(&ty),
        "{kind} is not allowed from {} to {}",
        source.local_name(),
        target.local_name()
    );
    ty
}

const VISION: &str = "We exist to put customers back on their feet quickly after a loss. Our vision is to be The insurer customers recommend after a claim, and we will get there by keeping to Make every claim simple, quick and fair.";

/// Strategy on a Page for the same insurer, joined to the design: it shares
/// the design's goals, so the strategy and the HLD answer to one model.
fn add_strategy(model: &mut Model, actor: &Actor) -> Result<(), ModelError> {
    use crate::design::{HORIZON, SWOT};
    let pack = crate::pack::scope_pack("soap").expect("built-in strategy scope");
    let start = design::start(model, actor, &pack, "", "", &["invest".to_string()]);
    model.apply(actor, start)?;

    let mut els = vec![
        el(
            "v1",
            "Goal",
            "The insurer customers recommend after a claim",
            "vision",
            "confirmed",
        ),
        el(
            "v2",
            "Driver",
            "Make every claim simple, quick and fair",
            "vision",
            "confirmed",
        ),
        El {
            doc: "Nothing we build may make a claim harder for someone who cannot use a phone.",
            ..el(
                "v3",
                "Principle",
                "Nobody left behind",
                "vision",
                "proposed",
            )
        },
    ];
    for (k, q, n) in [
        ("s1", "Strength", "Trusted brand in home insurance"),
        ("s2", "Strength", "Experienced claims handlers"),
        ("s3", "Weakness", "Claims take nine days on average"),
        ("s4", "Weakness", "Paper-based claim intake"),
        (
            "s5",
            "Opportunity",
            "Customers expect to claim from their phone",
        ),
        (
            "s6",
            "Opportunity",
            "Photo-based damage assessment is mature",
        ),
        (
            "s7",
            "Threat",
            "Digital-first insurers winning younger customers",
        ),
        ("s8", "Threat", "Rising fraud in online claims"),
    ] {
        els.push(El {
            props: vec![(SWOT, q)],
            ..el(k, "Assessment", n, "swot", "confirmed")
        });
    }
    els.push(El {
        props: vec![
            (MEASURE, "Claims started online"),
            (BASELINE, "0%"),
            (TARGET, "60%"),
            (OWNER, "Claims director"),
        ],
        ..el("e1", "Goal", "Digitise claim intake", "ends", "confirmed")
    });
    els.push(El {
        props: vec![(MEASURE, "Handlers trained"), (TARGET, "All by Q3")],
        ..el(
            "e2",
            "Goal",
            "Handlers skilled in digital assessment",
            "ends",
            "proposed",
        )
    });
    for (k, t, n) in [
        ("w1", "CourseOfAction", "Online claims programme"),
        ("w2", "CourseOfAction", "Digital assessment training"),
        ("w3", "Capability", "Claims management"),
        ("w4", "Capability", "Fraud detection"),
        ("w5", "Capability", "Customer communication"),
    ] {
        els.push(el(k, t, n, "ways", "proposed"));
    }
    for (k, n) in [("m1", "Claims handlers"), ("m2", "Claims budget 2027")] {
        els.push(el(k, "Resource", n, "means", "proposed"));
    }
    for (k, t, n, h) in [
        ("p1", "WorkPackage", "Claim portal pilot", "Now"),
        ("p2", "WorkPackage", "Handler training", "Now"),
        ("p3", "Deliverable", "Claim portal live", "Next"),
        ("p4", "WorkPackage", "Fraud scoring", "Next"),
        ("p5", "WorkPackage", "Retire paper intake", "Later"),
    ] {
        els.push(El {
            props: vec![(HORIZON, h)],
            ..el(k, t, n, "roadmap", "proposed")
        });
    }

    let mut ids: HashMap<&str, ObjectId> = HashMap::new();
    // The HLD's goals, shared with the strategy's ends.
    for (k, name) in [
        ("g1", "Settle simple claims faster"),
        ("g2", "Customers trust the process"),
        ("g3", "Keep fraud losses low"),
    ] {
        if let Some(c) = model.visible(actor).find(|c| c.name == name) {
            ids.insert(k, c.id.clone());
        }
    }
    let mut ty_of: HashMap<ObjectId, motif_meta::TypeRef> = ids
        .values()
        .filter_map(|id| {
            model
                .get(actor, id)
                .ok()
                .map(|c| (id.clone(), c.ty.clone()))
        })
        .collect();
    let mut commands = vec![];
    for e in &els {
        let mut c = Concept::element(motif_archimate::t(e.ty), e.name);
        c.documentation = e.doc.to_string();
        c.properties = std::iter::once((STATUS, e.status))
            .chain(e.props.iter().copied())
            .map(|(k, v)| Property {
                key: k.to_string(),
                value: v.to_string(),
            })
            .collect();
        ids.insert(e.key, c.id.clone());
        ty_of.insert(c.id.clone(), c.ty.clone());
        commands.push(Command::Create(Box::new(c)));
    }
    // "Digital-first insurers winning younger customers" is left unanswered
    // on purpose, so the partner has a gap to point at.
    let links: &[(&str, &str, &str)] = &[
        ("s3", "g1", "Influence"),
        ("s4", "e1", "Influence"),
        ("s8", "g3", "Influence"),
        ("v2", "v1", "Influence"),
        ("w1", "e1", "Realization"),
        ("w1", "g1", "Realization"),
        ("w2", "e2", "Realization"),
        // Capabilities realise the courses of action that build them.
        ("w3", "w1", "Realization"),
        ("w5", "w1", "Realization"),
        ("w4", "w2", "Realization"),
        ("m1", "w3", "Assignment"),
        ("m2", "w3", "Assignment"),
        ("p1", "p3", "Realization"),
        ("p1", "p4", "Triggering"),
        ("p4", "p5", "Triggering"),
    ];
    let mut rels = vec![];
    for (s, t, kind) in links {
        let (Some(s), Some(t)) = (ids.get(s), ids.get(t)) else {
            continue;
        };
        let ty = legal(model, kind, &ty_of[s], &ty_of[t]);
        let r = Concept::relationship(ty, s.clone(), t.clone());
        rels.push(r.id.clone());
        commands.push(Command::Create(Box::new(r)));
    }
    model.apply(actor, commands)?;

    let mut placed: Vec<(&str, &str)> = els.iter().map(|e| (e.key, e.section)).collect();
    for k in ["g1", "g2", "g3"] {
        if ids.contains_key(k) {
            placed.insert(placed.len().min(11), (k, "ends"));
        }
    }
    // The means show the capability they are assigned to.
    placed.push(("w3", "means"));
    let placed: Vec<(&str, &str)> = placed
        .into_iter()
        .filter(|(k, _)| ids.contains_key(k))
        .collect();
    layout(model, actor, &pack, &placed, &ids, &rels, &|id| match id {
        "vision" => VISION,
        _ => "",
    })
}

const DRIVERS: &str = "The operating model must deliver Settle simple claims faster, Digitise claim intake and Keep fraud losses low, all set in the strategy. Design principles: Digital by default, a person on call; Check fraud before money moves; One team owns each claim.";

/// A Target Operating Model for the same insurer, on the same model: its
/// goals and capabilities are the strategy's, and its roadmap reuses the
/// strategy's work packages, so one change shows in all three scopes.
fn add_tom(model: &mut Model, actor: &Actor) -> Result<(), ModelError> {
    use crate::design::{LEVEL, LEVEL_TARGET, STATE, TODAY_NOTE, TOM_PART};
    let pack = crate::pack::scope_pack("tom").expect("built-in TOM scope");
    let start = design::start(model, actor, &pack, "", "", &["units".to_string()]);
    model.apply(actor, start)?;

    // Elements already in the HLD and the strategy, by name.
    let mut ids: HashMap<&str, ObjectId> = HashMap::new();
    for (k, name) in [
        ("g1", "Settle simple claims faster"),
        ("g3", "Keep fraud losses low"),
        ("e1", "Digitise claim intake"),
        ("e2", "Handlers skilled in digital assessment"),
        ("cm", "Claims management"),
        ("fd", "Fraud detection"),
        ("cc", "Customer communication"),
        ("a1", "Submit claim"),
        ("a2", "Assess claim"),
        ("a3", "Score fraud risk"),
        ("a4", "Approve payment"),
        ("cs", "Claim store"),
        ("oc", "Online claims"),
        ("fs", "Fraud scoring"),
        ("p1", "Claim portal pilot"),
        ("p2", "Handler training"),
        ("p5", "Retire paper intake"),
    ] {
        let found = model
            .visible(actor)
            .filter(|c| c.endpoints.is_none() && c.name == name)
            // Fraud scoring is both an application part and a work package.
            .find(|c| k != "fs" || c.ty.local_name() == "ApplicationComponent")
            .map(|c| c.id.clone());
        if let Some(id) = found {
            ids.insert(k, id);
        }
    }
    if let Some(c) = model
        .visible(actor)
        .find(|c| c.name == "Fraud scoring" && c.ty.local_name() == "WorkPackage")
    {
        ids.insert("p4", c.id.clone());
    }

    let mut els = vec![];
    for (k, n) in [
        ("pr1", "Digital by default, a person on call"),
        ("pr2", "Check fraud before money moves"),
        ("pr3", "One team owns each claim"),
    ] {
        els.push(el(k, "Principle", n, "drivers", "proposed"));
    }
    for (k, n) in [
        ("vs1", "Report the claim"),
        ("vs2", "Assess the damage"),
        ("vs3", "Decide and pay"),
        ("vs4", "Recover and learn"),
    ] {
        els.push(el(k, "ValueStream", n, "streams", "confirmed"));
    }
    for (k, n) in [
        ("da", "Damage assessment"),
        ("pay", "Payment"),
        ("sm", "Supplier management"),
    ] {
        els.push(el(k, "Capability", n, "streams", "proposed"));
    }
    let today = |k, t, n, part| El {
        props: vec![(STATE, "today"), (TOM_PART, part)],
        ..el(k, t, n, "canvas", "confirmed")
    };
    els.push(today(
        "o1",
        "BusinessCollaboration",
        "Central claims team",
        "organisation",
    ));
    els.push(today("o2", "BusinessRole", "Generalist handlers", "people"));
    els.push(today(
        "o3",
        "Location",
        "Three regional offices",
        "locations",
    ));
    els.push(today(
        "o4",
        "BusinessActor",
        "Loss adjuster network",
        "partners",
    ));
    els.push(today(
        "o5",
        "Representation",
        "Monthly claims report",
        "governance",
    ));
    for (k, t, n) in [
        ("t1", "BusinessCollaboration", "Digital claims hub"),
        ("t2", "BusinessCollaboration", "Fraud unit"),
        ("t3", "BusinessRole", "Handlers skilled in photo assessment"),
        ("t4", "Location", "One hub, handlers working remotely"),
        ("t5", "BusinessActor", "Photo-assessment provider"),
    ] {
        els.push(el(k, t, n, "canvas", "proposed"));
    }
    els.push(El {
        props: vec![(TOM_PART, "governance")],
        ..el(
            "t6",
            "BusinessCollaboration",
            "Weekly claims performance board",
            "canvas",
            "proposed",
        )
    });
    for (k, n) in [
        ("pl1", "Today"),
        ("pl2", "Pilot, mid 2027"),
        ("pl3", "Target, 2028"),
    ] {
        els.push(el(k, "Plateau", n, "transition", "confirmed"));
    }
    els.push(el(
        "w6",
        "WorkPackage",
        "Digital payments",
        "transition",
        "proposed",
    ));
    els.push(el(
        "w7",
        "WorkPackage",
        "Partner onboarding",
        "transition",
        "placeholder",
    ));

    let mut ty_of: HashMap<ObjectId, motif_meta::TypeRef> = ids
        .values()
        .filter_map(|id| {
            model
                .get(actor, id)
                .ok()
                .map(|c| (id.clone(), c.ty.clone()))
        })
        .collect();
    let mut commands = vec![];
    for e in &els {
        let mut c = Concept::element(motif_archimate::t(e.ty), e.name);
        c.documentation = e.doc.to_string();
        c.properties = std::iter::once((STATUS, e.status))
            .chain(e.props.iter().copied())
            .map(|(k, v)| Property {
                key: k.to_string(),
                value: v.to_string(),
            })
            .collect();
        ids.insert(e.key, c.id.clone());
        ty_of.insert(c.id.clone(), c.ty.clone());
        commands.push(Command::Create(Box::new(c)));
    }
    // What the strategy's elements answer in the TOM: levels, canvas
    // parts and plateaus, set on the shared elements themselves.
    let shared: &[(&str, &[(&str, &str)])] = &[
        ("cm", &[(LEVEL, "2"), (LEVEL_TARGET, "4")]),
        ("fd", &[(LEVEL, "2"), (LEVEL_TARGET, "4")]),
        ("cc", &[(LEVEL, "2"), (LEVEL_TARGET, "4")]),
        ("e2", &[(TOM_PART, "people")]),
        ("oc", &[(TOM_PART, "technology")]),
    ];
    let new_levels: &[(&str, &str, &str)] =
        &[("da", "1", "4"), ("pay", "3", "4"), ("sm", "2", "3")];
    model.apply(actor, commands)?;
    let mut commands = vec![];
    for (k, props) in shared {
        let Some(id) = ids.get(k) else { continue };
        let c = model.get(actor, id)?;
        let mut p = c.properties.clone();
        for (key, v) in props.iter() {
            p = with_prop(&p, key, v);
        }
        commands.push(Command::SetProperties {
            id: id.clone(),
            properties: p,
        });
    }
    for (k, a, b) in new_levels {
        let c = model.get(actor, &ids[k])?;
        let p = with_prop(&with_prop(&c.properties, LEVEL, a), LEVEL_TARGET, b);
        commands.push(Command::SetProperties {
            id: ids[k].clone(),
            properties: p,
        });
    }
    // Damage assessment is left with no work on purpose, so the partner has
    // a gap to point at.
    let links: &[(&str, &str, &str)] = &[
        ("cc", "vs1", "Serving"),
        ("cm", "vs1", "Serving"),
        ("da", "vs2", "Serving"),
        ("fd", "vs2", "Serving"),
        ("cm", "vs3", "Serving"),
        ("pay", "vs3", "Serving"),
        ("fd", "vs3", "Serving"),
        ("sm", "vs4", "Serving"),
        ("cm", "vs4", "Serving"),
        ("vs1", "vs2", "Triggering"),
        ("vs2", "vs3", "Triggering"),
        ("vs3", "vs4", "Triggering"),
        ("pl1", "pl2", "Triggering"),
        ("pl2", "pl3", "Triggering"),
        ("p1", "cm", "Realization"),
        ("p1", "cc", "Realization"),
        ("p4", "fd", "Realization"),
        ("w6", "pay", "Realization"),
        ("w7", "sm", "Realization"),
        ("pr2", "g3", "Realization"),
        // Each piece of work realises the plateau it lands in.
        ("p1", "pl2", "Realization"),
        ("p2", "pl2", "Realization"),
        ("p4", "pl3", "Realization"),
        ("p5", "pl3", "Realization"),
        ("w6", "pl3", "Realization"),
    ];
    let mut rels = vec![];
    for (s, t, kind) in links {
        let (Some(s), Some(t)) = (ids.get(s), ids.get(t)) else {
            continue;
        };
        let ty = legal(model, kind, &ty_of[s], &ty_of[t]);
        let r = Concept::relationship(ty, s.clone(), t.clone());
        rels.push(r.id.clone());
        commands.push(Command::Create(Box::new(r)));
    }
    model.apply(actor, commands)?;

    let mut placed: Vec<(&str, &str)> = vec![];
    for k in ["g1", "e1", "g3"] {
        placed.push((k, "drivers"));
    }
    placed.extend(
        els.iter()
            .filter(|e| e.section == "drivers")
            .map(|e| (e.key, e.section)),
    );
    for k in [
        "vs1", "vs2", "vs3", "vs4", "cc", "cm", "da", "fd", "pay", "sm",
    ] {
        placed.push((k, "streams"));
    }
    for k in ["cm", "fd", "cc", "da", "pay", "sm"] {
        placed.push((k, "capabilities"));
    }
    for k in [
        "vs1", "vs2", "vs3", "vs4", "o1", "t1", "t2", "o2", "t3", "e2", "a1", "a2", "a3", "a4",
        "cs", "oc", "fs", "o3", "t4", "o4", "t5", "o5", "t6", "g1", "g3",
    ] {
        placed.push((k, "canvas"));
    }
    for k in ["pl1", "pl2", "pl3", "p1", "p2", "w7", "p4", "p5", "w6"] {
        placed.push((k, "transition"));
    }
    let placed: Vec<(&str, &str)> = placed
        .into_iter()
        .filter(|(k, _)| ids.contains_key(k))
        .collect();
    layout(model, actor, &pack, &placed, &ids, &rels, &|id| match id {
        "drivers" => DRIVERS,
        _ => "",
    })?;
    // Today, in words, where the canvas has nothing modelled.
    if let Some(v) = design::section_view(model, actor, "canvas") {
        let mut v = v.clone();
        for (part, note) in [
            ("value", "Phone and post, nine days"),
            ("process", "Paper intake, manual assessment"),
            ("information", "Paper file per claim"),
            ("technology", "Claims ledger only"),
        ] {
            v.properties = with_prop(&v.properties, &format!("{TODAY_NOTE}{part}"), note);
        }
        model.apply(actor, vec![Command::ReplaceView(Box::new(v))])?;
    }
    Ok(())
}

/// The design set: the sample is about the whole Online claims system,
/// made of three parts. It owes an HLA and a Low-Level Design for the
/// system (D2, as TARS asks), and a second LLD for Fraud scoring, which a
/// partner team builds. The LLDs read the same elements as the HLA, plus
/// the products and images that realise them.
fn add_set(model: &mut Model, actor: &Actor) -> Result<(), ModelError> {
    let find = |m: &Model, name: &str| {
        m.visible(actor)
            .find(|c| {
                c.name == name
                    && c.endpoints.is_none()
                    && matches!(c.ty.local_name(), "ApplicationComponent" | "DataObject")
            })
            .map(|c| c.id.clone())
    };
    let mut commands = vec![];
    let mut make = |ty: &str, name: &str, status: &str, props: &[(&str, &str)]| {
        let mut c = Concept::element(motif_archimate::t(ty), name);
        c.properties = std::iter::once((STATUS, status))
            .chain(props.iter().copied())
            .map(|(k, v)| Property {
                key: k.to_string(),
                value: v.to_string(),
            })
            .collect();
        let id = c.id.clone();
        commands.push(Command::Create(Box::new(c)));
        id
    };
    let system = make(
        "ApplicationComponent",
        "Online claims system",
        "confirmed",
        &[],
    );
    let rules = make("ApplicationComponent", "Fraud rules", "proposed", &[]);
    let risk = make("ApplicationComponent", "Risk model", "proposed", &[]);
    let cluster = make("Node", "Claims cluster (OpenShift 4.16)", "proposed", &[]);
    let pg = make(
        "SystemSoftware",
        "PostgreSQL 16",
        "confirmed",
        &[
            ("motif:adr", "ADR-004"),
            ("motif:rejected", "MongoDB, Oracle"),
        ],
    );
    let kafka = make(
        "SystemSoftware",
        "Kafka 3.7",
        "proposed",
        &[("motif:adr", "ADR-006")],
    );
    let intake_img = make("Artifact", "claim-intake image 2.4", "proposed", &[]);
    let fraud_img = make("Artifact", "fraud-scoring image 1.9", "proposed", &[]);
    let schema = make("Artifact", "claims schema v3", "proposed", &[]);
    let (Some(intake), Some(fraud), Some(notify), Some(store)) = (
        find(model, "Claim intake"),
        find(model, "Fraud scoring"),
        find(model, "Notifications"),
        find(model, "Claim store"),
    ) else {
        return Ok(());
    };
    let mut rel = |s: &ObjectId, t: &ObjectId, kind: &str| {
        let r = Concept::relationship(
            motif_archimate::t(&format!("{kind}Relationship")),
            s.clone(),
            t.clone(),
        );
        commands.push(Command::Create(Box::new(r)));
    };
    for part in [&intake, &fraud, &notify] {
        rel(&system, part, "Composition");
    }
    rel(&fraud, &rules, "Composition");
    rel(&fraud, &risk, "Composition");
    rel(&intake_img, &intake, "Realization");
    rel(&fraud_img, &fraud, "Realization");
    rel(&schema, &store, "Realization");
    rel(&cluster, &pg, "Composition");
    rel(&cluster, &kafka, "Composition");
    rel(&cluster, &intake_img, "Assignment");
    rel(&cluster, &fraud_img, "Assignment");
    rel(&pg, &schema, "Assignment");
    model.apply(actor, commands)?;

    let d = Design::read(model).expect("sample design");
    let mut c = vec![crate::set::set_system(model, Some(&system))];
    model.apply(actor, std::mem::take(&mut c))?;
    let d = Design {
        system: Some(system.clone()),
        ..d
    };
    let modules: Vec<String> = ["M1", "M2", "M3", "M4", "M7", "M10", "M11", "M12", "M13"]
        .map(String::from)
        .to_vec();
    model.apply(actor, crate::set::set_modules(model, actor, &d, &modules))?;
    let d = Design::read(model).expect("sample design");
    model.apply(
        actor,
        crate::set::add_output(model, actor, &d, "lld", None, None),
    )?;
    let d = Design::read(model).expect("sample design");
    model.apply(
        actor,
        crate::set::add_output(
            model,
            actor,
            &d,
            "lld",
            Some(&fraud),
            Some("a partner team builds Fraud scoring"),
        ),
    )?;
    // Some of what the LLD states so far.
    let mut words = vec![];
    for (key, item, text) in [
        ("lld/realise", "2.1", "This design makes real Claim intake, Notifications and the Claim store from the High-Level Architecture. Fraud scoring has its own Low-Level Design."),
        ("lld/realise", "2.3", "RR-01 Claim intake: met, a claim is stored within one minute. Degraded: photos over 20 MB are cut to 20 MB. Trade: lower upload cost. Rejected: a separate photo service. ADR-005."),
        ("lld.fraud-scoring/realise", "2.1", "This design makes real Fraud scoring and its two parts, Fraud rules and Risk model."),
    ] {
        if let Some(v) = design::section_view(model, actor, key) {
            words.push(design::set_item_words(v, item, text));
        }
    }
    model.apply(actor, words)
}
