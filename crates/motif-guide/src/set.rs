//! The design set: one design, many outputs.
//!
//! As in TARS (§5.6), a design is not one document. The depth and the
//! discipline modules decide which documents it owes: a High-Level
//! Architecture, then a Low-Level Design from D2, a Detailed Design from
//! D3, a Service Design Package when someone will run it, and so on. Each
//! is an [`Output`] of the same model, so a thing is modelled once and
//! every output that asks for it shows it.
//!
//! The subject can be a whole system. The design names the system
//! (`motif:system`), its parts are the elements composed into it, and an
//! output can be about the whole system or one part (a Low-Level Design
//! per subsystem). Struck outputs keep their reason: that is the
//! tailoring statement for the set.

use crate::design::{self, with_prop, Design, Output, MODULES, OUTPUT, OUTPUTS, SECTION, SYSTEM};
use crate::pack::{scope_pack, ScopePack};
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Concept, Model, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, VecDeque};
use std::sync::OnceLock;

/// A discipline module (TARS §5.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Module {
    pub id: String,
    pub name: String,
    pub text: String,
    /// Always selected (M7 Security).
    #[serde(default)]
    pub always: bool,
}

/// A kind of document the method knows (TARS templates A to I).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocKind {
    pub letter: String,
    /// The scope pack that writes it.
    pub pack: String,
    pub name: String,
    pub levels: String,
    pub purpose: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetData {
    pub source: String,
    pub modules: Vec<Module>,
    /// Modules that mean something is being delivered, so the system
    /// documents apply.
    pub delivering: Vec<String>,
    /// Every document kind, in the method's order.
    pub documents: Vec<DocKind>,
}

/// The method's data: modules and document kinds.
pub fn data() -> &'static SetData {
    static DATA: OnceLock<SetData> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../scopes/set.json")).expect("built-in set data")
    })
}

pub fn module(id: &str) -> Option<&'static Module> {
    data().modules.iter().find(|m| m.id == id)
}

pub fn document(pack: &str) -> Option<&'static DocKind> {
    data().documents.iter().find(|d| d.pack == pack)
}

/// Whether two packs are documents of the same method and so are worked
/// to the same depth (the project's depth, in TARS).
pub fn shares_depth(a: &str, b: &str) -> bool {
    document(a).is_some() && document(b).is_some()
}

/// The outputs an output realises, so what they show feeds it too: an LLD
/// realises its HLA, a Detailed Design both.
pub fn reads_from(pack: &str) -> &'static [&'static str] {
    match pack {
        "lld" => &["hld"],
        "dd" => &["hld", "lld"],
        "sdp" | "vv" => &["hld", "lld", "dd"],
        "pd" => &["hld"],
        _ => &[],
    }
}

/// The modules the ticked triggers suggest, with M7 Security always, and
/// M11 Support from D2 (almost everything is supported).
pub fn suggested_modules(pack: &ScopePack, ticked: &[String], depth: u8) -> Vec<String> {
    let mut out: Vec<String> = vec!["M7".into()];
    for t in pack.triggers.iter().filter(|t| ticked.contains(&t.id)) {
        for m in &t.modules {
            if !out.contains(m) {
                out.push(m.clone());
            }
        }
    }
    if depth >= 2 && !out.iter().any(|m| m == "M11") {
        out.push("M11".into());
    }
    sort_modules(&mut out);
    out
}

/// Modules in the method's order.
pub fn sort_modules(v: &mut Vec<String>) {
    let rank = |m: &String| {
        data()
            .modules
            .iter()
            .position(|x| &x.id == m)
            .unwrap_or(usize::MAX)
    };
    v.sort_by_key(rank);
    v.dedup();
}

/// What the method says about one document kind for this depth and these
/// modules: owed, and why, or not, and why not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub owed: bool,
    pub why: String,
}

/// TARS §5.6 step 3: the documents a design owes. System documents apply
/// when something is delivered (HLA; LLD from D2; DD from D3); modules add
/// their own. With no modules chosen yet, the design is taken to deliver.
pub fn rule(kind: &DocKind, depth: u8, modules: &[String]) -> Rule {
    let has = |m: &str| modules.iter().any(|x| x == m);
    let delivering = modules.is_empty() || data().delivering.iter().any(|m| has(m));
    let analysis_only =
        (has("M14") || has("M15") || has("M16")) && !delivering && !has("M13") && !has("M18");
    let system = |from: u8, name: &str| -> Rule {
        if analysis_only {
            Rule {
                owed: false,
                why: "nothing is delivered: analysis only".into(),
            }
        } else if depth >= from {
            Rule {
                owed: true,
                why: if from == 1 {
                    "every delivery has one".into()
                } else {
                    format!("{name} at D{depth}")
                },
            }
        } else {
            Rule {
                owed: false,
                why: format!("from D{from}"),
            }
        }
    };
    let by_module = |m: &str, from: u8| -> Rule {
        let name = module(m).map(|x| x.name.as_str()).unwrap_or(m);
        if !has(m) {
            Rule {
                owed: false,
                why: format!("{m} {name} is not selected"),
            }
        } else if depth < from {
            Rule {
                owed: false,
                why: format!("{m} {name}, from D{from}"),
            }
        } else {
            Rule {
                owed: true,
                why: format!("{m} {name}"),
            }
        }
    };
    match kind.letter.as_str() {
        "A" => system(1, "delivering"),
        "B" => system(2, "delivering"),
        "C" => system(3, "delivering"),
        "D" => by_module("M13", 2),
        "E" => by_module("M14", 1),
        "F" => by_module("M15", 1),
        "G" => by_module("M16", 1),
        "H" => by_module("M17", 1),
        "I" => by_module("M18", 1),
        _ => Rule {
            owed: false,
            why: String::new(),
        },
    }
}

/// Where an output stands in the set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// In the set and being written.
    Working,
    /// In the set, but struck out, with the reason.
    Struck(String),
    /// The method owes it and it is not in the set yet.
    Owed,
    /// The method does not owe it, with the reason.
    NotOwed(String),
}

/// One line of the design set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The output, once it is in the set.
    pub output: Option<Output>,
    pub pack: String,
    /// The document's name ("Low-Level Design").
    pub name: String,
    /// Short name for chips ("LLD").
    pub short: String,
    /// The method's letter, for TARS documents.
    pub letter: Option<String>,
    pub levels: String,
    /// The part it is about, by name. None: the whole system.
    pub part: Option<String>,
    pub state: State,
    /// Why the method owes it (or added by hand, with the reason).
    pub why: String,
    /// A pack exists to write it.
    pub workable: bool,
}

fn row_of(
    model: &Model,
    actor: &Actor,
    out: Option<&Output>,
    pack: &str,
    why: String,
    state: State,
) -> Row {
    let p = scope_pack(pack);
    let kind = document(pack);
    Row {
        output: out.cloned(),
        pack: pack.to_string(),
        name: kind
            .map(|k| k.name.clone())
            .or_else(|| p.as_ref().map(|p| p.name.clone()))
            .unwrap_or_else(|| pack.to_uppercase()),
        short: p
            .as_ref()
            .map(|p| p.short_name().to_string())
            .unwrap_or_else(|| short_of(pack)),
        letter: kind.map(|k| k.letter.clone()),
        levels: kind
            .map(|k| k.levels.clone())
            .or_else(|| p.as_ref().map(|p| p.levels.clone()))
            .unwrap_or_default(),
        part: out.and_then(|o| o.part.as_ref()).map(|id| {
            model
                .get(actor, id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|_| "a missing part".into())
        }),
        state,
        why,
        workable: p.is_some(),
    }
}

fn short_of(pack: &str) -> String {
    match pack {
        "dd" => "DD",
        "sdp" => "SDP",
        "bar" => "BAR",
        "ear" => "EAR",
        "exr" => "EXR",
        "vv" => "V&V",
        "pd" => "PD",
        _ => return pack.to_uppercase(),
    }
    .to_string()
}

/// The modules a design is gated by: those chosen, else those its
/// answers suggest.
pub fn modules_of(design: &Design) -> Vec<String> {
    if !design.modules.is_empty() {
        return design.modules.clone();
    }
    scope_pack(&design.scope)
        .map(|p| suggested_modules(&p, &design.triggers, design.depth))
        .unwrap_or_default()
}

/// The design set, in the method's order: every TARS document (in the set,
/// owed, or not owed with the reason), then the other outputs on the
/// design (strategy, TOM, infrastructure...).
pub fn plan(model: &Model, actor: &Actor, design: &Design) -> Vec<Row> {
    let modules = modules_of(design);
    let mut rows = vec![];
    for kind in &data().documents {
        let r = rule(kind, design.depth, &modules);
        let outs: Vec<&Output> = design
            .outputs
            .iter()
            .filter(|o| o.pack == kind.pack)
            .collect();
        if outs.is_empty() {
            let state = if r.owed {
                State::Owed
            } else {
                State::NotOwed(r.why.clone())
            };
            rows.push(row_of(model, actor, None, &kind.pack, r.why, state));
            continue;
        }
        for o in outs {
            let why = match (&o.added, r.owed) {
                (Some(a), _) => format!("added: {a}"),
                _ if o.part.is_some() => "for this part".into(),
                _ => r.why.clone(),
            };
            let state = match &o.struck {
                Some(s) => State::Struck(s.clone()),
                None => State::Working,
            };
            rows.push(row_of(model, actor, Some(o), &kind.pack, why, state));
        }
    }
    for o in design
        .outputs
        .iter()
        .filter(|o| document(&o.pack).is_none())
    {
        let state = match &o.struck {
            Some(s) => State::Struck(s.clone()),
            None => State::Working,
        };
        let why = o.added.clone().unwrap_or_else(|| "on this design".into());
        rows.push(row_of(model, actor, Some(o), &o.pack, why, state));
    }
    rows
}

/// The tailoring statement for the set: each document the method owes
/// that is struck, each it does not owe, and each added by hand.
pub fn tailoring(rows: &[Row]) -> Vec<String> {
    let name = |r: &Row| match &r.part {
        Some(p) => format!("{} for {p}", r.name),
        None => r.name.clone(),
    };
    rows.iter()
        .filter_map(|r| match &r.state {
            State::Struck(why) => Some(format!("{}: struck out, {}", name(r), lower_first(why))),
            State::NotOwed(why) => Some(format!("{}: not owed, {why}", name(r))),
            State::Owed => Some(format!("{}: owed, not started", name(r))),
            State::Working if r.why.starts_with("added") => Some(format!("{}: {}", name(r), r.why)),
            State::Working => None,
        })
        .collect()
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The relationships that make one element part of another.
const PART_OF: [&str; 2] = ["CompositionRelationship", "AggregationRelationship"];

fn rel_is(r: &Concept, names: &[&str]) -> bool {
    let l = r.ty.local_name();
    names
        .iter()
        .any(|n| *n == l || n.trim_end_matches("Relationship") == l)
}

/// The parts of a system, as a tree: each part with its depth below the
/// system (1 for a direct part), in order. Parts are elements the system
/// is composed of or aggregates, then their parts, to three levels.
pub fn parts<'a>(model: &'a Model, actor: &Actor, system: &ObjectId) -> Vec<(usize, &'a Concept)> {
    let mut out = vec![];
    let mut seen = BTreeSet::new();
    seen.insert(system.clone());
    fn walk<'a>(
        model: &'a Model,
        actor: &Actor,
        id: &ObjectId,
        depth: usize,
        seen: &mut BTreeSet<ObjectId>,
        out: &mut Vec<(usize, &'a Concept)>,
    ) {
        if depth > 3 {
            return;
        }
        let mut kids: Vec<&Concept> = model
            .relationships_of(id)
            .filter(|r| rel_is(r, &PART_OF))
            .filter_map(|r| {
                let e = r.endpoints.as_ref()?;
                (&e.source == id)
                    .then(|| model.get(actor, &e.target).ok())
                    .flatten()
            })
            .filter(|c| c.endpoints.is_none())
            .collect();
        kids.sort_by(|a, b| a.name.cmp(&b.name));
        for k in kids {
            if seen.insert(k.id.clone()) {
                out.push((depth, k));
                walk(model, actor, &k.id, depth + 1, seen, out);
            }
        }
    }
    walk(model, actor, system, 1, &mut seen, &mut out);
    out
}

/// Everything that belongs to one part: the part, what it is made of
/// (composition, aggregation, assignment), what it accesses, and what
/// realises any of those (so its physical design comes with it). An
/// output about the part is fed only these.
pub fn part_scope(model: &Model, actor: &Actor, part: &ObjectId) -> BTreeSet<ObjectId> {
    let mut seen = BTreeSet::new();
    let mut queue = VecDeque::from([part.clone()]);
    seen.insert(part.clone());
    while let Some(id) = queue.pop_front() {
        for r in model.relationships_of(&id) {
            let Some(e) = r.endpoints.as_ref() else {
                continue;
            };
            let next = if e.source == id
                && rel_is(
                    r,
                    &[
                        "CompositionRelationship",
                        "AggregationRelationship",
                        "AssignmentRelationship",
                        "AccessRelationship",
                    ],
                ) {
                Some(&e.target)
            } else if e.target == id && rel_is(r, &["RealizationRelationship"]) {
                Some(&e.source)
            } else {
                None
            };
            if let Some(n) = next {
                if model.get(actor, n).is_ok_and(|c| c.endpoints.is_none())
                    && seen.insert(n.clone())
                {
                    queue.push_back(n.clone());
                }
            }
        }
        if seen.len() > 500 {
            break;
        }
    }
    seen
}

/// A short, stable key part for a name: "Track management" -> "track-management".
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

fn write_outputs(model: &Model, outputs: &[Output]) -> Command {
    let mut meta = model.meta().clone();
    meta.properties = with_prop(
        &meta.properties,
        OUTPUTS,
        &serde_json::to_string(outputs).unwrap_or_default(),
    );
    Command::SetMeta(Box::new(meta))
}

/// The views an output's owed sections need and do not have yet, each
/// marked with the output's key.
pub fn missing_views(model: &Model, actor: &Actor, design: &Design, out: &Output) -> Vec<Command> {
    let Some(pack) = scope_pack(&out.pack) else {
        return vec![];
    };
    let d = Design {
        active: out.key.clone(),
        outputs: {
            let mut o = design.outputs.clone();
            if !o.iter().any(|x| x.key == out.key) {
                o.push(out.clone());
            }
            o
        },
        ..design.clone()
    };
    let part = out
        .part
        .as_ref()
        .and_then(|p| model.get(actor, p).ok())
        .map(|c| c.name.clone());
    let prefix = match (&part, d.is_primary(out)) {
        (_, true) => String::new(),
        (Some(p), _) => format!("{} · {p}: ", pack.short_name()),
        (None, _) => format!("{}: ", pack.short_name()),
    };
    let mut commands = vec![];
    for planned in pack.plan_with(d.depth_in(&pack), &d.triggers, d.module_gate()) {
        if !planned.owed() {
            continue;
        }
        let key = d.section_key(out, &planned.def.id);
        if design::section_view(model, actor, &key).is_some() {
            continue;
        }
        let mut v = View::new(
            ObjectId::new(),
            motif_archimate::t("ArchimateDiagramModel"),
            format!(
                "{prefix}{}. {}",
                planned.number.unwrap_or_default(),
                planned.def.title
            ),
        );
        v.properties = with_prop(&[], SECTION, &planned.def.id);
        v.properties = with_prop(&v.properties, OUTPUT, &out.key);
        if let Some(dv) = &planned.def.view {
            motif_domain::palette::set_domain_view(&mut v, Some(dv));
        }
        if let Some(n) = &planned.def.notation {
            v.set_notation(Some(n));
            // Processes read across and down, with square bends.
            if n == "bpmn" {
                v.set_manhattan(true);
            }
        }
        commands.push(Command::CreateView(Box::new(v)));
    }
    commands
}

/// Add an output to the set (or put a struck one back), with the views
/// its sections need. `part`: the part of the system it is about.
/// `added`: why, when the method does not owe it. One undo step.
pub fn add_output(
    model: &Model,
    actor: &Actor,
    design: &Design,
    pack: &str,
    part: Option<&ObjectId>,
    added: Option<&str>,
) -> Vec<Command> {
    let key = match part {
        None => pack.to_string(),
        Some(p) => {
            let name = model
                .get(actor, p)
                .map(|c| slug(&c.name))
                .unwrap_or_default();
            let base = if name.is_empty() { p.0.clone() } else { name };
            format!("{pack}.{base}")
        }
    };
    let mut outputs = design.outputs.clone();
    let out = match outputs.iter_mut().find(|o| o.key == key) {
        Some(o) => {
            o.struck = None;
            o.clone()
        }
        None => {
            let o = Output {
                key: key.clone(),
                pack: pack.to_string(),
                part: part.cloned(),
                struck: None,
                added: added.map(str::to_string).filter(|s| !s.trim().is_empty()),
                domains: crate::pack::scope_pack(pack)
                    .map(|p| p.domains)
                    .unwrap_or_default(),
            };
            outputs.push(o.clone());
            o
        }
    };
    let mut commands = vec![write_outputs(model, &outputs)];
    // The output's domains join the design's frame.
    if let Command::SetMeta(meta) = &mut commands[0] {
        let mut frame = motif_domain::frame::Frame::from_meta(meta);
        let before = frame.clone();
        for dom in &out.domains {
            if !frame.has_domain(dom) {
                frame.toggle_domain(dom);
            }
        }
        if frame != before {
            **meta = frame.write(meta);
        }
    }
    let d = Design {
        outputs,
        ..design.clone()
    };
    commands.extend(missing_views(model, actor, &d, &out));
    commands
}

/// Strike an output out of the set, with the reason. Its views and
/// words stay in the model, so putting it back loses nothing.
pub fn strike_output(model: &Model, design: &Design, key: &str, reason: &str) -> Command {
    let mut outputs = design.outputs.clone();
    if let Some(o) = outputs.iter_mut().find(|o| o.key == key) {
        o.struck = Some(if reason.trim().is_empty() {
            "not needed".into()
        } else {
            reason.trim().to_string()
        });
    }
    write_outputs(model, &outputs)
}

/// Record the selected modules (M7 always among them), with the views
/// newly owed sections need in every live output. One undo step.
pub fn set_modules(
    model: &Model,
    actor: &Actor,
    design: &Design,
    modules: &[String],
) -> Vec<Command> {
    let mut m: Vec<String> = modules.to_vec();
    if !m.iter().any(|x| x == "M7") {
        m.push("M7".into());
    }
    sort_modules(&mut m);
    let mut meta = model.meta().clone();
    meta.properties = with_prop(&meta.properties, MODULES, &m.join(","));
    let mut commands = vec![Command::SetMeta(Box::new(meta))];
    let d = Design {
        modules: m,
        ..design.clone()
    };
    for o in d.live_outputs() {
        commands.extend(missing_views(model, actor, &d, o));
    }
    commands
}

/// Name the system the design is about.
pub fn set_system(model: &Model, system: Option<&ObjectId>) -> Command {
    let mut meta = model.meta().clone();
    meta.properties = with_prop(
        &meta.properties,
        SYSTEM,
        system.map(|s| s.0.as_str()).unwrap_or(""),
    );
    Command::SetMeta(Box::new(meta))
}

/// The system the design is about, if named and still in the model.
pub fn system_of<'a>(model: &'a Model, actor: &Actor, design: &Design) -> Option<&'a Concept> {
    model.get(actor, design.system.as_ref()?).ok()
}
