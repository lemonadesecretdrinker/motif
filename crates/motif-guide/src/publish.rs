//! Publish: the document, rendered from the model. Nothing is typed twice:
//! prose, tables and the list of what is still open all come from the
//! design's sections and elements. The app paints [`Doc`]; Markdown is one
//! way out of it.

use crate::design::{
    self, prop, type_label, Design, Section, Status, BASELINE, MEASURE, OWNER, PRIORITY, RACI,
    TARGET, VERIFY,
};
use crate::pack::{ScopePack, Surface};
use motif_model::security::Actor;
use motif_model::{Concept, Model, ObjectId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(String),
    /// One of a section's items, by the method's number and title.
    Subheading(String),
    Para(String),
    /// Shown when an owed section has nothing yet.
    Missing(String),
    Table {
        head: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    /// A section's model view, drawn in the document. `file` is where the
    /// Markdown export puts its picture, relative to the document.
    Figure {
        view: ObjectId,
        caption: String,
        file: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub title: String,
    /// The section number of document control, when the method keeps
    /// one for it (TARS: section 1). None: it is shown without a number.
    pub control_number: Option<usize>,
    /// Document control rows: (label, value).
    pub control: Vec<(String, String)>,
    pub blocks: Vec<Block>,
    /// Everything not yet confirmed. Blank is not yes.
    pub open: Vec<String>,
}

const OPEN: &str = "Open";

fn cell(v: Option<&str>) -> String {
    v.unwrap_or(OPEN).to_string()
}

/// Names of elements related to `c` that satisfy `pred`.
fn related<'a>(
    model: &'a Model,
    actor: &Actor,
    c: &ObjectId,
    pred: impl Fn(&Concept) -> bool,
) -> Vec<&'a Concept> {
    model
        .relationships_of(c)
        .filter_map(|r| {
            let e = r.endpoints.as_ref()?;
            let other = if &e.source == c { &e.target } else { &e.source };
            model.get(actor, other).ok()
        })
        .filter(|o| pred(o))
        .collect()
}

/// The table a section shows for its elements, by its surface; none for
/// prose sections.
pub fn section_table(
    model: &Model,
    actor: &Actor,
    s: &Section<'_>,
    sections: &[Section<'_>],
) -> Option<Block> {
    if !s.items.is_empty() {
        // Each item with a surface carries its own table.
        return None;
    }
    surface_table(model, actor, s.plan.def.surface, s, sections)
}

/// The table one surface shows for the elements it works on.
pub fn surface_table(
    model: &Model,
    actor: &Actor,
    surface: Surface,
    s: &Section<'_>,
    sections: &[Section<'_>],
) -> Option<Block> {
    let els = &s.elements;
    if els.is_empty() {
        return None;
    }
    let is = |c: &Concept, n: &str| c.ty.local_name() == n;
    let (head, rows): (Vec<&str>, Vec<Vec<String>>) = match surface {
        Surface::Prose => return None,
        Surface::Concerns => {
            let rows = els
                .iter()
                .filter(|c| is(c, "Assessment"))
                .map(|concern| {
                    let who = related(model, actor, &concern.id, |o| is(o, "Stakeholder"));
                    let answered_by: Vec<String> = related(model, actor, &concern.id, |o| {
                        !is(o, "Stakeholder") && !is(o, "Assessment")
                    })
                    .iter()
                    .filter_map(|o| {
                        sections
                            .iter()
                            .find(|x| x.elements.iter().any(|e| e.id == o.id))
                            .map(|x| x.plan.def.title.clone())
                    })
                    .collect();
                    vec![
                        who.iter()
                            .map(|w| w.name.clone())
                            .collect::<Vec<_>>()
                            .join(", "),
                        concern.name.clone(),
                        if answered_by.is_empty() {
                            "Not answered yet".into()
                        } else {
                            dedup(answered_by).join(", ")
                        },
                    ]
                })
                .collect();
            (vec!["Stakeholder", "Concern", "Addressed in"], rows)
        }
        Surface::Goals => {
            let rows = els
                .iter()
                .filter(|c| is(c, "Goal") || is(c, "Outcome"))
                .map(|g| {
                    let p = &g.properties;
                    vec![
                        g.name.clone(),
                        cell(prop(p, MEASURE)),
                        cell(prop(p, BASELINE)),
                        cell(prop(p, TARGET)),
                        cell(prop(p, OWNER)),
                    ]
                })
                .collect();
            (vec!["Goal", "Measure", "Now", "Target", "Owner"], rows)
        }
        Surface::Moscow => {
            let rank = |c: &Concept| match prop(&c.properties, PRIORITY)
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str()
            {
                "must" => 0,
                "should" => 1,
                "could" => 2,
                "won't" | "wont" => 3,
                _ => 4,
            };
            let mut reqs: Vec<&&Concept> = els.iter().filter(|c| is(c, "Requirement")).collect();
            reqs.sort_by_key(|c| rank(c));
            let rows = reqs
                .iter()
                .map(|r| {
                    let p = &r.properties;
                    let must = rank(r) == 0;
                    vec![
                        r.name.clone(),
                        r.documentation.clone(),
                        prop(p, PRIORITY).unwrap_or("Unranked").to_string(),
                        match prop(p, VERIFY) {
                            Some(v) => v.to_string(),
                            None if must => OPEN.into(),
                            None => String::new(),
                        },
                    ]
                })
                .collect();
            (vec!["ID", "Requirement", "Priority", "Verified by"], rows)
        }
        Surface::Raci => {
            let rows = els
                .iter()
                .filter(|c| is(c, "BusinessProcess") || is(c, "BusinessFunction"))
                .map(|p| {
                    let roles: Vec<String> = model
                        .relationships_of(&p.id)
                        .filter(|r| r.ty.local_name() == "AssignmentRelationship")
                        .filter_map(|r| {
                            let e = r.endpoints.as_ref()?;
                            let role = model.get(actor, &e.source).ok()?;
                            (e.target == p.id).then_some((role, r))
                        })
                        .map(|(c, r)| match prop(&r.properties, RACI) {
                            Some(x) => format!("{} ({x})", c.name),
                            None => c.name.clone(),
                        })
                        .collect();
                    vec![
                        p.name.clone(),
                        if roles.is_empty() {
                            "Nobody yet".into()
                        } else {
                            roles.join(", ")
                        },
                    ]
                })
                .collect();
            (vec!["Activity", "Who"], rows)
        }
        Surface::Swot | Surface::Roadmap => {
            let spec = crate::surface::Board::of(surface).expect("a board surface");
            let cols = crate::surface::board(s, &spec);
            let rows = cols
                .iter()
                .enumerate()
                .flat_map(|(i, col)| {
                    let label = spec.columns.get(i).copied().unwrap_or("Not placed");
                    col.iter()
                        .map(move |c| vec![label.to_string(), c.name.clone()])
                })
                .collect();
            (vec![spec.title, "Item"], rows)
        }
        Surface::ValueStreams => {
            let (stages, loose) = crate::surface::value_streams(model, s);
            let name = |id: &ObjectId| {
                els.iter()
                    .find(|c| &c.id == id)
                    .map(|c| c.name.clone())
                    .unwrap_or_default()
            };
            let mut rows: Vec<Vec<String>> = stages
                .iter()
                .map(|st| {
                    let caps: Vec<String> = st.capabilities.iter().map(name).collect();
                    vec![
                        st.name.clone(),
                        if caps.is_empty() {
                            "Nothing yet".into()
                        } else {
                            caps.join(", ")
                        },
                    ]
                })
                .collect();
            if !loose.is_empty() {
                let caps: Vec<String> = loose.iter().map(name).collect();
                rows.push(vec!["No stage yet".into(), caps.join(", ")]);
            }
            (vec!["Stage", "Capabilities it needs"], rows)
        }
        Surface::Heatmap => {
            let lv = |l: Option<u8>| l.map(|x| x.to_string()).unwrap_or_else(|| OPEN.into());
            let rows = crate::surface::heatmap(model, actor, s)
                .iter()
                .map(|r| {
                    vec![
                        r.name.clone(),
                        lv(r.today),
                        lv(r.target),
                        if r.gap() == 0 {
                            String::new()
                        } else if !r.closed_by.is_empty() {
                            r.closed_by.join(", ")
                        } else if let Some(why) = &r.accepted {
                            format!("Accepted: {why}")
                        } else {
                            "Nothing closes it".into()
                        },
                    ]
                })
                .collect();
            (vec!["Capability", "Today", "Target", "Closed by"], rows)
        }
        Surface::Canvas => {
            let name = |id: &ObjectId| {
                els.iter()
                    .find(|c| &c.id == id)
                    .map(|c| c.name.clone())
                    .unwrap_or_default()
            };
            let rows = crate::surface::canvas(s)
                .into_iter()
                .filter(|r| !r.today.is_empty() || !r.target.is_empty() || r.note.is_some())
                .map(|r| {
                    let mut today: Vec<String> = r.today.iter().map(name).collect();
                    if let Some(n) = &r.note {
                        today.insert(0, n.clone());
                    }
                    let target: Vec<String> = r.target.iter().map(name).collect();
                    vec![
                        r.name.to_string(),
                        if today.is_empty() {
                            OPEN.into()
                        } else {
                            today.join(", ")
                        },
                        if target.is_empty() {
                            OPEN.into()
                        } else {
                            target.join(", ")
                        },
                    ]
                })
                .collect();
            (vec!["Part of how we work", "Today", "Target"], rows)
        }
        Surface::Plateaus => {
            let p = crate::surface::plateaus(model, s);
            let rows = p
                .work
                .iter()
                .enumerate()
                .flat_map(|(i, col)| {
                    let label = p
                        .plateaus
                        .get(i)
                        .map(|x| x.name.clone())
                        .unwrap_or_else(|| "Not placed".into());
                    col.iter().map(move |c| vec![label.clone(), c.name.clone()])
                })
                .collect();
            (vec!["Lands in", "Work"], rows)
        }
        Surface::Diagram | Surface::Decisions => {
            let rows = els
                .iter()
                .map(|c| {
                    vec![
                        c.name.clone(),
                        type_label(c.ty.local_name()),
                        Status::of(c).as_str().to_string(),
                    ]
                })
                .collect();
            (vec!["Name", "Type", "Status"], rows)
        }
    };
    (!rows.is_empty()).then(|| Block::Table {
        head: head.into_iter().map(str::to_string).collect(),
        rows,
    })
}

/// "Belongs in the LLD" → "belongs in the LLD".
fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

fn dedup(mut v: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    v.retain(|x| seen.insert(x.clone()));
    v
}

/// The design's document. `commit` is the model commit it was rendered
/// from, if it is in Git.
pub fn document(
    model: &Model,
    actor: &Actor,
    pack: &ScopePack,
    design: &Design,
    commit: Option<&str>,
) -> Doc {
    let sections = design::sections(model, actor, pack, design);
    let (done, all) = design::progress(&sections);
    let depth = pack
        .depth(design.depth_in(pack))
        .map(|d| d.name.clone())
        .unwrap_or_else(|| format!("D{}", design.depth_in(pack)));
    let not_owed: Vec<String> = sections
        .iter()
        .filter(|s| !s.plan.owed())
        .map(|s| {
            format!(
                "{} ({})",
                s.plan.def.title,
                lower_first(&s.plan.def.not_owed)
            )
        })
        .collect();
    let mut control = vec![
        ("Version".to_string(), format!("{} draft", design.version)),
        (
            "Model commit".to_string(),
            commit.unwrap_or("Not committed yet").to_string(),
        ),
        ("Tailoring".to_string(), {
            let mut t = if not_owed.is_empty() {
                format!("{depth}.")
            } else {
                format!("{depth}. Not included: {}.", not_owed.join("; "))
            };
            let items: Vec<String> = sections
                .iter()
                .filter(|s| s.plan.owed())
                .flat_map(|s| s.not_owed.iter())
                .map(|(i, why)| format!("{} {} ({why})", i.reference, i.title))
                .collect();
            if !items.is_empty() {
                t.push_str(&format!(" Items left out: {}.", items.join("; ")));
            }
            t
        }),
        (
            "Confirmed".to_string(),
            format!("{done} of {all} model items"),
        ),
        (
            "Writing".to_string(),
            if design.ste == 0 {
                "Plain English, with no Simplified Technical English rules".to_string()
            } else {
                format!(
                    "ASD-STE100 Simplified Technical English, {}% strictness",
                    design.ste
                )
            },
        ),
    ];
    if !model.meta().purpose.trim().is_empty() {
        control.insert(0, ("Purpose".into(), model.meta().purpose.clone()));
    }
    let mut blocks = vec![];
    let mut figures = 0;
    for s in sections.iter().filter(|s| s.plan.owed()) {
        let n = s.plan.number.unwrap_or_default();
        blocks.push(Block::Heading(format!("{n}. {}", s.plan.def.title)));
        if !s.items.is_empty() {
            // The method says what the section contains: its own words
            // lead in, then each item it owes, stated or shown as open.
            for para in crate::ste::paragraphs(s.prose()) {
                blocks.push(Block::Para(para.to_string()));
            }
            for a in s.answers() {
                blocks.push(Block::Subheading(format!(
                    "{} {}",
                    a.item.reference, a.item.title
                )));
                for b in item_blocks(model, actor, &a, &design.rules()) {
                    blocks.push(b);
                }
                match a.item.surface {
                    // The section's view is the item's diagram.
                    Some(Surface::Diagram) => {
                        if let Some(v) = s.view.filter(|v| !v.children.is_empty()) {
                            figures += 1;
                            blocks.push(figure(v, figures));
                        }
                    }
                    Some(surface) => {
                        let sub = s.sub(a.item);
                        if let Some(t) = surface_table(model, actor, surface, &sub, &sections) {
                            blocks.push(t);
                        }
                    }
                    None => {}
                }
            }
            // A view with no diagram item is drawn after the items.
            let drawn = s.items.iter().any(|i| i.surface == Some(Surface::Diagram));
            if !drawn {
                if let Some(v) = s.view.filter(|v| !v.children.is_empty()) {
                    figures += 1;
                    blocks.push(figure(v, figures));
                }
            }
            continue;
        } else if s.is_empty() {
            blocks.push(Block::Missing("Open: not written yet.".into()));
            continue;
        } else {
            for para in crate::ste::paragraphs(s.prose()) {
                blocks.push(Block::Para(para.to_string()));
            }
            // No words of its own: the model writes them.
            if s.prose().trim().is_empty() {
                let words = crate::prose::from_model(model, actor, &s.elements, &design.rules());
                for para in crate::ste::paragraphs(&words) {
                    blocks.push(Block::Para(para.to_string()));
                }
            }
        }
        // The section's view, when anything is drawn on it.
        if let Some(v) = s.view.filter(|v| !v.children.is_empty()) {
            figures += 1;
            blocks.push(figure(v, figures));
        }
        if let Some(t) = section_table(model, actor, s, &sections) {
            blocks.push(t);
        }
    }
    let open = design::design_elements(&sections)
        .into_iter()
        .filter(|c| Status::of(c) != Status::Confirmed)
        .map(|c| {
            format!(
                "{} ({}) is {}",
                c.name,
                type_label(c.ty.local_name()),
                Status::of(c).as_str()
            )
        })
        .collect();
    let output = design.output_for(&pack.id);
    let part = output
        .part
        .as_ref()
        .and_then(|p| model.get(actor, p).ok())
        .map(|c| c.name.clone());
    let name = match &part {
        Some(p) => format!("{} for {p}", pack.name),
        None => pack.name.clone(),
    };
    let title = if model.meta().name.is_empty() {
        name
    } else {
        format!("{}: {name}", model.meta().name)
    };
    // Where this document sits in the design set, when there is more
    // than one output: the others, and those left out with the reason.
    let others: Vec<String> = design
        .live_outputs()
        .filter(|o| o.key != output.key)
        .map(|o| {
            let n = crate::pack::scope_pack(&o.pack)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| o.pack.to_uppercase());
            match o.part.as_ref().and_then(|p| model.get(actor, p).ok()) {
                Some(c) => format!("{n} for {}", c.name),
                None => n,
            }
        })
        .collect();
    if !others.is_empty() {
        let mut t = format!("Read with: {}.", others.join("; "));
        let left: Vec<String> = crate::set::tailoring(&crate::set::plan(model, actor, design))
            .into_iter()
            .filter(|l| !l.contains(": owed,"))
            .collect();
        if !left.is_empty() {
            t.push_str(&format!(" Tailoring: {}.", left.join("; ")));
        }
        control.insert(2.min(control.len()), ("Design set".to_string(), t));
    }
    Doc {
        title,
        control_number: pack.control_number(),
        control,
        blocks,
        open,
    }
}

/// A view drawn in the document, captioned with its own name, without a
/// scope prefix ("TOM: ") or a section number.
fn figure(v: &motif_model::view::View, n: usize) -> Block {
    let name = v
        .name
        .split_once(": ")
        .filter(|(p, _)| !p.contains(' ') || p.len() <= 12)
        .map(|(_, rest)| rest)
        .unwrap_or(&v.name);
    let name = name
        .split_once(". ")
        .filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit()))
        .map(|(_, rest)| rest)
        .unwrap_or(name);
    Block::Figure {
        view: v.id.clone(),
        caption: format!("Figure {n}. {name}"),
        file: format!("figures/figure-{n}.svg"),
    }
}

/// One item's content: the author's words, else what the model holds for
/// it, else an open line with the method's question. Then any element
/// missing a property the method requires.
pub fn item_blocks(
    model: &Model,
    actor: &Actor,
    a: &design::Answer<'_>,
    rules: &crate::ste::Rules,
) -> Vec<Block> {
    let mut out = vec![];
    if !a.words.trim().is_empty() {
        for p in crate::ste::paragraphs(a.words) {
            out.push(Block::Para(p.to_string()));
        }
    } else if !a.elements.is_empty() {
        let words = crate::prose::from_model(model, actor, &a.elements, rules);
        for p in crate::ste::paragraphs(&words) {
            out.push(Block::Para(p.to_string()));
        }
    } else {
        out.push(Block::Missing(open_line(a.item)));
    }
    for line in missing_lines(a) {
        out.push(Block::Missing(line));
    }
    out
}

/// "Not stated yet." with the method's first question.
pub fn open_line(item: &crate::pack::Item) -> String {
    match item.ask.first() {
        Some(q) => format!("Not stated yet. {q}"),
        None => format!("Not stated yet: {}", lower_first(&item.purpose)),
    }
}

/// "Owner not given: A, B." for each property the method requires.
pub fn missing_lines(a: &design::Answer<'_>) -> Vec<String> {
    let mut by: Vec<(String, Vec<String>)> = vec![];
    for (c, what) in &a.missing {
        match by.iter_mut().find(|(w, _)| w == what) {
            Some((_, v)) => v.push(c.name.clone()),
            None => by.push((what.clone(), vec![c.name.clone()])),
        }
    }
    by.into_iter()
        .map(|(what, names)| {
            let mut w = what.chars();
            let what: String = w
                .next()
                .map(|f| f.to_uppercase().chain(w).collect())
                .unwrap_or_default();
            format!("{what} not given: {}.", names.join(", "))
        })
        .collect()
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const HTML_STYLE: &str = "body{font:15px/1.5 -apple-system,Helvetica,Arial,sans-serif;max-width:52em;margin:2em auto;padding:0 1em;color:#1d1d1f}\
h1{font-size:1.8em}h2{margin-top:1.8em}h3{margin-top:1.2em}\
table{border-collapse:collapse;width:100%;margin:.8em 0}td,th{border:1px solid #d2d2d7;padding:.35em .6em;text-align:left;vertical-align:top}\
th{background:#f5f5f7}.missing{color:#b25000}figure{margin:1em 0}figure svg{max-width:100%;height:auto}\
figcaption{color:#6e6e73;font-size:.9em}@media print{body{margin:0}}";

pub const CONTROL_TITLE: &str = "Document control";

impl Doc {
    /// "1. Document control", when the method numbers it.
    pub fn control_heading(&self) -> Option<String> {
        self.control_number.map(|n| format!("{n}. {CONTROL_TITLE}"))
    }

    /// The document as one HTML page, with each figure drawn inline by
    /// `figure` (an SVG for the view), so it opens, prints and converts
    /// to PDF or Word without other files.
    pub fn to_html(&self, figure: &dyn Fn(&ObjectId) -> Option<String>) -> String {
        let mut out = format!(
            "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>{t}</title><style>{HTML_STYLE}</style></head><body>\n<h1>{t}</h1>\n",
            t = html(&self.title)
        );
        if let Some(h) = self.control_heading() {
            out.push_str(&format!("<h2>{}</h2>\n", html(&h)));
        }
        out.push_str("<table>\n");
        for (k, v) in &self.control {
            out.push_str(&format!(
                "<tr><th>{}</th><td>{}</td></tr>\n",
                html(k),
                html(v)
            ));
        }
        out.push_str("</table>\n");
        for b in &self.blocks {
            match b {
                Block::Heading(h) => out.push_str(&format!("<h2>{}</h2>\n", html(h))),
                Block::Subheading(h) => out.push_str(&format!("<h3>{}</h3>\n", html(h))),
                Block::Para(p) => out.push_str(&format!("<p>{}</p>\n", html(p))),
                Block::Missing(m) => {
                    out.push_str(&format!("<p class=\"missing\"><em>{}</em></p>\n", html(m)))
                }
                Block::Figure { view, caption, .. } => {
                    out.push_str("<figure>");
                    if let Some(svg) = figure(view) {
                        out.push_str(&svg);
                    }
                    out.push_str(&format!(
                        "<figcaption>{}</figcaption></figure>\n",
                        html(caption)
                    ));
                }
                Block::Table { head, rows } => {
                    out.push_str("<table><tr>");
                    for h in head {
                        out.push_str(&format!("<th>{}</th>", html(h)));
                    }
                    out.push_str("</tr>\n");
                    for r in rows {
                        out.push_str("<tr>");
                        for c in r {
                            out.push_str(&format!("<td>{}</td>", html(c)));
                        }
                        out.push_str("</tr>\n");
                    }
                    out.push_str("</table>\n");
                }
            }
        }
        if !self.open.is_empty() {
            out.push_str(&format!(
                "<h2>Still open ({}). Blank is not yes.</h2>\n<ul>\n",
                self.open.len()
            ));
            for o in &self.open {
                out.push_str(&format!("<li>{}</li>\n", html(o)));
            }
            out.push_str("</ul>\n");
        }
        out.push_str("</body></html>\n");
        out
    }

    pub fn to_markdown(&self) -> String {
        let mut out = format!("# {}\n\n", self.title);
        if let Some(h) = self.control_heading() {
            out.push_str(&format!("## {h}\n\n"));
        }
        out.push_str("| | |\n|---|---|\n");
        for (k, v) in &self.control {
            out.push_str(&format!("| {} | {} |\n", md_cell(k), md_cell(v)));
        }
        for b in &self.blocks {
            out.push('\n');
            match b {
                Block::Heading(h) => out.push_str(&format!("## {h}\n")),
                Block::Subheading(h) => out.push_str(&format!("### {h}\n")),
                Block::Para(p) => out.push_str(&format!("{p}\n")),
                Block::Missing(m) => out.push_str(&format!("*{m}*\n")),
                Block::Figure { caption, file, .. } => {
                    out.push_str(&format!("![{caption}]({file})\n\n*{caption}*\n"))
                }
                Block::Table { head, rows } => {
                    out.push_str(&format!(
                        "| {} |\n|{}|\n",
                        head.iter()
                            .map(|h| md_cell(h))
                            .collect::<Vec<_>>()
                            .join(" | "),
                        head.iter().map(|_| "---").collect::<Vec<_>>().join("|")
                    ));
                    for r in rows {
                        out.push_str(&format!(
                            "| {} |\n",
                            r.iter().map(|c| md_cell(c)).collect::<Vec<_>>().join(" | ")
                        ));
                    }
                }
            }
        }
        if !self.open.is_empty() {
            out.push_str(&format!(
                "\n## Still open ({}). Blank is not yes.\n\n",
                self.open.len()
            ));
            for o in &self.open {
                out.push_str(&format!("- {o}\n"));
            }
        }
        out
    }
}
