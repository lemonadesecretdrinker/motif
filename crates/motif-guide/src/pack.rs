//! Scope packs: what a design scope asks for, section by section, and the
//! catalogue of every scope the gallery shows. Packs are declarative data,
//! so they can live in Git and change by review; the built-in ones are
//! compiled in.

use serde::{Deserialize, Serialize};

/// Guided and Pro wording of the same thing. Pro changes the words, never
/// the rigour.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wording {
    pub guided: String,
    pub pro: String,
}

impl Wording {
    pub fn get(&self, pro: bool) -> &str {
        if pro {
            &self.pro
        } else {
            &self.guided
        }
    }
}

/// How a section is shown and filled on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    /// Prose with element chips.
    Prose,
    /// Stakeholders, their concerns, and where the design answers each.
    Concerns,
    /// Goals with measure, baseline, target and owner.
    Goals,
    /// Requirements by MoSCoW priority.
    Moscow,
    /// Roles against activities.
    Raci,
    /// A diagram of the section's view.
    Diagram,
    /// Decision records.
    Decisions,
    /// Strengths, weaknesses, opportunities and threats, in four quadrants.
    Swot,
    /// Work by horizon: now, next, later.
    Roadmap,
    /// Value stream stages across, the capabilities each stage needs below.
    ValueStreams,
    /// Capabilities with their maturity today and in the target, and the gap.
    Heatmap,
    /// The operating model canvas: each part of how we work, today and target.
    Canvas,
    /// Work packages by the plateau they land in.
    Plateaus,
}

/// When a section is owed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Owed {
    #[default]
    Always,
    Never,
    /// Owed when this trigger is ticked.
    Trigger(String),
    /// Owed at this depth or deeper.
    Depth(u8),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionDef {
    pub id: String,
    /// The method's fixed number for the section (TARS Template A
    /// numbers its sections 2 to 10). Unset: numbered in order among the
    /// owed sections.
    #[serde(default)]
    pub number: Option<usize>,
    pub title: String,
    /// Where on the level ladder the section sits, e.g. `L0` or `L0–L2`.
    pub level: String,
    pub surface: Surface,
    #[serde(default)]
    pub owed: Owed,
    /// Why the section is not owed, for the tailoring statement.
    #[serde(default)]
    pub not_owed: String,
    pub ask: Wording,
    /// Element types (ArchiMate local names) the section usually holds.
    #[serde(default)]
    pub types: Vec<String>,
    /// The L2 guard rule applies: no products, versions, protocols, ports
    /// or addresses above the commitment line.
    #[serde(default)]
    pub guard: bool,
    /// Element types the model feeds into the section by default: any
    /// element of these types that no section has placed shows here.
    #[serde(default)]
    pub feed: Vec<String>,
    /// What the method says the section must contain, item by item (the
    /// numbered subsections of the TARS template). Each owed item must be
    /// answered before the section is complete: blank is not yes.
    #[serde(default)]
    pub items: Vec<Item>,
    /// Discipline modules (TARS M1 to M18) that call for the section: it
    /// is owed only when one of them is selected. None: any design.
    #[serde(default)]
    pub modules: Vec<String>,
    /// The domain viewpoint the section's diagram is drawn for, such as
    /// `net:physical`: its palette offers that viewpoint's kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    /// Relationship types (`Realization`) whose other ends are drawn too
    /// when the section's elements are placed, though they show in
    /// another section: a control coverage view shows what implements
    /// each control.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context: Vec<String>,
    /// Relationship types (`Realization`) the section's view shows as a
    /// matrix rather than lines when it opens; its diagram is one switch
    /// away. Kept on the view as `motif:matrix`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub matrix: Vec<String>,
    /// The notation the section's diagram is drawn in (`bpmn`, `c4`...),
    /// when not the model's own. Appearance only: its palette and joins
    /// follow the notation, typed in the model's language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notation: Option<String>,
}

/// One piece of information a section must contain, from the method.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// The method's number for it, e.g. `3.1`.
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    /// What it states.
    pub purpose: String,
    /// The questions that draw it out.
    #[serde(default)]
    pub ask: Vec<String>,
    /// The method's test for good enough.
    #[serde(default)]
    pub good: String,
    /// Element types that answer it. None: the author's words answer it.
    #[serde(default)]
    pub types: Vec<String>,
    /// Properties every element that answers it must carry: (key, what
    /// it is, in words).
    #[serde(default)]
    pub fields: Vec<Field>,
    /// Owed from this depth.
    #[serde(default = "one")]
    pub min_depth: u8,
    /// Owed only when one of these triggers is ticked.
    #[serde(default)]
    pub triggers: Vec<String>,
    /// The working surface that shows it on the page, if any.
    #[serde(default)]
    pub surface: Option<Surface>,
    /// Owed only when one of these discipline modules is selected.
    #[serde(default)]
    pub modules: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub key: String,
    pub label: String,
}

fn one() -> u8 {
    1
}

/// Whether something gated by `needs` is owed with `selected` modules.
pub fn module_gate(needs: &[String], selected: Option<&[String]>) -> bool {
    match selected {
        None => true,
        Some(sel) => needs.is_empty() || needs.iter().any(|m| sel.contains(m)),
    }
}

impl Item {
    /// Owed at this depth with these triggers ticked.
    pub fn owed(&self, depth: u8, ticked: &[String]) -> bool {
        depth >= self.min_depth
            && (self.triggers.is_empty() || self.triggers.iter().any(|t| ticked.contains(t)))
    }

    /// Owed at this depth, with these triggers ticked and these modules
    /// selected (`None`: the design has not chosen modules, so none
    /// gate anything).
    pub fn owed_with(&self, depth: u8, ticked: &[String], modules: Option<&[String]>) -> bool {
        self.owed(depth, ticked) && module_gate(&self.modules, modules)
    }

    /// Answered by elements rather than words.
    pub fn by_elements(&self) -> bool {
        !self.types.is_empty()
    }

    /// Why it is not owed, for the tailoring statement.
    pub fn not_owed_reason(&self, depth: u8) -> String {
        self.not_owed_reason_with(depth, None)
    }

    pub fn not_owed_reason_with(&self, depth: u8, modules: Option<&[String]>) -> String {
        if !module_gate(&self.modules, modules) {
            format!("{} not selected", self.modules.join(" or "))
        } else if depth < self.min_depth {
            format!("from D{}", self.min_depth)
        } else {
            "its triggers are not ticked".into()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trigger {
    pub id: String,
    pub text: String,
    /// The depth ticking it asks for.
    pub depth: u8,
    /// Discipline modules ticking it suggests (TARS §5.3).
    #[serde(default)]
    pub modules: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Depth {
    pub depth: u8,
    pub name: String,
    pub effort: String,
}

/// A scope that can be worked: its triggers, depths and sections.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopePack {
    pub id: String,
    pub name: String,
    /// A short name for chips ("HLD", "Strategy"); the name if unset.
    #[serde(default)]
    pub short: String,
    /// The method pack whose guidance the asks come from.
    #[serde(default)]
    pub method: String,
    pub levels: String,
    pub summary: String,
    pub triggers: Vec<Trigger>,
    pub depths: Vec<Depth>,
    pub sections: Vec<SectionDef>,
    /// Domains the scope works in (`net`): starting it adds them to the
    /// design's frame.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domains: Vec<String>,
}

/// A section as planned for one design: numbered if owed, struck out with
/// the reason if not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned<'a> {
    pub def: &'a SectionDef,
    /// 1-based number among owed sections.
    pub number: Option<usize>,
}

impl Planned<'_> {
    pub fn owed(&self) -> bool {
        self.number.is_some()
    }
}

impl ScopePack {
    /// The name for chips.
    pub fn short_name(&self) -> &str {
        if self.short.is_empty() {
            &self.name
        } else {
            &self.short
        }
    }

    /// The depth the ticked triggers ask for (the deepest), at least D1.
    pub fn depth_for<'t>(&self, ticked: impl IntoIterator<Item = &'t str>) -> u8 {
        let ticked: Vec<&str> = ticked.into_iter().collect();
        self.triggers
            .iter()
            .filter(|t| ticked.contains(&t.id.as_str()))
            .map(|t| t.depth)
            .max()
            .unwrap_or(1)
            .max(1)
    }

    pub fn depth(&self, depth: u8) -> Option<&Depth> {
        self.depths.iter().find(|d| d.depth == depth)
    }

    /// The number document control takes, when the method numbers its
    /// sections from 2 and keeps 1 for it (TARS Template A): the first
    /// section of the document is then 1, not 2.
    pub fn control_number(&self) -> Option<usize> {
        let first = self.sections.iter().filter_map(|s| s.number).min()?;
        (first > 1).then_some(1)
    }

    pub fn section(&self, id: &str) -> Option<&SectionDef> {
        self.sections.iter().find(|s| s.id == id)
    }

    /// Every section in order, numbered if owed at this depth with these
    /// triggers.
    pub fn plan(&self, depth: u8, ticked: &[String]) -> Vec<Planned<'_>> {
        self.plan_with(depth, ticked, None)
    }

    /// As [`ScopePack::plan`], with the design's discipline modules: a
    /// section a module calls for is owed only when it is selected.
    pub fn plan_with(
        &self,
        depth: u8,
        ticked: &[String],
        modules: Option<&[String]>,
    ) -> Vec<Planned<'_>> {
        let mut n = 0;
        self.sections
            .iter()
            .map(|def| {
                let owed = match &def.owed {
                    Owed::Always => true,
                    Owed::Never => false,
                    Owed::Trigger(t) => ticked.iter().any(|x| x == t),
                    Owed::Depth(d) => depth >= *d,
                } && module_gate(&def.modules, modules);
                Planned {
                    def,
                    number: owed.then(|| {
                        n += 1;
                        def.number.unwrap_or(n)
                    }),
                }
            })
            .collect()
    }
}

/// One scope in the gallery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeCard {
    pub id: String,
    pub name: String,
    pub family: String,
    /// Where the scope comes from (StrategyX, a TARS template, Motif...).
    pub origin: String,
    /// The small line above the name.
    pub eyebrow: String,
    pub summary: String,
    pub sections: Vec<String>,
    pub uses: Vec<String>,
    pub feeds: Vec<String>,
    pub packs: Vec<CardPack>,
    /// Build wave: 0 is the first slice.
    pub wave: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPack {
    pub name: String,
    /// Not written yet.
    pub to_write: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Family {
    pub id: String,
    pub name: String,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalogue {
    pub families: Vec<Family>,
    pub scopes: Vec<ScopeCard>,
}

impl Catalogue {
    /// The cards of one family, in order.
    pub fn family<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a ScopeCard> + 'a {
        self.scopes.iter().filter(move |s| s.family == id)
    }

    pub fn card(&self, id: &str) -> Option<&ScopeCard> {
        self.scopes.iter().find(|s| s.id == id)
    }
}

/// Human name of a build wave.
pub fn wave_name(wave: u8) -> &'static str {
    match wave {
        0 => "first slice",
        1 => "wave 1",
        2 => "wave 2",
        3 => "wave 3",
        _ => "wave 4",
    }
}

/// Every scope the gallery offers.
pub fn catalogue() -> Catalogue {
    serde_json::from_str(include_str!("../scopes/catalogue.json")).expect("built-in catalogue")
}

/// The built-in scope packs as written: (id, JSON).
pub const SCOPE_SOURCES: [(&str, &str); 19] = [
    ("hld", include_str!("../scopes/hld.json")),
    ("lld", include_str!("../scopes/lld.json")),
    ("soap", include_str!("../scopes/soap.json")),
    ("tom", include_str!("../scopes/tom.json")),
    ("idd", include_str!("../scopes/idd.json")),
    ("net-lld", include_str!("../scopes/net-lld.json")),
    ("vcf-lld", include_str!("../scopes/vcf-lld.json")),
    ("k8s-lld", include_str!("../scopes/k8s-lld.json")),
    ("cloud-lld", include_str!("../scopes/cloud-lld.json")),
    ("ai-design", include_str!("../scopes/ai-design.json")),
    ("sec-design", include_str!("../scopes/sec-design.json")),
    ("data-design", include_str!("../scopes/data-design.json")),
    ("ml-design", include_str!("../scopes/ml-design.json")),
    ("hpc-design", include_str!("../scopes/hpc-design.json")),
    ("app-design", include_str!("../scopes/app-design.json")),
    (
        "devsecops-design",
        include_str!("../scopes/devsecops-design.json"),
    ),
    ("ops-design", include_str!("../scopes/ops-design.json")),
    (
        "process-design",
        include_str!("../scopes/process-design.json"),
    ),
    (
        "control-statement",
        include_str!("../scopes/control-statement.json"),
    ),
];

/// The scope packs that can be worked today.
pub fn scope_packs() -> Vec<ScopePack> {
    SCOPE_SOURCES
        .iter()
        .map(|(id, src)| {
            serde_json::from_str(src).unwrap_or_else(|e| panic!("built-in scope {id}: {e}"))
        })
        .collect()
}

/// A workable scope pack by id.
pub fn scope_pack(id: &str) -> Option<ScopePack> {
    scope_packs().into_iter().find(|p| p.id == id)
}
