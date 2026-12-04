//! The packs Motif knows, for the packs browser: scopes, the method
//! guidance behind them, languages, techniques and translations. Each is
//! data that can be reviewed and changed; this lists what this build holds
//! and what is still to write, without pretending the rest exists.

use crate::pack::{scope_packs, Catalogue, Surface, SCOPE_SOURCES};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Scope,
    Method,
    Language,
    Technique,
    Translation,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Scope,
        Kind::Method,
        Kind::Language,
        Kind::Technique,
        Kind::Translation,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Kind::Scope => "Scopes",
            Kind::Method => "Methods (the guidance)",
            Kind::Language => "Languages and frameworks",
            Kind::Technique => "Techniques",
            Kind::Translation => "Translations",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Unique across the library: kind and id.
    pub key: String,
    pub kind: Kind,
    pub name: String,
    /// The small line under the name.
    pub note: String,
    /// What it says, as written: the pack itself where there is one.
    pub source: String,
    /// Still to write: listed so the gaps show.
    pub to_write: bool,
}

fn entry(kind: Kind, id: &str, name: &str, note: &str, source: String, to_write: bool) -> Entry {
    let k = match kind {
        Kind::Scope => "scope",
        Kind::Method => "method",
        Kind::Language => "language",
        Kind::Technique => "technique",
        Kind::Translation => "translation",
    };
    Entry {
        key: format!("{k}/{id}"),
        kind,
        name: name.into(),
        note: note.into(),
        source,
        to_write,
    }
}

fn surface_note(s: Surface) -> Option<(&'static str, &'static str, &'static str)> {
    // (id, name, what it writes)
    Some(match s {
        Surface::Swot => (
            "swot",
            "SWOT",
            "Assessments and drivers sorted by motif:swot = Strength, Weakness, Opportunity or Threat. Every weakness and threat should be answered by a goal, course of action, requirement or principle; the partner flags the ones that are not.",
        ),
        Surface::Moscow => (
            "moscow",
            "MoSCoW",
            "Requirements sorted by motif:priority = Must, Should, Could or Won't, each with motif:verify = Test, Analysis, Inspection or Demonstration. A Must needs a way to check it.",
        ),
        Surface::Raci => (
            "raci",
            "RACI",
            "Assignment relationships from roles to activities carry motif:raci = R, A, C or I. Each activity needs exactly one A.",
        ),
        Surface::Goals => (
            "scorecard",
            "Goals and measures (scorecard)",
            "Goals and outcomes carry motif:measure, motif:baseline, motif:target and motif:owner.",
        ),
        Surface::Roadmap => (
            "roadmap",
            "Roadmap (now, next, later)",
            "Work packages, deliverables, plateaus and events sorted by motif:horizon = Now, Next or Later.",
        ),
        Surface::Diagram => (
            "diagram",
            "Section diagram",
            "The section's own view, drawn Simple for anyone or in ArchiMate notation.",
        ),
        _ => return None,
    })
}

/// Every pack in the library, in browser order.
pub fn library(catalogue: &Catalogue) -> Vec<Entry> {
    let packs = scope_packs();
    let mut out = vec![];
    for (id, src) in SCOPE_SOURCES {
        let Some(p) = packs.iter().find(|p| p.id == id) else {
            continue;
        };
        out.push(entry(
            Kind::Scope,
            id,
            &p.name,
            &format!("built-in · {} sections", p.sections.len()),
            src.to_string(),
            false,
        ));
    }
    let waiting = catalogue
        .scopes
        .iter()
        .filter(|s| !packs.iter().any(|p| p.id == s.id))
        .map(|s| format!("- {} ({})", s.name, crate::pack::wave_name(s.wave)))
        .collect::<Vec<_>>();
    if !waiting.is_empty() {
        out.push(entry(
            Kind::Scope,
            "to-write",
            &format!("{} more scope cards", waiting.len()),
            "in the gallery · packs to write",
            format!(
                "These scopes have a card in the gallery and a place in the build order, but no pack yet:\n\n{}",
                waiting.join("\n")
            ),
            true,
        ));
    }
    for p in &packs {
        let mut src = format!(
            "method: {}\napplies to: scope/{}\nsections:\n",
            p.method, p.id
        );
        for s in &p.sections {
            src.push_str(&format!(
                "  {} ({}):\n    guided: {}\n    pro: {}\n",
                s.id, s.level, s.ask.guided, s.ask.pro
            ));
            match &s.owed {
                crate::pack::Owed::Depth(d) => src.push_str(&format!("    owed from depth {d}\n")),
                crate::pack::Owed::Trigger(t) => {
                    src.push_str(&format!("    owed when {t} is ticked\n"))
                }
                _ => {}
            }
        }
        let name = p.method.split(" (").next().unwrap_or(&p.method);
        let from = p
            .method
            .split_once(" (")
            .map(|(_, r)| r.trim_end_matches(')').to_string())
            .unwrap_or_default();
        out.push(entry(
            Kind::Method,
            &p.id,
            name,
            &format!("built-in · {from}"),
            src,
            false,
        ));
    }
    out.push(entry(
        Kind::Method,
        "review",
        "Your review rules",
        "team repo · to write",
        "A method change is a merge request on the pack in Git: the method's owners review it, and every design that uses the method sees the change on its next open.".into(),
        true,
    ));
    out.push(entry(
        Kind::Language,
        "archimate",
        "ArchiMate 3.2",
        "built-in",
        "Every element and relationship type, the rules for which relationships are allowed between which types, and the standard viewpoints. Each design element is typed in ArchiMate from the moment it is made.".into(),
        false,
    ));
    for (id, name) in [
        ("sysml", "SysML v2"),
        ("naf", "NAF v4"),
        ("owl", "OWL 2 and SKOS"),
        ("bpmn", "BPMN 2"),
        ("c4", "C4"),
        ("lean", "Lean value stream"),
    ] {
        out.push(entry(
            Kind::Language,
            id,
            name,
            "comes with the shared metamodel",
            format!("{name} hangs off the baseline metamodel, so its elements map to and from ArchiMate. It arrives with that work and is not in this build yet."),
            true,
        ));
    }
    let mut seen = vec![];
    for p in &packs {
        for s in &p.sections {
            if let Some((id, name, what)) = surface_note(s.surface) {
                if !seen.contains(&id) {
                    seen.push(id);
                    out.push(entry(
                        Kind::Technique,
                        id,
                        name,
                        "technique · built-in",
                        what.into(),
                        false,
                    ));
                }
            }
        }
    }
    out.push(entry(
        Kind::Translation,
        "archi",
        "ArchiMate ⇄ Archi files",
        "built-in · lossless",
        "Opens and saves Archi's .archimate files. Motif's own properties (status, owner, priority and the rest) travel as Archi properties, so a round trip keeps them.".into(),
        false,
    ));
    for (id, name) in [
        ("sysml", "ArchiMate ⇄ SysML v2"),
        ("naf", "ArchiMate ⇄ NAF v4"),
        ("owl", "Any language ⇄ OWL"),
    ] {
        out.push(entry(
            Kind::Translation,
            id,
            name,
            "mapping · to write",
            "A mapping between languages through the baseline metamodel, graded by how much meaning survives. It arrives with the metamodel work.".into(),
            true,
        ));
    }
    out
}
