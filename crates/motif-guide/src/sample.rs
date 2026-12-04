//! A worked sample: ArchiSurance online claims as a High-Level Design, the
//! Open Group's teaching case, part way through. It shows every kind of
//! partner check, so the window has something honest to say.

use crate::design::{
    self, with_prop, BASELINE, EVIDENCE, MEASURE, OWNER, PRIORITY, RACI, STATUS, TARGET, VERIFY,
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
        el("cust", "BusinessActor", "Customer", "purpose", "proposed"),
        el(
            "svc",
            "BusinessService",
            "Online claims",
            "purpose",
            "proposed",
        ),
        el(
            "con1",
            "Constraint",
            "Motor and broker-submitted claims",
            "purpose",
            "proposed",
        ),
        el(
            "st1",
            "Stakeholder",
            "Customer",
            "stakeholders",
            "confirmed",
        ),
        el(
            "st2",
            "Stakeholder",
            "Claims handler",
            "stakeholders",
            "confirmed",
        ),
        el(
            "st3",
            "Stakeholder",
            "Fraud analyst",
            "stakeholders",
            "confirmed",
        ),
        el(
            "st4",
            "Stakeholder",
            "Finance director",
            "stakeholders",
            "confirmed",
        ),
        el(
            "c1",
            "Assessment",
            "Claim decided quickly and fairly",
            "stakeholders",
            "confirmed",
        ),
        el(
            "c2",
            "Assessment",
            "Less rekeying of claim details",
            "stakeholders",
            "confirmed",
        ),
        el(
            "c3",
            "Assessment",
            "Catch fraud before money leaves",
            "stakeholders",
            "confirmed",
        ),
        el(
            "c4",
            "Assessment",
            "Fraud losses stay predictable",
            "stakeholders",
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
                "goals",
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
                "goals",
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
                "goals",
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
            ..el(
                KEYS[i],
                "Requirement",
                NAMES[i],
                "requirements",
                "confirmed",
            )
        });
    }
    for (k, n) in [
        ("ro1", "Customer"),
        ("ro2", "Claims handler"),
        ("ro3", "Fraud analyst"),
        ("ro4", "Finance"),
    ] {
        v.push(el(k, "BusinessRole", n, "roles", "confirmed"));
    }
    for (k, n) in [
        ("a1", "Submit claim"),
        ("a2", "Assess claim"),
        ("a3", "Score fraud risk"),
        ("a4", "Approve payment"),
    ] {
        v.push(el(k, "BusinessProcess", n, "roles", "confirmed"));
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
            "decisions",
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

const PURPOSE: &str = "Today a Customer reports a claim by phone or post, and a simple claim takes about nine days to settle. This design adds Online claims: file a home or travel claim with photos, follow it as it moves, and get simple claims paid within two days. Out of scope: Motor and broker-submitted claims.";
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
        "purpose" => PURPOSE,
        "logical" => LOGICAL,
        "decisions" => DECISIONS,
        _ => "",
    })
}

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
        // Ways and means read top down: what we do or have, then the
        // capabilities it builds.
        let layered = matches!(def.id.as_str(), "ways" | "means");
        let mut in_row: HashMap<usize, usize> = HashMap::new();
        for (i, key) in mine.iter().enumerate() {
            let (col, row) = if layered {
                let ty = model.get(actor, &ids[key])?.ty.local_name().to_string();
                let r = usize::from(ty == "Capability");
                let c = in_row.entry(r).or_default();
                *c += 1;
                ((*c - 1) as f64, r as f64)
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
        ("s3", "g1", "Association"),
        ("s4", "e1", "Association"),
        ("s8", "g3", "Association"),
        ("v2", "v1", "Influence"),
        ("w1", "e1", "Realization"),
        ("w1", "g1", "Realization"),
        ("w2", "e2", "Realization"),
        ("w1", "w3", "Realization"),
        ("w1", "w5", "Realization"),
        ("w2", "w4", "Realization"),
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
        // Where the language does not allow the link, say only that the
        // two are related.
        let ty = motif_archimate::t(&format!("{kind}Relationship"));
        let ty = {
            let (st, tt) = (&ty_of[s], &ty_of[t]);
            if model.registry().allowed_relations(st, tt).contains(&ty) {
                ty
            } else {
                motif_archimate::t("AssociationRelationship")
            }
        };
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
