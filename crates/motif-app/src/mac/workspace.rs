//! The Model workspace: a tools strip down the left, a drawer of views
//! under the canvas, and Inspector / Layers / History tabs on the right,
//! as in the workspace mockup.

use super::draw::{self, fill_rect, hairline, p, rect, rounded, Style, Weight};
use super::panels::Hits;
use super::theme::{self, ns, Layer};
use motif_model::security::Actor;
use motif_model::view::View;
use motif_model::{Command, Model, ObjectId, Transaction};
use motif_render::{Colour, Item, Point, Rect, Scene};
use objc2_app_kit::{NSCompositingOperation, NSImage, NSImageSymbolConfiguration, NSTextAlignment};
use objc2_foundation::{NSPoint, NSRect, NSString};
use std::collections::HashSet;

pub const TOOLS_W: f64 = 52.0;
pub const DRAWER_H: f64 = 148.0;
pub const TABS_H: f64 = 40.0;

const CARD_W: f64 = 150.0;
const THUMB_H: f64 = 84.0;
const CARD_GAP: f64 = 12.0;
const DRAWER_HEAD: f64 = 28.0;

// ---------------------------------------------------------------------------
// State

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Hand,
    Add,
    Describe,
    Lens,
    Pictures,
    Fit,
    Drawer,
    /// The element and relationship types in use.
    Swatch,
}

impl Tool {
    /// (tool, SF Symbol, tip) for the strip, top to bottom; `None` is a gap.
    const STRIP: [Option<(Tool, &'static str)>; 9] = [
        Some((Tool::Select, "cursorarrow")),
        Some((Tool::Hand, "hand.raised")),
        None,
        Some((Tool::Add, "plus.square")),
        Some((Tool::Describe, "sparkles")),
        None,
        Some((Tool::Lens, "circle.hexagongrid")),
        Some((Tool::Pictures, "photo.on.rectangle")),
        Some((Tool::Fit, "arrow.up.left.and.down.right.magnifyingglass")),
    ];

    pub fn tip(self) -> &'static str {
        match self {
            Tool::Select => "Select and move (V)",
            Tool::Hand => "Pan the view (H)",
            Tool::Add => "Add an element",
            Tool::Describe => "Describe a change",
            Tool::Lens => "Explore relationships in Lens",
            Tool::Pictures => "Pictures in place of figures",
            Tool::Fit => "Fit the view",
            Tool::Drawer => "Show or hide the views",
            Tool::Swatch => "The element type Add places, and the last relationship drawn",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Inspector,
    Layers,
    History,
    Library,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Inspector, Tab::Layers, Tab::History, Tab::Library];

    fn name(self) -> &'static str {
        match self {
            Tab::Inspector => "Inspector",
            Tab::Layers => "Layers",
            Tab::History => "History",
            Tab::Library => "Library",
        }
    }
}

/// A view with more lines than this shows them on demand unless the
/// modeller chose otherwise.
pub const BUSY_LINES: usize = 20;

/// Overlays over the canvas, like adjustment layers: each marks shapes
/// without changing the view.
#[derive(Clone, Debug, Default)]
pub struct Overlays {
    /// Everything within two relationships of the selection.
    pub impact: bool,
    /// What changed since the last commit, or since the model was opened.
    pub changes: bool,
    /// Relationships labelled with what they mean ("serves").
    pub verbs: bool,
    /// Lines only for the selection: chosen on or off, or `None` to let
    /// busy views (more than [`BUSY_LINES`] lines) start quiet.
    pub quiet: Option<bool>,
    /// Whether the current view shows lines on demand now.
    pub quiet_now: bool,
    /// (view, relationship type) shown as a matrix in place of its lines.
    pub matrices: HashSet<(ObjectId, motif_meta::TypeRef)>,
    /// Views already opened, so a view's own matrix default
    /// (`motif:matrix`) is applied once and the switch back to lines stays.
    pub seeded: HashSet<ObjectId>,
    /// The matrix card's drawing now, if any.
    pub matrix_svg: Option<String>,
    /// What the changes are compared with, in words.
    pub since: String,
    /// What the changes overlay found, in words.
    pub found: String,
}

/// The Library tab.
#[derive(Clone, Debug, Default)]
pub struct LibraryState {
    /// Reference models (true) or patterns.
    pub models: bool,
    /// Patterns: (id, name, summary, element count).
    pub patterns: Vec<(String, String, String, usize)>,
    /// The open reference model's elements: (id, name, type label, layer).
    pub elements: Vec<(String, String, String, Layer)>,
    pub reference: String,
    /// Elements already brought in from it, by reference id.
    pub brought: HashSet<String>,
}

/// A view's miniature for the drawer, in the view's own coordinates.
#[derive(Clone, Debug)]
pub struct Thumb {
    pub name: String,
    pub bounds: Rect,
    pub boxes: Vec<(Rect, Colour, Colour)>,
    pub lines: Vec<Vec<Point>>,
}

impl Default for Thumb {
    fn default() -> Thumb {
        Thumb {
            name: String::new(),
            bounds: Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
            boxes: vec![],
            lines: vec![],
        }
    }
}

#[derive(Default)]
pub struct WorkState {
    pub tool: ToolState,
    pub tab: Tab,
    pub drawer: bool,
    /// Layers hidden on the canvas.
    pub hidden: HashSet<Layer>,
    pub hide_lines: bool,
    /// One per view, in the app's view order.
    pub thumbs: Vec<Thumb>,
    pub current: Option<usize>,
    /// Element count per layer, and relationships, across the model.
    pub layers: Vec<(Layer, usize)>,
    pub relationships: usize,
    /// Done changes (oldest first) and undone ones (next to redo last).
    pub done: Vec<String>,
    pub undone: Vec<String>,
    /// (label, value) rows about where the model lives.
    pub place: Vec<(String, String)>,
    /// Tools lit as on: Lens and Pictures.
    pub lens_on: bool,
    pub pictures_on: bool,
    /// Tab hides the tools, drawer and dock.
    pub hide_panels: bool,
    /// Shapes selected on the canvas.
    pub selected: usize,
    /// The element type the Add tool places, and the last relationship
    /// drawn: (label, swatch).
    pub element_ty: Option<(String, theme::Swatch)>,
    pub relation_ty: Option<String>,
    /// Drawer cards that show the selected element.
    pub shows_selected: HashSet<usize>,
    pub overlays: Overlays,
    pub library: LibraryState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ToolState {
    #[default]
    Select,
    Hand,
}

// ---------------------------------------------------------------------------
// SF Symbols

/// Draw an SF Symbol centred in `r`, in `ink`.
pub fn symbol(name: &str, r: NSRect, size: f64, ink: Colour) {
    let Some(img) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    ) else {
        return;
    };
    let cfg = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, 0.0)
        .configurationByApplyingConfiguration(
            &NSImageSymbolConfiguration::configurationWithHierarchicalColor(&ns(ink)),
        );
    let img = img.imageWithSymbolConfiguration(&cfg).unwrap_or(img);
    let s = img.size();
    let dst = rect(
        r.origin.x + (r.size.width - s.width) / 2.0,
        r.origin.y + (r.size.height - s.height) / 2.0,
        s.width,
        s.height,
    );
    unsafe {
        img.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
            dst,
            NSRect::ZERO,
            NSCompositingOperation::SourceOver,
            1.0,
            true,
            None,
        );
    }
}

fn inside(r: NSRect, at: NSPoint) -> bool {
    at.x >= r.origin.x
        && at.x <= r.origin.x + r.size.width
        && at.y >= r.origin.y
        && at.y <= r.origin.y + r.size.height
}

// ---------------------------------------------------------------------------
// Tools strip

const TOOL: f64 = 36.0;

fn tool_rects(bounds: NSRect) -> Vec<(NSRect, Tool)> {
    let x = (TOOLS_W - TOOL) / 2.0;
    let mut y = 12.0;
    let mut out = vec![];
    for t in Tool::STRIP {
        match t {
            Some((tool, _)) => {
                out.push((rect(x, y, TOOL, TOOL), tool));
                y += TOOL + 4.0;
            }
            None => y += 12.0,
        }
    }
    // The type swatch under the tools.
    out.push((rect(x, y + 8.0, TOOL, TOOL), Tool::Swatch));
    // The drawer toggle sits at the foot.
    out.push((
        rect(x, bounds.size.height - TOOL - 12.0, TOOL, TOOL),
        Tool::Drawer,
    ));
    out
}

fn tool_symbol(tool: Tool) -> &'static str {
    Tool::STRIP
        .iter()
        .flatten()
        .find(|(t, _)| *t == tool)
        .map(|(_, s)| *s)
        .unwrap_or("rectangle.bottomthird.inset.filled")
}

pub fn paint_tools(state: &WorkState, bounds: NSRect) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    fill_rect(bounds, theme::SIDEBAR);
    hairline(p(w - 0.5, 0.0), p(w - 0.5, h), theme::HAIRLINE);
    for (r, tool) in tool_rects(bounds) {
        let on = match tool {
            Tool::Select => state.tool == ToolState::Select && !state.lens_on,
            Tool::Hand => state.tool == ToolState::Hand && !state.lens_on,
            Tool::Lens => state.lens_on,
            Tool::Pictures => state.pictures_on,
            Tool::Drawer => state.drawer,
            _ => false,
        };
        if on {
            ns(theme::ROW_SELECTED).setFill();
            rounded(r, 8.0).fill();
        }
        if tool == Tool::Swatch {
            swatch(state, r);
            continue;
        }
        let ink = if on { theme::ACCENT } else { theme::INK2 };
        symbol(tool_symbol(tool), r, 15.0, ink);
    }
    // A rule above the drawer toggle.
    let foot = h - TOOL - 22.0;
    hairline(p(12.0, foot), p(w - 12.0, foot), theme::HAIRLINE);
}

/// Two overlapping squares, like a paint program's colours: the element
/// type in front, the relationship behind.
fn swatch(state: &WorkState, r: NSRect) {
    let back = rect(r.origin.x + 13.0, r.origin.y + 13.0, 18.0, 18.0);
    let path = rounded(back, 3.0);
    ns(theme::WHITE).setFill();
    path.fill();
    path.setLineWidth(1.0);
    ns(theme::INK3).setStroke();
    path.stroke();
    let line = objc2_app_kit::NSBezierPath::bezierPath();
    line.moveToPoint(p(back.origin.x + 4.0, back.origin.y + 14.0));
    line.lineToPoint(p(back.origin.x + 14.0, back.origin.y + 4.0));
    line.setLineWidth(1.5);
    ns(if state.relation_ty.is_some() {
        theme::INK
    } else {
        theme::INK3
    })
    .setStroke();
    line.stroke();
    let front = rect(r.origin.x + 5.0, r.origin.y + 5.0, 18.0, 18.0);
    let path = rounded(front, 3.0);
    let sw = state
        .element_ty
        .as_ref()
        .map(|(_, s)| *s)
        .unwrap_or(Layer::Business.swatch());
    ns(sw.fill).setFill();
    path.fill();
    path.setLineWidth(1.0);
    ns(sw.border).setStroke();
    path.stroke();
}

/// Where each tool sits, with its tip.
pub fn tips(bounds: NSRect) -> Vec<(NSRect, Tool, &'static str)> {
    tool_rects(bounds)
        .into_iter()
        .map(|(r, t)| (r, t, t.tip()))
        .collect()
}

pub fn tool_at(bounds: NSRect, at: NSPoint) -> Option<(Tool, NSRect)> {
    tool_rects(bounds)
        .into_iter()
        .find(|(r, _)| inside(*r, at))
        .map(|(r, t)| (t, r))
}

// ---------------------------------------------------------------------------
// The view drawer

/// Build a view's miniature from its scene.
pub fn thumb(model: &Model, scene: &Scene) -> Thumb {
    let mut t = Thumb {
        name: scene.title.clone(),
        bounds: scene.bounds,
        ..Thumb::default()
    };
    for item in &scene.items {
        match item {
            Item::Box {
                rect, fill, shows, ..
            } => {
                let sw = theme::swatch_for(model.registry(), shows, *fill);
                t.boxes.push((*rect, sw.fill, sw.border));
            }
            Item::Line { points, .. } => t.lines.push(points.clone()),
        }
    }
    t
}

/// The drawer's content width for `n` cards.
pub fn drawer_width(n: usize) -> f64 {
    16.0 + n as f64 * (CARD_W + CARD_GAP)
}

fn card_rect(i: usize) -> NSRect {
    rect(
        16.0 + i as f64 * (CARD_W + CARD_GAP),
        DRAWER_HEAD,
        CARD_W,
        THUMB_H + 24.0,
    )
}

pub fn paint_drawer(state: &WorkState, bounds: NSRect) {
    let w = bounds.size.width;
    fill_rect(bounds, theme::SIDEBAR);
    hairline(p(0.0, 0.5), p(w, 0.5), theme::HAIRLINE);
    let head = Style::new(10.5, Weight::Semibold, theme::INK3);
    draw::text(
        &format!(
            "VIEWS  ·  {}{}",
            state.thumbs.len(),
            if state.shows_selected.is_empty() {
                String::new()
            } else {
                format!("  ·  the selection is in {}", state.shows_selected.len())
            }
        ),
        rect(16.0, 9.0, w - 32.0, 14.0),
        head,
    );
    for (i, t) in state.thumbs.iter().enumerate() {
        let r = card_rect(i);
        let current = state.current == Some(i);
        let frame = rect(r.origin.x, r.origin.y, CARD_W, THUMB_H);
        let path = rounded(frame, 7.0);
        ns(theme::WHITE).setFill();
        path.fill();
        if current {
            path.setLineWidth(2.0);
            ns(theme::ACCENT).setStroke();
        } else {
            path.setLineWidth(1.0);
            ns(theme::HAIRLINE).setStroke();
        }
        path.stroke();
        paint_thumb(
            t,
            rect(
                r.origin.x + 8.0,
                r.origin.y + 8.0,
                CARD_W - 16.0,
                THUMB_H - 16.0,
            ),
        );
        if state.shows_selected.contains(&i) {
            let dot = objc2_app_kit::NSBezierPath::bezierPathWithOvalInRect(rect(
                r.origin.x + 6.0,
                r.origin.y + 6.0,
                9.0,
                9.0,
            ));
            ns(theme::ACCENT).setFill();
            dot.fill();
        }
        let st = Style::new(
            11.5,
            if current {
                Weight::Semibold
            } else {
                Weight::Regular
            },
            if current { theme::ACCENT } else { theme::INK },
        )
        .aligned(NSTextAlignment::Center);
        draw::text(
            &t.name,
            rect(r.origin.x, r.origin.y + THUMB_H + 5.0, CARD_W, 16.0),
            st,
        );
    }
}

fn paint_thumb(t: &Thumb, into: NSRect) {
    if t.bounds.w <= 0.0 || t.bounds.h <= 0.0 {
        draw::text(
            "Empty",
            rect(
                into.origin.x,
                into.origin.y + into.size.height / 2.0 - 8.0,
                into.size.width,
                16.0,
            ),
            Style::new(11.0, Weight::Regular, theme::INK3).aligned(NSTextAlignment::Center),
        );
        return;
    }
    let k = (into.size.width / t.bounds.w).min(into.size.height / t.bounds.h);
    let ox = into.origin.x + (into.size.width - t.bounds.w * k) / 2.0;
    let oy = into.origin.y + (into.size.height - t.bounds.h * k) / 2.0;
    let at = |q: Point| p(ox + (q.x - t.bounds.x) * k, oy + (q.y - t.bounds.y) * k);
    for pts in &t.lines {
        if pts.len() < 2 {
            continue;
        }
        let b = objc2_app_kit::NSBezierPath::bezierPath();
        b.moveToPoint(at(pts[0]));
        for q in &pts[1..] {
            b.lineToPoint(at(*q));
        }
        b.setLineWidth(0.6);
        ns(theme::INK3).setStroke();
        b.stroke();
    }
    for (r, fill, border) in &t.boxes {
        let o = at(Point { x: r.x, y: r.y });
        let rr = rect(o.x, o.y, (r.w * k).max(2.0), (r.h * k).max(2.0));
        let path = rounded(rr, 1.5);
        ns(*fill).setFill();
        path.fill();
        path.setLineWidth(0.5);
        ns(*border).setStroke();
        path.stroke();
    }
}

pub fn card_at(state: &WorkState, at: NSPoint) -> Option<usize> {
    (0..state.thumbs.len()).find(|&i| inside(card_rect(i), at))
}

// ---------------------------------------------------------------------------
// Dock tabs

fn tab_rects(bounds: NSRect) -> Vec<(NSRect, Tab)> {
    let pad = 14.0;
    let w = (bounds.size.width - 2.0 * pad) / Tab::ALL.len() as f64;
    Tab::ALL
        .iter()
        .enumerate()
        .map(|(i, t)| (rect(pad + i as f64 * w, 8.0, w, 24.0), *t))
        .collect()
}

pub fn paint_tabs(tab: Tab, bounds: NSRect) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    fill_rect(bounds, theme::INSPECTOR);
    hairline(p(0.5, 0.0), p(0.5, h), theme::HAIRLINE);
    hairline(p(0.0, h - 0.5), p(w, h - 0.5), theme::HAIRLINE);
    let rs = tab_rects(bounds);
    if let (Some(first), Some(last)) = (rs.first(), rs.last()) {
        let all = rect(
            first.0.origin.x,
            first.0.origin.y,
            last.0.origin.x + last.0.size.width - first.0.origin.x,
            24.0,
        );
        ns(Colour(0xEB, 0xEB, 0xEF)).setFill();
        rounded(all, 7.0).fill();
    }
    for (r, t) in rs {
        let on = t == tab;
        if on {
            let inset = rect(r.origin.x + 2.0, r.origin.y + 2.0, r.size.width - 4.0, 20.0);
            draw::fill_with_shadow(&rounded(inset, 5.5), theme::WHITE, 0.12, 2.0, 1.0);
        }
        let st = Style::new(
            12.0,
            if on {
                Weight::Semibold
            } else {
                Weight::Regular
            },
            if on { theme::INK } else { theme::INK2 },
        )
        .aligned(NSTextAlignment::Center);
        draw::text(
            t.name(),
            rect(r.origin.x, r.origin.y + 4.0, r.size.width, 16.0),
            st,
        );
    }
}

pub fn tab_at(bounds: NSRect, at: NSPoint) -> Option<Tab> {
    tab_rects(bounds)
        .into_iter()
        .find(|(r, _)| inside(*r, at))
        .map(|(_, t)| t)
}

// ---------------------------------------------------------------------------
// Layers

const PAD: f64 = 18.0;
const ROW: f64 = 30.0;

fn section(title: &str, y: f64, w: f64, draw_it: bool) {
    if draw_it {
        draw::text(
            &title.to_uppercase(),
            rect(PAD, y, w - 2.0 * PAD, 14.0),
            Style::new(10.5, Weight::Semibold, theme::INK3),
        );
    }
}

fn eye(r: NSRect, shown: bool) {
    symbol(
        if shown { "eye" } else { "eye.slash" },
        r,
        12.0,
        if shown { theme::INK2 } else { theme::INK3 },
    );
}

/// Paint the Layers tab (or only measure it). Returns the height used.
pub fn layers(state: &WorkState, bounds: NSRect, draw_it: bool, hits: &mut Hits) -> f64 {
    hits.clear();
    let w = bounds.size.width;
    if draw_it {
        fill_rect(bounds, theme::INSPECTOR);
        hairline(p(0.5, 0.0), p(0.5, bounds.size.height), theme::HAIRLINE);
    }
    let mut y = 16.0;
    section("Show on the canvas", y, w, draw_it);
    y += 22.0;
    let mut row = |label: &str,
                   count: usize,
                   swatch: Option<theme::Swatch>,
                   shown: bool,
                   key: String,
                   y: f64| {
        let r = rect(8.0, y, w - 16.0, ROW);
        hits.push((r, key));
        if !draw_it {
            return;
        }
        let ink = if shown { theme::INK } else { theme::INK3 };
        if let Some(sw) = swatch {
            let chip = rounded(rect(PAD, y + 8.0, 14.0, 14.0), 3.5);
            ns(if shown {
                sw.fill
            } else {
                theme::tint(sw.fill, 0.6)
            })
            .setFill();
            chip.fill();
            chip.setLineWidth(1.0);
            ns(sw.border).setStroke();
            chip.stroke();
        } else {
            hairline(p(PAD, y + 15.0), p(PAD + 14.0, y + 15.0), ink);
        }
        draw::text(
            label,
            rect(PAD + 24.0, y + 7.0, w - 140.0, 16.0),
            Style::new(12.5, Weight::Regular, ink),
        );
        let n = count.to_string();
        let st = Style::new(11.5, Weight::Regular, theme::INK3).aligned(NSTextAlignment::Right);
        draw::text(&n, rect(w - PAD - 70.0, y + 8.0, 40.0, 16.0), st);
        eye(rect(w - PAD - 22.0, y + 5.0, 22.0, 20.0), shown);
        hairline(
            p(PAD, y + ROW - 0.5),
            p(w - PAD, y + ROW - 0.5),
            theme::HAIRLINE,
        );
    };
    for (i, (layer, n)) in state.layers.iter().enumerate() {
        row(
            layer.name(),
            *n,
            Some(layer.swatch()),
            !state.hidden.contains(layer),
            format!("layer:{i}"),
            y,
        );
        y += ROW;
    }
    row(
        "Relationships",
        state.relationships,
        None,
        !state.hide_lines,
        "lines".into(),
        y,
    );
    y += ROW + 18.0;
    section("Overlays", y, w, draw_it);
    y += 22.0;
    let o = &state.overlays;
    for (label, on, key) in [
        ("Impact of the selection", o.impact, "overlay:impact"),
        (
            if o.since.is_empty() {
                "Changes"
            } else {
                o.since.as_str()
            },
            o.changes,
            "overlay:changes",
        ),
        ("Relationship types on lines", o.verbs, "overlay:verbs"),
        ("Lines only for the selection", o.quiet_now, "overlay:quiet"),
    ] {
        let r = rect(8.0, y, w - 16.0, ROW);
        hits.push((r, key.to_string()));
        if draw_it {
            let b = rect(PAD, y + 8.0, 14.0, 14.0);
            let path = rounded(b, 4.0);
            ns(if on { theme::ACCENT } else { theme::WHITE }).setFill();
            path.fill();
            ns(if on { theme::ACCENT } else { theme::INK3 }).setStroke();
            path.setLineWidth(1.0);
            path.stroke();
            if on {
                symbol("checkmark", b, 8.0, theme::WHITE);
            }
            let text = if key == "overlay:changes" && !o.since.is_empty() {
                format!("Changes {}", o.since)
            } else {
                label.to_string()
            };
            draw::text(
                &text,
                rect(PAD + 24.0, y + 7.0, w - 2.0 * PAD - 24.0, 16.0),
                Style::new(12.5, Weight::Regular, theme::INK),
            );
        }
        y += ROW;
    }
    if o.changes && !o.found.is_empty() {
        if draw_it {
            draw::text(
                &o.found,
                rect(PAD + 24.0, y, w - 2.0 * PAD - 24.0, 32.0),
                Style::new(11.5, Weight::Regular, theme::INK2).wrapped(),
            );
        }
        y += 34.0;
    }
    y += 12.0;
    if draw_it {
        draw::text(
            "Hiding a layer only changes what this canvas shows. The model and the other views keep everything.",
            rect(PAD, y, w - 2.0 * PAD, 60.0),
            Style::new(11.5, Weight::Regular, theme::INK2).wrapped(),
        );
    }
    y + 60.0
}

/// Drop shapes on hidden layers, and lines that end on them, from a scene.
pub fn hide(scene: &mut Scene, view: &View, model: &Model, state: &WorkState) {
    if state.hidden.is_empty() && !state.hide_lines {
        return;
    }
    let mut gone: HashSet<ObjectId> = scene
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Box { id, shows, .. }
                if state.hidden.contains(&Layer::of(model.registry(), shows)) =>
            {
                Some(id.clone())
            }
            _ => None,
        })
        .collect();
    // Lines can end on other lines: follow until nothing more goes.
    let lines = view.connections();
    loop {
        let before = gone.len();
        for c in &lines {
            if state.hide_lines || gone.contains(&c.source) || gone.contains(&c.target) {
                gone.insert(c.id.clone());
            }
        }
        if gone.len() == before {
            break;
        }
    }
    scene.items.retain(|i| {
        let id = match i {
            Item::Box { id, .. } | Item::Line { id, .. } => id,
        };
        !gone.contains(id)
    });
}

// ---------------------------------------------------------------------------
// History

/// Say what a change did, in a few words.
pub fn summary(model: &Model, actor: &Actor, tx: &Transaction) -> String {
    let name = |id: &ObjectId| -> String {
        model
            .get(actor, id)
            .map(|c| format!("“{}”", c.name))
            .or_else(|_| model.view(actor, id).map(|v| format!("“{}”", v.name)))
            .unwrap_or_else(|_| "an item".into())
    };
    let one = |c: &Command| -> Option<String> {
        Some(match c {
            Command::Create(c) => match &c.endpoints {
                Some(e) => format!("Connected {} to {}", name(&e.source), name(&e.target)),
                None => format!(
                    "Added {} “{}”",
                    theme::type_label(c.ty.local_name()).to_lowercase(),
                    c.name
                ),
            },
            Command::Rename { name, .. } => format!("Renamed to “{name}”"),
            Command::SetDocumentation { id, .. } => format!("Wrote about {}", name(id)),
            Command::SetAttribute { id, .. } | Command::SetProperties { id, .. } => {
                format!("Changed details of {}", name(id))
            }
            Command::SetSpecialisation { id, .. } | Command::Retype { id, .. } => {
                format!("Changed the type of {}", name(id))
            }
            Command::SetLabel { id, .. } => format!("Relabelled {}", name(id)),
            Command::Delete { .. } => "Deleted from the model".into(),
            Command::Replace(c) => format!("Restored “{}”", c.name),
            Command::CreateView(v) => format!("Added view “{}”", v.name),
            Command::ReplaceView(v) => format!("Changed view “{}”", v.name),
            Command::DeleteView { .. } => "Deleted a view".into(),
            Command::SetMeta(_) => "Changed the design’s details".into(),
            Command::SetImage { path, .. } => format!("Changed picture {path}"),
        })
    };
    // Lead with what matters most: new things, then edits, then layout.
    let rank = |c: &Command| match c {
        Command::Create(c) if c.endpoints.is_none() => 0,
        Command::CreateView(_) | Command::Delete { .. } | Command::DeleteView { .. } => 1,
        Command::Create(_) => 2,
        Command::ReplaceView(_) => 4,
        Command::SetMeta(_) => 5,
        _ => 3,
    };
    let Some(lead) = tx.commands.iter().min_by_key(|c| rank(c)) else {
        return "Nothing".into();
    };
    let text = one(lead).unwrap_or_default();
    match tx.commands.len() {
        1 => text,
        2 => format!("{text}, and 1 more change"),
        n => format!("{text}, and {} more changes", n - 1),
    }
}

/// Paint the History tab (or only measure it). Returns the height used.
pub fn history(state: &WorkState, bounds: NSRect, draw_it: bool, hits: &mut Hits) -> f64 {
    hits.clear();
    let w = bounds.size.width;
    if draw_it {
        fill_rect(bounds, theme::INSPECTOR);
        hairline(p(0.5, 0.0), p(0.5, bounds.size.height), theme::HAIRLINE);
    }
    let mut y = 16.0;
    // Undo and Redo.
    let bw = (w - 2.0 * PAD - 8.0) / 2.0;
    for (i, (label, key, can)) in [
        ("Undo", "undo", !state.done.is_empty()),
        ("Redo", "redo", !state.undone.is_empty()),
    ]
    .into_iter()
    .enumerate()
    {
        let r = rect(PAD + i as f64 * (bw + 8.0), y, bw, 28.0);
        if can {
            hits.push((r, key.into()));
        }
        if draw_it {
            let path = rounded(r, 7.0);
            ns(theme::WHITE).setFill();
            path.fill();
            path.setLineWidth(1.0);
            ns(theme::HAIRLINE).setStroke();
            path.stroke();
            draw::text(
                label,
                rect(r.origin.x, r.origin.y + 6.0, r.size.width, 16.0),
                Style::new(
                    12.0,
                    Weight::Medium,
                    if can { theme::INK } else { theme::INK3 },
                )
                .aligned(NSTextAlignment::Center),
            );
        }
    }
    y += 44.0;
    section("Changes this session", y, w, draw_it);
    y += 22.0;
    if state.done.is_empty() && state.undone.is_empty() {
        if draw_it {
            draw::text(
                "Nothing changed since the model was opened.",
                rect(PAD, y, w - 2.0 * PAD, 40.0),
                Style::new(12.0, Weight::Regular, theme::INK3).wrapped(),
            );
        }
        y += 36.0;
    }
    let text_w = w - 2.0 * PAD - 22.0;
    let st = Style::new(12.0, Weight::Regular, theme::INK).wrapped();
    let mut row = |text: &str, done: bool, now: bool, key: String, y: &mut f64| {
        let h = draw::measure(text, text_w, st).height.max(16.0) + 12.0;
        hits.push((rect(8.0, *y, w - 16.0, h), key));
        if draw_it {
            if now {
                ns(theme::ROW_SELECTED).setFill();
                rounded(rect(8.0, *y, w - 16.0, h), 6.0).fill();
            }
            let dot = rect(PAD + 2.0, *y + 10.0, 7.0, 7.0);
            let o = objc2_app_kit::NSBezierPath::bezierPathWithOvalInRect(dot);
            if done {
                ns(if now { theme::ACCENT } else { theme::INK3 }).setFill();
                o.fill();
            } else {
                o.setLineWidth(1.0);
                ns(theme::INK3).setStroke();
                o.stroke();
            }
            let ink = if done { theme::INK } else { theme::INK3 };
            draw::text(
                text,
                rect(PAD + 20.0, *y + 6.0, text_w, h - 6.0),
                Style::new(12.0, Weight::Regular, ink).wrapped(),
            );
        }
        *y += h;
    };
    // Newest at the top: undone changes first (greyed), then what is done.
    for (i, t) in state.undone.iter().enumerate() {
        // undone[0] is the furthest away to redo.
        let steps = state.undone.len() - i;
        row(t, false, false, format!("redo:{steps}"), &mut y);
    }
    let n = state.done.len();
    for (i, t) in state.done.iter().enumerate().rev() {
        let steps = n - 1 - i;
        row(t, true, i + 1 == n, format!("undo:{steps}"), &mut y);
    }
    if !state.place.is_empty() {
        y += 18.0;
        section("Where it lives", y, w, draw_it);
        y += 22.0;
        for (k, v) in &state.place {
            if draw_it {
                draw::text(
                    k,
                    rect(PAD, y, 70.0, 16.0),
                    Style::new(12.0, Weight::Regular, theme::INK2),
                );
                draw::text(
                    v,
                    rect(PAD + 74.0, y, w - 2.0 * PAD - 74.0, 16.0),
                    Style::new(12.0, Weight::Regular, theme::INK),
                );
            }
            y += 22.0;
        }
    }
    y + 16.0
}

// ---------------------------------------------------------------------------
// Options bar

pub const OPT_H: f64 = 36.0;

/// What a click on the options bar does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptKey {
    Align(motif_edit::view::Align),
    Similar,
}

fn align_symbol(a: motif_edit::view::Align) -> (&'static str, &'static str) {
    use motif_edit::view::Align::*;
    match a {
        Left => ("align.horizontal.left", "Align left edges"),
        Centre => ("align.horizontal.center", "Align centres across"),
        Right => ("align.horizontal.right", "Align right edges"),
        Top => ("align.vertical.top", "Align top edges"),
        Middle => ("align.vertical.center", "Align middles"),
        Bottom => ("align.vertical.bottom", "Align bottom edges"),
        SpreadAcross => ("distribute.horizontal.center", "Spread evenly across"),
        SpreadDown => ("distribute.vertical.center", "Spread evenly down"),
    }
}

fn opt_rects(bounds: NSRect) -> Vec<(NSRect, OptKey, &'static str)> {
    let mut x = 150.0;
    let y = (bounds.size.height - 26.0) / 2.0;
    let mut out = vec![];
    for (i, a) in motif_edit::view::Align::ALL.iter().enumerate() {
        if i == 3 || i == 6 {
            x += 8.0;
        }
        out.push((
            rect(x, y, 28.0, 26.0),
            OptKey::Align(*a),
            align_symbol(*a).1,
        ));
        x += 30.0;
    }
    x += 18.0;
    out.push((
        rect(x, y, 128.0, 26.0),
        OptKey::Similar,
        "Select every shape of the same type (W)",
    ));
    out
}

/// Tips for the options bar's buttons.
pub fn opt_tips(bounds: NSRect) -> Vec<(NSRect, &'static str)> {
    opt_rects(bounds)
        .into_iter()
        .map(|(r, _, t)| (r, t))
        .collect()
}

pub fn opt_at(state: &WorkState, bounds: NSRect, at: NSPoint) -> Option<OptKey> {
    if state.tool != ToolState::Select || state.lens_on {
        return None;
    }
    opt_rects(bounds)
        .into_iter()
        .find(|(r, _, _)| inside(*r, at))
        .map(|(_, k, _)| k)
}

pub fn paint_optbar(state: &WorkState, bounds: NSRect) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    fill_rect(bounds, theme::SIDEBAR);
    hairline(p(0.0, h - 0.5), p(w, h - 0.5), theme::HAIRLINE);
    let mid = (h - 16.0) / 2.0;
    let (tool, hint) = match (state.lens_on, state.tool) {
        (true, _) => ("Lens", "Click an element to explore what it connects to"),
        (_, ToolState::Hand) => (
            "Hand",
            "Drag to move around the canvas · V goes back to Move",
        ),
        _ => (
            "Move",
            "Shift-click adds to the selection · Tab hides the panels",
        ),
    };
    draw::text(
        tool,
        rect(16.0, mid, 60.0, 16.0),
        Style::new(13.0, Weight::Semibold, theme::INK),
    );
    let mut right_from = 90.0;
    if state.tool == ToolState::Select && !state.lens_on {
        draw::text(
            "Align",
            rect(96.0, mid + 1.0, 50.0, 16.0),
            Style::new(12.0, Weight::Regular, theme::INK2),
        );
        for (r, key, _) in opt_rects(bounds) {
            let live = match key {
                OptKey::Align(motif_edit::view::Align::SpreadAcross)
                | OptKey::Align(motif_edit::view::Align::SpreadDown) => state.selected >= 3,
                OptKey::Align(_) => state.selected >= 2,
                OptKey::Similar => state.selected >= 1,
            };
            let ink = if live { theme::INK } else { theme::INK3 };
            match key {
                OptKey::Align(a) => {
                    if live {
                        ns(theme::WHITE).setFill();
                        rounded(r, 5.0).fill();
                    }
                    symbol(align_symbol(a).0, r, 12.5, ink);
                }
                OptKey::Similar => {
                    let path = rounded(r, 6.0);
                    ns(theme::WHITE).setFill();
                    path.fill();
                    path.setLineWidth(1.0);
                    ns(theme::HAIRLINE).setStroke();
                    path.stroke();
                    symbol(
                        "wand.and.stars",
                        rect(r.origin.x + 4.0, r.origin.y, 22.0, r.size.height),
                        12.0,
                        ink,
                    );
                    draw::text(
                        "Select similar",
                        rect(r.origin.x + 28.0, r.origin.y + 5.0, 86.0, 16.0),
                        Style::new(12.0, Weight::Regular, ink),
                    );
                    draw::text(
                        "W",
                        rect(
                            r.origin.x + r.size.width - 18.0,
                            r.origin.y + 6.0,
                            12.0,
                            14.0,
                        ),
                        Style::new(10.5, Weight::Semibold, theme::INK3),
                    );
                    right_from = r.origin.x + r.size.width + 16.0;
                }
            }
        }
    }
    let note = if state.selected > 1 {
        format!("{} selected · {hint}", state.selected)
    } else {
        hint.to_string()
    };
    draw::text(
        &note,
        rect(
            right_from,
            mid + 1.0,
            (w - right_from - 16.0).max(0.0),
            16.0,
        ),
        Style::new(11.5, Weight::Regular, theme::INK3).aligned(NSTextAlignment::Right),
    );
}

// ---------------------------------------------------------------------------
// Library

/// Paint the Library tab (or only measure it). Returns the height used.
pub fn library(state: &WorkState, bounds: NSRect, draw_it: bool, hits: &mut Hits) -> f64 {
    hits.clear();
    let w = bounds.size.width;
    if draw_it {
        fill_rect(bounds, theme::INSPECTOR);
        hairline(p(0.5, 0.0), p(0.5, bounds.size.height), theme::HAIRLINE);
    }
    let lib = &state.library;
    let mut y = 14.0;
    // Patterns | Models.
    let half = (w - 2.0 * PAD) / 2.0;
    for (i, (label, key, on)) in [
        ("Patterns", "lib:patterns", !lib.models),
        ("Models", "lib:models", lib.models),
    ]
    .into_iter()
    .enumerate()
    {
        let r = rect(PAD + i as f64 * half, y, half, 24.0);
        hits.push((r, key.to_string()));
        if draw_it {
            let path = rounded(r, 6.0);
            ns(if on { theme::ACCENT } else { theme::WHITE }).setFill();
            path.fill();
            if !on {
                path.setLineWidth(1.0);
                ns(theme::HAIRLINE).setStroke();
                path.stroke();
            }
            draw::text(
                label,
                rect(r.origin.x, y + 4.0, half, 16.0),
                Style::new(
                    12.0,
                    Weight::Medium,
                    if on { theme::WHITE } else { theme::INK },
                )
                .aligned(NSTextAlignment::Center),
            );
        }
    }
    y += 36.0;
    let iw = w - 2.0 * PAD;
    let note = Style::new(11.5, Weight::Regular, theme::INK2).wrapped();
    if !lib.models {
        let intro = "Typed fragments with «placeholders». A placed copy remembers the pattern and its version, so a newer version can be offered.";
        let ih = draw::measure(intro, iw, note).height;
        if draw_it {
            draw::text(intro, rect(PAD, y, iw, ih + 2.0), note);
        }
        y += ih + 12.0;
        for (id, name, summary, n) in &lib.patterns {
            let ss = Style::new(11.5, Weight::Regular, theme::INK2).wrapped();
            let sh = draw::measure(summary, iw - 20.0, ss).height;
            let h = 20.0 + sh + 44.0;
            let card = rect(PAD, y, iw, h);
            if draw_it {
                let path = rounded(card, 8.0);
                ns(theme::WHITE).setFill();
                path.fill();
                path.setLineWidth(1.0);
                ns(theme::HAIRLINE).setStroke();
                path.stroke();
                draw::text(
                    name,
                    rect(PAD + 10.0, y + 8.0, iw - 20.0, 16.0),
                    Style::new(12.5, Weight::Semibold, theme::INK),
                );
                draw::text(summary, rect(PAD + 10.0, y + 26.0, iw - 20.0, sh + 2.0), ss);
                draw::text(
                    &format!("{n} elements · built-in"),
                    rect(PAD + 10.0, y + h - 24.0, iw - 120.0, 14.0),
                    Style::new(11.0, Weight::Regular, theme::INK3),
                );
            }
            let b = rect(PAD + iw - 96.0, y + h - 30.0, 86.0, 24.0);
            super::panels::button("Place", b, false, draw_it);
            hits.push((b, format!("pattern:{id}")));
            y += h + 8.0;
        }
        return y + 16.0;
    }
    let intro = format!(
        "{}: kept beside your model, read-only. Bring in copies an element and remembers where it came from; bringing it again shows the one you have.",
        lib.reference
    );
    let ih = draw::measure(&intro, iw, note).height;
    if draw_it {
        draw::text(&intro, rect(PAD, y, iw, ih + 2.0), note);
    }
    y += ih + 10.0;
    let mut last: Option<Layer> = None;
    for (id, name, ty, layer) in &lib.elements {
        if last != Some(*layer) {
            y += 6.0;
            section(layer.name(), y, w, draw_it);
            y += 20.0;
            last = Some(*layer);
        }
        let r = rect(8.0, y, w - 16.0, 26.0);
        let have = lib.brought.contains(id);
        if !have {
            hits.push((r, format!("ref:{id}")));
        }
        if draw_it {
            let sw = layer.swatch();
            let chip = rounded(rect(PAD, y + 7.0, 12.0, 12.0), 3.0);
            ns(sw.fill).setFill();
            chip.fill();
            chip.setLineWidth(1.0);
            ns(sw.border).setStroke();
            chip.stroke();
            draw::text(
                name,
                rect(PAD + 20.0, y + 5.0, iw - 110.0, 16.0),
                Style::new(12.0, Weight::Regular, theme::INK),
            );
            draw::text(
                if have { "In your model" } else { "Bring in" },
                rect(w - PAD - 90.0, y + 6.0, 90.0, 14.0),
                Style::new(
                    11.0,
                    Weight::Medium,
                    if have { theme::INK3 } else { theme::ACCENT },
                )
                .aligned(NSTextAlignment::Right),
            );
            let _ = ty;
        }
        y += 26.0;
    }
    y + 16.0
}
