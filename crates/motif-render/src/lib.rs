//! Views as pictures.
//!
//! [`scene`] turns a view into a [`Scene`]: a flat display list of boxes and
//! lines in absolute coordinates, with colours, line styles and labels
//! decided. Backends draw a scene and decide nothing: [`svg`] here, and the
//! app's Metal canvas later, so a view looks the same on screen, in a report
//! and in an export.
//!
//! Every box carries the type it shows, which is where image packs plug in:
//! a view shown as pictures (or a shape that asks for one) draws a pack
//! picture in place of the figure, without touching the model. See [`Look`].

pub mod c4;
pub mod fit;
pub mod lens;
pub mod matrix;
pub mod notation;
pub mod ov1;
pub mod route;

use motif_meta::{Registry, TypeRef};
use motif_model::cardinality;
use motif_model::security::Actor;
use motif_model::view::{PictureChoice, Representation, View, ViewConnection, ViewObject};
use motif_model::{Concept, Model, ModelError, ObjectId};
use motif_pack::Images;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }

    pub fn centre(&self) -> Point {
        Point {
            x: self.x + self.w / 2.0,
            y: self.y + self.h / 2.0,
        }
    }

    /// Where the line from the centre towards `p` leaves the rectangle.
    pub fn edge_towards(&self, p: Point) -> Point {
        let c = self.centre();
        let (dx, dy) = (p.x - c.x, p.y - c.y);
        if dx == 0.0 && dy == 0.0 {
            return c;
        }
        let sx = if dx != 0.0 {
            (self.w / 2.0) / dx.abs()
        } else {
            f64::INFINITY
        };
        let sy = if dy != 0.0 {
            (self.h / 2.0) / dy.abs()
        } else {
            f64::INFINITY
        };
        let s = sx.min(sy).min(1.0);
        Point {
            x: c.x + dx * s,
            y: c.y + dy * s,
        }
    }
}

/// An sRGB colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colour(pub u8, pub u8, pub u8);

impl Colour {
    pub fn parse(hex: &str) -> Option<Self> {
        let h = hex.strip_prefix('#')?;
        if h.len() != 6 {
            return None;
        }
        let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some(Colour(c(0)?, c(2)?, c(4)?))
    }

    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    const BLACK: Colour = Colour(0, 0, 0);
    const WHITE: Colour = Colour(255, 255, 255);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Figure {
    Rectangle,
    /// Behaviour elements and services.
    Rounded,
    /// A note with a folded corner.
    Note,
    /// A group: a tab above a rectangle.
    Group,
    /// A junction: a small filled (and) or hollow (or) circle.
    Junction {
        or: bool,
    },
    /// A C4 shape, on a view drawn in C4 notation.
    C4(c4::Shape),
    /// A SysML, UML or OmniGraffle shape; `true` for a dashed outline.
    Drawn(notation::Shape, bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dash {
    Solid,
    Dashed,
    Dotted,
}

/// Line ends, following the ArchiMate notation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Head {
    None,
    OpenArrow,
    FilledArrow,
    HollowTriangle,
    FilledDiamond,
    HollowDiamond,
    Dot,
    /// A small open circle (where a BPMN message flow leaves).
    Circle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Centre,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub colour: Colour,
    pub size: f64,
    /// Horizontal alignment within the box.
    pub align: Align,
    /// Vertical position within the box (Start is the top).
    pub position: Align,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Box {
        id: ObjectId,
        rect: Rect,
        figure: Figure,
        fill: Option<Colour>,
        stroke: Colour,
        /// The concept or notation type shown, for image packs.
        shows: TypeRef,
        /// The figure, or a picture in its place.
        look: Look,
        label: Option<Label>,
    },
    Line {
        id: ObjectId,
        points: Vec<Point>,
        stroke: Colour,
        width: f64,
        dash: Dash,
        source_head: Head,
        target_head: Head,
        label: Option<Label>,
        /// Where the label's centre goes: a spot along the line clear of
        /// shapes and other labels. `None` puts it at the line's middle.
        label_at: Option<Point>,
        /// What sits at the source and target ends: the relationship's
        /// cardinality, such as `1` and `0..*`. Drawn beside each end at
        /// [`end_spots`].
        ends: [Option<String>; 2],
    },
}

/// How a box is drawn. Whatever the look, the box shows the same typed
/// concept: pictures change appearance, never meaning.
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    /// The notation figure.
    Figure,
    /// A picture in place of the figure, with the name underneath.
    Picture(Picture),
    /// A shape holding other shapes, in pictures: a soft region, with its
    /// picture as a badge at the top-left corner and its name beside it.
    /// Groups and other notation shapes have no picture.
    Region(Option<Picture>),
    /// Archi's fill image: a picture from the model filling the figure,
    /// with the label where the figure would put it.
    Filled(Picture),
}

impl Look {
    pub fn picture(&self) -> Option<&Picture> {
        match self {
            Look::Picture(p) | Look::Filled(p) | Look::Region(Some(p)) => Some(p),
            _ => None,
        }
    }

    /// Whether the box is drawn the pictures way (a picture or a region).
    pub fn is_pictorial(&self) -> bool {
        matches!(self, Look::Picture(_) | Look::Region(_))
    }
}

/// A picture placed on a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Where it is drawn.
    pub at: Rect,
    /// Where it comes from. `None` when no pack has a picture for the
    /// concept: a token naming the type is drawn instead, so nothing ever
    /// looks untyped.
    pub source: Option<PictureSource>,
    /// The image as a `data:` URI, when there is one.
    pub href: Option<String>,
    /// What the picture shows ("Tent"), for legends and tooltips.
    pub caption: Option<String>,
    /// The name goes beside the picture rather than under it, where the
    /// shapes around leave no room underneath.
    pub name_beside: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PictureSource {
    /// A file from an image pack.
    Pack { pack: String, file: String },
    /// An image stored in the model, as Archi stores them.
    Model { path: String },
}

/// A view laid out for drawing, in painter's order.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub title: String,
    pub bounds: Rect,
    pub items: Vec<Item>,
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error(transparent)]
    Model(#[from] ModelError),
}

/// Archi's default size for a shape without one.
pub(crate) const DEFAULT_W: f64 = 120.0;
pub(crate) const DEFAULT_H: f64 = 55.0;
const MARGIN: f64 = 10.0;

/// Lay out one view with no image packs: shapes the view shows as pictures
/// get type tokens. Shapes showing something the actor may not read are
/// drawn as plain boxes with no label.
pub fn scene(model: &Model, actor: &Actor, view: &ObjectId) -> Result<Scene, RenderError> {
    scene_with(model, actor, view, &Images::default())
}

/// The picture for an element wherever it is shown outside a view: on a
/// board, a card, a chip in prose, a poster legend. In order: its
/// specialisation's image from the model (as Archi draws it), then the
/// narrowest rule in the packs. `None` when nothing matches.
pub fn concept_picture(
    model: &Model,
    images: &Images,
    c: &Concept,
) -> Option<(PictureSource, String, Option<String>)> {
    let spec = c
        .specialisation
        .as_ref()
        .and_then(|id| model.meta().specialisations.iter().find(|s| &s.id == id));
    if let Some(path) = spec.and_then(|s| s.image_path.clone()) {
        if let Some(bytes) = model.images().get(&path) {
            let href = motif_pack::data_uri(&path, bytes);
            return Some((PictureSource::Model { path }, href, None));
        }
    }
    let props: Vec<(&str, &str)> = c
        .properties
        .iter()
        .map(|p| (p.key.as_str(), p.value.as_str()))
        .collect();
    let rule = images.picture(
        &[],
        &motif_pack::Query {
            ty: &c.ty,
            specialisation: spec.map(|s| s.name.as_str()),
            properties: &props,
            name: &c.name,
        },
    )?;
    let href = images.data_uri(rule.pack, rule.file)?;
    Some((
        PictureSource::Pack {
            pack: rule.pack.to_string(),
            file: rule.file.to_string(),
        },
        href,
        rule.caption.map(str::to_string),
    ))
}

/// Draw every element box of a scene that is not a view (Lens) as its
/// picture, with the name beside it, as the view's crowded shapes are.
/// Boxes are keyed by the concept they show. Elements no pack covers get
/// their type token, so nothing looks untyped.
pub fn as_pictures(scene: &mut Scene, model: &Model, actor: &Actor, images: &Images) {
    for item in &mut scene.items {
        let Item::Box { id, rect, look, .. } = item else {
            continue;
        };
        let Ok(c) = model.get(actor, id) else {
            continue;
        };
        if c.endpoints.is_some() {
            continue;
        }
        let (source, href, caption) = match concept_picture(model, images, c) {
            Some((s, h, cap)) => (Some(s), Some(h), cap),
            None => (None, None, None),
        };
        let side = (rect.h - 4.0).clamp(20.0, 48.0);
        *look = Look::Picture(Picture {
            at: Rect {
                x: rect.x + 4.0,
                y: rect.centre().y - side / 2.0,
                w: side,
                h: side,
            },
            source,
            href,
            caption,
            name_beside: true,
        });
    }
}

/// Lay out one view, drawing pictures from these image packs wherever the
/// view, or a shape's own choice, asks for pictures.
pub fn scene_with(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    images: &Images,
) -> Result<Scene, RenderError> {
    scene_as(model, actor, view, images, None)
}

/// As [`scene_with`], but shown as pictures (`Some(true)`) or as ArchiMate
/// (`Some(false)`) whatever the view is saved as. Shapes with their own
/// choice keep it. Nothing in the model changes.
pub fn scene_as(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    images: &Images,
    shown_as: Option<Representation>,
) -> Result<Scene, RenderError> {
    let saved = model.view(actor, view)?;
    scene_of(model, actor, saved, images, shown_as)
}

/// The view in C4 notation, whatever it is saved as: the same shapes and
/// lines, each element drawn as the C4 role it plays. Nothing in the model
/// changes.
pub fn scene_c4(model: &Model, actor: &Actor, view: &ObjectId) -> Result<Scene, RenderError> {
    scene_in(model, actor, view, notation::Notation::C4)
}

/// The view in any notation, whatever it is saved as. Nothing in the model
/// changes.
pub fn scene_in(
    model: &Model,
    actor: &Actor,
    view: &ObjectId,
    notation: notation::Notation,
) -> Result<Scene, RenderError> {
    let mut v = model.view(actor, view)?.clone();
    v.set_notation(notation.key());
    scene_of(
        model,
        actor,
        &v,
        &Images::default(),
        Some(Representation::Notation),
    )
}

/// Lay out a view that need not be saved in the model (its elements must be).
pub fn scene_of(
    model: &Model,
    actor: &Actor,
    saved: &View,
    images: &Images,
    shown_as: Option<Representation>,
) -> Result<Scene, RenderError> {
    let shown;
    let v = match shown_as {
        Some(r) if r != saved.representation => {
            let mut c = saved.clone();
            c.representation = r;
            shown = c;
            &shown
        }
        _ => saved,
    };
    let mut roles = if v.is_c4() {
        c4::roles(model, actor)
    } else {
        HashMap::new()
    };
    // What C4 has no place for (a process, a data object) is a neutral box
    // naming its own type, so a C4 view never mixes notations.
    if v.is_c4() {
        for o in v.objects() {
            let Some(c) = o.concept.as_ref().and_then(|id| model.get(actor, id).ok()) else {
                continue;
            };
            if c.endpoints.is_none() && c.ty.local_name() != "Junction" {
                roles.entry(c.id.clone()).or_insert_with(|| c4::Role {
                    ty: c.ty.clone(),
                    technology: None,
                    external: false,
                });
            }
        }
    }
    let mut texts = c4_texts(model, actor, v, &roles);
    let shown_in = notation::Notation::of(v);
    let translated = notation::translate(model, actor, shown_in);
    let drawn = notation::shape_roles(model, actor, v, shown_in, translated.as_ref());
    for (id, (_, t)) in &drawn {
        texts.insert(id.clone(), t.clone());
    }
    let mut b = Builder {
        c4: v.is_c4(),
        roles,
        notation: shown_in,
        translated,
        drawn,
        images,
        view: v,
        verbs: v.connections().len() <= VERB_LINES,
        model,
        actor,
        registry: model.registry(),
        rects: HashMap::new(),
        pictorial: HashMap::new(),
        items: vec![],
        fitted: fit::fit(model, actor, v, &texts),
        worded: HashSet::new(),
        router: v.is_manhattan().then(route::Router::new),
        parent: parents(v),
        routed: HashMap::new(),
    };
    let origin = Point { x: 0.0, y: 0.0 };
    let top = level_rects(&v.children, origin, &b.fitted);
    for o in &v.children {
        b.shape(o, origin, &top);
    }
    // Lines after shapes, so they draw on top. Lines ending on lines need
    // those lines placed first, so place them in rounds.
    // A line between a shape and one directly inside it is shown by the
    // nesting, so it is hidden, as in Archi (and so are lines ending on it).
    let lines: Vec<&ViewConnection> = v
        .connections()
        .into_iter()
        .filter(|l| !nesting_line(v, &l.source, &l.target))
        .collect();
    let mut lines = lines;
    if b.router.is_some() {
        // Short lines first: they take the straight runs, and longer ones
        // go round them.
        let dist = |l: &&ViewConnection| match (b.rects.get(&l.source), b.rects.get(&l.target)) {
            (Some(a), Some(c)) => {
                let (p, q) = (a.centre(), c.centre());
                (p.x - q.x).abs() + (p.y - q.y).abs()
            }
            _ => f64::MAX,
        };
        lines.sort_by(|a, c| dist(a).total_cmp(&dist(c)));
    }
    let mut mids: HashMap<&ObjectId, Point> = HashMap::new();
    let mut pending: Vec<&ViewConnection> = lines;
    while !pending.is_empty() {
        let before = pending.len();
        let mut later = vec![];
        for l in pending {
            match b.line(l, &mids) {
                Some(mid) => {
                    mids.insert(&l.id, mid);
                }
                None => later.push(l),
            }
        }
        pending = later;
        if pending.len() == before {
            break; // ends that cannot be placed; validation prevents this
        }
    }
    if b.router.is_some() {
        // Lines other lines end on stay put, so those ends stay on them.
        let fixed: HashSet<&ObjectId> = v
            .connections()
            .into_iter()
            .flat_map(|l| [&l.source, &l.target])
            .filter(|id| mids.contains_key(id))
            .collect();
        let shapes: Vec<Rect> = b.rects.values().copied().collect();
        let mut nudged: Vec<route::Nudged> = vec![];
        for i in b.items.iter_mut() {
            if let Item::Line { id, points, .. } = i {
                if let Some(&(source, target)) = b.routed.get(id) {
                    nudged.push(route::Nudged {
                        points,
                        source,
                        target,
                        fixed: fixed.contains(id),
                    });
                }
            }
        }
        route::nudge(&mut nudged, &shapes);
    }
    let worded = std::mem::take(&mut b.worded);
    place_line_labels(&mut b.items, |id| worded.contains(id));
    let bounds = extent(&b.items);
    Ok(Scene {
        title: title(v),
        bounds,
        items: b.items,
    })
}

/// How much of the top of a shape holding others its name takes, which
/// Manhattan lines keep clear of.
const TITLE_BAND: f64 = 20.0;

/// Each shape's parent shape on the view.
pub(crate) fn parents(v: &View) -> HashMap<ObjectId, ObjectId> {
    fn walk(objs: &[ViewObject], p: Option<&ObjectId>, out: &mut HashMap<ObjectId, ObjectId>) {
        for o in objs {
            if let Some(p) = p {
                out.insert(o.id.clone(), p.clone());
            }
            walk(&o.children, Some(&o.id), out);
        }
    }
    let mut out = HashMap::new();
    walk(&v.children, None, &mut out);
    out
}

/// Whether `a` directly holds `b`, or `b` directly holds `a`.
pub fn nesting_line(v: &View, a: &ObjectId, b: &ObjectId) -> bool {
    fn holds(objs: &[ViewObject], outer: &ObjectId, inner: &ObjectId) -> bool {
        objs.iter().any(|o| {
            (&o.id == outer && o.children.iter().any(|c| &c.id == inner))
                || holds(&o.children, outer, inner)
        })
    }
    holds(&v.children, a, b) || holds(&v.children, b, a)
}

fn title(v: &View) -> String {
    v.name.clone()
}

pub(crate) fn extent(items: &[Item]) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut add = |p: Point| {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    };
    for i in items {
        match i {
            Item::Box {
                rect, look, label, ..
            } => {
                add(Point {
                    x: rect.x,
                    y: rect.y,
                });
                add(Point {
                    x: rect.x + rect.w,
                    y: rect.y + rect.h,
                });
                // Badges sit above regions; names sit under pictures.
                let over = match look {
                    Look::Picture(p) if !p.name_beside => Some(fit::picture_footprint(
                        *rect,
                        label.as_ref().map_or("", |l| l.text.as_str()),
                    )),
                    _ => look.picture().map(|p| p.at),
                };
                if let Some(r) = over {
                    add(Point { x: r.x, y: r.y });
                    add(Point {
                        x: r.x + r.w,
                        y: r.y + r.h,
                    });
                }
            }
            Item::Line { points, .. } => points.iter().copied().for_each(&mut add),
        }
    }
    if x0 > x1 {
        return Rect {
            x: 0.0,
            y: 0.0,
            w: 2.0 * MARGIN,
            h: 2.0 * MARGIN,
        };
    }
    Rect {
        x: x0 - MARGIN,
        y: y0 - MARGIN,
        w: x1 - x0 + 2.0 * MARGIN,
        h: y1 - y0 + 2.0 * MARGIN,
    }
}

/// Views with at most this many lines label them with plain verbs when
/// shown as pictures; busier views would drown in words.
const VERB_LINES: usize = 12;
/// The colour of the words Motif adds to say what an unnamed line is.
pub const TYPE_INK: Colour = Colour(0x60, 0x60, 0x60);

struct Builder<'m> {
    /// The view is drawn in C4 notation.
    c4: bool,
    /// C4 roles by concept, on a view drawn in C4 notation.
    roles: HashMap<ObjectId, c4::Role>,
    /// The notation the view is drawn in.
    notation: notation::Notation,
    /// The model in the notation's language, for SysML and UML.
    translated: Option<notation::Translated>,
    /// Each shape's role and text in a SysML, UML or OmniGraffle view.
    drawn: HashMap<ObjectId, (notation::Role, String)>,
    images: &'m Images,
    view: &'m View,
    verbs: bool,
    model: &'m Model,
    actor: &'m Actor,
    registry: &'m Registry,
    /// Where lines end at each shape: its box, or its picture.
    rects: HashMap<ObjectId, Rect>,
    /// Shapes drawn the pictures way, whose lines are drawn softly.
    pictorial: HashMap<ObjectId, bool>,
    items: Vec<Item>,
    /// Each shape's box with room for its name, relative to its parent.
    fitted: HashMap<ObjectId, Rect>,
    /// Lines whose label is a verb Motif added, which may be left out
    /// where there is no room for it.
    worded: HashSet<ObjectId>,
    /// Routes Manhattan lines, on a view that asks for them.
    router: Option<route::Router>,
    /// Each shape's parent shape.
    parent: HashMap<ObjectId, ObjectId>,
    /// The shapes each routed line ends on, for nudging.
    routed: HashMap<ObjectId, (Option<Rect>, Option<Rect>)>,
}

impl Builder<'_> {
    fn concept(&self, id: &Option<ObjectId>) -> Option<&Concept> {
        id.as_ref()
            .and_then(|id| self.model.get(self.actor, id).ok())
    }

    /// Place a shape. `level` holds the boxes of the shapes beside it, so a
    /// picture can keep clear of them.
    fn shape(&mut self, o: &ViewObject, origin: Point, level: &[(ObjectId, Rect)]) {
        let concept = self.concept(&o.concept).cloned();
        let junction = concept
            .as_ref()
            .is_some_and(|c| c.ty == motif_archimate::t("Junction"));
        let at = self
            .fitted
            .get(&o.id)
            .copied()
            .unwrap_or_else(|| fit::saved(o));
        let rect = Rect {
            x: origin.x + at.x,
            y: origin.y + at.y,
            ..at
        };
        self.rects.insert(o.id.clone(), rect);

        if let Some(role) = concept.as_ref().and_then(|c| self.c4_role(c)) {
            return self.c4_shape(o, concept.as_ref().unwrap(), &role, rect);
        }
        if let Some((role, text)) = self.drawn.get(&o.id).cloned() {
            return self.drawn_shape(o, concept.as_ref().unwrap(), &role, text, rect);
        }
        let local = o.ty.local_name();
        let (figure, default_fill, shows, text) = match &concept {
            Some(c) => {
                let figure = if junction {
                    Figure::Junction {
                        or: c.attributes.get("type")
                            == Some(&motif_meta::Value::String("or".into())),
                    }
                } else if self.is_behaviour(&c.ty) {
                    Figure::Rounded
                } else {
                    Figure::Rectangle
                };
                (
                    figure,
                    Some(layer_colour(self.registry, &c.ty)),
                    c.ty.clone(),
                    c.name.clone(),
                )
            }
            None => {
                let (figure, fill) = match local {
                    "Note" => (Figure::Note, Some(Colour::WHITE)),
                    "Group" => (Figure::Group, Some(Colour(210, 215, 215))),
                    "Sticky" => (Figure::Rectangle, Some(Colour(255, 255, 181))),
                    _ => (Figure::Rectangle, Some(Colour::WHITE)),
                };
                let text = o
                    .texts
                    .get("content")
                    .cloned()
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| o.name.clone());
                let text = match (&o.view_ref, text.is_empty()) {
                    (Some(r), true) => self
                        .model
                        .view(self.actor, r)
                        .map(|v| v.name.clone())
                        .unwrap_or_default(),
                    _ => text,
                };
                (figure, fill, o.ty.clone(), text)
            }
        };
        let fill = match o.style.get("fillColor").and_then(|c| Colour::parse(c)) {
            Some(c) => Some(c),
            None => default_fill,
        };
        let stroke = o
            .style
            .get("lineColor")
            .and_then(|c| Colour::parse(c))
            .unwrap_or(Colour(92, 92, 92));
        // Archi: textPosition 0 top (default), 1 centre, 2 bottom;
        // textAlignment 1 left, 2 centre (default), 4 right.
        let position = match o.style.get("textPosition").map(String::as_str) {
            Some("1") => Align::Centre,
            Some("2") => Align::End,
            _ => Align::Start,
        };
        let align = match o.style.get("textAlignment").map(String::as_str) {
            Some("1") => Align::Start,
            Some("4") => Align::End,
            _ => Align::Centre,
        };
        let label = (!text.is_empty() && !junction).then(|| Label {
            text,
            align,
            position,
            colour: o
                .style
                .get("fontColor")
                .and_then(|c| Colour::parse(c))
                .unwrap_or(Colour::BLACK),
            size: font_size(o.style.get("font")),
        });
        let look = if junction {
            Look::Figure
        } else {
            self.look(o, concept.as_ref(), rect, level)
        };
        // Regions take their layer's colour, softly, whatever the figure's fill.
        let fill = match (&look, &concept) {
            (Look::Region(_), Some(c)) => Some(layer_colour(self.registry, &c.ty)),
            _ => fill,
        };
        // Lines stop at the picture and its name, so they never cross the name.
        if let Look::Picture(p) = &look {
            let at = if p.name_beside {
                rect
            } else {
                fit::picture_footprint(rect, label.as_ref().map_or("", |l| l.text.as_str()))
            };
            self.rects.insert(o.id.clone(), at);
        }
        self.pictorial.insert(o.id.clone(), look.is_pictorial());
        self.items.push(Item::Box {
            id: o.id.clone(),
            rect,
            figure,
            fill,
            stroke,
            shows,
            look,
            label,
        });
        let inner = Point {
            x: rect.x,
            y: rect.y,
        };
        let level = level_rects(&o.children, inner, &self.fitted);
        for c in &o.children {
            self.shape(c, inner, &level);
        }
    }

    /// An element's look on a C4 view.
    fn c4_role(&self, c: &Concept) -> Option<c4::Role> {
        if !self.c4 {
            return None;
        }
        self.roles.get(&c.id).cloned()
    }

    /// A shape in C4 notation: its role's figure and colours, with its kind
    /// and technology under its name. Never a picture.
    fn c4_shape(&mut self, o: &ViewObject, c: &Concept, role: &c4::Role, rect: Rect) {
        let holds = o.children.iter().any(|ch| ch.concept.is_some());
        let shape = role.shape(holds);
        let text = c4_text(c, role, holds);
        let outline = matches!(shape, c4::Shape::Node | c4::Shape::Boundary);
        // A holder's name goes in a band above what it holds, so it never
        // covers its children, however the view was laid out.
        let inner = Point {
            x: rect.x,
            y: rect.y,
        };
        let rect = if outline && !o.children.is_empty() {
            Rect {
                y: rect.y - C4_BAND,
                h: rect.h + C4_BAND,
                ..rect
            }
        } else {
            rect
        };
        let fill = if outline {
            Some(Colour::WHITE)
        } else {
            role.fill().or(Some(Colour::WHITE))
        };
        let stroke = match (shape, role.fill()) {
            (c4::Shape::Node, _) => Colour(0x88, 0x88, 0x88),
            (c4::Shape::Boundary, Some(f)) => f,
            (c4::Shape::Boundary, None) => Colour(0x66, 0x66, 0x66),
            (_, Some(Colour(r, g, b))) => Colour(
                (r as f64 * 0.75) as u8,
                (g as f64 * 0.75) as u8,
                (b as f64 * 0.75) as u8,
            ),
            _ => Colour(0x66, 0x66, 0x66),
        };
        let (align, position) = match shape {
            // Top left, where every layout (Archi's too) leaves room for a
            // holder's name.
            c4::Shape::Node | c4::Shape::Boundary => (Align::Start, Align::Start),
            c4::Shape::Person => (Align::Centre, Align::End),
            _ => (Align::Centre, Align::Centre),
        };
        self.rects.insert(o.id.clone(), rect);
        self.pictorial.insert(o.id.clone(), false);
        self.items.push(Item::Box {
            id: o.id.clone(),
            rect,
            figure: Figure::C4(shape),
            fill,
            stroke,
            shows: c.ty.clone(),
            look: Look::Figure,
            label: Some(Label {
                text,
                colour: if outline { Colour::BLACK } else { role.ink() },
                size: 12.0,
                align,
                position,
            }),
        });
        let level = level_rects(&o.children, inner, &self.fitted);
        for ch in &o.children {
            self.shape(ch, inner, &level);
        }
    }

    /// How a shape is drawn. The order: the shape's own choice, then an
    /// image Archi fills the shape with, then the view's packs.
    fn look(
        &self,
        o: &ViewObject,
        concept: Option<&Concept>,
        rect: Rect,
        level: &[(ObjectId, Rect)],
    ) -> Look {
        if o.picture == Some(PictureChoice::Notation) {
            return Look::Figure;
        }
        let pictures = self.view.shows_picture(o);
        let domain = self.view.representation == Representation::Domain;
        let holds_shapes = o.children.iter().any(|c| c.concept.is_some());
        let Some(c) = concept else {
            // Notes, groups and the like: regions when the view is pictures.
            return if pictures && !domain && o.ty.local_name() == "Group" {
                Look::Region(None)
            } else {
                Look::Figure
            };
        };
        let model_image = self.archi_fill_image(o, c);
        if !pictures {
            return match model_image {
                Some((path, href)) => Look::Filled(Picture {
                    at: rect,
                    source: Some(PictureSource::Model { path }),
                    href: Some(href),
                    caption: None,
                    name_beside: false,
                }),
                None => Look::Figure,
            };
        }
        // A pin to a vendor symbol (how earlier versions placed symbols) is
        // the element's identity: it shows only as a domain symbol.
        let pin = o.picture.as_ref().filter(|_| !o.picture_is_symbol());
        if domain && pin.is_none() {
            // Domain symbols: the element's symbol from the view's symbol
            // sets, else its notation figure.
            match self.domain_symbol(o, c) {
                Some(found) => return self.picture_look(o, rect, level, holds_shapes, found),
                None => {
                    return match model_image {
                        Some((path, href)) => Look::Filled(Picture {
                            at: rect,
                            source: Some(PictureSource::Model { path }),
                            href: Some(href),
                            caption: None,
                            name_beside: false,
                        }),
                        None => Look::Figure,
                    }
                }
            }
        }
        let found = match (pin, model_image) {
            (Some(PictureChoice::PackImage { pack, file }), _) => (
                Some(PictureSource::Pack {
                    pack: pack.clone(),
                    file: file.clone(),
                }),
                self.images.data_uri(pack, file),
                None,
            ),
            (_, Some((path, href))) => (Some(PictureSource::Model { path }), Some(href), None),
            _ => {
                let spec = self.specialisation_name(c);
                let props: Vec<(&str, &str)> = c
                    .properties
                    .iter()
                    .map(|p| (p.key.as_str(), p.value.as_str()))
                    .collect();
                let rule = self.images.picture(
                    &self.view.packs,
                    &motif_pack::Query {
                        ty: &c.ty,
                        specialisation: spec,
                        properties: &props,
                        name: &c.name,
                    },
                );
                match rule {
                    Some(r) => (
                        Some(PictureSource::Pack {
                            pack: r.pack.to_string(),
                            file: r.file.to_string(),
                        }),
                        self.images.data_uri(r.pack, r.file),
                        r.caption.map(String::from),
                    ),
                    None => (None, None, None),
                }
            }
        };
        self.picture_look(o, rect, level, holds_shapes, found)
    }

    /// The domain symbol for an element, from the view's symbol sets: the
    /// symbol it was placed as, else its domain kind's symbol in a chosen
    /// set, else the sets' own rules (type, words, technology).
    fn domain_symbol(
        &self,
        o: &ViewObject,
        c: &Concept,
    ) -> Option<(Option<PictureSource>, Option<String>, Option<String>)> {
        let sets: Vec<&str> = self
            .images
            .symbols_of(&self.view.packs)
            .iter()
            .map(|p| p.id())
            .collect();
        let found = |pack: &str, file: String, caption: Option<String>| {
            let href = self.images.data_uri(pack, &file)?;
            Some((
                Some(PictureSource::Pack {
                    pack: pack.to_string(),
                    file,
                }),
                Some(href),
                caption,
            ))
        };
        if let Some(PictureChoice::PackImage { pack, file }) = &o.picture {
            if sets.contains(&pack.as_str()) {
                if let Some(f) = found(pack, file.clone(), None) {
                    return Some(f);
                }
            }
        }
        if let Some((set, file)) = c
            .properties
            .iter()
            .find(|p| p.key == motif_infra::icons::ICON_KEY)
            .and_then(|p| p.value.split_once('/'))
        {
            if sets.contains(&set) {
                if let Some(f) = found(set, format!("images/{file}.svg"), None) {
                    return Some(f);
                }
            }
        }
        if let Some((d, k)) = motif_domain::kind_of(c) {
            // Later sets win, as later packs do.
            for set in sets.iter().rev() {
                if let Some(file) = kind_icon(set, &d.id, &k.id) {
                    if let Some(f) = found(set, format!("images/{file}.svg"), None) {
                        return Some(f);
                    }
                }
            }
        }
        let spec = self.specialisation_name(c);
        let props: Vec<(&str, &str)> = c
            .properties
            .iter()
            .map(|p| (p.key.as_str(), p.value.as_str()))
            .collect();
        let rule = self.images.symbol(
            &self.view.packs,
            &motif_pack::Query {
                ty: &c.ty,
                specialisation: spec,
                properties: &props,
                name: &c.name,
            },
        )?;
        found(
            rule.pack,
            rule.file.to_string(),
            rule.caption.map(String::from),
        )
    }

    /// A shape drawn with a picture or symbol that has been found.
    fn picture_look(
        &self,
        o: &ViewObject,
        rect: Rect,
        level: &[(ObjectId, Rect)],
        holds_shapes: bool,
        found: (Option<PictureSource>, Option<String>, Option<String>),
    ) -> Look {
        let (source, href, caption) = found;
        // A picture that cannot be read is drawn as a token, like no picture.
        let source = source.filter(|_| href.is_some());
        if holds_shapes {
            return Look::Region(Some(Picture {
                at: Rect {
                    x: rect.x - 6.0,
                    y: rect.y - 24.0,
                    w: 30.0,
                    h: 30.0,
                },
                source,
                href,
                caption,
                name_beside: false,
            }));
        }
        // A picture with its name underneath, unless that would run into
        // the shapes beside it: then a smaller picture with the name beside.
        let square = picture_square(rect);
        let footprint = {
            let w = square.w.max(rect.w.max(96.0));
            Rect {
                x: rect.centre().x - w / 2.0,
                y: square.y,
                w,
                h: square.h + 30.0,
            }
        };
        let crowded = level
            .iter()
            .any(|(id, r)| *id != o.id && footprint.overlaps(r));
        let (at, name_beside) = if crowded {
            let s = (rect.h - 4.0).clamp(20.0, 48.0);
            let c = rect.centre();
            (
                Rect {
                    x: rect.x + 4.0,
                    y: c.y - s / 2.0,
                    w: s,
                    h: s,
                },
                true,
            )
        } else {
            (square, false)
        };
        Look::Picture(Picture {
            at,
            source,
            href,
            caption,
            name_beside,
        })
    }

    /// Archi draws a shape's image over the whole figure when its image
    /// position is "fill" (`IIconic.ICON_POSITION_FILL`, 9). The image is the
    /// shape's own (`imageSource` 1) or its specialisation's (0, the default).
    fn archi_fill_image(&self, o: &ViewObject, c: &Concept) -> Option<(String, String)> {
        if o.style.get("imagePosition").map(String::as_str) != Some("9") {
            return None;
        }
        let path = if o.style.get("imageSource").map(String::as_str) == Some("1") {
            o.style.get("imagePath").cloned()
        } else {
            let id = c.specialisation.as_ref()?;
            self.model
                .meta()
                .specialisations
                .iter()
                .find(|s| &s.id == id)
                .and_then(|s| s.image_path.clone())
        }?;
        let bytes = self.model.images().get(&path)?;
        let href = motif_pack::data_uri(&path, bytes);
        Some((path, href))
    }

    /// Specialisations are stored by id; packs name them.
    fn specialisation_name(&self, c: &Concept) -> Option<&str> {
        let id = c.specialisation.as_ref()?;
        self.model
            .meta()
            .specialisations
            .iter()
            .find(|s| &s.id == id)
            .map(|s| s.name.as_str())
    }

    fn is_behaviour(&self, ty: &TypeRef) -> bool {
        let is = |n: &str| self.registry.is_a(ty, &motif_archimate::t(n));
        is("BehaviorElement") && !is("Capability") && !is("ValueStream")
            || ty.local_name() == "Plateau"
    }

    /// A Manhattan route for a line, on a view that asks for them: round
    /// every shape but its ends, what holds them and what they hold.
    fn manhattan(
        &mut self,
        l: &ViewConnection,
        s: &route::End,
        t: &route::End,
    ) -> Option<Vec<Point>> {
        self.router.as_ref()?;
        let mut skip: HashSet<&ObjectId> = HashSet::new();
        for end in [&l.source, &l.target] {
            let mut cur = Some(end);
            while let Some(c) = cur {
                skip.insert(c);
                cur = self.parent.get(c);
            }
        }
        let inside = |id: &ObjectId| {
            let mut cur = self.parent.get(id);
            while let Some(c) = cur {
                if c == &l.source || c == &l.target {
                    return true;
                }
                cur = self.parent.get(c);
            }
            false
        };
        let mut avoid: Vec<Rect> = self
            .rects
            .iter()
            .filter(|(id, _)| !skip.contains(id) && !inside(id))
            .map(|(_, r)| *r)
            .collect();
        // A line may cross into a shape holding one of its ends, but not
        // through the name across that shape's top.
        let holders: HashSet<&ObjectId> = self.parent.values().collect();
        for id in &skip {
            if *id == &l.source || *id == &l.target || !holders.contains(id) {
                continue;
            }
            if let Some(r) = self.rects.get(*id) {
                avoid.push(Rect {
                    h: r.h.min(TITLE_BAND),
                    ..*r
                });
            }
        }
        let points = self.router.as_mut()?.route(*s, *t, &avoid)?;
        let rect = |e: &route::End| match e {
            route::End::Rect(r) => Some(*r),
            route::End::Point(_) => None,
        };
        self.routed.insert(l.id.clone(), (rect(s), rect(t)));
        Some(points)
    }

    /// The cardinality to write at a relationship line's two ends. Only a
    /// relationship that declares one shows it; an end the language
    /// implies (a composition's whole) then shows too.
    fn line_ends(&self, rel: Option<&Concept>) -> [Option<String>; 2] {
        let Some(r) = rel.filter(|r| r.endpoints.is_some()) else {
            return [None, None];
        };
        if cardinality::declared(r).is_empty() {
            return [None, None];
        }
        let e = cardinality::of(r);
        [
            e.source.map(|c| c.to_string()),
            e.target.map(|c| c.to_string()),
        ]
    }

    /// Another line on the view runs between the same two shapes (or
    /// shapes nested in them), so the two were bowed apart.
    fn has_twin(&self, l: &ViewConnection) -> bool {
        let rect = |id: &ObjectId| self.rects.get(id).copied();
        let (Some(s), Some(t)) = (rect(&l.source), rect(&l.target)) else {
            return false;
        };
        let near = |a: Rect, b: Rect| {
            let (ca, cb) = (a.centre(), b.centre());
            a.contains(cb) || b.contains(ca)
        };
        self.view.connections().into_iter().any(|o| {
            o.id != l.id
                && match (rect(&o.source), rect(&o.target)) {
                    (Some(x), Some(y)) => (near(x, s) && near(y, t)) || (near(x, t) && near(y, s)),
                    _ => false,
                }
        })
    }

    /// Place a line; returns its midpoint, or `None` if an end is not placed yet.
    fn line(&mut self, l: &ViewConnection, mids: &HashMap<&ObjectId, Point>) -> Option<Point> {
        enum End {
            Rect(Rect),
            Point(Point),
        }
        let end = |id: &ObjectId| {
            self.rects
                .get(id)
                .map(|r| End::Rect(*r))
                .or_else(|| mids.get(id).map(|p| End::Point(*p)))
        };
        let (s, t) = (end(&l.source)?, end(&l.target)?);
        let s_end = |e: &End| match e {
            End::Rect(r) => route::End::Rect(*r),
            End::Point(p) => route::End::Point(*p),
        };
        let centre = |e: &End| match e {
            End::Rect(r) => r.centre(),
            End::Point(p) => *p,
        };
        let (sc, tc) = (centre(&s), centre(&t));
        // Archi stores bendpoints relative to both ends and blends them.
        let n = l.bendpoints.len() as f64;
        let bends: Vec<Point> = l
            .bendpoints
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let w = (i as f64 + 1.0) / (n + 1.0);
                let a = Point {
                    x: sc.x + b.start_x.unwrap_or(0) as f64,
                    y: sc.y + b.start_y.unwrap_or(0) as f64,
                };
                let z = Point {
                    x: tc.x + b.end_x.unwrap_or(0) as f64,
                    y: tc.y + b.end_y.unwrap_or(0) as f64,
                };
                Point {
                    x: (1.0 - w) * a.x + w * z.x,
                    y: (1.0 - w) * a.y + w * z.y,
                }
            })
            .collect();
        let first = bends.first().copied().unwrap_or(tc);
        let last = bends.last().copied().unwrap_or(sc);
        let clip = |e: &End, towards: Point| match e {
            End::Rect(r) => r.edge_towards(towards),
            End::Point(p) => *p,
        };
        let mut points = vec![clip(&s, first)];
        points.extend(bends.iter().copied());
        points.push(clip(&t, last));
        if let Some(mut routed) = self.manhattan(l, &s_end(&s), &s_end(&t)) {
            // A line bowed apart from others on the same path (one bend
            // off the straight middle) keeps its side: its route shifts
            // across by the bow, its ends staying on their shapes.
            if let [b] = bends.as_slice() {
                if self.has_twin(l) {
                    let mid = Point {
                        x: (sc.x + tc.x) / 2.0,
                        y: (sc.y + tc.y) / 2.0,
                    };
                    let down = (tc.y - sc.y).abs() >= (tc.x - sc.x).abs();
                    let want = if down { b.x - mid.x } else { b.y - mid.y };
                    // The whole route moves by one amount, so it stays
                    // square; the amount keeps both ends on their shapes.
                    let (mut lo, mut hi) = (f64::MIN, f64::MAX);
                    let ends = [(routed.first().copied(), &s), (routed.last().copied(), &t)];
                    for (p, e) in ends {
                        if let (Some(p), End::Rect(r)) = (p, e) {
                            let (at, from, size) = if down {
                                (p.x, r.x, r.w)
                            } else {
                                (p.y, r.y, r.h)
                            };
                            lo = lo.max(from + 4.0 - at);
                            hi = hi.min(from + size - 4.0 - at);
                        }
                    }
                    if lo <= hi {
                        let by = want.clamp(lo, hi);
                        for p in routed.iter_mut() {
                            if down {
                                p.x += by;
                            } else {
                                p.y += by;
                            }
                        }
                    }
                }
            }
            points = routed;
        }

        let rel = self.concept(&l.relationship).cloned();
        if self.c4 {
            return Some(self.c4_line(l, rel.as_ref(), points));
        }
        if self.notation.drawn_here() {
            let role =
                notation::line_role(self.notation, self.translated.as_ref(), rel.as_ref(), l);
            if let Some(role) = role {
                return Some(self.drawn_line(l, rel.as_ref(), &role, points));
            }
        }
        let mut style =
            rel.as_ref()
                .map(relationship_style)
                .unwrap_or((Dash::Solid, Head::None, Head::None));
        let is_pictorial = |id: &ObjectId| self.pictorial.get(id).copied().unwrap_or(false);
        // Between pictures, lines are soft and say what they mean in words,
        // but keep their direction.
        let soft = is_pictorial(&l.source) && is_pictorial(&l.target);
        if soft {
            let arrow = |h: Head| match h {
                Head::None
                | Head::Dot
                | Head::Circle
                | Head::FilledDiamond
                | Head::HollowDiamond => Head::None,
                _ => Head::OpenArrow,
            };
            style = (Dash::Solid, arrow(style.1), arrow(style.2));
        }
        // Plain lines to and from notes and groups are dashed in Archi.
        let dash = if rel.is_none() && l.relationship.is_none() {
            Dash::Dashed
        } else {
            style.0
        };
        let mut text = if !l.name.is_empty() {
            l.name.clone()
        } else {
            rel.as_ref().map(|r| r.name.clone()).unwrap_or_default()
        };
        // An unnamed relationship says what it is, as a lighter word that
        // gives way where there is no room for it.
        let mut colour = Colour::BLACK;
        if text.is_empty() && (self.view.shows_relationship_types() || soft && self.verbs) {
            if let Some(r) = &rel {
                text = verb(r).to_string();
                colour = TYPE_INK;
                self.worded.insert(l.id.clone());
            }
        }
        // Archi adds an influence's strength (+, ++, -, 5...) to its label.
        if let Some(strength) = rel.as_ref().and_then(influence_strength) {
            if !text.contains(&strength) {
                text = format!("{text} {strength}").trim().to_string();
            }
        }
        let ends = self.line_ends(rel.as_ref());
        let mid = midpoint(&points);
        let (stroke, width) = if soft {
            (SOFT_LINE, 1.6)
        } else {
            (
                l.style
                    .get("lineColor")
                    .and_then(|c| Colour::parse(c))
                    .unwrap_or(Colour::BLACK),
                l.style
                    .get("lineWidth")
                    .and_then(|w| w.parse().ok())
                    .unwrap_or(1.0),
            )
        };
        self.items.push(Item::Line {
            id: l.id.clone(),
            points,
            stroke,
            width,
            dash,
            source_head: style.1,
            target_head: style.2,
            label: (!text.is_empty()).then(|| Label {
                text,
                align: Align::Centre,
                position: Align::Centre,
                colour,
                size: font_size(l.style.get("font")),
            }),
            label_at: None,
            ends,
        });
        Some(mid)
    }
}

impl Builder<'_> {
    /// A line in C4 notation: dashed grey, one open arrow from the one who
    /// uses to what is used, labelled with what it says and its technology.
    /// A serving line runs the other way (provider to consumer), so its
    /// arrow is at its source.
    fn c4_line(&mut self, l: &ViewConnection, rel: Option<&Concept>, points: Vec<Point>) -> Point {
        let serving = rel.is_some_and(|r| r.ty.local_name() == "ServingRelationship");
        let (source_head, target_head) = if serving {
            (Head::OpenArrow, Head::None)
        } else {
            (Head::None, Head::OpenArrow)
        };
        let name = if !l.name.is_empty() {
            l.name.clone()
        } else {
            rel.map(|r| r.name.clone()).unwrap_or_default()
        };
        // C4 has one relationship: every line between elements says "Uses"
        // unless it has words of its own.
        let words = match (name.is_empty(), rel) {
            (false, _) => name,
            (true, Some(_)) => "Uses".into(),
            (true, None) => String::new(),
        };
        let tech = rel.and_then(c4::line_technology);
        let text = if words.is_empty() {
            String::new()
        } else {
            c4::line_text(&words, tech.as_deref())
        };
        let ends = self.line_ends(rel);
        let mid = midpoint(&points);
        self.items.push(Item::Line {
            id: l.id.clone(),
            points,
            stroke: Colour(0x70, 0x70, 0x70),
            width: 1.0,
            dash: Dash::Dashed,
            source_head,
            target_head,
            label: (!text.is_empty()).then_some(Label {
                text,
                align: Align::Centre,
                position: Align::Centre,
                colour: Colour(0x44, 0x44, 0x44),
                size: 11.0,
            }),
            label_at: None,
            ends,
        });
        mid
    }
}

impl Builder<'_> {
    /// A shape in SysML, UML or OmniGraffle notation. Never a picture.
    fn drawn_shape(
        &mut self,
        o: &ViewObject,
        c: &Concept,
        role: &notation::Role,
        text: String,
        rect: Rect,
    ) {
        let holds = o.children.iter().any(|ch| ch.concept.is_some());
        // Lines join a small BPMN figure, not the room left for its name.
        if !holds {
            if let Some(f) = notation::figure_box(role.shape, &rect) {
                self.rects.insert(o.id.clone(), f);
            }
        }
        // A pool or lane names itself in its band, whatever it holds.
        let holds = holds || role.shape == notation::Shape::Pool;
        let (align, position) = if holds {
            (Align::Start, Align::Start)
        } else if role.shape.name_below() {
            (Align::Centre, Align::End)
        } else {
            (Align::Centre, Align::Centre)
        };
        let text = text.replace(&format!("{}\n\n\n", fit::TALLER), "");
        self.pictorial.insert(o.id.clone(), false);
        self.items.push(Item::Box {
            id: o.id.clone(),
            rect,
            figure: Figure::Drawn(role.shape, role.dashed),
            fill: Some(role.fill),
            stroke: role.stroke,
            shows: c.ty.clone(),
            look: Look::Figure,
            label: Some(Label {
                text,
                colour: if role.shape.name_below() {
                    Colour::BLACK
                } else {
                    role.ink
                },
                size: 12.0,
                align,
                position,
            }),
        });
        let inner = Point {
            x: rect.x,
            y: rect.y,
        };
        let level = level_rects(&o.children, inner, &self.fitted);
        for ch in &o.children {
            self.shape(ch, inner, &level);
        }
    }

    /// A line in SysML, UML or OmniGraffle notation.
    fn drawn_line(
        &mut self,
        l: &ViewConnection,
        rel: Option<&Concept>,
        role: &notation::LineRole,
        points: Vec<Point>,
    ) -> Point {
        let name = if !l.name.is_empty() {
            l.name.clone()
        } else {
            rel.map(|r| r.name.clone()).unwrap_or_default()
        };
        let text = notation::line_text(&name, role);
        let ends = self.line_ends(rel);
        let mid = midpoint(&points);
        self.items.push(Item::Line {
            id: l.id.clone(),
            points,
            stroke: role.colour,
            width: role.width,
            dash: role.dash,
            source_head: role.source_head,
            target_head: role.target_head,
            label: (!text.is_empty()).then(|| Label {
                text,
                align: Align::Centre,
                position: Align::Centre,
                colour: Colour::BLACK,
                size: font_size(l.style.get("font")),
            }),
            label_at: None,
            ends,
        });
        mid
    }
}

/// What a shape says in C4 notation: its name, its kind and technology in
/// brackets, then the first sentence of its description. Shapes holding
/// others keep to name and kind. A person leaves room for the head.
fn c4_text(c: &Concept, role: &c4::Role, holds: bool) -> String {
    // A name typed over two lines in Archi is one name here: the first
    // line of the text is always the whole name.
    let name = c.name.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut t = format!("{name}\n{}", role.caption());
    let outline = matches!(role.shape(holds), c4::Shape::Node | c4::Shape::Boundary);
    if !outline {
        let doc = c.documentation.trim();
        if !doc.is_empty() {
            let first = doc
                .split_inclusive(['.', '\n'])
                .next()
                .unwrap_or(doc)
                .trim();
            let first: String = if first.chars().count() > 90 {
                first.chars().take(88).collect::<String>() + "…"
            } else {
                first.to_string()
            };
            t.push_str("\n\n");
            t.push_str(&first);
        }
    }
    t
}

/// Each shape's C4 text, by shape id, for fitting boxes to it. A person's
/// text starts with blank lines where the head is drawn.
fn c4_texts(
    model: &Model,
    actor: &Actor,
    v: &View,
    roles: &HashMap<ObjectId, c4::Role>,
) -> HashMap<ObjectId, String> {
    fn walk(
        model: &Model,
        actor: &Actor,
        objs: &[ViewObject],
        roles: &HashMap<ObjectId, c4::Role>,
        out: &mut HashMap<ObjectId, String>,
    ) {
        for o in objs {
            walk(model, actor, &o.children, roles, out);
            let Some(c) = o.concept.as_ref().and_then(|id| model.get(actor, id).ok()) else {
                continue;
            };
            let Some(role) = roles.get(&c.id) else {
                continue;
            };
            let holds = o.children.iter().any(|ch| ch.concept.is_some());
            let mut t = c4_text(c, role, holds);
            if role.shape(holds) == c4::Shape::Person {
                t = format!("{}\n\n\n{t}", fit::TALLER);
            }
            out.insert(o.id.clone(), t);
        }
    }
    let mut out = HashMap::new();
    if !roles.is_empty() {
        walk(model, actor, &v.children, roles, &mut out);
    }
    out
}

/// The band above a C4 boundary that holds its name and kind.
const C4_BAND: f64 = 30.0;

/// Lines between pictures.
const SOFT_LINE: Colour = Colour(138, 145, 158);

/// The boxes of shapes side by side, in absolute coordinates.
fn level_rects(
    objs: &[ViewObject],
    origin: Point,
    fitted: &HashMap<ObjectId, Rect>,
) -> Vec<(ObjectId, Rect)> {
    objs.iter()
        .map(|o| {
            let r = fitted.get(&o.id).copied().unwrap_or_else(|| fit::saved(o));
            (
                o.id.clone(),
                Rect {
                    x: origin.x + r.x,
                    y: origin.y + r.y,
                    ..r
                },
            )
        })
        .collect()
}

/// Put each line's label where it covers no shape and no other label,
/// trying from the middle of the line outwards. A label `optional` says
/// Motif added (a verb between pictures) is left out where there is no
/// room; any other goes in the middle.
pub fn place_line_labels(items: &mut [Item], optional: impl Fn(&ObjectId) -> bool) {
    // Shapes that hold others are left out: lines run inside them.
    let holders: HashSet<ObjectId> = {
        let boxes: Vec<(&ObjectId, Rect)> = items
            .iter()
            .filter_map(|i| match i {
                Item::Box { id, rect, .. } => Some((id, *rect)),
                _ => None,
            })
            .collect();
        boxes
            .iter()
            .filter(|(id, r)| {
                boxes.iter().any(|(o, q)| {
                    o != id
                        && q.x >= r.x
                        && q.y >= r.y
                        && q.x + q.w <= r.x + r.w
                        && q.y + q.h <= r.y + r.h
                })
            })
            .map(|(id, _)| (*id).clone())
            .collect()
    };
    let mut taken: Vec<Rect> = vec![];
    // A holder's name sits across its top edge: inside it in notation,
    // just above it as a region of pictures.
    let mut bands: Vec<Rect> = vec![];
    for i in items.iter() {
        let Item::Box {
            id,
            rect,
            look,
            label,
            ..
        } = i
        else {
            continue;
        };
        if holders.contains(id) {
            bands.push(Rect {
                y: rect.y - 24.0,
                h: 24.0 + 22.0_f64.min(rect.h),
                ..*rect
            });
        } else {
            taken.push(match look {
                Look::Picture(p) if !p.name_beside => {
                    fit::picture_footprint(*rect, label.as_ref().map_or("", |l| l.text.as_str()))
                }
                _ => *rect,
            });
        }
    }
    // Every line's stretches, so a label keeps off other lines too.
    let stretches: Vec<(ObjectId, Rect)> = items
        .iter()
        .filter_map(|i| match i {
            Item::Line { id, points, .. } => Some((id, points)),
            _ => None,
        })
        .flat_map(|(id, ps)| {
            ps.windows(2).map(move |w| {
                let (x0, x1) = (w[0].x.min(w[1].x), w[0].x.max(w[1].x));
                let (y0, y1) = (w[0].y.min(w[1].y), w[0].y.max(w[1].y));
                (
                    id.clone(),
                    Rect {
                        x: x0 - 1.0,
                        y: y0 - 1.0,
                        w: x1 - x0 + 2.0,
                        h: y1 - y0 + 2.0,
                    },
                )
            })
        })
        .collect();
    // Cardinality at line ends is kept clear too.
    for i in items.iter() {
        if let Item::Line { points, ends, .. } = i {
            for (text, at) in ends.iter().zip(end_spots(points, ends)) {
                if let (Some(t), Some(p)) = (text, at) {
                    let w = text_width(t, 10.0) + 4.0;
                    taken.push(Rect {
                        x: p.x - w / 2.0,
                        y: p.y - 7.0,
                        w,
                        h: 14.0,
                    });
                }
            }
        }
    }
    for item in items.iter_mut() {
        let Item::Line {
            id,
            points,
            label,
            label_at,
            ..
        } = item
        else {
            continue;
        };
        let Some(l) = label.as_ref() else { continue };
        let w = text_width(&l.text, l.size.min(12.0)) + 10.0;
        let h = l.size.min(12.0) * 1.4;
        let all: Vec<Rect> = taken.iter().chain(&bands).copied().collect();
        let others: Vec<Rect> = all
            .iter()
            .copied()
            .chain(stretches.iter().filter(|(o, _)| o != id).map(|(_, r)| *r))
            .collect();
        let found = if optional(id) {
            fit::label_spot_near(points, w, h, &others)
                .or_else(|| fit::label_spot_near(points, w, h, &all))
        } else {
            fit::label_spot(points, w, h, &others)
        };
        let spot = match found {
            Some(p) => Some(p),
            None if optional(id) => None,
            None => match fit::label_spot(points, w, h, &all) {
                Some(p) => Some(p),
                // A name the line was given is always shown, where it
                // covers least.
                None => fit::least_crowded(points, w, h, &taken, &bands),
            },
        };
        match spot {
            Some(p) => {
                *label_at = Some(p);
                taken.push(Rect {
                    x: p.x - w / 2.0,
                    y: p.y - h / 2.0,
                    w,
                    h,
                });
            }
            None if optional(id) => *label = None,
            None => {}
        }
    }
}

/// Where a shape's picture goes: a square centred a little above the
/// shape's centre, leaving room for the name underneath.
pub fn picture_square(r: Rect) -> Rect {
    let s = (r.w * 0.8).min(r.h + 30.0).clamp(48.0, 74.0);
    let c = r.centre();
    Rect {
        x: c.x - s / 2.0,
        y: c.y - s / 2.0 - 7.0,
        w: s,
        h: s,
    }
}

/// A relationship in plain words, read from source to target, for lines
/// between pictures.
pub fn verb(r: &Concept) -> &'static str {
    let access = r.attributes.get("accessType").and_then(|v| match v {
        motif_meta::Value::String(s) => Some(s.as_str()),
        _ => Option::None,
    });
    match r.ty.local_name() {
        "CompositionRelationship" => "made of",
        "AggregationRelationship" => "has",
        "AssignmentRelationship" => "assigned to",
        "RealizationRelationship" => "realises",
        "ServingRelationship" => "serves",
        "AccessRelationship" => match access.unwrap_or("write") {
            "read" => "reads",
            "access" => "uses",
            "readwrite" => "reads and writes",
            _ => "writes",
        },
        "InfluenceRelationship" => "influences",
        "TriggeringRelationship" => "then",
        "FlowRelationship" => "flows to",
        "SpecializationRelationship" => "a kind of",
        _ => "linked to",
    }
}

/// An influence's strength (`+`, `++`, `-`, `5`...), when it has one.
pub fn influence_strength(r: &Concept) -> Option<String> {
    if r.ty.local_name() != "InfluenceRelationship" {
        return None;
    }
    match r.attributes.get("strength")? {
        motif_meta::Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

/// Where a line's end labels (its cardinality) go: just along the line
/// from each end and off to one side, above a level line and to the
/// right of an upright one, so they sit clear of the arrowhead. Where the
/// two would meet on a short line, the target's goes to the other side.
pub fn end_spots(points: &[Point], ends: &[Option<String>; 2]) -> [Option<Point>; 2] {
    let spot = |tip: Point, next: Point, flip: bool| {
        let (dx, dy) = (next.x - tip.x, next.y - tip.y);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            return None;
        }
        let (ux, uy) = (dx / len, dy / len);
        // Across the line, to the upper side (or the right when upright).
        let (mut px, mut py) = (-uy, ux);
        if py > 0.3 || (py.abs() <= 0.3 && px < 0.0) {
            px = -px;
            py = -py;
        }
        if flip {
            px = -px;
            py = -py;
        }
        let along = 16.0_f64.min(len / 2.0);
        Some(Point {
            x: tip.x + ux * along + px * 9.0,
            y: tip.y + uy * along + py * 9.0,
        })
    };
    let [first, second, ..] = points else {
        return [None, None];
    };
    let n = points.len();
    let (last, before) = (points[n - 1], points[n - 2]);
    let s = spot(*first, *second, false);
    let mut t = spot(last, before, false);
    if let (Some(a), Some(b), Some(sa), Some(tb)) = (s, t, &ends[0], &ends[1]) {
        let half = (text_width(sa, 10.0) + text_width(tb, 10.0)) / 2.0 + 4.0;
        if (a.x - b.x).abs() < half && (a.y - b.y).abs() < 14.0 {
            t = spot(last, before, true);
        }
    }
    [s, t]
}

/// The point halfway along a polyline, where line labels go.
pub fn midpoint(points: &[Point]) -> Point {
    let seg = |a: Point, b: Point| ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
    let total: f64 = points.windows(2).map(|w| seg(w[0], w[1])).sum();
    let mut left = total / 2.0;
    for w in points.windows(2) {
        let d = seg(w[0], w[1]);
        if d >= left && d > 0.0 {
            let f = left / d;
            return Point {
                x: w[0].x + (w[1].x - w[0].x) * f,
                y: w[0].y + (w[1].y - w[0].y) * f,
            };
        }
        left -= d;
    }
    points[0]
}

/// ArchiMate's line notation: dash, source end, target end.
fn relationship_style(r: &Concept) -> (Dash, Head, Head) {
    let access = r.attributes.get("accessType").and_then(|v| match v {
        motif_meta::Value::String(s) => Some(s.as_str()),
        _ => Option::None,
    });
    let directed = r.attributes.get("directed") == Some(&motif_meta::Value::Boolean(true));
    notation(r.ty.local_name(), access, directed)
}

/// ArchiMate's line notation for a relationship type: dash, source end,
/// target end. `access` is the access type of an access relationship.
pub fn notation(local_name: &str, access: Option<&str>, directed: bool) -> (Dash, Head, Head) {
    use Head::*;
    match local_name {
        "CompositionRelationship" => (Dash::Solid, FilledDiamond, None),
        "AggregationRelationship" => (Dash::Solid, HollowDiamond, None),
        "AssignmentRelationship" => (Dash::Solid, Dot, FilledArrow),
        "RealizationRelationship" => (Dash::Dashed, None, HollowTriangle),
        "ServingRelationship" => (Dash::Solid, None, OpenArrow),
        "AccessRelationship" => match access.unwrap_or("write") {
            "read" => (Dash::Dotted, OpenArrow, None),
            "access" => (Dash::Dotted, None, None),
            "readwrite" => (Dash::Dotted, OpenArrow, OpenArrow),
            _ => (Dash::Dotted, None, OpenArrow),
        },
        "InfluenceRelationship" => (Dash::Dashed, None, OpenArrow),
        "TriggeringRelationship" => (Dash::Solid, None, FilledArrow),
        "FlowRelationship" => (Dash::Dashed, None, FilledArrow),
        "SpecializationRelationship" => (Dash::Solid, None, HollowTriangle),
        "AssociationRelationship" => (Dash::Solid, None, if directed { OpenArrow } else { None }),
        _ => (Dash::Solid, None, None),
    }
}

/// Archi's default fill colours by layer.
pub fn layer_colour(registry: &Registry, ty: &TypeRef) -> Colour {
    let is = |n: &str| registry.is_a(ty, &motif_archimate::t(n));
    match ty.local_name() {
        "Location" => return Colour(251, 184, 117),
        "Grouping" => return Colour(255, 255, 255),
        _ => {}
    }
    if is("StrategyElement") {
        Colour(245, 222, 170)
    } else if is("BusinessElement") {
        Colour(255, 255, 181)
    } else if is("ApplicationElement") {
        Colour(181, 255, 255)
    } else if is("TechnologyElement") || is("PhysicalElement") {
        Colour(201, 231, 183)
    } else if is("MotivationElement") {
        Colour(204, 204, 255)
    } else if is("ImplementationMigrationElement") {
        if matches!(ty.local_name(), "Plateau" | "Gap") {
            Colour(224, 255, 224)
        } else {
            Colour(255, 224, 224)
        }
    } else {
        Colour::WHITE
    }
}

/// Archi stores fonts as SWT font data, e.g. `1|Segoe UI|9.0|1|WINDOWS|...`.
fn font_size(font: Option<&String>) -> f64 {
    font.and_then(|f| f.split('|').nth(2))
        .and_then(|s| s.parse::<f64>().ok())
        .map(|pt| pt * 4.0 / 3.0)
        .unwrap_or(12.0)
}

// ---------------------------------------------------------------------------
// SVG

/// Draw a scene as a standalone SVG document. Output is deterministic, so
/// exported views diff cleanly in Git.
pub fn svg(scene: &Scene) -> String {
    let b = scene.bounds;
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}" width="{}" height="{}" font-family="Helvetica, Arial, sans-serif">"#,
        n(b.x),
        n(b.y),
        n(b.w),
        n(b.h),
        n(b.w),
        n(b.h)
    );
    let _ = writeln!(s, "<title>{}</title>", esc(&scene.title));
    let _ = writeln!(
        s,
        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#ffffff"/>"##,
        n(b.x),
        n(b.y),
        n(b.w),
        n(b.h)
    );
    // Each picture once, used wherever it appears.
    let mut pics: HashMap<&str, usize> = HashMap::new();
    for item in &scene.items {
        if let Item::Box { look, .. } = item {
            if let Some(href) = look.picture().and_then(|p| p.href.as_deref()) {
                let next = pics.len();
                if let std::collections::hash_map::Entry::Vacant(e) = pics.entry(href) {
                    e.insert(next);
                    if next == 0 {
                        s.push_str("<defs>\n");
                    }
                    let _ = writeln!(
                        s,
                        r#"<image id="pic{next}" width="64" height="64" preserveAspectRatio="xMidYMid meet" href="{}"/>"#,
                        esc(href)
                    );
                }
            }
        }
    }
    if !pics.is_empty() {
        s.push_str("</defs>\n");
    }
    for item in &scene.items {
        match item {
            Item::Box {
                id,
                rect,
                figure,
                fill,
                stroke,
                shows,
                look,
                label,
            } => draw_box(
                &mut s,
                id,
                rect,
                *figure,
                *fill,
                *stroke,
                shows,
                look,
                &pics,
                label.as_ref(),
            ),
            Item::Line {
                id,
                points,
                stroke,
                width,
                dash,
                source_head,
                target_head,
                label,
                label_at,
                ends,
            } => draw_line(
                &mut s,
                id,
                points,
                *stroke,
                *width,
                *dash,
                *source_head,
                *target_head,
                label.as_ref(),
                *label_at,
                ends,
            ),
        }
    }
    // Boundary and node names last, on white, so lines never run through
    // them.
    for item in &scene.items {
        if let Item::Box {
            rect,
            figure,
            label: Some(l),
            ..
        } = item
        {
            if is_outline(*figure) {
                let placed = place_label(rect, *figure, l);
                let w = placed
                    .lines
                    .iter()
                    .map(|(t, _)| text_width(t, l.size))
                    .fold(0.0, f64::max);
                if let (Some((_, first)), Some((_, last))) =
                    (placed.lines.first(), placed.lines.last())
                {
                    let _ = write!(
                        s,
                        r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#ffffff" fill-opacity="0.92"/>"##,
                        n(first.x - 3.0),
                        n(first.y - l.size),
                        n(w + 6.0),
                        n(last.y - first.y + l.size * 1.35)
                    );
                }
                let _ = write!(
                    s,
                    r#"<text font-size="{}" fill="{}">"#,
                    n(l.size),
                    l.colour.hex()
                );
                for (line, p) in &placed.lines {
                    let _ = write!(
                        s,
                        r#"<tspan x="{}" y="{}">{}</tspan>"#,
                        n(p.x),
                        n(p.y),
                        esc(line)
                    );
                }
                s.push_str("</text>\n");
            }
        }
    }
    s.push_str("</svg>\n");
    s
}

#[allow(clippy::too_many_arguments)]
fn draw_box(
    s: &mut String,
    id: &ObjectId,
    r: &Rect,
    figure: Figure,
    fill: Option<Colour>,
    stroke: Colour,
    shows: &TypeRef,
    look: &Look,
    pics: &HashMap<&str, usize>,
    label: Option<&Label>,
) {
    let fill_colour = fill;
    let fill = fill.map(|c| c.hex()).unwrap_or_else(|| "none".into());
    let st = stroke.hex();
    let _ = write!(
        s,
        r#"<g id="{}" data-type="{}">"#,
        esc(&id.0),
        esc(shows.as_str())
    );
    match look {
        Look::Figure | Look::Filled(_) => {}
        Look::Picture(p) => {
            // The picture replaces the figure; the name goes underneath.
            let name = label.map(|l| l.text.as_str()).unwrap_or("");
            let _ = write!(
                s,
                "<title>{}{}</title>",
                esc(name),
                esc(&format!(" · {}", type_words(shows)))
            );
            picture(s, p, shows, fill_colour, pics);
            if let (Some(l), true) = (label, p.name_beside) {
                let size = l.size.min(12.0);
                let x = p.at.x + p.at.w + 5.0;
                let lines = wrap(&l.text, (r.x + r.w - x).max(40.0), size);
                let lines = &lines[..lines.len().min(3)];
                let top = p.at.centre().y - (lines.len() as f64 - 1.0) * size * 0.6 + size * 0.35;
                let _ = write!(
                    s,
                    r#"<text font-size="{}" fill="{}">"#,
                    n(size),
                    l.colour.hex()
                );
                for (i, line) in lines.iter().enumerate() {
                    let _ = write!(
                        s,
                        r#"<tspan x="{}" y="{}">{}</tspan>"#,
                        n(x),
                        n(top + i as f64 * size * 1.2),
                        esc(line)
                    );
                }
                s.push_str("</text></g>\n");
                return;
            }
            if let Some(l) = label {
                let size = l.size.min(12.0);
                let c = p.at.centre();
                let _ = write!(
                    s,
                    r#"<text font-size="{}" fill="{}" text-anchor="middle">"#,
                    n(size),
                    l.colour.hex()
                );
                for (i, line) in fit::picture_name(*r, &l.text).iter().enumerate() {
                    let _ = write!(
                        s,
                        r#"<tspan x="{}" y="{}">{}</tspan>"#,
                        n(c.x),
                        n(p.at.y + p.at.h + size * (1.0 + 1.2 * i as f64)),
                        esc(line)
                    );
                }
                s.push_str("</text>");
            }
            s.push_str("</g>\n");
            return;
        }
        Look::Region(p) => {
            let tint = fill_colour.unwrap_or(Colour(232, 234, 238));
            let _ = write!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="12" fill="{}" fill-opacity="0.35" stroke="{}" stroke-width="1.5"/>"#,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h),
                tint.hex(),
                tint.hex()
            );
            let name = label.map(|l| l.text.as_str()).unwrap_or("");
            match p {
                Some(p) => {
                    picture(s, p, shows, fill_colour, pics);
                    let _ = write!(
                        s,
                        r##"<text x="{}" y="{}" font-size="12" font-weight="bold" fill="#1d1d1f">{}</text>"##,
                        n(p.at.x + p.at.w + 2.0),
                        n(r.y - 5.0),
                        esc(name)
                    );
                }
                None => {
                    let _ = write!(
                        s,
                        r##"<text x="{}" y="{}" font-size="12" font-weight="bold" fill="#1d1d1f">{}</text>"##,
                        n(r.x + 12.0),
                        n(r.y + 18.0),
                        esc(name)
                    );
                }
            }
            s.push_str("</g>\n");
            return;
        }
    }
    match figure {
        Figure::Rectangle => {
            let _ = write!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{fill}" stroke="{st}"/>"#,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h)
            );
        }
        Figure::Rounded => {
            let _ = write!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="10" fill="{fill}" stroke="{st}"/>"#,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h)
            );
        }
        Figure::Note => {
            let f = 10.0_f64.min(r.w).min(r.h);
            let _ = write!(
                s,
                r#"<path d="M{} {}H{}L{} {}V{}H{}Z" fill="{fill}" stroke="{st}"/>"#,
                n(r.x),
                n(r.y),
                n(r.x + r.w - f),
                n(r.x + r.w),
                n(r.y + f),
                n(r.y + r.h),
                n(r.x)
            );
        }
        Figure::Group => {
            let tab_w = group_tab_width(r, label);
            let _ = write!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="18" fill="{fill}" stroke="{st}"/><rect x="{}" y="{}" width="{}" height="{}" fill="{fill}" stroke="{st}"/>"#,
                n(r.x),
                n(r.y),
                n(tab_w),
                n(r.x),
                n(r.y + 18.0),
                n(r.w),
                n((r.h - 18.0).max(0.0))
            );
        }
        Figure::C4(shape) => c4_figure(s, r, shape, &fill, &st),
        Figure::Drawn(shape, dashed) => drawn_figure(s, r, shape, dashed, &fill, &st),
        Figure::Junction { or } => {
            let c = r.centre();
            let f = if or {
                "#ffffff".to_string()
            } else {
                st.clone()
            };
            let _ = write!(
                s,
                r#"<circle cx="{}" cy="{}" r="{}" fill="{f}" stroke="{st}"/>"#,
                n(c.x),
                n(c.y),
                n(r.w.min(r.h) / 2.0)
            );
        }
    }
    if let Look::Filled(p) = look {
        picture(s, p, shows, fill_colour, pics);
    }
    // A boundary's or node's name is drawn after the lines (see `svg`).
    let label = label.filter(|_| !is_outline(figure));
    if let Some(l) = label {
        let placed = place_label(r, figure, l);
        let anchor = match placed.align {
            Align::Start => "start",
            Align::Centre => "middle",
            Align::End => "end",
        };
        let _ = write!(
            s,
            r#"<text font-size="{}" fill="{}" text-anchor="{anchor}">"#,
            n(l.size),
            l.colour.hex()
        );
        for (line, p) in &placed.lines {
            let _ = write!(
                s,
                r#"<tspan x="{}" y="{}">{}</tspan>"#,
                n(p.x),
                n(p.y),
                esc(line)
            );
        }
        s.push_str("</text>");
    }
    s.push_str("</g>\n");
}

/// A C4 shape, in SVG.
fn c4_figure(s: &mut String, r: &Rect, shape: c4::Shape, fill: &str, st: &str) {
    match shape {
        c4::Shape::Box => {
            let _ = write!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="8" fill="{fill}" stroke="{st}"/>"#,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h)
            );
        }
        c4::Shape::Browser => {
            let _ = write!(
                s,
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="8" fill="{fill}" stroke="{st}"/><path d="M{} {}H{}" stroke="{st}"/><circle cx="{}" cy="{}" r="2.5" fill="#ffffff"/><circle cx="{}" cy="{}" r="2.5" fill="#ffffff"/>"##,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h),
                n(r.x),
                n(r.y + 14.0),
                n(r.x + r.w),
                n(r.x + 9.0),
                n(r.y + 7.0),
                n(r.x + 17.0),
                n(r.y + 7.0)
            );
        }
        c4::Shape::Node => {
            let _ = write!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="{fill}" stroke="{st}"/>"#,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h)
            );
        }
        c4::Shape::Boundary => {
            let _ = write!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="4" fill="none" stroke="{st}" stroke-dasharray="7 4" stroke-width="1.5"/>"#,
                n(r.x),
                n(r.y),
                n(r.w),
                n(r.h)
            );
        }
        c4::Shape::Person => {
            let g = c4_person(r);
            let _ = write!(
                s,
                r#"<circle cx="{}" cy="{}" r="{}" fill="{fill}" stroke="{st}"/><rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{fill}" stroke="{st}"/>"#,
                n(g.head.x),
                n(g.head.y),
                n(g.radius),
                n(g.body.x),
                n(g.body.y),
                n(g.body.w),
                n(g.body.h),
                n(g.radius)
            );
        }
        c4::Shape::Cylinder => {
            let e = (r.h * 0.12).clamp(6.0, 14.0);
            let (x0, x1, y0, y1) = (r.x, r.x + r.w, r.y + e, r.y + r.h - e);
            let rx = r.w / 2.0;
            let _ = write!(
                s,
                r#"<path d="M{x0} {y0}A{rx} {e} 0 0 1 {x1} {y0}V{y1}A{rx} {e} 0 0 1 {x0} {y1}Z" fill="{fill}" stroke="{st}"/><path d="M{x0} {y0}A{rx} {e} 0 0 0 {x1} {y0}" fill="none" stroke="{st}"/>"#,
                x0 = n(x0),
                x1 = n(x1),
                y0 = n(y0),
                y1 = n(y1),
                rx = n(rx),
                e = n(e)
            );
        }
        c4::Shape::Pipe => {
            let e = (r.w * 0.06).clamp(6.0, 14.0);
            let (x0, x1, y0, y1) = (r.x + e, r.x + r.w - e, r.y, r.y + r.h);
            let ry = r.h / 2.0;
            let _ = write!(
                s,
                r#"<path d="M{x0} {y0}H{x1}A{e} {ry} 0 0 1 {x1} {y1}H{x0}A{e} {ry} 0 0 1 {x0} {y0}Z" fill="{fill}" stroke="{st}"/><path d="M{x1} {y0}A{e} {ry} 0 0 0 {x1} {y1}" fill="none" stroke="{st}"/>"#,
                x0 = n(x0),
                x1 = n(x1),
                y0 = n(y0),
                y1 = n(y1),
                ry = n(ry),
                e = n(e)
            );
        }
    }
}

/// A SysML, UML or OmniGraffle shape, in SVG.
fn drawn_figure(
    s: &mut String,
    r: &Rect,
    shape: notation::Shape,
    dashed: bool,
    fill: &str,
    st: &str,
) {
    let parts = notation::outline(shape, r);
    let count = parts.len();
    let dash = if dashed {
        r#" stroke-dasharray="6 4""#
    } else {
        ""
    };
    for (i, part) in parts.iter().enumerate() {
        let mut d = String::new();
        for step in &part.steps {
            match step {
                notation::Step::Move(p) => {
                    let _ = write!(d, "M{} {}", n(p.x), n(p.y));
                }
                notation::Step::Line(p) => {
                    let _ = write!(d, "L{} {}", n(p.x), n(p.y));
                }
                notation::Step::Curve(a, b, p) => {
                    let _ = write!(
                        d,
                        "C{} {} {} {} {} {}",
                        n(a.x),
                        n(a.y),
                        n(b.x),
                        n(b.y),
                        n(p.x),
                        n(p.y)
                    );
                }
                notation::Step::Close => d.push('Z'),
            }
        }
        let f = match (part.filled, part.ink) {
            (_, true) => st,
            (true, false) => fill,
            (false, false) => "none",
        };
        let stroke = if notation::unstroked(shape, i, count) {
            "none"
        } else {
            st
        };
        let _ = write!(s, r#"<path d="{d}" fill="{f}" stroke="{stroke}"{dash}/>"#);
    }
}

/// A C4 boundary or node: an outline whose name sits at its top left.
pub fn is_outline(f: Figure) -> bool {
    matches!(
        f,
        Figure::C4(c4::Shape::Boundary) | Figure::C4(c4::Shape::Node)
    )
}

/// Where a C4 person's head and body go in its box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PersonShape {
    pub head: Point,
    pub radius: f64,
    pub body: Rect,
}

/// A C4 person in a box: a head at the top, a rounded body under it that
/// holds the text.
pub fn c4_person(r: &Rect) -> PersonShape {
    let radius = (r.h * 0.17).clamp(10.0, 24.0);
    let head = Point {
        x: r.x + r.w / 2.0,
        y: r.y + radius,
    };
    let top = r.y + radius * 1.7;
    PersonShape {
        head,
        radius,
        body: Rect {
            x: r.x,
            y: top,
            w: r.w,
            h: r.y + r.h - top,
        },
    }
}

/// A picture, or a token naming the type when there is none.
fn picture(
    s: &mut String,
    p: &Picture,
    shows: &TypeRef,
    fill: Option<Colour>,
    pics: &HashMap<&str, usize>,
) {
    let a = p.at;
    match p.href.as_deref().and_then(|h| pics.get(h)) {
        Some(i) => {
            let _ = write!(
                s,
                r##"<use href="#pic{i}" transform="translate({} {}) scale({})"/>"##,
                n(a.x),
                n(a.y),
                n(a.w / 64.0)
            );
        }
        None => {
            let inset = a.w * 0.08;
            let _ = write!(
                s,
                r##"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="{}" stroke="#5c5c5c"/>"##,
                n(a.x + inset),
                n(a.y + inset),
                n(a.w - 2.0 * inset),
                n(a.h - 2.0 * inset),
                n(a.w * 0.18),
                fill.unwrap_or(Colour::WHITE).hex()
            );
            let size = (a.w / 6.0).clamp(7.0, 10.0);
            let lines = wrap(&type_words(shows), a.w - 2.0 * inset - 4.0, size);
            let top = a.y + a.h / 2.0 - (lines.len() as f64 - 1.0) * size * 0.6 + size * 0.35;
            let _ = write!(
                s,
                r##"<text font-size="{}" fill="#1d1d1f" text-anchor="middle">"##,
                n(size)
            );
            for (i, line) in lines.iter().enumerate() {
                let _ = write!(
                    s,
                    r#"<tspan x="{}" y="{}">{}</tspan>"#,
                    n(a.x + a.w / 2.0),
                    n(top + i as f64 * size * 1.2),
                    esc(line)
                );
            }
            s.push_str("</text>");
        }
    }
}

/// A type's name in words: `BusinessActor` reads "Business Actor".
pub fn type_words(ty: &TypeRef) -> String {
    let mut out = String::new();
    for (i, ch) in ty.local_name().chars().enumerate() {
        if i > 0 && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_line(
    s: &mut String,
    id: &ObjectId,
    points: &[Point],
    stroke: Colour,
    width: f64,
    dash: Dash,
    source_head: Head,
    target_head: Head,
    label: Option<&Label>,
    label_at: Option<Point>,
    ends: &[Option<String>; 2],
) {
    let st = stroke.hex();
    let d: Vec<String> = points
        .iter()
        .enumerate()
        .map(|(i, p)| format!("{}{} {}", if i == 0 { "M" } else { "L" }, n(p.x), n(p.y)))
        .collect();
    let dash_attr = match dash {
        Dash::Solid => "",
        Dash::Dashed => r#" stroke-dasharray="6 4""#,
        Dash::Dotted => r#" stroke-dasharray="2 3""#,
    };
    let _ = write!(
        s,
        r#"<g id="{}"><path d="{}" fill="none" stroke="{st}" stroke-width="{}"{dash_attr}/>"#,
        esc(&id.0),
        d.join(""),
        n(width)
    );
    if points.len() >= 2 {
        head(s, points[1], points[0], source_head, &st);
        head(
            s,
            points[points.len() - 2],
            points[points.len() - 1],
            target_head,
            &st,
        );
    }
    if let Some(l) = label {
        // On a halo of the page's colour, so the line never runs through it.
        let m = label_at.unwrap_or_else(|| midpoint(points));
        let _ = write!(
            s,
            r#"<text x="{}" y="{}" font-size="{}" fill="{}" text-anchor="middle" stroke="white" stroke-width="3" stroke-linejoin="round" paint-order="stroke">{}</text>"#,
            n(m.x),
            n(m.y + l.size * 0.35),
            n(l.size),
            l.colour.hex(),
            esc(&l.text)
        );
    }
    for (text, at) in ends.iter().zip(end_spots(points, ends)) {
        if let (Some(text), Some(at)) = (text, at) {
            let _ = write!(
                s,
                r#"<text class="cardinality" x="{}" y="{}" font-size="10" fill="{}" text-anchor="middle" stroke="white" stroke-width="3" stroke-linejoin="round" paint-order="stroke">{}</text>"#,
                n(at.x),
                n(at.y + 3.5),
                st,
                esc(text)
            );
        }
    }
    s.push_str("</g>\n");
}

/// Draw a line end at `tip`, for a line arriving from `from`.
fn head(s: &mut String, from: Point, tip: Point, h: Head, st: &str) {
    let Some(shape) = head_shape(from, tip, h) else {
        return;
    };
    let poly = |pts: &[Point]| {
        pts.iter()
            .map(|p| format!("{},{}", n(p.x), n(p.y)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let _ = match shape {
        HeadShape::Open(pts) => write!(
            s,
            r#"<polyline points="{}" fill="none" stroke="{st}"/>"#,
            poly(&pts)
        ),
        HeadShape::Closed { points, filled } => write!(
            s,
            r#"<polygon points="{}" fill="{}" stroke="{st}"/>"#,
            poly(&points),
            if filled { st } else { "#ffffff" }
        ),
        HeadShape::Dot { centre, radius } => write!(
            s,
            r#"<circle cx="{}" cy="{}" r="{}" fill="{st}"/>"#,
            n(centre.x),
            n(centre.y),
            n(radius)
        ),
    };
}

/// The geometry of a line end, for any backend to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum HeadShape {
    /// An open polyline in the line's colour.
    Open(Vec<Point>),
    /// A closed polygon, filled with the line's colour or with white.
    Closed {
        points: Vec<Point>,
        filled: bool,
    },
    Dot {
        centre: Point,
        radius: f64,
    },
}

/// The line end at `tip` for a line arriving from `from`.
pub fn head_shape(from: Point, tip: Point, h: Head) -> Option<HeadShape> {
    let (dx, dy) = (tip.x - from.x, tip.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    let at = |back: f64, side: f64| Point {
        x: tip.x - ux * back - uy * side,
        y: tip.y - uy * back + ux * side,
    };
    Some(match h {
        Head::None => return None,
        Head::OpenArrow => HeadShape::Open(vec![at(10.0, 5.0), tip, at(10.0, -5.0)]),
        Head::FilledArrow => HeadShape::Closed {
            points: vec![at(10.0, 5.0), tip, at(10.0, -5.0)],
            filled: true,
        },
        Head::HollowTriangle => HeadShape::Closed {
            points: vec![at(12.0, 6.0), tip, at(12.0, -6.0)],
            filled: false,
        },
        Head::FilledDiamond | Head::HollowDiamond => HeadShape::Closed {
            points: vec![tip, at(7.0, 4.0), at(14.0, 0.0), at(7.0, -4.0)],
            filled: h == Head::FilledDiamond,
        },
        Head::Dot => HeadShape::Dot {
            centre: at(3.0, 0.0),
            radius: 3.0,
        },
        Head::Circle => HeadShape::Closed {
            points: (0..12)
                .map(|i| {
                    let a = i as f64 / 12.0 * std::f64::consts::TAU;
                    at(4.0 + 4.0 * a.cos(), 4.0 * a.sin())
                })
                .collect(),
            filled: false,
        },
    })
}

/// A label broken into lines, each with the point its baseline starts from
/// (or is centred on, or ends at, by `align`).
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedLabel {
    pub align: Align,
    pub lines: Vec<(String, Point)>,
}

/// Where a box's label goes: wrapped to the box, positioned as Archi does,
/// and in the tab for groups.
pub fn place_label(r: &Rect, figure: Figure, l: &Label) -> PlacedLabel {
    let (area, lines) = if figure == Figure::Group {
        let tab = Rect {
            h: 18.0,
            w: group_tab_width(r, Some(l)),
            ..*r
        };
        (tab, vec![l.text.lines().next().unwrap_or("").to_string()])
    } else {
        (*r, wrap(&l.text, r.w - 10.0, l.size))
    };
    let lh = l.size * 1.2;
    let block = lh * lines.len() as f64;
    let x = match l.align {
        Align::Start => area.x + 5.0,
        Align::Centre => area.x + area.w / 2.0,
        Align::End => area.x + area.w - 5.0,
    };
    let top = match l.position {
        Align::Start => area.y + 3.0,
        Align::Centre => area.y + (area.h - block) / 2.0,
        Align::End => area.y + area.h - block - 3.0,
    };
    PlacedLabel {
        align: l.align,
        lines: lines
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    t,
                    Point {
                        x,
                        y: top + l.size + lh * i as f64,
                    },
                )
            })
            .collect(),
    }
}

/// A group's tab fits its title, within the group's width.
fn group_tab_width(r: &Rect, label: Option<&Label>) -> f64 {
    let text = label
        .map(|l| text_width(l.text.lines().next().unwrap_or(""), l.size) + 10.0)
        .unwrap_or(60.0);
    text.max(60.0).min(r.w)
}

/// How wide text is drawn, from Helvetica's widths and a little over, so
/// a name measured to fit does fit in the system font too.
pub(crate) fn text_width(text: &str, size: f64) -> f64 {
    let units: u32 = text.chars().map(advance).sum();
    units as f64 / 1000.0 * size * 1.1
}

/// Helvetica's advance width of a character, in thousandths of an em.
fn advance(c: char) -> u32 {
    match c {
        ' ' | 'f' | 't' | 'I' | '.' | ',' | ':' | ';' | '!' | '/' | '[' | ']' => 278,
        'i' | 'j' | 'l' | '\'' | '|' => 222,
        'r' | '-' | '(' | ')' => 333,
        'c' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' | 'J' => 500,
        'm' | 'M' => 833,
        'w' | 'C' | 'D' | 'H' | 'N' | 'R' | 'U' => 722,
        'F' | 'T' | 'Z' => 611,
        'G' | 'O' | 'Q' => 778,
        'W' => 944,
        'A' | 'B' | 'E' | 'K' | 'P' | 'S' | 'V' | 'X' | 'Y' | '&' => 667,
        '"' => 355,
        _ if c.is_ascii() => 556,
        // Wide scripts and symbols: a full em.
        _ if (c as u32) >= 0x2E80 => 1000,
        _ => 600,
    }
}

/// Greedy word wrap at measured widths. Words are never split: a word
/// wider than the line has a line of its own.
pub(crate) fn wrap(text: &str, width: f64, size: f64) -> Vec<String> {
    let mut out = vec![];
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            if !line.is_empty() && text_width(&format!("{line} {word}"), size) > width {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        out.push(line);
    }
    out
}

/// A number for SVG: at most two decimals, no trailing zeros.
pub(crate) fn n(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    let s = format!("{r:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

pub(crate) fn esc(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The file (no folder or extension) a vendor symbol set draws a domain
/// kind with, worked out once per set and kind.
fn kind_icon(set: &str, domain: &str, kind: &str) -> Option<String> {
    use std::sync::{Mutex, OnceLock};
    type Cache = Mutex<HashMap<(String, String, String), Option<String>>>;
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = (set.to_string(), domain.to_string(), kind.to_string());
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return hit;
    }
    let file = motif_domain::symbols::icon_for(set, domain, kind).map(|i| i.file);
    if let Ok(mut c) = cache.lock() {
        c.insert(key, file.clone());
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_wrapping() {
        assert_eq!(n(1.0), "1");
        assert_eq!(n(1.256), "1.26");
        assert_eq!(n(-0.001), "0");
        assert_eq!(
            wrap("Customer relationship management", 60.0, 12.0).len(),
            3
        );
    }

    #[test]
    fn lines_leave_boxes_at_their_edge() {
        let r = Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 50.0,
        };
        let p = r.edge_towards(Point { x: 300.0, y: 25.0 });
        assert_eq!((p.x, p.y), (100.0, 25.0));
    }
}
