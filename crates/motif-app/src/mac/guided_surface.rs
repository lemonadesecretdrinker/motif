//! The working surfaces a section shows on the Write page: a MoSCoW board,
//! a RACI grid, goal cards and the section's diagram (Simple or ArchiMate).
//! Each paints (or only measures) into the page and records what a click
//! means; changes go through `motif_guide::surface`.

use super::canvas::{self, CanvasState, Decor};
use super::draw::{self, fill_rect, hairline, p, rect, rounded, Style, Weight};
use super::guided::{chip, CanvasRow, Chip, Hit, Hits, WARN, WARN_TINT};
use super::pictures;
use super::theme::{self, ns};
use motif_guide::design::Status;
use motif_guide::surface::{Board, BoardCard, CapRow, GoalCard, Plateaus, Raci, Req, GOAL_FIELDS};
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
                let room = if pictures::badge(
                    &r.id,
                    rect(card.origin.x + 6.0, cy + 4.0, 16.0, 16.0),
                    true,
                ) {
                    20.0
                } else {
                    0.0
                };
                draw::text(
                    &r.name,
                    rect(card.origin.x + 8.0 + room, cy + 6.0, cw - 28.0 - room, 15.0),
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
    let titles: Vec<String> = spec.columns.iter().map(|c| c.to_string()).collect();
    let plain: Vec<String> = spec.plain.iter().map(|c| c.to_string()).collect();
    let hint = format!(
        "Drag a card to another column to change its {}.",
        spec.title.to_lowercase()
    );
    lanes(
        section,
        &titles,
        (!pro).then_some(plain.as_slice()),
        &|c| board_ink(spec, c),
        &hint,
        cols,
        selected,
        drag,
        x,
        y,
        w,
        draw_it,
        hits,
    )
}

/// Cards in lanes, a lane per column and one more for cards not placed
/// when there are any. Returns the height used.
#[allow(clippy::too_many_arguments)]
fn lanes(
    section: &str,
    titles: &[String],
    plain: Option<&[String]>,
    ink_of: &dyn Fn(usize) -> Colour,
    hint: &str,
    cols: &[Vec<BoardCard>],
    selected: Option<&ObjectId>,
    drag: Option<&(ObjectId, NSPoint)>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let placed = titles.len();
    let n = if cols.get(placed).is_some_and(|c| !c.is_empty()) {
        placed + 1
    } else {
        placed
    };
    if n == 0 {
        return 0.0;
    }
    let gap = 10.0;
    let cw = (w - gap * (n as f64 - 1.0)) / n as f64;
    let head_h = if plain.is_none() { 24.0 } else { 40.0 };
    let name_st = st(12.0, Weight::Medium, theme::INK).wrapped();
    // Each card shows its element's picture at the left of its name.
    const PIC: f64 = 20.0;
    let room = |c: &BoardCard| {
        if pictures::has_badge(&c.id) {
            PIC + 4.0
        } else {
            0.0
        }
    };
    let card_h = |c: &BoardCard| -> f64 {
        draw::measure(&c.name, cw - 28.0 - room(c), name_st)
            .height
            .max(PIC - 6.0)
            + 14.0
            + if c.hld.is_some() { 12.0 } else { 0.0 }
    };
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
        let ink = ink_of(c);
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
            let title = titles.get(c).map(String::as_str).unwrap_or("Not placed");
            draw::text(
                &format!("{}  ·  {}", title.to_uppercase(), cards.len()),
                rect(cx + 10.0, y + 7.0, cw - 20.0, 14.0),
                st(10.5, Weight::Bold, ink),
            );
            if let Some(plain) = plain {
                let words = plain
                    .get(c)
                    .map(String::as_str)
                    .unwrap_or("Drag into a column");
                draw::text(
                    words,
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
                let room = room(k);
                pictures::badge(&k.id, rect(card.origin.x + 6.0, cy + 4.0, PIC, PIC), true);
                draw::text(
                    &k.name,
                    rect(
                        card.origin.x + 8.0 + room,
                        cy + 6.0,
                        cw - 28.0 - room,
                        h - 8.0,
                    ),
                    name_st,
                );
                // Work that started its own HLD says so.
                if k.hld.is_some() {
                    let tag = "HLD ↗";
                    let ts = st(9.5, Weight::Semibold, theme::ACCENT);
                    let tw = draw::width_of(tag, ts) + 10.0;
                    let tr = rect(
                        card.origin.x + card.size.width - tw - 5.0,
                        cy + h - 18.0,
                        tw,
                        14.0,
                    );
                    ns(theme::tint(theme::ACCENT, 0.88)).setFill();
                    rounded(tr, 7.0).fill();
                    draw::text(
                        tag,
                        rect(tr.origin.x + 5.0, tr.origin.y + 1.0, tw, 12.0),
                        ts,
                    );
                }
            }
            cy += h + 6.0;
        }
    }
    if draw_it {
        draw::text(
            hint,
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
    /// The same view in C4 notation, for the C4 switch.
    pub c4: Option<Scene>,
}

const DIAGRAM_MAX_H: f64 = 380.0;

/// Paint the section's diagram, Simple, ArchiMate or C4, with its switch.
/// Returns the height used.
#[allow(clippy::too_many_arguments)]
pub fn diagram(
    d: &Diagram,
    archimate: bool,
    c4: bool,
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
    let c4 = c4 && d.c4.is_some();
    let choices: &[(&str, Option<bool>)] = if d.c4.is_some() {
        &[
            ("Simple", Some(false)),
            ("ArchiMate", Some(true)),
            ("C4", None),
        ]
    } else {
        &[("Simple", Some(false)), ("ArchiMate", Some(true))]
    };
    for &(label, arch) in choices {
        let on = match arch {
            Some(a) => !c4 && a == archimate,
            None => c4,
        };
        let s = st(
            11.5,
            Weight::Medium,
            if on { theme::INK } else { theme::INK2 },
        );
        let bw = draw::width_of(label, s) + 20.0;
        let r = rect(sx, y, bw, 22.0);
        if draw_it {
            if on {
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
        hits.push((
            r,
            match arch {
                Some(a) => Hit::DiagramStyle(a),
                None => Hit::DiagramC4,
            },
        ));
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
    drawing(d, archimate, c4, pro, selected, x, top, w, draw_it, hits) + 32.0 + 8.0
}

/// A view drawn in the published document, with its caption below.
pub fn figure(d: &Diagram, caption: &str, x: f64, y: f64, w: f64, draw_it: bool) -> f64 {
    let b = d.scene.bounds;
    if b.w <= 0.0 || b.h <= 0.0 {
        return 0.0;
    }
    let mut ignore = Hits::new();
    let h = drawing(d, true, false, true, None, x, y, w, draw_it, &mut ignore);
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
    c4: bool,
    pro: bool,
    selected: Option<&ObjectId>,
    x: f64,
    top: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    // C4 is drawn by the canvas like ArchiMate, from its own scene.
    let scene = match (&d.c4, c4) {
        (Some(s), true) => s,
        _ => &d.scene,
    };
    let archimate = archimate || c4;
    let b = scene.bounds;
    let pad = 16.0;
    // Fit the width, and shrink a tall view to the usual height, but never
    // below a scale where its names stop being readable: a tall view gets a
    // taller frame instead.
    let fit_w = ((w - 2.0 * pad) / b.w).min(1.0);
    let k = fit_w.min(((DIAGRAM_MAX_H - 2.0 * pad) / b.h).max(fit_w.min(0.62)));
    let h = b.h * k + 2.0 * pad;
    let frame = rect(x, top, w, h);
    let ox = x + (w - b.w * k) / 2.0;
    let oy = top + pad;
    let to_page = |r: &Rect| rect(ox + (r.x - b.x) * k, oy + (r.y - b.y) * k, r.w * k, r.h * k);
    // Elements are clickable either way.
    for item in &scene.items {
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
            scene: Some(scene.clone()),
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
        // The largest size at which no word breaks and the name and its
        // type line fit the box.
        let inner = rr.size.width - 12.0;
        let fits = |size: f64| {
            let s = st(size, Weight::Semibold, theme::INK);
            let widest = name
                .split_whitespace()
                .map(|w| draw::width_of(w, s))
                .fold(0.0, f64::max);
            let h = draw::measure(name, inner, s.wrapped()).height + size;
            widest <= inner && h <= rr.size.height - 4.0
        };
        let size = [12.5, 11.5, 10.5, 9.5, 8.5]
            .into_iter()
            .find(|&z| fits(z))
            .unwrap_or(8.0);
        let ns_ = st(size, Weight::Semibold, theme::INK)
            .wrapped()
            .aligned(NSTextAlignment::Center);
        let nh = draw::measure(name, inner, ns_).height;
        let type_size = (size - 2.0).max(8.0);
        let total = nh + type_size + 4.0;
        let ty = rr.origin.y + (rr.size.height - total) / 2.0;
        draw::text(
            name,
            rect(rr.origin.x + 6.0, ty, rr.size.width - 12.0, nh + 2.0),
            ns_,
        );
        draw::text(
            &words,
            rect(
                rr.origin.x + 4.0,
                ty + nh + 1.0,
                rr.size.width - 8.0,
                type_size + 3.5,
            ),
            st(type_size, Weight::Regular, theme::INK2).aligned(NSTextAlignment::Center),
        );
    }
}

// ---------------------------------------------------------------------------
// Value streams

/// Stages as chevrons across, the capabilities each needs stacked below.
#[allow(clippy::too_many_arguments)]
pub fn streams(
    stages: &[(Chip, Vec<Chip>)],
    loose: &[Chip],
    pro: bool,
    selected: Option<&ObjectId>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let n = stages.len();
    let mut h = 0.0;
    if n > 0 {
        let gap = 6.0;
        let cw = (w - gap * (n as f64 - 1.0)) / n as f64;
        let tip = 12.0;
        let name_st = st(12.5, Weight::Semibold, theme::INK).wrapped();
        let head = stages
            .iter()
            .map(|(s, _)| draw::measure(&s.name, cw - tip * 2.0 - 12.0, name_st).height)
            .fold(16.0, f64::max)
            + 18.0;
        let cap_st = st(12.0, Weight::Medium, theme::INK).wrapped();
        let mut tallest: f64 = 0.0;
        for (i, (stage, caps)) in stages.iter().enumerate() {
            let cx = x + i as f64 * (cw + gap);
            let r = rect(cx, y, cw, head);
            hits.push((r, Hit::Chip(stage.id.clone())));
            if draw_it {
                let path = NSBezierPath::bezierPath();
                let notch = if i == 0 { 0.0 } else { tip };
                path.moveToPoint(p(cx, y));
                path.lineToPoint(p(cx + cw - tip, y));
                path.lineToPoint(p(cx + cw, y + head / 2.0));
                path.lineToPoint(p(cx + cw - tip, y + head));
                path.lineToPoint(p(cx, y + head));
                path.lineToPoint(p(cx + notch, y + head / 2.0));
                path.closePath();
                let sw = stage.layer.swatch();
                ns(sw.fill).setFill();
                path.fill();
                let on = selected == Some(&stage.id);
                ns(if on { theme::ACCENT } else { sw.border }).setStroke();
                path.setLineWidth(if on { 2.0 } else { 1.0 });
                path.stroke();
                draw::text(
                    &stage.name,
                    rect(
                        cx + notch + 8.0,
                        y + 9.0,
                        cw - tip * 2.0 - 12.0,
                        head - 12.0,
                    ),
                    name_st,
                );
            }
            let mut cy = y + head + 8.0;
            for c in caps {
                let room = if pictures::has_badge(&c.id) {
                    19.0
                } else {
                    0.0
                };
                let ch = draw::measure(&c.name, cw - 16.0 - room, cap_st)
                    .height
                    .max(14.0)
                    + 12.0;
                let r = rect(cx, cy, cw - tip * 0.5, ch);
                hits.push((r, Hit::Chip(c.id.clone())));
                if draw_it {
                    let sw = c.layer.swatch();
                    let path = rounded(r, 5.0);
                    ns(sw.fill).setFill();
                    path.fill();
                    let on = selected == Some(&c.id);
                    ns(if on { theme::ACCENT } else { sw.border }).setStroke();
                    path.setLineWidth(if on { 2.0 } else { 1.0 });
                    if c.status == Status::Proposed {
                        let dash = [4.0, 3.0];
                        unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.0) };
                    }
                    path.stroke();
                    let room = if pictures::badge(&c.id, rect(cx + 5.0, cy + 4.0, 16.0, 16.0), true)
                    {
                        19.0
                    } else {
                        0.0
                    };
                    draw::text(
                        &c.name,
                        rect(cx + 7.0 + room, cy + 5.0, cw - 16.0 - room, ch - 6.0),
                        cap_st,
                    );
                }
                cy += ch + 5.0;
            }
            if caps.is_empty() && draw_it {
                draw::text(
                    if pro {
                        "No capability serves it"
                    } else {
                        "Nothing needed yet"
                    },
                    rect(cx + 4.0, cy, cw - 8.0, 16.0),
                    st(11.5, Weight::Regular, WARN),
                );
                cy += 20.0;
            }
            tallest = tallest.max(cy - y);
        }
        h = tallest + 4.0;
    }
    if !loose.is_empty() {
        let label = if pro {
            "Capabilities serving no stage"
        } else {
            "Abilities no stage needs yet"
        };
        if draw_it {
            draw::text(
                label,
                rect(x, y + h + 4.0, w, 15.0),
                st(11.5, Weight::Semibold, theme::INK2),
            );
        }
        h += 22.0;
        h += chip_rows(loose, pro, selected, x, y + h, w, draw_it, hits);
    }
    if draw_it {
        draw::text(
            if pro {
                "Relate a capability to a stage with Relate to… to show it under the stage."
            } else {
                "Select an ability, then Relate to… a stage to put it under that stage."
            },
            rect(x, y + h + 6.0, w, 16.0),
            st(11.5, Weight::Regular, theme::INK3),
        );
    }
    h + 26.0
}

/// Chips wrapping in rows. Returns the height used.
#[allow(clippy::too_many_arguments)]
fn chip_rows(
    chips: &[Chip],
    pro: bool,
    selected: Option<&ObjectId>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    if chips.is_empty() {
        return 0.0;
    }
    let size = 12.5;
    let lh = st(size, Weight::Medium, theme::INK).line_height() + 2.0;
    let (mut cx, mut cy) = (x, y);
    for c in chips {
        let cw = chip(&c.name, c, pro, p(0.0, 0.0), size, false);
        if cx > x && cx + cw > x + w {
            cx = x;
            cy += lh + 5.0;
        }
        chip(&c.name, c, pro, p(cx, cy), size, draw_it);
        if draw_it && selected == Some(&c.id) {
            let ring = rounded(rect(cx - 2.0, cy - 2.0, cw + 4.0, lh + 4.0), 6.0);
            ns(theme::ACCENT).setStroke();
            ring.setLineWidth(1.5);
            ring.stroke();
        }
        hits.push((rect(cx, cy, cw, lh), Hit::Chip(c.id.clone())));
        cx += cw + 5.0;
    }
    cy - y + lh
}

// ---------------------------------------------------------------------------
// Capability heat map

const HEAT: [Colour; 5] = [
    Colour(0xE5, 0x48, 0x4D),
    Colour(0xF7, 0x6B, 0x15),
    Colour(0xF5, 0xB7, 0x2D),
    Colour(0x8B, 0xC3, 0x4A),
    Colour(0x30, 0xA4, 0x6C),
];

/// Capabilities down, five steps today and target across, and the gap.
#[allow(clippy::too_many_arguments)]
pub fn heatmap(
    rows: &[CapRow],
    pro: bool,
    selected: Option<&ObjectId>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let step = 16.0;
    let scale = step * 5.0 + 4.0 * 3.0;
    let name_w = (w * 0.3).max(150.0);
    let today_x = x + name_w + 8.0;
    let target_x = today_x + scale + 22.0;
    let gap_x = target_x + scale + 22.0;
    let gap_w = x + w - gap_x;
    let head = st(11.0, Weight::Semibold, theme::INK2);
    if draw_it {
        draw::text(
            if pro { "Capability" } else { "Ability" },
            rect(x, y, name_w, 14.0),
            head,
        );
        draw::text("Today", rect(today_x, y, scale, 14.0), head);
        draw::text(
            if pro { "Target" } else { "Must be" },
            rect(target_x, y, scale, 14.0),
            head,
        );
        draw::text(
            if pro {
                "Gap and what closes it"
            } else {
                "Gap, and the work that closes it"
            },
            rect(gap_x, y, gap_w, 14.0),
            head,
        );
    }
    let mut cy = y + 22.0;
    let name_st = st(12.5, Weight::Medium, theme::INK).wrapped();
    let gap_st = st(11.5, Weight::Regular, theme::INK2).wrapped();
    for r in rows {
        let gap_text = match r.gap() {
            0 if r.today.is_some() && r.target.is_some() => "No gap".to_string(),
            0 => "Score it to see the gap".to_string(),
            n if !r.closed_by.is_empty() => format!("+{n}  ·  {}", r.closed_by.join(", ")),
            n => match &r.accepted {
                Some(why) => format!("+{n}  ·  accepted: {why}"),
                None => format!("+{n}  ·  nothing closes it yet"),
            },
        };
        let room = if pictures::has_badge(&r.id) {
            22.0
        } else {
            0.0
        };
        let rh = draw::measure(&r.name, name_w - 4.0 - room, name_st)
            .height
            .max(draw::measure(&gap_text, gap_w, gap_st).height)
            .max(step)
            + 12.0;
        if draw_it {
            hairline(p(x, cy - 4.0), p(x + w, cy - 4.0), theme::HAIRLINE);
            if selected == Some(&r.id) {
                ns(theme::tint(theme::ACCENT, 0.92)).setFill();
                rounded(rect(x - 4.0, cy - 3.0, w + 8.0, rh - 2.0), 4.0).fill();
            }
            let room = if pictures::badge(&r.id, rect(x, cy, 18.0, 18.0), true) {
                22.0
            } else {
                0.0
            };
            draw::text(
                &r.name,
                rect(x + room, cy + 1.0, name_w - 4.0 - room, rh),
                name_st,
            );
        }
        hits.push((rect(x, cy - 3.0, name_w, rh - 2.0), Hit::Chip(r.id.clone())));
        for (target, sx, level) in [(false, today_x, r.today), (true, target_x, r.target)] {
            for i in 0..5u8 {
                let bx = sx + i as f64 * (step + 3.0);
                let b = rect(bx, cy + 1.0, step, step);
                let lit = level.is_some_and(|l| i < l);
                hits.push((b, Hit::Level(r.id.clone(), target, i + 1)));
                if draw_it {
                    let path = rounded(b, 3.0);
                    if lit {
                        let c = HEAT[level.unwrap_or(1) as usize - 1];
                        ns(if target { theme::tint(c, 0.35) } else { c }).setFill();
                        path.fill();
                    } else {
                        ns(Colour(0xEE, 0xEE, 0xF1)).setFill();
                        path.fill();
                    }
                    if target && lit {
                        ns(HEAT[level.unwrap_or(1) as usize - 1]).setStroke();
                        path.setLineWidth(1.0);
                        path.stroke();
                    }
                }
            }
        }
        if draw_it {
            let ink = if r.open() {
                WARN
            } else if r.gap() > 0 {
                theme::INK
            } else {
                theme::INK3
            };
            draw::text(
                &gap_text,
                rect(gap_x, cy + 1.0, gap_w, rh),
                Style {
                    colour: ink,
                    ..gap_st
                },
            );
        }
        cy += rh;
    }
    if draw_it {
        hairline(p(x, cy - 4.0), p(x + w, cy - 4.0), theme::HAIRLINE);
        draw::text(
            "Click a square to set the level. Pale squares are the target.",
            rect(x, cy + 4.0, w, 16.0),
            st(11.5, Weight::Regular, theme::INK3),
        );
    }
    cy - y + 26.0
}

// ---------------------------------------------------------------------------
// Operating model canvas

/// Each part of how we work: today and target, as chips.
#[allow(clippy::too_many_arguments)]
pub fn canvas(
    rows: &[CanvasRow],
    pro: bool,
    selected: Option<&ObjectId>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    let part_w = (w * 0.22).max(130.0);
    let today_w = (w - part_w) * 0.36;
    let tx = x + part_w + 10.0;
    let gx = tx + today_w + 10.0;
    let target_w = x + w - gx;
    let head = st(11.0, Weight::Semibold, theme::INK2);
    if draw_it {
        draw::text(
            if pro {
                "Dimension"
            } else {
                "Part of how we work"
            },
            rect(x, y, part_w, 14.0),
            head,
        );
        draw::text("Today", rect(tx, y, today_w, 14.0), head);
        draw::text("Target", rect(gx, y, target_w, 14.0), head);
    }
    let mut cy = y + 24.0;
    let name_st = st(12.5, Weight::Semibold, theme::INK).wrapped();
    let plain_st = st(11.0, Weight::Regular, theme::INK3).wrapped();
    let note_st = st(12.0, Weight::Regular, theme::INK2).wrapped();
    for r in rows {
        let mut scratch = Hits::new();
        let nh = draw::measure(r.name, part_w - 4.0, name_st).height
            + if pro {
                0.0
            } else {
                draw::measure(r.plain, part_w - 4.0, plain_st).height + 2.0
            };
        let note_h = r
            .note
            .as_ref()
            .map(|n| draw::measure(n, today_w, note_st).height + 4.0)
            .unwrap_or(0.0);
        let th = note_h + chip_rows(&r.today, pro, None, 0.0, 0.0, today_w, false, &mut scratch);
        let gh = chip_rows(
            &r.target,
            pro,
            None,
            0.0,
            0.0,
            target_w,
            false,
            &mut scratch,
        );
        let empty_h = 16.0;
        let rh = nh.max(th.max(empty_h)).max(gh.max(empty_h)) + 16.0;
        if draw_it {
            hairline(p(x, cy - 6.0), p(x + w, cy - 6.0), theme::HAIRLINE);
            draw::text(r.name, rect(x, cy, part_w - 4.0, nh + 2.0), name_st);
            if !pro {
                let ph = draw::measure(r.name, part_w - 4.0, name_st).height;
                draw::text(r.plain, rect(x, cy + ph + 2.0, part_w - 4.0, nh), plain_st);
            }
            if let Some(n) = &r.note {
                draw::text(n, rect(tx, cy, today_w, note_h), note_st);
            }
            if r.today.is_empty() && r.note.is_none() {
                draw::text(
                    "Not described",
                    rect(tx, cy, today_w, 16.0),
                    st(12.0, Weight::Regular, theme::INK3),
                );
            }
            if r.target.is_empty() {
                draw::text(
                    "Not designed yet",
                    rect(gx, cy, target_w, 16.0),
                    st(12.0, Weight::Medium, WARN),
                );
            }
        }
        chip_rows(
            &r.today,
            pro,
            selected,
            tx,
            cy + note_h,
            today_w,
            draw_it,
            hits,
        );
        chip_rows(&r.target, pro, selected, gx, cy, target_w, draw_it, hits);
        cy += rh;
    }
    if draw_it {
        hairline(p(x, cy - 6.0), p(x + w, cy - 6.0), theme::HAIRLINE);
    }
    cy - y + 4.0
}

// ---------------------------------------------------------------------------
// Transition roadmap

/// Plateaus as lanes, each holding the work that realises it.
#[allow(clippy::too_many_arguments)]
pub fn plateaus(
    section: &str,
    road: &Plateaus,
    pro: bool,
    selected: Option<&ObjectId>,
    drag: Option<&(ObjectId, NSPoint)>,
    x: f64,
    y: f64,
    w: f64,
    draw_it: bool,
    hits: &mut Hits,
) -> f64 {
    if road.plateaus.is_empty() {
        if draw_it {
            draw::text(
                "No plateaus yet. Add one for today, one for the target, and any steps between.",
                rect(x, y, w, 16.0),
                st(12.5, Weight::Regular, theme::INK3),
            );
        }
        return 24.0;
    }
    let titles: Vec<String> = road.plateaus.iter().map(|p| p.name.clone()).collect();
    let n = titles.len();
    let ink = move |c: usize| {
        if c >= n {
            Colour(0x8E, 0x8E, 0x93)
        } else if c + 1 == n {
            theme::GOOD
        } else if c == 0 {
            Colour(0x6E, 0x6E, 0x73)
        } else {
            theme::ACCENT
        }
    };
    // The plateau names are lanes; clicking one selects the plateau.
    let gap = 10.0;
    let lanes_n = if road.work.get(n).is_some_and(|c| !c.is_empty()) {
        n + 1
    } else {
        n
    };
    let cw = (w - gap * (lanes_n as f64 - 1.0)) / lanes_n as f64;
    let h = lanes(
        section,
        &titles,
        None,
        &ink,
        if pro {
            "Drag a work package to the plateau it realises."
        } else {
            "Drag each piece of work to the step it gets us to."
        },
        &road.work,
        selected,
        drag,
        x,
        y,
        w,
        draw_it,
        hits,
    );
    for (c, p) in road.plateaus.iter().enumerate() {
        hits.push((
            rect(x + c as f64 * (cw + gap), y, cw, 22.0),
            Hit::Chip(p.id.clone()),
        ));
    }
    h
}
