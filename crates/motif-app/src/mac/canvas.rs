//! The diagram canvas: draws a `Scene` in the app's own style, on a dotted
//! grid, and finds what was clicked.

use super::draw::{self, fill_rect, fill_with_shadow, p, rect, rounded, Style, Weight};
use super::pictures;
use super::theme::{self, ns, nsa, Swatch};
use motif_model::ObjectId;
use motif_render::{Colour, Dash, Figure, HeadShape, Item, Look, Point, Rect, Scene};
use objc2_app_kit::{
    NSAffineTransformNSAppKitAdditions, NSBezierPath, NSGraphicsContext, NSLineCapStyle,
    NSLineJoinStyle, NSTextAlignment,
};
use objc2_foundation::{NSAffineTransform, NSPoint, NSRect, NSSize};
use std::collections::{HashMap, HashSet};

/// Space around the diagram.
pub const PAD: f64 = 48.0;
const GRID_STEP: f64 = 20.0;
const BOTTOM_EXTRA: f64 = 0.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Element,
    Group,
    Note,
    Reference,
    Other,
}

/// What the app knows about one shape beyond the scene: its type, colours
/// and the concept it shows.
#[derive(Clone, Debug)]
pub struct Decor {
    pub kind: Kind,
    /// Local type name, for the icon.
    pub icon: String,
    pub type_label: String,
    pub swatch: Swatch,
    pub concept: Option<ObjectId>,
    pub view_ref: Option<ObjectId>,
    /// Other shapes sit inside this one.
    pub has_children: bool,
}

/// What Lens draws beyond the scene: rings and bands beneath it, halos,
/// dimming and "+N" badges on top.
#[derive(Default, Clone)]
pub struct LensOverlay {
    pub rings: Vec<(Point, f64, f64)>,
    pub bands: Vec<(Rect, String)>,
    pub nodes: Vec<motif_render::lens::LensNode>,
    /// In 3D, the layer floors, farthest first.
    pub floors: Vec<(Vec<Point>, motif_explore::Layer)>,
}

impl LensOverlay {
    /// The element whose "+N" badge is under a scene point.
    pub fn badge_at(&self, q: Point) -> Option<motif_explore::Node> {
        self.nodes
            .iter()
            .rev()
            .find(|n| {
                let (c, r) = n.badge();
                n.more > 0 && (q.x - c.x).powi(2) + (q.y - c.y).powi(2) <= (r + 3.0).powi(2)
            })
            .map(|n| n.node)
    }

    /// The element under a scene point.
    pub fn node_at(&self, q: Point) -> Option<motif_explore::Node> {
        self.nodes
            .iter()
            .rev()
            .find(|n| {
                let r = n.rect;
                q.x >= r.x && q.x <= r.x + r.w && q.y >= r.y && q.y <= r.y + r.h
            })
            .map(|n| n.node)
    }
}

#[derive(Default)]
pub struct CanvasState {
    pub scene: Option<Scene>,
    pub lens: Option<LensOverlay>,
    pub decor: HashMap<ObjectId, Decor>,
    pub selected: Option<ObjectId>,
    /// Where the scene's top-left sits in the view.
    pub offset: (f64, f64),
    /// Keep the view's own origin fixed on the canvas (while editing), so
    /// shapes don't jump as the diagram grows; otherwise centre it.
    pub anchored: bool,
    /// Shapes and lines of a draft under review, drawn as proposed.
    pub ghost: HashSet<ObjectId>,
    /// What an edit in progress looks like.
    pub feedback: Feedback,
    /// More shapes selected with the first (shift-click, Select similar).
    pub also: Vec<ObjectId>,
    /// The selected element's other views: (previous, next) view names,
    /// and how many there are. Drawn as arrows under it.
    pub hops: Option<(String, String, usize)>,
    /// A hop to another view in progress.
    pub hop: Option<Hop>,
    /// Overlay marks on shapes of the view.
    pub marks: HashMap<ObjectId, Mark>,
    /// Shapes the overlay leaves out are washed back.
    pub dim_unmarked: bool,
    /// What the last hop moved to, shown over the canvas for a while.
    pub card: Option<HopCard>,
    /// Lines on demand: when set, only these lines are drawn (and can be
    /// clicked); the rest stay in the model and come back with a selection.
    pub lit: Option<HashSet<ObjectId>>,
    /// Lines shown as a matrix: not drawn at all, and not clickable.
    pub hidden: HashSet<ObjectId>,
    /// Each line's ends on the view (shapes or other lines).
    pub line_ends: HashMap<ObjectId, (ObjectId, ObjectId)>,
    /// In pictures, the view drawn as an operational scene (OV-1). The
    /// scene's boxes are then the clickable spots on it, one per element.
    pub art: Option<SceneArt>,
}

/// A view drawn as an operational scene, from an ArchiSense scene kit.
pub struct SceneArt {
    pub image: objc2::rc::Retained<objc2_app_kit::NSImage>,
    pub size: (f64, f64),
    /// The kit drawn with, as pack/kit.
    pub kit: String,
}

/// Where a hop landed and why it is related, in words.
#[derive(Clone, Debug, Default)]
pub struct HopCard {
    /// The view left, its layers, and the view arrived at with its layers.
    pub from: (String, Vec<theme::Layer>),
    pub to: (String, Vec<theme::Layer>),
    /// The viewpoint's name, if the view has one.
    pub viewpoint: Option<String>,
    /// How the element is tied in on the new view, then what the view is for.
    pub lines: Vec<String>,
}

/// What an overlay says about a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Within reach of the selection.
    Impact,
    Added,
    Changed,
}

/// Moving to another view the selected element is in. The element morphs
/// from its old shape to its new one and stays where it is on screen; the
/// old view recedes and fades as the new one rises into focus around it.
/// After landing, the element's own lines glow for a moment.
#[derive(Clone)]
pub struct Hop {
    /// The view being left, and the element's shape on it.
    pub old: Scene,
    pub old_decor: HashMap<ObjectId, Decor>,
    pub old_anchor: ObjectId,
    /// Moves the old view so its element is centred on the new one's.
    pub shift: (f64, f64),
    /// The element's old shape, moved into the new view's coordinates.
    pub from: Rect,
    /// The element's shape on the new view.
    pub anchor: ObjectId,
    /// 0 at the start, 1 when the views have changed; on to
    /// `1 + HOP_GLOW` while the element's lines glow.
    pub t: f64,
    /// When it started; `None` holds it at `t` (for snapshots).
    pub started: Option<std::time::Instant>,
    /// +1 goes deeper (the new view rises from below), -1 back up.
    pub dir: f64,
}

/// How long the landing glow lasts, in hop lengths.
pub const HOP_GLOW: f64 = 2.2;

/// Where the hop arrows under the selected shape sit: (previous, next).
pub fn hop_arrows(r: &Rect) -> (Rect, Rect) {
    let y = r.y + r.h + 10.0;
    let cx = r.x + r.w / 2.0;
    (
        Rect {
            x: cx - 64.0,
            y,
            w: 26.0,
            h: 22.0,
        },
        Rect {
            x: cx + 38.0,
            y,
            w: 26.0,
            h: 22.0,
        },
    )
}

/// Drawn over the diagram while a shape is dragged, resized or connected.
#[derive(Clone, Debug, Default)]
pub enum Feedback {
    #[default]
    None,
    /// Where the dragged or resized shapes will go.
    Outlines(Vec<Rect>),
    /// A connection being drawn, and the shape it would end on.
    Rubber {
        from: Point,
        to: Point,
        target: Option<Rect>,
    },
}

/// The connect handle beside a selected element: drag from it to draw a
/// relationship.
pub fn connect_handle(r: &Rect) -> Point {
    Point {
        x: r.x + r.w + 24.0,
        y: r.y + r.h / 2.0,
    }
}

/// The resize handle at a selected shape's bottom-right corner.
pub fn resize_handle(r: &Rect) -> Point {
    Point {
        x: r.x + r.w + 3.0,
        y: r.y + r.h + 3.0,
    }
}

impl CanvasState {
    /// Size the canvas to fill `visible` (in canvas units) and centre the
    /// diagram in it. Returns the canvas size.
    pub fn fit(&mut self, visible: NSSize) -> NSSize {
        let b = self.extent();
        if self.anchored {
            // View (0, 0) sits at (PAD, PAD) unless something lies left of
            // or above it.
            let ox = PAD - b.x.min(0.0);
            let oy = PAD - b.y.min(0.0);
            self.offset = (ox + b.x, oy + b.y);
            let fw = (ox + b.x + b.w + PAD).max(visible.width);
            let fh = (oy + b.y + b.h + PAD).max(visible.height);
            return NSSize::new(fw, fh);
        }
        let (w, h) = (b.w, b.h);
        let fw = (w + 2.0 * PAD).max(visible.width);
        // Extra room at the bottom so the floating zoom control never sits
        // on the diagram once scrolled to the end.
        let fh = (h + 2.0 * PAD + BOTTOM_EXTRA).max(visible.height);
        self.offset = (
            ((fw - w) / 2.0).floor(),
            ((fh - h - BOTTOM_EXTRA) / 2.0).floor().max(PAD),
        );
        NSSize::new(fw, fh)
    }

    /// The rectangle of a shape in the scene.
    pub fn rect_of(&self, id: &ObjectId) -> Option<Rect> {
        self.scene.as_ref()?.items.iter().find_map(|i| match i {
            Item::Box { id: b, rect, .. } if b == id => Some(*rect),
            _ => None,
        })
    }

    /// A point in scene coordinates, in the view.
    pub fn to_view(&self, q: Point) -> NSPoint {
        let (dx, dy) = self.origin();
        NSPoint::new(q.x + dx, q.y + dy)
    }

    /// A point in the view, in scene coordinates.
    pub fn to_scene(&self, at: NSPoint) -> Point {
        let (dx, dy) = self.origin();
        Point {
            x: at.x - dx,
            y: at.y - dy,
        }
    }

    fn origin(&self) -> (f64, f64) {
        let b = self.extent();
        (self.offset.0 - b.x, self.offset.1 - b.y)
    }

    /// The diagram's extent, with room for the hop arrows.
    pub fn extent(&self) -> Rect {
        let mut b = self.scene.as_ref().map(|s| s.bounds).unwrap_or(Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        });
        if self.hops.is_some() {
            if let Some(r) = self.hop_base() {
                let bottom = (r.y + r.h + 36.0).max(b.y + b.h);
                b.h = bottom - b.y;
            }
        }
        b
    }

    /// What the hop arrows sit under: the selected shape, and its name too
    /// where a picture puts the name below the shape. None in Lens.
    pub fn hop_base(&self) -> Option<Rect> {
        if self.lens.is_some() || self.art.is_some() {
            return None;
        }
        self.outline_of(self.selected.as_ref()?)
    }

    /// What a selection outlines: the shape, with its name where a picture
    /// puts the name below it.
    pub fn outline_of(&self, id: &ObjectId) -> Option<Rect> {
        self.scene.as_ref()?.items.iter().find_map(|i| match i {
            Item::Box {
                id: b,
                rect,
                look: motif_render::Look::Picture(p),
                label,
                ..
            } if b == id && !p.name_beside => {
                // The picture and its name as the Mac sets it, with room.
                let name = label.as_ref().map_or("", |l| l.text.as_str());
                let mut out = p.at;
                if !name.is_empty() {
                    let n = super::pictures::name_box(rect, p, name);
                    let (x0, y0) = (out.x.min(n.origin.x), out.y.min(n.origin.y));
                    let x1 = (out.x + out.w).max(n.origin.x + n.size.width);
                    let y1 = (out.y + out.h).max(n.origin.y + n.size.height);
                    out = Rect {
                        x: x0,
                        y: y0,
                        w: x1 - x0,
                        h: y1 - y0,
                    };
                }
                Some(Rect {
                    x: out.x - 4.0,
                    y: out.y,
                    w: out.w + 8.0,
                    h: out.h + 2.0,
                })
            }
            Item::Box { id: b, rect, .. } if b == id => Some(*rect),
            _ => None,
        })
    }

    /// Which hop arrow is under a point in view coordinates: -1 previous,
    /// +1 next.
    pub fn hop_at(&self, at: NSPoint) -> Option<f64> {
        self.hops.as_ref()?;
        let r = self.hop_base()?;
        let q = self.to_scene(at);
        let (prev, next) = hop_arrows(&r);
        let inside = |a: &Rect| q.x >= a.x && q.x <= a.x + a.w && q.y >= a.y && q.y <= a.y + a.h;
        if inside(&prev) {
            Some(-1.0)
        } else if inside(&next) {
            Some(1.0)
        } else {
            None
        }
    }

    /// Whether a line is drawn now (lines on demand hide the rest).
    pub fn shows_line(&self, id: &ObjectId) -> bool {
        !self.hidden.contains(id) && self.lit.as_ref().map_or(true, |l| l.contains(id))
    }

    /// The lines to draw when lines show on demand: those at the selected
    /// shapes (or the selected line), and lines ending on those.
    pub fn lit_for(&self, picked: &HashSet<ObjectId>) -> HashSet<ObjectId> {
        let mut lit: HashSet<ObjectId> = self
            .line_ends
            .iter()
            .filter(|(id, (s, t))| picked.contains(*id) || picked.contains(s) || picked.contains(t))
            .map(|(id, _)| id.clone())
            .collect();
        loop {
            let more: Vec<ObjectId> = self
                .line_ends
                .iter()
                .filter(|(id, (s, t))| !lit.contains(*id) && (lit.contains(s) || lit.contains(t)))
                .map(|(id, _)| id.clone())
                .collect();
            if more.is_empty() {
                break;
            }
            lit.extend(more);
        }
        lit
    }

    /// The topmost shape or line under a point in view coordinates.
    pub fn hit(&self, at: NSPoint) -> Option<ObjectId> {
        let scene = self.scene.as_ref()?;
        let (dx, dy) = self.origin();
        let q = Point {
            x: at.x - dx,
            y: at.y - dy,
        };
        for item in scene.items.iter().rev() {
            match item {
                Item::Line { id, .. } if !self.shows_line(id) => {}
                Item::Line { id, points, .. } => {
                    if points
                        .windows(2)
                        .any(|w| seg_distance(q, w[0], w[1]) <= 5.0)
                    {
                        return Some(id.clone());
                    }
                }
                Item::Box { id, rect: r, .. } => {
                    if q.x >= r.x && q.x <= r.x + r.w && q.y >= r.y && q.y <= r.y + r.h {
                        return Some(id.clone());
                    }
                }
            }
        }
        None
    }
}

fn seg_distance(q: Point, a: Point, b: Point) -> f64 {
    let (vx, vy) = (b.x - a.x, b.y - a.y);
    let len2 = vx * vx + vy * vy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((q.x - a.x) * vx + (q.y - a.y) * vy) / len2).clamp(0.0, 1.0)
    };
    let (cx, cy) = (a.x + t * vx, a.y + t * vy);
    ((q.x - cx).powi(2) + (q.y - cy).powi(2)).sqrt()
}

fn nsrect(r: &Rect) -> NSRect {
    rect(r.x, r.y, r.w, r.h)
}

fn pt(q: Point) -> NSPoint {
    p(q.x, q.y)
}

// ---------------------------------------------------------------------------
// Painting

/// Draw a scene's shapes and lines. Returns where the selected shape is.
#[allow(clippy::too_many_arguments)]
fn paint_items(
    scene: &Scene,
    decor: &HashMap<ObjectId, Decor>,
    selected: Option<&ObjectId>,
    ghost: &HashSet<ObjectId>,
    marks: &HashMap<ObjectId, Mark>,
    dim: bool,
    lit: Option<&HashSet<ObjectId>>,
    hidden: &HashSet<ObjectId>,
) -> Option<Rect> {
    let mut faded: Vec<Rect> = vec![];
    // Group titles go on top of everything, so lines never cross them.
    let mut titles: Vec<(Rect, String, Swatch)> = vec![];
    // C4 boundary and node names, also on top of the lines.
    let mut c4_titles: Vec<(Rect, motif_render::Label)> = vec![];
    let mut labels: Vec<(&str, Point, bool)> = vec![];
    let mut selection: Option<Rect> = None;
    for item in &scene.items {
        if let Item::Box { id, rect: r, .. } = item {
            if dim && !marks.contains_key(id) {
                faded.push(*r);
            }
        }
        match item {
            Item::Box {
                id,
                rect: r,
                figure,
                fill,
                stroke,
                label,
                look,
                ..
            } => {
                let decor = decor.get(id);
                let name = label.as_ref().map(|l| l.text.as_str()).unwrap_or("");
                let plain;
                let d = match decor {
                    Some(d) => d,
                    None => {
                        plain = Decor {
                            kind: Kind::Other,
                            icon: String::new(),
                            type_label: String::new(),
                            swatch: Swatch::around(fill.unwrap_or(theme::WHITE)),
                            concept: None,
                            view_ref: None,
                            has_children: false,
                        };
                        &plain
                    }
                };
                match look {
                    Look::Figure => {}
                    Look::Picture(pic) => pictures::shape(r, pic, d, label.as_ref()),
                    Look::Region(pic) => {
                        // The layer's colour the scene chose, not the figure's own fill.
                        let swatch = match (pic, fill) {
                            (Some(_), Some(f)) => Swatch::around(*f),
                            _ => Swatch::around(Colour(0xE4, 0xE6, 0xEB)),
                        };
                        pictures::region(r, pic.as_ref(), swatch, name);
                    }
                    Look::Filled(_) => {}
                }
                if !matches!(look, Look::Figure | Look::Filled(_)) {
                    if ghost.contains(id) {
                        proposed(r);
                    }
                    if selected == Some(id) {
                        selection = Some(match look {
                            Look::Picture(pic) => pic.at,
                            _ => *r,
                        });
                    }
                    continue;
                }
                match (figure, decor.map(|d| d.kind)) {
                    (Figure::Junction { or }, _) => junction(r, *or),
                    (Figure::C4(shape), _) => {
                        c4(r, *shape, *fill, *stroke, label.as_ref());
                        if let (true, Some(l)) = (motif_render::is_outline(*figure), label) {
                            c4_titles.push((*r, l.clone()));
                        }
                    }
                    (Figure::Drawn(shape, dashed), _) => {
                        drawn(r, *shape, *dashed, *fill, *stroke, label.as_ref());
                    }
                    (Figure::Group, _) | (_, Some(Kind::Group)) => {
                        group(r, *fill);
                        if !name.is_empty() {
                            titles.push((*r, name.to_string(), Swatch::around(theme::WHITE)));
                        }
                    }
                    (Figure::Note, _) | (_, Some(Kind::Note)) => note(r, *fill, label.as_ref()),
                    _ => {
                        if d.icon == "Grouping" {
                            grouping(r, d.swatch);
                            if !name.is_empty() {
                                titles.push((*r, name.to_string(), d.swatch));
                            }
                        } else if let Look::Filled(pic) = look {
                            // As Archi draws it: the model's image fills the shape.
                            element(r, d, None);
                            pictures::picture(pic, d);
                            if !name.is_empty() {
                                let st = Style::new(11.5, Weight::Medium, theme::INK)
                                    .aligned(NSTextAlignment::Center);
                                draw::text(name, rect(r.x, r.y + r.h + 2.0, r.w, 16.0), st);
                            }
                        } else {
                            element(r, d, label.as_ref());
                        }
                    }
                }
                if ghost.contains(id) {
                    proposed(r);
                }
                if selected == Some(id) {
                    selection = Some(*r);
                }
            }
            Item::Line { id, .. } if hidden.contains(id) => {}
            // Lines on demand: lines away from the selection stay, faint
            // and unlabelled, so the view never looks unconnected.
            Item::Line {
                id, points, dash, ..
            } if lit.is_some_and(|l| !l.contains(id)) => {
                draw::with_alpha(0.38, || line(points, theme::LINE, 1.2, *dash));
            }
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
            } => {
                let selected = selected == Some(id);
                let colour = if selected || ghost.contains(id) {
                    theme::ACCENT
                } else if *stroke == theme::BLACK {
                    theme::LINE
                } else {
                    *stroke
                };
                let w = if selected { 2.2 } else { width.max(1.0) * 1.4 };
                line(points, colour, w, *dash);
                if points.len() >= 2 {
                    let n = points.len();
                    for (from, tip, h) in [
                        (points[1], points[0], *source_head),
                        (points[n - 2], points[n - 1], *target_head),
                    ] {
                        if let Some(shape) = motif_render::head_shape(from, tip, h) {
                            head(&enlarge(shape, tip, 1.3), colour, w);
                        }
                    }
                }
                if let Some(l) = label {
                    if !l.text.is_empty() {
                        labels.push((
                            l.text.as_str(),
                            label_at.unwrap_or_else(|| motif_render::midpoint(points)),
                            l.colour == motif_render::TYPE_INK,
                        ));
                    }
                }
                for (text, at) in ends.iter().zip(motif_render::end_spots(points, ends)) {
                    if let (Some(text), Some(at)) = (text, at) {
                        end_label(text, at, colour);
                    }
                }
            }
        }
    }
    // Labels after every line, so no later line is drawn across one.
    for (text, at, type_word) in labels {
        line_label(text, at, type_word);
    }
    for (r, name, swatch) in titles {
        group_title(&r, &name, swatch);
    }
    for (r, l) in &c4_titles {
        c4_title(r, l);
    }
    for r in faded {
        nsa(theme::CANVAS, 0.6).setFill();
        rounded(rect(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0), RADIUS).fill();
    }
    for item in &scene.items {
        if let Item::Box { id, rect: r, .. } = item {
            if let Some(m) = marks.get(id) {
                mark(r, *m);
            }
        }
    }
    selection
}

/// A scene on its own, for export: white ground, no grid, selection or
/// overlays, with the scene's top-left at `(margin, margin)`.
pub fn paint_plain(scene: &Scene, decor: &HashMap<ObjectId, Decor>, scale: f64, margin: f64) {
    fill_rect(
        rect(
            0.0,
            0.0,
            (scene.bounds.w + 2.0 * margin) * scale,
            (scene.bounds.h + 2.0 * margin) * scale,
        ),
        Colour(255, 255, 255),
    );
    NSGraphicsContext::saveGraphicsState_class();
    let t = NSAffineTransform::transform();
    t.scaleBy(scale);
    t.translateXBy_yBy(margin - scene.bounds.x, margin - scene.bounds.y);
    t.concat();
    paint_items(
        scene,
        decor,
        None,
        &HashSet::new(),
        &HashMap::new(),
        false,
        None,
        &HashSet::new(),
    );
    NSGraphicsContext::restoreGraphicsState_class();
}

pub fn paint(state: &CanvasState, bounds: NSRect, dirty: NSRect) {
    fill_rect(dirty, theme::CANVAS);
    grid(dirty);
    let Some(scene) = state.scene.as_ref() else {
        empty(bounds);
        return;
    };
    NSGraphicsContext::saveGraphicsState_class();
    let (dx, dy) = state.origin();
    let shift = NSAffineTransform::transform();
    shift.translateXBy_yBy(dx, dy);
    shift.concat();

    if let Some(lens) = &state.lens {
        lens_under(lens);
    }
    if let Some(hop) = state.hop.as_ref().filter(|h| h.t < 1.0) {
        paint_hop(state, scene, hop);
        NSGraphicsContext::restoreGraphicsState_class();
        return;
    }
    if let Some(art) = state.art.as_ref().filter(|_| state.lens.is_none()) {
        unsafe {
            art.image
                .drawInRect_fromRect_operation_fraction_respectFlipped_hints(
                    rect(0.0, 0.0, art.size.0, art.size.1),
                    NSRect::ZERO,
                    objc2_app_kit::NSCompositingOperation::SourceOver,
                    1.0,
                    true,
                    None,
                );
        }
        for id in state.selected.iter().chain(&state.also) {
            if let Some(r) = state.rect_of(id) {
                selection_ring(&r);
            }
        }
        NSGraphicsContext::restoreGraphicsState_class();
        return;
    }
    let selection = paint_items(
        scene,
        &state.decor,
        state.selected.as_ref(),
        &state.ghost,
        &state.marks,
        state.dim_unmarked,
        state.lit.as_ref(),
        &state.hidden,
    );
    if let Some(lens) = &state.lens {
        lens_over(lens);
    }
    for id in &state.also {
        if let Some(r) = state.outline_of(id) {
            selection_ring(&r);
        }
    }
    if let Some(r) = selection {
        let r = state
            .selected
            .as_ref()
            .and_then(|id| state.outline_of(id))
            .unwrap_or(r);
        selection_ring(&r);
        let element = state
            .selected
            .as_ref()
            .and_then(|id| state.decor.get(id))
            .is_some_and(|d| d.kind == Kind::Element && d.concept.is_some());
        if state.anchored && element && state.lens.is_none() {
            handle(connect_handle(&r));
        }
        // A grip at the bottom right corner: drag it to resize the shape.
        let boxed = state
            .selected
            .as_ref()
            .is_some_and(|id| state.decor.contains_key(id));
        if state.anchored && boxed && state.lens.is_none() {
            if let Some(b) = state.selected.as_ref().and_then(|id| state.rect_of(id)) {
                resize_grip(resize_handle(&b));
            }
        }
        if let (Some((prev, next, n)), Some(base)) = (&state.hops, state.hop_base()) {
            // Names of where the arrows go are left out where they would
            // cover another shape or run off the diagram.
            let others: Vec<Rect> = scene
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Box { id, rect, .. }
                        if Some(id) != state.selected.as_ref()
                            && !state.decor.get(id).is_some_and(|d| d.has_children) =>
                    {
                        Some(*rect)
                    }
                    _ => None,
                })
                .collect();
            arrows(&base, prev, next, *n, &others, &state.extent());
        }
    }
    if let Some(hop) = state.hop.as_ref().filter(|h| h.t >= 1.0) {
        landing_glow(state, scene, hop);
    }
    feedback(&state.feedback);
    NSGraphicsContext::restoreGraphicsState_class();
}

fn centre(r: &Rect) -> (f64, f64) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn lerp_rect(a: &Rect, b: &Rect, k: f64) -> Rect {
    let l = |x: f64, y: f64| x + (y - x) * k;
    Rect {
        x: l(a.x, b.x),
        y: l(a.y, b.y),
        w: l(a.w, b.w),
        h: l(a.h, b.h),
    }
}

/// A scene without one shape.
fn without(scene: &Scene, id: &ObjectId) -> Scene {
    let mut s = scene.clone();
    s.items
        .retain(|i| !matches!(i, Item::Box { id: b, .. } if b == id));
    s
}

/// Zoom the drawing that follows about `c` by `k`, after moving it by
/// `(dx, dy)`.
fn about(c: (f64, f64), k: f64, dx: f64, dy: f64) {
    let t = NSAffineTransform::transform();
    t.translateXBy_yBy(c.0, c.1);
    t.scaleBy(k);
    t.translateXBy_yBy(-c.0 + dx, -c.1 + dy);
    t.concat();
}

/// One frame of a hop between views.
fn paint_hop(state: &CanvasState, scene: &Scene, hop: &Hop) {
    let Some(to) = state.rect_of(&hop.anchor) else {
        return;
    };
    let t = hop.t.clamp(0.0, 1.0);
    let e = draw::ease_in_out(t);
    let c = centre(&to);
    // Deeper views rise from below; going back, they drop in from above.
    let slide = 90.0 * hop.dir;
    // The old view recedes: smaller, drifting the other way, fading.
    let old_alpha = 1.0 - draw::smooth(0.0, 0.55, t);
    draw::with_alpha(old_alpha, || {
        NSGraphicsContext::saveGraphicsState_class();
        about(c, 1.0 - 0.1 * e, -slide * e * 0.6, -slide * e);
        let t = NSAffineTransform::transform();
        t.translateXBy_yBy(hop.shift.0, hop.shift.1);
        t.concat();
        paint_items(
            &without(&hop.old, &hop.old_anchor),
            &hop.old_decor,
            None,
            &HashSet::new(),
            &HashMap::new(),
            false,
            None,
            &HashSet::new(),
        );
        NSGraphicsContext::restoreGraphicsState_class();
    });
    // What sits inside the element on the new view rides along with it.
    let within = |q: &Rect| {
        q.x >= to.x - 0.5
            && q.y >= to.y - 0.5
            && q.x + q.w <= to.x + to.w + 0.5
            && q.y + q.h <= to.y + to.h + 0.5
    };
    let in_box = |q: &Point| q.x >= to.x && q.x <= to.x + to.w && q.y >= to.y && q.y <= to.y + to.h;
    let mut inner = scene.clone();
    inner.items.retain(|i| match i {
        Item::Box { id, rect: b, .. } => *id != hop.anchor && within(b),
        Item::Line { points, .. } => points.iter().all(in_box),
    });
    let inner_ids: HashSet<ObjectId> = inner
        .items
        .iter()
        .map(|i| match i {
            Item::Box { id, .. } | Item::Line { id, .. } => id.clone(),
        })
        .collect();
    let mut rest = without(scene, &hop.anchor);
    rest.items.retain(|i| match i {
        Item::Box { id, .. } | Item::Line { id, .. } => !inner_ids.contains(id),
    });
    // The new view comes into focus: from a little larger, settling.
    let new_alpha = draw::smooth(0.2, 0.85, t);
    draw::with_alpha(new_alpha, || {
        NSGraphicsContext::saveGraphicsState_class();
        about(c, 1.08 - 0.08 * e, 0.0, slide * (1.0 - e));
        paint_items(
            &rest,
            &state.decor,
            None,
            &HashSet::new(),
            &HashMap::new(),
            false,
            None,
            &HashSet::new(),
        );
        NSGraphicsContext::restoreGraphicsState_class();
    });
    // The element morphs from its old shape to its new one, in place:
    // the box itself is resized, so its name stays crisp.
    let r = lerp_rect(&hop.from, &to, e);
    halo_ring(&r, 1.0);
    let mut held = scene.clone();
    held.items.retain_mut(|i| match i {
        Item::Box { id, rect: b, .. } if *id == hop.anchor => {
            *b = r;
            true
        }
        _ => false,
    });
    paint_items(
        &held,
        &state.decor,
        None,
        &HashSet::new(),
        &HashMap::new(),
        false,
        None,
        &HashSet::new(),
    );
    if !inner.items.is_empty() {
        let (rc, tc) = (centre(&r), c);
        draw::with_alpha(draw::smooth(0.3, 0.9, t), || {
            NSGraphicsContext::saveGraphicsState_class();
            let m = NSAffineTransform::transform();
            m.translateXBy_yBy(rc.0 - tc.0, rc.1 - tc.1);
            m.concat();
            paint_items(
                &inner,
                &state.decor,
                None,
                &HashSet::new(),
                &HashMap::new(),
                false,
                None,
                &HashSet::new(),
            );
            NSGraphicsContext::restoreGraphicsState_class();
        });
    }
    selection_ring(&r);
}

/// After a hop: the lines from the element light up and fade, so the
/// relationships that brought you here stand out.
fn landing_glow(state: &CanvasState, scene: &Scene, hop: &Hop) {
    let Some(r) = state.rect_of(&hop.anchor) else {
        return;
    };
    let k = 1.0 - draw::smooth(1.0 + HOP_GLOW * 0.4, 1.0 + HOP_GLOW, hop.t);
    if k <= 0.0 {
        return;
    }
    let near = |q: &Point| {
        q.x >= r.x - 3.0 && q.x <= r.x + r.w + 3.0 && q.y >= r.y - 3.0 && q.y <= r.y + r.h + 3.0
    };
    for item in &scene.items {
        let Item::Line { points, .. } = item else {
            continue;
        };
        let (Some(a), Some(b)) = (points.first(), points.last()) else {
            continue;
        };
        if !(near(a) || near(b)) {
            continue;
        }
        let path = NSBezierPath::bezierPath();
        path.moveToPoint(p(a.x, a.y));
        for q in &points[1..] {
            path.lineToPoint(p(q.x, q.y));
        }
        path.setLineWidth(6.0);
        path.setLineCapStyle(objc2_app_kit::NSLineCapStyle::Round);
        nsa(theme::ACCENT, 0.28 * k).setStroke();
        path.stroke();
        path.setLineWidth(2.0);
        nsa(theme::ACCENT, 0.9 * k).setStroke();
        path.stroke();
    }
    halo_ring(&r, k);
}

/// A soft accent ring just outside a shape.
fn halo_ring(r: &Rect, k: f64) {
    let halo = rounded(
        rect(r.x - 5.0, r.y - 5.0, r.w + 10.0, r.h + 10.0),
        RADIUS + 5.0,
    );
    halo.setLineWidth(6.0);
    nsa(theme::ACCENT, 0.22 * k).setStroke();
    halo.stroke();
}

/// A drafted shape: washed and outlined with a dashed accent line.
fn proposed(r: &Rect) {
    let outline = rounded(
        rect(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0),
        RADIUS + 2.0,
    );
    nsa(theme::WHITE, 0.3).setFill();
    outline.fill();
    outline.setLineWidth(1.6);
    let dash: [f64; 2] = [5.0, 3.0];
    unsafe { outline.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
    ns(theme::ACCENT).setStroke();
    outline.stroke();
}

/// The resize grip: a small white square with an accent edge.
fn resize_grip(c: Point) {
    // An accent square with two diagonal ridges, like a window's grip.
    let sq = NSBezierPath::bezierPathWithRect(rect(c.x - 6.0, c.y - 6.0, 12.0, 12.0));
    ns(theme::ACCENT).setFill();
    sq.fill();
    let ridges = NSBezierPath::bezierPath();
    ridges.moveToPoint(p(c.x - 3.0, c.y + 4.0));
    ridges.lineToPoint(p(c.x + 4.0, c.y - 3.0));
    ridges.moveToPoint(p(c.x + 1.0, c.y + 4.0));
    ridges.lineToPoint(p(c.x + 4.0, c.y + 1.0));
    ridges.setLineWidth(1.4);
    ns(theme::WHITE).setStroke();
    ridges.stroke();
}

/// The connect handle: a small accent disc with an arrow.
fn handle(c: Point) {
    let disc = NSBezierPath::bezierPathWithOvalInRect(rect(c.x - 8.0, c.y - 8.0, 16.0, 16.0));
    ns(theme::ACCENT).setFill();
    disc.fill();
    let arrow = NSBezierPath::bezierPath();
    arrow.moveToPoint(p(c.x - 4.0, c.y));
    arrow.lineToPoint(p(c.x + 4.0, c.y));
    arrow.moveToPoint(p(c.x + 1.0, c.y - 3.0));
    arrow.lineToPoint(p(c.x + 4.0, c.y));
    arrow.lineToPoint(p(c.x + 1.0, c.y + 3.0));
    arrow.setLineWidth(1.6);
    arrow.setLineCapStyle(NSLineCapStyle::Round);
    arrow.setLineJoinStyle(NSLineJoinStyle::Round);
    ns(theme::WHITE).setStroke();
    arrow.stroke();
}

fn feedback(f: &Feedback) {
    let dash: [f64; 2] = [4.0, 3.0];
    match f {
        Feedback::None => {}
        Feedback::Outlines(rects) => {
            for r in rects {
                let o = rounded(rect(r.x, r.y, r.w, r.h), RADIUS);
                nsa(theme::ACCENT, 0.08).setFill();
                o.fill();
                o.setLineWidth(1.5);
                unsafe { o.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
                ns(theme::ACCENT).setStroke();
                o.stroke();
            }
        }
        Feedback::Rubber { from, to, target } => {
            if let Some(t) = target {
                let o = rounded(
                    rect(t.x - 3.0, t.y - 3.0, t.w + 6.0, t.h + 6.0),
                    RADIUS + 3.0,
                );
                o.setLineWidth(2.0);
                ns(theme::ACCENT).setStroke();
                o.stroke();
            }
            let l = NSBezierPath::bezierPath();
            l.moveToPoint(pt(*from));
            l.lineToPoint(pt(*to));
            l.setLineWidth(1.8);
            unsafe { l.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
            ns(theme::ACCENT).setStroke();
            l.stroke();
            NSBezierPath::bezierPathWithOvalInRect(rect(to.x - 3.5, to.y - 3.5, 7.0, 7.0)).fill();
        }
    }
}

fn lens_under(lens: &LensOverlay) {
    for (pts, layer) in &lens.floors {
        if pts.len() < 3 {
            continue;
        }
        let floor = NSBezierPath::bezierPath();
        floor.moveToPoint(pt(pts[0]));
        for q in &pts[1..] {
            floor.lineToPoint(pt(*q));
        }
        floor.closePath();
        let c = motif_render::lens::floor_colour(*layer);
        nsa(c, 0.32).setFill();
        floor.fill();
        nsa(c, 0.9).setStroke();
        floor.setLineWidth(1.0);
        floor.stroke();
        // The name sits inside the floor's left-most corner.
        if let Some(q) = pts.iter().min_by(|a, b| a.x.total_cmp(&b.x)) {
            draw::text(
                &layer.name().to_uppercase(),
                rect(q.x + 18.0, q.y - 9.0, 260.0, 20.0),
                Style::new(15.0, Weight::Bold, theme::INK2),
            );
        }
    }
    for (r, name) in &lens.bands {
        let band = rounded(nsrect(r), 12.0);
        nsa(theme::GRID, 0.35).setFill();
        band.fill();
        draw::text(
            &name.to_uppercase(),
            rect(r.x + 14.0, r.y + 10.0, 200.0, 14.0),
            Style::new(10.0, Weight::Semibold, theme::INK3),
        );
    }
    for (c, rx, ry) in &lens.rings {
        let ring =
            NSBezierPath::bezierPathWithOvalInRect(rect(c.x - rx, c.y - ry, 2.0 * rx, 2.0 * ry));
        ring.setLineWidth(1.0);
        nsa(theme::GRID, 0.9).setStroke();
        ring.stroke();
    }
}

fn lens_over(lens: &LensOverlay) {
    for n in &lens.nodes {
        let r = n.rect;
        if let Some(c) = n.halo {
            let halo = rounded(
                rect(r.x - 5.0, r.y - 5.0, r.w + 10.0, r.h + 10.0),
                RADIUS + 5.0,
            );
            halo.setLineWidth(3.0);
            ns(c).setStroke();
            halo.stroke();
        }
        if n.centre {
            let ring = rounded(nsrect(&r), RADIUS.min(r.h / 2.0));
            ring.setLineWidth(2.2);
            ns(theme::INK).setStroke();
            ring.stroke();
        }
        if n.dim {
            let veil = rounded(
                rect(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0),
                RADIUS + 1.0,
            );
            nsa(theme::CANVAS, 0.72).setFill();
            veil.fill();
        }
        if n.more > 0 {
            let (c, rad) = n.badge();
            let text = format!("+{}", n.more);
            let st = Style::new(10.5, Weight::Bold, theme::WHITE).aligned(NSTextAlignment::Center);
            let w = (draw::width_of(&text, st) + 10.0).max(2.0 * rad);
            let pill = rounded(rect(c.x - w / 2.0, c.y - rad, w, 2.0 * rad), rad);
            fill_with_shadow(&pill, theme::ACCENT, 0.18, 2.0, 1.0);
            draw::text(&text, rect(c.x - w / 2.0, c.y - 7.0, w, 14.0), st);
        }
    }
}

fn grid(dirty: NSRect) {
    let x0 = (dirty.origin.x / GRID_STEP).floor() * GRID_STEP;
    let y0 = (dirty.origin.y / GRID_STEP).floor() * GRID_STEP;
    let x1 = dirty.origin.x + dirty.size.width;
    let y1 = dirty.origin.y + dirty.size.height;
    let dots = NSBezierPath::bezierPath();
    let mut y = y0;
    while y <= y1 {
        let mut x = x0;
        while x <= x1 {
            dots.appendBezierPathWithOvalInRect(rect(x - 0.9, y - 0.9, 1.8, 1.8));
            x += GRID_STEP;
        }
        y += GRID_STEP;
    }
    ns(theme::GRID).setFill();
    dots.fill();
}

fn empty(bounds: NSRect) {
    let st = Style::new(15.0, Weight::Medium, theme::INK2).aligned(NSTextAlignment::Center);
    let y = bounds.size.height / 2.0 - 20.0;
    draw::text(
        "Open a Motif model folder or an Archi .archimate file",
        rect(0.0, y, bounds.size.width, 22.0),
        st,
    );
    draw::text(
        "File › Open…  (⌘O)",
        rect(0.0, y + 26.0, bounds.size.width, 18.0),
        Style::new(12.5, Weight::Regular, theme::INK3).aligned(NSTextAlignment::Center),
    );
}

const RADIUS: f64 = 10.0;

fn element(r: &Rect, d: &Decor, label: Option<&motif_render::Label>) {
    let box_ = nsrect(r);
    let body = rounded(box_, RADIUS.min(r.h / 2.0));
    fill_with_shadow(&body, d.swatch.fill, 0.10, 3.0, 1.0);
    let edge = rounded(
        rect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0),
        (RADIUS - 0.5).min(r.h / 2.0),
    );
    ns(d.swatch.border).setStroke();
    edge.setLineWidth(1.0);
    edge.stroke();

    let Some(label) = label.filter(|l| !l.text.is_empty()) else {
        if !d.icon.is_empty() && r.h >= 30.0 && r.w >= 56.0 {
            draw::icon(&d.icon, p(r.x + r.w - 18.0, r.y + 6.0), 0.75, d.swatch.ink);
        }
        return;
    };
    let name = label.text.as_str();
    // Follow the shape's own alignment, as Archi does (top centre unless
    // the modeller chose otherwise).
    let align = match label.align {
        motif_render::Align::Start => NSTextAlignment::Left,
        motif_render::Align::Centre => NSTextAlignment::Center,
        motif_render::Align::End => NSTextAlignment::Right,
    };
    // A big card with nothing inside it has room for the type under the
    // name, as in the mockups.
    let type_st = Style::new(11.0, Weight::Regular, d.swatch.ink).aligned(align);
    let type_h = type_st.line_height();
    let mut show_type = !d.type_label.is_empty() && !d.has_children && r.h >= 72.0 && r.w >= 110.0;
    let pad = 7.0;
    let icon_band = 16.0;
    let wants_icon = !d.icon.is_empty() && r.h >= 30.0 && r.w >= 56.0;
    // One size for every element, so neighbours match; Archi's per-shape
    // font sizes mostly differ by accident of how the file was made.
    let base = Style::new(12.0, Weight::Medium, d.swatch.text)
        .wrapped()
        .aligned(align);

    // Try layouts from best to worst and take the first the name fits:
    // beside the icon, below the icon, across the whole box without the icon,
    // and only then a smaller font. Words never split.
    struct Fit {
        x: f64,
        width: f64,
        min_top: f64,
        icon: bool,
    }
    let beside = {
        // Text keeps clear of the icon column on the right; centred text
        // centres in the space that leaves.
        let (l, rt) = match align {
            NSTextAlignment::Left => (pad + 2.0, pad + icon_band),
            NSTextAlignment::Right => (pad + 2.0, pad + icon_band),
            _ => (pad + 4.0, pad + icon_band - 2.0),
        };
        Fit {
            x: r.x + l,
            width: r.w - l - rt,
            min_top: r.y + pad - 1.0,
            icon: wants_icon,
        }
    };
    let below = Fit {
        x: r.x + pad,
        width: r.w - 2.0 * pad,
        min_top: r.y + icon_band + 1.0,
        icon: wants_icon,
    };
    let across = Fit {
        x: r.x + pad,
        width: r.w - 2.0 * pad,
        min_top: r.y + pad - 1.0,
        icon: false,
    };
    let fits = |f: &Fit, st: Style, show_type: bool| {
        let room = r.y + r.h - pad - f.min_top - if show_type { type_h + 2.0 } else { 0.0 };
        let longest = name
            .split_whitespace()
            .map(|w| draw::width_of(w, st))
            .fold(0.0, f64::max);
        longest <= f.width && draw::measure(name, f.width, st).height <= room + 0.5
    };
    let fits_icon = if wants_icon {
        vec![&beside, &below]
    } else {
        vec![&across]
    };
    // The type under the name goes first when room is short: the name
    // always comes before it.
    let mut chosen: Option<(&Fit, Style)> = None;
    'search: for with_type in [show_type, false] {
        for f in &fits_icon {
            if fits(f, base, with_type) {
                chosen = Some((f, base));
                show_type = with_type;
                break 'search;
            }
        }
    }
    let (fit, st) = chosen.unwrap_or_else(|| {
        // Without the icon, at the usual size if it fits; shrink last.
        show_type = false;
        let mut st = base;
        while !fits(&across, st, false) && st.size > 9.0 {
            st.size -= 0.5;
        }
        (&across, st)
    });
    if fit.icon {
        draw::icon(&d.icon, p(r.x + r.w - 18.0, r.y + 6.0), 0.75, d.swatch.ink);
    }
    let room = r.y + r.h - pad - fit.min_top - if show_type { type_h + 2.0 } else { 0.0 };
    let text_h = draw::measure(name, fit.width, st).height.min(room.max(0.0));
    let block = text_h + if show_type { type_h + 2.0 } else { 0.0 };
    let top = match label.position {
        motif_render::Align::Start => r.y + pad - 1.0,
        motif_render::Align::Centre => r.y + (r.h - block) / 2.0,
        motif_render::Align::End => r.y + r.h - pad - block,
    }
    .max(fit.min_top);
    draw::text(name, rect(fit.x, top, fit.width, text_h), st);
    if show_type {
        draw::text(
            &d.type_label,
            rect(r.x + pad, top + text_h + 2.0, r.w - 2.0 * pad, type_h),
            type_st,
        );
    }
}

/// Archi's grey and white group fills all read as "no colour chosen".
fn greyish(c: Colour) -> bool {
    let (lo, hi) = (c.0.min(c.1).min(c.2), c.0.max(c.1).max(c.2));
    hi - lo < 16
}

fn group(r: &Rect, fill: Option<Colour>) {
    let body = rounded(nsrect(r), 8.0);
    match fill {
        Some(c) if !greyish(c) => nsa(c, 0.35).setFill(),
        _ => nsa(theme::WHITE, 0.6).setFill(),
    }
    body.fill();
    let edge = rounded(rect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0), 7.5);
    ns(Colour(0xCF, 0xCF, 0xD6)).setStroke();
    edge.setLineWidth(1.0);
    edge.stroke();
}

fn grouping(r: &Rect, swatch: Swatch) {
    let edge = rounded(rect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0), 8.0);
    nsa(swatch.fill, 0.35).setFill();
    edge.fill();
    ns(swatch.border).setStroke();
    edge.setLineWidth(1.2);
    let dash = [5.0f64, 3.0];
    unsafe { edge.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
    edge.stroke();
}

fn group_title(r: &Rect, name: &str, swatch: Swatch) {
    let st = Style::new(12.5, Weight::Semibold, theme::INK);
    let w = draw::width_of(name, st).min(r.w - 20.0);
    let h = st.line_height();
    let pill = rounded(rect(r.x + 6.0, r.y + 6.0, w + 12.0, h + 4.0), 5.0);
    let bg = if swatch.fill == theme::WHITE {
        theme::CANVAS
    } else {
        theme::tint(swatch.fill, 0.5)
    };
    ns(bg).setFill();
    pill.fill();
    draw::text(name, rect(r.x + 12.0, r.y + 8.0, w, h), st);
}

fn note(r: &Rect, fill: Option<Colour>, label: Option<&motif_render::Label>) {
    let fold = 10.0_f64.min(r.w / 3.0).min(r.h / 3.0);
    let shape = NSBezierPath::bezierPath();
    shape.moveToPoint(p(r.x, r.y));
    shape.lineToPoint(p(r.x + r.w, r.y));
    shape.lineToPoint(p(r.x + r.w, r.y + r.h - fold));
    shape.lineToPoint(p(r.x + r.w - fold, r.y + r.h));
    shape.lineToPoint(p(r.x, r.y + r.h));
    shape.closePath();
    let colour = fill.unwrap_or(theme::WHITE);
    fill_with_shadow(&shape, colour, 0.08, 3.0, 1.0);
    ns(Colour(0xD9, 0xD9, 0xDE)).setStroke();
    shape.setLineWidth(1.0);
    shape.stroke();
    let corner = NSBezierPath::bezierPath();
    corner.moveToPoint(p(r.x + r.w, r.y + r.h - fold));
    corner.lineToPoint(p(r.x + r.w - fold, r.y + r.h - fold));
    corner.lineToPoint(p(r.x + r.w - fold, r.y + r.h));
    corner.setLineWidth(1.0);
    corner.stroke();
    if let Some(l) = label {
        let ink = if theme::luminance(colour) < 0.3 {
            theme::WHITE
        } else {
            theme::INK
        };
        let align = match l.align {
            motif_render::Align::Start => NSTextAlignment::Left,
            motif_render::Align::Centre => NSTextAlignment::Center,
            motif_render::Align::End => NSTextAlignment::Right,
        };
        let st = Style::new(12.0, Weight::Regular, ink)
            .wrapped()
            .aligned(align);
        draw::text(
            &l.text,
            rect(r.x + 10.0, r.y + 8.0, r.w - 20.0, r.h - 16.0),
            st,
        );
    }
}

/// A shape in C4 notation, as `motif_render` lays it out: the figure, then
/// the name in bold with the kind and description under it.
fn c4(
    r: &Rect,
    shape: motif_render::c4::Shape,
    fill: Option<Colour>,
    stroke: Colour,
    label: Option<&motif_render::Label>,
) {
    use motif_render::c4::Shape;
    let fill = fill.unwrap_or(theme::WHITE);
    let body = match shape {
        Shape::Person => {
            let g = motif_render::c4_person(r);
            let head = NSBezierPath::bezierPathWithOvalInRect(rect(
                g.head.x - g.radius,
                g.head.y - g.radius,
                2.0 * g.radius,
                2.0 * g.radius,
            ));
            let b = rounded(nsrect(&g.body), g.radius);
            fill_with_shadow(&b, fill, 0.10, 3.0, 1.0);
            fill_with_shadow(&head, fill, 0.10, 3.0, 1.0);
            ns(stroke).setStroke();
            head.stroke();
            b
        }
        Shape::Cylinder => {
            let e = (r.h * 0.12).clamp(6.0, 14.0);
            let b = NSBezierPath::bezierPathWithOvalInRect(rect(r.x, r.y, r.w, 2.0 * e));
            // The bottom curve: an ellipse, its back half under the body.
            let bottom = NSBezierPath::bezierPathWithOvalInRect(rect(
                r.x,
                r.y + r.h - 2.0 * e,
                r.w,
                2.0 * e,
            ));
            // Bottom ellipse first; the body covers its back half.
            fill_with_shadow(&bottom, fill, 0.10, 3.0, 1.0);
            ns(stroke).setStroke();
            bottom.setLineWidth(1.0);
            bottom.stroke();
            let whole = NSBezierPath::bezierPathWithRect(rect(r.x, r.y + e, r.w, r.h - 2.0 * e));
            ns(fill).setFill();
            whole.fill();
            b.fill();
            b.setLineWidth(1.0);
            b.stroke();
            let sides = NSBezierPath::bezierPath();
            sides.moveToPoint(p(r.x, r.y + e));
            sides.lineToPoint(p(r.x, r.y + r.h - e));
            sides.moveToPoint(p(r.x + r.w, r.y + e));
            sides.lineToPoint(p(r.x + r.w, r.y + r.h - e));
            sides.stroke();
            draw_c4_text(r, label, 2.0 * e);
            return;
        }
        Shape::Pipe => {
            let e = (r.w * 0.06).clamp(6.0, 14.0);
            let whole = NSBezierPath::bezierPathWithRect(rect(r.x + e, r.y, r.w - 2.0 * e, r.h));
            fill_with_shadow(&whole, fill, 0.10, 3.0, 1.0);
            let left = NSBezierPath::bezierPathWithOvalInRect(rect(r.x, r.y, 2.0 * e, r.h));
            let right = NSBezierPath::bezierPathWithOvalInRect(rect(
                r.x + r.w - 2.0 * e,
                r.y,
                2.0 * e,
                r.h,
            ));
            ns(fill).setFill();
            left.fill();
            right.fill();
            ns(stroke).setStroke();
            left.stroke();
            right.stroke();
            let edges = NSBezierPath::bezierPath();
            edges.moveToPoint(p(r.x + e, r.y));
            edges.lineToPoint(p(r.x + r.w - e, r.y));
            edges.moveToPoint(p(r.x + e, r.y + r.h));
            edges.lineToPoint(p(r.x + r.w - e, r.y + r.h));
            edges.stroke();
            draw_c4_text(r, label, 0.0);
            return;
        }
        Shape::Boundary => {
            let edge = rounded(rect(r.x + 0.5, r.y + 0.5, r.w - 1.0, r.h - 1.0), 6.0);
            ns(stroke).setStroke();
            edge.setLineWidth(1.5);
            let dash = [7.0f64, 4.0];
            unsafe { edge.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
            edge.stroke();
            // The name is drawn after the lines (see `c4_title`).
            return;
        }
        Shape::Node => {
            let b = rounded(nsrect(r), 4.0);
            fill_with_shadow(&b, fill, 0.06, 2.0, 1.0);
            b
        }
        Shape::Box | Shape::Browser => {
            let b = rounded(nsrect(r), 8.0);
            fill_with_shadow(&b, fill, 0.10, 3.0, 1.0);
            b
        }
    };
    ns(stroke).setStroke();
    body.setLineWidth(1.0);
    body.stroke();
    if shape == Shape::Browser {
        let bar = NSBezierPath::bezierPath();
        bar.moveToPoint(p(r.x, r.y + 14.0));
        bar.lineToPoint(p(r.x + r.w, r.y + 14.0));
        bar.stroke();
        ns(theme::WHITE).setFill();
        for x in [9.0, 17.0] {
            NSBezierPath::bezierPathWithOvalInRect(rect(r.x + x - 2.5, r.y + 4.5, 5.0, 5.0)).fill();
        }
    }
    if shape == Shape::Node {
        return; // named after the lines, as boundaries are
    }
    let top = match shape {
        Shape::Person => motif_render::c4_person(r).body.y - r.y,
        Shape::Browser => 14.0,
        _ => 0.0,
    };
    draw_c4_text(r, label, top);
}

/// A C4 boundary's or node's name at its top left, on white, drawn after
/// the lines so none runs through it.
fn c4_title(r: &Rect, l: &motif_render::Label) {
    let pad = 8.0;
    let w = r.w - 2.0 * pad;
    let mut parts = l.text.splitn(2, '\n');
    let name = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("");
    let bold = Style::new(12.0, Weight::Semibold, l.colour).wrapped();
    let small = Style::new(10.5, Weight::Regular, l.colour).wrapped();
    let nw = draw::width_of(name, bold).min(w);
    let rw = draw::width_of(rest, small).min(w);
    let nh = draw::measure(name, w, bold).height;
    let rh = draw::measure(rest, w, small).height;
    let block = nh + rh + 2.0;
    let y = r.y + pad;
    nsa(theme::WHITE, 0.92).setFill();
    rounded(
        rect(r.x + pad - 3.0, y - 2.0, nw.max(rw) + 6.0, block + 4.0),
        3.0,
    )
    .fill();
    draw_c4_text(r, Some(l), 0.0);
}

/// C4 text: the name in bold, then the kind in brackets and the
/// description, placed as the label says, below `top` within the box.
fn draw_c4_text(r: &Rect, label: Option<&motif_render::Label>, top: f64) {
    let Some(l) = label.filter(|l| !l.text.is_empty()) else {
        return;
    };
    let mut parts = l.text.splitn(2, '\n');
    let name = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim_start_matches('\n');
    let align = match l.align {
        motif_render::Align::Start => NSTextAlignment::Left,
        motif_render::Align::Centre => NSTextAlignment::Center,
        motif_render::Align::End => NSTextAlignment::Right,
    };
    let pad = 8.0;
    let w = r.w - 2.0 * pad;
    let bold = Style::new(12.0, Weight::Semibold, l.colour)
        .wrapped()
        .aligned(align);
    let small = Style::new(10.5, Weight::Regular, l.colour)
        .wrapped()
        .aligned(align);
    let nh = draw::measure(name, w, bold).height;
    let rh = draw::measure(rest, w, small).height;
    let block = nh + if rest.is_empty() { 0.0 } else { rh + 2.0 };
    let area_top = r.y + top + pad;
    let area_h = r.h - top - 2.0 * pad;
    let y = match l.position {
        motif_render::Align::Start => area_top,
        motif_render::Align::Centre => area_top + (area_h - block) / 2.0,
        motif_render::Align::End => r.y + r.h - pad - block,
    }
    .max(area_top);
    draw::text(name, rect(r.x + pad, y, w, nh + 1.0), bold);
    if !rest.is_empty() {
        draw::text(rest, rect(r.x + pad, y + nh + 3.0, w, rh + 2.0), small);
    }
}

/// A SysML, UML or OmniGraffle shape, from the same outline the SVG uses.
fn drawn(
    r: &Rect,
    shape: motif_render::notation::Shape,
    dashed: bool,
    fill: Option<Colour>,
    stroke: Colour,
    label: Option<&motif_render::Label>,
) {
    use motif_render::notation::{self, Step};
    let fill = fill.unwrap_or(theme::WHITE);
    let parts = notation::outline(shape, r);
    let count = parts.len();
    for (i, part) in parts.iter().enumerate() {
        let path = NSBezierPath::bezierPath();
        for step in &part.steps {
            match step {
                Step::Move(a) => path.moveToPoint(p(a.x, a.y)),
                Step::Line(a) => path.lineToPoint(p(a.x, a.y)),
                Step::Curve(a, b, c) => path.curveToPoint_controlPoint1_controlPoint2(
                    p(c.x, c.y),
                    p(a.x, a.y),
                    p(b.x, b.y),
                ),
                Step::Close => path.closePath(),
            }
        }
        if part.filled || part.ink {
            let f = if part.ink { stroke } else { fill };
            if i == 0 && !part.ink {
                fill_with_shadow(&path, f, 0.08, 2.0, 1.0);
            } else {
                ns(f).setFill();
                path.fill();
            }
        }
        if !notation::unstroked(shape, i, count) {
            ns(stroke).setStroke();
            path.setLineWidth(1.0);
            if dashed {
                let dash = [6.0f64, 4.0];
                unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
            }
            path.stroke();
        }
    }
    let Some(l) = label.filter(|l| !l.text.is_empty()) else {
        return;
    };
    // A keyword in guillemets, small, over the name.
    // A holder's title is one line ("«part» Name"), as it was fitted.
    let (keyword, name) = match l.text.split_once('\n') {
        Some((k, n)) if k.starts_with('«') => (k, n),
        _ => ("", l.text.as_str()),
    };
    let align = match l.align {
        motif_render::Align::Start => NSTextAlignment::Left,
        motif_render::Align::Centre => NSTextAlignment::Center,
        motif_render::Align::End => NSTextAlignment::Right,
    };
    let pad = 6.0;
    let w = r.w - 2.0 * pad;
    let bold = Style::new(12.0, Weight::Medium, l.colour)
        .wrapped()
        .aligned(align);
    let small = Style::new(10.5, Weight::Regular, l.colour)
        .wrapped()
        .aligned(align);
    let kh = if keyword.is_empty() {
        0.0
    } else {
        draw::measure(keyword, w, small).height + 1.0
    };
    let nh = draw::measure(name, w, bold).height;
    let block = kh + nh;
    let y = match l.position {
        motif_render::Align::Start => r.y + pad,
        motif_render::Align::Centre => r.y + (r.h - block) / 2.0,
        motif_render::Align::End => r.y + r.h - pad - block,
    };
    if !keyword.is_empty() {
        draw::text(keyword, rect(r.x + pad, y, w, kh), small);
    }
    draw::text(name, rect(r.x + pad, y + kh, w, nh + 1.0), bold);
}

fn junction(r: &Rect, or: bool) {
    let dot = NSBezierPath::bezierPathWithOvalInRect(nsrect(r));
    if or {
        ns(theme::CANVAS).setFill();
        dot.fill();
        ns(theme::LINE).setStroke();
        dot.setLineWidth(1.2);
        dot.stroke();
    } else {
        ns(theme::LINE).setFill();
        dot.fill();
    }
}

fn line(points: &[Point], colour: Colour, width: f64, dash: Dash) {
    if points.len() < 2 {
        return;
    }
    let path = NSBezierPath::bezierPath();
    path.moveToPoint(pt(points[0]));
    for q in &points[1..] {
        path.lineToPoint(pt(*q));
    }
    path.setLineWidth(width);
    path.setLineJoinStyle(NSLineJoinStyle::Round);
    path.setLineCapStyle(NSLineCapStyle::Round);
    let pattern: &[f64] = match dash {
        Dash::Solid => &[],
        Dash::Dashed => &[6.0, 4.0],
        Dash::Dotted => &[1.0, 3.5],
    };
    if !pattern.is_empty() {
        unsafe { path.setLineDash_count_phase(pattern.as_ptr(), pattern.len() as isize, 0.0) };
    }
    ns(colour).setStroke();
    path.stroke();
}

/// Archi's arrowheads are drawn for 1 px lines; scale them about the tip
/// to suit the heavier lines here.
fn enlarge(shape: HeadShape, tip: Point, k: f64) -> HeadShape {
    let s = |q: Point| Point {
        x: tip.x + (q.x - tip.x) * k,
        y: tip.y + (q.y - tip.y) * k,
    };
    match shape {
        HeadShape::Open(points) => HeadShape::Open(points.into_iter().map(s).collect()),
        HeadShape::Closed { points, filled } => HeadShape::Closed {
            points: points.into_iter().map(s).collect(),
            filled,
        },
        HeadShape::Dot { centre, radius } => HeadShape::Dot {
            centre: s(centre),
            radius: radius * k,
        },
    }
}

fn head(shape: &HeadShape, colour: Colour, width: f64) {
    let path = NSBezierPath::bezierPath();
    path.setLineJoinStyle(NSLineJoinStyle::Round);
    path.setLineCapStyle(NSLineCapStyle::Round);
    match shape {
        HeadShape::Open(points) | HeadShape::Closed { points, .. } => {
            path.moveToPoint(pt(points[0]));
            for q in &points[1..] {
                path.lineToPoint(pt(*q));
            }
            if let HeadShape::Closed { filled, .. } = shape {
                path.closePath();
                ns(if *filled { colour } else { theme::CANVAS }).setFill();
                path.fill();
            }
        }
        HeadShape::Dot { centre, radius } => {
            let dot = NSBezierPath::bezierPathWithOvalInRect(rect(
                centre.x - radius,
                centre.y - radius,
                2.0 * radius,
                2.0 * radius,
            ));
            ns(colour).setFill();
            dot.fill();
            return;
        }
    }
    ns(colour).setStroke();
    path.setLineWidth(width);
    path.stroke();
}

/// A line's label. Words Motif adds to say what an unnamed line is are
/// lighter than names the modeller gave.
fn line_label(text: &str, at: Point, type_word: bool) {
    let st = Style::new(
        if type_word { 10.0 } else { 11.0 },
        Weight::Regular,
        if type_word { theme::INK3 } else { theme::INK2 },
    );
    let w = draw::width_of(text, st).min(180.0);
    let h = st.line_height();
    let pill = rounded(
        rect(
            at.x - w / 2.0 - 5.0,
            at.y - h / 2.0 - 2.0,
            w + 10.0,
            h + 4.0,
        ),
        4.0,
    );
    nsa(theme::CANVAS, 0.92).setFill();
    pill.fill();
    draw::text(text, rect(at.x - w / 2.0, at.y - h / 2.0, w, h), st);
}

/// A cardinality (`1`, `0..*`) beside a line's end, in the line's colour.
fn end_label(text: &str, at: Point, colour: Colour) {
    let st = Style::new(10.0, Weight::Medium, colour);
    let w = draw::width_of(text, st);
    let h = st.line_height();
    nsa(theme::CANVAS, 0.92).setFill();
    rounded(rect(at.x - w / 2.0 - 2.0, at.y - h / 2.0, w + 4.0, h), 3.0).fill();
    draw::text(text, rect(at.x - w / 2.0, at.y - h / 2.0, w, h), st);
}

fn selection_ring(r: &Rect) {
    let ring = rounded(
        rect(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0),
        RADIUS + 3.0,
    );
    ring.setLineWidth(2.0);
    ns(theme::ACCENT).setStroke();
    ring.stroke();
    for (x, y) in [
        (r.x - 3.0, r.y - 3.0),
        (r.x + r.w + 3.0, r.y - 3.0),
        (r.x - 3.0, r.y + r.h + 3.0),
        (r.x + r.w + 3.0, r.y + r.h + 3.0),
    ] {
        let h = NSBezierPath::bezierPathWithRect(rect(x - 3.5, y - 3.5, 7.0, 7.0));
        ns(theme::WHITE).setFill();
        h.fill();
        h.setLineWidth(1.5);
        h.stroke();
    }
}

/// An overlay's mark on a shape.
fn mark(r: &Rect, m: Mark) {
    let colour = match m {
        Mark::Impact => Colour(0xE8, 0x6A, 0x10),
        Mark::Added => Colour(0x1E, 0x9E, 0x4F),
        Mark::Changed => Colour(0x0A, 0x66, 0xD8),
    };
    let path = rounded(
        rect(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0),
        RADIUS + 3.0,
    );
    path.setLineWidth(2.5);
    nsa(colour, 0.85).setStroke();
    path.stroke();
    if m != Mark::Impact {
        let label = if m == Mark::Added { "new" } else { "changed" };
        let st = Style::new(9.5, Weight::Bold, theme::WHITE);
        let w = draw::width_of(label, st) + 10.0;
        let tag = rounded(rect(r.x + r.w - w + 4.0, r.y - 10.0, w, 15.0), 7.5);
        ns(colour).setFill();
        tag.fill();
        draw::text(label, rect(r.x + r.w - w + 9.0, r.y - 9.0, w, 13.0), st);
    }
}

/// Arrows under the selected element to the other views it is in.
fn arrows(r: &Rect, prev: &str, next: &str, n: usize, others: &[Rect], room: &Rect) {
    let (left, right) = hop_arrows(r);
    let pill = rect(
        left.x - 2.0,
        left.y - 2.0,
        right.x + right.w - left.x + 4.0,
        left.h + 4.0,
    );
    fill_with_shadow(&rounded(pill, 13.0), theme::WHITE, 0.14, 3.0, 1.0);
    for (a, glyph) in [(left, "chevron.up"), (right, "chevron.down")] {
        let cell = rect(a.x, a.y, a.w, a.h);
        ns(theme::ROW_SELECTED).setFill();
        rounded(cell, 11.0).fill();
        super::workspace::symbol(glyph, cell, 11.0, theme::ACCENT);
    }
    let label = if n == 1 {
        "1 more view".to_string()
    } else {
        format!("{n} more views")
    };
    draw::text(
        &label,
        rect(
            left.x + left.w,
            left.y + 4.0,
            right.x - left.x - left.w,
            14.0,
        ),
        Style::new(10.5, Weight::Semibold, theme::INK2).aligned(NSTextAlignment::Center),
    );
    // Where each arrow goes, beside it, on a chip so line labels
    // underneath do not run into it.
    let st = Style::new(10.5, Weight::Medium, theme::INK2);
    let chip = |x: f64, w: f64| {
        theme::nsa(theme::WHITE, 0.94).setFill();
        rounded(rect(x - 5.0, left.y + 2.0, w + 10.0, 18.0), 9.0).fill();
    };
    let clear = |x: f64, w: f64| {
        let (x0, x1, y0, y1) = (x - 5.0, x + w + 5.0, left.y + 2.0, left.y + 20.0);
        x0 >= room.x
            && x1 <= room.x + room.w
            && !others
                .iter()
                .any(|o| x0 < o.x + o.w && x1 > o.x && y0 < o.y + o.h && y1 > o.y)
    };
    let pw = draw::width_of(prev, st).min(160.0);
    if !prev.is_empty() && prev != next && clear(left.x - pw - 10.0, pw) {
        let x = left.x - pw - 10.0;
        chip(x, pw);
        draw::text(
            prev,
            rect(x, left.y + 4.0, pw, 14.0),
            st.aligned(NSTextAlignment::Right),
        );
    }
    let nw = draw::width_of(next, st).min(160.0);
    let x = right.x + right.w + 10.0;
    if clear(x, nw) {
        chip(x, nw);
        draw::text(next, rect(x, right.y + 4.0, nw, 14.0), st);
    }
}
