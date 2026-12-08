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
        Some(Design {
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
        })
    }
}

/// One section of a design as the model holds it.
#[derive(Clone, Debug)]
pub struct Section<'a> {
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
        self.items
            .iter()
            .filter(|i| i.surface == Some(crate::pack::Surface::Diagram))
            .flat_map(|i| self.sub(i).fed)
            .collect()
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
        if pack.id == self.scope {
            self.depth
        } else {
            pack.depth_for(self.triggers.iter().map(String::as_str))
        }
    }
}

/// The view that holds a section, if any.
pub fn section_view<'a>(model: &'a Model, actor: &'a Actor, id: &str) -> Option<&'a View> {
    model
        .visible_views(actor)
        .find(|v| prop(&v.properties, SECTION) == Some(id))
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

/// Every section of the design, owed or not. Each holds the elements on
/// its view and, by default, the elements the model feeds it: every
/// element of a type the section takes that no section view shows, so
/// what is modelled anywhere reaches the document.
pub fn sections<'a>(
    model: &'a Model,
    actor: &'a Actor,
    pack: &'a ScopePack,
    design: &Design,
) -> Vec<Section<'a>> {
    // Elements already placed on a section, in any scope.
    let mut placed: BTreeSet<ObjectId> = BTreeSet::new();
    for v in model.visible_views(actor) {
        if prop(&v.properties, SECTION).is_some() {
            for c in elements_on(model, actor, v) {
                placed.insert(c.id.clone());
            }
        }
    }
    let mut out: Vec<Section<'a>> = pack
        .plan(design.depth_in(pack), &design.triggers)
        .into_iter()
        .map(|plan| {
            let view = section_view(model, actor, &plan.def.id);
            let elements = view
                .map(|v| elements_on(model, actor, v))
                .unwrap_or_default();
            let depth = design.depth_in(pack);
            let (items, not_owed) =
                plan.def
                    .items
                    .iter()
                    .fold((vec![], vec![]), |(mut owed, mut not), item| {
                        if item.owed(depth, &design.triggers) {
                            owed.push(item);
                        } else {
                            not.push((item, item.not_owed_reason(depth)));
                        }
                        (owed, not)
                    });
            Section {
                plan,
                view,
                elements,
                fed: vec![],
                items,
                not_owed,
            }
        })
        .collect();
    for s in out
        .iter_mut()
        .filter(|s| s.plan.owed() && !s.plan.def.feed.is_empty())
    {
        let feed = &s.plan.def.feed;
        let fed: Vec<&'a Concept> = model
            .visible(actor)
            .filter(|c| {
                c.endpoints.is_none()
                    && !placed.contains(&c.id)
                    && feed.iter().any(|t| t == c.ty.local_name())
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
    let bottom = v
        .children
        .iter()
        .filter_map(|o| o.bounds.as_ref())
        .map(|b| f64::from(b.y.unwrap_or(0) + b.height.unwrap_or(55)))
        .fold(0.0, f64::max);
    let mut shapes: Vec<(ObjectId, ObjectId)> = v
        .objects()
        .iter()
        .filter_map(|o| Some((o.concept.clone()?, o.id.clone())))
        .collect();
    for (i, id) in placeable.iter().enumerate() {
        let at = motif_edit::view::Point {
            x: 40.0 + (i % 4) as f64 * 180.0,
            y: bottom + 40.0 + (i / 4) as f64 * 100.0,
        };
        if let Ok(shape) =
            motif_edit::view::put_shape(&mut v, id, at, motif_edit::view::DEFAULT_SIZE, None)
        {
            shapes.push((id.clone(), shape));
        }
    }
    // Draw the relationships whose ends are both on the view now.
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
                let _ = motif_edit::view::put_line(&mut v, &a, &b, &r.id);
            }
        }
    }
    let _ = actor;
    vec![Command::ReplaceView(Box::new(v))]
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
