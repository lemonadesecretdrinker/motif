//! The dictionary: every element with its definition, other names, kind and
//! where it is used (NAF A1 Meta-Data Definitions, the old AV-2 Integrated
//! Dictionary). It is read from the model, so it cannot drift from it.
//!
//! Checks: entries with no definition; one name used for things of
//! different kinds (a homonym); the same thing twice; another name that is
//! some other entry's name; and terms that classify nothing.

use crate::{aliases, kind_label, normal, Family, Finding, Lexicon, Severity};
use motif_model::security::Actor;
use motif_model::{Concept, Model, ObjectId};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

/// One dictionary entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: ObjectId,
    pub name: String,
    /// Framework concept or type (`Information Element`).
    pub kind: String,
    /// The language type (`archimate:BusinessObject`).
    pub ty: String,
    /// The core concept (`Information`).
    pub core: String,
    pub level: String,
    pub definition: String,
    pub aliases: Vec<String>,
    /// Names of the views it appears on.
    pub views: Vec<String>,
    /// Terms that classify it, or for a term, what it classifies.
    pub links: Vec<String>,
    pub is_term: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dictionary {
    pub title: String,
    pub entries: Vec<Entry>,
    pub findings: Vec<Finding>,
}

/// Build the dictionary of the elements `select` picks.
pub fn build(
    model: &Model,
    actor: &Actor,
    lexicon: &Lexicon,
    select: impl Fn(&Concept) -> bool,
) -> Dictionary {
    let chosen: Vec<&Concept> = model
        .visible(actor)
        .filter(|c| c.endpoints.is_none() && select(c))
        .collect();
    let names: HashMap<&ObjectId, &str> = model
        .visible(actor)
        .map(|c| (&c.id, c.name.as_str()))
        .collect();
    let mut on_views: HashMap<ObjectId, Vec<String>> = HashMap::new();
    for v in model.visible_views(actor) {
        for o in v.objects() {
            if let Some(c) = &o.concept {
                let list = on_views.entry(c.clone()).or_default();
                if !list.contains(&v.name) {
                    list.push(v.name.clone());
                }
            }
        }
    }
    let mut d = Dictionary {
        title: format!("{} dictionary", model.meta().name),
        ..Default::default()
    };
    let terms: std::collections::HashSet<ObjectId> = chosen
        .iter()
        .filter(|c| lexicon.is_term(model, c))
        .map(|c| c.id.clone())
        .collect();
    // Classification links: an association between a term and anything.
    let mut links: HashMap<ObjectId, Vec<String>> = HashMap::new();
    for r in model.visible(actor) {
        let Some(e) = &r.endpoints else { continue };
        if Family::of(&r.ty) != Family::Association {
            continue;
        }
        for (a, b) in [(&e.source, &e.target), (&e.target, &e.source)] {
            if terms.contains(a) && !terms.contains(b) {
                links
                    .entry(a.clone())
                    .or_default()
                    .push(names.get(b).unwrap_or(&"").to_string());
                links
                    .entry(b.clone())
                    .or_default()
                    .push(names.get(a).unwrap_or(&"").to_string());
            }
        }
    }
    for c in &chosen {
        let p = lexicon.place(model, c);
        d.entries.push(Entry {
            id: c.id.clone(),
            name: c.name.clone(),
            kind: kind_label(&p, c),
            ty: c.ty.to_string(),
            core: p
                .core
                .as_ref()
                .map(|t| t.local_name().to_string())
                .unwrap_or_else(|| "(none)".into()),
            level: p
                .level
                .map(|l| l.as_str().replace('_', " "))
                .unwrap_or_default(),
            definition: c.documentation.trim().to_string(),
            aliases: aliases(c),
            views: on_views.remove(&c.id).unwrap_or_default(),
            links: links.remove(&c.id).unwrap_or_default(),
            is_term: terms.contains(&c.id),
        });
    }
    d.entries.sort_by_key(|e| e.name.to_lowercase());
    // Checks.
    let undefined: Vec<&Entry> = d
        .entries
        .iter()
        .filter(|e| e.definition.is_empty())
        .collect();
    for e in &undefined {
        d.findings.push(Finding {
            severity: if e.is_term {
                Severity::Error
            } else {
                Severity::Warning
            },
            message: format!("{} ({}) has no definition", e.name, e.kind),
            elements: vec![e.id.clone()],
        });
    }
    let mut by_name: BTreeMap<String, Vec<&Entry>> = BTreeMap::new();
    for e in &d.entries {
        by_name.entry(normal(&e.name)).or_default().push(e);
    }
    for list in by_name.values().filter(|l| l.len() > 1) {
        let mut kinds: Vec<&str> = list.iter().map(|e| e.kind.as_str()).collect();
        kinds.sort();
        kinds.dedup();
        let (severity, what) = if kinds.len() > 1 {
            (
                Severity::Warning,
                format!(
                    "\u{201c}{}\u{201d} names {} different kinds of thing ({}); say which is meant, or rename one",
                    list[0].name,
                    kinds.len(),
                    kinds.join(", ")
                ),
            )
        } else {
            (
                Severity::Warning,
                format!(
                    "\u{201c}{}\u{201d} is in the model {} times as a {}; merge them if they are the same thing",
                    list[0].name,
                    list.len(),
                    kinds[0]
                ),
            )
        };
        d.findings.push(Finding {
            severity,
            message: what,
            elements: list.iter().map(|e| e.id.clone()).collect(),
        });
    }
    for e in &d.entries {
        for a in &e.aliases {
            if let Some(other) = by_name
                .get(&normal(a))
                .and_then(|l| l.iter().find(|o| o.id != e.id))
            {
                d.findings.push(Finding {
                    severity: Severity::Info,
                    message: format!(
                        "{}'s other name \u{201c}{a}\u{201d} is also the name of {} ({}); if they are the same thing, keep one",
                        e.name, other.name, other.kind
                    ),
                    elements: vec![e.id.clone(), other.id.clone()],
                });
            }
        }
        if e.is_term && e.links.is_empty() {
            d.findings.push(Finding {
                severity: Severity::Info,
                message: format!("the term {} classifies nothing in the model", e.name),
                elements: vec![e.id.clone()],
            });
        }
    }
    d.findings.sort_by_key(|f| f.severity);
    d
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl Dictionary {
    /// A Markdown table, then the findings.
    pub fn markdown(&self) -> String {
        let mut o = format!(
            "# {}\n\n| Name | Kind | Core | Definition | Other names | Used on |\n|---|---|---|---|---|---|\n",
            self.title
        );
        let cell = |s: &str| s.replace('|', "\\|").replace('\n', " ");
        for e in &self.entries {
            let _ = writeln!(
                o,
                "| {} | {} | {} | {} | {} | {} |",
                cell(&e.name),
                cell(&e.kind),
                cell(&e.core),
                if e.definition.is_empty() {
                    "_(none)_".into()
                } else {
                    cell(&e.definition)
                },
                cell(&e.aliases.join(", ")),
                cell(&e.views.join(", "))
            );
        }
        if !self.findings.is_empty() {
            o.push_str("\n## Checks\n\n");
            for f in &self.findings {
                let _ = writeln!(o, "- **{}**: {}", f.severity.label(), f.message);
            }
        }
        o
    }

    /// A page to read or print, with the findings first.
    pub fn html(&self) -> String {
        let mut rows = String::new();
        for e in &self.entries {
            let def = if e.definition.is_empty() {
                "<span class=none>No definition</span>".to_string()
            } else {
                esc(&e.definition)
            };
            let _ = write!(
                rows,
                "<tr{}><td class=name>{}</td><td><span class=kind>{}</span></td><td class=core>{}<br><small>{}</small></td><td>{def}{}</td><td>{}</td><td>{}</td></tr>",
                if e.is_term { " class=term" } else { "" },
                esc(&e.name),
                esc(&e.kind),
                esc(&e.core),
                esc(&e.level),
                if e.links.is_empty() {
                    String::new()
                } else {
                    format!(
                        "<div class=links>{} {}</div>",
                        if e.is_term { "Classifies" } else { "Term:" },
                        esc(&e.links.join(", "))
                    )
                },
                esc(&e.aliases.join(", ")),
                esc(&e.views.join(", "))
            );
        }
        let mut checks = String::new();
        for f in &self.findings {
            let _ = write!(
                checks,
                "<li class={}><b>{}</b> {}</li>",
                f.severity.label(),
                f.severity.label(),
                esc(&f.message)
            );
        }
        format!(
            r#"<!DOCTYPE html><html><head><meta charset=utf-8><title>{t}</title><style>
body{{font:14px/1.45 -apple-system,"Helvetica Neue",Arial,sans-serif;margin:28px;color:#1d1d1f}}
h1{{font-size:22px;margin:0 0 4px}} .sub{{color:#6e6e73;margin-bottom:18px}}
table{{border-collapse:collapse;width:100%}} th,td{{text-align:left;vertical-align:top;padding:7px 10px;border-bottom:1px solid #e5e5ea}}
th{{font-size:12px;color:#6e6e73;font-weight:600;background:#f5f5f7}} .name{{font-weight:600}}
.kind{{background:#eef3ff;color:#2450b2;border-radius:10px;padding:1px 8px;font-size:12px;white-space:nowrap}}
.term .kind{{background:#f3ecff;color:#6a3bb5}} .core{{color:#3a3a3c;font-size:12px}} small{{color:#8e8e93}}
.none{{color:#c4291c}} .links{{color:#6e6e73;font-size:12px;margin-top:3px}}
ul{{padding-left:18px}} li{{margin:3px 0}} li.error b{{color:#c4291c}} li.warning b{{color:#b26a00}} li.note b{{color:#6e6e73}}
</style></head><body><h1>{t}</h1><div class=sub>{n} entries, read from the model. Every entry is typed: its kind, its language type and its core concept.</div>
<h3>Checks</h3><ul>{checks}</ul><table><tr><th>Name</th><th>Kind</th><th>Core concept</th><th>Definition</th><th>Other names</th><th>Used on</th></tr>{rows}</table></body></html>"#,
            t = esc(&self.title),
            n = self.entries.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_model::sample;

    #[test]
    fn the_dictionary_types_every_entry_and_finds_gaps() {
        let (m, a) = sample();
        let d = build(&m, &a, &Lexicon::default(), |_| true);
        assert_eq!(d.entries.len(), 66);
        assert!(
            d.entries.iter().all(|e| e.core != "(none)"),
            "{:?}",
            d.entries
                .iter()
                .filter(|e| e.core == "(none)")
                .map(|e| &e.name)
                .collect::<Vec<_>>()
        );
        let casualty = d.entries.iter().find(|e| e.name == "Casualty").unwrap();
        assert_eq!(casualty.core, "Term");
        assert_eq!(casualty.kind, "Term");
        assert!(casualty.links.contains(&"Casualty record".to_string()));
        let m = d.markdown();
        // SAR has no definition and its other name is a capability's name.
        assert!(m.contains("SAR (Term) has no definition"), "{m}");
        assert!(
            m.contains("\u{201c}Search and rescue\u{201d} is also the name"),
            "{m}"
        );
        // "Search area" is both an information element and (nowhere else) fine;
        // "Lifeboat" is a node only.
        assert!(d.html().contains("<table>"));
    }
}
