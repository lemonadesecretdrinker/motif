//! The two registers an infrastructure design keeps, written from the model
//! so they can never drift from it:
//!
//! - **RCAR**: requirements (with their design quality), constraints,
//!   assumptions and risks, as VCDX-style conceptual designs list them.
//! - **Design decisions**: each decision with its justification,
//!   implication and alternatives, the requirements it meets, and the
//!   constraints, assumptions and risks that shaped it.
//!
//! Both read core concepts, so they work for any model that holds them,
//! whatever language the rest of it is in.

use motif_meta::{TypeRef, Value};
use motif_model::{security::Actor, Concept, Model, ObjectId};
use std::fmt::Write;

fn core(n: &str) -> TypeRef {
    TypeRef::new("core", n)
}

fn text(c: &Concept, k: &str) -> String {
    match c.attributes.get(k) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// One row of the RCAR register.
#[derive(Clone, Debug, PartialEq)]
pub struct RcarRow {
    pub id: ObjectId,
    /// R, C, A or K (risk), with a number, in model order: `R01`.
    pub reference: String,
    pub kind: &'static str,
    pub statement: String,
    /// Design quality (requirements), likelihood and impact (risks), or
    /// when to confirm (assumptions).
    pub detail: String,
    /// Names of what meets, follows or answers it.
    pub linked: Vec<String>,
}

/// One row of the design decision register.
#[derive(Clone, Debug, PartialEq)]
pub struct DecisionRow {
    pub id: ObjectId,
    pub reference: String,
    pub decision: String,
    pub justification: String,
    pub implication: String,
    pub alternatives: String,
    /// References of the requirements it meets.
    pub meets: Vec<String>,
    /// References of the constraints, assumptions and risks that shaped it.
    pub shaped_by: Vec<String>,
    /// Names of the design elements it applies to.
    pub applies_to: Vec<String>,
}

struct Index<'a> {
    all: Vec<&'a Concept>,
    model: &'a Model,
}

impl<'a> Index<'a> {
    fn is(&self, c: &Concept, ty: &str) -> bool {
        self.model.registry().is_a(&c.ty, &core(ty))
    }

    fn get(&self, id: &ObjectId) -> Option<&'a Concept> {
        self.all.iter().find(|c| &c.id == id).copied()
    }

    /// (relationship, other end) for relationships touching `id`.
    fn links(&self, id: &ObjectId) -> Vec<(&'a Concept, &'a Concept, bool)> {
        self.all
            .iter()
            .filter_map(|r| {
                let e = r.endpoints.as_ref()?;
                if &e.source == id {
                    Some((*r, self.get(&e.target)?, true))
                } else if &e.target == id {
                    Some((*r, self.get(&e.source)?, false))
                } else {
                    None
                }
            })
            .collect()
    }
}

/// The four kinds, in register order: (core type, letter, label).
const KINDS: [(&str, &str, &str); 4] = [
    ("Constraint", "C", "Constraint"),
    ("Requirement", "R", "Requirement"),
    ("Assumption", "A", "Assumption"),
    ("Risk", "K", "Risk"),
];

fn kind_of(ix: &Index, c: &Concept) -> Option<(&'static str, &'static str)> {
    // Constraint first: a constraint is also a requirement.
    KINDS
        .iter()
        .find(|(ty, ..)| ix.is(c, ty))
        .map(|(_, l, label)| (*l, *label))
}

/// The RCAR register, requirements first, then constraints, assumptions, risks.
pub fn rcar(model: &Model, actor: &Actor) -> Vec<RcarRow> {
    let ix = Index {
        all: model.visible(actor).collect(),
        model,
    };
    let mut rows = vec![];
    for (letter, label) in [
        ("R", "Requirement"),
        ("C", "Constraint"),
        ("A", "Assumption"),
        ("K", "Risk"),
    ] {
        let mut n = 0;
        for c in ix.all.iter().filter(|c| c.endpoints.is_none()) {
            if kind_of(&ix, c).map(|k| k.0) != Some(letter) {
                continue;
            }
            n += 1;
            let detail = match letter {
                "R" => text(c, "quality"),
                "K" => {
                    let (l, i) = (text(c, "likelihood"), text(c, "impact"));
                    let mut d = String::new();
                    if !l.is_empty() || !i.is_empty() {
                        d = format!("likelihood {}, impact {}", or_dash(&l), or_dash(&i));
                    }
                    let resp = text(c, "response");
                    if !resp.is_empty() {
                        d = if d.is_empty() {
                            resp
                        } else {
                            format!("{d}; {resp}")
                        };
                    }
                    d
                }
                "A" => {
                    let by = text(c, "confirm_by");
                    if by.is_empty() {
                        String::new()
                    } else {
                        format!("confirm by {by}")
                    }
                }
                _ => String::new(),
            };
            let linked = ix
                .links(&c.id)
                .into_iter()
                .filter(|(_, o, _)| o.endpoints.is_none() && !o.name.is_empty())
                .map(|(_, o, _)| o.name.clone())
                .collect();
            rows.push(RcarRow {
                id: c.id.clone(),
                reference: format!("{letter}{n:02}"),
                kind: label,
                statement: c.name.clone(),
                detail,
                linked,
            });
        }
    }
    rows
}

fn or_dash(s: &str) -> &str {
    if s.is_empty() {
        "?"
    } else {
        s
    }
}

/// The design decision register.
pub fn decisions(model: &Model, actor: &Actor) -> Vec<DecisionRow> {
    let ix = Index {
        all: model.visible(actor).collect(),
        model,
    };
    let refs = rcar(model, actor);
    let reference = |id: &ObjectId| {
        refs.iter()
            .find(|r| &r.id == id)
            .map(|r| r.reference.clone())
    };
    let mut rows = vec![];
    for (n, d) in ix
        .all
        .iter()
        .filter(|c| c.endpoints.is_none() && ix.is(c, "Decision"))
        .enumerate()
    {
        let mut meets = vec![];
        let mut shaped_by = vec![];
        let mut applies_to = vec![];
        for (r, other, outgoing) in ix.links(&d.id) {
            if other.endpoints.is_some() {
                continue;
            }
            let rel = r.ty.local_name();
            match (kind_of(&ix, other), outgoing) {
                (Some(("R", _)), true) | (Some(("C", _)), true)
                    if rel == "Satisfaction"
                        || rel.starts_with("Realization")
                        || rel == "Realisation" =>
                {
                    meets.extend(reference(&other.id))
                }
                (Some(_), false) => shaped_by.extend(reference(&other.id)),
                (Some(_), true) => meets.extend(reference(&other.id)),
                (None, _) if !ix.is(other, "Decision") => applies_to.push(other.name.clone()),
                _ => {}
            }
        }
        rows.push(DecisionRow {
            id: d.id.clone(),
            reference: format!("D{:02}", n + 1),
            decision: d.name.clone(),
            justification: text(d, "justification"),
            implication: text(d, "implication"),
            alternatives: text(d, "alternatives"),
            meets,
            shaped_by,
            applies_to,
        });
    }
    rows
}

fn cell(s: &str) -> String {
    if s.is_empty() {
        "Not stated yet".into()
    } else {
        s.replace('|', "\\|").replace('\n', " ")
    }
}

/// Both registers as Markdown tables, for Publish.
pub fn markdown(model: &Model, actor: &Actor) -> String {
    let mut o = String::from("## Requirements, constraints, assumptions and risks\n\n");
    let rows = rcar(model, actor);
    if rows.is_empty() {
        o.push_str("None stated yet.\n");
    } else {
        o.push_str(
            "| Ref | Kind | Statement | Detail | Linked to |\n| --- | --- | --- | --- | --- |\n",
        );
        for r in &rows {
            let _ = writeln!(
                o,
                "| {} | {} | {} | {} | {} |",
                r.reference,
                r.kind,
                cell(&r.statement),
                if r.detail.is_empty() {
                    String::new()
                } else {
                    cell(&r.detail)
                },
                r.linked.join(", ")
            );
        }
    }
    o.push_str("\n## Design decisions\n\n");
    let ds = decisions(model, actor);
    if ds.is_empty() {
        o.push_str("None recorded yet.\n");
    } else {
        o.push_str("| Ref | Decision | Justification | Implication | Alternatives | Meets | Shaped by |\n| --- | --- | --- | --- | --- | --- | --- |\n");
        for d in &ds {
            let _ = writeln!(
                o,
                "| {} | {} | {} | {} | {} | {} | {} |",
                d.reference,
                cell(&d.decision),
                cell(&d.justification),
                cell(&d.implication),
                cell(&d.alternatives),
                d.meets.join(", "),
                d.shaped_by.join(", ")
            );
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vcf;
    use motif_model::Concept;

    #[test]
    fn registers_come_from_the_model() {
        let mut items = vcf::blueprint(vcf::Blueprint::MultiSiteOneRegion, "b");
        let mut risk = Concept::element(core("Risk"), "Inter-site link fails").with_id("risk");
        risk.attributes
            .insert("likelihood".into(), Value::String("low".into()));
        risk.attributes
            .insert("impact".into(), Value::String("high".into()));
        let mut lat = Concept::element(core("Constraint"), "Sites are 40 km apart").with_id("lat");
        lat.attributes
            .insert("quality".into(), Value::String("performance".into()));
        let d = items
            .iter()
            .find(|c| c.ty == core("Decision"))
            .unwrap()
            .id
            .clone();
        items.push(risk);
        items.push(lat);
        items
            .push(Concept::relationship(core("Influence"), "risk".into(), d.clone()).with_id("i1"));
        items.push(Concept::relationship(core("Influence"), "lat".into(), d).with_id("i2"));
        let (m, a) = vcf::tests::build(items);
        let rows = rcar(&m, &a);
        let refs: Vec<&str> = rows.iter().map(|r| r.reference.as_str()).collect();
        assert_eq!(refs, vec!["R01", "R02", "C01", "K01"], "{rows:?}");
        assert_eq!(rows[3].detail, "likelihood low, impact high");
        let ds = decisions(&m, &a);
        assert_eq!(ds.len(), 1);
        assert_eq!(ds[0].meets, vec!["R02"]);
        assert_eq!(ds[0].shaped_by, vec!["K01", "C01"]);
        let md = markdown(&m, &a);
        assert!(
            md.contains("| D01 | Stretch clusters across two availability zones |"),
            "{md}"
        );
    }
}
