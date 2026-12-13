//! Fit a model made without a design to one, after the fact.
//!
//! A modeller may start drawing at once, with no output chosen. Later the
//! model is fitted to a design: [`crate::design::start`] records the
//! output and makes a view for each owed section, and [`advise`] says
//! where the elements already modelled belong:
//!
//! - **Place**: an element a section takes (by its type, or by the kind
//!   its domain viewpoint shows) that no section shows yet.
//! - **Move**: an element on a section's view that the section's viewpoint
//!   does not take, with the section that does, when there is one.
//! - **No home**: an element no owed section of this output takes. It
//!   stays in the model; the output does not need it, or another does.
//! - **Empty**: an owed section that nothing in the model answers yet.
//!
//! [`apply`] does the places and moves as one undo step. Elements keep
//! their types: fitting moves shapes between views, never the model.

use crate::design::{elements_on, sections, Design, Section};
use crate::pack::ScopePack;
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Concept, Model, ObjectId};
use std::collections::{BTreeMap, BTreeSet};

/// One element and what to do with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub element: ObjectId,
    pub name: String,
    /// The element's type, as a plain label ("Application Component").
    pub ty: String,
    /// The section it goes to: its key and title.
    pub section: String,
    pub title: String,
    /// Views outside the design that show it now, by name.
    pub from: Vec<String>,
}

/// An element on a section view whose viewpoint does not take it.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub element: ObjectId,
    pub name: String,
    pub ty: String,
    /// The section view it sits on: key and title.
    pub section: String,
    pub title: String,
    /// What the section takes, as type labels.
    pub takes: Vec<String>,
    /// The section that takes it, if one does: key and title.
    pub to: Option<(String, String)>,
}

/// An element no owed section of the output takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Unhomed {
    pub element: ObjectId,
    pub name: String,
    pub ty: String,
}

/// Where a model's elements belong in a design's output.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advice {
    /// The output's name.
    pub output: String,
    pub places: Vec<Place>,
    /// Elements a section answers in its writing (a table or list), not
    /// on its diagram: they need no shape moved.
    pub listed: Vec<Place>,
    pub moves: Vec<Move>,
    pub unhomed: Vec<Unhomed>,
    /// Owed sections with nothing in them and nothing to feed them: titles.
    pub empty: Vec<String>,
}

impl Advice {
    /// Nothing to place or move.
    pub fn is_fitted(&self) -> bool {
        self.places.is_empty() && self.moves.iter().all(|m| m.to.is_none())
    }

    /// How many shapes [`apply`] would place or move.
    pub fn actions(&self) -> usize {
        self.places.len() + self.moves.iter().filter(|m| m.to.is_some()).count()
    }

    /// The advice as plain lines, for a report or a terminal.
    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!(
            "Fit to {}: {} to place, {} written up, {} to move, {} with no home here, {} empty section(s)",
            self.output,
            self.places.len(),
            self.listed.len(),
            self.moves.iter().filter(|m| m.to.is_some()).count(),
            self.unhomed.len(),
            self.empty.len()
        )];
        let mut by: BTreeMap<&str, Vec<&Place>> = BTreeMap::new();
        for p in &self.places {
            by.entry(p.title.as_str()).or_default().push(p);
        }
        for (title, ps) in by {
            out.push(format!("Place in \u{201c}{title}\u{201d}:"));
            for p in ps {
                let from = if p.from.is_empty() {
                    String::new()
                } else {
                    format!(" (now on {})", p.from.join(", "))
                };
                out.push(format!("  {} ({}){from}", p.name, p.ty));
            }
        }
        let mut by: BTreeMap<&str, Vec<&Place>> = BTreeMap::new();
        for p in &self.listed {
            by.entry(p.title.as_str()).or_default().push(p);
        }
        for (title, ps) in by {
            let names: Vec<String> = ps
                .iter()
                .map(|p| format!("{} ({})", p.name, p.ty))
                .collect();
            out.push(format!(
                "Written up in \u{201c}{title}\u{201d}: {}",
                names.join(", ")
            ));
        }
        for m in &self.moves {
            let why = format!(
                "\u{201c}{}\u{201d} shows {}",
                m.title,
                if m.takes.is_empty() {
                    "other things".to_string()
                } else {
                    m.takes.join(", ")
                }
            );
            match &m.to {
                Some((_, to)) => out.push(format!(
                    "Move {} ({}) to \u{201c}{to}\u{201d}: {why}",
                    m.name, m.ty
                )),
                None => out.push(format!(
                    "{} ({}) does not belong on \u{201c}{}\u{201d}: {why}; no section here takes it",
                    m.name, m.ty, m.title
                )),
            }
        }
        if !self.unhomed.is_empty() {
            out.push("No home in this output (stays in the model):".into());
            for u in &self.unhomed {
                out.push(format!("  {} ({})", u.name, u.ty));
            }
        }
        for e in &self.empty {
            out.push(format!("Nothing yet for \u{201c}{e}\u{201d}"));
        }
        out
    }
}

/// The plain label for an element's type: its domain kind when it has
/// one ("Firewall"), else its type split into words.
fn ty_label(c: &Concept) -> String {
    if let Some((_, k)) = motif_domain::kind_of(c) {
        return k.name.clone();
    }
    crate::design::type_label(c.ty.local_name())
}

/// The types a section takes: its usual types and those it is fed.
fn takes(s: &Section<'_>) -> Vec<String> {
    let mut t: Vec<String> = s.plan.def.types.clone();
    for f in &s.plan.def.feed {
        if !t.contains(f) {
            t.push(f.clone());
        }
    }
    t
}

/// Whether a section's viewpoint takes an element: its type is one the
/// section takes, and when the section is drawn for a domain viewpoint,
/// an element of that domain is one of the viewpoint's kinds.
fn fits(s: &Section<'_>, c: &Concept) -> bool {
    let t = takes(s);
    if !t.is_empty() && !t.iter().any(|x| x == c.ty.local_name()) {
        return false;
    }
    let Some((d, id)) = s.plan.def.view.as_deref().and_then(|v| v.split_once(':')) else {
        return true;
    };
    let Some(dom) = motif_domain::domain(d) else {
        return true;
    };
    let Some(vp) = dom.viewpoint(id) else {
        return true;
    };
    match motif_domain::kind_of(c) {
        Some((dd, k)) if dd.id == dom.id => vp.kinds.iter().any(|x| dd.is_a(&k.id, x)),
        _ => true,
    }
}

/// On a section's view as the other end of a relationship the section
/// draws for context (a control's implementer on a coverage view).
fn is_context(model: &Model, s: &Section<'_>, c: &Concept, on: &BTreeSet<ObjectId>) -> bool {
    let ctx = &s.plan.def.context;
    !ctx.is_empty()
        && model.relationships_of(&c.id).any(|r| {
            ctx.iter().any(|t| t == r.ty.local_name())
                && r.endpoints.as_ref().is_some_and(|e| {
                    let other = if e.source == c.id {
                        &e.target
                    } else {
                        &e.source
                    };
                    on.contains(other)
                })
        })
}

/// Where the model's elements belong in the output `pack` of `design`.
pub fn advise(model: &Model, actor: &Actor, pack: &ScopePack, design: &Design) -> Advice {
    let secs = sections(model, actor, pack, design);
    let owed: Vec<&Section<'_>> = secs.iter().filter(|s| s.plan.owed()).collect();
    let title = |s: &Section<'_>| match s.plan.number {
        Some(n) => format!("{n}. {}", s.plan.def.title),
        None => s.plan.def.title.clone(),
    };
    // Views outside the design, by element.
    let mut free: BTreeMap<ObjectId, Vec<String>> = BTreeMap::new();
    let mut on_sections: BTreeSet<ObjectId> = BTreeSet::new();
    for v in model.visible_views(actor) {
        let section = crate::design::prop(&v.properties, crate::design::SECTION).is_some();
        for c in elements_on(model, actor, v) {
            if section {
                on_sections.insert(c.id.clone());
            } else {
                free.entry(c.id.clone()).or_default().push(v.name.clone());
            }
        }
    }
    let mut advice = Advice {
        output: pack.name.clone(),
        ..Advice::default()
    };
    let mut homed: BTreeSet<ObjectId> = BTreeSet::new();
    for s in &owed {
        let placeable = s.placeable();
        for id in &s.fed {
            homed.insert(id.clone());
            let Ok(c) = model.get(actor, id) else {
                continue;
            };
            let to = if placeable.contains(id) {
                &mut advice.places
            } else {
                &mut advice.listed
            };
            to.push(Place {
                element: id.clone(),
                name: c.name.clone(),
                ty: ty_label(c),
                section: s.key.clone(),
                title: title(s),
                from: free.get(id).cloned().unwrap_or_default(),
            });
        }
    }
    for s in &owed {
        let Some(v) = s.view else { continue };
        let on: BTreeSet<ObjectId> = elements_on(model, actor, v)
            .iter()
            .map(|c| c.id.clone())
            .collect();
        for c in elements_on(model, actor, v) {
            homed.insert(c.id.clone());
            if fits(s, c) || is_context(model, s, c, &on) {
                continue;
            }
            let to = owed
                .iter()
                .find(|o| o.key != s.key && o.view.is_some() && fits(o, c) && !takes(o).is_empty())
                .map(|o| (o.key.clone(), title(o)));
            advice.moves.push(Move {
                element: c.id.clone(),
                name: c.name.clone(),
                ty: ty_label(c),
                section: s.key.clone(),
                title: title(s),
                takes: takes(s)
                    .iter()
                    .map(|t| crate::design::type_label(t))
                    .collect(),
                to,
            });
        }
        if s.elements.is_empty() && s.fed.is_empty() && !takes(s).is_empty() {
            advice.empty.push(title(s));
        }
    }
    for c in model.visible(actor) {
        if c.endpoints.is_some() || homed.contains(&c.id) || on_sections.contains(&c.id) {
            continue;
        }
        // Only things drawn somewhere or of a modelled type count; the
        // design's own records (controls catalogue rows) are elements too.
        advice.unhomed.push(Unhomed {
            element: c.id.clone(),
            name: c.name.clone(),
            ty: ty_label(c),
        });
    }
    advice.unhomed.sort_by(|a, b| a.name.cmp(&b.name));
    advice
}

/// Place and move the shapes the advice names. One undo step: one
/// command per view changed.
pub fn apply(model: &Model, actor: &Actor, advice: &Advice) -> Vec<Command> {
    let mut views: BTreeMap<ObjectId, View> = BTreeMap::new();
    let view_of = |key: &str| crate::design::section_view(model, actor, key).cloned();
    // Take moved shapes off the views they do not fit.
    for m in advice.moves.iter().filter(|m| m.to.is_some()) {
        let Some(v) = view_of(&m.section) else {
            continue;
        };
        let v = views.entry(v.id.clone()).or_insert(v);
        let shapes: Vec<ObjectId> = v
            .objects()
            .iter()
            .filter(|o| o.concept.as_ref() == Some(&m.element))
            .map(|o| o.id.clone())
            .collect();
        motif_edit::view::remove_shapes(v, &shapes);
    }
    // Then put each on its section's view.
    let mut wanted: BTreeMap<String, Vec<ObjectId>> = BTreeMap::new();
    for p in &advice.places {
        wanted
            .entry(p.section.clone())
            .or_default()
            .push(p.element.clone());
    }
    for m in &advice.moves {
        if let Some((key, _)) = &m.to {
            wanted
                .entry(key.clone())
                .or_default()
                .push(m.element.clone());
        }
    }
    for (key, ids) in wanted {
        let Some(v) = view_of(&key) else { continue };
        let v = views.entry(v.id.clone()).or_insert(v);
        crate::design::place_on(model, v, &ids);
    }
    views
        .into_values()
        .map(|v| Command::ReplaceView(Box::new(v)))
        .collect()
}

/// The outputs a model could be fitted to, best first: each workable
/// scope with how many of the model's elements its sections take.
pub fn rank(model: &Model, actor: &Actor) -> Vec<(String, String, usize)> {
    let elements: Vec<&Concept> = model
        .visible(actor)
        .filter(|c| c.endpoints.is_none())
        .collect();
    let mut out: Vec<(String, String, usize)> = crate::pack::catalogue()
        .scopes
        .iter()
        .filter_map(|card| {
            let pack = crate::pack::scope_pack(&card.id)?;
            let mut types: BTreeSet<&str> = BTreeSet::new();
            for s in &pack.sections {
                types.extend(s.types.iter().map(String::as_str));
                types.extend(s.feed.iter().map(String::as_str));
            }
            let n = elements
                .iter()
                .filter(|c| types.contains(c.ty.local_name()))
                .count();
            Some((card.id.clone(), card.name.clone(), n))
        })
        .collect();
    // Stable: equal counts keep the catalogue's order.
    out.sort_by_key(|x| std::cmp::Reverse(x.2));
    out
}
