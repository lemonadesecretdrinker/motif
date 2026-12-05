//! The design partner's rule-based checks: what is missing, unanswered or
//! above the commitment line, each with a one-click fix where one is safe.
//! A language model adds drafts and advice on top of these; the rules run
//! without one.

use crate::design::{self, prop, Design, Section, Status, OWNER, PRIORITY, RACI, TARGET, VERIFY};
use crate::pack::{ScopePack, Surface};
use crate::prose::guard_hits;
use motif_model::security::Actor;
use motif_model::{Command, Concept, Model, ObjectId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    /// Something owed is missing.
    Gap,
    /// A rule the design breaks.
    Check,
    /// Only a named owner can answer it.
    Owner,
    /// The L2 guard rule.
    Guard,
    /// Another scope this one builds on.
    Depends,
    /// Words that break the design's Simplified Technical English rules.
    Writing,
}

impl CardKind {
    pub fn label(self) -> &'static str {
        match self {
            CardKind::Gap => "Gap",
            CardKind::Check => "Check",
            CardKind::Owner => "Owner",
            CardKind::Guard => "Guard rule",
            CardKind::Depends => "Depends on",
            CardKind::Writing => "STE",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fix {
    /// Show the section.
    GoTo(String),
    /// Add a scope to the design (the app opens it to start).
    AddScope(String),
    /// Swap a section's words for their simpler STE forms.
    Simplify(String),
    /// Set a property on an element.
    Set {
        element: ObjectId,
        key: String,
        value: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    pub fix: Fix,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub kind: CardKind,
    /// The section it is about.
    pub section: Option<String>,
    pub title: String,
    pub body: String,
    pub actions: Vec<Action>,
}

/// The commands a fix makes; none for fixes that only move the reader.
pub fn fix_commands(model: &Model, actor: &Actor, fix: &Fix) -> Vec<Command> {
    match fix {
        Fix::GoTo(_) | Fix::AddScope(_) => vec![],
        Fix::Simplify(section) => {
            let Some(d) = Design::read(model) else {
                return vec![];
            };
            design::section_view(model, actor, section)
                .map(|v| {
                    let text = d.rules().simplify(&v.documentation);
                    if text == v.documentation {
                        vec![]
                    } else {
                        vec![design::set_prose(v, &text)]
                    }
                })
                .unwrap_or_default()
        }
        Fix::Set {
            element,
            key,
            value,
        } => model
            .get(actor, element)
            .map(|c| vec![design::set_prop(c, key, value)])
            .unwrap_or_default(),
    }
}

fn lower(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_lowercase().chain(c).collect())
        .unwrap_or_default()
}

fn is(c: &Concept, local: &str) -> bool {
    c.ty.local_name() == local
}

fn goto(section: &Section<'_>, label: &str) -> Action {
    Action {
        label: label.to_string(),
        fix: Fix::GoTo(section.plan.def.id.clone()),
    }
}

/// The scopes a scope builds on: (scope id, name, why).
fn builds_on(scope: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    match scope {
        "tom" => vec![(
            "soap",
            "Strategy",
            "An operating model needs goals and a capability map to aim at. Adding the Strategy scope on this model gives it the full set, and the SWOT behind them.",
        )],
        _ => vec![],
    }
}

/// Every check on a design, in section order.
pub fn checks(
    model: &Model,
    actor: &Actor,
    pack: &ScopePack,
    design: &Design,
    pro: bool,
) -> Vec<Card> {
    let sections = design::sections(model, actor, pack, design);
    let mut cards = vec![];
    let in_design: Vec<&ObjectId> = design::design_elements(&sections)
        .iter()
        .map(|c| &c.id)
        .collect();
    let related = |a: &ObjectId, pred: &dyn Fn(&Concept) -> bool| -> Vec<ObjectId> {
        model
            .relationships_of(a)
            .filter_map(|r| {
                let e = r.endpoints.as_ref()?;
                let other = if &e.source == a { &e.target } else { &e.source };
                let c = model.get(actor, other).ok()?;
                pred(c).then(|| c.id.clone())
            })
            .collect()
    };
    // A scope that builds on another says so first.
    for (needs, name, why) in builds_on(&pack.id) {
        if !design.scopes().iter().any(|x| x == needs) {
            cards.push(Card {
                kind: CardKind::Depends,
                section: sections
                    .iter()
                    .find(|s| s.plan.owed())
                    .map(|s| s.plan.def.id.clone()),
                title: format!(
                    "A {} builds on a {}",
                    pack.short_name(),
                    name.to_lowercase()
                ),
                body: why.to_string(),
                actions: vec![Action {
                    label: format!("Add the {name} scope"),
                    fix: Fix::AddScope(needs.to_string()),
                }],
            });
        }
    }
    for s in sections.iter().filter(|s| s.plan.owed()) {
        let def = s.plan.def;
        let n = s.plan.number.unwrap_or_default();
        if s.view.is_none() {
            cards.push(Card {
                kind: CardKind::Gap,
                section: Some(def.id.clone()),
                title: format!("§{n} {} has no page yet", def.title),
                body: "Your tailoring answers now owe this section. Start it to write it.".into(),
                actions: vec![],
            });
            continue;
        }
        // What the method says the section must contain, item by item.
        for a in s.answers() {
            let item = a.item;
            if !a.stated() {
                let mut body = item.ask.join(" ");
                if !item.good.is_empty() {
                    body.push_str(&format!(" Good enough: {}", item.good));
                }
                cards.push(Card {
                    kind: CardKind::Gap,
                    section: Some(def.id.clone()),
                    title: format!("{} {} is not stated", item.reference, item.title),
                    body,
                    actions: vec![goto(s, "Go to it")],
                });
            }
            for line in crate::publish::missing_lines(&a) {
                cards.push(Card {
                    kind: CardKind::Check,
                    section: Some(def.id.clone()),
                    title: format!("{} {}: {}", item.reference, item.title, lower(&line)),
                    body: if item.good.is_empty() {
                        item.purpose.clone()
                    } else {
                        item.good.clone()
                    },
                    actions: vec![goto(s, "Go to it")],
                });
            }
        }
        if s.is_empty() && !s.items.is_empty() {
            continue;
        }
        if s.is_empty() {
            cards.push(Card {
                kind: CardKind::Gap,
                section: Some(def.id.clone()),
                title: format!("§{n} {} is still empty", def.title),
                body: def.ask.get(pro).to_string(),
                actions: vec![goto(s, "Go to it")],
            });
            continue;
        }
        for (surface, sub) in s.surfaces() {
            let s = &sub;
            match surface {
                Surface::Concerns => {
                    for concern in s.elements.iter().filter(|c| is(c, "Assessment")) {
                        let who: Vec<String> = related(&concern.id, &|c| is(c, "Stakeholder"))
                            .iter()
                            .filter_map(|id| model.get(actor, id).ok().map(|c| c.name.clone()))
                            .collect();
                        let answered = !related(&concern.id, &|c| {
                            !is(c, "Stakeholder")
                                && !is(c, "Assessment")
                                && in_design.contains(&&c.id)
                        })
                        .is_empty();
                        if !answered {
                            let who = if who.is_empty() {
                                "Nobody yet".to_string()
                            } else {
                                who.join(", ")
                            };
                            cards.push(Card {
                                kind: CardKind::Gap,
                                section: Some(def.id.clone()),
                                title: format!("{who}: nothing answers \"{}\"", concern.name),
                                body: "A concern nothing in the design answers is either a gap or descoped. Relate it to the goal, requirement or part that answers it."
                                    .into(),
                                actions: vec![],
                            });
                        }
                    }
                }
                Surface::Goals => {
                    for goal in s
                        .elements
                        .iter()
                        .filter(|c| is(c, "Goal") || is(c, "Outcome"))
                    {
                        let target = prop(&goal.properties, TARGET);
                        let owner = prop(&goal.properties, OWNER);
                        match (target, owner) {
                            (None, Some(owner)) => cards.push(Card {
                                kind: CardKind::Owner,
                                section: Some(def.id.clone()),
                                title: format!(
                                    "Only the {owner} can set the target for \"{}\"",
                                    goal.name
                                ),
                                body: "Until they answer it stays a placeholder: blank is not yes."
                                    .into(),
                                actions: vec![],
                            }),
                            (_, None) => cards.push(Card {
                                kind: CardKind::Check,
                                section: Some(def.id.clone()),
                                title: format!("\"{}\" has no owner", goal.name),
                                body: "Every number needs someone who answers for it.".into(),
                                actions: vec![],
                            }),
                            _ => {}
                        }
                    }
                }
                Surface::Moscow => {
                    for r in s.elements.iter().filter(|c| is(c, "Requirement")) {
                        let must = prop(&r.properties, PRIORITY)
                            .is_some_and(|p| p.eq_ignore_ascii_case("must"));
                        if must && prop(&r.properties, VERIFY).is_none() {
                            let set = |label: &str, how: &str| Action {
                                label: label.to_string(),
                                fix: Fix::Set {
                                    element: r.id.clone(),
                                    key: VERIFY.into(),
                                    value: how.into(),
                                },
                            };
                            cards.push(Card {
                                kind: CardKind::Check,
                                section: Some(def.id.clone()),
                                title: format!("{} is a Must with no way to check it", r.name),
                                body: if pro {
                                    "Every Must needs a verification method.".into()
                                } else {
                                    "\"How do we know it works?\" Say how it will be checked."
                                        .into()
                                },
                                actions: vec![
                                    set("Verify by test", "Test"),
                                    set("By analysis", "Analysis"),
                                ],
                            });
                        }
                    }
                }
                Surface::Raci => {
                    for p in s
                        .elements
                        .iter()
                        .filter(|c| is(c, "BusinessProcess") || is(c, "BusinessFunction"))
                    {
                        let assigned = model.relationships_of(&p.id).any(|r| {
                            r.ty.local_name() == "AssignmentRelationship"
                                && r.endpoints.as_ref().is_some_and(|e| e.target == p.id)
                        });
                        let assignments: Vec<&Concept> = model
                            .relationships_of(&p.id)
                            .filter(|r| {
                                r.ty.local_name() == "AssignmentRelationship"
                                    && r.endpoints.as_ref().is_some_and(|e| e.target == p.id)
                            })
                            .collect();
                        let accountable = assignments
                            .iter()
                            .filter(|r| prop(&r.properties, RACI) == Some("A"))
                            .count();
                        let any_raci = assignments
                            .iter()
                            .any(|r| prop(&r.properties, RACI).is_some());
                        if assigned && any_raci && accountable != 1 {
                            let responsible = assignments
                                .iter()
                                .find(|r| prop(&r.properties, RACI) == Some("R"));
                            let actions = match (accountable, responsible) {
                                (0, Some(r)) => {
                                    let who = r
                                        .endpoints
                                        .as_ref()
                                        .and_then(|e| model.get(actor, &e.source).ok())
                                        .map(|c| c.name.clone())
                                        .unwrap_or_default();
                                    vec![Action {
                                        label: format!("Make {who} accountable"),
                                        fix: Fix::Set {
                                            element: r.id.clone(),
                                            key: RACI.into(),
                                            value: "A".into(),
                                        },
                                    }]
                                }
                                _ => vec![],
                            };
                            cards.push(Card {
                                kind: CardKind::Check,
                                section: Some(def.id.clone()),
                                title: format!(
                                    "{}: {}",
                                    p.name,
                                    if accountable == 0 {
                                        "nobody answers for it"
                                    } else {
                                        "more than one person answers for it"
                                    }
                                ),
                                body: "Each activity needs exactly one who answers for it (A). Without one, a miss has no one to answer for it."
                                    .into(),
                                actions,
                            });
                        }
                        if !assigned {
                            cards.push(Card {
                                kind: CardKind::Check,
                                section: Some(def.id.clone()),
                                title: format!("{}: nobody does it", p.name),
                                body: "Each activity needs a role assigned to it, and exactly one who answers for it."
                                    .into(),
                                actions: vec![],
                            });
                        }
                    }
                }
                Surface::Swot => {
                    // Each weakness and threat needs an answer: a goal, a course
                    // of action or a requirement related to it.
                    for c in s.elements.iter().filter(|c| {
                        matches!(
                            prop(&c.properties, crate::design::SWOT),
                            Some("Weakness") | Some("Threat")
                        )
                    }) {
                        let answered = !related(&c.id, &|o| {
                            [
                                "Goal",
                                "Outcome",
                                "CourseOfAction",
                                "Requirement",
                                "Principle",
                            ]
                            .iter()
                            .any(|t| is(o, t))
                        })
                        .is_empty();
                        if !answered {
                            let kind = prop(&c.properties, crate::design::SWOT).unwrap_or_default();
                            cards.push(Card {
                                kind: CardKind::Gap,
                                section: Some(def.id.clone()),
                                title: format!("No goal answers \"{}\"", c.name),
                                body: format!(
                                    "Each {} needs a response: a goal or course of action related to it, or a note that you accept it.",
                                    kind.to_lowercase()
                                ),
                                actions: vec![],
                            });
                        }
                    }
                }
                Surface::ValueStreams => {
                    let (stages, _) = crate::surface::value_streams(model, s);
                    for st in stages.iter().filter(|st| st.capabilities.is_empty()) {
                        cards.push(Card {
                            kind: CardKind::Gap,
                            section: Some(def.id.clone()),
                            title: format!("\"{}\" needs no capability yet", st.name),
                            body: if pro {
                                "Each stage is served by the capabilities it needs. Relate one to it."
                                    .into()
                            } else {
                                "What must we be able to do at this stage? Link the ability to it."
                                    .into()
                            },
                            actions: vec![],
                        });
                    }
                }
                Surface::Heatmap => {
                    for r in crate::surface::heatmap(model, actor, s) {
                        if r.today.is_none() || r.target.is_none() {
                            cards.push(Card {
                                kind: CardKind::Check,
                                section: Some(def.id.clone()),
                                title: format!(
                                    "\"{}\" has no level {}",
                                    r.name,
                                    if r.today.is_none() {
                                        "today"
                                    } else {
                                        "in the target"
                                    }
                                ),
                                body: "Score it from 1 to 5, so the gap can be seen.".into(),
                                actions: vec![goto(s, "Go to it")],
                            });
                        } else if r.open() {
                            let n = r.gap();
                            let mut actions = vec![];
                            if let Some(t) = sections.iter().find(|x| {
                                x.plan.owed()
                                    && x.surfaces().iter().any(|(f, _)| *f == Surface::Plateaus)
                            }) {
                                actions.push(goto(t, "Add the work package"));
                            }
                            actions.push(Action {
                                label: "Accept the gap".into(),
                                fix: Fix::Set {
                                    element: r.id.clone(),
                                    key: crate::design::GAP_ACCEPTED.into(),
                                    value: "Accepted for now".into(),
                                },
                            });
                            cards.push(Card {
                                kind: CardKind::Gap,
                                section: Some(def.id.clone()),
                                title: format!(
                                    "{} must rise {} level{}, and no work closes the gap",
                                    r.name,
                                    n,
                                    if n == 1 { "" } else { "s" }
                                ),
                                body: "Every capability gap needs a work package, or a note that you accept it.".into(),
                                actions,
                            });
                        }
                    }
                }
                Surface::Plateaus => {
                    let p = crate::surface::plateaus(model, s);
                    if p.plateaus.len() < 2 {
                        cards.push(Card {
                            kind: CardKind::Gap,
                            section: Some(def.id.clone()),
                            title: "The roadmap needs a start and an end".into(),
                            body: "Add plateaus for today and the target, and any steps between."
                                .into(),
                            actions: vec![],
                        });
                    }
                    let loose = p.work.last().map(Vec::len).unwrap_or(0);
                    if !p.plateaus.is_empty() && loose > 0 {
                        cards.push(Card {
                            kind: CardKind::Check,
                            section: Some(def.id.clone()),
                            title: format!(
                                "{loose} piece{} of work land{} in no plateau",
                                if loose == 1 { "" } else { "s" },
                                if loose == 1 { "s" } else { "" }
                            ),
                            body: "Drag each to the step it lands in.".into(),
                            actions: vec![goto(s, "Show me")],
                        });
                    }
                }
                _ => {}
            }
        }
        if def.guard {
            let mut text = s.prose().to_string();
            for c in &s.elements {
                text.push_str(". ");
                text.push_str(&c.name);
            }
            let hits = guard_hits(&text);
            if !hits.is_empty() {
                let quoted: Vec<String> = hits.iter().map(|h| format!("\"{h}\"")).collect();
                cards.push(Card {
                    kind: CardKind::Guard,
                    section: Some(def.id.clone()),
                    title: format!(
                        "{} product choice{} above the commitment line",
                        hits.len(),
                        if hits.len() == 1 { "" } else { "s" }
                    ),
                    body: format!(
                        "§{n} is {}, so {} belong in the LLD. Say what the part must be (persistent, transactional, encrypted at rest) and keep the products as L3 candidates.",
                        def.level,
                        quoted.join(", ")
                    ),
                    actions: vec![goto(s, "Show me")],
                });
            }
        }
        // The section's own words against the STE rules. Words the model
        // writes keep to them already.
        let found = design.rules().check(s.prose());
        if !found.is_empty() {
            let simpler = found.iter().any(|f| {
                matches!(
                    f.rule,
                    crate::ste::Rule::Word | crate::ste::Rule::Abbreviation
                ) && f.text != "etc."
            });
            let shown: Vec<String> = found
                .iter()
                .take(3)
                .map(|f| match &f.instead {
                    Some(i) => format!("{}: \"{}\", say \"{i}\"", f.rule.label(), f.text),
                    None => format!("{}: {}", f.rule.label(), f.text),
                })
                .collect();
            let more = found.len().saturating_sub(3);
            let mut actions = vec![];
            if simpler {
                actions.push(Action {
                    label: "Use the simpler words".into(),
                    fix: Fix::Simplify(def.id.clone()),
                });
            }
            actions.push(goto(s, "Go to it"));
            cards.push(Card {
                kind: CardKind::Writing,
                section: Some(def.id.clone()),
                title: format!(
                    "§{n} has {} thing{} to make simpler",
                    found.len(),
                    if found.len() == 1 { "" } else { "s" }
                ),
                body: format!(
                    "This design writes in Simplified Technical English at {}%. {}{}",
                    design.ste,
                    shown.join(". "),
                    if more > 0 {
                        format!(". And {more} more.")
                    } else {
                        ".".into()
                    }
                ),
                actions,
            });
        }
    }
    // Placeholders with no owner: nobody will ever fill them in.
    for c in design::design_elements(&sections) {
        if Status::of(c) == Status::Placeholder && prop(&c.properties, OWNER).is_none() {
            let section = sections
                .iter()
                .find(|s| s.elements.iter().any(|e| e.id == c.id))
                .map(|s| s.plan.def.id.clone());
            if cards.iter().any(|k| {
                k.kind == CardKind::Check && k.title.starts_with(&format!("\"{}\"", c.name))
            }) {
                continue;
            }
            cards.push(Card {
                kind: CardKind::Owner,
                section,
                title: format!("{} is a placeholder with no owner", c.name),
                body: "Blank is not yes. Name who can answer it, so it can be asked.".into(),
                actions: vec![],
            });
        }
    }
    cards
}
