//! Guided design, painted: the scope gallery, the section spine, the living
//! page, the design partner and the published document. The state here is
//! a snapshot taken from the model after every change, so painting never
//! borrows the document.

use super::draw::{self, fill_rect, hairline, p, rect, rounded, Style, Weight};
use super::guided_surface::{self as surfaces, Diagram};
use super::theme::{self, ns, Layer};
use motif_guide::checks::{Card, CardKind, Fix};
use motif_guide::design::{self, prop, Design, Status, EVIDENCE, OWNER};
use motif_guide::pack::{Catalogue, ScopePack, Surface};
use motif_guide::prose::{guard_hits, pieces, Piece};
use motif_guide::publish::{self, Block, Doc};
use motif_guide::surface::{self, Board, BoardCard, CapRow, GoalCard, Plateaus, Raci, Req};
use motif_model::security::Actor;
use motif_model::{Concept, Model, ObjectId};
use motif_render::Colour;
use objc2_app_kit::NSTextAlignment;
use objc2_foundation::{NSPoint, NSRect};
use std::collections::HashMap;

pub const SPINE_W: f64 = 236.0;
pub const PARTNER_W: f64 = 330.0;
/// Height of the ask box at the foot of the partner.
pub const ASK_H: f64 = 96.0;
const SHEET_MAX: f64 = 760.0;
const SHEET_PAD: f64 = 40.0;

pub(super) const WARN: Colour = Colour(0xB4, 0x53, 0x09);
pub(super) const WARN_TINT: Colour = Colour(0xFF, 0xF4, 0xE0);
pub(super) const BAD: Colour = Colour(0xB4, 0x23, 0x18);
const PAPER: Colour = theme::WHITE;
const PANEL: Colour = Colour(0xF7, 0xF7, 0xF9);
const TINT: Colour = Colour(0xE3, 0xEE, 0xFC);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Write,
    Model,
    Publish,
}

impl Mode {
    pub fn index(self) -> isize {
        match self {
            Mode::Write => 0,
            Mode::Model => 1,
            Mode::Publish => 2,
        }
    }

    pub fn from_index(i: isize) -> Mode {
        match i {
            1 => Mode::Model,
            2 => Mode::Publish,
            _ => Mode::Write,
        }
    }
}

/// What a click on a guided surface asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Section(String),
    /// Change the design's STE strength by this many points.
    Ste(i8),
    Chip(ObjectId),
    /// A partner card's action: card index, action index.
    Action(usize, usize),
    SetStatus(ObjectId, Status),
    ShowInModel(ObjectId),
    EditProse(String),
    /// Write one of a section's items: section, item number.
    EditItem(String, String),
    /// The prose itself: a double-click edits it.
    ProseArea(String),
    Add(String),
    Deselect,
    // Gallery.
    Pick(String),
    Tick(String),
    Build,
    Sample,
    CloseGallery,
    OpenGallery,
    // Publish.
    ExportMarkdown,
    /// Write the document as Word, in the design's Word template.
    ExportWord,
    /// Choose (or clear) the design's Word template.
    WordTemplate,
    // Surfaces.
    /// A requirement card, and the MoSCoW column it is in.
    ReqCard(ObjectId, usize),
    /// A column a card can be dropped in: section, column.
    MoscowColumn(String, usize),
    /// Step how a requirement is checked.
    Verify(ObjectId),
    /// A RACI cell: role, activity.
    RaciCell(ObjectId, ObjectId),
    /// A goal's field: goal, property key.
    GoalField(ObjectId, String),
    /// A capability's level: capability, in the target (else today), level.
    Level(ObjectId, bool, u8),
    /// Relate an element to another in the design.
    Relate(ObjectId),
    /// Start an HLD for a work package, in its own window.
    StartHld(ObjectId),
    /// Open the HLD a work package started.
    OpenHld(ObjectId),
    /// Open the model this HLD was started from.
    OpenParent,
    /// Put what the model fed a section onto its diagram.
    PlaceFed(String),
    /// Simple (false) or ArchiMate (true) for page diagrams.
    DiagramStyle(bool),
    /// Page diagrams in C4 notation.
    DiagramC4,
    OpenDiagram(String),
    // The partner drafting.
    /// Read the front door's description into a scope.
    Suggest,
    /// Draft a section's words.
    DraftProse(String),
    KeepDraft,
    DiscardDraft,
    // Scopes and packs.
    /// Show another scope of the same design.
    ScopeTab(String),
    /// Add a scope to this design.
    AddScope,
    /// Take a scope into, or out of, the scopes built together.
    Choose(String),
    /// Open or close the design set sheet.
    OpenSet,
    CloseSet,
    /// Tick or untick a discipline module.
    Module(String),
    /// Add an output: pack, and the part it is about.
    AddOutput(String, Option<ObjectId>),
    /// Strike an output out of the set, by key (asks why).
    StrikeOutput(String),
    /// Name the system the design is about.
    SetSystem(ObjectId),
    OpenPacks,
    ClosePacks,
    /// A pack in the browser, by its key.
    PackItem(String),
}

pub type Hits = Vec<(NSRect, Hit)>;

pub fn hit(hits: &Hits, at: NSPoint) -> Option<Hit> {
    hits.iter()
        .rev()
        .find(|(r, _)| {
            at.x >= r.origin.x
                && at.x <= r.origin.x + r.size.width
                && at.y >= r.origin.y
                && at.y <= r.origin.y + r.size.height
        })
        .map(|(_, h)| h.clone())
}

/// An element as the page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub id: ObjectId,
    pub name: String,
    pub type_label: String,
    pub plain: &'static str,
    pub layer: Layer,
    pub status: Status,
    pub owner: Option<String>,
    pub evidence: Option<String>,
    pub documentation: String,
    /// What it is linked to: (verb, other element).
    pub links: Vec<(String, String)>,
    /// A work package, which can start its own HLD.
    pub work: bool,
    /// The HLD it started, if any.
    pub hld: Option<String>,
}

impl Chip {
    fn of(model: &Model, actor: &Actor, c: &Concept) -> Chip {
        Chip {
            links: design::links(model, actor, &c.id),
            work: c.ty.local_name() == "WorkPackage",
            hld: motif_guide::handoff::hld_of(c).map(str::to_string),
            id: c.id.clone(),
            name: c.name.clone(),
            type_label: design::type_label(c.ty.local_name()),
            plain: design::plain_word(c.ty.local_name()),
            layer: Layer::of(model.registry(), &c.ty),
            status: Status::of(c),
            owner: prop(&c.properties, OWNER).map(str::to_string),
            evidence: prop(&c.properties, EVIDENCE).map(str::to_string),
            documentation: c.documentation.clone(),
        }
    }

    pub(super) fn label(&self, pro: bool) -> &str {
        if pro {
            &self.type_label
        } else {
            self.plain
        }
    }
}

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Bit {
    Text(String),
    Chip(String, Chip),
}

#[derive(Clone, Debug)]
pub struct SectionInfo {
    pub id: String,
    pub number: Option<usize>,
    pub title: String,
    pub level: String,
    pub not_owed: String,
    pub ask: (String, String),
    pub surface: Surface,
    pub has_view: bool,
    pub prose: Vec<Bit>,
    pub guard: Vec<String>,
    pub elements: Vec<Chip>,
    pub table: Option<Block>,
    pub confirmed: usize,
    /// The working surface, when the section has one.
    pub work: Work,
    /// The section's view drawn below a surface that is not a diagram.
    pub figure: Option<Diagram>,
    /// The prose shown was written from the model, not by a person.
    pub model_written: bool,
    /// Elements the model feeds the section that are not on its diagram.
    pub fed: usize,
    /// What the method says the section must contain, item by item.
    pub items: Vec<ItemInfo>,
}

/// One item a section owes, as the page shows it.
#[derive(Clone, Debug)]
pub struct ItemInfo {
    pub reference: String,
    pub title: String,
    /// The author's words, else what the model holds for it.
    pub prose: Vec<Bit>,
    pub model_written: bool,
    /// "Not stated yet." and the method's question, when nothing answers it.
    pub open: Option<String>,
    pub good: String,
    /// Properties the method requires that elements lack, in words.
    pub missing: Vec<String>,
    /// The item's working surface, with its table when it is a table.
    pub work: Option<Work>,
    pub table: Option<Block>,
}

/// What a section works with on the page, beyond its prose.
#[derive(Clone, Debug)]
pub enum Work {
    Table,
    Moscow([Vec<Req>; 5]),
    Raci(Raci),
    Goals(Vec<GoalCard>),
    Diagram(Diagram),
    Board(Board, Vec<Vec<BoardCard>>),
    /// Stages, each with the capabilities it needs; capabilities with no stage.
    Streams(Vec<(Chip, Vec<Chip>)>, Vec<Chip>),
    Heatmap(Vec<CapRow>),
    Canvas(Vec<CanvasRow>),
    Plateaus(Plateaus),
}

/// One part of the operating model canvas, as chips.
#[derive(Clone, Debug)]
pub struct CanvasRow {
    pub name: &'static str,
    pub plain: &'static str,
    pub note: Option<String>,
    pub today: Vec<Chip>,
    pub target: Vec<Chip>,
}

/// The scope gallery.
pub struct Gallery {
    pub open: bool,
    pub catalogue: Catalogue,
    pub packs: Vec<ScopePack>,
    /// The scope whose details show.
    pub pick: String,
    /// The scopes to build together, in the order chosen; the first leads
    /// the design. Never empty while the gallery is open.
    pub chosen: Vec<String>,
    pub ticked: Vec<String>,
    /// Where the name and brief fields go, in gallery coordinates.
    pub fields: Option<(NSRect, NSRect)>,
    /// Adding a scope to the open design rather than starting one.
    pub adding: bool,
    /// Where the front door's field goes.
    pub door: Option<NSRect>,
    /// What the front door made of the description, or that it is reading.
    pub note: Option<String>,
}

impl Default for Gallery {
    fn default() -> Self {
        Gallery {
            open: false,
            catalogue: motif_guide::catalogue(),
            packs: motif_guide::pack::scope_packs(),
            pick: "hld".into(),
            chosen: vec!["hld".into()],
            ticked: vec!["data".into(), "cust".into(), "brown".into()],
            fields: None,
            adding: false,
            door: None,
            note: None,
        }
    }
}

impl Gallery {
    pub fn workable(&self) -> Option<&ScopePack> {
        self.packs.iter().find(|p| p.id == self.pick)
    }

    /// Show one scope and choose it alone, as a plain click on a card does
    /// while at most one scope is chosen.
    pub fn pick_one(&mut self, id: &str) {
        self.pick = id.to_string();
        self.chosen = vec![id.to_string()];
    }

    /// A click on a card: show it; while only one scope is chosen, choose
    /// this one instead, so a single pick works as it always did.
    pub fn click(&mut self, id: &str) {
        if self.chosen.len() <= 1 {
            self.pick_one(id);
        } else {
            self.pick = id.to_string();
        }
    }

    /// Take a ready scope into the build, or out of it. The last one
    /// chosen stays: there is always something to build.
    pub fn choose(&mut self, id: &str) {
        if !self.packs.iter().any(|p| p.id == id) {
            self.pick = id.to_string();
            return;
        }
        // A lone pick that is not ready yet gives way.
        self.chosen
            .retain(|c| self.packs.iter().any(|p| &p.id == c));
        match self.chosen.iter().position(|c| c == id) {
            Some(i) if self.chosen.len() > 1 => {
                self.chosen.remove(i);
                if self.pick == id {
                    self.pick = self.chosen[0].clone();
                }
            }
            Some(_) => self.pick = id.to_string(),
            None => {
                self.chosen.push(id.to_string());
                self.pick = id.to_string();
            }
        }
    }

    /// The ready packs chosen, in order.
    pub fn chosen_packs(&self) -> Vec<&ScopePack> {
        self.chosen
            .iter()
            .filter_map(|id| self.packs.iter().find(|p| &p.id == id))
            .collect()
    }
}

#[derive(Default)]
pub struct GuideState {
    pub mode: Mode,
    pub pro: bool,
    pub gallery: Gallery,
    /// The design's own details, when the model holds one.
    pub design: Option<DesignInfo>,
    pub sections: Vec<SectionInfo>,
    pub cards: Vec<Card>,
    pub selected: Option<Chip>,
    pub current: Option<String>,
    pub doc: Option<Doc>,
    /// The design's Word template, as stored (a path).
    pub word_template: Option<String>,
    /// The published document's figures, by view.
    pub figures: HashMap<ObjectId, Diagram>,
    pub owners: Vec<String>,
    /// Where each section starts on the page, for scrolling to it.
    pub tops: Vec<(String, f64)>,
    pub spine_hits: Hits,
    pub page_hits: Hits,
    pub partner_hits: Hits,
    pub gallery_hits: Hits,
    /// Page diagrams in ArchiMate rather than Simple; unset follows the
    /// wording (Pro shows ArchiMate).
    pub archimate: Option<bool>,
    /// Page diagrams in C4 notation (over the ArchiMate/Simple choice).
    pub c4: bool,
    /// A requirement card being dragged, and the pointer in page terms.
    pub drag: Option<(ObjectId, NSPoint)>,
    /// Words the partner drafted for a section, waiting for Keep.
    pub proposal: Option<(String, String)>,
    /// What the partner is doing in the background, in words.
    pub busy: Option<String>,
    /// The provider chosen in Settings, by name, if any.
    pub provider: Option<String>,
    /// The scope being shown, when the design has more than one.
    pub scope: Option<String>,
    /// The packs browser is open.
    pub packs: Option<Packs>,
    /// The design set sheet is open.
    pub set_open: bool,
}

/// The system a design is about: (id, name, parts as (depth, id, name)).
pub type SystemInfo = (ObjectId, String, Vec<(usize, ObjectId, String)>);

/// The design set as the set sheet shows it.
#[derive(Clone, Debug, Default)]
pub struct SetInfo {
    pub rows: Vec<motif_guide::set::Row>,
    /// The system: (id, name, parts as (depth, id, name)).
    pub system: Option<SystemInfo>,
    /// Elements that could be the system, when none is named.
    pub candidates: Vec<(ObjectId, String)>,
    /// Modules in force: chosen, or suggested by the answers.
    pub modules: Vec<String>,
    /// The modules were chosen, not only suggested.
    pub chosen: bool,
    /// Each live output's progress: (key, (confirmed, all)).
    pub progress: Vec<(String, (usize, usize))>,
}

/// The packs browser: which pack is open in the detail pane.
#[derive(Clone, Debug, Default)]
pub struct Packs {
    pub pick: String,
}

#[derive(Clone, Debug)]
pub struct DesignInfo {
    pub title: String,
    pub scope: String,
    /// The outputs in the design set: (key, short name), the first one
    /// it began with. A part's output names the part.
    pub scopes: Vec<(String, String)>,
    /// The design set, as the set sheet shows it.
    pub set: SetInfo,
    /// The scope shown.
    pub active: String,
    pub depth: String,
    pub effort: String,
    pub version: String,
    pub progress: (usize, usize),
    /// Where an HLD was started from: (work package, parent folder name).
    pub parent: Option<(String, String)>,
    /// Simplified Technical English strength, 0 to 100.
    pub ste: u8,
}

impl GuideState {
    /// Every surface on the page with its section: each section's own,
    /// then those under its items.
    pub fn works(&self) -> impl Iterator<Item = (&SectionInfo, &Work)> {
        self.sections.iter().flat_map(|sec| {
            std::iter::once(&sec.work)
                .chain(sec.items.iter().filter_map(|i| i.work.as_ref()))
                .map(move |w| (sec, w))
        })
    }

    /// Take a fresh snapshot of the design in `model`.
    pub fn sync(&mut self, model: &Model, actor: &Actor, commit: Option<&str>) {
        self.sections.clear();
        self.cards.clear();
        self.doc = None;
        self.figures.clear();
        self.owners.clear();
        self.design = None;
        let Some(d) = Design::read(model) else {
            self.selected = None;
            return;
        };
        // The outputs in the design set; the one shown is remembered.
        let all: Vec<String> = d.live_outputs().map(|o| o.key.clone()).collect();
        let active = self
            .scope
            .clone()
            .filter(|s| all.contains(s))
            .unwrap_or_else(|| d.active.clone());
        let d = d.on(&active);
        let out = d.output();
        let Some(pack) = motif_guide::scope_pack(&out.pack) else {
            return;
        };
        if self.scope.as_ref() != Some(&active) {
            self.scope = Some(active.clone());
            self.current = None;
        }
        let part_name = |o: &motif_guide::Output| {
            o.part
                .as_ref()
                .and_then(|p| model.get(actor, p).ok())
                .map(|c| c.name.clone())
        };
        let rows = motif_guide::set::plan(model, actor, &d);
        let system = motif_guide::set::system_of(model, actor, &d).map(|sys| {
            let parts = motif_guide::set::parts(model, actor, &sys.id)
                .into_iter()
                .map(|(n, c)| (n, c.id.clone(), c.name.clone()))
                .collect();
            (sys.id.clone(), sys.name.clone(), parts)
        });
        // Elements other parts hang off, offered as the system when none
        // is named yet.
        let candidates: Vec<(ObjectId, String)> = if system.is_some() {
            vec![]
        } else {
            model
                .visible(actor)
                .filter(|c| c.endpoints.is_none())
                .filter_map(|c| {
                    let n = motif_guide::set::parts(model, actor, &c.id).len();
                    (n >= 2).then(|| (n, c.id.clone(), c.name.clone()))
                })
                .collect::<Vec<_>>()
                .into_iter()
                .fold(vec![], |mut acc: Vec<(usize, ObjectId, String)>, x| {
                    acc.push(x);
                    acc.sort_by_key(|a| std::cmp::Reverse(a.0));
                    acc.truncate(4);
                    acc
                })
                .into_iter()
                .map(|(_, id, name)| (id, name))
                .collect()
        };
        let mut setinfo = SetInfo {
            rows,
            system,
            candidates,
            modules: motif_guide::set::modules_of(&d),
            chosen: !d.modules.is_empty(),
            progress: vec![],
        };
        for o in d.live_outputs() {
            if let Some(p) = motif_guide::scope_pack(&o.pack) {
                let on = d.on(&o.key);
                let secs = design::sections(model, actor, &p, &on);
                setinfo
                    .progress
                    .push((o.key.clone(), design::progress(&secs)));
            }
        }
        let secs = design::sections(model, actor, &pack, &d);
        let depth = pack.depth(d.depth_in(&pack));
        self.design = Some(DesignInfo {
            title: if model.meta().name.is_empty() {
                "Untitled design".into()
            } else {
                model.meta().name.clone()
            },
            scope: match part_name(&out) {
                Some(p) => format!("{} for {p}", pack.name),
                None => pack.name.clone(),
            },
            scopes: d
                .live_outputs()
                .map(|o| {
                    let short = motif_guide::scope_pack(&o.pack)
                        .map(|p| p.short_name().to_string())
                        .unwrap_or_else(|| o.pack.to_uppercase());
                    let label = match part_name(o) {
                        Some(p) => format!("{short} · {p}"),
                        None => short,
                    };
                    (o.key.clone(), label)
                })
                .collect(),
            set: setinfo,
            active: active.clone(),
            depth: depth
                .map(|x| x.name.clone())
                .unwrap_or_else(|| format!("D{}", d.depth)),
            effort: depth.map(|x| x.effort.clone()).unwrap_or_default(),
            version: d.version.clone(),
            ste: d.ste,
            progress: design::progress(&secs),
            parent: motif_guide::handoff::parent_of(model).map(|(path, work)| {
                let work = model
                    .get(actor, &work)
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|_| "a work package".into());
                let folder = std::path::Path::new(&path)
                    .file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or(path);
                (work, folder)
            }),
        });
        for s in &secs {
            let def = s.plan.def;
            let elements: Vec<Chip> = s
                .elements
                .iter()
                .map(|c| Chip::of(model, actor, c))
                .collect();
            // No words of its own: the model writes them, unless the
            // method's items carry the content (then the section's own
            // words are only its lead-in).
            let model_written =
                s.prose().trim().is_empty() && !s.elements.is_empty() && s.items.is_empty();
            let words = if model_written {
                motif_guide::prose::from_model(model, actor, &s.elements, &d.rules())
            } else {
                s.prose().to_string()
            };
            let bits = |words: &str| -> Vec<Bit> {
                pieces(words, &s.elements)
                    .into_iter()
                    .map(|piece| match piece {
                        Piece::Text(t) => Bit::Text(t),
                        Piece::Chip { text, element } => {
                            let chip = elements
                                .iter()
                                .find(|c| c.id == element)
                                .cloned()
                                .expect("chips come from the section's elements");
                            Bit::Chip(text, chip)
                        }
                    })
                    .collect()
            };
            let prose = bits(&words);
            let items: Vec<ItemInfo> = s
                .answers()
                .iter()
                .map(|a| {
                    let own = !a.words.trim().is_empty();
                    let text = if own {
                        a.words.to_string()
                    } else {
                        motif_guide::prose::from_model(model, actor, &a.elements, &d.rules())
                    };
                    ItemInfo {
                        reference: a.item.reference.clone(),
                        title: a.item.title.clone(),
                        prose: bits(&text),
                        model_written: !own && !a.elements.is_empty(),
                        open: (!a.stated()).then(|| publish::open_line(a.item)),
                        good: a.item.good.clone(),
                        missing: publish::missing_lines(a),
                        work: a
                            .item
                            .surface
                            .map(|k| work_of(model, actor, k, &s.sub(a.item), &elements)),
                        table: a.item.surface.and_then(|k| {
                            publish::surface_table(model, actor, k, &s.sub(a.item), &secs)
                        }),
                    }
                })
                .collect();
            let guard = if def.guard {
                guard_hits(s.prose())
            } else {
                vec![]
            };
            for c in &elements {
                if let Some(o) = &c.owner {
                    if !self.owners.contains(o) {
                        self.owners.push(o.clone());
                    }
                }
            }
            let drawing = |v: &motif_model::view::View| {
                motif_render::scene(model, actor, &v.id)
                    .ok()
                    .map(|scene| Diagram {
                        decor: super::decorate(model, actor, v).0,
                        c4: motif_render::scene_c4(model, actor, &v.id).ok(),
                        scene,
                    })
            };
            let drawn_by_item = s.items.iter().any(|i| i.surface == Some(Surface::Diagram));
            let figure = match (def.surface, s.view) {
                (Surface::Diagram, _) => None,
                _ if drawn_by_item => None,
                (_, Some(v)) if !v.children.is_empty() => drawing(v),
                _ => None,
            };
            // A section with items shows a surface under each item that
            // has one, not one of its own.
            let work = if s.items.is_empty() {
                work_of(model, actor, def.surface, s, &elements)
            } else {
                Work::Table
            };
            self.sections.push(SectionInfo {
                model_written,
                items,
                fed: s.placeable().len(),
                work,
                id: s.key.clone(),
                number: s.plan.number,
                title: def.title.clone(),
                level: def.level.clone(),
                not_owed: def.not_owed.clone(),
                ask: (def.ask.guided.clone(), def.ask.pro.clone()),
                surface: def.surface,
                has_view: s.view.is_some(),
                prose,
                guard,
                confirmed: s.confirmed(),
                table: publish::section_table(model, actor, s, &secs),
                elements,
                figure,
            });
        }
        self.cards = motif_guide::checks(model, actor, &pack, &d, self.pro);
        let doc = motif_guide::document(model, actor, &pack, &d, commit);
        for b in &doc.blocks {
            if let Block::Figure { view, .. } = b {
                if let (Ok(v), Ok(scene)) = (
                    model.view(actor, view),
                    motif_render::scene(model, actor, view),
                ) {
                    let decor = super::decorate(model, actor, v).0;
                    let c4 = v.is_c4().then(|| scene.clone());
                    self.figures
                        .insert(view.clone(), Diagram { scene, decor, c4 });
                }
            }
        }
        self.doc = Some(doc);
        self.word_template = design::word_template(model);
        if let Some(sel) = &self.selected {
            self.selected = model
                .get(actor, &sel.id)
                .ok()
                .map(|c| Chip::of(model, actor, c));
        }
        if self.current.is_none() {
            self.current = self
                .sections
                .iter()
                .find(|s| s.number.is_some())
                .map(|s| s.id.clone());
        }
    }

    pub fn section(&self, id: &str) -> Option<&SectionInfo> {
        self.sections.iter().find(|s| s.id == id)
    }

    pub fn open_checks(&self) -> usize {
        self.cards.len()
    }
}

// ---------------------------------------------------------------------------
// Small pieces

fn st(size: f64, weight: Weight, colour: Colour) -> Style {
    Style::new(size, weight, colour)
}

fn button(label: &str, r: NSRect, primary: bool, draw_it: bool) {
    if !draw_it {
        return;
    }
    let path = rounded(r, 6.0);
    if primary {
        ns(theme::ACCENT).setFill();
        path.fill();
    } else {
        ns(theme::WHITE).setFill();
        path.fill();
        ns(theme::HAIRLINE).setStroke();
        path.setLineWidth(1.0);
        path.stroke();
    }
    draw::text(
        label,
        rect(r.origin.x + 4.0, r.origin.y + 4.0, r.size.width - 8.0, 16.0),
        st(
            12.0,
            Weight::Medium,
            if primary { theme::WHITE } else { theme::INK },
        )
        .aligned(NSTextAlignment::Center),
    );
}

fn button_w(label: &str) -> f64 {
    draw::width_of(label, st(12.0, Weight::Medium, theme::INK)) + 22.0
}

/// A row of buttons from `x`, wrapping at `right`. Returns the height used.
fn buttons(
    labels: &[(String, Hit)],
    x: f64,
    y: f64,
    right: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let (mut cx, mut cy) = (x, y);
    for (i, (label, h)) in labels.iter().enumerate() {
        let w = button_w(label);
        if cx > x && cx + w > right {
            cx = x;
            cy += 30.0;
        }
        let r = rect(cx, cy, w, 24.0);
        button(label, r, i == 0, draw_it);
        hits.push((r, h.clone()));
        cx += w + 6.0;
    }
    if labels.is_empty() {
        0.0
    } else {
        cy - y + 24.0
    }
}

fn level_tag(level: &str, right: f64, y: f64, draw_it: bool) -> f64 {
    let s = st(10.5, Weight::Semibold, theme::INK2);
    let w = draw::width_of(level, s) + 10.0;
    if draw_it {
        let r = rect(right - w, y, w, 16.0);
        let path = rounded(r, 4.0);
        ns(theme::HAIRLINE).setStroke();
        path.setLineWidth(1.0);
        path.stroke();
        draw::text(level, rect(r.origin.x + 5.0, y + 1.0, w - 10.0, 14.0), s);
    }
    w
}

/// A progress ring: confirmed of all.
fn ring(done: usize, all: usize, at: NSPoint) {
    let r = 7.0;
    let centre = p(at.x + 9.0, at.y + 9.0);
    let track = objc2_app_kit::NSBezierPath::bezierPathWithOvalInRect(rect(
        centre.x - r,
        centre.y - r,
        2.0 * r,
        2.0 * r,
    ));
    ns(theme::HAIRLINE).setStroke();
    track.setLineWidth(2.5);
    track.stroke();
    if all == 0 || done == 0 {
        return;
    }
    let f = done as f64 / all as f64;
    let arc = objc2_app_kit::NSBezierPath::bezierPath();
    // Flipped view: clockwise from the top.
    arc.appendBezierPathWithArcWithCenter_radius_startAngle_endAngle_clockwise(
        centre,
        r,
        -90.0,
        -90.0 + 360.0 * f,
        false,
    );
    ns(if f >= 1.0 { theme::GOOD } else { theme::ACCENT }).setStroke();
    arc.setLineWidth(2.5);
    arc.stroke();
}

/// Paint one element chip at `at`. Returns its width.
pub(super) fn chip(text: &str, c: &Chip, pro: bool, at: NSPoint, size: f64, draw_it: bool) -> f64 {
    let name_st = st(size, Weight::Medium, theme::INK);
    let lab_st = st(size - 3.5, Weight::Medium, theme::INK2);
    let label = c.label(pro);
    let nw = draw::width_of(text, name_st);
    let lw = draw::width_of(label, lab_st);
    let h = name_st.line_height() + 2.0;
    // The element's picture, from its packs, before its name.
    let pic = if super::pictures::has_badge(&c.id) {
        h - 2.0
    } else {
        0.0
    };
    let w = nw + lw + 16.0 + pic;
    if draw_it {
        let r = rect(at.x, at.y, w, h);
        let path = rounded(r, 5.0);
        let sw = c.layer.swatch();
        if c.status != Status::Placeholder {
            ns(sw.fill).setFill();
            path.fill();
        }
        ns(theme::shade(sw.border, 0.85)).setStroke();
        path.setLineWidth(1.0);
        match c.status {
            Status::Proposed => {
                let dash = [4.0, 3.0];
                unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
            }
            Status::Placeholder => {
                let dash = [1.5, 2.0];
                unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
            }
            Status::Confirmed => {}
        }
        path.stroke();
        let ink = if c.status == Status::Placeholder {
            theme::INK2
        } else {
            theme::INK
        };
        if pic > 0.0 {
            super::pictures::badge(&c.id, rect(at.x + 4.0, at.y + 1.0, pic, pic), true);
        }
        let at = NSPoint::new(at.x + pic, at.y);
        draw::text(
            text,
            rect(at.x + 6.0, at.y + 1.0, nw + 2.0, h),
            Style {
                colour: ink,
                ..name_st
            },
        );
        draw::text(
            label,
            rect(
                at.x + 10.0 + nw,
                at.y + 1.0 + (size - lab_st.size) * 0.7,
                lw + 2.0,
                h,
            ),
            lab_st,
        );
    }
    w
}

/// Lay out prose with chips, wrapping at `width`. Returns the height used.
/// What a surface works with on the page, for the elements it works on.
fn work_of(
    model: &Model,
    actor: &Actor,
    kind: Surface,
    s: &motif_guide::Section<'_>,
    elements: &[Chip],
) -> Work {
    match kind {
        Surface::Moscow => Work::Moscow(surface::moscow(s)),
        Surface::Raci => Work::Raci(surface::raci(model, s)),
        Surface::Goals => Work::Goals(surface::goals(s)),
        Surface::Swot | Surface::Roadmap => match Board::of(kind) {
            Some(b) => Work::Board(b, surface::board(s, &b)),
            None => Work::Table,
        },
        Surface::ValueStreams => {
            let chip = |id: &ObjectId| elements.iter().find(|c| &c.id == id).cloned();
            let (stages, loose) = surface::value_streams(model, s);
            Work::Streams(
                stages
                    .iter()
                    .filter_map(|st| {
                        Some((
                            chip(&st.id)?,
                            st.capabilities.iter().filter_map(chip).collect(),
                        ))
                    })
                    .collect(),
                loose.iter().filter_map(chip).collect(),
            )
        }
        Surface::Heatmap => Work::Heatmap(surface::heatmap(model, actor, s)),
        Surface::Canvas => {
            let chips = |ids: &[ObjectId]| -> Vec<Chip> {
                ids.iter()
                    .filter_map(|id| elements.iter().find(|c| &c.id == id).cloned())
                    .collect()
            };
            Work::Canvas(
                surface::canvas(s)
                    .iter()
                    .map(|r| CanvasRow {
                        name: r.name,
                        plain: r.plain,
                        note: r.note.clone(),
                        today: chips(&r.today),
                        target: chips(&r.target),
                    })
                    .collect(),
            )
        }
        Surface::Plateaus => Work::Plateaus(surface::plateaus(model, s)),
        // An empty view shows nothing; the table of what the model
        // fed stands in until it is placed on the diagram.
        Surface::Diagram => match s.view.filter(|v| !v.children.is_empty()) {
            Some(v) => match motif_render::scene(model, actor, &v.id) {
                Ok(scene) => Work::Diagram(Diagram {
                    decor: super::decorate(model, actor, v).0,
                    c4: motif_render::scene_c4(model, actor, &v.id).ok(),
                    scene,
                }),
                Err(_) => Work::Table,
            },
            None => Work::Table,
        },
        _ => Work::Table,
    }
}

/// Paint a surface. Returns the height and the elements it shows.
#[allow(clippy::too_many_arguments)]
fn paint_work(
    state: &GuideState,
    sid: &str,
    work: &Work,
    rows_of: &Option<Block>,
    elements: &[Chip],
    pro: bool,
    x: f64,
    y0: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> (f64, Vec<ObjectId>) {
    let mut y = y0;
    let sel = state.selected.as_ref().map(|c| c.id.clone());
    let shown: Vec<ObjectId> = match work {
        Work::Table => {
            if let Some(Block::Table { head, rows }) = rows_of {
                y += table(head, rows, x, y, w, draw_it) + 8.0;
            }
            vec![]
        }
        Work::Moscow(cols) => {
            y += surfaces::moscow(
                sid,
                cols,
                pro,
                sel.as_ref(),
                state.drag.as_ref(),
                x,
                y,
                w,
                draw_it,
                hits,
            ) + 6.0;
            cols.iter().flatten().map(|r| r.id.clone()).collect()
        }
        Work::Raci(grid) => {
            y += surfaces::raci(grid, pro, x, y, w, draw_it, hits) + 6.0;
            grid.roles
                .iter()
                .map(|(id, _)| id.clone())
                .chain(grid.rows.iter().map(|r| r.id.clone()))
                .collect()
        }
        Work::Goals(cards) => {
            y += surfaces::goals(cards, pro, sel.as_ref(), x, y, w, draw_it, hits) + 6.0;
            cards.iter().map(|g| g.id.clone()).collect()
        }
        Work::Board(spec, cols) => {
            y += surfaces::board(
                sid,
                spec,
                cols,
                pro,
                sel.as_ref(),
                state.drag.as_ref(),
                x,
                y,
                w,
                draw_it,
                hits,
            ) + 6.0;
            cols.iter().flatten().map(|k| k.id.clone()).collect()
        }
        Work::Streams(stages, loose) => {
            y += surfaces::streams(stages, loose, pro, sel.as_ref(), x, y, w, draw_it, hits) + 6.0;
            elements.iter().map(|c| c.id.clone()).collect()
        }
        Work::Heatmap(rows) => {
            y += surfaces::heatmap(rows, pro, sel.as_ref(), x, y, w, draw_it, hits) + 6.0;
            rows.iter().map(|r| r.id.clone()).collect()
        }
        Work::Canvas(rows) => {
            y += surfaces::canvas(rows, pro, sel.as_ref(), x, y, w, draw_it, hits) + 6.0;
            rows.iter()
                .flat_map(|r| r.today.iter().chain(r.target.iter()))
                .map(|c| c.id.clone())
                .collect()
        }
        Work::Plateaus(road) => {
            y += surfaces::plateaus(
                sid,
                road,
                pro,
                sel.as_ref(),
                state.drag.as_ref(),
                x,
                y,
                w,
                draw_it,
                hits,
            ) + 6.0;
            road.plateaus
                .iter()
                .chain(road.work.iter().flatten())
                .map(|k| k.id.clone())
                .collect()
        }
        Work::Diagram(d) => {
            let archimate = state.archimate.unwrap_or(pro);
            y += surfaces::diagram(
                d,
                archimate,
                state.c4,
                pro,
                sid,
                sel.as_ref(),
                x,
                y,
                w,
                draw_it,
                hits,
            ) + 6.0;
            elements.iter().map(|c| c.id.clone()).collect()
        }
    };
    (y - y0, shown)
}

/// One item: its number and title, then what answers it or an open line
/// with the method's question, and a link to write it. Returns the height.
#[allow(clippy::too_many_arguments)]
fn item_block(
    section: &str,
    it: &ItemInfo,
    guard: &[String],
    pro: bool,
    x: f64,
    y0: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let mut y = y0 + 4.0;
    let head = format!("{} {}", it.reference, it.title);
    let hs = st(14.0, Weight::Semibold, theme::INK);
    if draw_it {
        draw::text(&head, rect(x, y, w - 120.0, 18.0), hs);
    }
    let link = if it.open.is_some() {
        "Write it"
    } else if it.model_written {
        "Write your own"
    } else {
        "Edit"
    };
    let ks = st(12.0, Weight::Medium, theme::ACCENT);
    let kw = draw::width_of(link, ks) + 4.0;
    let kr = rect(x + w - kw, y + 1.0, kw, 16.0);
    if draw_it {
        draw::text(link, kr, ks);
    }
    hits.push((kr, Hit::EditItem(section.to_string(), it.reference.clone())));
    y += 22.0;
    match &it.open {
        Some(open) => {
            let os = st(13.0, Weight::Regular, WARN).wrapped();
            let oh = draw::measure(open, w - 12.0, os).height;
            if draw_it {
                fill_rect(rect(x, y + 1.0, 3.0, oh), theme::tint(WARN, 0.5));
                draw::text(open, rect(x + 12.0, y, w - 12.0, oh + 2.0), os);
            }
            y += oh + 4.0;
            if !it.good.is_empty() {
                let g = format!("Good enough: {}", it.good);
                let gs = st(11.5, Weight::Regular, theme::INK3).wrapped();
                let gh = draw::measure(&g, w - 12.0, gs).height;
                if draw_it {
                    draw::text(&g, rect(x + 12.0, y, w - 12.0, gh + 2.0), gs);
                }
                y += gh + 4.0;
            }
        }
        None => {
            let fh = flow(
                &it.prose,
                guard,
                pro,
                x + 12.0,
                y,
                w - 12.0,
                14.0,
                draw_it,
                hits,
            );
            if draw_it {
                fill_rect(
                    rect(x, y + 2.0, 3.0, (fh - 6.0).max(4.0)),
                    if it.model_written {
                        theme::HAIRLINE
                    } else {
                        theme::tint(theme::ACCENT, 0.55)
                    },
                );
            }
            y += fh;
            if it.model_written {
                if draw_it {
                    draw::text(
                        "✦ From the model. Write your own words to replace it.",
                        rect(x + 12.0, y, w - 12.0, 15.0),
                        st(11.0, Weight::Regular, theme::INK3),
                    );
                }
                y += 17.0;
            }
        }
    }
    for m in &it.missing {
        let ms = st(12.5, Weight::Regular, WARN).wrapped();
        let mh = draw::measure(m, w - 12.0, ms).height;
        if draw_it {
            draw::text(m, rect(x + 12.0, y, w - 12.0, mh + 2.0), ms);
        }
        y += mh + 4.0;
    }
    y - y0 + 6.0
}

#[allow(clippy::too_many_arguments)]
fn flow(
    bits: &[Bit],
    guard: &[String],
    pro: bool,
    x: f64,
    y: f64,
    width: f64,
    size: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let text_st = st(size, Weight::Regular, theme::INK);
    let line_h = (text_st.line_height() * 1.45).ceil();
    let space = draw::width_of(" ", text_st);
    let guard_words: Vec<String> = guard
        .iter()
        .flat_map(|g| {
            g.split_whitespace()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
        })
        .collect();
    let (mut cx, mut cy) = (x, y);
    let newline = |cx: &mut f64, cy: &mut f64| {
        *cx = x;
        *cy += line_h;
    };
    for bit in bits {
        match bit {
            Bit::Text(t) => {
                for (pi, para) in t.split('\n').enumerate() {
                    if pi > 0 {
                        newline(&mut cx, &mut cy);
                    }
                    for (i, word) in para.split(' ').enumerate() {
                        if i > 0 {
                            cx += space;
                        }
                        if word.is_empty() {
                            continue;
                        }
                        let w = draw::width_of(word, text_st);
                        if cx > x && cx + w > x + width {
                            newline(&mut cx, &mut cy);
                        }
                        let bare = word
                            .trim_matches(|c: char| !c.is_alphanumeric())
                            .to_lowercase();
                        let marked = !bare.is_empty() && guard_words.contains(&bare);
                        if draw_it {
                            if marked {
                                let r = rect(cx - 1.0, cy + 1.0, w + 2.0, text_st.line_height());
                                fill_rect(r, WARN_TINT);
                                hairline(
                                    p(r.origin.x, r.origin.y + r.size.height),
                                    p(r.origin.x + r.size.width, r.origin.y + r.size.height),
                                    WARN,
                                );
                            }
                            draw::text(
                                word,
                                rect(cx, cy + 2.0, w + 2.0, line_h),
                                if marked {
                                    st(size, Weight::Semibold, BAD)
                                } else {
                                    text_st
                                },
                            );
                        }
                        cx += w;
                    }
                }
            }
            Bit::Chip(text, c) => {
                let w = chip(text, c, pro, p(0.0, 0.0), size, false);
                if cx > x && cx + w > x + width {
                    newline(&mut cx, &mut cy);
                }
                chip(text, c, pro, p(cx, cy), size, draw_it);
                hits.push((
                    rect(cx, cy, w, text_st.line_height() + 2.0),
                    Hit::Chip(c.id.clone()),
                ));
                cx += w;
            }
        }
    }
    cy - y + line_h
}

/// Chips in a row, wrapping. Returns the height used.
#[allow(clippy::too_many_arguments)]
fn chip_row(
    chips: &[Chip],
    add: Option<&str>,
    pro: bool,
    x: f64,
    y: f64,
    width: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let size = 13.0;
    let h = st(size, Weight::Medium, theme::INK).line_height() + 2.0;
    let (mut cx, mut cy) = (x, y);
    for c in chips {
        let w = chip(&c.name, c, pro, p(0.0, 0.0), size, false);
        if cx > x && cx + w > x + width {
            cx = x;
            cy += h + 6.0;
        }
        chip(&c.name, c, pro, p(cx, cy), size, draw_it);
        hits.push((rect(cx, cy, w, h), Hit::Chip(c.id.clone())));
        cx += w + 6.0;
    }
    if let Some(section) = add {
        let label = "+ Add";
        let s = st(12.5, Weight::Medium, theme::ACCENT);
        let w = draw::width_of(label, s) + 14.0;
        if cx > x && cx + w > x + width {
            cx = x;
            cy += h + 6.0;
        }
        let r = rect(cx, cy, w, h);
        if draw_it {
            let path = rounded(r, 5.0);
            ns(theme::tint(theme::ACCENT, 0.6)).setStroke();
            let dash = [3.0, 2.0];
            unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
            path.setLineWidth(1.0);
            path.stroke();
            draw::text(label, rect(cx + 7.0, cy + 1.5, w - 10.0, h), s);
        }
        hits.push((r, Hit::Add(section.to_string())));
    }
    cy - y + h
}

/// A table, columns shared out by content. Returns the height used.
fn table(head: &[String], rows: &[Vec<String>], x: f64, y: f64, width: f64, draw_it: bool) -> f64 {
    let hs = st(12.0, Weight::Semibold, theme::INK2);
    let cs = st(12.5, Weight::Regular, theme::INK).wrapped();
    let open = st(12.5, Weight::Semibold, WARN).wrapped();
    let n = head.len().max(1);
    // Wider columns for longer text, within limits.
    let mut weights: Vec<f64> = (0..n)
        .map(|i| {
            let cells = rows.iter().filter_map(|r| r.get(i));
            let longest = cells.clone().map(|c| c.chars().count()).max().unwrap_or(0);
            // A column is never narrower than its longest word or header.
            let word = cells
                .flat_map(|c| c.split_whitespace())
                .chain(head.get(i).map(String::as_str))
                .map(|w| w.chars().count())
                .max()
                .unwrap_or(0);
            (longest as f64)
                .clamp(6.0, 60.0)
                .max(word as f64 * 1.25 + 2.0)
        })
        .collect();
    let total: f64 = weights.iter().sum();
    for w in &mut weights {
        *w = *w / total * width;
    }
    let pad = 8.0;
    let mut cy = y;
    let mut cx = x;
    for (i, h) in head.iter().enumerate() {
        if draw_it {
            draw::text(
                h,
                rect(cx + pad, cy + 4.0, weights[i] - 2.0 * pad, 16.0),
                hs,
            );
        }
        cx += weights[i];
    }
    cy += 24.0;
    if draw_it {
        hairline(p(x, cy), p(x + width, cy), theme::HAIRLINE);
    }
    for row in rows {
        let mut row_h: f64 = 18.0;
        for (i, c) in row.iter().enumerate().take(n) {
            row_h = row_h.max(draw::measure(c, weights[i] - 2.0 * pad, cs).height);
        }
        let mut cx = x;
        for (i, c) in row.iter().enumerate().take(n) {
            if draw_it {
                let style = if c == "Open" || c == "Not answered yet" || c == "Nobody yet" {
                    open
                } else {
                    cs
                };
                draw::text(
                    c,
                    rect(cx + pad, cy + 6.0, weights[i] - 2.0 * pad, row_h + 2.0),
                    style,
                );
            }
            cx += weights[i];
        }
        cy += row_h + 12.0;
        if draw_it {
            hairline(p(x, cy), p(x + width, cy), theme::HAIRLINE);
        }
    }
    cy - y
}

// ---------------------------------------------------------------------------
// Spine

/// Paint the section spine. Returns the height used.
pub fn spine(state: &mut GuideState, bounds: NSRect, draw_it: bool) -> f64 {
    let w = bounds.size.width;
    let mut hits = std::mem::take(&mut state.spine_hits);
    hits.clear();
    if draw_it {
        fill_rect(bounds, PANEL);
        hairline(
            p(w - 0.5, bounds.origin.y),
            p(w - 0.5, bounds.origin.y + bounds.size.height),
            theme::HAIRLINE,
        );
    }
    let (x, inner) = (12.0, w - 24.0);
    let mut y = 14.0;
    let head = |t: &str, y: f64| {
        if draw_it {
            draw::text(
                t,
                rect(x + 4.0, y, inner, 14.0),
                st(11.0, Weight::Semibold, theme::INK3),
            );
        }
    };
    let Some(d) = state.design.clone() else {
        head("No design yet", y);
        y += 22.0;
        if draw_it {
            draw::text(
                "This model does not follow a scope yet. Pick one to start writing it as a design; every element stays as it is.",
                rect(x + 4.0, y, inner - 4.0, 80.0),
                st(12.0, Weight::Regular, theme::INK2).wrapped(),
            );
        }
        y += 74.0;
        let r = rect(x + 4.0, y, button_w("Choose a scope"), 24.0);
        button("Choose a scope", r, true, draw_it);
        hits.push((r, Hit::OpenGallery));
        state.spine_hits = hits;
        return y + 40.0;
    };
    head(
        &match &d.set.system {
            Some((_, name, parts)) => format!("Outputs · {name}, {} parts", parts.len()),
            None => "Outputs in this design".to_string(),
        },
        y,
    );
    y += 20.0;
    {
        // One chip per scope, then + Scope and Packs.
        let mut cx = x;
        let cs = st(12.0, Weight::Medium, theme::INK);
        let mut chips: Vec<(String, Hit, bool)> = d
            .scopes
            .iter()
            .map(|(id, short)| (short.clone(), Hit::ScopeTab(id.clone()), *id == d.active))
            .collect();
        chips.push(("Design set".into(), Hit::OpenSet, false));
        chips.push(("+ Scope".into(), Hit::AddScope, false));
        chips.push(("Packs".into(), Hit::OpenPacks, false));
        for (label, h, on) in chips {
            let cw = draw::width_of(&label, cs) + 20.0;
            if cx + cw > x + inner {
                cx = x;
                y += 30.0;
            }
            let r = rect(cx, y, cw, 24.0);
            if draw_it {
                let path = rounded(r, 6.0);
                ns(if on { theme::ACCENT } else { theme::WHITE }).setFill();
                path.fill();
                if !on {
                    ns(theme::HAIRLINE).setStroke();
                    path.setLineWidth(1.0);
                    path.stroke();
                }
                draw::text(
                    &label,
                    rect(cx + 4.0, y + 4.0, cw - 8.0, 16.0),
                    Style {
                        colour: if on { theme::WHITE } else { theme::INK },
                        ..cs
                    }
                    .aligned(NSTextAlignment::Center),
                );
            }
            hits.push((r, h));
            cx += cw + 6.0;
        }
        y += 34.0;
    }
    let box_r = rect(x, y, inner, 62.0);
    if draw_it {
        let path = rounded(box_r, 8.0);
        ns(theme::WHITE).setFill();
        path.fill();
        ns(theme::HAIRLINE).setStroke();
        path.setLineWidth(1.0);
        path.stroke();
        draw::text(
            &d.depth,
            rect(x + 10.0, y + 8.0, inner - 80.0, 18.0),
            st(13.0, Weight::Semibold, theme::INK),
        );
        draw::text(
            &format!("{} · {}", d.scope, d.effort),
            rect(x + 10.0, y + 28.0, inner - 20.0, 30.0),
            st(11.0, Weight::Regular, theme::INK2).wrapped(),
        );
    }
    let tr = rect(x + inner - 62.0, y + 8.0, 52.0, 22.0);
    button("Tailor", tr, false, draw_it);
    hits.push((tr, Hit::OpenGallery));
    y += 70.0;
    // How strictly the writing keeps to Simplified Technical English:
    // the name on one line, the rule set and the stepper below it.
    let ste_r = rect(x, y, inner, 52.0);
    let minus = rect(x + inner - 90.0, y + 26.0, 20.0, 20.0);
    let plus = rect(x + inner - 30.0, y + 26.0, 20.0, 20.0);
    if draw_it {
        let path = rounded(ste_r, 8.0);
        ns(theme::WHITE).setFill();
        path.fill();
        ns(theme::HAIRLINE).setStroke();
        path.setLineWidth(1.0);
        path.stroke();
        draw::text(
            "Simplified Technical English",
            rect(x + 10.0, y + 7.0, inner - 20.0, 16.0),
            st(12.0, Weight::Medium, theme::INK),
        );
        draw::text(
            if d.ste == 0 { "Off" } else { "ASD-STE100" },
            rect(x + 10.0, y + 29.0, inner - 110.0, 16.0),
            st(11.0, Weight::Regular, theme::INK2),
        );
        draw::text(
            &format!("{}%", d.ste),
            rect(x + inner - 70.0, y + 27.0, 40.0, 18.0),
            st(13.0, Weight::Semibold, theme::ACCENT).aligned(NSTextAlignment::Center),
        );
        for (r, label) in [(minus, "−"), (plus, "+")] {
            let path = rounded(r, 10.0);
            ns(theme::HAIRLINE).setStroke();
            path.setLineWidth(1.0);
            path.stroke();
            draw::text(
                label,
                rect(r.origin.x, r.origin.y + 1.0, r.size.width, 18.0),
                st(13.0, Weight::Medium, theme::INK).aligned(NSTextAlignment::Center),
            );
        }
    }
    hits.push((minus, Hit::Ste(-10)));
    hits.push((plus, Hit::Ste(10)));
    y += 66.0;
    head("Sections", y);
    y += 22.0;
    let pro = state.pro;
    // Document control, when the method numbers it (TARS: section 1):
    // the first written section is then 2, as in the method.
    if let Some(title) = state.doc.as_ref().and_then(|d| d.control_heading()) {
        let ts = st(12.5, Weight::Medium, theme::INK).wrapped();
        let title_w = inner - 74.0;
        let th = draw::measure(&title, title_w, ts).height.max(16.0);
        let row_h = (th + 12.0).max(30.0);
        let r = rect(x, y, inner, row_h);
        if draw_it {
            if state.current.as_deref() == Some(CONTROL) {
                ns(TINT).setFill();
                rounded(r, 7.0).fill();
            }
            draw::text(&title, rect(x + 30.0, y + 6.0, title_w, th + 2.0), ts);
        }
        hits.push((r, Hit::Section(CONTROL.into())));
        y += row_h + 2.0;
    }
    for s in &state.sections {
        let owed = s.number.is_some();
        let title = match s.number {
            Some(n) => format!("{n}. {}", s.title),
            None => s.title.clone(),
        };
        let title_w = if owed { inner - 74.0 } else { inner - 34.0 };
        let ts = st(
            12.5,
            Weight::Medium,
            if owed { theme::INK } else { theme::INK2 },
        )
        .wrapped();
        let th = draw::measure(&title, title_w, ts).height.max(16.0);
        let sub = if owed {
            String::new()
        } else {
            format!("Not owed: {}", s.not_owed)
        };
        let sh = if sub.is_empty() {
            0.0
        } else {
            draw::measure(
                &sub,
                title_w,
                st(11.0, Weight::Regular, theme::INK3).wrapped(),
            )
            .height
        };
        let row_h = (th + sh + 12.0).max(30.0);
        let r = rect(x, y, inner, row_h);
        if draw_it {
            if owed && state.current.as_deref() == Some(&s.id) {
                ns(TINT).setFill();
                rounded(r, 7.0).fill();
            }
            if owed {
                ring(
                    s.confirmed,
                    s.elements.len(),
                    p(x + 4.0, y + (row_h - 18.0) / 2.0),
                );
            }
            draw::text(&title, rect(x + 30.0, y + 6.0, title_w, th + 2.0), ts);
            if !owed {
                let tw = draw::measure(&title, title_w, ts).width.min(title_w);
                let lh = ts.line_height();
                let lines = (th / lh).round().max(1.0) as usize;
                for l in 0..lines {
                    let ly = y + 6.0 + lh * (l as f64 + 0.5) + 1.0;
                    hairline(p(x + 30.0, ly), p(x + 30.0 + tw, ly), theme::INK2);
                }
                draw::text(
                    &sub,
                    rect(x + 30.0, y + 6.0 + th, title_w, sh + 2.0),
                    st(11.0, Weight::Regular, theme::INK3).wrapped(),
                );
            } else {
                level_tag(&s.level, x + inner - 4.0, y + (row_h - 16.0) / 2.0, true);
            }
        }
        if owed {
            hits.push((r, Hit::Section(s.id.clone())));
        }
        y += row_h + 2.0;
    }
    let _ = pro;
    if !state.owners.is_empty() {
        y += 14.0;
        head("Owners", y);
        y += 22.0;
        for (i, o) in state.owners.iter().enumerate() {
            if draw_it {
                let colours = [
                    theme::ACCENT,
                    Colour(0x7C, 0x3A, 0xED),
                    Colour(0x0F, 0x76, 0x6E),
                    WARN,
                ];
                let c = colours[i % colours.len()];
                let av = objc2_app_kit::NSBezierPath::bezierPathWithOvalInRect(rect(
                    x + 4.0,
                    y,
                    20.0,
                    20.0,
                ));
                ns(c).setFill();
                av.fill();
                let initials: String = o
                    .split_whitespace()
                    .filter_map(|w| w.chars().next())
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                draw::text(
                    &initials,
                    rect(x + 4.0, y + 4.0, 20.0, 12.0),
                    st(9.0, Weight::Semibold, theme::WHITE).aligned(NSTextAlignment::Center),
                );
                draw::text(
                    o,
                    rect(x + 32.0, y + 2.0, inner - 32.0, 16.0),
                    st(12.0, Weight::Regular, theme::INK2),
                );
            }
            y += 26.0;
        }
    }
    state.spine_hits = hits;
    y + 16.0
}

// ---------------------------------------------------------------------------
// Page

fn sheet_frame(bounds: NSRect) -> (f64, f64) {
    let w = (bounds.size.width - 56.0).min(SHEET_MAX);
    ((bounds.size.width - w) / 2.0, w)
}

fn sheet_top(x: f64, w: f64, top: f64, h: f64, draw_it: bool) {
    if draw_it {
        let r = rect(x, top, w, h);
        let path = rounded(r, 10.0);
        ns(PAPER).setFill();
        path.fill();
        ns(theme::HAIRLINE).setStroke();
        path.setLineWidth(1.0);
        path.stroke();
    }
}

/// Paint the Write page (or measure it). Returns the height used.
pub fn page(state: &mut GuideState, bounds: NSRect, height: f64, draw_it: bool) -> f64 {
    let mut hits = std::mem::take(&mut state.page_hits);
    hits.clear();
    if draw_it {
        fill_rect(bounds, theme::WINDOW);
    }
    let (sx, sw) = sheet_frame(bounds);
    let top = 24.0;
    sheet_top(sx, sw, top, height - top - 40.0, draw_it);
    let x = sx + SHEET_PAD;
    let w = sw - 2.0 * SHEET_PAD;
    let mut y = top + 30.0;
    let pro = state.pro;
    let Some(d) = state.design.clone() else {
        state.page_hits = hits;
        return 200.0;
    };
    let h1 = st(28.0, Weight::Bold, theme::INK).wrapped();
    let th = draw::measure(&d.title, w, h1).height;
    if draw_it {
        draw::text(&d.title, rect(x, y, w, th + 4.0), h1);
    }
    y += th + 6.0;
    if draw_it {
        draw::text(
            &format!(
                "{} · v{} · {} · every name below is a model element",
                d.scope, d.version, d.depth
            ),
            rect(x, y, w, 16.0),
            st(12.5, Weight::Regular, theme::INK2),
        );
    }
    y += 16.0;
    // An HLD started from a roadmap says where it came from.
    if let Some((work, folder)) = &d.parent {
        y += 6.0;
        let lead = format!("Delivers the work package \u{201c}{work}\u{201d} from {folder}.");
        let ls = st(12.5, Weight::Medium, theme::INK);
        let lw = draw::width_of(&lead, ls);
        let link = "Open the roadmap ↗";
        let ks = st(12.5, Weight::Medium, theme::ACCENT);
        let kw = draw::width_of(link, ks) + 4.0;
        if draw_it {
            ns(theme::tint(theme::ACCENT, 0.92)).setFill();
            rounded(
                rect(x - 8.0, y - 4.0, (lw + kw + 30.0).min(w + 16.0), 24.0),
                6.0,
            )
            .fill();
            draw::text(&lead, rect(x, y, lw + 2.0, 16.0), ls);
            draw::text(link, rect(x + lw + 12.0, y, kw, 16.0), ks);
        }
        hits.push((rect(x + lw + 12.0, y - 2.0, kw, 20.0), Hit::OpenParent));
        y += 20.0;
    }
    state.tops.clear();
    // Document control: the same rows Publish shows, numbered as the
    // method numbers it.
    if let Some(doc) = state.doc.clone() {
        if let Some(title) = doc.control_heading() {
            y += 30.0;
            state.tops.push((CONTROL.into(), y - 16.0));
            if draw_it {
                draw::text(
                    &title,
                    rect(x, y, w - 60.0, 24.0),
                    st(19.0, Weight::Bold, theme::INK),
                );
            }
            y += 32.0;
            y = control_rows(&doc.control, x, y, w, draw_it);
        }
    }
    let sections = state.sections.clone();
    for s in sections.iter().filter(|s| s.number.is_some()) {
        y += 30.0;
        state.tops.push((s.id.clone(), y - 16.0));
        let title = format!("{}. {}", s.number.unwrap_or_default(), s.title);
        let h2 = st(19.0, Weight::Bold, theme::INK);
        if draw_it {
            draw::text(&title, rect(x, y, w - 60.0, 24.0), h2);
            let tw = draw::width_of(&title, h2);
            level_tag(
                &s.level,
                x + tw
                    + 10.0
                    + draw::width_of(&s.level, st(10.5, Weight::Semibold, theme::INK2))
                    + 10.0,
                y + 5.0,
                true,
            );
        }
        y += 28.0;
        let ask = if pro { &s.ask.1 } else { &s.ask.0 };
        let ask_st = st(12.5, Weight::Regular, theme::INK2).wrapped();
        let ah = draw::measure(ask, w - 12.0, ask_st).height;
        if draw_it {
            fill_rect(rect(x, y, 2.0, ah + 2.0), theme::HAIRLINE);
            draw::text(ask, rect(x + 10.0, y, w - 12.0, ah + 2.0), ask_st);
        }
        y += ah + 12.0;
        if !s.has_view {
            if draw_it {
                draw::text(
                    "Your tailoring answers now owe this section.",
                    rect(x, y, w, 18.0),
                    st(13.5, Weight::Regular, theme::INK3),
                );
            }
            y += 22.0;
            continue;
        }
        let prose_top = y;
        let has_prose = s.prose.iter().any(|b| match b {
            Bit::Text(t) => !t.trim().is_empty(),
            Bit::Chip(..) => true,
        });
        if has_prose {
            let marked = !s.guard.is_empty();
            let bar_x = x;
            let fh = flow(
                &s.prose,
                &s.guard,
                pro,
                x + 12.0,
                y,
                w - 12.0,
                14.5,
                draw_it,
                &mut hits,
            );
            if draw_it {
                fill_rect(
                    rect(bar_x, y + 2.0, 3.0, fh - 6.0),
                    if marked {
                        WARN
                    } else if s.model_written {
                        theme::HAIRLINE
                    } else {
                        theme::tint(theme::ACCENT, 0.55)
                    },
                );
            }
            y += fh + 2.0;
            if s.model_written {
                if draw_it {
                    draw::text(
                        "✦ Written from the model, and kept up to date with it. Write your own words to replace it.",
                        rect(x + 12.0, y, w - 12.0, 15.0),
                        st(11.5, Weight::Regular, theme::INK3),
                    );
                }
                y += 18.0;
            }
        } else if draw_it && s.surface == Surface::Prose && s.items.is_empty() {
            draw::text(
                "Not written yet. Write it, and name elements as you go: each name becomes a chip.",
                rect(x, y, w, 18.0),
                st(13.5, Weight::Regular, theme::INK3),
            );
        }
        if !has_prose && s.surface == Surface::Prose && s.items.is_empty() {
            y += 22.0;
        }
        // The prose area is where a double-click edits it.
        hits.insert(
            0,
            (
                rect(x, prose_top, w, y - prose_top),
                Hit::ProseArea(s.id.clone()),
            ),
        );
        // Write link.
        let wl = match (has_prose, s.surface) {
            (true, _) if s.model_written => "Write your own",
            (true, _) => "Edit text",
            (false, _) if !s.items.is_empty() => "Write a lead-in",
            (false, Surface::Prose) => "Write",
            (false, _) => "Write an introduction",
        };
        let ws = st(12.0, Weight::Medium, theme::ACCENT);
        let lw = draw::width_of(wl, ws) + 4.0;
        let lr = rect(x, y + 2.0, lw, 16.0);
        if draw_it {
            draw::text(wl, lr, ws);
        }
        hits.push((lr, Hit::EditProse(s.id.clone())));
        // The partner can draft the words from the section's elements.
        let busy = state.busy.is_some();
        let dl = if busy {
            "Drafting…"
        } else {
            "✦ Draft it with the partner"
        };
        let ds = st(
            12.0,
            Weight::Medium,
            if busy { theme::INK3 } else { theme::ACCENT },
        );
        let dr = rect(x + lw + 18.0, y + 2.0, draw::width_of(dl, ds) + 4.0, 16.0);
        if draw_it {
            draw::text(dl, dr, ds);
        }
        if !busy {
            hits.push((dr, Hit::DraftProse(s.id.clone())));
        }
        // What the model fed the section that its diagram does not show.
        if s.fed > 0 {
            let link = "Place on the diagram";
            let ks = st(12.0, Weight::Medium, theme::ACCENT);
            let kw = draw::width_of(link, ks) + 4.0;
            let note = format!(
                "{} from the model ·",
                if s.fed == 1 {
                    "1 element".to_string()
                } else {
                    format!("{} elements", s.fed)
                }
            );
            let ns_ = st(12.0, Weight::Regular, theme::INK2);
            let nw = draw::width_of(&note, ns_) + 4.0;
            let kx = x + w - kw;
            if draw_it {
                draw::text(&note, rect(kx - nw - 4.0, y + 2.0, nw, 16.0), ns_);
                draw::text(link, rect(kx, y + 2.0, kw, 16.0), ks);
            }
            hits.push((rect(kx, y, kw, 20.0), Hit::PlaceFed(s.id.clone())));
        }
        y += 26.0;
        // What the method says the section must contain, item by item.
        let mut item_shown: Vec<ObjectId> = vec![];
        for it in &s.items {
            y += item_block(&s.id, it, &s.guard, pro, x, y, w, draw_it, &mut hits);
            if let Some(work) = &it.work {
                let (h, ids) = paint_work(
                    state,
                    &s.id,
                    work,
                    &it.table,
                    &s.elements,
                    pro,
                    x,
                    y,
                    w,
                    draw_it,
                    &mut hits,
                );
                y += h + 6.0;
                item_shown.extend(ids);
            }
        }
        if !s.items.is_empty() {
            y += 6.0;
        }
        let sel = state.selected.as_ref().map(|c| c.id.clone());
        let (h, mut shown) = paint_work(
            state,
            &s.id,
            &s.work,
            &s.table,
            &s.elements,
            pro,
            x,
            y,
            w,
            draw_it,
            &mut hits,
        );
        y += h;
        shown.extend(item_shown);
        // The section's model view, under its surface.
        if let Some(d) = &s.figure {
            y += 6.0;
            let archimate = state.archimate.unwrap_or(pro);
            y += surfaces::diagram(
                d,
                archimate,
                state.c4,
                pro,
                &s.id,
                sel.as_ref(),
                x,
                y,
                w,
                draw_it,
                &mut hits,
            ) + 6.0;
        }
        // Elements in the section that the prose does not name.
        let named: Vec<&ObjectId> = s
            .prose
            .iter()
            .filter_map(|b| match b {
                Bit::Chip(_, c) => Some(&c.id),
                Bit::Text(_) => None,
            })
            .collect();
        let rest: Vec<Chip> = s
            .elements
            .iter()
            .filter(|c| !named.contains(&&c.id) && !shown.contains(&c.id))
            .cloned()
            .collect();
        y += 4.0;
        y += chip_row(&rest, Some(&s.id), pro, x, y, w, draw_it, &mut hits);
    }
    y += 40.0;
    state.page_hits = hits;
    y + 40.0
}

// ---------------------------------------------------------------------------
// Publish

/// The id the spine and page use for document control.
pub const CONTROL: &str = "motif:control";

/// The document control table: label, value. Returns the y below it.
fn control_rows(control: &[(String, String)], x: f64, mut y: f64, w: f64, draw_it: bool) -> f64 {
    let ls = st(12.5, Weight::Regular, theme::INK2);
    let vs = st(12.5, Weight::Regular, theme::INK).wrapped();
    let lw = (w * 0.28).round();
    for (k, v) in control {
        let vh = draw::measure(v, w - lw - 16.0, vs).height.max(16.0);
        if draw_it {
            let r = rect(x, y, w, vh + 10.0);
            ns(theme::HAIRLINE).setStroke();
            objc2_app_kit::NSBezierPath::strokeRect(r);
            hairline(p(x + lw, y), p(x + lw, y + vh + 10.0), theme::HAIRLINE);
            draw::text(k, rect(x + 8.0, y + 5.0, lw - 12.0, 16.0), ls);
            draw::text(v, rect(x + lw + 8.0, y + 5.0, w - lw - 16.0, vh + 2.0), vs);
        }
        y += vh + 10.0;
    }
    y
}

pub fn publish_page(state: &mut GuideState, bounds: NSRect, height: f64, draw_it: bool) -> f64 {
    let mut hits = std::mem::take(&mut state.page_hits);
    hits.clear();
    if draw_it {
        fill_rect(bounds, theme::WINDOW);
    }
    let (sx, sw) = sheet_frame(bounds);
    // Output choices above the sheet.
    let outs = [
        ("Document", true),
        ("Finance director brief", false),
        ("Strategy poster", false),
        ("Picture view", false),
    ];
    let ps = st(12.0, Weight::Regular, theme::INK2);
    let total: f64 = outs
        .iter()
        .map(|(t, _)| draw::width_of(t, ps) + 26.0)
        .sum::<f64>()
        + 140.0;
    let mut cx = (bounds.size.width - total) / 2.0;
    let y0 = 18.0;
    for (t, on) in outs {
        let w = draw::width_of(t, ps) + 20.0;
        if draw_it {
            let r = rect(cx, y0, w, 24.0);
            let path = rounded(r, 12.0);
            ns(theme::WHITE).setFill();
            path.fill();
            ns(if on { theme::ACCENT } else { theme::HAIRLINE }).setStroke();
            path.setLineWidth(1.0);
            path.stroke();
            draw::text(
                t,
                rect(cx + 10.0, y0 + 4.0, w - 20.0, 16.0),
                Style {
                    colour: if on { theme::ACCENT } else { theme::INK3 },
                    ..ps
                },
            );
        }
        cx += w + 6.0;
    }
    let _ = cx;
    // Ways out: Word (in the design's template, with contents and lists
    // of figures and tables) and Markdown.
    let template = match state.word_template.as_deref() {
        Some(t) => {
            let name = std::path::Path::new(t)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| t.to_string());
            let short: String = name.chars().take(28).collect();
            let more = if name.chars().count() > 28 { "…" } else { "" };
            format!("Template: {short}{more}")
        }
        None => "Word template…".to_string(),
    };
    let outs2 = [
        ("Export Word…".to_string(), Hit::ExportWord, true),
        (template, Hit::WordTemplate, false),
        ("Export Markdown…".to_string(), Hit::ExportMarkdown, false),
    ];
    let y1 = y0 + 32.0;
    let total2: f64 = outs2.iter().map(|(t, ..)| button_w(t) + 8.0).sum::<f64>() - 8.0;
    let mut bx = (bounds.size.width - total2) / 2.0;
    for (t, hit, primary) in outs2 {
        let bw = button_w(&t);
        let r = rect(bx, y1, bw, 24.0);
        button(&t, r, primary, draw_it);
        hits.push((r, hit));
        bx += bw + 8.0;
    }
    let top = y1 + 38.0;
    sheet_top(sx, sw, top, height - top - 40.0, draw_it);
    let x = sx + SHEET_PAD;
    let w = sw - 2.0 * SHEET_PAD;
    let mut y = top + 30.0;
    let Some(doc) = state.doc.clone() else {
        state.page_hits = hits;
        return 200.0;
    };
    let h1 = st(24.0, Weight::Bold, theme::INK).wrapped();
    let th = draw::measure(&doc.title, w, h1).height;
    if draw_it {
        draw::text(&doc.title, rect(x, y, w, th + 4.0), h1);
    }
    y += th + 14.0;
    // Document control.
    if let Some(title) = doc.control_heading() {
        y += 8.0;
        if draw_it {
            draw::text(
                &title,
                rect(x, y, w, 22.0),
                st(17.0, Weight::Bold, theme::INK),
            );
        }
        y += 30.0;
    }
    y = control_rows(&doc.control, x, y, w, draw_it);
    for b in &doc.blocks {
        match b {
            Block::Heading(h) => {
                y += 22.0;
                if draw_it {
                    draw::text(h, rect(x, y, w, 22.0), st(17.0, Weight::Bold, theme::INK));
                }
                y += 28.0;
            }
            Block::Para(t) => {
                let s = st(14.0, Weight::Regular, theme::INK).wrapped();
                let h = draw::measure(t, w, s).height;
                if draw_it {
                    draw::text(t, rect(x, y, w, h + 4.0), s);
                }
                y += h + 10.0;
            }
            Block::Subheading(h) => {
                y += 4.0;
                if draw_it {
                    draw::text(
                        h,
                        rect(x, y, w, 20.0),
                        st(14.5, Weight::Semibold, theme::INK),
                    );
                }
                y += 24.0;
            }
            Block::Missing(t) => {
                let s = st(14.0, Weight::Regular, WARN).wrapped();
                let h = draw::measure(t, w, s).height;
                if draw_it {
                    draw::text(t, rect(x, y, w, h + 4.0), s);
                }
                y += h + 8.0;
            }
            Block::Table { head, rows } => {
                y += table(head, rows, x, y, w, draw_it) + 10.0;
            }
            Block::Figure { view, caption, .. } => {
                if let Some(d) = state.figures.get(view) {
                    y += surfaces::figure(d, caption, x, y + 4.0, w, draw_it) + 14.0;
                }
            }
        }
    }
    if !doc.open.is_empty() {
        y += 12.0;
        let items: Vec<String> = doc
            .open
            .iter()
            .take(10)
            .cloned()
            .chain((doc.open.len() > 10).then(|| format!("and {} more", doc.open.len() - 10)))
            .collect();
        let line = 19.0;
        let h = 36.0 + items.len() as f64 * line;
        if draw_it {
            let r = rect(x, y, w, h);
            ns(WARN_TINT).setFill();
            rounded(r, 8.0).fill();
            draw::text(
                &format!("Still open ({}). Blank is not yes.", doc.open.len()),
                rect(x + 14.0, y + 10.0, w - 28.0, 18.0),
                st(13.0, Weight::Bold, theme::INK),
            );
            for (i, it) in items.iter().enumerate() {
                let iy = y + 32.0 + i as f64 * line;
                draw::text(
                    "•",
                    rect(x + 16.0, iy, 10.0, 16.0),
                    st(13.0, Weight::Regular, theme::INK),
                );
                draw::text(
                    it,
                    rect(x + 30.0, iy, w - 44.0, 16.0),
                    st(13.0, Weight::Regular, theme::INK),
                );
            }
        }
        y += h;
    }
    state.page_hits = hits;
    y + 80.0
}

// ---------------------------------------------------------------------------
// Partner

/// Paint the design partner's cards. Returns the height used.
pub fn partner(state: &mut GuideState, bounds: NSRect, draw_it: bool) -> f64 {
    let w = bounds.size.width;
    let mut hits = std::mem::take(&mut state.partner_hits);
    hits.clear();
    if draw_it {
        fill_rect(bounds, PANEL);
        hairline(
            p(0.5, bounds.origin.y),
            p(0.5, bounds.origin.y + bounds.size.height),
            theme::HAIRLINE,
        );
    }
    let x = 14.0;
    let mut y = 12.0;
    if draw_it {
        draw::text(
            "Design partner",
            rect(x, y, w - 28.0, 18.0),
            st(13.5, Weight::Bold, theme::INK),
        );
    }
    y += 19.0;
    let sub = if state.design.is_none() {
        "Starts when you pick a scope".to_string()
    } else {
        let n = state.open_checks();
        format!(
            "{n} check{} open · {}",
            if n == 1 { "" } else { "s" },
            match &state.provider {
                Some(p) => format!("drafts with {p}"),
                None => "rule-based until a model drafts with you".to_string(),
            }
        )
    };
    if draw_it {
        draw::text(
            &sub,
            rect(x, y, w - 28.0, 16.0),
            st(11.5, Weight::Regular, theme::INK2),
        );
    }
    y += 22.0;
    if draw_it {
        hairline(p(0.0, y), p(w, y), theme::HAIRLINE);
    }
    y += 10.0;
    let cx = 12.0;
    let cw = w - 24.0;
    let inner = cw - 24.0;
    // Work under way, then a draft waiting for review.
    if let Some(b) = state.busy.clone() {
        let bs = st(12.5, Weight::Medium, theme::INK2).wrapped();
        let h = draw::measure(&b, inner, bs).height + 20.0;
        if draw_it {
            let path = rounded(rect(cx, y, cw, h), 8.0);
            ns(PAPER).setFill();
            path.fill();
            ns(theme::HAIRLINE).setStroke();
            path.stroke();
            draw::text(&b, rect(cx + 12.0, y + 10.0, inner, h - 10.0), bs);
        }
        y += h + 10.0;
    }
    if let Some((sec, text)) = state.proposal.clone() {
        let title = state
            .section(&sec)
            .map(|s| match s.number {
                Some(n) => format!("§{n} {}", s.title),
                None => s.title.clone(),
            })
            .unwrap_or_default();
        let ts = st(12.5, Weight::Regular, theme::INK).wrapped();
        let th = draw::measure(&text, inner, ts).height;
        let acts = vec![
            ("Keep".to_string(), Hit::KeepDraft),
            ("Discard".to_string(), Hit::DiscardDraft),
        ];
        let h = 10.0 + 16.0 + 6.0 + th + 10.0 + 24.0 + 12.0;
        let r = rect(cx, y, cw, h);
        if draw_it {
            let path = rounded(r, 8.0);
            ns(PAPER).setFill();
            path.fill();
            ns(theme::tint(theme::ACCENT, 0.55)).setStroke();
            path.setLineWidth(1.0);
            path.stroke();
            draw::text(
                &format!("Drafted for {title}"),
                rect(cx + 12.0, y + 10.0, inner, 14.0),
                st(11.0, Weight::Semibold, theme::ACCENT),
            );
            draw::text(&text, rect(cx + 12.0, y + 32.0, inner, th + 2.0), ts);
        }
        buttons(
            &acts,
            cx + 12.0,
            y + 32.0 + th + 10.0,
            cx + 12.0 + inner,
            draw_it,
            &mut hits,
        );
        y += h + 10.0;
    }
    // The selected element first.
    if let Some(c) = state.selected.clone() {
        let lines = [
            format!("{} · {}", c.type_label, c.status.as_str()),
            match &c.owner {
                Some(o) => format!("Owner: {o}"),
                None => "No owner yet".into(),
            },
        ];
        let doc_st = st(12.5, Weight::Regular, theme::INK2).wrapped();
        let mut body = c.documentation.clone();
        if let Some(e) = &c.evidence {
            if !body.is_empty() {
                body.push('\n');
            }
            body.push_str(&format!("Evidence: {e}"));
        }
        // What it is linked to, in any scope: the model is one.
        for (i, (verb, other)) in c.links.iter().take(8).enumerate() {
            if !body.is_empty() || i > 0 {
                body.push('\n');
            }
            body.push_str(&format!("→ {verb} {other}"));
        }
        if c.links.len() > 8 {
            body.push_str(&format!("\n…and {} more", c.links.len() - 8));
        }
        let bh = if body.is_empty() {
            0.0
        } else {
            draw::measure(&body, inner, doc_st).height + 6.0
        };
        let mut acts: Vec<(String, Hit)> = vec![];
        if c.status != Status::Confirmed {
            acts.push((
                "Confirm".into(),
                Hit::SetStatus(c.id.clone(), Status::Confirmed),
            ));
        }
        if c.status != Status::Proposed {
            acts.push((
                "Mark proposed".into(),
                Hit::SetStatus(c.id.clone(), Status::Proposed),
            ));
        }
        if c.status != Status::Placeholder {
            acts.push((
                "Placeholder".into(),
                Hit::SetStatus(c.id.clone(), Status::Placeholder),
            ));
        }
        if c.work {
            match &c.hld {
                Some(_) => acts.push(("Open its HLD ↗".into(), Hit::OpenHld(c.id.clone()))),
                None => acts.push(("Start an HLD".into(), Hit::StartHld(c.id.clone()))),
            }
        }
        acts.push(("Relate to…".into(), Hit::Relate(c.id.clone())));
        acts.push(("Show in model".into(), Hit::ShowInModel(c.id.clone())));
        let mut scratch = Hits::new();
        let ah = buttons(&acts, 0.0, 0.0, inner, false, &mut scratch);
        let ns_ = st(13.0, Weight::Semibold, theme::INK).wrapped();
        let nh = draw::measure(&c.name, inner - 20.0, ns_).height;
        let h = 10.0 + 16.0 + nh + 4.0 + 34.0 + bh + ah + 22.0;
        let r = rect(cx, y, cw, h);
        if draw_it {
            let path = rounded(r, 8.0);
            ns(PAPER).setFill();
            path.fill();
            ns(theme::tint(theme::ACCENT, 0.55)).setStroke();
            path.setLineWidth(1.0);
            path.stroke();
            draw::text(
                "Selected",
                rect(cx + 12.0, y + 10.0, 100.0, 14.0),
                st(11.0, Weight::Semibold, theme::ACCENT),
            );
            draw::text(
                "×",
                rect(cx + cw - 22.0, y + 6.0, 14.0, 16.0),
                st(14.0, Weight::Regular, theme::INK3),
            );
            draw::text(
                &c.name,
                rect(cx + 12.0, y + 26.0, inner - 20.0, nh + 2.0),
                ns_,
            );
            for (i, l) in lines.iter().enumerate() {
                draw::text(
                    l,
                    rect(cx + 12.0, y + 30.0 + nh + i as f64 * 17.0, inner, 16.0),
                    st(12.0, Weight::Regular, theme::INK2),
                );
            }
            if !body.is_empty() {
                draw::text(&body, rect(cx + 12.0, y + 66.0 + nh, inner, bh), doc_st);
            }
        }
        hits.push((rect(cx + cw - 26.0, y + 4.0, 22.0, 22.0), Hit::Deselect));
        buttons(
            &acts,
            cx + 12.0,
            y + 70.0 + nh + bh,
            cx + 12.0 + inner,
            draw_it,
            &mut hits,
        );
        y += h + 10.0;
    }
    let cards = state.cards.clone();
    if cards.is_empty() && state.design.is_some() && draw_it {
        draw::text(
            "Nothing open. Every check passes.",
            rect(cx, y + 4.0, cw, 16.0),
            st(12.5, Weight::Regular, theme::INK2),
        );
        y += 24.0;
    }
    if state.design.is_none() && draw_it {
        draw::text(
            "Pick a scope and say what you are designing. I keep watch as you write: gaps, owners, the guard rule.",
            rect(cx, y + 4.0, cw, 60.0),
            st(12.5, Weight::Regular, theme::INK2).wrapped(),
        );
        y += 60.0;
    }
    for (ci, card) in cards.iter().enumerate() {
        let title_st = st(13.0, Weight::Semibold, theme::INK).wrapped();
        let body_st = st(12.5, Weight::Regular, theme::INK2).wrapped();
        let th = draw::measure(&card.title, inner, title_st).height;
        let bh = if card.body.is_empty() {
            0.0
        } else {
            draw::measure(&card.body, inner, body_st).height + 4.0
        };
        let acts: Vec<(String, Hit)> = card
            .actions
            .iter()
            .enumerate()
            .map(|(ai, a)| (a.label.clone(), Hit::Action(ci, ai)))
            .collect();
        let mut scratch = Hits::new();
        let ah = buttons(&acts, 0.0, 0.0, inner, false, &mut scratch);
        let h = 10.0 + 18.0 + th + bh + if ah > 0.0 { ah + 10.0 } else { 0.0 } + 10.0;
        if draw_it {
            let r = rect(cx, y, cw, h);
            let path = rounded(r, 8.0);
            ns(PAPER).setFill();
            path.fill();
            ns(theme::HAIRLINE).setStroke();
            path.setLineWidth(1.0);
            path.stroke();
            let kind_colour = match card.kind {
                CardKind::Owner | CardKind::Depends => theme::ACCENT,
                _ => WARN,
            };
            draw::text(
                card.kind.label(),
                rect(cx + 12.0, y + 10.0, 100.0, 14.0),
                st(11.0, Weight::Semibold, kind_colour),
            );
            if let Some(sec) = card.section.as_ref().and_then(|s| state.section(s)) {
                let label = format!("§{} {}", sec.number.unwrap_or_default(), sec.title);
                let ls = st(11.0, Weight::Regular, theme::INK3).aligned(NSTextAlignment::Right);
                draw::text(&label, rect(cx + 100.0, y + 10.0, cw - 112.0, 14.0), ls);
            }
            draw::text(
                &card.title,
                rect(cx + 12.0, y + 28.0, inner, th + 2.0),
                title_st,
            );
            if !card.body.is_empty() {
                draw::text(
                    &card.body,
                    rect(cx + 12.0, y + 30.0 + th, inner, bh),
                    body_st,
                );
            }
        }
        if let Some(sec) = &card.section {
            hits.push((
                rect(cx + 100.0, y + 6.0, cw - 108.0, 20.0),
                Hit::Section(sec.clone()),
            ));
        }
        buttons(
            &acts,
            cx + 12.0,
            y + 30.0 + th + bh + 6.0,
            cx + 12.0 + inner,
            draw_it,
            &mut hits,
        );
        y += h + 10.0;
    }
    state.partner_hits = hits;
    y + 10.0
}

/// The fix behind a partner action.
pub fn action_fix(state: &GuideState, card: usize, action: usize) -> Option<Fix> {
    state
        .cards
        .get(card)?
        .actions
        .get(action)
        .map(|a| a.fix.clone())
}

/// The label above the ask box.
pub fn ask_label(state: &GuideState) -> String {
    match state.current.as_ref().and_then(|c| state.section(c)) {
        Some(s) => format!(
            "Tell Motif what to add to §{} {}",
            s.number.unwrap_or_default(),
            s.title
        ),
        None => "Tell Motif what to change".into(),
    }
}

pub fn ask_box(state: &GuideState, bounds: NSRect) {
    fill_rect(bounds, PANEL);
    hairline(p(0.0, 0.5), p(bounds.size.width, 0.5), theme::HAIRLINE);
    hairline(p(0.5, 0.0), p(0.5, bounds.size.height), theme::HAIRLINE);
    draw::text(
        &ask_label(state),
        rect(14.0, 10.0, bounds.size.width - 28.0, 16.0),
        st(11.5, Weight::Medium, theme::INK2),
    );
    draw::text(
        "Drafts typed elements onto that section for you to review, using the model in Settings.",
        rect(14.0, 66.0, bounds.size.width - 28.0, 30.0),
        st(10.5, Weight::Regular, theme::INK3).wrapped(),
    );
}

// ---------------------------------------------------------------------------
// Gallery

const CARD_H: f64 = 54.0;

/// Under the build button: which scopes build together, or how to choose
/// more. Returns the y below it.
fn together(chosen: &[String], x: f64, y: f64, w: f64, draw_it: bool) -> f64 {
    let text = if chosen.len() > 1 {
        let names: Vec<String> = chosen
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let lead = if i == 0 { " (leads)" } else { "" };
                format!("{}. {name}{lead}", i + 1)
            })
            .collect();
        format!(
            "Builds together on one model, sharing its elements: {}. Each scope keeps its own answers; click a card to tick what is true for it.",
            names.join("  ")
        )
    } else {
        "Tick the box on other ready cards to build several scopes together, such as a strategy beside the design.".to_string()
    };
    let s = st(11.5, Weight::Regular, theme::INK2).wrapped();
    let h = draw::measure(&text, w, s).height;
    if draw_it {
        draw::text(&text, rect(x, y - 6.0, w, h + 2.0), s);
    }
    y + h + 6.0
}

/// Where a gallery card's choose box sits: top right.
fn choose_box(card: NSRect) -> NSRect {
    rect(
        card.origin.x + card.size.width - 26.0,
        card.origin.y + 8.0,
        16.0,
        16.0,
    )
}

/// Paint the scope gallery. Returns the height used.
/// The packs browser: every pack in columns by kind, and the picked one
/// as written.
fn packs_page(state: &mut GuideState, bounds: NSRect, draw_it: bool) -> f64 {
    use motif_guide::library::{library, Kind};
    let mut hits = Hits::new();
    // The gallery's text fields have no place here.
    state.gallery.door = None;
    state.gallery.fields = None;
    let w = bounds.size.width;
    if draw_it {
        fill_rect(bounds, theme::WINDOW);
    }
    let x = 40.0;
    let mut y = 28.0;
    if draw_it {
        draw::text(
            "Packs",
            rect(x, y, w - 80.0, 30.0),
            st(24.0, Weight::Bold, theme::INK),
        );
    }
    let done = rect(w - 40.0 - button_w("Done"), 30.0, button_w("Done"), 24.0);
    button("Done", done, false, draw_it);
    hits.push((done, Hit::ClosePacks));
    y += 36.0;
    let intro = "Everything Motif knows comes from packs: scopes, the method guidance behind them, languages and frameworks, techniques, and translations between languages. Each is data, versioned and reviewed like code, and you can change it. Dashed packs are still to write.";
    let is = st(13.0, Weight::Regular, theme::INK2).wrapped();
    let iw = (w - 80.0).min(820.0);
    let ih = draw::measure(intro, iw, is).height;
    if draw_it {
        draw::text(intro, rect(x, y, iw, ih + 2.0), is);
    }
    y += ih + 20.0;
    let lib = library(&state.gallery.catalogue);
    let pick = state
        .packs
        .as_ref()
        .map(|p| p.pick.clone())
        .filter(|k| lib.iter().any(|e| &e.key == k))
        .unwrap_or_else(|| "method/hld".into());
    let detail_w = ((w - 80.0) * 0.32).clamp(300.0, 420.0);
    let cols_w = w - 80.0 - detail_w - 20.0;
    let gap = 12.0;
    let cw = (cols_w - gap * 4.0) / 5.0;
    let mut bottom = y;
    let ns_ = st(13.0, Weight::Medium, theme::INK).wrapped();
    for (i, k) in Kind::ALL.iter().enumerate() {
        let cx = x + i as f64 * (cw + gap);
        let hs = st(12.0, Weight::Semibold, theme::INK2).wrapped();
        let hh = draw::measure(k.title(), cw, hs).height;
        if draw_it {
            draw::text(k.title(), rect(cx, y, cw, hh + 2.0), hs);
        }
        let mut cy = y + 36.0;
        for e in lib.iter().filter(|e| e.kind == *k) {
            let nh = draw::measure(&e.name, cw - 20.0, ns_).height;
            let h = nh + 30.0;
            let r = rect(cx, cy, cw, h);
            if draw_it {
                let path = rounded(r, 8.0);
                ns(PAPER).setFill();
                path.fill();
                let on = e.key == pick;
                ns(if on { theme::ACCENT } else { theme::HAIRLINE }).setStroke();
                path.setLineWidth(if on { 2.0 } else { 1.0 });
                if e.to_write && !on {
                    let dash = [4.0, 3.0];
                    unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
                }
                path.stroke();
                draw::text(
                    &e.name,
                    rect(cx + 10.0, cy + 8.0, cw - 20.0, nh + 2.0),
                    Style {
                        colour: if e.to_write { theme::INK2 } else { theme::INK },
                        ..ns_
                    },
                );
                draw::text(
                    &e.note,
                    rect(cx + 10.0, cy + nh + 10.0, cw - 20.0, 14.0),
                    st(11.0, Weight::Regular, theme::INK3),
                );
            }
            hits.push((r, Hit::PackItem(e.key.clone())));
            cy += h + 8.0;
        }
        bottom = bottom.max(cy);
    }
    // The picked pack, as written.
    let dx = x + cols_w + 20.0;
    if let Some(e) = lib.iter().find(|e| e.key == pick) {
        let pad = 16.0;
        let inner = detail_w - 2.0 * pad;
        let mono = st(11.0, Weight::Regular, theme::INK).monospaced().wrapped();
        let body = if e.to_write {
            st(12.5, Weight::Regular, theme::INK2).wrapped()
        } else {
            mono
        };
        let sh = draw::measure(&e.source, inner - 20.0, body).height;
        let suggest = if e.to_write {
            "Write this pack"
        } else {
            "Suggest a change"
        };
        let foot = "Opens a merge request on the pack in Git; its owners review it.";
        let fs = st(11.5, Weight::Regular, theme::INK3).wrapped();
        let fh = draw::measure(foot, inner, fs).height;
        let total = pad + 20.0 + 20.0 + sh + 24.0 + 12.0 + 26.0 + 8.0 + fh + pad;
        if draw_it {
            let r = rect(dx, y, detail_w, total);
            let path = rounded(r, 10.0);
            ns(PAPER).setFill();
            path.fill();
            ns(theme::HAIRLINE).setStroke();
            path.setLineWidth(1.0);
            path.stroke();
            let mut dy = y + pad;
            draw::text(
                &e.name,
                rect(dx + pad, dy, inner, 18.0),
                st(14.0, Weight::Bold, theme::INK),
            );
            dy += 20.0;
            draw::text(
                &e.note,
                rect(dx + pad, dy, inner, 16.0),
                st(11.5, Weight::Regular, theme::INK3),
            );
            dy += 20.0;
            let src = rect(dx + pad, dy, inner, sh + 24.0);
            if !e.to_write {
                ns(Colour(0xF6, 0xF6, 0xF8)).setFill();
                rounded(src, 6.0).fill();
            }
            draw::text(
                &e.source,
                rect(dx + pad + 10.0, dy + 12.0, inner - 20.0, sh + 2.0),
                body,
            );
            dy += sh + 24.0 + 12.0;
            let br = rect(dx + pad, dy, button_w(suggest), 24.0);
            button(suggest, br, true, true);
            dy += 32.0;
            draw::text(foot, rect(dx + pad, dy, inner, fh + 2.0), fs);
        }
        bottom = bottom.max(y + total);
    }
    let packs = state.packs.get_or_insert_with(Packs::default);
    packs.pick = pick;
    state.gallery_hits = hits;
    bottom + 40.0
}

/// The design set: the system and its parts, the disciplines, and every
/// document the method owes, each in the set, struck out with its reason,
/// owed and not started, or not owed and why. TARS §5.6 on one page.
fn set_page(state: &mut GuideState, bounds: NSRect, draw_it: bool) -> f64 {
    use motif_guide::set::State;
    let mut hits = Hits::new();
    state.gallery.door = None;
    state.gallery.fields = None;
    let w = bounds.size.width;
    if draw_it {
        fill_rect(bounds, theme::WINDOW);
    }
    let Some(d) = state.design.clone() else {
        state.gallery_hits = hits;
        return 200.0;
    };
    let set = &d.set;
    let x = 40.0;
    let mut y = 28.0;
    if draw_it {
        draw::text(
            "Design set",
            rect(x, y, w - 80.0, 30.0),
            st(24.0, Weight::Bold, theme::INK),
        );
    }
    let done = rect(w - 40.0 - button_w("Done"), 30.0, button_w("Done"), 24.0);
    button("Done", done, false, draw_it);
    hits.push((done, Hit::CloseSet));
    y += 36.0;
    let intro = format!(
        "One design, many outputs. As in TARS, the depth ({}) and the disciplines decide which documents this design owes. Each output is written from the same model: model a thing once and every output that needs it shows it. An output can cover the whole system or one part of it.",
        d.depth
    );
    let is = st(13.0, Weight::Regular, theme::INK2).wrapped();
    let iw = (w - 80.0).min(860.0);
    let ih = draw::measure(&intro, iw, is).height;
    if draw_it {
        draw::text(&intro, rect(x, y, iw, ih + 2.0), is);
    }
    y += ih + 22.0;
    let top = y;
    let left_w = ((w - 80.0) * 0.38).clamp(300.0, 430.0);
    let right_x = x + left_w + 24.0;
    let right_w = w - 40.0 - right_x;
    let card = |r: NSRect| {
        if draw_it {
            let path = rounded(r, 10.0);
            ns(PAPER).setFill();
            path.fill();
            ns(theme::HAIRLINE).setStroke();
            path.setLineWidth(1.0);
            path.stroke();
        }
    };
    let head = |t: &str, x: f64, y: f64| {
        if draw_it {
            draw::text(
                t,
                rect(x, y, 400.0, 16.0),
                st(12.0, Weight::Semibold, theme::INK2),
            );
        }
    };
    let has_output = |pack: &str, part: &ObjectId| {
        set.rows.iter().any(|r| {
            r.pack == pack
                && r.output
                    .as_ref()
                    .is_some_and(|o| o.part.as_ref() == Some(part) && !o.is_struck())
        })
    };

    // Left: the system and its parts.
    let pad = 14.0;
    let mut ly = top;
    head("The system", x, ly);
    ly += 22.0;
    let inner = left_w - 2.0 * pad;
    let caption = "Parts are what the system is composed of. A part can have its own Low-Level Design; it reads only what belongs to that part.";
    let caption_s = st(11.0, Weight::Regular, theme::INK3).wrapped();
    let caption_h = draw::measure(caption, inner, caption_s).height;
    let rows_h = match &set.system {
        Some((_, _, parts)) => pad + 28.0 + parts.len() as f64 * 28.0 + caption_h + pad + 4.0,
        None => 60.0 + set.candidates.len() as f64 * 30.0,
    };
    card(rect(x, ly, left_w, rows_h));
    let mut cy = ly + pad;
    match &set.system {
        Some((_, name, parts)) => {
            if draw_it {
                draw::text(
                    name,
                    rect(x + pad, cy, inner, 18.0),
                    st(14.0, Weight::Bold, theme::INK),
                );
            }
            cy += 28.0;
            for (depth, id, pname) in parts {
                let ix = x + pad + (*depth as f64 - 1.0) * 18.0;
                if draw_it {
                    hairline(
                        p(ix - 8.0, cy + 9.0),
                        p(ix - 2.0, cy + 9.0),
                        theme::HAIRLINE,
                    );
                    draw::text(
                        pname,
                        rect(ix + 2.0, cy + 2.0, inner - 120.0, 16.0),
                        st(12.5, Weight::Regular, theme::INK),
                    );
                }
                let (label, on) = if has_output("lld", id) {
                    ("LLD", true)
                } else {
                    ("+ LLD", false)
                };
                let bw = button_w(label);
                let r = rect(x + left_w - pad - bw, cy - 2.0, bw, 22.0);
                if on {
                    if draw_it {
                        let path = rounded(r, 6.0);
                        ns(theme::ACCENT).setFill();
                        path.fill();
                        draw::text(
                            label,
                            rect(r.origin.x, cy + 1.0, bw, 16.0),
                            Style {
                                colour: theme::WHITE,
                                ..st(11.5, Weight::Medium, theme::WHITE)
                            }
                            .aligned(NSTextAlignment::Center),
                        );
                    }
                } else {
                    button(label, r, false, draw_it);
                    hits.push((r, Hit::AddOutput("lld".into(), Some(id.clone()))));
                }
                cy += 28.0;
            }
            if draw_it {
                draw::text(
                    caption,
                    rect(x + pad, cy + 4.0, inner, caption_h + 2.0),
                    caption_s,
                );
            }
        }
        None => {
            if draw_it {
                draw::text(
                    "No system named yet. Name the element the design is about; its parts come from composition.",
                    rect(x + pad, cy, inner, 34.0),
                    st(12.0, Weight::Regular, theme::INK2).wrapped(),
                );
            }
            cy += 40.0;
            for (id, name) in &set.candidates {
                let label = format!("Use {name}");
                let r = rect(x + pad, cy, button_w(&label).min(inner), 24.0);
                button(&label, r, false, draw_it);
                hits.push((r, Hit::SetSystem(id.clone())));
                cy += 30.0;
            }
        }
    }
    ly += rows_h + 20.0;

    // Left: the disciplines.
    head(
        if set.chosen {
            "Disciplines"
        } else {
            "Disciplines (suggested by your answers)"
        },
        x,
        ly,
    );
    ly += 22.0;
    let mods = motif_guide::set::data().modules.clone();
    let mh = 26.0;
    let col_w = (left_w - 2.0 * pad - 8.0) / 2.0;
    let mrows = mods.len().div_ceil(2);
    let box_h = pad * 2.0 + mrows as f64 * (mh + 6.0);
    card(rect(x, ly, left_w, box_h));
    for (i, m) in mods.iter().enumerate() {
        let (col, row) = (i % 2, i / 2);
        let r = rect(
            x + pad + col as f64 * (col_w + 8.0),
            ly + pad + row as f64 * (mh + 6.0),
            col_w,
            mh,
        );
        let on = set.modules.contains(&m.id);
        if draw_it {
            let path = rounded(r, 6.0);
            ns(if on { theme::ACCENT } else { theme::WHITE }).setFill();
            path.fill();
            if !on {
                ns(theme::HAIRLINE).setStroke();
                path.setLineWidth(1.0);
                path.stroke();
            }
            draw::text(
                &format!("{} {}", m.id, m.name),
                rect(r.origin.x + 8.0, r.origin.y + 5.0, col_w - 12.0, 16.0),
                st(
                    11.5,
                    if on { Weight::Medium } else { Weight::Regular },
                    if on { theme::WHITE } else { theme::INK },
                ),
            );
        }
        if !m.always {
            hits.push((r, Hit::Module(m.id.clone())));
        }
    }
    ly += box_h;

    // Right: the documents.
    head("Documents", right_x, top);
    let mut ry = top + 22.0;
    let rw = right_w;
    let pr = |key: &str| set.progress.iter().find(|(k, _)| k == key).map(|(_, p)| *p);
    for r in &set.rows {
        let not_owed = matches!(r.state, State::NotOwed(_));
        let struck = matches!(r.state, State::Struck(_));
        let h = if not_owed { 44.0 } else { 62.0 };
        let rr = rect(right_x, ry, rw, h);
        if draw_it {
            let path = rounded(rr, 10.0);
            ns(if not_owed { theme::WINDOW } else { PAPER }).setFill();
            path.fill();
            ns(theme::HAIRLINE).setStroke();
            path.setLineWidth(1.0);
            if matches!(r.state, State::Owed) {
                let dash = [4.0, 3.0];
                unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
            }
            path.stroke();
            // The method's letter, or the pack's short name.
            let badge = r
                .letter
                .clone()
                .unwrap_or_else(|| r.short.chars().take(1).collect());
            let br = rect(right_x + 12.0, ry + 11.0, 22.0, 22.0);
            let bp = rounded(br, 11.0);
            ns(match r.state {
                State::Working => theme::ACCENT,
                _ => theme::HAIRLINE,
            })
            .setFill();
            bp.fill();
            draw::text(
                &badge,
                rect(br.origin.x, br.origin.y + 3.0, 22.0, 16.0),
                st(
                    11.5,
                    Weight::Bold,
                    if matches!(r.state, State::Working) {
                        theme::WHITE
                    } else {
                        theme::INK2
                    },
                )
                .aligned(NSTextAlignment::Center),
            );
            let name = match &r.part {
                Some(pn) => format!("{} for {pn}", r.name),
                None => r.name.clone(),
            };
            let ns_ = st(
                13.5,
                Weight::Semibold,
                if not_owed || struck {
                    theme::INK3
                } else {
                    theme::INK
                },
            );
            let nw = draw::width_of(&name, ns_);
            draw::text(&name, rect(right_x + 44.0, ry + 9.0, rw - 300.0, 18.0), ns_);
            if struck {
                hairline(
                    p(right_x + 44.0, ry + 18.5),
                    p(right_x + 44.0 + nw.min(rw - 300.0), ry + 18.5),
                    theme::INK3,
                );
            }
            draw::text(
                &r.levels,
                rect(
                    right_x + 44.0 + nw.min(rw - 300.0) + 10.0,
                    ry + 11.0,
                    160.0,
                    16.0,
                ),
                st(11.0, Weight::Regular, theme::INK3),
            );
            let line = match &r.state {
                State::Working => match r.output.as_ref().and_then(|o| pr(&o.key)) {
                    Some((done, all)) => {
                        format!("In the set · {} · {done} of {all} confirmed", r.why)
                    }
                    None => format!("In the set · {}", r.why),
                },
                State::Struck(why) => format!("Struck out: {why}"),
                State::Owed if r.workable => format!("Owed: {}. Not started.", r.why),
                State::Owed => format!("Owed: {}. Its pack is still to write.", r.why),
                State::NotOwed(why) => format!("Not owed: {why}"),
            };
            draw::text(
                &line,
                rect(
                    right_x + 44.0,
                    ry + if not_owed { 25.0 } else { 30.0 },
                    rw - 250.0,
                    30.0,
                ),
                st(11.5, Weight::Regular, theme::INK2).wrapped(),
            );
        }
        // Buttons at the right.
        let mut bx = right_x + rw - 12.0;
        let by = ry + (h - 24.0) / 2.0;
        let mut push = |label: &str, primary: bool, hit: Hit, hits: &mut Hits| {
            let bw = button_w(label);
            bx -= bw;
            let br = rect(bx, by, bw, 24.0);
            button(label, br, primary, draw_it);
            hits.push((br, hit));
            bx -= 8.0;
        };
        let part = r.output.as_ref().and_then(|o| o.part.clone());
        match &r.state {
            State::Working => {
                if let Some(o) = &r.output {
                    if r.output.as_ref().map(|o| o.key.as_str())
                        != d.scopes.first().map(|(k, _)| k.as_str())
                    {
                        push(
                            "Strike out",
                            false,
                            Hit::StrikeOutput(o.key.clone()),
                            &mut hits,
                        );
                    }
                    push(
                        "Open",
                        o.key != d.active,
                        Hit::ScopeTab(o.key.clone()),
                        &mut hits,
                    );
                }
            }
            State::Struck(_) if r.workable => {
                push(
                    "Put back",
                    false,
                    Hit::AddOutput(r.pack.clone(), part),
                    &mut hits,
                );
            }
            State::Owed if r.workable => {
                push(
                    "Start",
                    true,
                    Hit::AddOutput(r.pack.clone(), None),
                    &mut hits,
                );
            }
            State::NotOwed(_) if r.workable => {
                push(
                    "Add anyway",
                    false,
                    Hit::AddOutput(r.pack.clone(), None),
                    &mut hits,
                );
            }
            _ => {}
        }
        ry += h + 8.0;
    }
    // The tailoring statement for the set.
    let lines = motif_guide::set::tailoring(&set.rows);
    if !lines.is_empty() {
        ry += 12.0;
        head("Tailoring statement", right_x, ry);
        ry += 22.0;
        let text = lines.join("\n");
        let ts = st(12.0, Weight::Regular, theme::INK2).wrapped();
        let th = draw::measure(&text, rw - 28.0, ts).height;
        card(rect(right_x, ry, rw, th + 24.0));
        if draw_it {
            draw::text(
                &text,
                rect(right_x + 14.0, ry + 12.0, rw - 28.0, th + 2.0),
                ts,
            );
        }
        ry += th + 24.0;
    }
    state.gallery_hits = hits;
    ly.max(ry) + 40.0
}

pub fn gallery(state: &mut GuideState, bounds: NSRect, draw_it: bool) -> f64 {
    if state.set_open {
        return set_page(state, bounds, draw_it);
    }
    if state.packs.is_some() {
        return packs_page(state, bounds, draw_it);
    }
    let mut hits = std::mem::take(&mut state.gallery_hits);
    hits.clear();
    let w = bounds.size.width;
    if draw_it {
        fill_rect(bounds, theme::WINDOW);
    }
    let x = 40.0;
    let mut y = 28.0;
    let adding = state.gallery.adding && state.design.is_some();
    if draw_it {
        draw::text(
            if adding {
                "Add a scope to this design"
            } else {
                "What are you designing?"
            },
            rect(x, y, w - 80.0, 30.0),
            st(24.0, Weight::Bold, theme::INK),
        );
    }
    y += 36.0;
    let intro = if adding {
        "The new scope shares this model: the elements you already have can sit in its sections too, so a goal in the strategy is the same goal in the design. Pick a scope and tick what is true."
    } else {
        "Pick a scope, say what it is for, and tick what is true. Motif works out the depth and the sections you owe. Scopes, methods and languages all come from packs, so this list grows."
    };
    let is = st(13.0, Weight::Regular, theme::INK2).wrapped();
    let left_w = ((w - 80.0) * 0.53).min(640.0);
    let ih = draw::measure(intro, left_w, is).height;
    if draw_it {
        draw::text(intro, rect(x, y, left_w, ih + 2.0), is);
    }
    if state.design.is_some() {
        let label = "Back to the design";
        let r = rect(w - 40.0 - button_w(label), 30.0, button_w(label), 24.0);
        button(label, r, false, draw_it);
        hits.push((r, Hit::CloseGallery));
    }
    y += ih + 16.0;
    // The front door: say it in your own words.
    {
        let fw = left_w - 110.0;
        let field = rect(x, y, fw, 28.0);
        state.gallery.door = Some(field);
        let br = rect(x + fw + 10.0, y + 2.0, 100.0, 24.0);
        button("Suggest", br, true, draw_it);
        hits.push((br, Hit::Suggest));
        y += 34.0;
        let note = state.gallery.note.clone().unwrap_or_else(|| {
            match &state.provider {
                Some(p) => format!("Describe it in a sentence or two and {p} picks the scope and what to tick. You can change both."),
                None => "Describe it in a sentence or two and Motif picks the scope and what to tick from your words. Choose a model in Settings for a closer reading.".into(),
            }
        });
        let ns_ = st(12.0, Weight::Regular, theme::INK2).wrapped();
        let nh = draw::measure(&note, left_w, ns_).height;
        if draw_it {
            let shown = if state.gallery.note.is_some() {
                st(12.0, Weight::Medium, theme::ACCENT).wrapped()
            } else {
                ns_
            };
            draw::text(&note, rect(x, y, left_w, nh + 2.0), shown);
        }
        y += nh + 18.0;
    }
    let in_design: Vec<String> = state
        .design
        .as_ref()
        .map(|d| d.scopes.iter().map(|(id, _)| id.clone()).collect())
        .unwrap_or_default();
    let g = &state.gallery;
    let col_gap = 10.0;
    let card_w = (left_w - col_gap) / 2.0;
    let mut gy = y;
    for fam in &g.catalogue.families {
        if draw_it {
            let fs = st(12.5, Weight::Semibold, theme::INK);
            draw::text(&fam.name, rect(x, gy, left_w, 16.0), fs);
            if !fam.source.is_empty() {
                let fw = draw::width_of(&fam.name, fs);
                draw::text(
                    &fam.source,
                    rect(x + fw + 8.0, gy + 1.0, left_w - fw, 14.0),
                    st(11.0, Weight::Regular, theme::INK3),
                );
            }
        }
        gy += 22.0;
        for (i, card) in g.catalogue.family(&fam.id).enumerate() {
            let (col, row) = (i % 2, i / 2);
            let r = rect(
                x + col as f64 * (card_w + col_gap),
                gy + row as f64 * (CARD_H + 8.0),
                card_w,
                CARD_H,
            );
            if draw_it {
                let path = rounded(r, 9.0);
                ns(PAPER).setFill();
                path.fill();
                let chosen = g.chosen.contains(&card.id);
                let shown = card.id == g.pick;
                ns(if chosen {
                    theme::ACCENT
                } else if shown {
                    theme::INK3
                } else {
                    theme::HAIRLINE
                })
                .setStroke();
                path.setLineWidth(if chosen || shown { 2.0 } else { 1.0 });
                path.stroke();
                let works = g.packs.iter().any(|p| p.id == card.id);
                if works {
                    // The box that takes the scope into the build.
                    let b = choose_box(r);
                    let bp = rounded(b, 4.0);
                    ns(if chosen { theme::ACCENT } else { theme::WHITE }).setFill();
                    bp.fill();
                    ns(if chosen { theme::ACCENT } else { theme::INK3 }).setStroke();
                    bp.setLineWidth(1.0);
                    bp.stroke();
                    if chosen {
                        let n = g.chosen.iter().position(|c| *c == card.id).unwrap_or(0);
                        let mark = if g.chosen.len() > 1 {
                            (n + 1).to_string()
                        } else {
                            "✓".to_string()
                        };
                        draw::text(
                            &mark,
                            rect(b.origin.x, b.origin.y + 1.0, b.size.width, 14.0),
                            st(10.5, Weight::Bold, theme::WHITE).aligned(NSTextAlignment::Center),
                        );
                    }
                }
                let eyebrow = if in_design.contains(&card.id) {
                    format!("{} · in this design", card.eyebrow)
                } else if works {
                    format!("{} · ready", card.eyebrow)
                } else {
                    card.eyebrow.clone()
                };
                draw::text(
                    &eyebrow,
                    rect(r.origin.x + 12.0, r.origin.y + 9.0, card_w - 46.0, 14.0),
                    st(
                        11.0,
                        Weight::Regular,
                        if works { theme::ACCENT } else { theme::INK3 },
                    ),
                );
                draw::text(
                    &card.name,
                    rect(r.origin.x + 12.0, r.origin.y + 26.0, card_w - 24.0, 18.0),
                    st(13.5, Weight::Semibold, theme::INK),
                );
            }
            hits.push((r, Hit::Pick(card.id.clone())));
            if g.packs.iter().any(|p| p.id == card.id) {
                // A wider target than the box itself.
                let b = choose_box(r);
                hits.push((
                    rect(b.origin.x - 8.0, r.origin.y, b.size.width + 16.0, 30.0),
                    Hit::Choose(card.id.clone()),
                ));
            }
        }
        let n = g.catalogue.family(&fam.id).count();
        gy += n.div_ceil(2) as f64 * (CARD_H + 8.0) + 14.0;
    }
    // Detail column.
    let dx = x + left_w + 28.0;
    let dw = (w - dx - 40.0).max(280.0);
    let mut dy = y;
    let card = g.catalogue.card(&g.pick).cloned();
    let pack = g.workable().cloned();
    let ticked = g.ticked.clone();
    // The ready scopes chosen to build together, by name.
    let chosen: Vec<String> = g
        .chosen_packs()
        .iter()
        .map(|p| {
            g.catalogue
                .card(&p.id)
                .map(|c| c.name.clone())
                .unwrap_or_else(|| p.short_name().to_string())
        })
        .collect();
    let box_top = dy;
    let pad = 16.0;
    let iw = dw - 2.0 * pad;
    let ix = dx + pad;
    // Measure first, then paint the box behind.
    let mut fields = None;
    let body = |draw_it: bool, hits: &mut Hits, fields: &mut Option<(NSRect, NSRect)>| -> f64 {
        let mut dy = box_top + pad;
        let Some(card) = &card else { return 0.0 };
        if draw_it {
            draw::text(
                &card.name,
                rect(ix, dy, iw, 18.0),
                st(14.0, Weight::Bold, theme::INK),
            );
        }
        dy += 20.0;
        if draw_it {
            draw::text(
                &format!("{} · {}", card.origin, card.eyebrow),
                rect(ix, dy, iw, 16.0),
                st(11.5, Weight::Regular, theme::INK3),
            );
        }
        dy += 22.0;
        let ss = st(13.0, Weight::Regular, theme::INK2).wrapped();
        let sh = draw::measure(&card.summary, iw, ss).height;
        if draw_it {
            draw::text(&card.summary, rect(ix, dy, iw, sh + 2.0), ss);
        }
        dy += sh + 12.0;
        let rows = [
            ("Sections", card.sections.join(" · ")),
            ("Uses", card.uses.join(" · ")),
            ("Feeds", card.feeds.join(" · ")),
        ];
        let ls = st(12.5, Weight::Semibold, theme::INK2);
        let vs = st(12.5, Weight::Regular, theme::INK).wrapped();
        for (l, v) in rows {
            let vh = draw::measure(&v, iw - 80.0, vs).height;
            if draw_it {
                draw::text(l, rect(ix, dy, 76.0, 16.0), ls);
                draw::text(&v, rect(ix + 80.0, dy, iw - 80.0, vh + 2.0), vs);
            }
            dy += vh + 8.0;
        }
        // Packs, dashed if still to write.
        if draw_it {
            draw::text("Packs", rect(ix, dy + 2.0, 76.0, 16.0), ls);
        }
        let (mut px, mut py) = (ix + 80.0, dy);
        let pks = st(11.5, Weight::Regular, theme::INK);
        for pk in &card.packs {
            let pw = draw::width_of(&pk.name, pks) + 14.0;
            if px + pw > ix + iw {
                px = ix + 80.0;
                py += 24.0;
            }
            if draw_it {
                let r = rect(px, py, pw, 20.0);
                let path = rounded(r, 5.0);
                ns(theme::HAIRLINE).setStroke();
                if pk.to_write {
                    let dash = [3.0, 2.0];
                    unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
                }
                path.setLineWidth(1.0);
                path.stroke();
                draw::text(
                    &pk.name,
                    rect(px + 7.0, py + 2.0, pw - 10.0, 16.0),
                    Style {
                        colour: if pk.to_write { theme::INK2 } else { theme::INK },
                        ..pks
                    },
                );
            }
            px += pw + 5.0;
        }
        dy = py + 30.0;
        if draw_it {
            hairline(p(ix, dy), p(ix + iw, dy), theme::HAIRLINE);
        }
        dy += 14.0;
        match &pack {
            Some(pack) => {
                // Name and brief: real text fields sit here. A scope added
                // to a design keeps the design's own.
                if !adding {
                    if draw_it {
                        draw::text("Name", rect(ix, dy, iw, 16.0), ls);
                    }
                    dy += 20.0;
                    let name_r = rect(ix, dy, iw, 26.0);
                    dy += 36.0;
                    if draw_it {
                        draw::text("In a sentence or two", rect(ix, dy, iw, 16.0), ls);
                    }
                    dy += 20.0;
                    let brief_r = rect(ix, dy, iw, 58.0);
                    dy += 70.0;
                    *fields = Some((name_r, brief_r));
                }
                if draw_it {
                    draw::text("Tick what is true", rect(ix, dy, iw, 16.0), ls);
                }
                dy += 22.0;
                for t in &pack.triggers {
                    let on = ticked.contains(&t.id);
                    let r = rect(ix, dy, iw, 22.0);
                    if draw_it {
                        let b = rect(ix, dy + 3.0, 15.0, 15.0);
                        let path = rounded(b, 4.0);
                        ns(if on { theme::ACCENT } else { theme::WHITE }).setFill();
                        path.fill();
                        ns(if on { theme::ACCENT } else { theme::INK3 }).setStroke();
                        path.setLineWidth(1.0);
                        path.stroke();
                        if on {
                            draw::text(
                                "✓",
                                rect(ix + 2.0, dy + 2.0, 12.0, 14.0),
                                st(11.0, Weight::Bold, theme::WHITE),
                            );
                        }
                        draw::text(
                            &t.text,
                            rect(ix + 24.0, dy + 3.0, iw - 70.0, 16.0),
                            st(13.0, Weight::Regular, theme::INK),
                        );
                        draw::text(
                            &format!("D{}", t.depth),
                            rect(ix + iw - 30.0, dy + 4.0, 30.0, 14.0),
                            st(11.0, Weight::Regular, theme::INK3).aligned(NSTextAlignment::Right),
                        );
                    }
                    hits.push((r, Hit::Tick(t.id.clone())));
                    dy += 24.0;
                }
                dy += 8.0;
                if draw_it {
                    hairline(p(ix, dy), p(ix + iw, dy), theme::HAIRLINE);
                }
                dy += 12.0;
                let depth = pack.depth_for(ticked.iter().map(String::as_str));
                let owed = pack
                    .plan(depth, &ticked)
                    .iter()
                    .filter(|s| s.owed())
                    .count();
                let dname = pack
                    .depth(depth)
                    .map(|d| d.name.clone())
                    .unwrap_or_default();
                let effort = pack
                    .depth(depth)
                    .map(|d| d.effort.clone())
                    .unwrap_or_default();
                if draw_it {
                    draw::text(
                        &dname,
                        rect(ix, dy, iw - 150.0, 20.0),
                        st(15.0, Weight::Bold, theme::INK),
                    );
                    draw::text(
                        &format!("{effort} · {owed} sections owed"),
                        rect(ix, dy + 21.0, iw - 150.0, 16.0),
                        st(12.0, Weight::Regular, theme::INK2),
                    );
                }
                let br = rect(ix + iw - 150.0, dy + 4.0, 150.0, 28.0);
                let several = chosen.len() > 1;
                let label = if several && !adding {
                    "Build them together"
                } else if several {
                    "Add them to this design"
                } else if !adding {
                    "Build the design"
                } else if in_design.contains(&pack.id) {
                    "Retailor this scope"
                } else {
                    "Add to this design"
                };
                button(label, br, true, draw_it);
                hits.push((br, Hit::Build));
                dy += 48.0;
                dy = together(&chosen, ix, dy, iw, draw_it);
                if adding {
                    return dy - box_top - 8.0;
                }
                let sr = rect(ix, dy, button_w("Open the sample"), 24.0);
                button("Open the sample", sr, false, draw_it);
                hits.push((sr, Hit::Sample));
                if draw_it {
                    draw::text(
                        "ArchiSurance online claims, part way through",
                        rect(
                            sr.origin.x + sr.size.width + 10.0,
                            dy + 5.0,
                            iw - sr.size.width - 10.0,
                            16.0,
                        ),
                        st(11.5, Weight::Regular, theme::INK3),
                    );
                }
                dy += 36.0;
            }
            None => {
                if draw_it {
                    draw::text(
                        "Not built yet",
                        rect(ix, dy, iw, 18.0),
                        st(14.0, Weight::Bold, theme::INK),
                    );
                    draw::text(
                        &format!(
                            "Comes in {} of the build order. The High-Level Design works today.",
                            motif_guide::pack::wave_name(card.wave)
                        ),
                        rect(ix, dy + 20.0, iw, 32.0),
                        st(12.0, Weight::Regular, theme::INK2).wrapped(),
                    );
                }
                dy += 56.0;
                if chosen.len() > 1 {
                    let br = rect(ix + iw - 170.0, dy, 170.0, 28.0);
                    button(
                        if adding {
                            "Add them to this design"
                        } else {
                            "Build them together"
                        },
                        br,
                        true,
                        draw_it,
                    );
                    hits.push((br, Hit::Build));
                    dy += 40.0;
                    dy = together(&chosen, ix, dy, iw, draw_it);
                }
            }
        }
        dy - box_top + 4.0
    };
    let bh = body(false, &mut Hits::new(), &mut fields);
    if draw_it && card.is_some() {
        let r = rect(dx, box_top, dw, bh);
        let path = rounded(r, 10.0);
        ns(PAPER).setFill();
        path.fill();
        ns(theme::HAIRLINE).setStroke();
        path.setLineWidth(1.0);
        path.stroke();
    }
    let mut f2 = None;
    body(draw_it, &mut hits, &mut f2);
    dy += bh;
    state.gallery.fields = fields;
    state.gallery_hits = hits;
    gy.max(dy) + 30.0
}
