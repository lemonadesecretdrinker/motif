//! The working surfaces a section shows on the Write page: a MoSCoW board,
//! a RACI grid, goal cards and the section's diagram (Simple or ArchiMate).
//! Each paints (or only measures) into the page and records what a click
//! means; changes go through `motif_guide::surface`.

use super::canvas::{self, CanvasState, Decor};
use super::draw::{self, fill_rect, hairline, p, rect, rounded, Style, Weight};
use super::guided::{Hit, Hits, WARN, WARN_TINT};
use super::theme::{self, ns};
use motif_guide::design::Status;
use motif_guide::surface::{Board, BoardCard, GoalCard, Raci, Req, GOAL_FIELDS};
use motif_model::ObjectId;
use motif_render::{Colour, Item, Point, Rect, Scene};
use objc2_app_kit::{
    NSAffineTransformNSAppKitAdditions, NSBezierPath, NSGraphicsContext, NSTextAlignment,
};
use objc2_foundation::{NSAffineTransform, NSPoint, NSRect};
use std::collections::HashMap;

fn st(size: f64, weight: Weight, colour: Colour) -> Style {
    Style::new(size, weight, colour)
}

/// A card outline: solid when confirmed, dashed when proposed, dotted for
/// a placeholder, as chips are.
fn outline(r: NSRect, radius: f64, status: Status, colour: Colour) {
    let path = rounded(r, radius);
    ns(theme::WHITE).setFill();
    path.fill();
    path.setLineWidth(1.0);
    ns(colour).setStroke();
    match status {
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
}

fn pill(text: &str, x: f64, y: f64, ink: Colour, fill: Colour, draw_it: bool) -> NSRect {
    let s = st(11.0, Weight::Medium, ink);
    let w = draw::width_of(text, s) + 14.0;
    let r = rect(x, y, w, 18.0);
    if draw_it {
        ns(fill).setFill();
        rounded(r, 9.0).fill();
        draw::text(text, rect(x + 7.0, y + 2.0, w - 10.0, 15.0), s);
    }
    r
}

// ---------------------------------------------------------------------------
// MoSCoW

const MOSCOW_INK: [Colour; 5] = [
    Colour(0xB4, 0x23, 0x18),
    Colour(0xB4, 0x53, 0x09),
    Colour(0x0A, 0x66, 0xD8),
    Colour(0x6E, 0x6E, 0x73),
    Colour(0x8E, 0x8E, 0x93),
];

fn moscow_title(col: usize, pro: bool) -> &'static str {
    match (col, pro) {
        (0, false) => "Must have",
        (1, false) => "Should have",
        (2, false) => "Could have",
        (3, false) => "Not this time",
        (0, true) => "Must",
        (1, true) => "Should",
        (2, true) => "Could",
        (3, true) => "Won't",
        _ => "Not ranked",
    }
}

/// Paint the MoSCoW board. `drag` is a card being dragged and where the
/// pointer is. Returns the height used.
#[allow(clippy::too_many_arguments)]
pub fn moscow(
    section: &str,
    cols: &[Vec<Req>; 5],
    pro: bool,
    selected: Option<&ObjectId>,
    drag: Option<&(ObjectId, NSPoint)>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let n = if cols[4].is_empty() { 4 } else { 5 };
    let gap = 10.0;
    let cw = (w - gap * (n as f64 - 1.0)) / n as f64;
    let head_h = 24.0;
    let text_st = st(12.0, Weight::Regular, theme::INK).wrapped();
    // Measure each column first so they share a height.
    let card_h = |r: &Req| -> f64 {
        let t = draw::measure(&r.text, cw - 28.0, text_st).height;
        22.0 + t + 30.0
    };
    let body: f64 = (0..n)
        .map(|c| cols[c].iter().map(|r| card_h(r) + 8.0).sum::<f64>())
        .fold(60.0, f64::max);
    let total = head_h + body + 8.0;
    let target = drag.and_then(|(_, at)| {
        (0..n).find(|&c| {
            let cx = x + c as f64 * (cw + gap);
            at.x >= cx && at.x <= cx + cw && at.y >= y && at.y <= y + total
        })
    });
    for (c, reqs) in cols.iter().enumerate().take(n) {
        let cx = x + c as f64 * (cw + gap);
        let lane = rect(cx, y, cw, total);
        hits.push((lane, Hit::MoscowColumn(section.to_string(), c)));
        if draw_it {
            let fill = if target == Some(c) {
                theme::tint(MOSCOW_INK[c], 0.88)
            } else {
                Colour(0xF6, 0xF6, 0xF8)
            };
            ns(fill).setFill();
            rounded(lane, 8.0).fill();
            draw::text(
                &format!("{}  ·  {}", moscow_title(c, pro).to_uppercase(), reqs.len()),
                rect(cx + 10.0, y + 7.0, cw - 20.0, 14.0),
                st(10.5, Weight::Bold, MOSCOW_INK[c]),
            );
        }
        let mut cy = y + head_h;
        for r in reqs {
            let h = card_h(r);
            let card = rect(cx + 6.0, cy, cw - 12.0, h);
            hits.push((card, Hit::ReqCard(r.id.clone(), c)));
            if draw_it {
                let dragged = drag.is_some_and(|(id, _)| *id == r.id);
                let on = selected == Some(&r.id);
                outline(
                    card,
                    6.0,
                    r.status,
                    if on {
                        theme::ACCENT
                    } else if dragged {
                        theme::INK3
                    } else {
                        theme::HAIRLINE
                    },
                );
                draw::text(
                    &r.name,
                    rect(card.origin.x + 8.0, cy + 6.0, cw - 28.0, 15.0),
                    st(12.0, Weight::Bold, theme::INK),
                );
                draw::text(
                    &r.text,
                    rect(card.origin.x + 8.0, cy + 22.0, cw - 28.0, h - 50.0),
                    text_st,
                );
            }
            // How it is checked: Must needs one.
            let (label, ink, fill) = match (&r.verify, c) {
                (Some(v), _) => (format!("✓ {v}"), theme::GOOD, theme::GOOD_TINT),
                (None, 0) => ("How is it checked?".to_string(), WARN, WARN_TINT),
                (None, _) => (
                    "+ How checked".to_string(),
                    theme::INK3,
                    Colour(0xF0, 0xF0, 0xF3),
                ),
            };
            let pr = pill(
                &label,
                card.origin.x + 8.0,
                cy + h - 24.0,
                ink,
                fill,
                draw_it,
            );
            hits.push((pr, Hit::Verify(r.id.clone())));
            cy += h + 8.0;
        }
    }
    if draw_it {
        let hint = if pro {
            "Drag a card to reprioritise. Click the check to change how it is verified."
        } else {
            "Drag a card to another column to change its priority. Click its check to say how you will know it works."
        };
        draw::text(
            hint,
            rect(x, y + total + 6.0, w, 16.0),
            st(11.5, Weight::Regular, theme::INK3),
        );
    }
    total + 26.0
}

// ---------------------------------------------------------------------------
// Boards: SWOT and the roadmap

const SWOT_INK: [Colour; 4] = [
    Colour(0x1E, 0x7F, 0x4F),
    Colour(0xB4, 0x23, 0x18),
    Colour(0x0A, 0x66, 0xD8),
    Colour(0xB4, 0x53, 0x09),
];

fn board_ink(spec: &Board, col: usize) -> Colour {
    if col >= spec.columns.len() {
        return Colour(0x8E, 0x8E, 0x93);
    }
    if spec.columns.len() == 4 {
        SWOT_INK[col]
    } else {
        [
            theme::ACCENT,
            Colour(0x7C, 0x3A, 0xED),
            Colour(0x6E, 0x6E, 0x73),
        ][col % 3]
    }
}

/// Paint a board of cards in columns; a card drags to another column.
/// Returns the height used.
#[allow(clippy::too_many_arguments)]
pub fn board(
    section: &str,
    spec: &Board,
    cols: &[Vec<BoardCard>],
    pro: bool,
    selected: Option<&ObjectId>,
    drag: Option<&(ObjectId, NSPoint)>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let placed = spec.columns.len();
    let n = if cols.get(placed).is_some_and(|c| !c.is_empty()) {
        placed + 1
    } else {
        placed
    };
    let gap = 10.0;
    let cw = (w - gap * (n as f64 - 1.0)) / n as f64;
    let head_h = if pro { 24.0 } else { 40.0 };
    let name_st = st(12.0, Weight::Medium, theme::INK).wrapped();
    let card_h =
        |c: &BoardCard| -> f64 { draw::measure(&c.name, cw - 28.0, name_st).height + 14.0 };
    let body: f64 = (0..n)
        .map(|c| cols[c].iter().map(|k| card_h(k) + 6.0).sum::<f64>())
        .fold(48.0, f64::max);
    let total = head_h + body + 6.0;
    let target = drag.and_then(|(id, at)| {
        if !cols.iter().flatten().any(|k| &k.id == id) {
            return None;
        }
        (0..placed).find(|&c| {
            let cx = x + c as f64 * (cw + gap);
            at.x >= cx && at.x <= cx + cw && at.y >= y && at.y <= y + total
        })
    });
    for (c, cards) in cols.iter().enumerate().take(n) {
        let cx = x + c as f64 * (cw + gap);
        let lane = rect(cx, y, cw, total);
        let ink = board_ink(spec, c);
        if c < placed {
            hits.push((lane, Hit::MoscowColumn(section.to_string(), c)));
        }
        if draw_it {
            let fill = if target == Some(c) {
                theme::tint(ink, 0.88)
            } else {
                Colour(0xF6, 0xF6, 0xF8)
            };
            ns(fill).setFill();
            rounded(lane, 8.0).fill();
            let title = spec.columns.get(c).copied().unwrap_or("Not placed");
            draw::text(
                &format!("{}  ·  {}", title.to_uppercase(), cards.len()),
                rect(cx + 10.0, y + 7.0, cw - 20.0, 14.0),
                st(10.5, Weight::Bold, ink),
            );
            if !pro {
                let plain = spec.plain.get(c).copied().unwrap_or("Drag into a column");
                draw::text(
                    plain,
                    rect(cx + 10.0, y + 22.0, cw - 20.0, 14.0),
                    st(11.0, Weight::Regular, theme::INK3),
                );
            }
        }
        let mut cy = y + head_h;
        for k in cards {
            let h = card_h(k);
            let card = rect(cx + 6.0, cy, cw - 12.0, h);
            hits.push((card, Hit::ReqCard(k.id.clone(), c)));
            if draw_it {
                let dragged = drag.is_some_and(|(id, _)| *id == k.id);
                let on = selected == Some(&k.id);
                outline(
                    card,
                    6.0,
                    k.status,
                    if on {
                        theme::ACCENT
                    } else if dragged {
                        theme::INK3
                    } else {
                        theme::HAIRLINE
                    },
                );
                draw::text(
                    &k.name,
                    rect(card.origin.x + 8.0, cy + 6.0, cw - 28.0, h - 8.0),
                    name_st,
                );
            }
            cy += h + 6.0;
        }
    }
    if draw_it {
        let hint = format!(
            "Drag a card to another column to change its {}.",
            spec.title.to_lowercase()
        );
        draw::text(
            &hint,
            rect(x, y + total + 6.0, w, 16.0),
            st(11.5, Weight::Regular, theme::INK3),
        );
    }
    total + 26.0
}

// ---------------------------------------------------------------------------
// RACI

/// Paint the RACI grid. Returns the height used.
pub fn raci(grid: &Raci, pro: bool, x: f64, y: f64, w: f64, draw_it: bool, hits: &mut Hits) -> f64 {
    let n = grid.roles.len().max(1);
    let first = (w * 0.36).max(160.0);
    let cw = (w - first) / n as f64;
    let head_st = st(11.5, Weight::Semibold, theme::INK2)
        .wrapped()
        .aligned(NSTextAlignment::Center);
    let head_h = grid
        .roles
        .iter()
        .map(|(_, name)| draw::measure(name, cw - 8.0, head_st).height)
        .fold(16.0, f64::max)
        + 12.0;
    if draw_it {
        draw::text(
            if pro { "Activity" } else { "What gets done" },
            rect(x + 8.0, y + head_h - 20.0, first - 16.0, 16.0),
            st(11.5, Weight::Semibold, theme::INK2),
        );
        for (i, (_, name)) in grid.roles.iter().enumerate() {
            let cx = x + first + i as f64 * cw;
            let h = draw::measure(name, cw - 8.0, head_st).height;
            draw::text(
                name,
                rect(cx + 4.0, y + head_h - 6.0 - h, cw - 8.0, h + 2.0),
                head_st,
            );
        }
        hairline(p(x, y + head_h), p(x + w, y + head_h), theme::HAIRLINE);
    }
    let mut cy = y + head_h;
    for row in &grid.rows {
        let rh = if row.problem.is_some() { 46.0 } else { 36.0 };
        if draw_it {
            if row.problem.is_some() {
                fill_rect(rect(x, cy + 1.0, w, rh - 1.0), Colour(0xFF, 0xFA, 0xF0));
            }
            draw::text(
                &row.name,
                rect(x + 8.0, cy + 10.0, first - 16.0, 16.0),
                st(12.5, Weight::Medium, theme::INK),
            );
            if let Some(pb) = &row.problem {
                draw::text(
                    pb,
                    rect(x + 8.0, cy + 26.0, first - 16.0, 14.0),
                    st(11.0, Weight::Semibold, WARN),
                );
            }
        }
        for (i, cell) in row.cells.iter().enumerate() {
            let cx = x + first + i as f64 * cw;
            let d = 24.0;
            let r = rect(cx + (cw - d) / 2.0, cy + (rh - d) / 2.0, d, d);
            hits.push((
                rect(cx, cy, cw, rh),
                Hit::RaciCell(grid.roles[i].0.clone(), row.id.clone()),
            ));
            if !draw_it {
                continue;
            }
            let o = NSBezierPath::bezierPathWithOvalInRect(r);
            match cell.as_deref() {
                Some(l @ ("A" | "R")) => {
                    ns(if l == "A" { theme::ACCENT } else { theme::GOOD }).setFill();
                    o.fill();
                    draw::text(
                        l,
                        rect(r.origin.x, r.origin.y + 4.0, d, 16.0),
                        st(12.0, Weight::Bold, theme::WHITE).aligned(NSTextAlignment::Center),
                    );
                }
                Some(l) => {
                    o.setLineWidth(1.2);
                    ns(theme::INK3).setStroke();
                    o.stroke();
                    draw::text(
                        l,
                        rect(r.origin.x, r.origin.y + 4.0, d, 16.0),
                        st(12.0, Weight::Semibold, theme::INK2).aligned(NSTextAlignment::Center),
                    );
                }
                None => {
                    ns(theme::HAIRLINE).setFill();
                    NSBezierPath::bezierPathWithOvalInRect(rect(
                        r.origin.x + d / 2.0 - 2.0,
                        r.origin.y + d / 2.0 - 2.0,
                        4.0,
                        4.0,
                    ))
                    .fill();
                }
            }
        }
        cy += rh;
        if draw_it {
            hairline(p(x, cy), p(x + w, cy), theme::HAIRLINE);
        }
    }
    if draw_it {
        let key = if pro {
            "R responsible · A accountable · C consulted · I informed. Click a cell to step through them."
        } else {
            "R does it · A answers for it · C is asked · I is told. Click a cell to change it."
        };
        draw::text(
            key,
            rect(x, cy + 8.0, w, 16.0),
            st(11.5, Weight::Regular, theme::INK3),
        );
    }
    cy - y + 30.0
}

// ---------------------------------------------------------------------------
// Goals

/// Paint goal cards, two to a row. Returns the height used.
#[allow(clippy::too_many_arguments)]
pub fn goals(
    cards: &[GoalCard],
    pro: bool,
    selected: Option<&ObjectId>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let gap = 12.0;
    let per = if w > 420.0 { 2 } else { 1 };
    let cw = (w - gap * (per as f64 - 1.0)) / per as f64;
    let ch = 132.0;
    for (i, g) in cards.iter().enumerate() {
        let cx = x + (i % per) as f64 * (cw + gap);
        let cy = y + (i / per) as f64 * (ch + gap);
        let card = rect(cx, cy, cw, ch);
        hits.push((card, Hit::Chip(g.id.clone())));
        if draw_it {
            let on = selected == Some(&g.id);
            outline(
                card,
                8.0,
                g.status,
                if on { theme::ACCENT } else { theme::HAIRLINE },
            );
            draw::text(
                &g.kind.to_uppercase(),
                rect(cx + 12.0, cy + 10.0, cw - 24.0, 13.0),
                st(10.0, Weight::Semibold, theme::INK3),
            );
            draw::text(
                &g.name,
                rect(cx + 12.0, cy + 24.0, cw - 24.0, 18.0),
                st(14.0, Weight::Bold, theme::INK),
            );
        }
        let mut fy = cy + 50.0;
        for (key, label) in GOAL_FIELDS {
            let value = match key {
                k if k == motif_guide::design::MEASURE => &g.measure,
                k if k == motif_guide::design::BASELINE => &g.baseline,
                k if k == motif_guide::design::TARGET => &g.target,
                _ => &g.owner,
            };
            let label = match (label, pro) {
                ("Now", false) => "Today",
                (l, _) => l,
            };
            let row = rect(cx + 6.0, fy - 2.0, cw - 12.0, 20.0);
            hits.push((row, Hit::GoalField(g.id.clone(), key.to_string())));
            if draw_it {
                draw::text(
                    label,
                    rect(cx + 12.0, fy, 70.0, 16.0),
                    st(12.0, Weight::Regular, theme::INK2),
                );
                let (text, s) = match value {
                    Some(v) => (v.clone(), st(12.0, Weight::Medium, theme::INK)),
                    None => ("Add".to_string(), st(12.0, Weight::Semibold, WARN)),
                };
                draw::text(&text, rect(cx + 84.0, fy, cw - 96.0, 16.0), s);
            }
            fy += 19.0;
        }
    }
    let rows = cards.len().div_ceil(per);
    if rows == 0 {
        0.0
    } else {
        rows as f64 * (ch + gap)
    }
}

// ---------------------------------------------------------------------------
// The section's diagram

#[derive(Clone, Debug)]
pub struct Diagram {
    pub scene: Scene,
    pub decor: HashMap<ObjectId, Decor>,
}

const DIAGRAM_MAX_H: f64 = 380.0;

/// Paint the section's diagram, Simple or ArchiMate, with its switch.
/// Returns the height used.
#[allow(clippy::too_many_arguments)]
pub fn diagram(
    d: &Diagram,
    archimate: bool,
    pro: bool,
    section: &str,
    selected: Option<&ObjectId>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    // The switch and the way into Model.
    let mut sx = x;
    for (label, arch) in [("Simple", false), ("ArchiMate", true)] {
        let s = st(
            11.5,
            Weight::Medium,
            if arch == archimate {
                theme::INK
            } else {
                theme::INK2
            },
        );
        let bw = draw::width_of(label, s) + 20.0;
        let r = rect(sx, y, bw, 22.0);
        if draw_it {
            if arch == archimate {
                draw::fill_with_shadow(&rounded(r, 6.0), theme::WHITE, 0.12, 2.0, 1.0);
            } else {
                ns(Colour(0xEB, 0xEB, 0xEF)).setFill();
                rounded(r, 6.0).fill();
            }
            draw::text(
                label,
                rect(sx, y + 3.0, bw, 16.0),
                s.aligned(NSTextAlignment::Center),
            );
        }
        hits.push((r, Hit::DiagramStyle(arch)));
        sx += bw + 4.0;
    }
    let open = "Open in Model";
    let os = st(12.0, Weight::Medium, theme::ACCENT);
    let ow = draw::width_of(open, os) + 4.0;
    let or = rect(x + w - ow, y + 3.0, ow, 16.0);
    if draw_it {
        draw::text(open, or, os);
    }
    hits.push((or, Hit::OpenDiagram(section.to_string())));
    let top = y + 32.0;
    if d.scene.bounds.w <= 0.0 || d.scene.bounds.h <= 0.0 {
        if draw_it {
            draw::text(
                "Nothing drawn yet. Add elements below and they appear here.",
                rect(x, top, w, 16.0),
                st(12.5, Weight::Regular, theme::INK3),
            );
        }
        return 56.0;
    }
    drawing(d, archimate, pro, selected, x, top, w, draw_it, hits) + 32.0 + 8.0
}

/// A view drawn in the published document, with its caption below.
pub fn figure(d: &Diagram, caption: &str, x: f64, y: f64, w: f64, draw_it: bool) -> f64 {
    let b = d.scene.bounds;
    if b.w <= 0.0 || b.h <= 0.0 {
        return 0.0;
    }
    let mut ignore = Hits::new();
    let h = drawing(d, true, true, None, x, y, w, draw_it, &mut ignore);
    if draw_it {
        draw::text(
            caption,
            rect(x, y + h + 6.0, w, 16.0),
            st(12.0, Weight::Regular, theme::INK2).aligned(NSTextAlignment::Center),
        );
    }
    h + 26.0
}

/// The view itself, scaled to fit `w`, in a soft frame at `top`. Returns
/// its height.
#[allow(clippy::too_many_arguments)]
fn drawing(
    d: &Diagram,
    archimate: bool,
    pro: bool,
    selected: Option<&ObjectId>,
    x: f64,
    top: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let b = d.scene.bounds;
    let pad = 16.0;
    let k = ((w - 2.0 * pad) / b.w)
        .min((DIAGRAM_MAX_H - 2.0 * pad) / b.h)
        .min(1.0);
    let h = b.h * k + 2.0 * pad;
    let frame = rect(x, top, w, h);
    let ox = x + (w - b.w * k) / 2.0;
    let oy = top + pad;
    let to_page = |r: &Rect| rect(ox + (r.x - b.x) * k, oy + (r.y - b.y) * k, r.w * k, r.h * k);
    // Elements are clickable either way.
    for item in &d.scene.items {
        if let Item::Box { id, rect: r, .. } = item {
            if let Some(c) = d.decor.get(id).and_then(|dc| dc.concept.clone()) {
                hits.push((to_page(r), Hit::Chip(c)));
            }
        }
    }
    if !draw_it {
        return h;
    }
    let path = rounded(frame, 8.0);
    ns(theme::CANVAS).setFill();
    path.fill();
    NSGraphicsContext::saveGraphicsState_class();
    path.addClip();
    if archimate {
        let shape = selected.and_then(|c| {
            d.decor
                .iter()
                .find(|(_, dc)| dc.concept.as_ref() == Some(c))
                .map(|(id, _)| id.clone())
        });
        let state = CanvasState {
            scene: Some(d.scene.clone()),
            decor: d.decor.clone(),
            selected: shape,
            ..CanvasState::default()
        };
        let t = NSAffineTransform::transform();
        t.translateXBy_yBy(ox, oy);
        t.scaleBy(k);
        t.concat();
        let inner = rect(0.0, 0.0, b.w, b.h);
        let dirty = rect(-pad / k, -pad / k, b.w + 2.0 * pad / k, b.h + 2.0 * pad / k);
        canvas::paint(&state, inner, dirty);
    } else {
        simple(d, pro, selected, k, ox, oy);
    }
    NSGraphicsContext::restoreGraphicsState_class();
    ns(theme::HAIRLINE).setStroke();
    path.setLineWidth(1.0);
    path.stroke();
    h
}

/// The plain drawing: soft boxes with the element's name and what it is in
/// everyday words, and plain arrows.
fn simple(d: &Diagram, pro: bool, selected: Option<&ObjectId>, k: f64, ox: f64, oy: f64) {
    let b = d.scene.bounds;
    let at = |q: Point| p(ox + (q.x - b.x) * k, oy + (q.y - b.y) * k);
    for item in &d.scene.items {
        if let Item::Line { points, .. } = item {
            if points.len() < 2 {
                continue;
            }
            let path = NSBezierPath::bezierPath();
            path.moveToPoint(at(points[0]));
            for q in &points[1..] {
                path.lineToPoint(at(*q));
            }
            path.setLineWidth(1.2);
            ns(theme::INK3).setStroke();
            path.stroke();
            // An open arrowhead at the target.
            let n = points.len();
            let (a, tip) = (at(points[n - 2]), at(points[n - 1]));
            let ang = (tip.y - a.y).atan2(tip.x - a.x);
            let l = 8.0;
            let head = NSBezierPath::bezierPath();
            head.moveToPoint(p(
                tip.x - l * (ang - 0.45).cos(),
                tip.y - l * (ang - 0.45).sin(),
            ));
            head.lineToPoint(tip);
            head.lineToPoint(p(
                tip.x - l * (ang + 0.45).cos(),
                tip.y - l * (ang + 0.45).sin(),
            ));
            head.setLineWidth(1.2);
            head.stroke();
        }
    }
    for item in &d.scene.items {
        let Item::Box {
            id, rect: r, label, ..
        } = item
        else {
            continue;
        };
        let Some(dc) = d.decor.get(id) else { continue };
        let rr = rect(ox + (r.x - b.x) * k, oy + (r.y - b.y) * k, r.w * k, r.h * k);
        let on = dc.concept.is_some() && dc.concept.as_ref() == selected;
        let path = rounded(rr, 10.0);
        ns(theme::tint(dc.swatch.fill, 0.35)).setFill();
        path.fill();
        path.setLineWidth(if on { 2.0 } else { 1.0 });
        ns(if on {
            theme::ACCENT
        } else {
            theme::shade(dc.swatch.border, 0.9)
        })
        .setStroke();
        path.stroke();
        let name = label.as_ref().map(|l| l.text.as_str()).unwrap_or("");
        let words = if pro {
            dc.type_label.clone()
        } else {
            motif_guide::design::plain_word(&dc.icon).to_string()
        };
        let ns_ = st(12.5, Weight::Semibold, theme::INK)
            .wrapped()
            .aligned(NSTextAlignment::Center);
        let nh = draw::measure(name, rr.size.width - 12.0, ns_).height;
        let total = nh + 15.0;
        let ty = rr.origin.y + (rr.size.height - total) / 2.0;
        draw::text(
            name,
            rect(rr.origin.x + 6.0, ty, rr.size.width - 12.0, nh + 2.0),
            ns_,
        );
        draw::text(
            &words,
            rect(rr.origin.x + 4.0, ty + nh + 1.0, rr.size.width - 8.0, 14.0),
            st(10.5, Weight::Regular, theme::INK2).aligned(NSTextAlignment::Center),
        );
    }
}
