//! The NATO Architecture Framework v4 as a framework pack.
//!
//! The viewpoint codes and names follow the NAF v4 table of contents
//! (document version 2020.09). The grid placement, the levels, the
//! stakeholders for each row and the concern wording for each column are
//! Motif's own reading and are **unverified** against the publication.
//!
//! NAF's grid has rows (subjects of concern) and columns (aspects of
//! concern). The rows line up with the core's level axis, so each viewpoint
//! is a model kind over core concepts at one level, and works with any
//! language that maps onto the core.

use crate::t;
use motif_meta::Value;
use motif_model::{Command, Concept, Property};

pub const VERSION: &str = "4 (2020.09)";
pub const VERIFICATION: &str = "Viewpoint codes and names: NAF v4 table of contents, \
document version 2020.09. Grid placement, levels, stakeholders and concerns: Motif's reading, \
unverified.";

/// A grid row: code, name, level, the stakeholders it speaks to, and the
/// core concepts it is about.
pub struct Row {
    pub code: &'static str,
    pub name: &'static str,
    pub level: Option<&'static str>,
    pub stakeholders: &'static str,
    pub concepts: &'static [&'static str],
}

pub const ROWS: [Row; 5] = [
    Row {
        code: "C",
        name: "Concepts",
        level: Some("conceptual"),
        stakeholders: "Capability planners and decision makers",
        concepts: &["Capability", "Goal", "Outcome", "Driver", "ValueStream"],
    },
    Row {
        code: "S",
        name: "Service specifications",
        level: Some("conceptual"),
        stakeholders: "Service owners and designers",
        concepts: &["Service", "Interface", "Process"],
    },
    Row {
        code: "L",
        name: "Logical specifications",
        level: Some("logical"),
        stakeholders: "Solution architects",
        concepts: &[
            "Role",
            "Collaboration",
            "Function",
            "Component",
            "Information",
        ],
    },
    Row {
        code: "P",
        name: "Physical resource specifications",
        level: Some("physical"),
        stakeholders: "Engineers and implementers",
        concepts: &[
            "Component",
            "Node",
            "Equipment",
            "Facility",
            "Party",
            "Deployable",
        ],
    },
    Row {
        code: "A",
        name: "Architecture foundation",
        level: None,
        stakeholders: "Architecture owners and governance",
        concepts: &["Grouping", "Decision", "Principle", "Requirement"],
    },
];

/// A grid column: code, aspect name, the question it answers, and the core
/// concepts and relations it adds to its row's.
pub struct Column {
    pub code: &'static str,
    pub aspect: &'static str,
    pub concern: &'static str,
    pub concepts: &'static [&'static str],
    pub relations: &'static [&'static str],
}

pub const COLUMNS: [Column; 9] = [
    Column {
        code: "1",
        aspect: "Taxonomy",
        concern: "What kinds of thing are there, and how do they specialise?",
        concepts: &[],
        relations: &["Specialisation"],
    },
    Column {
        code: "2",
        aspect: "Structure",
        concern: "How are they made up?",
        concepts: &[],
        relations: &["Composition", "Aggregation"],
    },
    Column {
        code: "3",
        aspect: "Connectivity",
        concern: "How do they connect and what passes between them?",
        concepts: &["Interface", "Network"],
        relations: &["Flow", "Serving"],
    },
    Column {
        code: "4",
        aspect: "Processes",
        concern: "What do they do?",
        concepts: &["Process", "Function"],
        relations: &["Assignment", "Realisation"],
    },
    Column {
        code: "5",
        aspect: "States",
        concern: "What states do they go through?",
        concepts: &["Event", "Plateau"],
        relations: &["Triggering"],
    },
    Column {
        code: "6",
        aspect: "Sequences",
        concern: "In what order do things happen?",
        concepts: &["Event", "Interaction", "Junction"],
        relations: &["Triggering", "Flow"],
    },
    Column {
        code: "7",
        aspect: "Information",
        concern: "What information do they use?",
        concepts: &["Information"],
        relations: &["Access"],
    },
    Column {
        code: "8",
        aspect: "Constraints",
        concern: "What rules, measures and standards apply?",
        concepts: &["Requirement", "Principle", "Measure"],
        relations: &["Influence", "Satisfaction"],
    },
    Column {
        code: "r",
        aspect: "Roadmap",
        concern: "How does it change over time?",
        concepts: &["Plateau", "WorkPackage", "Deliverable", "Gap"],
        relations: &["Triggering", "Realisation"],
    },
];

/// (code, name, row, column). Codes and names from the NAF v4 contents.
pub const VIEWPOINTS: &[(&str, &str, &str, &str)] = &[
    ("C1", "Capability Taxonomy", "C", "1"),
    ("C2", "Enterprise Vision", "C", "2"),
    ("C3", "Capability Dependencies", "C", "3"),
    ("C4", "Standard Processes", "C", "4"),
    ("C5", "Effects", "C", "5"),
    ("C7", "Performance Parameters", "C", "7"),
    ("C8", "Planning Assumptions", "C", "8"),
    ("Cr", "Capability Roadmap", "C", "r"),
    ("S1", "Service Taxonomy", "S", "1"),
    ("S2", "Service Structure", "S", "2"),
    ("S3", "Service Interfaces", "S", "3"),
    ("S4", "Service Functions", "S", "4"),
    ("S5", "Service States", "S", "5"),
    ("S6", "Service Interaction", "S", "6"),
    ("S7", "Service Interface Parameters", "S", "7"),
    ("S8", "Service Policy", "S", "8"),
    ("Sr", "Service Roadmap", "S", "r"),
    ("L1", "Node Types", "L", "1"),
    ("L2", "Logical Scenario", "L", "2"),
    ("L3", "Node Interactions", "L", "3"),
    ("L4", "Logical Activities", "L", "4"),
    ("L5", "Logical States", "L", "5"),
    ("L6", "Logical Sequence", "L", "6"),
    ("L7", "Information Model", "L", "7"),
    ("L8", "Logical Constraints", "L", "8"),
    ("Lr", "Lines of Development", "L", "r"),
    ("P1", "Resource Types", "P", "1"),
    ("P2", "Resource Structure", "P", "2"),
    ("P3", "Resource Connectivity", "P", "3"),
    ("P4", "Resource Functions", "P", "4"),
    ("P5", "Resource States", "P", "5"),
    ("P6", "Resource Sequence", "P", "6"),
    ("P7", "Data Model", "P", "7"),
    ("P8", "Resource Constraints", "P", "8"),
    ("Pr", "Configuration Management", "P", "r"),
    ("A1", "Meta-Data Definitions", "A", "1"),
    ("A2", "Architecture Products", "A", "2"),
    ("A3", "Architecture Correspondence", "A", "3"),
    ("A4", "Methodology Used", "A", "4"),
    ("A5", "Architecture Status", "A", "5"),
    ("A6", "Architecture Versions", "A", "6"),
    ("A7", "Architecture Compliance", "A", "7"),
    ("A8", "Standards", "A", "8"),
    ("Ar", "Architecture Roadmap", "A", "r"),
];

/// Viewpoints that map one row onto another: (code, name, from row, to row,
/// core relations).
pub const MAPPINGS: &[(&str, &str, &str, &str, &[&str])] = &[
    (
        "C1-S1",
        "Capability to Service Mapping",
        "C",
        "S",
        &["Realisation", "Serving"],
    ),
    (
        "L2-L3",
        "Logical Concept",
        "L",
        "L",
        &["Composition", "Flow"],
    ),
    (
        "L4-P4",
        "Activity to Function Mapping",
        "L",
        "P",
        &["Allocation", "Realisation"],
    ),
];

fn s(v: &str) -> Value {
    Value::String(v.into())
}

fn row(code: &str) -> &'static Row {
    ROWS.iter().find(|r| r.code == code).unwrap()
}

fn column(code: &str) -> &'static Column {
    COLUMNS.iter().find(|c| c.code == code).unwrap()
}

/// The NAF v4 framework as model content, with ids prefixed `naf-`: the
/// framework, a perspective and stakeholder per row, an aspect and concern
/// per column, and a viewpoint and model kind per grid cell.
pub fn framework() -> Vec<Concept> {
    let mut out = vec![];
    let rel = |ty: &str, s: &str, d: &str| {
        Concept::relationship(t(ty), s.into(), d.into()).with_id(format!("{s}--{ty}--{d}"))
    };
    let mut fw = Concept::element(t("Framework"), "NATO Architecture Framework").with_id("naf");
    fw.attributes.insert("version".into(), s(VERSION));
    fw.attributes.insert("verification".into(), s(VERIFICATION));
    out.push(fw);
    for r in &ROWS {
        let p = format!("naf-{}", r.code);
        let st = format!("naf-{}-stakeholders", r.code);
        out.push(Concept::element(t("StakeholderPerspective"), r.name).with_id(p.clone()));
        let mut who =
            Concept::element(motif_core::t("Stakeholder"), r.stakeholders).with_id(st.clone());
        who.properties.push(Property {
            key: "naf:row".into(),
            value: r.code.into(),
        });
        out.push(who);
        out.push(rel("Comprises", "naf", &p));
        out.push(rel("Comprises", "naf", &st));
    }
    for c in &COLUMNS {
        let a = format!("naf-col-{}", c.code);
        let q = format!("naf-col-{}-concern", c.code);
        out.push(Concept::element(t("Aspect"), c.aspect).with_id(a.clone()));
        out.push(Concept::element(motif_core::t("Concern"), c.concern).with_id(q.clone()));
        out.push(rel("Comprises", "naf", &a));
        out.push(rel("Comprises", "naf", &q));
    }
    let mut viewpoint =
        |code: &str, name: &str, rows: &[&str], col: Option<&Column>, extra: &[&str]| {
            let id = format!("naf-{code}");
            let mk = format!("naf-{code}-kind");
            let mut v =
                Concept::element(t("Viewpoint"), format!("{code} {name}")).with_id(id.clone());
            v.attributes.insert("code".into(), s(code));
            v.attributes.insert("source".into(), s("NAF v4"));
            out.push(v);
            let mut concepts: Vec<&str> = rows
                .iter()
                .flat_map(|r| row(r).concepts.iter().copied())
                .collect();
            let mut relations: Vec<&str> = extra.to_vec();
            if let Some(c) = col {
                concepts.extend(c.concepts);
                relations.extend(c.relations);
            }
            concepts.dedup();
            relations.dedup();
            let mut kind =
                Concept::element(t("ModelKind"), format!("{code} model")).with_id(mk.clone());
            kind.attributes.insert("language".into(), s("core"));
            kind.attributes
                .insert("concepts".into(), s(&concepts.join(", ")));
            kind.attributes
                .insert("relations".into(), s(&relations.join(", ")));
            if let Some(l) = row(rows[0]).level {
                kind.attributes.insert("level".into(), s(l));
            }
            out.push(kind);
            out.push(rel("Comprises", "naf", &id));
            out.push(rel("Comprises", "naf", &mk));
            out.push(rel("UsesModelKind", &id, &mk));
            for r in rows {
                out.push(rel("FromPerspective", &id, &format!("naf-{r}")));
                out.push(rel("Addresses", &id, &format!("naf-{r}-stakeholders")));
            }
            if let Some(c) = col {
                out.push(rel("OnAspect", &id, &format!("naf-col-{}", c.code)));
                out.push(rel("Frames", &id, &format!("naf-col-{}-concern", c.code)));
            }
        };
    for &(code, name, r, c) in VIEWPOINTS {
        viewpoint(code, name, &[r], Some(column(c)), &[]);
    }
    for &(code, name, from, to, relations) in MAPPINGS {
        let rows: Vec<&str> = if from == to {
            vec![from]
        } else {
            vec![from, to]
        };
        viewpoint(code, name, &rows, None, relations);
    }
    // Every mapping viewpoint frames the traceability concern.
    let q = "naf-trace-concern";
    out.push(
        Concept::element(
            motif_core::t("Concern"),
            "How does one level trace to the next?",
        )
        .with_id(q),
    );
    out.push(rel("Comprises", "naf", q));
    for &(code, ..) in MAPPINGS {
        out.push(rel("Frames", &format!("naf-{code}"), q));
    }
    out
}

/// [`framework`] as commands, ready to apply to a model.
pub fn commands() -> Vec<Command> {
    framework()
        .into_iter()
        .map(|c| Command::Create(Box::new(c)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use motif_model::{security::Actor, Model};
    use std::sync::Arc;

    #[test]
    fn the_grid_loads_and_validates() {
        let mut m = Model::new(Arc::new(crate::registry()));
        m.apply(&Actor::person("t"), commands()).unwrap();
        let vps = m
            .visible(&Actor::person("t"))
            .filter(|c| c.ty == t("Viewpoint"))
            .count();
        assert_eq!(vps, VIEWPOINTS.len() + MAPPINGS.len());
        assert_eq!(VIEWPOINTS.len(), 44);
    }

    #[test]
    fn row_concepts_are_core_concepts() {
        for r in &ROWS {
            for c in r.concepts {
                assert!(motif_core::concept(c).is_some(), "{c}");
            }
        }
        for col in &COLUMNS {
            for c in col.concepts {
                assert!(motif_core::concept(c).is_some(), "{c}");
            }
            for r in col.relations {
                assert!(motif_core::RELATIONS.iter().any(|(n, _)| n == r), "{r}");
            }
        }
    }
}
