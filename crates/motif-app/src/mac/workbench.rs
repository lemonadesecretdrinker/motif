//! The rest of the Model workspace: Tab to hide the panels, the options
//! bar (align and spread, Select similar), hopping between the views an
//! element appears in, the overlays, and the Library.

use super::canvas::{Hop, HopCard, Kind, Mark, HOP_GLOW};
use super::draw::{self, rect};
use super::panels::Block;
use super::theme::{self, Layer};
use super::workspace::{self, OptKey};
use super::{actor, display_name, Delegate, Document, INSPECTOR_W, STATUS_H};
use motif_edit::view::{self as edit_view, Align, Point as ViewPoint};
use motif_model::security::Actor;
use motif_model::{Model, ObjectId};
use motif_render::{Item, Scene};
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, DefinedClass};
use objc2_foundation::{NSPoint, NSRect};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// How long a hop between views takes, in seconds.
const HOP_TIME: f64 = 0.7;
/// How long the card stays after a hop, in hop lengths.
const CARD_HOLD: f64 = 6.0;

/// What a relationship says, read from source to target and back.
pub fn verb(local: &str) -> (&'static str, &'static str) {
    match local.trim_end_matches("Relationship") {
        "Composition" => ("is made of", "is part of"),
        "Aggregation" => ("groups", "is grouped in"),
        "Assignment" => ("is assigned to", "is carried out by"),
        "Realization" => ("realises", "is realised by"),
        "Serving" => ("serves", "is served by"),
        "Access" => ("accesses", "is accessed by"),
        "Influence" => ("influences", "is influenced by"),
        "Triggering" => ("triggers", "is triggered by"),
        "Flow" => ("flows to", "receives from"),
        "Specialization" => ("is a kind of", "is the general form of"),
        _ => ("is related to", "is related to"),
    }
}

/// Label each relationship line with what it means.
pub fn verbs(
    scene: &mut Scene,
    model: &Model,
    a: &Actor,
    lines: &HashMap<ObjectId, Option<ObjectId>>,
) {
    let mut added = std::collections::HashSet::new();
    for item in &mut scene.items {
        if let Item::Line { id, label, .. } = item {
            let Some(Some(rel)) = lines.get(id) else {
                continue;
            };
            let Ok(c) = model.get(a, rel) else { continue };
            let text = verb(c.ty.local_name()).0.to_string();
            match label {
                Some(l) if !l.text.trim().is_empty() => {}
                Some(l) => {
                    l.text = text;
                    added.insert(id.clone());
                }
                None => {
                    added.insert(id.clone());
                    *label = Some(motif_render::Label {
                        text,
                        colour: theme::INK2,
                        size: 9.0,
                        align: motif_render::Align::Centre,
                        position: motif_render::Align::Centre,
                    })
                }
            }
        }
    }
    // Where the verbs go: clear of shapes, or left out where there is no
    // room for them.
    motif_render::place_line_labels(&mut scene.items, |id| added.contains(id));
}

/// Views (by index) showing `concept`, in the app's view order.
fn views_with(model: &Model, a: &Actor, views: &[ObjectId], concept: &ObjectId) -> Vec<usize> {
    views
        .iter()
        .enumerate()
        .filter(|(_, id)| {
            model.view(a, id).is_ok_and(|v| {
                v.objects()
                    .iter()
                    .any(|o| o.concept.as_ref() == Some(concept))
                    || v.connections()
                        .iter()
                        .any(|c| c.relationship.as_ref() == Some(concept))
            })
        })
        .map(|(i, _)| i)
        .collect::<Vec<_>>()
        .into_iter()
        .map(|i| (depth(model, a, &views[i]), i))
        .collect::<std::collections::BTreeMap<_, _>>()
        .into_values()
        .collect()
}

/// How far down the stack a view sits: the average of its elements'
/// layers, from motivation and strategy at the top to technology and
/// migration at the bottom. Hops go down it with Next.
fn depth(model: &Model, a: &Actor, view: &ObjectId) -> (i64, String) {
    let rank = |l: Layer| match l {
        Layer::Motivation => 0.0,
        Layer::Strategy => 1.0,
        Layer::Business => 2.0,
        Layer::Application => 3.0,
        Layer::Technology => 4.0,
        Layer::Implementation => 5.0,
        Layer::Other => -1.0,
    };
    let Ok(v) = model.view(a, view) else {
        return (0, String::new());
    };
    let ranks: Vec<f64> = v
        .objects()
        .iter()
        .filter_map(|o| o.concept.as_ref().and_then(|c| model.get(a, c).ok()))
        .filter(|c| c.endpoints.is_none())
        .map(|c| rank(Layer::of(model.registry(), &c.ty)))
        .filter(|r| *r >= 0.0)
        .collect();
    let mean = if ranks.is_empty() {
        9.0
    } else {
        ranks.iter().sum::<f64>() / ranks.len() as f64
    };
    (
        (mean * 100.0).round() as i64,
        format!("{}\u{0}{}", v.name, view.0.as_str()),
    )
}

/// The layers a view's elements are on, top of the stack first, leaving
/// out any with only one or two elements when others dominate.
fn view_layers(model: &Model, a: &Actor, view: &ObjectId) -> Vec<Layer> {
    let Ok(v) = model.view(a, view) else {
        return vec![];
    };
    let mut count: HashMap<Layer, usize> = HashMap::new();
    for o in v.objects() {
        if let Some(c) = o.concept.as_ref().and_then(|c| model.get(a, c).ok()) {
            if c.endpoints.is_none() {
                *count.entry(Layer::of(model.registry(), &c.ty)).or_default() += 1;
            }
        }
    }
    let total: usize = count.values().sum();
    let order = [
        Layer::Motivation,
        Layer::Strategy,
        Layer::Business,
        Layer::Application,
        Layer::Technology,
        Layer::Implementation,
    ];
    order
        .into_iter()
        .filter(|l| count.get(l).is_some_and(|n| *n * 10 >= total || *n >= 3))
        .collect()
}

/// What a view covers, in words, from its layers.
fn about_layers(layers: &[Layer]) -> String {
    let names: Vec<String> = layers.iter().map(|l| l.name().to_lowercase()).collect();
    match names.as_slice() {
        [] => "This view has no layered elements.".into(),
        [one] => format!("This view stays within the {one} layer."),
        [first, rest @ ..] => {
            let (last, mid) = rest.split_last().unwrap_or((first, &[]));
            let mut middle = mid.join(", ");
            if !middle.is_empty() {
                middle = format!("{middle} and ");
            }
            format!("This view shows how the {first} layer is supported by {middle}{last}.")
        }
    }
}

/// Elements within `steps` relationships of `from`, either way.
fn within(model: &Model, from: &ObjectId, steps: usize) -> HashSet<ObjectId> {
    let mut seen: HashSet<ObjectId> = HashSet::from([from.clone()]);
    let mut edge = vec![from.clone()];
    for _ in 0..steps {
        let mut next = vec![];
        for id in &edge {
            for r in model.relationships_of(id) {
                seen.insert(r.id.clone());
                if let Some(e) = &r.endpoints {
                    for end in [&e.source, &e.target] {
                        if seen.insert(end.clone()) {
                            next.push(end.clone());
                        }
                    }
                }
            }
        }
        edge = next;
    }
    seen
}

impl Delegate {
    /// Put the canvas, tools, drawer, dock and bars where the window's
    /// state says.
    pub(super) fn relayout(&self) {
        let ivars = self.ivars();
        let away = {
            let g = ivars.guide.borrow();
            g.mode != super::guided::Mode::Model || g.gallery.open
        };
        let ui = ivars.ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let Some(content) = ui.window.contentView() else {
            return;
        };
        let size = content.frame().size;
        let (w, h) = (size.width, size.height);
        let (show, drawer) = {
            let work = ivars.work.borrow();
            let show = !away && !work.hide_panels;
            (show, show && work.drawer)
        };
        let lens = ivars.lens.borrow().is_some();
        let left = if show { workspace::TOOLS_W } else { 0.0 };
        let right = if show { INSPECTOR_W } else { 0.0 };
        let bottom = STATUS_H + if drawer { workspace::DRAWER_H } else { 0.0 };
        let mut top = h;
        ui.tools.setHidden(!show);
        ui.tools
            .setFrame(rect(0.0, STATUS_H, workspace::TOOLS_W, h - STATUS_H));
        ui.drawer_scroll.setHidden(!drawer);
        ui.drawer_scroll
            .setFrame(rect(left, STATUS_H, w - left - right, workspace::DRAWER_H));
        ui.tabs.setHidden(!show);
        ui.tabs.setFrame(rect(
            w - INSPECTOR_W,
            h - workspace::TABS_H,
            INSPECTOR_W,
            workspace::TABS_H,
        ));
        ui.insp_scroll.setHidden(!show);
        ui.insp_scroll.setFrame(rect(
            w - INSPECTOR_W,
            STATUS_H,
            INSPECTOR_W,
            h - STATUS_H - workspace::TABS_H,
        ));
        ui.optbar.setHidden(!show);
        if show {
            top -= workspace::OPT_H;
        }
        ui.optbar.setFrame(rect(
            left,
            h - workspace::OPT_H,
            w - left - right,
            workspace::OPT_H,
        ));
        ui.lens_bar.setHidden(!lens || away);
        if lens && !away {
            ui.lens_bar.setFrame(rect(
                left,
                top - super::lens::BAR_H,
                w - left - right,
                super::lens::BAR_H,
            ));
            top -= super::lens::BAR_H;
        }
        ui.scroll
            .setFrame(rect(left, bottom, w - left - right, top - bottom));
        let bw = ui.draft_bar.frame().size.width;
        ui.draft_bar.setFrameOrigin(NSPoint::new(
            left + (w - left - right - bw) / 2.0,
            bottom + 12.0,
        ));
        ui.optbar.redraw();
        place_matrix(ui, &ivars.canvas.borrow());
        self.place_hop_card();
    }

    /// Tab: hide or show the tools, drawer, dock and options bar.
    pub(super) fn toggle_panels(&self) {
        {
            let mut w = self.ivars().work.borrow_mut();
            w.hide_panels = !w.hide_panels;
        }
        self.relayout();
        self.refresh_all();
    }

    pub(super) fn opt_key(&self, key: OptKey) {
        match key {
            OptKey::Align(a) => self.align_selection(a),
            OptKey::Similar => self.select_similar(),
        }
    }

    /// Every selected shape: the first one, then the rest.
    pub(super) fn selection_shapes(&self) -> Vec<ObjectId> {
        let c = self.ivars().canvas.borrow();
        c.selected
            .iter()
            .chain(c.also.iter())
            .filter(|id| c.rect_of(id).is_some())
            .cloned()
            .collect()
    }

    /// W: add every shape of the same type to the selection.
    pub(super) fn select_similar(&self) {
        let ivars = self.ivars();
        let Some(first) = ivars.canvas.borrow().selected.clone() else {
            return;
        };
        let Some(view) = self.current_view() else {
            return;
        };
        let similar = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let a = actor();
            let Ok(v) = doc.model().view(&a, &view) else {
                return;
            };
            edit_view::similar_shapes(v, &first, doc.model(), &a)
        };
        {
            let mut c = ivars.canvas.borrow_mut();
            c.also = similar.into_iter().filter(|id| *id != first).collect();
        }
        self.after_selection();
    }

    /// The selection changed: count it and redraw what shows it.
    pub(super) fn after_selection(&self) {
        let n = self.selection_shapes().len();
        let ivars = self.ivars();
        ivars.work.borrow_mut().selected = n;
        if n > 1 {
            ivars.status.borrow_mut().selection = Some(format!("{n} shapes selected"));
        }
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.canvas.redraw();
            ui.optbar.redraw();
            ui.status.redraw();
        }
    }

    pub(super) fn align_selection(&self, how: Align) {
        let shapes = self.selection_shapes();
        let Some(view) = self.current_view() else {
            return;
        };
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            edit_view::align(doc.model(), &actor(), &view, &shapes, how)
        };
        match made {
            Ok(c) if !c.is_empty() => {
                let first = shapes.first().cloned();
                let rest: Vec<ObjectId> = shapes.into_iter().skip(1).collect();
                self.apply_edit(c, first);
                self.ivars().canvas.borrow_mut().also = rest;
                self.after_selection();
            }
            Ok(_) => {}
            Err(e) => self.alert("Those shapes could not be lined up", &e.to_string()),
        }
    }

    /// Mark what the overlays say, the selected element's other views,
    /// and the drawer cards that show it.
    pub(super) fn refresh_marks(&self) {
        let ivars = self.ivars();
        let concept = self.selected_concept();
        let a = actor();
        let doc = ivars.doc.borrow();
        let Some(model) = doc.as_ref().map(Document::model) else {
            return;
        };
        let views = ivars.views.borrow().clone();
        let current = ivars.current.get();
        let mut work = ivars.work.borrow_mut();
        let mut c = ivars.canvas.borrow_mut();
        if c.selected.is_none() {
            c.also.clear();
        }
        let c = &mut *c;
        c.also.retain(|id| c.decor.contains_key(id));
        let showing: Vec<usize> = concept
            .as_ref()
            .map(|id| views_with(model, &a, &views, id))
            .unwrap_or_default();
        work.shows_selected = showing.iter().copied().collect();
        work.selected = c.selected.iter().count() + c.also.len();
        // Arrows to the element's other views.
        let element = c
            .selected
            .as_ref()
            .and_then(|s| c.decor.get(s))
            .is_some_and(|d| d.kind == Kind::Element);
        c.hops = None;
        if element && showing.len() > 1 && ivars.lens.borrow().is_none() {
            if let Some(pos) = current.and_then(|i| showing.iter().position(|v| *v == i)) {
                let n = showing.len();
                let name = |k: usize| {
                    model
                        .view(&a, &views[showing[k]])
                        .map(|v| display_name(&v.name).to_string())
                        .unwrap_or_default()
                };
                c.hops = Some((name((pos + n - 1) % n), name((pos + 1) % n), n - 1));
            }
        }
        // Lines on demand: busy views draw only the selection's lines.
        // Only lines the scene draws count (not those nesting shows).
        let drawn: HashSet<ObjectId> = c
            .scene
            .as_ref()
            .map(|s| {
                s.items
                    .iter()
                    .filter_map(|i| match i {
                        Item::Line { id, .. } => Some(id.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        // Many-to-many lines shown as a matrix are not drawn.
        let view_id = current.and_then(|i| views.get(i)).cloned();
        let as_matrix: Vec<motif_render::matrix::Matrix> = match &view_id {
            Some(vid) if work.overlays.matrices.iter().any(|(v, _)| v == vid) => model
                .view(&a, vid)
                .map(|v| {
                    motif_render::matrix::many_to_many(model, &a, v)
                        .into_iter()
                        .filter(|m| {
                            work.overlays
                                .matrices
                                .contains(&(vid.clone(), m.ty.clone()))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            _ => vec![],
        };
        let in_matrix: HashSet<ObjectId> = as_matrix
            .iter()
            .flat_map(|m| m.lines.iter().cloned())
            .collect();
        let drawn: HashSet<ObjectId> = drawn.difference(&in_matrix).cloned().collect();
        let svg = (!as_matrix.is_empty()).then(|| motif_render::matrix::stacked(&as_matrix));
        let matrix_changed = work.overlays.matrix_svg != svg;
        work.overlays.matrix_svg = svg;
        let lines = drawn.len();
        let quiet = work
            .overlays
            .quiet
            .unwrap_or(lines > super::workspace::BUSY_LINES);
        work.overlays.quiet_now = quiet;
        c.lit = None;
        let mut note = None;
        if quiet && lines > 0 {
            let picked: HashSet<ObjectId> =
                c.selected.iter().chain(c.also.iter()).cloned().collect();
            let lit: HashSet<ObjectId> = c
                .lit_for(&picked)
                .into_iter()
                .filter(|l| drawn.contains(l))
                .collect();
            if lit.is_empty() {
                note = Some(format!(
                    "{lines} lines faint until you select an element (Overlays: Lines only for the selection)"
                ));
            }
            c.lit = Some(lit);
        } else if !in_matrix.is_empty() {
            c.lit = Some(drawn.clone());
        }
        if note.is_none() && !in_matrix.is_empty() {
            note = Some(format!("{} lines shown as a matrix", in_matrix.len()));
        }
        ivars.status.borrow_mut().note = note;
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            if matrix_changed {
                let svg = work.overlays.matrix_svg.clone();
                show_matrix(ui, svg.as_deref());
            }
            place_matrix(ui, c);
        }
        // Overlays.
        c.marks.clear();
        c.dim_unmarked = false;
        let o = work.overlays.clone();
        if o.impact {
            if let Some(id) = &concept {
                let reach = within(model, id, 2);
                for (shape, d) in &c.decor {
                    if d.concept.as_ref().is_some_and(|x| reach.contains(x)) {
                        c.marks.insert(shape.clone(), Mark::Impact);
                    }
                }
                c.dim_unmarked = true;
            }
        }
        if o.changes {
            if let Some(base) = ivars.baseline.borrow().as_ref() {
                let (changes, deleted) = base.changes(model, &a);
                let decor: Vec<(ObjectId, Option<ObjectId>)> = c
                    .decor
                    .iter()
                    .map(|(s, d)| (s.clone(), d.concept.clone()))
                    .collect();
                for (shape, concept) in decor {
                    match concept.and_then(|x| changes.get(&x).copied()) {
                        Some(motif_edit::compare::Change::Added) => {
                            c.marks.insert(shape, Mark::Added);
                        }
                        Some(motif_edit::compare::Change::Changed) => {
                            c.marks.insert(shape, Mark::Changed);
                        }
                        None => {}
                    }
                }
                let added = changes
                    .values()
                    .filter(|x| **x == motif_edit::compare::Change::Added)
                    .count();
                work.overlays.found = format!(
                    "{added} new, {} changed and {deleted} deleted across the model.",
                    changes.len() - added
                );
            }
        }
        if let Some(b) = ivars.baseline.borrow().as_ref() {
            work.overlays.since = b.label.clone();
        }
    }

    /// The views the selected element appears in, for the inspector.
    pub(super) fn appears_blocks(&self, concept: &ObjectId, blocks: &mut Vec<Block>) {
        let ivars = self.ivars();
        let a = actor();
        let doc = ivars.doc.borrow();
        let Some(model) = doc.as_ref().map(Document::model) else {
            return;
        };
        let views = ivars.views.borrow();
        let showing = views_with(model, &a, &views, concept);
        if showing.len() < 2 {
            return;
        }
        blocks.push(Block::Section(format!(
            "Appears in {} views",
            showing.len()
        )));
        let current = ivars.current.get();
        for i in showing {
            let Ok(v) = model.view(&a, &views[i]) else {
                continue;
            };
            let here = Some(i) == current;
            blocks.push(Block::Row {
                label: display_name(&v.name).to_string(),
                note: if here {
                    "This view".into()
                } else {
                    "Go \u{203A}".into()
                },
                key: if here {
                    "noop".into()
                } else {
                    format!("hopto:{i}")
                },
            });
        }
    }

    /// Hop to the next (+1, deeper) or previous (-1) view the selected
    /// element is in.
    pub(super) fn hop(&self, dir: f64) {
        let ivars = self.ivars();
        let Some(concept) = self.selected_concept() else {
            return;
        };
        let target = {
            let doc = ivars.doc.borrow();
            let Some(model) = doc.as_ref().map(Document::model) else {
                return;
            };
            let views = ivars.views.borrow();
            let showing = views_with(model, &actor(), &views, &concept);
            let Some(pos) = ivars
                .current
                .get()
                .and_then(|i| showing.iter().position(|v| *v == i))
            else {
                return;
            };
            let n = showing.len();
            if n < 2 {
                return;
            }
            let target = showing[if dir > 0.0 {
                (pos + 1) % n
            } else {
                (pos + n - 1) % n
            }];
            // Slide by where the views sit in the stack, so wrapping round
            // from the last view still moves the right way.
            let here = depth(model, &actor(), &views[showing[pos]]);
            let there = depth(model, &actor(), &views[target]);
            let dir = if there.0 == here.0 {
                dir
            } else if there.0 > here.0 {
                1.0
            } else {
                -1.0
            };
            (target, dir)
        };
        let (target, dir) = target;
        self.hop_to(target, dir);
    }

    /// Move to view `index` holding the selected element still: it morphs
    /// into its new shape while the old view recedes and the new one
    /// comes into focus around it, then a card says where you are and how
    /// the element ties in.
    pub(super) fn hop_to(&self, index: usize, dir: f64) {
        let ivars = self.ivars();
        let Some(concept) = self.selected_concept() else {
            return;
        };
        let Some(from_view) = self.current_view() else {
            return;
        };
        let (old, old_decor, old_anchor, old_rect, seen) = {
            let c = ivars.canvas.borrow();
            let Some(scene) = c.scene.clone() else { return };
            let Some(shape) = c.selected.clone() else {
                return;
            };
            let Some(r) = c.rect_of(&shape) else { return };
            // Where the element's centre sits in the window now.
            let at = c.to_view(motif_render::Point {
                x: r.x + r.w / 2.0,
                y: r.y + r.h / 2.0,
            });
            let seen = ivars.ui.borrow().as_ref().map(|ui| {
                let o = ui.scroll.contentView().bounds().origin;
                (at.x - o.x, at.y - o.y)
            });
            (scene, c.decor.clone(), shape, r, seen)
        };
        self.leave_lens();
        if !self.render_view(index) {
            return;
        }
        ivars.current.set(Some(index));
        ivars.work.borrow_mut().current = Some(index);
        let anchor = {
            let c = ivars.canvas.borrow();
            c.decor
                .iter()
                .filter(|(_, d)| d.concept.as_ref() == Some(&concept))
                .filter_map(|(s, _)| c.rect_of(s).map(|r| (s.clone(), r)))
                .min_by(|a, b| (a.1.y, a.1.x).partial_cmp(&(b.1.y, b.1.x)).unwrap())
        };
        let Some((shape, new_rect)) = anchor else {
            self.show_view(index);
            return;
        };
        self.clicked(Some(shape.clone()), 1);
        self.refit();
        // Keep the element's centre where it was in the window.
        if let (Some((sx, sy)), Some(ui)) = (seen, ivars.ui.borrow().as_ref()) {
            let at = ivars.canvas.borrow().to_view(motif_render::Point {
                x: new_rect.x + new_rect.w / 2.0,
                y: new_rect.y + new_rect.h / 2.0,
            });
            let clip = ui.scroll.contentView();
            let to = clip
                .constrainBoundsRect(NSRect::new(
                    NSPoint::new(at.x - sx, at.y - sy),
                    clip.bounds().size,
                ))
                .origin;
            clip.scrollToPoint(to);
            ui.scroll.reflectScrolledClipView(&clip);
        }
        let (ocx, ocy) = (old_rect.x + old_rect.w / 2.0, old_rect.y + old_rect.h / 2.0);
        let (ncx, ncy) = (new_rect.x + new_rect.w / 2.0, new_rect.y + new_rect.h / 2.0);
        let shift = (ncx - ocx, ncy - ocy);
        let card = self.hop_card_for(&from_view, &concept);
        {
            let mut c = ivars.canvas.borrow_mut();
            c.hop = Some(Hop {
                old,
                old_decor,
                old_anchor,
                shift,
                from: motif_render::Rect {
                    x: old_rect.x + shift.0,
                    y: old_rect.y + shift.1,
                    ..old_rect
                },
                anchor: shape,
                t: 0.0,
                started: Some(Instant::now()),
                dir: if dir < 0.0 { -1.0 } else { 1.0 },
            });
            c.card = Some(card);
        }
        self.place_hop_card();
        self.reveal_card(index);
        self.schedule_hop();
    }

    /// Where the hop landed and how the element ties in, for the card.
    fn hop_card_for(&self, from: &ObjectId, concept: &ObjectId) -> HopCard {
        let ivars = self.ivars();
        let a = actor();
        let doc = ivars.doc.borrow();
        let Some(model) = doc.as_ref().map(Document::model) else {
            return HopCard::default();
        };
        let Some(to) = self.current_view() else {
            return HopCard::default();
        };
        let (Ok(v), Ok(fv)) = (model.view(&a, &to), model.view(&a, from)) else {
            return HopCard::default();
        };
        let name = |id: &ObjectId| {
            model
                .get(&a, id)
                .map(|c| display_name(&c.name).to_string())
                .unwrap_or_default()
        };
        let here: HashSet<ObjectId> = v
            .objects()
            .iter()
            .filter_map(|o| o.concept.clone())
            .collect();
        let shown: HashSet<ObjectId> = v
            .connections()
            .iter()
            .filter_map(|c| c.relationship.clone())
            .collect();
        let layer_of = |id: &ObjectId| {
            model
                .get(&a, id)
                .ok()
                .map(|c| Layer::of(model.registry(), &c.ty))
        };
        let mine = layer_of(concept);
        // The relationships drawn on the new view, those that cross into
        // another layer first.
        let mut ties: Vec<(bool, String)> = vec![];
        for r in model.relationships_of(concept) {
            if !shown.contains(&r.id) {
                continue;
            }
            let Some(e) = &r.endpoints else { continue };
            let (outgoing, other) = if &e.source == concept {
                (true, &e.target)
            } else {
                (false, &e.source)
            };
            if !here.contains(other) {
                continue;
            }
            let other_layer = layer_of(other);
            let (act, pass) = verb(r.ty.local_name());
            let verb = if outgoing { act } else { pass };
            let across = match (other_layer, mine) {
                (Some(o), Some(m)) if o != m => format!(" (in {})", o.name().to_lowercase()),
                _ => String::new(),
            };
            ties.push((
                !across.is_empty(),
                format!("{verb} {}{across}", name(other)),
            ));
        }
        ties.sort_by_key(|(crosses, _)| !*crosses);
        let mut lines = vec![];
        if !ties.is_empty() {
            let n = ties.len();
            let said: Vec<String> = ties.into_iter().take(2).map(|(_, t)| t).collect();
            let more = if n > 2 {
                format!(", and {} more", n - 2)
            } else {
                String::new()
            };
            lines.push(format!("{} {}{more}.", name(concept), said.join(" and ")));
        } else {
            lines.push(format!(
                "{} sits here with {} other elements, with no lines drawn to it.",
                name(concept),
                here.len().saturating_sub(1)
            ));
        }
        let layers = view_layers(model, &a, &to);
        let doc_line = v
            .documentation
            .split(['.', '\n'])
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if !doc_line.is_empty() {
            lines.push(format!("{doc_line}."));
        } else {
            lines.push(about_layers(&layers));
        }
        HopCard {
            from: (
                display_name(&fv.name).to_string(),
                view_layers(model, &a, from),
            ),
            to: (display_name(&v.name).to_string(), layers),
            viewpoint: v
                .viewpoint
                .as_ref()
                .and_then(|vp| model.registry().view_viewpoint(v.ty.package(), vp))
                .map(|vp| format!("{} viewpoint", vp.name)),
            lines,
        }
    }

    pub(super) fn schedule_hop(&self) {
        let none: Option<&AnyObject> = None;
        let delay: f64 = 1.0 / 120.0;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(hopTick:),
                withObject: none,
                afterDelay: delay
            ];
        }
    }

    /// One frame of a hop, timed by the clock so a slow frame does not
    /// slow the hop down.
    pub(super) fn hop_tick(&self) {
        let ivars = self.ivars();
        let (redraw, t) = {
            let mut c = ivars.canvas.borrow_mut();
            let Some(h) = c.hop.as_mut() else {
                return;
            };
            let Some(started) = h.started else {
                // Held for a snapshot.
                let t = h.t;
                drop(c);
                self.card_alpha(t);
                if let Some(ui) = ivars.ui.borrow().as_ref() {
                    ui.canvas.redraw();
                }
                return;
            };
            let t = started.elapsed().as_secs_f64() / HOP_TIME;
            let redraw = h.t < 1.0 + HOP_GLOW;
            h.t = t;
            if t >= 1.0 + CARD_HOLD {
                c.hop = None;
            }
            (redraw, t)
        };
        self.card_alpha(t);
        if redraw {
            if let Some(ui) = ivars.ui.borrow().as_ref() {
                ui.canvas.redraw();
            }
        }
        if ivars.canvas.borrow().hop.is_some() {
            self.schedule_hop();
        }
    }

    /// The card fades in as the view lands, stays a few seconds, and goes.
    fn card_alpha(&self, t: f64) {
        let alpha = draw::smooth(0.55, 0.9, t)
            * (1.0 - draw::smooth(1.0 + CARD_HOLD - 0.6, 1.0 + CARD_HOLD, t));
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.hop_card.setAlphaValue(alpha);
            ui.hop_card.setHidden(alpha <= 0.01);
        }
    }

    pub(super) fn dismiss_hop_card(&self) {
        self.ivars().canvas.borrow_mut().card = None;
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.hop_card.setHidden(true);
        }
    }

    /// Put the hop card at the top of the canvas, sized to its words.
    pub(super) fn place_hop_card(&self) {
        let ivars = self.ivars();
        let ui = ivars.ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let f = ui.scroll.frame();
        let w = (f.size.width - 48.0).clamp(280.0, 560.0);
        let h = ivars
            .canvas
            .borrow()
            .card
            .as_ref()
            .map(|c| hop_card_height(c, w))
            .unwrap_or(0.0);
        ui.hop_card.setFrame(rect(
            f.origin.x + (f.size.width - w) / 2.0,
            f.origin.y + f.size.height - h - 14.0,
            w,
            h,
        ));
        ui.hop_card.redraw();
    }

    /// Keys from the dock that belong to the workspace's newer parts.
    pub(super) fn bench_key(&self, key: &str) -> bool {
        let ivars = self.ivars();
        if key == "noop" {
            return true;
        }
        if let Some(which) = key.strip_prefix("overlay:") {
            {
                let mut w = ivars.work.borrow_mut();
                let o = &mut w.overlays;
                match which {
                    "impact" => o.impact = !o.impact,
                    "changes" => o.changes = !o.changes,
                    "verbs" => o.verbs = !o.verbs,
                    "quiet" => o.quiet = Some(!o.quiet_now),
                    _ => return false,
                }
            }
            self.rerender();
            self.refresh_marks();
            self.fit_panels();
            return true;
        }
        if let Some(i) = key
            .strip_prefix("hopto:")
            .and_then(|n| n.parse::<usize>().ok())
        {
            let dir = match ivars.current.get() {
                Some(c) if c > i => -1.0,
                _ => 1.0,
            };
            self.hop_to(i, dir);
            return true;
        }
        match key {
            "lib:patterns" => {
                ivars.work.borrow_mut().library.models = false;
                self.fit_panels();
                return true;
            }
            "lib:models" => {
                self.open_reference();
                ivars.work.borrow_mut().library.models = true;
                self.fit_panels();
                return true;
            }
            _ => {}
        }
        if let Some(id) = key.strip_prefix("pattern:") {
            self.place_pattern(id);
            return true;
        }
        if let Some(id) = key.strip_prefix("ref:") {
            self.bring_reference(id);
            return true;
        }
        false
    }

    /// Fill the Library's pattern list.
    pub(super) fn load_library(&self) {
        let mut w = self.ivars().work.borrow_mut();
        w.library.patterns = motif_library::patterns()
            .into_iter()
            .map(|p| {
                let n = p.elements.len();
                (p.id, p.name, p.summary, n)
            })
            .collect();
        if let Some(r) = motif_library::references().first() {
            w.library.reference = r.name.to_string();
        }
    }

    /// Open the reference model the first time Models is shown.
    fn open_reference(&self) {
        let ivars = self.ivars();
        if ivars.reference.borrow().is_none() {
            let Some(r) = motif_library::references().into_iter().next() else {
                return;
            };
            let registry = std::sync::Arc::new(motif_archimate::registry());
            match r.open(registry, &actor()) {
                Ok(m) => {
                    let a = actor();
                    let mut els: Vec<(String, String, String, Layer)> = m
                        .visible(&a)
                        .filter(|c| c.endpoints.is_none() && !c.name.trim().is_empty())
                        .map(|c| {
                            (
                                c.id.0.clone(),
                                display_name(&c.name).to_string(),
                                theme::type_label(c.ty.local_name()),
                                Layer::of(m.registry(), &c.ty),
                            )
                        })
                        .collect();
                    els.sort_by_key(|e| {
                        (
                            Layer::ALL.iter().position(|l| *l == e.3).unwrap_or(99),
                            e.1.to_lowercase(),
                        )
                    });
                    ivars.work.borrow_mut().library.elements = els;
                    *ivars.reference.borrow_mut() = Some(m);
                }
                Err(e) => {
                    self.alert("The reference model could not be opened", &e.to_string());
                    return;
                }
            }
        }
        self.refresh_brought();
    }

    /// Which reference elements the model already holds.
    fn refresh_brought(&self) {
        let ivars = self.ivars();
        let doc = ivars.doc.borrow();
        let Some(model) = doc.as_ref().map(Document::model) else {
            return;
        };
        let a = actor();
        let brought: HashSet<String> = model
            .visible(&a)
            .flat_map(|c| c.properties.iter())
            .filter(|p| p.key == motif_library::REFERENCE)
            .filter_map(|p| {
                let (_, rest) = p.value.split_once('#')?;
                Some(rest.split('@').next()?.to_string())
            })
            .collect();
        ivars.work.borrow_mut().library.brought = brought;
    }

    /// Somewhere clear on the current view: right of what is there.
    fn free_spot(&self) -> ViewPoint {
        let c = self.ivars().canvas.borrow();
        match c.scene.as_ref() {
            Some(s) if !s.items.is_empty() => ViewPoint {
                x: (s.bounds.x + s.bounds.w + 60.0).round(),
                y: s.bounds.y.max(20.0).round(),
            },
            _ => ViewPoint { x: 40.0, y: 40.0 },
        }
    }

    fn place_pattern(&self, id: &str) {
        let Some(view) = self.current_view() else {
            self.alert(
                "Open a view first",
                "A pattern is placed on the view you are working on.",
            );
            return;
        };
        let Some(p) = motif_library::patterns().into_iter().find(|p| p.id == id) else {
            return;
        };
        let at = self.free_spot();
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            p.place(doc.model(), &actor(), &view, at)
        };
        match made {
            Ok((commands, _)) => {
                self.apply_edit(commands, None);
                self.zoom(super::ZoomAction::Fit);
            }
            Err(e) => self.alert("That pattern could not be placed", &e.to_string()),
        }
    }

    fn bring_reference(&self, id: &str) {
        let Some(view) = self.current_view() else {
            self.alert(
                "Open a view first",
                "Elements are brought onto the view you are working on.",
            );
            return;
        };
        let Some(r) = motif_library::references().into_iter().next() else {
            return;
        };
        let at = self.free_spot();
        let made = {
            let reference = self.ivars().reference.borrow();
            let Some(reference) = reference.as_ref() else {
                return;
            };
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            r.bring(
                reference,
                doc.model(),
                &actor(),
                &view,
                &ObjectId(id.to_string()),
                at,
            )
        };
        match made {
            Ok((commands, _)) if !commands.is_empty() => {
                self.apply_edit(commands, None);
                self.refresh_brought();
                self.fit_panels();
            }
            Ok(_) => {}
            Err(e) => self.alert("That element could not be brought in", &e.to_string()),
        }
    }

    /// Snapshot hooks: `MOTIF_PANELS=0` hides the panels,
    /// `MOTIF_SIMILAR=1` selects similar shapes, `MOTIF_OVERLAY=impact,
    /// changes,verbs`, `MOTIF_LIB=models`, `MOTIF_HOP=next|prev` (a frozen
    /// moment of the hop with `MOTIF_HOP_T=0.5`).
    pub(super) fn scripted_bench(&self) {
        let env = |k: &str| std::env::var(k).ok();
        if let Some(list) = env("MOTIF_OVERLAY") {
            for part in list.split(',').map(str::trim) {
                self.bench_key(&format!("overlay:{part}"));
            }
        }
        if env("MOTIF_SIMILAR").is_some() {
            self.select_similar();
        }
        if env("MOTIF_LIB").as_deref() == Some("models") {
            self.bench_key("lib:models");
        }
        if let Some(h) = env("MOTIF_HOP") {
            self.hop(if h == "prev" { -1.0 } else { 1.0 });
            if let Some(t) = env("MOTIF_HOP_T").and_then(|t| t.parse::<f64>().ok()) {
                // hop_tick leaves a hop alone while MOTIF_HOP_T is set,
                // so the snapshot catches this moment.
                if let Some(hop) = self.ivars().canvas.borrow_mut().hop.as_mut() {
                    hop.t = t.max(0.0);
                    hop.started = None;
                }
                self.card_alpha(t);
            }
        }
        if env("MOTIF_PANELS").as_deref() == Some("0") {
            self.toggle_panels();
        }
    }
}

// ---------------------------------------------------------------------------
// The hop card

const CARD_PAD: f64 = 16.0;

fn card_line_style() -> draw::Style {
    draw::Style::new(13.0, draw::Weight::Regular, theme::INK2).wrapped()
}

/// How tall the card is at width `w`.
pub fn hop_card_height(card: &HopCard, w: f64) -> f64 {
    let lines: f64 = card
        .lines
        .iter()
        .map(|l| draw::measure(l, w - 2.0 * CARD_PAD, card_line_style()).height + 4.0)
        .sum();
    CARD_PAD + 20.0 + 10.0 + 22.0 + 6.0 + lines + CARD_PAD - 4.0
}

/// Small coloured pills naming layers, from `x`; returns where they end.
fn layer_chips(layers: &[Layer], x: f64, y: f64) -> f64 {
    let st = draw::Style::new(10.5, draw::Weight::Semibold, theme::INK);
    let mut x = x;
    for l in layers {
        let sw = l.swatch();
        let label = l.name();
        let w = draw::width_of(label, st) + 14.0;
        let r = rect(x, y, w, 18.0);
        theme::ns(sw.fill).setFill();
        draw::rounded(r, 9.0).fill();
        theme::ns(sw.border).setStroke();
        draw::rounded(r, 9.0).stroke();
        draw::text(
            label,
            rect(x, y + 2.0, w, 14.0),
            draw::Style::new(10.5, draw::Weight::Semibold, sw.ink)
                .aligned(objc2_app_kit::NSTextAlignment::Center),
        );
        x += w + 4.0;
    }
    x
}

/// The card: the layers moved between, where you are, and how the element
/// ties in here.
pub fn paint_hop_card(card: &HopCard, bounds: NSRect) {
    let w = bounds.size.width;
    let h = bounds.size.height;
    let frame = rect(1.0, 1.0, w - 2.0, h - 2.0);
    draw::fill_with_shadow(&draw::rounded(frame, 12.0), theme::WHITE, 0.16, 8.0, 2.0);
    theme::ns(theme::HAIRLINE).setStroke();
    draw::rounded(frame, 12.0).stroke();
    let x = CARD_PAD;
    let mut y = CARD_PAD;
    // From these layers to those.
    let mut cx = layer_chips(&card.from.1, x, y);
    workspace::symbol(
        "arrow.right",
        rect(cx + 2.0, y + 1.0, 16.0, 16.0),
        11.0,
        theme::INK3,
    );
    cx += 24.0;
    let end = layer_chips(&card.to.1, cx, y);
    let from = format!("from {}", card.from.0);
    draw::text(
        &from,
        rect(
            end + 6.0,
            y + 2.0,
            (w - CARD_PAD - end - 6.0).max(0.0),
            14.0,
        ),
        draw::Style::new(11.0, draw::Weight::Regular, theme::INK3),
    );
    y += 20.0 + 10.0;
    // Where you are now.
    let title = draw::Style::new(15.5, draw::Weight::Bold, theme::INK);
    let tw = draw::width_of(&card.to.0, title).min(w - 2.0 * CARD_PAD);
    draw::text(&card.to.0, rect(x, y, tw, 20.0), title);
    if let Some(vp) = &card.viewpoint {
        draw::text(
            vp,
            rect(
                x + tw + 10.0,
                y + 3.0,
                (w - CARD_PAD - x - tw - 10.0).max(0.0),
                16.0,
            ),
            draw::Style::new(12.0, draw::Weight::Regular, theme::INK3),
        );
    }
    y += 22.0 + 6.0;
    for l in &card.lines {
        let lh = draw::measure(l, w - 2.0 * CARD_PAD, card_line_style()).height;
        draw::text(
            l,
            rect(x, y, w - 2.0 * CARD_PAD, lh + 2.0),
            card_line_style(),
        );
        y += lh + 4.0;
    }
}

/// Show a view's matrix card, or take it away.
pub(super) fn show_matrix(ui: &super::Ui, svg: Option<&str>) {
    use objc2::AllocAnyThread;
    let img = svg.and_then(|s| {
        objc2_app_kit::NSImage::initWithData(
            objc2_app_kit::NSImage::alloc(),
            &objc2_foundation::NSData::with_bytes(s.as_bytes()),
        )
    });
    ui.matrix.setHidden(img.is_none());
    ui.matrix.setImage(img.as_deref());
}

/// The matrix card goes in whichever corner of the canvas covers the
/// fewest shapes as they sit on screen, lower right when it is a tie, at
/// its own size when that fits and smaller when the canvas is.
fn place_matrix(ui: &super::Ui, st: &super::canvas::CanvasState) {
    if ui.matrix.isHidden() {
        return;
    }
    let Some(img) = ui.matrix.image() else { return };
    let s = img.size();
    if s.width <= 0.0 || s.height <= 0.0 {
        return;
    }
    let f = ui.scroll.frame();
    let k = (f.size.width * 0.4 / s.width)
        .min(f.size.height * 0.55 / s.height)
        .min(1.0);
    let (w, h) = (s.width * k, s.height * k);
    const M: f64 = 18.0;
    let (l, r) = (f.origin.x + M, f.origin.x + f.size.width - w - M);
    let (b, t) = (f.origin.y + M, f.origin.y + f.size.height - h - M);
    // Shapes with nothing inside, in window coordinates.
    let shapes: Vec<NSRect> = st
        .scene
        .as_ref()
        .map(|sc| {
            sc.items
                .iter()
                .filter_map(|i| match i {
                    Item::Box { id, rect: q, .. }
                        if st.decor.get(id).is_some_and(|d| !d.has_children) =>
                    {
                        let a = st.to_view(motif_render::Point { x: q.x, y: q.y });
                        let local = rect(a.x, a.y, q.w, q.h);
                        Some(ui.canvas.convertRect_toView(local, None))
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let covered = |x: f64, y: f64| -> f64 {
        shapes
            .iter()
            .map(|q| {
                let ox = (x + w).min(q.origin.x + q.size.width) - x.max(q.origin.x);
                let oy = (y + h).min(q.origin.y + q.size.height) - y.max(q.origin.y);
                ox.max(0.0) * oy.max(0.0)
            })
            .sum()
    };
    let (x, y) = [(r, b), (l, b), (r, t), (l, t)]
        .into_iter()
        .map(|(x, y)| (covered(x, y), x, y))
        .fold(None::<(f64, f64, f64)>, |best, c| match best {
            Some(bst) if bst.0 <= c.0 => Some(bst),
            _ => Some(c),
        })
        .map(|(_, x, y)| (x, y))
        .unwrap_or((r, b));
    ui.matrix.setFrame(rect(x, y, w, h));
}
