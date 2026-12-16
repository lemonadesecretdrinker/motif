//! A design held in a model: which scope it follows, at what depth, and its
//! sections. Everything lives in the model itself, so it travels through
//! Git and through Archi unchanged:
//!
//! - the scope, depth, ticked triggers, brief and version are model
//!   properties (`motif:scope`, `motif:depth`, `motif:triggers`,
//!   `motif:brief`, `motif:version`);
//! - each owed section is an ArchiMate view with `motif:section` naming
//!   it; its prose is the view's documentation, and the elements it holds
//!   are the elements on the view;
//! - every element carries `motif:status` (placeholder, proposed or
//!   confirmed), and may carry `motif:owner` and `motif:evidence`. An
//!   element with no status is proposed: blank is not yes.

use crate::pack::{Item, Planned, ScopePack};
use motif_meta::Registry;
use motif_model::security::Actor;
use motif_model::view::{View, ViewObject};
use motif_model::{Command, Concept, Model, ObjectId, Property};
use std::collections::BTreeSet;

pub const SCOPE: &str = "motif:scope";
/// Further scopes on the same model, comma separated (e.g. a strategy
/// beside the HLD).
pub const SCOPES: &str = "motif:scopes";
pub const DEPTH: &str = "motif:depth";
pub const TRIGGERS: &str = "motif:triggers";
pub const BRIEF: &str = "motif:brief";
pub const VERSION: &str = "motif:version";
/// How strictly assured writing follows Simplified Technical English, 0 to
/// 100 (see [`crate::ste`]).
pub const STE: &str = "motif:ste";
/// On a section's view: the author's words for one of its items, e.g.
/// `motif:item.3.1`.
pub const ITEM: &str = "motif:item.";
pub const SECTION: &str = "motif:section";
/// On a section's view: the key of the output (one document of the design
/// set) it belongs to. Unset on views made before design sets: those
/// belong to the output named after their scope.
pub const OUTPUT: &str = "motif:output";
/// The design set: every output the design owes, as JSON (see
/// [`Output`]). Unset: one output per scope on the model.
pub const OUTPUTS: &str = "motif:outputs";
/// Discipline modules selected (TARS M1 to M18), comma separated. Unset:
/// none chosen, so no section is gated by a module.
pub const MODULES: &str = "motif:modules";
/// The id of the system the design is about: the whole that the outputs
/// describe, with its parts below it by composition.
pub const SYSTEM: &str = "motif:system";
pub const STATUS: &str = "motif:status";
pub const OWNER: &str = "motif:owner";
pub const EVIDENCE: &str = "motif:evidence";
/// MoSCoW priority of a requirement.
pub const PRIORITY: &str = "motif:priority";
/// How a requirement will be verified (test, analysis, inspection,
/// demonstration).
pub const VERIFY: &str = "motif:verify";
/// A goal's measure, baseline and target.
pub const MEASURE: &str = "motif:measure";
pub const BASELINE: &str = "motif:baseline";
pub const TARGET: &str = "motif:target";
/// R, A, C or I on an assignment from a role to an activity.
pub const RACI: &str = "motif:raci";
/// SWOT quadrant: Strength, Weakness, Opportunity or Threat.
pub const SWOT: &str = "motif:swot";
/// Roadmap horizon: Now, Next or Later.
pub const HORIZON: &str = "motif:horizon";
/// A capability's maturity today, 1 to 5.
pub const LEVEL: &str = "motif:level";
/// The maturity the target operating model asks of a capability, 1 to 5.
pub const LEVEL_TARGET: &str = "motif:level-target";
/// A capability gap accepted without work to close it, with the reason.
pub const GAP_ACCEPTED: &str = "motif:gap-accepted";
/// Which part of the operating model canvas an element answers, by id
/// (`value`, `organisation`, ...). Inferred from the type when unset.
pub const TOM_PART: &str = "motif:tom";
/// `today` or `target`: which side of the canvas an element sits on.
pub const STATE: &str = "motif:state";
/// Prefix of a canvas view property holding a part's today, in words,
/// where nothing is modelled yet: `motif:today.process`.
pub const TODAY_NOTE: &str = "motif:today.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    /// Named but not filled in: someone still owes the answer.
    Placeholder,
    /// Written down, not yet agreed.
    Proposed,
    /// Agreed by its owner.
    Confirmed,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Placeholder => "placeholder",
            Status::Proposed => "proposed",
            Status::Confirmed => "confirmed",
        }
    }

    pub fn parse(s: &str) -> Option<Status> {
        match s.trim().to_ascii_lowercase().as_str() {
            "placeholder" => Some(Status::Placeholder),
            "proposed" => Some(Status::Proposed),
            "confirmed" => Some(Status::Confirmed),
            _ => None,
        }
    }

    /// An element's status; none recorded means proposed.
    pub fn of(c: &Concept) -> Status {
        prop(&c.properties, STATUS)
            .and_then(Status::parse)
            .unwrap_or(Status::Proposed)
    }
}

/// The first value of a property.
pub fn prop<'a>(props: &'a [Property], key: &str) -> Option<&'a str> {
    props
        .iter()
        .find(|p| p.key == key)
        .map(|p| p.value.as_str())
        .filter(|v| !v.trim().is_empty())
}

/// Properties with `key` set to `value` (or removed when `value` is empty),
/// keeping the rest in order.
pub fn with_prop(props: &[Property], key: &str, value: &str) -> Vec<Property> {
    let mut out: Vec<Property> = props.to_vec();
    match out.iter().position(|p| p.key == key) {
        Some(i) if value.is_empty() => {
            out.remove(i);
        }
        Some(i) => out[i].value = value.to_string(),
        None if value.is_empty() => {}
        None => out.push(Property {
            key: key.to_string(),
            value: value.to_string(),
        }),
    }
    out
}

/// The command that sets one property on an element.
pub fn set_prop(c: &Concept, key: &str, value: &str) -> Command {
    Command::SetProperties {
        id: c.id.clone(),
        properties: with_prop(&c.properties, key, value),
    }
}

/// One output of a design: a document the design owes, made by a scope
/// pack, about the whole system or one of its parts. Many outputs share
/// one model: what is modelled once feeds every output that asks for it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Output {
    /// Unique in the design: the pack id for the whole system
    /// (`hld`), with the part after a dot for a part (`lld.track`).
    pub key: String,
    /// The scope pack that makes it.
    pub pack: String,
    /// The part of the system it is about. None: the whole system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<ObjectId>,
    /// Struck out of the set, with the reason (the tailoring statement).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub struck: Option<String>,
    /// Why it was added when the method did not ask for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<String>,
    /// Domain packs this output works in, over the design's own (a
    /// network part's LLD in Cisco, a platform part's in VCF). Empty: the
    /// design's domains.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domains: Vec<String>,
}

impl Output {
    pub fn whole(pack: &str) -> Output {
        Output {
            key: pack.to_string(),
            pack: pack.to_string(),
            part: None,
            struck: None,
            added: None,
            domains: vec![],
        }
    }

    pub fn is_struck(&self) -> bool {
        self.struck.is_some()
    }
}

/// The design a model holds, if it follows a scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Design {
    /// The scope the design started from.
    pub scope: String,
    /// Scopes added since, on the same model.
    pub also: Vec<String>,
    pub depth: u8,
    pub triggers: Vec<String>,
    pub brief: String,
    pub version: String,
    /// Simplified Technical English strength, 0 to 100.
    pub ste: u8,
    /// Discipline modules selected; empty when none are chosen yet.
    pub modules: Vec<String>,
    /// The system the design is about, if named.
    pub system: Option<ObjectId>,
    /// The design set: every output, struck ones included, in order.
    pub outputs: Vec<Output>,
    /// The output being worked: its key.
    pub active: String,
}

impl Design {
    pub fn read(model: &Model) -> Option<Design> {
        let p = &model.meta().properties;
        let scope = prop(p, SCOPE)?.to_string();
        let list = |key: &str| -> Vec<String> {
            prop(p, key)
                .map(|t| {
                    t.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default()
        };
        Some(
            Design {
                also: list(SCOPES).into_iter().filter(|s| *s != scope).collect(),
                scope,
                depth: prop(p, DEPTH)
                    .and_then(|d| d.trim_start_matches(['D', 'd']).parse().ok())
                    .unwrap_or(1),
                triggers: prop(p, TRIGGERS)
                    .map(|t| {
                        t.split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default(),
                brief: prop(p, BRIEF).unwrap_or_default().to_string(),
                version: prop(p, VERSION).unwrap_or("0.1").to_string(),
                ste: prop(p, STE)
                    .and_then(|n| n.trim().trim_end_matches('%').parse::<u8>().ok())
                    .unwrap_or(crate::ste::DEFAULT)
                    .min(100),
                modules: list(MODULES),
                system: prop(p, SYSTEM).map(ObjectId::from),
                outputs: vec![],
                active: String::new(),
            }
            .with_outputs(prop(p, OUTPUTS)),
        )
    }

    /// Fill in the design set: as recorded, else one output per scope.
    /// Every scope on the model has an output, so older designs read the
    /// same as before.
    fn with_outputs(mut self, recorded: Option<&str>) -> Design {
        let mut outs: Vec<Output> = recorded
            .and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default();
        for scope in self.scopes() {
            if !outs.iter().any(|o| o.pack == scope) {
                outs.push(Output::whole(&scope));
            }
        }
        // The output the design began with comes first.
        if let Some(i) = outs
            .iter()
            .position(|o| o.key == self.scope && o.part.is_none())
        {
            let first = outs.remove(i);
            outs.insert(0, first);
        }
        self.active = outs
            .iter()
            .find(|o| !o.is_struck())
            .or(outs.first())
            .map(|o| o.key.clone())
            .unwrap_or_else(|| self.scope.clone());
        self.outputs = outs;
        self
    }

    /// The output being worked.
    pub fn output(&self) -> Output {
        self.outputs
            .iter()
            .find(|o| o.key == self.active)
            .cloned()
            .unwrap_or_else(|| Output::whole(&self.scope))
    }

    /// The same design, working another output.
    pub fn on(&self, key: &str) -> Design {
        let mut d = self.clone();
        if d.outputs.iter().any(|o| o.key == key) {
            d.active = key.to_string();
        }
        d
    }

    /// The output a pack's sections are read for: the active one when it
    /// uses that pack, else the pack's first output, else a whole-system
    /// output of that pack.
    pub fn output_for(&self, pack: &str) -> Output {
        let active = self.output();
        if active.pack == pack {
            return active;
        }
        self.outputs
            .iter()
            .find(|o| o.pack == pack)
            .cloned()
            .unwrap_or_else(|| Output::whole(pack))
    }

    /// Outputs not struck out.
    pub fn live_outputs(&self) -> impl Iterator<Item = &Output> {
        self.outputs.iter().filter(|o| !o.is_struck())
    }

    /// The selected modules, for gating; `None` when none are chosen.
    pub fn module_gate(&self) -> Option<&[String]> {
        (!self.modules.is_empty()).then_some(self.modules.as_slice())
    }

    /// Whether `out` is the output the design began with. Its sections
    /// keep their plain ids, as before design sets.
    pub fn is_primary(&self, out: &Output) -> bool {
        out.key == self.scope && out.part.is_none()
    }

    /// The key a section is known by: its id in the first output, and
    /// `<output>/<id>` in the others.
    pub fn section_key(&self, out: &Output, section: &str) -> String {
        if self.is_primary(out) {
            section.to_string()
        } else {
            format!("{}/{section}", out.key)
        }
    }
}

/// One section of a design as the model holds it.
#[derive(Clone, Debug)]
pub struct Section<'a> {
    /// The key the section is known by: its id in the design's first
    /// output, `<output>/<id>` in the others (see [`section_view`]).
    pub key: String,
    pub plan: Planned<'a>,
    /// The view holding it, once the design has one.
    pub view: Option<&'a View>,
    /// The elements on its view, in the order they were placed, then
    /// those the model feeds it.
    pub elements: Vec<&'a Concept>,
    /// Elements the model feeds the section that are not on its view: of
    /// a type the section takes, and placed in no section yet.
    pub fed: Vec<ObjectId>,
    /// The method's items the section owes at this depth, in order.
    pub items: Vec<&'a Item>,
    /// Items it does not owe, with the reason.
    pub not_owed: Vec<(&'a Item, String)>,
}

/// How an item is answered so far.
#[derive(Clone, Debug)]
pub struct Answer<'a> {
    pub item: &'a Item,
    /// The author's words for it.
    pub words: &'a str,
    /// The section's elements of the types that answer it.
    pub elements: Vec<&'a Concept>,
    /// Elements missing a property the method requires: (element, what).
    pub missing: Vec<(&'a Concept, String)>,
}

impl Answer<'_> {
    /// Stated at all: blank is not yes.
    pub fn stated(&self) -> bool {
        !self.words.trim().is_empty() || !self.elements.is_empty()
    }
}

impl<'a> Section<'a> {
    /// The section as one of its items sees it: the same view, with only
    /// the elements of the types that answer the item.
    pub fn sub(&self, item: &Item) -> Section<'a> {
        let keep = |c: &&Concept| item.types.iter().any(|t| t == c.ty.local_name());
        let elements: Vec<&'a Concept> = self.elements.iter().copied().filter(keep).collect();
        Section {
            key: self.key.clone(),
            plan: self.plan.clone(),
            view: self.view,
            fed: self
                .fed
                .iter()
                .filter(|id| elements.iter().any(|c| &c.id == *id))
                .cloned()
                .collect(),
            elements,
            items: vec![],
            not_owed: vec![],
        }
    }

    /// The working surfaces the section shows, each with what it works on:
    /// the section's own, or one for each item that has one.
    pub fn surfaces(&self) -> Vec<(crate::pack::Surface, Section<'a>)> {
        if self.plan.def.items.is_empty() {
            return vec![(self.plan.def.surface, self.clone())];
        }
        self.items
            .iter()
            .filter_map(|i| Some((i.surface?, self.sub(i))))
            .collect()
    }

    /// Fed elements that belong on the section's diagram: all of them,
    /// or for a section with items, those answering an item drawn as the
    /// diagram (requirements and roles stay on their boards).
    pub fn placeable(&self) -> Vec<ObjectId> {
        if self.plan.def.items.is_empty() {
            return self.fed.clone();
        }
        // Items may share a type: each element goes on the diagram once.
        let mut out: Vec<ObjectId> = vec![];
        for id in self
            .items
            .iter()
            .filter(|i| i.surface == Some(crate::pack::Surface::Diagram))
            .flat_map(|i| self.sub(i).fed)
        {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// The author's words for an item.
    pub fn item_words(&self, reference: &str) -> &'a str {
        self.view
            .and_then(|v| prop(&v.properties, &format!("{ITEM}{reference}")))
            .unwrap_or("")
    }

    /// Each owed item and how the model and the author answer it.
    pub fn answers(&self) -> Vec<Answer<'a>> {
        self.items
            .iter()
            .map(|item| {
                let elements: Vec<&'a Concept> = self
                    .elements
                    .iter()
                    .copied()
                    .filter(|c| item.types.iter().any(|t| t == c.ty.local_name()))
                    .collect();
                let missing = elements
                    .iter()
                    .flat_map(|c| {
                        item.fields.iter().filter_map(move |f| {
                            let set =
                                prop(&c.properties, &f.key).is_some_and(|v| !v.trim().is_empty());
                            (!set).then(|| (*c, f.label.clone()))
                        })
                    })
                    .collect();
                Answer {
                    item,
                    words: self.item_words(&item.reference),
                    elements,
                    missing,
                }
            })
            .collect()
    }
}

impl Section<'_> {
    pub fn prose(&self) -> &str {
        self.view.map(|v| v.documentation.as_str()).unwrap_or("")
    }

    pub fn confirmed(&self) -> usize {
        self.elements
            .iter()
            .filter(|c| Status::of(c) == Status::Confirmed)
            .count()
    }

    pub fn is_empty(&self) -> bool {
        self.prose().trim().is_empty() && self.elements.is_empty()
    }
}

impl Design {
    /// The writing rules the design keeps to.
    pub fn rules(&self) -> crate::ste::Rules {
        crate::ste::Rules::new(self.ste)
    }

    /// Every scope on the model, the first one first.
    pub fn scopes(&self) -> Vec<String> {
        std::iter::once(self.scope.clone())
            .chain(self.also.iter().cloned())
            .collect()
    }

    /// The depth a scope is worked to: the recorded depth for the first
    /// scope, and what the ticked answers ask for in the others.
    pub fn depth_in(&self, pack: &ScopePack) -> u8 {
        if pack.id == self.scope || crate::set::shares_depth(&self.scope, &pack.id) {
            self.depth
        } else {
            pack.depth_for(self.triggers.iter().map(String::as_str))
        }
    }
}

/// The view that holds a section, if any, by its key: a plain section id
/// for the design's first output, `<output>/<id>` for the others.
pub fn section_view<'a>(model: &'a Model, actor: &'a Actor, key: &str) -> Option<&'a View> {
    let (out, id) = match key.split_once('/') {
        Some((o, i)) => (Some(o), i),
        None => (None, key),
    };
    let first = prop(&model.meta().properties, SCOPE).unwrap_or("");
    model.visible_views(actor).find(|v| {
        if prop(&v.properties, SECTION) != Some(id) {
            return false;
        }
        let on = prop(&v.properties, OUTPUT);
        match out {
            // Older views carry no output: they belong to the output
            // named after their scope.
            Some(o) => on == Some(o) || (on.is_none() && !o.contains('.') && o != first),
            None => on.is_none() || on == Some(first),
        }
    })
}

/// Find a section by its key: the design working the output it belongs
/// to, the output's pack, and the section's id in the pack.
pub fn locate(design: &Design, key: &str) -> Option<(Design, ScopePack, String)> {
    let (out, id) = match key.split_once('/') {
        Some((o, i)) => (o.to_string(), i.to_string()),
        None => (design.scope.clone(), key.to_string()),
    };
    let d = if design.outputs.iter().any(|o| o.key == out) {
        design.on(&out)
    } else {
        design.on(&design.scope)
    };
    let pack = crate::pack::scope_pack(&d.output().pack)?;
    pack.section(&id)?;
    Some((d, pack, id))
}

/// Whether a section view belongs to an output of `pack`.
fn view_in_output(v: &View, design: &Design, out: &Output, pack: &ScopePack) -> bool {
    let Some(sec) = prop(&v.properties, SECTION) else {
        return false;
    };
    match prop(&v.properties, OUTPUT) {
        Some(o) => o == out.key,
        None => {
            out.part.is_none()
                && pack.section(sec).is_some()
                && (design.is_primary(out) || out.key == pack.id)
        }
    }
}

/// Elements shown on a view, each once, in order.
pub fn elements_on<'a>(model: &'a Model, actor: &Actor, view: &View) -> Vec<&'a Concept> {
    fn walk(os: &[ViewObject], out: &mut Vec<ObjectId>) {
        for o in os {
            if let Some(c) = &o.concept {
                if !out.contains(c) {
                    out.push(c.clone());
                }
            }
            walk(&o.children, out);
        }
    }
    let mut ids = vec![];
    walk(&view.children, &mut ids);
    ids.iter()
        .filter_map(|id| model.get(actor, id).ok())
        .filter(|c| c.endpoints.is_none())
        .collect()
}

/// Every section of the design, owed or not, for the output of `pack`
/// the design is working (see [`Design::output_for`]). Each holds the
/// elements on its view and, by default, the elements the model feeds it:
/// every element of a type the section takes that no section of the same
/// output shows, so what is modelled once reaches every output that asks
/// for it. An output about one part of the system is fed only what
/// belongs to that part.
pub fn sections<'a>(
    model: &'a Model,
    actor: &'a Actor,
    pack: &'a ScopePack,
    design: &Design,
) -> Vec<Section<'a>> {
    let output = design.output_for(&pack.id);
    // Elements already placed on a section count as answered, so each
    // shows in one place. An output that realises others (an LLD realises
    // its HLA) or is about one part reads the whole model instead: only
    // its own sections count, so one model feeds every output.
    let own_only = !crate::set::reads_from(&pack.id).is_empty() || output.part.is_some();
    let mut placed: BTreeSet<ObjectId> = BTreeSet::new();
    for v in model.visible_views(actor) {
        let counts = if own_only {
            view_in_output(v, design, &output, pack)
        } else {
            prop(&v.properties, SECTION).is_some()
        };
        if counts {
            for c in elements_on(model, actor, v) {
                placed.insert(c.id.clone());
            }
        }
    }
    let within: Option<BTreeSet<ObjectId>> = output
        .part
        .as_ref()
        .map(|p| crate::set::part_scope(model, actor, p));
    let depth = design.depth_in(pack);
    let modules = design.module_gate();
    let mut out: Vec<Section<'a>> = pack
        .plan_with(depth, &design.triggers, modules)
        .into_iter()
        .map(|plan| {
            let key = design.section_key(&output, &plan.def.id);
            let view = section_view(model, actor, &key);
            let elements = view
                .map(|v| elements_on(model, actor, v))
                .unwrap_or_default();
            let (items, not_owed) =
                plan.def
                    .items
                    .iter()
                    .fold((vec![], vec![]), |(mut owed, mut not), item| {
                        if item.owed_with(depth, &design.triggers, modules) {
                            owed.push(item);
                        } else {
                            not.push((item, item.not_owed_reason_with(depth, modules)));
                        }
                        (owed, not)
                    });
            Section {
                key,
                plan,
                view,
                elements,
                fed: vec![],
                items,
                not_owed,
            }
        })
        .collect();
    // A section drawn for a domain viewpoint is home to that viewpoint's
    // kinds: an element of such a kind goes to the first owed section
    // whose viewpoint shows it, not merely the first whose types fit.
    type Home = Option<(&'static str, Vec<String>)>;
    let homes: Vec<(bool, Vec<String>, Home)> = out
        .iter()
        .map(|s| {
            let vp = s.plan.def.view.as_deref().and_then(|v| {
                let (d, id) = v.split_once(':')?;
                let dom = motif_domain::domain(d)?;
                Some((dom.id.as_str(), dom.viewpoint(id)?.kinds.clone()))
            });
            (s.plan.owed(), s.plan.def.feed.clone(), vp)
        })
        .collect();
    let shows = |vp: &Home, c: &Concept| -> bool {
        let Some((d, kinds)) = vp else { return false };
        motif_domain::kind_of(c)
            .is_some_and(|(dd, k)| dd.id == *d && kinds.iter().any(|x| dd.is_a(&k.id, x)))
    };
    let has_home = |c: &Concept| -> bool {
        homes.iter().any(|(owed, feed, vp)| {
            *owed && feed.iter().any(|t| t == c.ty.local_name()) && shows(vp, c)
        })
    };
    for (i, s) in out
        .iter_mut()
        .enumerate()
        .filter(|(_, s)| s.plan.owed() && !s.plan.def.feed.is_empty())
    {
        let feed = &s.plan.def.feed;
        let vp = &homes[i].2;
        let fed: Vec<&'a Concept> = model
            .visible(actor)
            .filter(|c| {
                c.endpoints.is_none()
                    && !placed.contains(&c.id)
                    && feed.iter().any(|t| t == c.ty.local_name())
                    && within.as_ref().map_or(true, |w| w.contains(&c.id))
                    && (shows(vp, c) || !has_home(c))
            })
            .collect();
        for c in fed {
            placed.insert(c.id.clone());
            s.fed.push(c.id.clone());
            s.elements.push(c);
        }
    }
    out
}

/// Put the elements the model fed a section onto its view, in rows below
/// what is there. One undo step.
pub fn place_fed(model: &Model, actor: &Actor, s: &Section<'_>) -> Vec<Command> {
    let Some(view) = s.view else { return vec![] };
    let placeable = s.placeable();
    if placeable.is_empty() {
        return vec![];
    }
    let mut v = view.clone();
    place_on(model, &mut v, &placeable);
    let _ = actor;
    vec![Command::ReplaceView(Box::new(v))]
}

/// Put elements on a view in hand, in rows below what is there, with
/// the relationships whose ends are both on it then. Elements already on
/// it are left where they are.
pub fn place_on(model: &Model, v: &mut View, ids: &[ObjectId]) {
    let mut shapes: Vec<(ObjectId, ObjectId)> = v
        .objects()
        .iter()
        .filter_map(|o| Some((o.concept.clone()?, o.id.clone())))
        .collect();
    let placeable: Vec<ObjectId> = ids
        .iter()
        .filter(|id| !shapes.iter().any(|(c, _)| c == *id))
        .cloned()
        .collect();
    if placeable.is_empty() {
        return;
    }
    let bottom = v
        .children
        .iter()
        .filter_map(|o| o.bounds.as_ref())
        .map(|b| f64::from(b.y.unwrap_or(0) + b.height.unwrap_or(55)))
        .fold(0.0, f64::max);
    for (i, id) in placeable.iter().enumerate() {
        let at = motif_edit::view::Point {
            x: 40.0 + (i % 4) as f64 * 180.0,
            y: bottom + 40.0 + (i / 4) as f64 * 100.0,
        };
        if let Ok(shape) =
            motif_edit::view::put_shape(v, id, at, motif_edit::view::DEFAULT_SIZE, None)
        {
            shapes.push((id.clone(), shape));
        }
    }
    let find = |x: &ObjectId| shapes.iter().find(|(c, _)| c == x).map(|(_, s)| s.clone());
    let drawn: BTreeSet<ObjectId> = v
        .connections()
        .iter()
        .filter_map(|c| c.relationship.clone())
        .collect();
    for id in &placeable {
        for r in model.relationships_of(id) {
            let Some(e) = r.endpoints.as_ref() else {
                continue;
            };
            if drawn.contains(&r.id) {
                continue;
            }
            if let (Some(a), Some(b)) = (find(&e.source), find(&e.target)) {
                let _ = motif_edit::view::put_line(v, &a, &b, &r.id);
            }
        }
    }
}

/// Elements in the design: those on any section view, each once.
pub fn design_elements<'a>(sections: &[Section<'a>]) -> Vec<&'a Concept> {
    let mut seen = BTreeSet::new();
    let mut out = vec![];
    for s in sections {
        for c in &s.elements {
            if seen.insert(c.id.clone()) {
                out.push(*c);
            }
        }
    }
    out
}

/// How many design elements are confirmed, of how many.
pub fn progress(sections: &[Section<'_>]) -> (usize, usize) {
    let all = design_elements(sections);
    let done = all
        .iter()
        .filter(|c| Status::of(c) == Status::Confirmed)
        .count();
    (done, all.len())
}

/// Start a design with several scopes at once, as one undo step: the first
/// pack leads (or joins the design already on the model), and each further
/// pack joins it as [`start`] would, one after another. Every pack shares
/// the same elements; each gets its own sections.
pub fn start_many(
    model: &Model,
    actor: &Actor,
    packs: &[&ScopePack],
    title: &str,
    brief: &str,
    triggers: &[String],
) -> Vec<Command> {
    match packs {
        [] => vec![],
        [one] => start(model, actor, one, title, brief, triggers),
        _ => {
            // Work on a scratch copy of what `start` reads (the model's
            // properties and its section views), so each pack sees the
            // ones before it.
            let mut scratch = Model::new(model.shared_registry());
            let mut seed = vec![Command::SetMeta(Box::new(model.meta().clone()))];
            for v in model.visible_views(actor) {
                if prop(&v.properties, SECTION).is_some() {
                    let mut bare = v.clone();
                    bare.children.clear();
                    seed.push(Command::CreateView(Box::new(bare)));
                }
            }
            if scratch.apply(actor, seed).is_err() {
                return start(model, actor, packs[0], title, brief, triggers);
            }
            let mut meta = None;
            let mut views = vec![];
            for pack in packs {
                let commands = start(&scratch, actor, pack, title, brief, triggers);
                if scratch.apply(actor, commands.clone()).is_err() {
                    break;
                }
                for c in commands {
                    match c {
                        Command::SetMeta(m) => meta = Some(Command::SetMeta(m)),
                        other => views.push(other),
                    }
                }
            }
            meta.into_iter().chain(views).collect()
        }
    }
}

/// Start a design on a model: record the scope, depth, triggers and brief,
/// and make a view for each owed section the model does not have yet. One
/// undo step.
pub fn start(
    model: &Model,
    actor: &Actor,
    pack: &ScopePack,
    title: &str,
    brief: &str,
    triggers: &[String],
) -> Vec<Command> {
    let depth = pack.depth_for(triggers.iter().map(String::as_str));
    let mut meta = model.meta().clone();
    let existing = Design::read(model).filter(|d| d.scope != pack.id);
    let mut props = meta.properties.clone();
    // A second scope joins the design already on the model: same elements,
    // its own sections.
    let prefix = match &existing {
        Some(d) => {
            let mut also = d.also.clone();
            if !also.contains(&pack.id) {
                also.push(pack.id.clone());
            }
            props = with_prop(&props, SCOPES, &also.join(","));
            let mut all = d.triggers.clone();
            for t in triggers {
                if !all.contains(t) {
                    all.push(t.clone());
                }
            }
            props = with_prop(&props, TRIGGERS, &all.join(","));
            format!("{}: ", pack.short_name())
        }
        None => {
            if !title.trim().is_empty() {
                meta.name = title.trim().to_string();
            }
            props = with_prop(&props, SCOPE, &pack.id);
            props = with_prop(&props, DEPTH, &format!("D{depth}"));
            props = with_prop(&props, TRIGGERS, &triggers.join(","));
            props = with_prop(&props, BRIEF, brief.trim());
            String::new()
        }
    };
    if prop(&props, VERSION).is_none() {
        props = with_prop(&props, VERSION, "0.1");
    }
    meta.properties = props;
    // The scope's domains join the design's frame.
    if !pack.domains.is_empty() {
        let mut frame = motif_domain::frame::Frame::from_meta(&meta);
        for d in &pack.domains {
            if !frame.has_domain(d) {
                frame.toggle_domain(d);
            }
        }
        meta = frame.write(&meta);
    }
    let mut commands = vec![Command::SetMeta(Box::new(meta))];
    commands.extend(missing_section_views(
        model, actor, pack, depth, triggers, &prefix,
    ));
    commands
}

/// Views for the sections owed at `depth` that have none yet, as when the
/// design goes deeper. `prefix` goes before a joined scope's view names.
pub fn missing_section_views(
    model: &Model,
    actor: &Actor,
    pack: &ScopePack,
    depth: u8,
    triggers: &[String],
    prefix: &str,
) -> Vec<Command> {
    let mut commands = vec![];
    for planned in pack.plan(depth, triggers) {
        if !planned.owed() || section_view(model, actor, &planned.def.id).is_some() {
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

/// The command that sets a section's prose.
/// Set how strictly the design's writing follows Simplified Technical
/// English, 0 to 100.
pub fn set_ste(model: &Model, strength: u8) -> Command {
    let mut meta = model.meta().clone();
    meta.properties = with_prop(&meta.properties, STE, &strength.min(100).to_string());
    Command::SetMeta(Box::new(meta))
}

/// The model property naming the Word template documents are written
/// in: a path relative to the model folder (so the team shares it through
/// Git) or, outside it, an absolute path.
pub const WORD_TEMPLATE: &str = "motif:word-template";

/// The design's Word template, as stored.
pub fn word_template(model: &Model) -> Option<String> {
    prop(&model.meta().properties, WORD_TEMPLATE)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Set the design's Word template; empty clears it (Motif's own look).
pub fn set_word_template(model: &Model, path: &str) -> Command {
    let mut meta = model.meta().clone();
    meta.properties = with_prop(&meta.properties, WORD_TEMPLATE, path.trim());
    Command::SetMeta(Box::new(meta))
}

/// Set the author's words for one of a section's items.
pub fn set_item_words(view: &View, reference: &str, text: &str) -> Command {
    let mut v = view.clone();
    v.properties = with_prop(&v.properties, &format!("{ITEM}{reference}"), text.trim());
    Command::ReplaceView(Box::new(v))
}

pub fn set_prose(view: &View, text: &str) -> Command {
    let mut v = view.clone();
    v.documentation = text.to_string();
    Command::ReplaceView(Box::new(v))
}

/// The ArchiMate layer an element type belongs to, by name.
pub fn layer(registry: &Registry, c: &Concept) -> &'static str {
    let is = |n: &str| registry.is_a(&c.ty, &motif_archimate::t(n));
    if is("StrategyElement") {
        "Strategy"
    } else if is("BusinessElement") {
        "Business"
    } else if is("ApplicationElement") {
        "Application"
    } else if is("TechnologyElement") || is("PhysicalElement") {
        "Technology"
    } else if is("MotivationElement") {
        "Motivation"
    } else if is("ImplementationMigrationElement") {
        "Implementation"
    } else {
        "Other"
    }
}

/// A plain word for what an element is, for Guided wording: "person"
/// rather than "Business Actor".
pub fn plain_word(ty: &str) -> &'static str {
    match ty {
        "BusinessActor" => "person",
        "BusinessRole" => "role",
        "BusinessCollaboration" => "team",
        "BusinessService" | "ApplicationService" | "TechnologyService" => "service",
        "BusinessProcess" | "ApplicationProcess" | "BusinessFunction" => "activity",
        "BusinessObject" | "DataObject" | "Artifact" | "Contract" => "information",
        "BusinessInterface" | "ApplicationInterface" => "screen",
        "ApplicationComponent" => "part",
        "Stakeholder" => "who",
        "Assessment" => "concern",
        "Goal" => "goal",
        "Outcome" => "outcome",
        "Driver" => "reason",
        "Principle" => "principle",
        "Requirement" => "need",
        "Constraint" => "limit",
        "Capability" => "capability",
        "ValueStream" => "stage",
        "CourseOfAction" => "plan",
        "WorkPackage" => "work",
        "Plateau" => "stage",
        "Node" | "Device" | "SystemSoftware" | "Equipment" => "kit",
        "CommunicationNetwork" | "Path" | "DistributionNetwork" => "network",
        "TechnologyInterface" => "connection point",
        "TechnologyFunction" | "TechnologyProcess" => "activity",
        "Grouping" => "group",
        "Location" | "Facility" => "place",
        _ => "thing",
    }
}

/// "ApplicationComponent" → "Application Component".
pub fn type_label(local: &str) -> String {
    let mut out = String::new();
    for (i, ch) in local.chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

/// How a relationship reads from one end: "realises" from the source,
/// "realised by" from the target.
pub fn relation_verb(local: &str, from_source: bool) -> &'static str {
    let (fwd, back) = match local.trim_end_matches("Relationship") {
        "Realization" => ("realises", "is realised by"),
        "Serving" => ("serves", "is served by"),
        "Influence" => ("influences", "is influenced by"),
        "Assignment" => ("is assigned to", "has assigned"),
        "Triggering" => ("triggers", "is triggered by"),
        "Flow" => ("flows to", "receives flow from"),
        "Composition" => ("is made up of", "is part of"),
        "Aggregation" => ("groups", "is grouped in"),
        "Access" => ("accesses", "is accessed by"),
        "Specialization" => ("is a kind of", "is specialised by"),
        _ => ("is related to", "is related to"),
    };
    if from_source {
        fwd
    } else {
        back
    }
}

/// What an element is linked to: (verb as read from `id`, the other
/// element's name), elements only.
pub fn links(model: &Model, actor: &Actor, id: &ObjectId) -> Vec<(String, String)> {
    model
        .relationships_of(id)
        .filter_map(|r| {
            let e = r.endpoints.as_ref()?;
            let from_source = &e.source == id;
            let other = if from_source { &e.target } else { &e.source };
            let o = model.get(actor, other).ok()?;
            o.endpoints.is_none().then(|| {
                (
                    relation_verb(r.ty.local_name(), from_source).to_string(),
                    o.name.clone(),
                )
            })
        })
        .collect()
}

/// The relationships the metamodel allows between two elements, both ways:
/// (relationship type, `a` is the source).
pub fn allowed_links(
    registry: &Registry,
    a: &Concept,
    b: &Concept,
) -> Vec<(motif_meta::TypeRef, bool)> {
    let mut out: Vec<(motif_meta::TypeRef, bool)> = registry
        .allowed_relations(&a.ty, &b.ty)
        .into_iter()
        .map(|t| (t, true))
        .collect();
    for t in registry.allowed_relations(&b.ty, &a.ty) {
        // Association reads the same both ways: offer it once.
        if t.local_name() == "AssociationRelationship" && out.iter().any(|(x, _)| *x == t) {
            continue;
        }
        out.push((t, false));
    }
    out
}
