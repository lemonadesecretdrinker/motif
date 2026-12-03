//! The sidebar, inspector, status bar and zoom control, drawn by hand so
//! they match the mockups.

use super::draw::{self, fill_rect, hairline, p, rect, rounded, Style, Weight};
use super::theme::{self, ns, Layer, Swatch};
use objc2_app_kit::NSTextAlignment;
use objc2_foundation::{NSPoint, NSRect};

const SIDE_PAD: f64 = 16.0;

fn section(title: &str, x: f64, y: f64, w: f64, draw_it: bool) {
    if draw_it {
        draw::text(
            &title.to_uppercase(),
            rect(x, y, w, 14.0),
            Style::new(10.5, Weight::Semibold, theme::INK3),
        );
    }
}

// ---------------------------------------------------------------------------
// Sidebar

#[derive(Default)]
pub struct SidebarState {
    pub model: String,
    /// (name, notation) of each view.
    pub views: Vec<(String, String)>,
    pub selected: Option<usize>,
    pub layers: Vec<(Layer, usize)>,
    pub relationships: usize,
    /// (label, value) rows about where the model lives.
    pub repository: Vec<(String, String)>,
    /// Vertical extent of each view row, filled in when painted.
    pub rows: Vec<(f64, f64)>,
}

const ROW: f64 = 28.0;

/// Paint the sidebar (or only measure it, with `draw_it` false). Returns
/// the height used.
pub fn sidebar(state: &mut SidebarState, bounds: NSRect, draw_it: bool) -> f64 {
    let w = bounds.size.width;
    if draw_it {
        fill_rect(bounds, theme::SIDEBAR);
        hairline(
            p(w - 0.5, bounds.origin.y),
            p(w - 0.5, bounds.origin.y + bounds.size.height),
            theme::HAIRLINE,
        );
    }
    let inner = w - 2.0 * SIDE_PAD;
    let mut y = 14.0;
    if !state.model.is_empty() {
        if draw_it {
            draw::text(
                &state.model,
                rect(SIDE_PAD, y, inner, 20.0),
                Style::new(14.0, Weight::Bold, theme::INK),
            );
        }
        y += 30.0;
    }

    section("Views", SIDE_PAD, y, inner, draw_it);
    y += 20.0;
    state.rows.clear();
    for (i, (name, notation)) in state.views.iter().enumerate() {
        let top = y;
        if draw_it {
            if state.selected == Some(i) {
                ns(theme::ROW_SELECTED).setFill();
                rounded(rect(8.0, top, w - 16.0, ROW - 2.0), 6.0).fill();
            }
            let selected = state.selected == Some(i);
            let ink = if selected { theme::ACCENT } else { theme::INK2 };
            draw::icon(&notation_icon(notation), p(16.0, top + 5.0), 1.0, ink);
            // Only flag views in another notation; most are ArchiMate.
            let tag = if notation == "ArchiMate" {
                ""
            } else {
                notation.as_str()
            };
            let tag_st = Style::new(10.5, Weight::Regular, theme::INK3);
            let tag_w = if tag.is_empty() {
                0.0
            } else {
                draw::width_of(tag, tag_st) + 8.0
            };
            let name = if name.is_empty() {
                "(unnamed view)"
            } else {
                name
            };
            draw::text(
                name,
                rect(40.0, top + 6.0, w - 40.0 - tag_w - 14.0, 18.0),
                Style::new(
                    12.5,
                    if selected {
                        Weight::Medium
                    } else {
                        Weight::Regular
                    },
                    theme::INK,
                ),
            );
            if !tag.is_empty() {
                draw::text(tag, rect(w - 10.0 - tag_w, top + 7.5, tag_w, 14.0), tag_st);
            }
        }
        state.rows.push((top, top + ROW));
        y += ROW;
    }
    if state.views.is_empty() {
        if draw_it {
            draw::text(
                "No views",
                rect(SIDE_PAD, y + 4.0, inner, 18.0),
                Style::new(12.5, Weight::Regular, theme::INK3),
            );
        }
        y += ROW;
    }

    if !state.layers.is_empty() {
        y += 16.0;
        section("Model", SIDE_PAD, y, inner, draw_it);
        y += 20.0;
        let rows: Vec<(String, Swatch, usize)> = state
            .layers
            .iter()
            .map(|(l, n)| (l.name().to_string(), l.swatch(), *n))
            .chain(std::iter::once((
                "Relationships".to_string(),
                Swatch {
                    fill: theme::WHITE,
                    border: theme::INK3,
                    ink: theme::INK2,
                    text: theme::INK,
                },
                state.relationships,
            )))
            .collect();
        for (name, swatch, count) in rows {
            if draw_it {
                let chip = rounded(rect(SIDE_PAD + 2.0, y + 8.0, 11.0, 11.0), 3.0);
                ns(swatch.fill).setFill();
                chip.fill();
                ns(swatch.border).setStroke();
                chip.setLineWidth(1.0);
                chip.stroke();
                draw::text(
                    &name,
                    rect(40.0, y + 5.0, w - 100.0, 18.0),
                    Style::new(12.5, Weight::Regular, theme::INK),
                );
                draw::text(
                    &count.to_string(),
                    rect(w - 70.0, y + 6.0, 52.0, 16.0),
                    Style::new(11.5, Weight::Regular, theme::INK3).aligned(NSTextAlignment::Right),
                );
            }
            y += 26.0;
        }
    }

    if !state.repository.is_empty() {
        y += 16.0;
        section("Repository", SIDE_PAD, y, inner, draw_it);
        y += 22.0;
        for (label, value) in &state.repository {
            if draw_it {
                draw::text(
                    label,
                    rect(SIDE_PAD, y, 64.0, 16.0),
                    Style::new(11.5, Weight::Regular, theme::INK3),
                );
                draw::text(
                    value,
                    rect(SIDE_PAD + 64.0, y, inner - 64.0, 16.0),
                    Style::new(12.0, Weight::Regular, theme::INK),
                );
            }
            y += 22.0;
        }
    }
    y + 16.0
}

fn notation_icon(notation: &str) -> String {
    match notation {
        "Sketch" => "SketchModel",
        "Canvas" => "CanvasModel",
        _ => "View",
    }
    .to_string()
}

/// Which view row a click landed on.
pub fn sidebar_row(state: &SidebarState, at: NSPoint) -> Option<usize> {
    state
        .rows
        .iter()
        .position(|(top, bottom)| at.y >= *top && at.y < *bottom)
}

// ---------------------------------------------------------------------------
// Inspector

pub enum Block {
    Header {
        icon: String,
        swatch: Swatch,
        title: String,
        subtitle: String,
    },
    Badge(String),
    Section(String),
    Para(String),
    Field(String, String),
    Link {
        outgoing: bool,
        kind: String,
        name: String,
    },
    Item(String),
    Muted(String),
    /// A clickable button; `key` says what it does.
    Button {
        label: String,
        key: String,
        primary: bool,
    },
    /// Two buttons side by side.
    Buttons(Vec<(String, String)>),
    /// A clickable list row with a note on the right.
    Row {
        label: String,
        note: String,
        key: String,
    },
}

/// Where the inspector's clickable blocks landed, and their keys.
pub type Hits = Vec<(NSRect, String)>;

pub fn hit(hits: &Hits, at: NSPoint) -> Option<String> {
    hits.iter()
        .find(|(r, _)| {
            at.x >= r.origin.x
                && at.x <= r.origin.x + r.size.width
                && at.y >= r.origin.y
                && at.y <= r.origin.y + r.size.height
        })
        .map(|(_, k)| k.clone())
}

fn button(label: &str, r: NSRect, primary: bool, draw_it: bool) {
    if !draw_it {
        return;
    }
    let path = rounded(r, 7.0);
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
    let st = Style::new(
        12.0,
        Weight::Medium,
        if primary { theme::WHITE } else { theme::INK },
    )
    .aligned(NSTextAlignment::Center);
    draw::text(
        label,
        rect(
            r.origin.x + 6.0,
            r.origin.y + 6.0,
            r.size.width - 12.0,
            16.0,
        ),
        st,
    );
}

const INSPECTOR_PAD: f64 = 18.0;

/// Paint the inspector (or only measure it). Returns the height used.
pub fn inspector(blocks: &[Block], bounds: NSRect, draw_it: bool, hits: &mut Hits) -> f64 {
    hits.clear();
    let w = bounds.size.width;
    if draw_it {
        fill_rect(bounds, theme::INSPECTOR);
        hairline(
            p(0.5, bounds.origin.y),
            p(0.5, bounds.origin.y + bounds.size.height),
            theme::HAIRLINE,
        );
    }
    let x = INSPECTOR_PAD;
    let inner = w - 2.0 * INSPECTOR_PAD;
    let mut y = 18.0;
    for b in blocks {
        match b {
            Block::Header {
                icon,
                swatch,
                title,
                subtitle,
            } => {
                let tile = 40.0;
                let tx = x + tile + 12.0;
                let tw = inner - tile - 12.0;
                let title_st = Style::new(15.0, Weight::Semibold, theme::INK).wrapped();
                let th = draw::measure(title, tw, title_st).height.min(60.0);
                let sub_st = Style::new(12.0, Weight::Regular, theme::INK2).wrapped();
                let sh = draw::measure(subtitle, tw, sub_st).height;
                if draw_it {
                    draw::icon_tile(icon, rect(x, y, tile, tile), *swatch);
                    draw::text(title, rect(tx, y + 1.0, tw, th), title_st);
                    draw::text(subtitle, rect(tx, y + 3.0 + th, tw, sh), sub_st);
                }
                y += (th + sh + 4.0).max(tile) + 12.0;
            }
            Block::Badge(text) => {
                let st = Style::new(11.0, Weight::Semibold, theme::GOOD);
                let bw = draw::width_of(text, st) + 16.0;
                if draw_it {
                    ns(theme::GOOD_TINT).setFill();
                    rounded(rect(x, y, bw, 20.0), 10.0).fill();
                    draw::text(text, rect(x + 8.0, y + 3.0, bw - 16.0, 14.0), st);
                }
                y += 30.0;
            }
            Block::Section(title) => {
                y += 10.0;
                if draw_it {
                    hairline(p(x, y - 4.5), p(x + inner, y - 4.5), theme::HAIRLINE);
                }
                y += 6.0;
                section(title, x, y, inner, draw_it);
                y += 22.0;
            }
            Block::Para(text) => {
                let st = Style::new(12.5, Weight::Regular, theme::INK).wrapped();
                let h = draw::measure(text, inner, st).height;
                if draw_it {
                    draw::text(text, rect(x, y, inner, h), st);
                }
                y += h + 8.0;
            }
            Block::Field(key, value) => {
                let kw = (inner * 0.38).floor();
                let vst = Style::new(12.5, Weight::Regular, theme::INK).wrapped();
                let h = draw::measure(value, inner - kw - 8.0, vst).height.max(17.0);
                if draw_it {
                    draw::text(
                        key,
                        rect(x, y + 0.5, kw, 16.0),
                        Style::new(12.0, Weight::Regular, theme::INK2),
                    );
                    draw::text(value, rect(x + kw + 8.0, y, inner - kw - 8.0, h), vst);
                }
                y += h + 7.0;
            }
            Block::Link {
                outgoing,
                kind,
                name,
            } => {
                if draw_it {
                    draw::text(
                        if *outgoing { "→" } else { "←" },
                        rect(x, y, 14.0, 16.0),
                        Style::new(12.5, Weight::Regular, theme::INK3),
                    );
                    draw::text(
                        kind,
                        rect(x + 18.0, y + 1.0, 96.0, 16.0),
                        Style::new(11.5, Weight::Regular, theme::INK2),
                    );
                    draw::text(
                        name,
                        rect(x + 118.0, y, inner - 118.0, 17.0),
                        Style::new(12.5, Weight::Regular, theme::INK),
                    );
                }
                y += 23.0;
            }
            Block::Item(text) => {
                if draw_it {
                    draw::icon("View", p(x, y + 1.0), 0.85, theme::INK3);
                    draw::text(
                        text,
                        rect(x + 20.0, y, inner - 20.0, 17.0),
                        Style::new(12.5, Weight::Regular, theme::INK),
                    );
                }
                y += 23.0;
            }
            Block::Muted(text) => {
                let st = Style::new(12.0, Weight::Regular, theme::INK3).wrapped();
                let h = draw::measure(text, inner, st).height;
                if draw_it {
                    draw::text(text, rect(x, y, inner, h), st);
                }
                y += h + 8.0;
            }
            Block::Button {
                label,
                key,
                primary,
            } => {
                let r = rect(x, y, inner, 28.0);
                button(label, r, *primary, draw_it);
                hits.push((r, key.clone()));
                y += 36.0;
            }
            Block::Buttons(pair) => {
                let n = pair.len().max(1) as f64;
                let bw = (inner - 8.0 * (n - 1.0)) / n;
                for (i, (label, key)) in pair.iter().enumerate() {
                    let r = rect(x + i as f64 * (bw + 8.0), y, bw, 28.0);
                    button(label, r, false, draw_it);
                    hits.push((r, key.clone()));
                }
                y += 36.0;
            }
            Block::Row { label, note, key } => {
                let r = rect(x - 6.0, y - 3.0, inner + 12.0, 23.0);
                if draw_it {
                    let nst = Style::new(11.5, Weight::Regular, theme::INK3);
                    let nw = draw::width_of(note, nst);
                    draw::text(
                        label,
                        rect(x, y, inner - nw - 10.0, 17.0),
                        Style::new(12.5, Weight::Regular, theme::ACCENT),
                    );
                    draw::text(note, rect(x + inner - nw, y + 1.0, nw + 1.0, 16.0), nst);
                }
                hits.push((r, key.clone()));
                y += 23.0;
            }
        }
    }
    y + 18.0
}

// ---------------------------------------------------------------------------
// Status bar

#[derive(Default)]
pub struct StatusState {
    pub left: String,
    /// What is selected, if anything.
    pub selection: Option<String>,
    /// Shown on the zoom control, not the status bar.
    pub zoom: f64,
    pub valid: Option<bool>,
    /// What to do next (e.g. "Click on the view to place..."), shown
    /// instead of the view summary.
    pub hint: Option<String>,
}

pub fn status(state: &StatusState, bounds: NSRect) {
    let w = bounds.size.width;
    fill_rect(bounds, theme::WINDOW);
    hairline(p(0.0, 0.5), p(w, 0.5), theme::HAIRLINE);
    let st = Style::new(11.5, Weight::Regular, theme::INK2);
    let left = match (&state.hint, &state.selection) {
        (Some(hint), _) => hint.clone(),
        (None, Some(sel)) => format!("{}   ·   Selected: {sel}", state.left),
        (None, None) => state.left.clone(),
    };
    draw::text(&left, rect(14.0, 5.0, w * 0.7, 16.0), st);
    // The zoom control sits at the right end.
    let mut right = w - ZOOM_W - 26.0;
    if let Some(valid) = state.valid {
        let (text, colour) = if valid {
            ("All rules pass", theme::GOOD)
        } else {
            ("Rule violations", Colour(0xB4, 0x23, 0x18))
        };
        let tst = Style::new(11.5, Weight::Medium, colour);
        let tw = draw::width_of(text, tst);
        draw::text(text, rect(right - tw, 5.0, tw + 2.0, 16.0), tst);
        right -= tw + 6.0;
        ns(colour).setFill();
        objc2_app_kit::NSBezierPath::bezierPathWithOvalInRect(rect(right - 7.0, 9.0, 7.0, 7.0))
            .fill();
    }
}

use motif_render::Colour;

// ---------------------------------------------------------------------------
// Zoom control in the status bar: − 100% + Fit.

pub const ZOOM_W: f64 = 150.0;
pub const ZOOM_H: f64 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomAction {
    Out,
    Actual,
    In,
    Fit,
    /// Fit the width only (used when a view opens).
    FitWidth,
}

const ZOOM_PARTS: [(ZoomAction, f64); 4] = [
    (ZoomAction::Out, 30.0),
    (ZoomAction::Actual, 52.0),
    (ZoomAction::In, 30.0),
    (ZoomAction::Fit, 36.0),
];

pub fn zoom_control(zoom: f64, bounds: NSRect) {
    let body = rounded(
        rect(0.5, 0.5, bounds.size.width - 1.0, bounds.size.height - 1.0),
        6.0,
    );
    ns(theme::WHITE).setFill();
    body.fill();
    ns(theme::HAIRLINE).setStroke();
    body.setLineWidth(1.0);
    body.stroke();
    let mut x = 1.0;
    for (i, (action, w)) in ZOOM_PARTS.iter().enumerate() {
        let label = match action {
            ZoomAction::Out => "−".to_string(),
            ZoomAction::Actual => format!("{:.0}%", zoom * 100.0),
            ZoomAction::In => "+".to_string(),
            ZoomAction::Fit | ZoomAction::FitWidth => "Fit".to_string(),
        };
        let size = if matches!(action, ZoomAction::Out | ZoomAction::In) {
            14.0
        } else {
            11.5
        };
        let st = Style::new(size, Weight::Medium, theme::INK).aligned(NSTextAlignment::Center);
        let h = st.line_height();
        draw::text(&label, rect(x, (bounds.size.height - h) / 2.0, *w, h), st);
        x += w;
        if i + 1 < ZOOM_PARTS.len() {
            hairline(
                p(x - 0.5, 5.0),
                p(x - 0.5, bounds.size.height - 5.0),
                theme::HAIRLINE,
            );
        }
    }
}

pub fn zoom_hit(at: NSPoint) -> Option<ZoomAction> {
    let mut x = 1.0;
    for (action, w) in ZOOM_PARTS {
        if at.x >= x && at.x < x + w {
            return Some(action);
        }
        x += w;
    }
    None
}
