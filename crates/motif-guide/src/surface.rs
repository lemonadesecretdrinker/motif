//! Section surfaces: the working forms a section shows on the page in
//! place of a plain table. A MoSCoW board for requirements, a RACI grid for
//! who does what, and goal cards. Each reads from the model and each change
//! is a list of commands, so the page and the diagrams never disagree.

use crate::design::{
    prop, set_prop, Section, Status, BASELINE, MEASURE, OWNER, PRIORITY, RACI, TARGET, VERIFY,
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
            let (Some(s), Some(t)) = (shape_of(view, role), shape_of(view, activity)) else {
                return vec![];
            };
            let ty = motif_archimate::t("AssignmentRelationship");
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
