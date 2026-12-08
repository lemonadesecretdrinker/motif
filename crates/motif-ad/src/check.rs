//! Is an architecture description complete? The rules are those of
//! ISO/IEC 42010:2007 clause 5, paraphrased; each finding names its clause.

use crate::t;
use motif_model::{security::Actor, Concept, Model, ObjectId};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The description does not meet the rule.
    Missing,
    /// Recommended, or a gap worth a look.
    Advice,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// Clause of ISO/IEC 42010:2007 the rule comes from, such as "5.3".
    pub clause: &'static str,
    pub severity: Severity,
    /// The element the finding is about, if any.
    pub subject: Option<ObjectId>,
    pub message: String,
}

/// The minimum stakeholder classes (5.2), matched against a stakeholder's
/// `ad:class` property.
pub const STAKEHOLDER_CLASSES: [&str; 4] = ["users", "acquirers", "developers", "maintainers"];

struct Ctx<'a> {
    all: Vec<&'a Concept>,
}

impl<'a> Ctx<'a> {
    fn get(&self, id: &ObjectId) -> Option<&'a Concept> {
        self.all.iter().copied().find(|c| &c.id == id)
    }
    /// Targets of `rel` relationships from `from`.
    fn out(&self, from: &ObjectId, rel: &str) -> Vec<&'a Concept> {
        self.all
            .iter()
            .filter(|c| c.ty == t(rel))
            .filter_map(|c| c.endpoints.as_ref())
            .filter(|e| &e.source == from)
            .filter_map(|e| self.get(&e.target))
            .collect()
    }
    /// Sources of `rel` relationships into `to`.
    fn incoming(&self, to: &ObjectId, rel: &str) -> Vec<&'a Concept> {
        self.all
            .iter()
            .filter(|c| c.ty == t(rel))
            .filter_map(|c| c.endpoints.as_ref())
            .filter(|e| &e.target == to)
            .filter_map(|e| self.get(&e.source))
            .collect()
    }
}

fn label(c: &Concept) -> &str {
    if c.name.is_empty() {
        &c.id.0
    } else {
        &c.name
    }
}

fn attr(c: &Concept, k: &str) -> bool {
    c.attributes.get(k).is_some_and(|v| match v {
        motif_meta::Value::String(s) => !s.trim().is_empty(),
        _ => true,
    })
}

/// Check the architecture description `ad` against the rules. An empty
/// result means it meets every one.
pub fn check(model: &Model, actor: &Actor, ad: &ObjectId) -> Vec<Finding> {
    let cx = Ctx {
        all: model.visible(actor).collect(),
    };
    let mut f = vec![];
    let mut add = |clause, severity, subject: Option<&ObjectId>, message: String| {
        f.push(Finding {
            clause,
            severity,
            subject: subject.cloned(),
            message,
        })
    };
    let Some(desc) = cx.get(ad).filter(|c| c.ty == t("ArchitectureDescription")) else {
        add(
            "5",
            Severity::Missing,
            Some(ad),
            "Not an architecture description".into(),
        );
        return f;
    };
    use Severity::*;

    // 5.1: identifying information for the description as a whole.
    for (k, what) in [
        ("status", "its status"),
        ("issued", "its date of issue"),
        ("issuer", "who issued it"),
        ("scope", "its scope"),
        ("context", "its context"),
    ] {
        if !attr(desc, k) {
            add(
                "5.1",
                Missing,
                Some(ad),
                format!("The description does not give {what}"),
            );
        }
    }
    if desc.documentation.trim().is_empty() {
        add(
            "5.1",
            Missing,
            Some(ad),
            "The description has no summary".into(),
        );
    }
    if cx.out(ad, "Describes").is_empty() {
        add(
            "5.1",
            Advice,
            Some(ad),
            "Say which entity the description is about".into(),
        );
    }

    // 5.2: stakeholders and concerns.
    let stakeholders = cx.out(ad, "Identifies");
    let (stakeholders, concerns): (Vec<_>, Vec<_>) = stakeholders
        .into_iter()
        .partition(|c| c.ty == motif_core::t("Stakeholder"));
    if stakeholders.is_empty() {
        add(
            "5.2",
            Missing,
            Some(ad),
            "No stakeholders are identified".into(),
        );
    }
    let classes: HashSet<&str> = stakeholders
        .iter()
        .flat_map(|s| s.properties.iter())
        .filter(|p| p.key == "ad:class")
        .map(|p| p.value.as_str())
        .collect();
    for class in STAKEHOLDER_CLASSES {
        if !classes.contains(class) {
            add(
                "5.2",
                Missing,
                Some(ad),
                format!("No stakeholder stands for the system's {class}"),
            );
        }
    }
    if concerns.is_empty() {
        add(
            "5.2",
            Missing,
            Some(ad),
            "No concerns are identified".into(),
        );
    }
    for c in &concerns {
        if cx.incoming(&c.id, "HasConcern").is_empty() {
            add(
                "5.2",
                Advice,
                Some(&c.id),
                format!("No stakeholder holds the concern \"{}\"", label(c)),
            );
        }
    }

    // 5.3: viewpoints, and that they cover every stakeholder and concern.
    let viewpoints = cx.out(ad, "Selects");
    if viewpoints.is_empty() {
        add(
            "5.3",
            Missing,
            Some(ad),
            "No viewpoints are selected".into(),
        );
    }
    for v in &viewpoints {
        let n = label(v);
        if cx.out(&v.id, "Addresses").is_empty() {
            add(
                "5.3",
                Missing,
                Some(&v.id),
                format!("Viewpoint \"{n}\" names no stakeholders"),
            );
        }
        if cx.out(&v.id, "Frames").is_empty() {
            add(
                "5.3",
                Missing,
                Some(&v.id),
                format!("Viewpoint \"{n}\" frames no concerns"),
            );
        }
        if cx.out(&v.id, "UsesModelKind").is_empty() {
            add(
                "5.3",
                Missing,
                Some(&v.id),
                format!("Viewpoint \"{n}\" names no language, method or model kind"),
            );
        }
        // The reason can sit on the viewpoint or on the description's
        // choice of it (the Selects relationship's documentation).
        let chosen_for = cx.all.iter().any(|r| {
            r.ty == t("Selects")
                && r.endpoints
                    .as_ref()
                    .is_some_and(|e| &e.source == ad && e.target == v.id)
                && !r.documentation.trim().is_empty()
        });
        if !attr(v, "rationale") && !chosen_for {
            add(
                "5.3",
                Missing,
                Some(&v.id),
                format!("Viewpoint \"{n}\" has no reason for being selected"),
            );
        }
    }
    let selected: HashSet<&ObjectId> = viewpoints.iter().map(|v| &v.id).collect();
    for s in &stakeholders {
        if !cx
            .incoming(&s.id, "Addresses")
            .iter()
            .any(|v| selected.contains(&v.id))
        {
            add(
                "5.3",
                Missing,
                Some(&s.id),
                format!("No selected viewpoint addresses \"{}\"", label(s)),
            );
        }
    }
    for c in &concerns {
        if !cx
            .incoming(&c.id, "Frames")
            .iter()
            .any(|v| selected.contains(&v.id))
        {
            add(
                "5.3",
                Missing,
                Some(&c.id),
                format!("No selected viewpoint frames \"{}\"", label(c)),
            );
        }
    }

    // 5.4: views, each following exactly one selected viewpoint.
    let views: Vec<_> = cx
        .out(ad, "Comprises")
        .into_iter()
        .filter(|c| c.ty == t("View"))
        .collect();
    if views.is_empty() {
        add(
            "5.4",
            Missing,
            Some(ad),
            "The description has no views".into(),
        );
    }
    for v in &views {
        let gov = cx.incoming(&v.id, "Governs");
        match gov.len() {
            0 => add(
                "5.4",
                Missing,
                Some(&v.id),
                format!("View \"{}\" follows no viewpoint", label(v)),
            ),
            1 if !selected.contains(&gov[0].id) => add(
                "5.4",
                Missing,
                Some(&v.id),
                format!(
                    "View \"{}\" follows \"{}\", which the description does not select",
                    label(v),
                    label(gov[0])
                ),
            ),
            1 => {}
            n => add(
                "5.4",
                Missing,
                Some(&v.id),
                format!(
                    "View \"{}\" follows {n} viewpoints; it should follow one",
                    label(v)
                ),
            ),
        }
    }

    // 5.6: rationale for the architecture.
    if cx.out(ad, "Rationale").is_empty() {
        add(
            "5.6",
            Missing,
            Some(ad),
            "No decision records why this architecture was chosen".into(),
        );
    }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::naf;
    use motif_meta::Value;
    use motif_model::{Command, Property};
    use std::sync::Arc;

    fn rel(ty: &str, s: &str, d: &str) -> Concept {
        Concept::relationship(t(ty), s.into(), d.into()).with_id(format!("{s}-{ty}-{d}"))
    }

    #[test]
    fn a_naf_description_is_checked_clause_by_clause() {
        let actor = Actor::person("t");
        let mut m = Model::new(Arc::new(crate::registry()));
        m.apply(&actor, naf::commands()).unwrap();

        let mut ad = Concept::element(t("ArchitectureDescription"), "Claims HLD").with_id("ad");
        ad.documentation = "How claims are handled end to end".into();
        for (k, v) in [
            ("status", "draft"),
            ("issued", "2026-12-04"),
            ("issuer", "Architecture team"),
            ("scope", "Motor claims"),
            ("context", "Insurer operations"),
        ] {
            ad.attributes.insert(k.into(), Value::String(v.into()));
        }
        let mut cmds = vec![
            ad,
            Concept::element(t("EntityOfInterest"), "Claims service").with_id("eoi"),
            Concept::element(motif_core::t("Decision"), "Buy, then extend").with_id("why"),
            Concept::element(t("View"), "Capabilities").with_id("view-c1"),
            rel("Describes", "ad", "eoi"),
            rel("Rationale", "ad", "why"),
            rel("ConformsTo", "ad", "naf"),
            rel("Comprises", "ad", "view-c1"),
            rel("Governs", "naf-C1", "view-c1"),
            rel("Identifies", "ad", "naf-col-1-concern"),
        ];
        for (id, class) in [
            ("users", "users"),
            ("buyers", "acquirers"),
            ("devs", "developers"),
        ] {
            let mut s = Concept::element(motif_core::t("Stakeholder"), id).with_id(id);
            s.properties.push(Property {
                key: "ad:class".into(),
                value: class.into(),
            });
            cmds.push(s);
            cmds.push(rel("Identifies", "ad", id));
            cmds.push(rel("HasConcern", id, "naf-col-1-concern"));
        }
        let mut select = rel("Selects", "ad", "naf-C1");
        select.documentation = "Capability planning is the first decision".into();
        cmds.push(select);
        m.apply(
            &actor,
            cmds.into_iter()
                .map(|c| Command::Create(Box::new(c)))
                .collect(),
        )
        .unwrap();

        let found = check(&m, &actor, &"ad".into());
        let messages: Vec<_> = found
            .iter()
            .map(|f| (f.clause, f.message.as_str()))
            .collect();
        // Maintainers are missing, and C1 addresses NAF's capability planners,
        // not the stakeholders this description names.
        assert!(
            messages.contains(&("5.2", "No stakeholder stands for the system's maintainers")),
            "{messages:#?}"
        );
        assert!(
            messages.contains(&("5.3", "No selected viewpoint addresses \"users\"")),
            "{messages:#?}"
        );
        assert!(
            !messages
                .iter()
                .any(|(c, _)| *c == "5.1" || *c == "5.4" || *c == "5.6"),
            "{messages:#?}"
        );
    }

    #[test]
    fn an_empty_description_misses_every_clause() {
        let actor = Actor::person("t");
        let mut m = Model::new(Arc::new(crate::registry()));
        m.apply(
            &actor,
            vec![Command::Create(Box::new(
                Concept::element(t("ArchitectureDescription"), "Empty").with_id("ad"),
            ))],
        )
        .unwrap();
        let clauses: HashSet<&str> = check(&m, &actor, &"ad".into())
            .iter()
            .map(|f| f.clause)
            .collect();
        for c in ["5.1", "5.2", "5.3", "5.4", "5.6"] {
            assert!(clauses.contains(c), "{c}");
        }
    }
}
