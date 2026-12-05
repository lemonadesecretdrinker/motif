//! Section surfaces: the working forms a section shows on the page in
//! place of a plain table. A MoSCoW board for requirements, a RACI grid for
//! who does what, and goal cards. Each reads from the model and each change
//! is a list of commands, so the page and the diagrams never disagree.

use crate::design::{
    prop, set_prop, Section, Status, BASELINE, GAP_ACCEPTED, LEVEL, LEVEL_TARGET, MEASURE, OWNER,
    PRIORITY, RACI, STATE, TARGET, TODAY_NOTE, TOM_PART, VERIFY,
};
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Concept, Model, ObjectId};

/// MoSCoW columns, in order. A requirement with no priority is unranked.
pub const PRIORITIES: [&str; 4] = ["Must", "Should", "Could", "Won't"];

/// Ways to check a requirement, in the order a click cycles through them.
pub const VERIFY_BY: [&str; 4] = ["Test", "Analysis", "Inspection", "Demonstration"];

/// RACI letters, in the order a click cycles through them.
pub const LETTERS: [&str; 4] = ["R", "A", "C", "I"];

fn is(c: &Concept, local: &str) -> bool {
    c.ty.local_name() == local
}

// ---------------------------------------------------------------------------
// MoSCoW

#[derive(Clone, Debug, PartialEq)]
pub struct Req {
    pub id: ObjectId,
    pub name: String,
    pub text: String,
    pub verify: Option<String>,
    pub status: Status,
}

/// The column a priority falls in: 0 to 3, or 4 for unranked.
pub fn column_of(priority: Option<&str>) -> usize {
    let p = priority.unwrap_or("").to_ascii_lowercase();
    match p.as_str() {
        "must" => 0,
        "should" => 1,
        "could" => 2,
        "won't" | "wont" | "won’t" => 3,
        _ => 4,
    }
}

/// The section's requirements by column: Must, Should, Could, Won't, and
/// unranked last.
pub fn moscow(s: &Section<'_>) -> [Vec<Req>; 5] {
    let mut cols: [Vec<Req>; 5] = Default::default();
    for c in s.elements.iter().filter(|c| is(c, "Requirement")) {
        let col = column_of(prop(&c.properties, PRIORITY));
        cols[col].push(Req {
            id: c.id.clone(),
            name: c.name.clone(),
            text: c.documentation.clone(),
            verify: prop(&c.properties, VERIFY).map(str::to_string),
            status: Status::of(c),
        });
    }
    cols
}

/// Move a requirement to column `col` (4 clears its priority).
pub fn set_priority(c: &Concept, col: usize) -> Command {
    set_prop(c, PRIORITY, PRIORITIES.get(col).copied().unwrap_or(""))
}

/// The next way to check a requirement: through each method, then none.
pub fn next_verify(c: &Concept) -> Command {
    let now = prop(&c.properties, VERIFY);
    let next = match now.and_then(|v| VERIFY_BY.iter().position(|m| m.eq_ignore_ascii_case(v))) {
        None => VERIFY_BY[0],
        Some(i) if i + 1 < VERIFY_BY.len() => VERIFY_BY[i + 1],
        Some(_) => "",
    };
    set_prop(c, VERIFY, next)
}

// ---------------------------------------------------------------------------
// Boards: SWOT quadrants and the roadmap's horizons

/// A board: cards in columns, the column kept in one property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Board {
    pub key: &'static str,
    pub title: &'static str,
    pub columns: &'static [&'static str],
    /// What each column means, in plain words.
    pub plain: &'static [&'static str],
    /// The element types that sit on the board.
    pub types: &'static [&'static str],
}

pub const SWOT_BOARD: Board = Board {
    key: crate::design::SWOT,
    title: "Quadrant",
    columns: &["Strength", "Weakness", "Opportunity", "Threat"],
    plain: &[
        "What we do well",
        "What holds us back",
        "What we could use",
        "What could hurt us",
    ],
    types: &["Assessment", "Driver"],
};

pub const ROADMAP_BOARD: Board = Board {
    key: crate::design::HORIZON,
    title: "When",
    columns: &["Now", "Next", "Later"],
    plain: &["This quarter", "Next two quarters", "After that"],
    types: &[
        "WorkPackage",
        "Deliverable",
        "Plateau",
        "ImplementationEvent",
    ],
};

impl Board {
    pub fn of(surface: crate::pack::Surface) -> Option<Board> {
        match surface {
            crate::pack::Surface::Swot => Some(SWOT_BOARD),
            crate::pack::Surface::Roadmap => Some(ROADMAP_BOARD),
            _ => None,
        }
    }

    /// The column a value falls in; the last (not placed) when unknown.
    pub fn column_of(&self, value: Option<&str>) -> usize {
        value
            .and_then(|v| {
                self.columns
                    .iter()
                    .position(|c| c.eq_ignore_ascii_case(v.trim()))
            })
            .unwrap_or(self.columns.len())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoardCard {
    pub id: ObjectId,
    pub name: String,
    pub text: String,
    pub status: Status,
    /// The HLD a work package started, if any.
    pub hld: Option<String>,
}

/// The section's cards by column, with a last column for those not placed.
pub fn board(s: &Section<'_>, spec: &Board) -> Vec<Vec<BoardCard>> {
    let mut cols: Vec<Vec<BoardCard>> = vec![vec![]; spec.columns.len() + 1];
    for c in s
        .elements
        .iter()
        .filter(|c| spec.types.iter().any(|t| is(c, t)))
    {
        cols[spec.column_of(prop(&c.properties, spec.key))].push(BoardCard {
            id: c.id.clone(),
            name: c.name.clone(),
            text: c.documentation.clone(),
            status: Status::of(c),
            hld: crate::handoff::hld_of(c).map(str::to_string),
        });
    }
    cols
}

/// Move a card to column `col` (past the end clears it).
pub fn set_column(c: &Concept, spec: &Board, col: usize) -> Command {
    set_prop(c, spec.key, spec.columns.get(col).copied().unwrap_or(""))
}

// ---------------------------------------------------------------------------
// RACI

#[derive(Clone, Debug, PartialEq)]
pub struct RaciRow {
    pub id: ObjectId,
    pub name: String,
    /// One per role: the letter, if the role is assigned.
    pub cells: Vec<Option<String>>,
    /// What is wrong with the row, in words.
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Raci {
    pub roles: Vec<(ObjectId, String)>,
    pub rows: Vec<RaciRow>,
}

fn is_role(c: &Concept) -> bool {
    is(c, "BusinessRole") || is(c, "BusinessActor")
}

fn is_activity(c: &Concept) -> bool {
    [
        "BusinessProcess",
        "BusinessFunction",
        "BusinessInteraction",
        "BusinessEvent",
    ]
    .iter()
    .any(|n| is(c, n))
}

/// The assignment from `role` to `activity`, if there is one.
fn assignment<'a>(
    model: &'a Model,
    role: &'a ObjectId,
    activity: &ObjectId,
) -> Option<&'a Concept> {
    model.relationships_of(role).find(|r| {
        r.ty.local_name() == "AssignmentRelationship"
            && r.endpoints
                .as_ref()
                .is_some_and(|e| &e.source == role && &e.target == activity)
    })
}

/// The section's RACI grid: its roles across, its activities down.
pub fn raci(model: &Model, s: &Section<'_>) -> Raci {
    let roles: Vec<(ObjectId, String)> = s
        .elements
        .iter()
        .filter(|c| is_role(c))
        .map(|c| (c.id.clone(), c.name.clone()))
        .collect();
    let rows = s
        .elements
        .iter()
        .filter(|c| is_activity(c))
        .map(|a| {
            let cells: Vec<Option<String>> = roles
                .iter()
                .map(|(r, _)| {
                    assignment(model, r, &a.id).map(|rel| {
                        prop(&rel.properties, RACI)
                            .map(|x| x.to_ascii_uppercase())
                            .unwrap_or_else(|| "R".into())
                    })
                })
                .collect();
            let count = |l: &str| cells.iter().flatten().filter(|x| x.as_str() == l).count();
            let problem = if count("R") == 0 && count("A") == 0 {
                Some("Nobody does it".to_string())
            } else if count("A") == 0 {
                Some("Nobody answers for it".to_string())
            } else if count("A") > 1 {
                Some("More than one answers for it".to_string())
            } else {
                None
            };
            RaciRow {
                id: a.id.clone(),
                name: a.name.clone(),
                cells,
                problem,
            }
        })
        .collect();
    Raci { roles, rows }
}

/// The shape showing `concept` on a view.
fn shape_of(v: &View, concept: &ObjectId) -> Option<ObjectId> {
    v.objects()
        .into_iter()
        .find(|o| o.concept.as_ref() == Some(concept))
        .map(|o| o.id.clone())
}

/// Step a RACI cell on: blank, R, A, C, I, blank. A first letter assigns
/// the role and draws the line on the section's view; blank removes it.
pub fn cycle_raci(
    model: &Model,
    actor: &Actor,
    view: &View,
    role: &ObjectId,
    activity: &ObjectId,
) -> Vec<Command> {
    match assignment(model, role, activity) {
        Some(rel) => {
            let now = prop(&rel.properties, RACI).unwrap_or("R");
            match LETTERS.iter().position(|l| l.eq_ignore_ascii_case(now)) {
                Some(i) if i + 1 < LETTERS.len() => vec![set_prop(rel, RACI, LETTERS[i + 1])],
                _ => vec![Command::Delete { id: rel.id.clone() }],
            }
        }
        None => {
            let ty = motif_archimate::t("AssignmentRelationship");
            // Fed from the model and not drawn yet: relate them in the model
            // alone, where the language allows it.
            let (Some(s), Some(t)) = (shape_of(view, role), shape_of(view, activity)) else {
                return related_only(model, actor, role, activity, &ty, RACI, "R");
            };
            let Ok(done) = motif_edit::view::connect(model, actor, &view.id, &s, &t, &ty) else {
                return vec![];
            };
            let mut commands = done.commands;
            let mut props = vec![];
            if !done.created {
                if let Ok(r) = model.get(actor, &done.relationship) {
                    props = r.properties.clone();
                }
            }
            commands.push(Command::SetProperties {
                id: done.relationship,
                properties: crate::design::with_prop(&props, RACI, "R"),
            });
            commands
        }
    }
}

// ---------------------------------------------------------------------------
// Goals

#[derive(Clone, Debug, PartialEq)]
pub struct GoalCard {
    pub id: ObjectId,
    pub name: String,
    pub kind: String,
    pub measure: Option<String>,
    pub baseline: Option<String>,
    pub target: Option<String>,
    pub owner: Option<String>,
    pub status: Status,
}

/// The fields a goal card edits: (property, label).
pub const GOAL_FIELDS: [(&str, &str); 4] = [
    (MEASURE, "Measure"),
    (BASELINE, "Now"),
    (TARGET, "Target"),
    (OWNER, "Owner"),
];

pub fn goals(s: &Section<'_>) -> Vec<GoalCard> {
    s.elements
        .iter()
        .filter(|c| is(c, "Goal") || is(c, "Outcome"))
        .map(|g| {
            let p = |k| prop(&g.properties, k).map(str::to_string);
            GoalCard {
                id: g.id.clone(),
                name: g.name.clone(),
                kind: crate::design::type_label(g.ty.local_name()),
                measure: p(MEASURE),
                baseline: p(BASELINE),
                target: p(TARGET),
                owner: p(OWNER),
                status: Status::of(g),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Value streams

/// One stage of a value stream and the capabilities it needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub id: ObjectId,
    pub name: String,
    pub status: Status,
    /// Capabilities in the section related to the stage, in section order.
    pub capabilities: Vec<ObjectId>,
}

/// The ids in `pool` related to `a` by any relationship.
fn linked<'a>(model: &Model, a: &ObjectId, pool: &[&'a Concept]) -> Vec<&'a Concept> {
    let others: Vec<ObjectId> = model
        .relationships_of(a)
        .filter_map(|r| {
            let e = r.endpoints.as_ref()?;
            Some(if &e.source == a {
                e.target.clone()
            } else {
                e.source.clone()
            })
        })
        .collect();
    pool.iter()
        .filter(|c| others.contains(&c.id))
        .copied()
        .collect()
}

/// The section's stages, in the order they were placed, each with the
/// capabilities related to it; and the capabilities no stage needs yet.
pub fn value_streams(model: &Model, s: &Section<'_>) -> (Vec<Stage>, Vec<ObjectId>) {
    let caps: Vec<&Concept> = s
        .elements
        .iter()
        .filter(|c| is(c, "Capability"))
        .copied()
        .collect();
    let stages: Vec<Stage> = s
        .elements
        .iter()
        .filter(|c| is(c, "ValueStream"))
        .map(|v| Stage {
            id: v.id.clone(),
            name: v.name.clone(),
            status: Status::of(v),
            capabilities: linked(model, &v.id, &caps)
                .iter()
                .map(|c| c.id.clone())
                .collect(),
        })
        .collect();
    let loose = caps
        .iter()
        .filter(|c| !stages.iter().any(|st| st.capabilities.contains(&c.id)))
        .map(|c| c.id.clone())
        .collect();
    (stages, loose)
}

// ---------------------------------------------------------------------------
// Capability heat map

/// One capability's maturity, today and target.
#[derive(Clone, Debug, PartialEq)]
pub struct CapRow {
    pub id: ObjectId,
    pub name: String,
    pub status: Status,
    pub today: Option<u8>,
    pub target: Option<u8>,
    /// The work that closes the gap, by name.
    pub closed_by: Vec<String>,
    /// Why the gap is accepted, when it is.
    pub accepted: Option<String>,
}

impl CapRow {
    /// How many levels the capability must rise.
    pub fn gap(&self) -> u8 {
        match (self.today, self.target) {
            (Some(a), Some(b)) => b.saturating_sub(a),
            _ => 0,
        }
    }

    /// A gap nothing closes and nobody accepted.
    pub fn open(&self) -> bool {
        self.gap() > 0 && self.closed_by.is_empty() && self.accepted.is_none()
    }
}

fn level(c: &Concept, key: &str) -> Option<u8> {
    prop(&c.properties, key)
        .and_then(|v| v.trim().parse::<u8>().ok())
        .filter(|l| (1..=5).contains(l))
}

fn is_work(c: &Concept) -> bool {
    is(c, "WorkPackage") || is(c, "Deliverable")
}

/// The work packages and deliverables that change a capability: related
/// to it directly, or through a deliverable they realise.
pub fn work_for(model: &Model, actor: &Actor, cap: &ObjectId) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let near = |id: &ObjectId| -> Vec<&Concept> {
        model
            .relationships_of(id)
            .filter_map(|r| {
                let e = r.endpoints.as_ref()?;
                let other = if &e.source == id {
                    &e.target
                } else {
                    &e.source
                };
                model.get(actor, other).ok()
            })
            .filter(|c| is_work(c))
            .collect()
    };
    for w in near(cap) {
        if !out.contains(&w.name) {
            out.push(w.name.clone());
        }
        if is(w, "Deliverable") {
            for p in near(&w.id).into_iter().filter(|c| is(c, "WorkPackage")) {
                if !out.contains(&p.name) {
                    out.push(p.name.clone());
                }
            }
        }
    }
    out
}

pub fn heatmap(model: &Model, actor: &Actor, s: &Section<'_>) -> Vec<CapRow> {
    s.elements
        .iter()
        .filter(|c| is(c, "Capability"))
        .map(|c| CapRow {
            id: c.id.clone(),
            name: c.name.clone(),
            status: Status::of(c),
            today: level(c, LEVEL),
            target: level(c, LEVEL_TARGET),
            closed_by: work_for(model, actor, &c.id),
            accepted: prop(&c.properties, GAP_ACCEPTED).map(str::to_string),
        })
        .collect()
}

/// Set a capability's level today or in the target (`key` is [`LEVEL`] or
/// [`LEVEL_TARGET`]); 0 clears it.
pub fn set_level(c: &Concept, key: &str, level: u8) -> Command {
    let v = if (1..=5).contains(&level) {
        level.to_string()
    } else {
        String::new()
    };
    set_prop(c, key, &v)
}

// ---------------------------------------------------------------------------
// Operating model canvas

/// The nine parts of an operating model: (id, name, plain question).
pub const PARTS: [(&str, &str, &str); 9] = [
    (
        "value",
        "Value delivery",
        "How the customer gets what they came for",
    ),
    (
        "organisation",
        "Organisation",
        "Which teams, and how they fit",
    ),
    (
        "people",
        "People and skills",
        "Who does the work, and what they know",
    ),
    ("process", "Process", "The steps the work follows"),
    ("information", "Information", "What we record and keep"),
    ("technology", "Technology", "The systems the work runs on"),
    ("locations", "Locations", "Where the work happens"),
    ("partners", "Suppliers and partners", "Who outside helps"),
    (
        "governance",
        "Governance and performance",
        "How we steer and measure it",
    ),
];

/// The canvas part an element type usually answers.
pub fn part_of_type(local: &str) -> Option<&'static str> {
    Some(match local {
        "ValueStream" | "BusinessService" | "Product" => "value",
        "BusinessCollaboration" => "organisation",
        "BusinessRole" => "people",
        "BusinessProcess" | "BusinessFunction" | "BusinessEvent" | "BusinessInteraction" => {
            "process"
        }
        "BusinessObject" | "DataObject" | "Representation" | "Contract" => "information",
        "ApplicationComponent"
        | "ApplicationService"
        | "ApplicationInterface"
        | "Node"
        | "SystemSoftware"
        | "Device"
        | "TechnologyService" => "technology",
        "Location" | "Facility" => "locations",
        "BusinessActor" => "partners",
        "Goal" | "Outcome" | "Principle" => "governance",
        _ => return None,
    })
}

/// The canvas part an element sits in: its own `motif:tom`, else its type's.
pub fn part_of(c: &Concept) -> Option<&'static str> {
    match prop(&c.properties, TOM_PART) {
        Some(p) => PARTS
            .iter()
            .find(|(id, name, _)| id.eq_ignore_ascii_case(p) || name.eq_ignore_ascii_case(p))
            .map(|(id, _, _)| *id),
        None => part_of_type(c.ty.local_name()),
    }
}

/// Whether an element describes today (true) or the target (false). An
/// element with no state is part of the target.
pub fn is_today(c: &Concept) -> bool {
    prop(&c.properties, STATE).is_some_and(|s| s.eq_ignore_ascii_case("today"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasRow {
    pub part: &'static str,
    pub name: &'static str,
    pub plain: &'static str,
    /// Today, in words, where nothing is modelled.
    pub note: Option<String>,
    pub today: Vec<ObjectId>,
    pub target: Vec<ObjectId>,
}

/// The canvas: one row per part, in order. Elements on the view that fit
/// no part are left out (they show as the section's other elements).
pub fn canvas(s: &Section<'_>) -> Vec<CanvasRow> {
    PARTS
        .iter()
        .map(|(id, name, plain)| {
            let mine: Vec<&&Concept> = s
                .elements
                .iter()
                .filter(|c| part_of(c) == Some(*id))
                .collect();
            CanvasRow {
                part: id,
                name,
                plain,
                note: s.view.and_then(|v| {
                    prop(&v.properties, &format!("{TODAY_NOTE}{id}")).map(str::to_string)
                }),
                today: mine
                    .iter()
                    .filter(|c| is_today(c))
                    .map(|c| c.id.clone())
                    .collect(),
                target: mine
                    .iter()
                    .filter(|c| !is_today(c))
                    .map(|c| c.id.clone())
                    .collect(),
            }
        })
        .collect()
}

/// Move an element to a part of the canvas, today or target.
pub fn place_on_canvas(c: &Concept, part: &str, today: bool) -> Command {
    let mut props = crate::design::with_prop(&c.properties, TOM_PART, part);
    if part_of_type(c.ty.local_name()) == Some(part) {
        props = crate::design::with_prop(&props, TOM_PART, "");
    }
    props = crate::design::with_prop(&props, STATE, if today { "today" } else { "" });
    Command::SetProperties {
        id: c.id.clone(),
        properties: props,
    }
}

// ---------------------------------------------------------------------------
// Plateaus

/// The transition roadmap: the plateaus in order, and the work landing in
/// each, with a last column for work not placed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plateaus {
    pub plateaus: Vec<BoardCard>,
    pub work: Vec<Vec<BoardCard>>,
}

fn card(c: &Concept) -> BoardCard {
    BoardCard {
        id: c.id.clone(),
        name: c.name.clone(),
        text: c.documentation.clone(),
        status: Status::of(c),
        hld: crate::handoff::hld_of(c).map(str::to_string),
    }
}

/// The plateau each piece of work realises, if it is one of `plateaus`.
fn realised_plateau(model: &Model, work: &ObjectId, plateaus: &[BoardCard]) -> Option<usize> {
    model.relationships_of(work).find_map(|r| {
        let e = r.endpoints.as_ref()?;
        (r.ty.local_name() == "RealizationRelationship" && &e.source == work)
            .then(|| plateaus.iter().position(|p| p.id == e.target))
            .flatten()
    })
}

/// The roadmap read from the model: plateaus in the order placed, and each
/// work package or deliverable under the plateau it realises (ArchiMate's
/// own link), with the work that realises none last.
pub fn plateaus(model: &Model, s: &Section<'_>) -> Plateaus {
    let plateaus: Vec<BoardCard> = s
        .elements
        .iter()
        .filter(|c| is(c, "Plateau"))
        .map(|c| card(c))
        .collect();
    let mut work: Vec<Vec<BoardCard>> = vec![vec![]; plateaus.len() + 1];
    for c in s.elements.iter().filter(|c| is_work(c)) {
        let col = realised_plateau(model, &c.id, &plateaus).unwrap_or(plateaus.len());
        work[col].push(card(c));
    }
    Plateaus { plateaus, work }
}

/// Move work to a plateau: the work realises that plateau and no other,
/// and the line is drawn on the section's view. `None` takes it off every
/// plateau.
pub fn set_plateau(
    model: &Model,
    actor: &Actor,
    view: &View,
    work: &ObjectId,
    plateau: Option<&ObjectId>,
) -> Vec<Command> {
    // The new line first: its view edit is a copy of the view, so the
    // old links are deleted after it, lines and all.
    let mut commands = vec![];
    if let Some(p) = plateau {
        let ty = motif_archimate::t("RealizationRelationship");
        match (shape_of(view, work), shape_of(view, p)) {
            (Some(s), Some(t)) => {
                if let Ok(done) = motif_edit::view::connect(model, actor, &view.id, &s, &t, &ty) {
                    commands.extend(done.commands);
                }
            }
            _ => commands.extend(related_only(model, actor, work, p, &ty, "", "")),
        }
    }
    commands.extend(
        model
            .relationships_of(work)
            .filter(|r| {
                r.ty.local_name() == "RealizationRelationship"
                    && r.endpoints.as_ref().is_some_and(|e| {
                        &e.source == work
                            && Some(&e.target) != plateau
                            && model.get(actor, &e.target).is_ok_and(|t| is(t, "Plateau"))
                    })
            })
            .map(|r| Command::Delete { id: r.id.clone() }),
    );
    commands
}

/// A relationship made in the model alone, for elements the model fed a
/// section that its view does not show yet; none where the language does
/// not allow it. `key` and `value` set a property on it when not empty.
fn related_only(
    model: &Model,
    actor: &Actor,
    source: &ObjectId,
    target: &ObjectId,
    ty: &motif_meta::TypeRef,
    key: &str,
    value: &str,
) -> Vec<Command> {
    let (Ok(s), Ok(t)) = (model.get(actor, source), model.get(actor, target)) else {
        return vec![];
    };
    if !model
        .registry()
        .allowed_relations(&s.ty, &t.ty)
        .contains(ty)
    {
        return vec![];
    }
    let mut r = Concept::relationship(ty.clone(), source.clone(), target.clone());
    if !key.is_empty() {
        r.properties = crate::design::with_prop(&[], key, value);
    }
    vec![Command::Create(Box::new(r))]
}
