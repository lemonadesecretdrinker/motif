//! The rest of the Model workspace: Tab to hide the panels, the options
//! bar (align and spread, Select similar), hopping between the views an
//! element appears in, the overlays, and the Library.

use super::canvas::{Hop, Kind, Mark};
use super::draw::rect;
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

/// How long a hop between views takes, in seconds.
const HOP_TIME: f64 = 0.5;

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
    for item in &mut scene.items {
        if let Item::Line { id, label, .. } = item {
            let Some(Some(rel)) = lines.get(id) else {
                continue;
            };
            let Ok(c) = model.get(a, rel) else { continue };
            let text = verb(c.ty.local_name()).0.to_string();
            match label {
                Some(l) if !l.text.trim().is_empty() => {}
                Some(l) => l.text = text,
                None => {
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
}

/// The layer most of a view's elements are on.
fn main_layer(model: &Model, a: &Actor, view: &ObjectId) -> Option<Layer> {
    let v = model.view(a, view).ok()?;
    let mut count: HashMap<Layer, usize> = HashMap::new();
    for o in v.objects() {
        if let Some(c) = o.concept.as_ref().and_then(|c| model.get(a, c).ok()) {
            if c.endpoints.is_none() {
                *count.entry(Layer::of(model.registry(), &c.ty)).or_default() += 1;
            }
        }
    }
    count
        .into_iter()
        .filter(|(l, _)| *l != Layer::Other)
        .max_by_key(|(l, n)| (*n, format!("{l:?}")))
        .map(|(l, _)| l)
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
        .collect()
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

    /// Hop to the next (+1) or previous (-1) view the selected element is
    /// in.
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
            showing[if dir > 0.0 {
                (pos + 1) % n
            } else {
                (pos + n - 1) % n
            }]
        };
        self.hop_to(target, dir);
    }

    /// Move to view `index` holding the selected element still, with the
    /// new view sliding in around it and a caption saying what changed.
    pub(super) fn hop_to(&self, index: usize, dir: f64) {
        let ivars = self.ivars();
        let Some(concept) = self.selected_concept() else {
            return;
        };
        let Some(from_view) = self.current_view() else {
            return;
        };
        let (old, old_decor, old_rect, seen) = {
            let c = ivars.canvas.borrow();
            let Some(scene) = c.scene.clone() else { return };
            let Some(r) = c.selected.as_ref().and_then(|s| c.rect_of(s)) else {
                return;
            };
            // Where the element sits in the window now.
            let at = c.to_view(motif_render::Point { x: r.x, y: r.y });
            let seen = ivars.ui.borrow().as_ref().map(|ui| {
                let o = ui.scroll.contentView().bounds().origin;
                (at.x - o.x, at.y - o.y)
            });
            (scene, c.decor.clone(), r, seen)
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
        // Keep the element where it was in the window.
        if let (Some((sx, sy)), Some(ui)) = (seen, ivars.ui.borrow().as_ref()) {
            let at = ivars.canvas.borrow().to_view(motif_render::Point {
                x: new_rect.x,
                y: new_rect.y,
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
        ivars.canvas.borrow_mut().hop = Some(Hop {
            old,
            old_decor,
            shift: (new_rect.x - old_rect.x, new_rect.y - old_rect.y),
            anchor: shape,
            t: 0.0,
            dir: if dir < 0.0 { -1.0 } else { 1.0 },
        });
        let (title, detail) = self.hop_caption(&from_view, &concept);
        self.set_bar(
            &title,
            &detail,
            vec![("OK".into(), super::edit::BarKey::Close)],
        );
        self.reveal_card(index);
        self.schedule_hop();
    }

    /// Say what the hop moved between: the layers, and the relationship
    /// that ties the element to the new view.
    fn hop_caption(&self, from: &ObjectId, concept: &ObjectId) -> (String, String) {
        let ivars = self.ivars();
        let a = actor();
        let doc = ivars.doc.borrow();
        let Some(model) = doc.as_ref().map(Document::model) else {
            return (String::new(), String::new());
        };
        let Some(to) = self.current_view() else {
            return (String::new(), String::new());
        };
        let Ok(v) = model.view(&a, &to) else {
            return (String::new(), String::new());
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
        let me = model.get(&a, concept).ok();
        let my_layer = me.map(|c| Layer::of(model.registry(), &c.ty));
        // The relationship drawn on the new view, preferring one that
        // crosses layers.
        let mut tie: Option<(bool, String, String, &'static str)> = None;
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
            let other_layer = model
                .get(&a, other)
                .ok()
                .map(|c| Layer::of(model.registry(), &c.ty));
            let crosses = other_layer != my_layer;
            let (act, pass) = verb(r.ty.local_name());
            let phrase = if outgoing {
                format!("{} {act} {}", name(concept), name(other))
            } else {
                format!("{} {pass} {}", name(concept), name(other))
            };
            let noun = theme::relation_label(r.ty.local_name()).to_lowercase();
            let better = match &tie {
                None => true,
                Some((c, ..)) => crosses && !c,
            };
            if better {
                tie = Some((crosses, phrase, noun, ""));
            }
        }
        let from_layer = main_layer(model, &a, from);
        let to_layer = main_layer(model, &a, &to);
        let view_name = display_name(&v.name).to_string();
        let title = match (from_layer, to_layer, &tie) {
            (Some(f), Some(t), Some((_, _, noun, _))) if f != t => {
                format!("{} \u{2192} {}, via {noun}", f.name(), t.name())
            }
            (Some(f), Some(t), _) if f != t => format!("{} \u{2192} {}", f.name(), t.name()),
            _ => format!("Now in {view_name}"),
        };
        let viewpoint = v
            .viewpoint
            .as_ref()
            .and_then(|vp| model.registry().viewpoint(v.ty.package(), vp))
            .map(|vp| format!(" ({} viewpoint)", vp.name.to_lowercase()))
            .unwrap_or_default();
        let mut detail = format!("{view_name}{viewpoint}");
        let doc_line = v
            .documentation
            .split(['.', '\n'])
            .next()
            .unwrap_or("")
            .trim();
        if !doc_line.is_empty() {
            detail.push_str(&format!(": {doc_line}."));
        } else {
            detail.push('.');
        }
        match tie {
            Some((_, phrase, ..)) => detail.push_str(&format!(" Here, {phrase}.")),
            None => detail.push_str(&format!(
                " {} appears here with {} other elements.",
                name(concept),
                here.len().saturating_sub(1)
            )),
        }
        (title, detail)
    }

    pub(super) fn schedule_hop(&self) {
        let none: Option<&AnyObject> = None;
        let delay: f64 = 1.0 / 60.0;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(hopTick:),
                withObject: none,
                afterDelay: delay
            ];
        }
    }

    /// One frame of a hop.
    pub(super) fn hop_tick(&self) {
        let ivars = self.ivars();
        if std::env::var_os("MOTIF_HOP_T").is_some() {
            // A snapshot holds the hop at a fixed moment.
            if let Some(ui) = ivars.ui.borrow().as_ref() {
                ui.canvas.redraw();
            }
            return;
        }
        let running = {
            let mut c = ivars.canvas.borrow_mut();
            match c.hop.as_mut() {
                Some(h) => {
                    h.t += 1.0 / 60.0 / HOP_TIME;
                    if h.t >= 1.0 {
                        c.hop = None;
                        false
                    } else {
                        true
                    }
                }
                None => false,
            }
        };
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.canvas.redraw();
        }
        if running {
            self.schedule_hop();
        }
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
                    hop.t = t.clamp(0.0, 0.99);
                }
            }
        }
        if env("MOTIF_PANELS").as_deref() == Some("0") {
            self.toggle_panels();
        }
    }
}
