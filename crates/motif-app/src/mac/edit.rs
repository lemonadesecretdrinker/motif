//! Editing in Model mode: adding typed elements, moving, resizing,
//! connecting with relationships ArchiMate allows, renaming, removing,
//! undo, saving, and reviewing a drafted change.
//!
//! Every change is built by `motif-edit` (or `motif-draft`) and applied as
//! one undo step through the open [`Document`].

use super::canvas::{self, Feedback, Kind};
use super::draw::{self, fill_with_shadow, rect, rounded, Style, Weight};
use super::theme::{self, ns};
use super::{actor, Delegate};
use motif_draft::Draft;
use motif_edit::view::{self as edit_view, Point as ViewPoint};
use motif_edit::{palette, Document, Origin};
use motif_meta::TypeRef;
use motif_model::{Command, ObjectId};
use motif_render::notation::Notation;
use motif_render::{Item, Point, Rect};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSEvent, NSEventModifierFlags, NSMenu, NSMenuItem,
    NSModalResponseOK, NSSavePanel, NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{ns_string, NSPoint, NSRect, NSString};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Height of the draft review bar.
pub const BAR_H: f64 = 60.0;
/// Most width the bar takes.
pub const BAR_W: f64 = 760.0;

/// A press on a shape becomes a move once dragged this far.
const SLOP: f64 = 3.0;
/// Positions snap to this grid.
const SNAP: f64 = 10.0;

#[derive(Default)]
pub struct EditState {
    /// The next click on the view places an element of this type.
    pub placing: Option<TypeRef>,
    pub gesture: Option<Gesture>,
    /// Element types behind the add menu's items, by tag.
    pub types: Vec<TypeRef>,
    /// Relationship types behind the connect menu's items, by tag.
    pub legal: Vec<TypeRef>,
    /// The two shapes the connect menu is for.
    pub connect: Option<(ObjectId, ObjectId)>,
    /// What the add menu offers on a view drawn in another notation.
    pub choices: Vec<motif_graffle::native::Choice>,
    /// The next click on the view places this notation's element.
    pub placing_choice: Option<motif_graffle::native::Choice>,
    /// Vendor symbols behind the add menu's Symbols items, by tag: set id
    /// and icon file.
    pub symbols: Vec<(String, String)>,
    /// Symbol sets the add menu offers to turn on, by tag.
    pub symbol_sets: Vec<String>,
    /// The next click on the view places this vendor symbol.
    pub placing_symbol: Option<(String, String)>,
    /// Domain kinds behind the add menu's items, by tag.
    pub domain_choices: Vec<motif_domain::palette::Choice>,
    /// The next click on the view places this domain kind.
    pub placing_domain: Option<motif_domain::palette::Choice>,
    /// The joins the connect menu offers between two domain elements.
    pub domain_offers: Vec<motif_domain::connect::Offer>,
    /// The relationships the connect menu offers in another notation.
    pub line_choices: Vec<motif_graffle::native::Choice>,
    /// Where the context menu was opened, in view coordinates.
    pub menu_at: Option<Point>,
    /// The element being renamed in place, and its field.
    pub rename: Option<(ObjectId, Retained<NSTextField>)>,
    /// A drafted change on the view, waiting for Keep or Discard.
    pub review: bool,
    /// A draft request running in the background.
    pub job: Option<Receiver<Outcome>>,
    /// The last thing described, to start from next time.
    pub last_request: String,
    /// A document import under review.
    pub importing: Option<super::import::Importing>,
    /// A document import running in the background.
    pub import_job: Option<Receiver<super::import::ImportMsg>>,
    /// Whether the running import uses a language model, and why not if
    /// one was wanted.
    pub import_model: bool,
    pub import_note: Option<String>,
}

impl EditState {
    pub fn reset(&mut self) {
        if let Some((_, field)) = self.rename.take() {
            field.removeFromSuperview();
        }
        let last = std::mem::take(&mut self.last_request);
        *self = EditState {
            last_request: last,
            ..EditState::default()
        };
    }
}

#[derive(Clone, Debug)]
pub enum Gesture {
    /// Pressed on a shape; becomes a move if dragged.
    Press {
        shape: ObjectId,
        from: Point,
    },
    Move {
        shape: ObjectId,
        from: Point,
        to: Point,
    },
    Resize {
        shape: ObjectId,
        rect: Rect,
        to: Point,
    },
    Connect {
        shape: ObjectId,
        from: Point,
    },
}

/// How a draft request ended.
pub enum Outcome {
    Draft(Draft),
    /// The model asked a question instead of drafting.
    Question(String),
    Failed(String),
}

// ---------------------------------------------------------------------------
// The draft review bar

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarKey {
    Keep,
    /// Leave out the import's least confident items.
    DropWeak,
    Discard,
    Cancel,
    Answer,
    Close,
}

#[derive(Default)]
pub struct BarState {
    pub title: String,
    pub detail: String,
    pub buttons: Vec<(String, BarKey)>,
    /// Where the buttons were drawn.
    pub hits: Vec<(NSRect, BarKey)>,
}

pub fn paint_bar(state: &mut BarState, bounds: NSRect) {
    let (w, h) = (bounds.size.width, bounds.size.height);
    let card = rounded(rect(6.0, 4.0, w - 12.0, h - 10.0), 12.0);
    fill_with_shadow(&card, theme::WHITE, 0.16, 10.0, 2.0);
    ns(theme::HAIRLINE).setStroke();
    card.setLineWidth(1.0);
    card.stroke();
    draw::text(
        "\u{2726}",
        rect(18.0, 15.0, 20.0, 22.0),
        Style::new(17.0, Weight::Regular, theme::ACCENT),
    );

    state.hits.clear();
    let bst = Style::new(12.5, Weight::Semibold, theme::WHITE).aligned(NSTextAlignment::Center);
    let mut right = w - 20.0;
    for (i, (label, key)) in state.buttons.iter().enumerate().rev() {
        let primary = i == state.buttons.len() - 1;
        let bw = draw::width_of(label, bst) + 28.0;
        let r = rect(right - bw, (h - 6.0) / 2.0 - 13.0, bw, 26.0);
        let pill = rounded(r, 13.0);
        if primary {
            ns(theme::ACCENT).setFill();
            pill.fill();
        } else {
            ns(theme::WHITE).setFill();
            pill.fill();
            ns(theme::HAIRLINE).setStroke();
            pill.stroke();
        }
        let ink = if primary { theme::WHITE } else { theme::INK };
        draw::text(
            label,
            rect(r.origin.x, r.origin.y + 5.0, bw, 16.0),
            Style::new(12.5, Weight::Semibold, ink).aligned(NSTextAlignment::Center),
        );
        state.hits.push((r, *key));
        right -= bw + 8.0;
    }
    let text_w = (right - 48.0).max(80.0);
    draw::text(
        &state.title,
        rect(44.0, 12.0, text_w, 17.0),
        Style::new(13.0, Weight::Semibold, theme::INK),
    );
    draw::text(
        &state.detail,
        rect(44.0, 30.0, text_w, 16.0),
        Style::new(11.5, Weight::Regular, theme::INK2),
    );
}

pub fn bar_hit(state: &BarState, at: NSPoint) -> Option<BarKey> {
    state
        .hits
        .iter()
        .find(|(r, _)| {
            at.x >= r.origin.x
                && at.x <= r.origin.x + r.size.width
                && at.y >= r.origin.y
                && at.y <= r.origin.y + r.size.height
        })
        .map(|(_, k)| *k)
}

// ---------------------------------------------------------------------------
// The API key

/// Keys come from the macOS Keychain, then environment variables such as
/// `ANTHROPIC_API_KEY`.
pub use motif_ai::SystemSecrets as KeychainSecrets;

pub(super) fn snap(v: f64) -> f64 {
    (v / SNAP).round() * SNAP
}

fn dist(a: Point, b: Point) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

fn shifted(r: &Rect, dx: f64, dy: f64) -> Rect {
    Rect {
        x: r.x + dx,
        y: r.y + dy,
        ..*r
    }
}

fn resized(r: &Rect, to: Point) -> Rect {
    Rect {
        w: snap((to.x - r.x).max(40.0)),
        h: snap((to.y - r.y).max(30.0)),
        ..*r
    }
}

/// A vendor's symbols for one type past this many go by its own groups.
const LONG_LIST: usize = 30;

impl Delegate {
    pub(super) fn current_view(&self) -> Option<ObjectId> {
        let ivars = self.ivars();
        ivars
            .current
            .get()
            .and_then(|i| ivars.views.borrow().get(i).cloned())
    }

    /// The selected shape or line on the canvas.
    fn selected_item(&self) -> Option<ObjectId> {
        self.ivars().canvas.borrow().selected.clone()
    }

    /// The topmost shape under a point that shows a model element.
    fn element_box_at(&self, q: Point) -> Option<(ObjectId, Rect)> {
        let c = self.ivars().canvas.borrow();
        let scene = c.scene.as_ref()?;
        scene.items.iter().rev().find_map(|i| match i {
            Item::Box { id, rect: r, .. }
                if q.x >= r.x && q.x <= r.x + r.w && q.y >= r.y && q.y <= r.y + r.h =>
            {
                let d = c.decor.get(id)?;
                (d.concept.is_some() && d.view_ref.is_none()).then(|| (id.clone(), *r))
            }
            _ => None,
        })
    }

    /// The shape under a point that can hold others: a group or an element
    /// (not a junction or a view reference), skipping `except`. As in
    /// Archi, any element can hold others; nesting then asks how they relate.
    fn holder_at(&self, q: Point, except: &HashSet<ObjectId>) -> Option<ObjectId> {
        let c = self.ivars().canvas.borrow();
        let scene = c.scene.as_ref()?;
        scene.items.iter().rev().find_map(|i| match i {
            Item::Box { id, rect: r, .. }
                if !except.contains(id)
                    && q.x >= r.x
                    && q.x <= r.x + r.w
                    && q.y >= r.y
                    && q.y <= r.y + r.h =>
            {
                let d = c.decor.get(id)?;
                let holds = d.kind == Kind::Group
                    || (d.concept.is_some() && d.view_ref.is_none() && d.icon != "Junction");
                holds.then(|| id.clone())
            }
            _ => None,
        })
    }

    /// A shape under a point to put a new element in.
    pub(super) fn container_at(&self, q: Point) -> Option<ObjectId> {
        self.holder_at(q, &HashSet::new())
    }

    /// Where a drag of `moving` dropped at `q` puts them: `Some(holder)`
    /// when that differs from where the dragged shape is now (`None` inside
    /// meaning the view itself), or `None` when they stay where they are.
    fn new_holder(
        &self,
        v: &motif_model::view::View,
        dragged: &ObjectId,
        moving: &[ObjectId],
        q: Point,
    ) -> Option<Option<ObjectId>> {
        // Not into a moving shape or anything inside one.
        let mut except: HashSet<ObjectId> = HashSet::new();
        fn all(o: &motif_model::view::ViewObject, out: &mut HashSet<ObjectId>) {
            out.insert(o.id.clone());
            for c in &o.children {
                all(c, out);
            }
        }
        for o in v.objects() {
            if moving.contains(&o.id) {
                all(o, &mut except);
            }
        }
        let target = self.holder_at(q, &except);
        let now = edit_view::parent_of(v, dragged);
        (target != now).then_some(target)
    }

    /// Apply one edit as an undo step and show the result. A draft under
    /// review is kept once something else is edited.
    pub(super) fn apply_edit(&self, commands: Vec<Command>, select: Option<ObjectId>) -> bool {
        if commands.is_empty() {
            return false;
        }
        self.settle_review(true);
        let result = {
            let mut doc = self.ivars().doc.borrow_mut();
            let Some(doc) = doc.as_mut() else {
                return false;
            };
            doc.apply(&actor(), commands)
        };
        match result {
            Ok(()) => {
                // Test results are for the model as it was.
                self.show_test_result(None);
                self.after_edit(select);
                true
            }
            Err(e) => {
                self.alert("That change could not be made", &e.to_string());
                false
            }
        }
    }

    /// Redraw everything an edit may have changed, selecting `select` (or
    /// keeping the selection if it is still on the view).
    pub(super) fn after_edit(&self, select: Option<ObjectId>) {
        let ivars = self.ivars();
        let keep = select.or_else(|| self.selected_item());
        self.sync_views();
        self.show_location();
        match ivars.current.get() {
            Some(i) => {
                self.render_view(i);
            }
            None => {
                let first = (!ivars.views.borrow().is_empty()).then_some(0);
                if let Some(i) = first {
                    self.show_view(i);
                    self.refresh_guide();
                    return;
                }
                ivars.canvas.borrow_mut().scene = None;
            }
        }
        let still = keep.filter(|id| {
            ivars.canvas.borrow().decor.contains_key(id) || ivars.lines.borrow().contains_key(id)
        });
        self.clicked(still, 1);
        self.refresh_guide();
    }

    /// A press on the canvas in Model mode.
    pub(super) fn edit_press(&self, at: NSPoint, clicks: isize) {
        let ivars = self.ivars();
        self.finish_rename(true);
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.window.makeFirstResponder(Some(&ui.canvas));
        }
        let q = ivars.canvas.borrow().to_scene(at);
        let choice = ivars.edit.borrow_mut().placing_choice.take();
        if let Some(c) = choice {
            ivars.status.borrow_mut().hint = None;
            self.place_choice(&c, q);
            return;
        }
        let symbol = ivars.edit.borrow_mut().placing_symbol.take();
        if let Some((set, file)) = symbol {
            ivars.status.borrow_mut().hint = None;
            self.place_symbol(&set, &file, q);
            return;
        }
        let domain = ivars.edit.borrow_mut().placing_domain.take();
        if let Some(c) = domain {
            ivars.status.borrow_mut().hint = None;
            self.place_domain(&c, q);
            return;
        }
        let placing = ivars.edit.borrow_mut().placing.take();
        if let Some(ty) = placing {
            ivars.status.borrow_mut().hint = None;
            self.place(&ty, q);
            return;
        }
        // An operational scene is a drawing of the view: its elements can be
        // picked, but shapes are moved and joined on the view itself.
        let art = ivars.canvas.borrow().art.is_some();
        // The selection's handles.
        if let Some(sel) = self.selected_item().filter(|_| !art) {
            let (r, element) = {
                let c = ivars.canvas.borrow();
                let element = c
                    .decor
                    .get(&sel)
                    .is_some_and(|d| d.kind == Kind::Element && d.concept.is_some());
                (c.rect_of(&sel), element)
            };
            if let Some(r) = r {
                if element && dist(q, canvas::connect_handle(&r)) <= 10.0 {
                    let from = Point {
                        x: r.x + r.w / 2.0,
                        y: r.y + r.h / 2.0,
                    };
                    ivars.edit.borrow_mut().gesture = Some(Gesture::Connect { shape: sel, from });
                    return;
                }
                if dist(q, canvas::resize_handle(&r)) <= 7.0 {
                    ivars.edit.borrow_mut().gesture = Some(Gesture::Resize {
                        shape: sel,
                        rect: r,
                        to: q,
                    });
                    return;
                }
            }
        }
        let hit = ivars.canvas.borrow().hit(at);
        // Shift-click adds a shape to the selection or takes it out; a
        // press on a shape already selected keeps the rest selected so
        // they move together.
        let shift = NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift);
        let (boxed, primary, in_also) = {
            let c = ivars.canvas.borrow();
            let boxed = hit.as_ref().is_some_and(|h| c.decor.contains_key(h));
            let primary = c.selected.clone();
            let in_also = hit.as_ref().is_some_and(|h| c.also.contains(h));
            (boxed, primary, in_also)
        };
        if let (true, Some(h)) = (
            shift && boxed && primary.is_some() && clicks < 2,
            hit.clone(),
        ) {
            {
                let mut c = ivars.canvas.borrow_mut();
                if in_also {
                    c.also.retain(|x| *x != h);
                } else if primary.as_ref() == Some(&h) {
                    // Taking out the first: the next one leads.
                    let next = (!c.also.is_empty()).then(|| c.also.remove(0));
                    c.selected = next;
                } else {
                    c.also.push(h);
                }
            }
            self.after_selection();
            return;
        }
        let keep = if let (true, Some(h)) = (in_also, hit.clone()) {
            let mut c = ivars.canvas.borrow_mut();
            c.also.retain(|x| *x != h);
            if let Some(p) = primary.clone() {
                c.also.push(p);
            }
            Some(std::mem::take(&mut c.also))
        } else if hit.is_some() && hit == primary {
            Some(ivars.canvas.borrow().also.clone())
        } else {
            None
        };
        ivars.canvas.borrow_mut().also.clear();
        self.clicked(hit.clone(), clicks);
        if let Some(keep) = keep {
            ivars.canvas.borrow_mut().also = keep;
        }
        self.after_selection();
        let Some(hit) = hit else { return };
        if art {
            return;
        }
        let (is_box, renamable) = {
            let c = ivars.canvas.borrow();
            match c.decor.get(&hit) {
                Some(d) => (true, d.concept.is_some() && d.view_ref.is_none()),
                None => (c.rect_of(&hit).is_some(), false),
            }
        };
        if clicks >= 2 {
            if renamable {
                self.start_rename(&hit);
            }
            return;
        }
        if is_box {
            ivars.edit.borrow_mut().gesture = Some(Gesture::Press {
                shape: hit,
                from: q,
            });
        }
    }

    /// The mouse dragged to `at` on the canvas.
    pub(super) fn edit_move(&self, at: NSPoint) {
        let ivars = self.ivars();
        if ivars.lens.borrow().is_some() {
            return;
        }
        let q = ivars.canvas.borrow().to_scene(at);
        let gesture = ivars.edit.borrow().gesture.clone();
        let Some(gesture) = gesture else { return };
        let (next, feedback) = match gesture {
            Gesture::Press { shape, from } => {
                if dist(q, from) < SLOP {
                    return;
                }
                let fb = self.move_outlines(&shape, q.x - from.x, q.y - from.y);
                (Gesture::Move { shape, from, to: q }, fb)
            }
            Gesture::Move { shape, from, .. } => {
                let (dx, dy) = (snap(q.x - from.x), snap(q.y - from.y));
                let fb = self.move_outlines(&shape, dx, dy);
                (Gesture::Move { shape, from, to: q }, fb)
            }
            Gesture::Resize { shape, rect: r, .. } => (
                Gesture::Resize {
                    shape,
                    rect: r,
                    to: q,
                },
                Some(Feedback::Outlines(vec![resized(&r, q)])),
            ),
            Gesture::Connect { shape, from, .. } => {
                let target = self
                    .element_box_at(q)
                    .filter(|(id, _)| *id != shape)
                    .map(|(_, r)| r);
                (
                    Gesture::Connect { shape, from },
                    Some(Feedback::Rubber {
                        from,
                        to: q,
                        target,
                    }),
                )
            }
        };
        ivars.edit.borrow_mut().gesture = Some(next);
        ivars.canvas.borrow_mut().feedback = feedback.unwrap_or_default();
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.canvas.redraw();
        }
    }

    /// The shapes a drag of `shape` moves: the whole selection when it is
    /// part of it.
    fn moving(&self, shape: &ObjectId) -> Vec<ObjectId> {
        let all = self.selection_shapes();
        if all.contains(shape) {
            all
        } else {
            vec![shape.clone()]
        }
    }

    fn move_outlines(&self, shape: &ObjectId, dx: f64, dy: f64) -> Option<Feedback> {
        let c = self.ivars().canvas.borrow();
        let outlines: Vec<Rect> = self
            .moving(shape)
            .iter()
            .filter_map(|s| c.rect_of(s))
            .map(|r| shifted(&r, dx, dy))
            .collect();
        (!outlines.is_empty()).then_some(Feedback::Outlines(outlines))
    }

    /// The mouse was released at `at` on the canvas.
    pub(super) fn edit_release(&self, at: NSPoint) {
        let ivars = self.ivars();
        let gesture = ivars.edit.borrow_mut().gesture.take();
        ivars.canvas.borrow_mut().feedback = Feedback::None;
        let Some(gesture) = gesture else { return };
        let Some(view) = self.current_view() else {
            return;
        };
        let q = ivars.canvas.borrow().to_scene(at);
        let a = actor();
        // Shapes dragged into another shape, to ask how they relate.
        let mut nested_into: Option<Vec<ObjectId>> = None;
        let built = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            match &gesture {
                Gesture::Press { .. } => None,
                Gesture::Move { shape, from, to } => {
                    let (dx, dy) = (snap(to.x - from.x), snap(to.y - from.y));
                    let moving = self.moving(shape);
                    let into = model
                        .view(&a, &view)
                        .ok()
                        .and_then(|v| self.new_holder(v, shape, &moving, q));
                    match into {
                        Some(into) => {
                            nested_into = into.as_ref().map(|_| moving.clone());
                            Some(edit_view::move_into(
                                model,
                                &a,
                                &view,
                                &moving,
                                dx,
                                dy,
                                into.as_ref(),
                            ))
                        }
                        None => (dx != 0.0 || dy != 0.0)
                            .then(|| edit_view::move_shapes(model, &a, &view, &moving, dx, dy)),
                    }
                }
                Gesture::Resize { shape, rect: r, to } => {
                    let n = resized(r, *to);
                    Some(edit_view::set_bounds(
                        model,
                        &a,
                        &view,
                        shape,
                        ViewPoint { x: r.x, y: r.y },
                        n.w,
                        n.h,
                    ))
                }
                Gesture::Connect { .. } => None,
            }
        };
        if let Gesture::Connect { shape, .. } = gesture {
            if let Some(ui) = ivars.ui.borrow().as_ref() {
                ui.canvas.redraw();
            }
            let target = self.element_box_at(q).filter(|(id, _)| *id != shape);
            match target {
                Some((t, _)) => self.offer_relationships(&view, &shape, &t, at),
                None => {
                    // Released on empty space or itself: nothing to connect.
                }
            }
            return;
        }
        match built {
            Some(Ok(cmds)) => {
                if self.apply_edit(cmds, None) {
                    if let Some(shapes) = nested_into {
                        let pairs = self.unrelated_children(&shapes);
                        self.offer_nesting(pairs);
                    }
                }
            }
            Some(Err(e)) => self.alert("That change could not be made", &e.to_string()),
            None => {
                if let Some(ui) = ivars.ui.borrow().as_ref() {
                    ui.canvas.redraw();
                }
            }
        }
    }

    pub(super) fn cancel_gesture(&self) {
        let ivars = self.ivars();
        {
            let mut e = ivars.edit.borrow_mut();
            e.gesture = None;
            e.placing = None;
            e.placing_choice = None;
            e.placing_symbol = None;
            e.placing_domain = None;
        }
        ivars.status.borrow_mut().hint = None;
        ivars.canvas.borrow_mut().feedback = Feedback::None;
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.canvas.redraw();
            ui.status.redraw();
        }
    }

    /// Pop up the relationship types ArchiMate allows between two shapes.
    fn offer_relationships(&self, view: &ObjectId, s: &ObjectId, t: &ObjectId, at: NSPoint) {
        if self.view_notation() != Notation::Own {
            return self.offer_native_relationships(s, t, at);
        }
        if self.offer_domain_joins(s, t, at) {
            return;
        }
        let ivars = self.ivars();
        let a = actor();
        let (legal, names) = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let legal = edit_view::legal_between_shapes(model, &a, view, s, t).unwrap_or_default();
            let name = |shape: &ObjectId| {
                let c = ivars.canvas.borrow();
                c.decor
                    .get(shape)
                    .and_then(|d| d.concept.as_ref())
                    .and_then(|id| model.get(&a, id).ok())
                    .map(|c| (c.name.clone(), theme::type_label(c.ty.local_name())))
                    .unwrap_or_default()
            };
            (legal, (name(s), name(t)))
        };
        if legal.is_empty() {
            self.alert(
                "ArchiMate allows no relationship here",
                &format!(
                    "Nothing can go from {} ({}) to {} ({}).",
                    (names.0).0,
                    (names.0).1,
                    (names.1).0,
                    (names.1).1
                ),
            );
            return;
        }
        // Only one relationship is allowed: draw it straight away.
        if let [only] = legal.as_slice() {
            self.connect_as(view, s, t, only);
            return;
        }
        let mtm = self.mtm();
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Relationship"));
        menu.setAutoenablesItems(false);
        let title = format!("{} \u{2192} {}", (names.0).0, (names.1).0);
        let head = NSMenuItem::new(mtm);
        head.setTitle(&NSString::from_str(&title));
        head.setEnabled(false);
        menu.addItem(&head);
        for (i, ty) in legal.iter().enumerate() {
            let item = self.menu_item(&theme::relation_label(ty.local_name()), sel!(connectWith:));
            item.setTag(i as isize);
            menu.addItem(&item);
        }
        {
            let mut e = ivars.edit.borrow_mut();
            e.legal = legal;
            e.connect = Some((s.clone(), t.clone()));
        }
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&ui.canvas));
        }
    }

    /// The connect menu's choice.
    pub(super) fn connect_with(&self, tag: isize) {
        let ivars = self.ivars();
        let (pair, ty) = {
            let mut e = ivars.edit.borrow_mut();
            (e.connect.take(), e.legal.get(tag as usize).cloned())
        };
        let (Some((s, t)), Some(ty), Some(view)) = (pair, ty, self.current_view()) else {
            return;
        };
        self.connect_as(&view, &s, &t, &ty);
    }

    /// Draw a relationship of type `ty` from shape `s` to shape `t`.
    fn connect_as(&self, view: &ObjectId, s: &ObjectId, t: &ObjectId, ty: &TypeRef) {
        let ivars = self.ivars();
        ivars.work.borrow_mut().relation_ty = Some(theme::relation_label(ty.local_name()));
        let (view, s, t) = (view.clone(), s.clone(), t.clone());
        let made = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            edit_view::connect(doc.model(), &actor(), &view, &s, &t, ty)
        };
        match made {
            Ok(c) => {
                self.apply_edit(c.commands, Some(c.line));
            }
            Err(e) => self.alert("That relationship could not be drawn", &e.to_string()),
        }
    }

    /// Place a new element of type `ty` centred on `q`.
    fn place(&self, ty: &TypeRef, q: Point) {
        let Some(view) = self.current_view() else {
            return;
        };
        let (w, h) = edit_view::DEFAULT_SIZE;
        let at = ViewPoint {
            x: snap(q.x - w as f64 / 2.0),
            y: snap(q.y - h as f64 / 2.0),
        };
        let parent = self.container_at(q);
        let name = theme::type_label(ty.local_name());
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            // The swatch remembers the last type placed.
            self.ivars().work.borrow_mut().element_ty = Some((
                name.clone(),
                theme::swatch_for(doc.model().registry(), ty, None),
            ));
            edit_view::add_element(doc.model(), &actor(), &view, ty, &name, at, parent.as_ref())
        };
        match made {
            Ok(placed) => {
                let shape = placed.shape.clone();
                if self.apply_edit(placed.commands, Some(shape.clone())) {
                    if parent.is_some() {
                        let pairs = self.unrelated_children(std::slice::from_ref(&shape));
                        self.offer_nesting(pairs);
                    }
                    self.start_rename(&shape);
                }
            }
            Err(e) => self.alert("That element could not be added", &e.to_string()),
        }
    }

    /// The add menu's choice: place at the context menu's point, or wait
    /// for a click on the view.
    pub(super) fn add_type(&self, tag: isize) {
        let ivars = self.ivars();
        let (ty, at) = {
            let mut e = ivars.edit.borrow_mut();
            (e.types.get(tag as usize).cloned(), e.menu_at.take())
        };
        let Some(ty) = ty else { return };
        if self.current_view().is_none() || ivars.lens.borrow().is_some() {
            return;
        }
        match at {
            Some(q) => self.place(&ty, q),
            None => {
                ivars.status.borrow_mut().hint = Some(format!(
                    "Click on the view to place a {}. Esc cancels.",
                    theme::type_label(ty.local_name())
                ));
                ivars.edit.borrow_mut().placing = Some(ty);
                if let Some(ui) = ivars.ui.borrow().as_ref() {
                    ui.status.redraw();
                    ui.window.makeFirstResponder(Some(&ui.canvas));
                }
            }
        }
    }

    /// The notation the open view is drawn in.
    pub(super) fn view_notation(&self) -> Notation {
        let Some(id) = self.current_view() else {
            return Notation::Own;
        };
        let doc = self.ivars().doc.borrow();
        doc.as_ref()
            .and_then(|d| d.model().view(&actor(), &id).ok())
            .map_or(Notation::Own, Notation::of)
    }

    /// What a view drawn in C4, SysML, UML or OmniGraffle offers to add.
    fn native_choices(&self) -> Option<Vec<motif_graffle::native::Group>> {
        let n = self.view_notation();
        let doc = self.ivars().doc.borrow();
        motif_graffle::native::element_choices(n, doc.as_ref()?.model(), &actor())
    }

    /// Add the palette choices named in `names` (";"-separated), for
    /// snapshots.
    pub(super) fn scripted_add(&self, names: &str) {
        let all: Vec<_> = self
            .native_choices()
            .unwrap_or_default()
            .into_iter()
            .flat_map(|g| g.choices)
            .collect();
        for (i, name) in names.split(';').map(str::trim).enumerate() {
            match all
                .iter()
                .find(|c| short_label(&c.label).eq_ignore_ascii_case(name))
            {
                Some(c) => self.place_choice(
                    c,
                    Point {
                        x: 100.0 + 160.0 * i as f64,
                        y: -80.0,
                    },
                ),
                None => eprintln!("Motif: MOTIF_ADD_NATIVE: the palette has no {name:?}"),
            }
        }
        self.finish_rename(true);
    }

    /// The add menu's choice in another notation.
    pub(super) fn add_native(&self, tag: isize) {
        let ivars = self.ivars();
        let (choice, at) = {
            let mut e = ivars.edit.borrow_mut();
            (e.choices.get(tag as usize).cloned(), e.menu_at.take())
        };
        let Some(choice) = choice else { return };
        if self.current_view().is_none() || ivars.lens.borrow().is_some() {
            return;
        }
        match at {
            Some(q) => self.place_choice(&choice, q),
            None => {
                ivars.status.borrow_mut().hint = Some(format!(
                    "Click on the view to place a {}. Esc cancels.",
                    short_label(&choice.label)
                ));
                ivars.edit.borrow_mut().placing_choice = Some(choice);
                if let Some(ui) = ivars.ui.borrow().as_ref() {
                    ui.status.redraw();
                    ui.window.makeFirstResponder(Some(&ui.canvas));
                }
            }
        }
    }

    /// Place a new element chosen in another notation, centred on `q`. It
    /// goes into the model in the model's language, keeping its native
    /// type, and its shape keeps any look the notation gave it.
    fn place_choice(&self, choice: &motif_graffle::native::Choice, q: Point) {
        let Some(view) = self.current_view() else {
            return;
        };
        let (w, h) = edit_view::DEFAULT_SIZE;
        let at = ViewPoint {
            x: snap(q.x - w as f64 / 2.0),
            y: snap(q.y - h as f64 / 2.0),
        };
        let parent = self.container_at(q);
        let mut element = choice.made.clone();
        element.id = ObjectId::new();
        element.name = short_label(&choice.label).to_string();
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            doc.model()
                .view(&actor(), &view)
                .ok()
                .cloned()
                .map(|mut v| {
                    edit_view::put_shape(&mut v, &element.id, at, (w, h), parent.as_ref()).map(
                        |shape| {
                            if let Some(o) = v.object_mut(&shape) {
                                o.features.extend(choice.look.iter().cloned());
                            }
                            (v, shape)
                        },
                    )
                })
        };
        match made {
            Some(Ok((v, shape))) => {
                let commands = vec![
                    Command::Create(Box::new(element)),
                    Command::ReplaceView(Box::new(v)),
                ];
                if self.apply_edit(commands, Some(shape.clone())) {
                    if parent.is_some() {
                        let pairs = self.unrelated_children(std::slice::from_ref(&shape));
                        self.offer_nesting(pairs);
                    }
                    self.start_rename(&shape);
                }
            }
            Some(Err(e)) => self.alert("That element could not be added", &e.to_string()),
            None => {}
        }
    }

    /// Pop up the relationships the view's notation offers between two
    /// shapes, each one the model's language allows.
    fn offer_native_relationships(&self, s: &ObjectId, t: &ObjectId, at: NSPoint) {
        let ivars = self.ivars();
        let n = self.view_notation();
        let concept = |shape: &ObjectId| {
            ivars
                .canvas
                .borrow()
                .decor
                .get(shape)
                .and_then(|d| d.concept.clone())
        };
        let (Some(cs), Some(ct)) = (concept(s), concept(t)) else {
            return;
        };
        let choices = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_graffle::native::relationship_choices(n, doc.model(), &actor(), &cs, &ct)
                .unwrap_or_default()
        };
        if choices.is_empty() {
            self.alert(
                &format!("{} offers no relationship here", n.label()),
                "Nothing these two can be joined by is allowed in the model.",
            );
            return;
        }
        {
            let mut e = ivars.edit.borrow_mut();
            e.line_choices = choices.clone();
            e.connect = Some((s.clone(), t.clone()));
        }
        if let [only] = choices.as_slice() {
            return self.connect_native(0, only.clone());
        }
        let mtm = self.mtm();
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Relationship"));
        for (i, c) in choices.iter().enumerate() {
            let item = self.menu_item(&c.label, sel!(connectNative:));
            item.setTag(i as isize);
            menu.addItem(&item);
        }
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&ui.canvas));
        }
    }

    /// The native connect menu's choice.
    pub(super) fn connect_native_tag(&self, tag: isize) {
        let c = self
            .ivars()
            .edit
            .borrow()
            .line_choices
            .get(tag as usize)
            .cloned();
        if let Some(c) = c {
            self.connect_native(tag, c);
        }
    }

    fn connect_native(&self, _tag: isize, choice: motif_graffle::native::Choice) {
        let ivars = self.ivars();
        let pair = ivars.edit.borrow_mut().connect.take();
        let (Some((s, t)), Some(view)) = (pair, self.current_view()) else {
            return;
        };
        let source_concept = ivars
            .canvas
            .borrow()
            .decor
            .get(&s)
            .and_then(|d| d.concept.clone());
        let mut rel = choice.made.clone();
        rel.id = ObjectId::new();
        // Draw from the shape showing the relationship's source.
        let forward = rel
            .endpoints
            .as_ref()
            .is_some_and(|e| Some(&e.source) == source_concept.as_ref());
        let (from, to) = if forward { (s, t) } else { (t, s) };
        let made = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            doc.model()
                .view(&actor(), &view)
                .ok()
                .cloned()
                .map(|mut v| {
                    edit_view::put_line(&mut v, &from, &to, &rel.id).map(|line| {
                        if let Some(o) = v.object_mut(&from) {
                            if let Some(c) = o.connections.iter_mut().find(|c| c.id == line) {
                                let mut look = choice.look.clone();
                                if !forward {
                                    // The look was for the line as drawn.
                                    for p in &mut look {
                                        p.key = match p.key.as_str() {
                                            k if k == motif_render::notation::keys::HEAD => {
                                                motif_render::notation::keys::TAIL.into()
                                            }
                                            k if k == motif_render::notation::keys::TAIL => {
                                                motif_render::notation::keys::HEAD.into()
                                            }
                                            k => k.into(),
                                        };
                                    }
                                }
                                c.features.extend(look);
                            }
                        }
                        (v, line)
                    })
                })
        };
        match made {
            Some(Ok((v, line))) => {
                self.apply_edit(
                    vec![
                        Command::Create(Box::new(rel)),
                        Command::ReplaceView(Box::new(v)),
                    ],
                    Some(line),
                );
            }
            Some(Err(e)) => self.alert("That relationship could not be drawn", &e.to_string()),
            None => {}
        }
    }

    pub(super) fn menu_item(
        &self,
        title: &str,
        action: objc2::runtime::Sel,
    ) -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm()),
                &NSString::from_str(title),
                Some(action),
                ns_string!(""),
            )
        };
        unsafe { item.setTarget(Some(self)) };
        item
    }

    /// Every element type, one submenu per ArchiMate layer.
    pub(super) fn types_menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Add Element"));
        if let Some(native) = self.native_choices() {
            let mut all = vec![];
            for g in native {
                let sub = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(&g.name));
                for c in g.choices {
                    let item = self.menu_item(&c.label, sel!(addNativeChoice:));
                    item.setTag(all.len() as isize);
                    sub.addItem(&item);
                    all.push(c);
                }
                let holder = NSMenuItem::new(mtm);
                holder.setTitle(&NSString::from_str(&g.name));
                holder.setSubmenu(Some(&sub));
                menu.addItem(&holder);
            }
            self.ivars().edit.borrow_mut().choices = all;
            return menu;
        }
        // One structure everywhere: layer, then ArchiMate type, then the
        // plain type, then a shelf per technology domain holding its
        // vendorless kinds and then each vendor's symbols.
        let types_into = menu.clone();
        let groups = {
            let doc = self.ivars().doc.borrow();
            match doc.as_ref() {
                Some(d) => palette::element_types(d.model().registry()),
                None => palette::element_types(&motif_archimate::registry()),
            }
        };
        let mut types = vec![];
        let mut symbols: Vec<(String, String)> = vec![];
        let mut choices: Vec<motif_domain::palette::Choice> = vec![];
        let pro = self.pro();
        // In pictures, each type shows the picture it will be drawn with:
        // picking one still creates an element of that type.
        let shown = self.shown_as();
        let pictures = shown == motif_model::view::Representation::Pictures;
        // Symbols are pictures: showing pictures, the menu also holds the
        // ticked vendor and domain symbol sets' pictures, each under the
        // type it makes; in notation, no vendor symbols at all.
        let domain = pictures;
        let view_packs = self
            .current_view_clone()
            .map(|v| v.packs)
            .unwrap_or_default();
        let images = self.ivars().images.borrow();
        let ticked: Vec<String> = images
            .specialised_of(&view_packs)
            .iter()
            .map(|p| p.id().to_string())
            .collect();
        // Vendor symbols the app has pictures for, filed by type.
        let filed: Vec<&motif_domain::symbols::Filed> = motif_domain::symbols::filed()
            .iter()
            .filter(|f| domain && images.pack(&f.set).is_some() && ticked.contains(&f.set))
            .collect();
        // Shelves in the core metamodel's order of technology domains.
        let shelf_rank = |d: &str| {
            motif_core::DOMAINS
                .iter()
                .position(|x| x.id == d)
                .unwrap_or(usize::MAX)
        };
        for g in groups {
            // The view's viewpoint cuts the palette to the types it shows.
            let allowed: Vec<_> = g
                .types
                .into_iter()
                .filter(|t| self.palette_allows(t))
                .collect();
            if allowed.is_empty() {
                continue;
            }
            let sub = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(g.name));
            for ty in allowed {
                let label = theme::type_label(ty.local_name());
                let plain = |title: &str| {
                    let item = self.menu_item(title, sel!(addElementType:));
                    if pictures {
                        if let Some(img) = self
                            .type_picture(&ty)
                            .and_then(|h| super::pictures::menu_image(&h))
                        {
                            item.setImage(Some(&img));
                        }
                    }
                    item.setTag(types.len() as isize);
                    item
                };
                // Every symbol sits under the ArchiMate type it makes:
                // the plain type first, then a shelf per domain
                // (Networking, Virtualisation...), then each vendor.
                let mut mine: Vec<&motif_domain::symbols::Filed> = filed
                    .iter()
                    .copied()
                    .filter(|f| f.archimate == ty.local_name())
                    .collect();
                // The domain kinds this type makes, vendorless.
                let kinds: Vec<(&motif_domain::Domain, &motif_domain::Kind)> =
                    motif_domain::builtin()
                        .iter()
                        .flat_map(|d| d.kinds.iter().map(move |k| (d, k)))
                        .filter(|(_, k)| !k.is_abstract && k.archimate == ty.local_name())
                        .collect();
                if mine.is_empty() && kinds.is_empty() {
                    sub.addItem(&plain(&label));
                    types.push(ty);
                    continue;
                }
                mine.sort_by(|a, b| {
                    (shelf_rank(a.domain), &a.shelf, &a.vendor, &a.caption).cmp(&(
                        shelf_rank(b.domain),
                        &b.shelf,
                        &b.vendor,
                        &b.caption,
                    ))
                });
                // Shelves: every domain with a kind or a symbol here, in the
                // core's order, then General and Logos.
                let mut shelves: Vec<(usize, String, &str)> = vec![];
                for (d, _) in &kinds {
                    let sh = motif_domain::symbols::shelf(&d.id);
                    if !shelves.iter().any(|x| x.1 == sh) {
                        shelves.push((shelf_rank(&d.id), sh, d.id.as_str()));
                    }
                }
                for f in &mine {
                    if !shelves.iter().any(|x| x.1 == f.shelf) {
                        shelves.push((shelf_rank(f.domain), f.shelf.clone(), f.domain));
                    }
                }
                shelves.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
                let typed = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(&label));
                typed.addItem(&plain(&format!("{label} (ArchiMate)")));
                types.push(ty);
                typed.addItem(&NSMenuItem::separatorItem(mtm));
                for (_, shelf, dom) in &shelves {
                    let shelf_menu =
                        NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(shelf));
                    // Vendorless first: the domain's own kinds.
                    let own: Vec<_> = kinds
                        .iter()
                        .filter(|(d, _)| !dom.is_empty() && d.id == *dom)
                        .collect();
                    for (d, k) in &own {
                        let c = motif_domain::palette::Choice::of(d, k);
                        let title = if pro {
                            format!("{}  \u{2014}  {}", c.label, c.pro_label())
                        } else {
                            c.label.clone()
                        };
                        let item = self.menu_item(&title, sel!(addDomainChoice:));
                        item.setToolTip(Some(&NSString::from_str(&c.meaning)));
                        item.setTag(choices.len() as isize);
                        shelf_menu.addItem(&item);
                        choices.push(c);
                    }
                    let vendors: Vec<&motif_domain::symbols::Filed> =
                        mine.iter().copied().filter(|f| &f.shelf == shelf).collect();
                    if !own.is_empty() && !vendors.is_empty() {
                        shelf_menu.addItem(&NSMenuItem::separatorItem(mtm));
                    }
                    let mut i = 0;
                    while i < vendors.len() {
                        let vendor = &vendors[i].vendor;
                        let from = i;
                        while i < vendors.len() && &vendors[i].vendor == vendor {
                            i += 1;
                        }
                        let one = &vendors[from..i];
                        let mut symbol_item = |f: &motif_domain::symbols::Filed, title: &str| {
                            let item = self.menu_item(title, sel!(addSymbol:));
                            let file = format!("images/{}.svg", f.file);
                            if let Some(img) = images
                                .data_uri(&f.set, &file)
                                .and_then(|h| super::pictures::menu_image(&h))
                            {
                                item.setImage(Some(&img));
                            }
                            item.setTag(symbols.len() as isize);
                            symbols.push((f.set.clone(), f.file.clone()));
                            item
                        };
                        // A logo is its own vendor: placed straight from here.
                        if one.len() == 1 && one[0].caption == one[0].vendor {
                            shelf_menu.addItem(&symbol_item(one[0], vendor));
                            continue;
                        }
                        let vendor_menu =
                            NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(vendor));
                        // A long list goes by the vendor's own groups, or
                        // by kind (Router, Switch) when the vendor has none.
                        let by_group = {
                            let mut g: Vec<&str> = one.iter().map(|f| f.group.as_str()).collect();
                            g.sort();
                            g.dedup();
                            g.len() > 1
                        };
                        let key = |f: &motif_domain::symbols::Filed| -> String {
                            if by_group {
                                f.group.clone()
                            } else {
                                f.kind.clone()
                            }
                        };
                        let mut groups: Vec<String> = one.iter().map(|f| key(f)).collect();
                        groups.sort();
                        groups.dedup();
                        // "Other" last.
                        if let Some(i) = groups.iter().position(String::is_empty) {
                            let e = groups.remove(i);
                            groups.push(e);
                        }
                        if one.len() > LONG_LIST && groups.len() > 1 {
                            for g in groups {
                                let title = if g.is_empty() { "Other" } else { g.as_str() };
                                let gm = NSMenu::initWithTitle(
                                    NSMenu::alloc(mtm),
                                    &NSString::from_str(title),
                                );
                                for f in one.iter().filter(|f| key(f) == g) {
                                    gm.addItem(&symbol_item(f, &f.caption));
                                }
                                let holder = NSMenuItem::new(mtm);
                                holder.setTitle(&NSString::from_str(title));
                                holder.setSubmenu(Some(&gm));
                                vendor_menu.addItem(&holder);
                            }
                        } else {
                            for f in one {
                                vendor_menu.addItem(&symbol_item(f, &f.caption));
                            }
                        }
                        let holder = NSMenuItem::new(mtm);
                        holder.setTitle(&NSString::from_str(vendor));
                        holder.setSubmenu(Some(&vendor_menu));
                        shelf_menu.addItem(&holder);
                    }
                    let holder = NSMenuItem::new(mtm);
                    holder.setTitle(&NSString::from_str(shelf));
                    holder.setSubmenu(Some(&shelf_menu));
                    typed.addItem(&holder);
                }
                let holder = NSMenuItem::new(mtm);
                holder.setTitle(&NSString::from_str(&label));
                holder.setSubmenu(Some(&typed));
                sub.addItem(&holder);
            }
            if sub.numberOfItems() == 0 {
                continue;
            }
            let holder = NSMenuItem::new(mtm);
            holder.setTitle(&NSString::from_str(g.name));
            holder.setSubmenu(Some(&sub));
            types_into.addItem(&holder);
        }
        // Showing pictures, a model can be built from the pictures alone:
        // every picture of the ticked general packs, each making the typed
        // element it draws. Vendor symbols sit under their types above.
        if pictures {
            let general: Vec<&motif_pack::Pack> = images
                .chosen(&view_packs)
                .into_iter()
                .filter(|p| !p.manifest.specialised)
                .collect();
            let shelf = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Pictures"));
            for pack in general {
                let ids = [pack.id().to_string()];
                let mut entries: Vec<motif_pack::PaletteEntry> = images
                    .palette(&ids)
                    .into_iter()
                    .filter(|e| self.palette_allows(e.ty))
                    .collect();
                if entries.is_empty() {
                    continue;
                }
                entries.sort_by_key(|e| e.label().to_lowercase());
                let pm = NSMenu::initWithTitle(
                    NSMenu::alloc(mtm),
                    &NSString::from_str(&pack.manifest.name),
                );
                for e in entries {
                    let item = self.menu_item(&e.label(), sel!(addSymbol:));
                    if let Some(img) = images
                        .data_uri(e.pack, e.file)
                        .and_then(|h| super::pictures::menu_image(&h))
                    {
                        item.setImage(Some(&img));
                    }
                    item.setToolTip(Some(&NSString::from_str(&format!(
                        "Adds a {}",
                        theme::type_label(e.ty.local_name())
                    ))));
                    item.setTag(symbols.len() as isize);
                    symbols.push((e.pack.to_string(), e.file.to_string()));
                    pm.addItem(&item);
                }
                let holder = NSMenuItem::new(mtm);
                holder.setTitle(&NSString::from_str(&pack.manifest.name));
                holder.setSubmenu(Some(&pm));
                shelf.addItem(&holder);
            }
            if shelf.numberOfItems() > 0 {
                let holder = NSMenuItem::new(mtm);
                holder.setTitle(ns_string!("Pictures"));
                holder.setSubmenu(Some(&shelf));
                types_into.insertItem_atIndex(&NSMenuItem::separatorItem(mtm), 0);
                types_into.insertItem_atIndex(&holder, 0);
            }
        }
        drop(images);
        {
            let mut e = self.ivars().edit.borrow_mut();
            e.types = types;
            e.symbols = symbols;
            e.domain_choices = choices;
        }
        menu
    }

    /// Turn a symbol set on for the open view.
    pub(super) fn turn_on_symbols(&self, tag: isize) {
        let id = self
            .ivars()
            .edit
            .borrow()
            .symbol_sets
            .get(tag as usize)
            .cloned();
        if let Some(id) = id {
            self.toggle_pack(&id);
        }
    }

    /// The add menu's vendor symbol: place at the context menu's point, or
    /// wait for a click on the view.
    pub(super) fn add_symbol(&self, tag: isize) {
        let ivars = self.ivars();
        let (symbol, at) = {
            let mut e = ivars.edit.borrow_mut();
            (e.symbols.get(tag as usize).cloned(), e.menu_at.take())
        };
        let Some((set, file)) = symbol else { return };
        if self.current_view().is_none() || ivars.lens.borrow().is_some() {
            return;
        }
        // The view draws the vendor's symbols from now on.
        let on = {
            let packs = self
                .current_view_clone()
                .map(|v| v.packs)
                .unwrap_or_default();
            ivars
                .images
                .borrow()
                .chosen(&packs)
                .iter()
                .any(|p| p.id() == set)
        };
        if !on {
            self.toggle_pack(&set);
        }
        match at {
            Some(q) => self.place_symbol(&set, &file, q),
            None => {
                let caption = motif_infra::icons::Icons::set(&set)
                    .and_then(|s| s.get(&file).map(|i| i.caption.clone()))
                    .or_else(|| {
                        let images = ivars.images.borrow();
                        let label = images
                            .palette(std::slice::from_ref(&set))
                            .into_iter()
                            .find(|e| e.file == file)
                            .map(|e| e.label());
                        label
                    })
                    .unwrap_or_default();
                ivars.status.borrow_mut().hint = Some(format!(
                    "Click on the view to place a {caption}. Esc cancels."
                ));
                ivars.edit.borrow_mut().placing_symbol = Some((set, file));
                if let Some(ui) = ivars.ui.borrow().as_ref() {
                    ui.status.redraw();
                    ui.window.makeFirstResponder(Some(&ui.canvas));
                }
            }
        }
    }

    /// Place a picture centred on `q`, from a vendor symbol set (`file` is
    /// the icon's name) or any other picture pack (`file` is the pack's
    /// file): a typed element (the picture's type and specialisation, its
    /// domain kind where it has one, and the picture as its identity),
    /// drawn the way the view shows things.
    pub(super) fn place_symbol(&self, set: &str, file: &str, q: Point) {
        let Some(view) = self.current_view() else {
            return;
        };
        let (w, h) = edit_view::DEFAULT_SIZE;
        let at = ViewPoint {
            x: snap(q.x - w as f64 / 2.0),
            y: snap(q.y - h as f64 / 2.0),
        };
        let parent = self.container_at(q);
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            // A vendor symbol of a domain kind (a Cisco router) is that
            // kind, with the product kept beside it.
            let symbol = {
                let images = self.ivars().images.borrow();
                let entry = images
                    .palette(&[set.to_string()])
                    .into_iter()
                    .find(|e| e.file == file || e.file == format!("images/{file}.svg"));
                match entry {
                    Some(e) => motif_domain::symbols::from_picture(doc.model().meta(), &e),
                    None => return,
                }
            };
            doc.model()
                .view(&actor(), &view)
                .ok()
                .cloned()
                .map(|mut v| {
                    // The symbol is the element's identity (its icon and
                    // kind), not the shape's look: the view shows it as a
                    // symbol, in its notation, or as a picture.
                    edit_view::put_shape(&mut v, &symbol.element.id, at, (w, h), parent.as_ref())
                        .map(|shape| (v, shape, symbol))
                })
        };
        match made {
            Some(Ok((v, shape, symbol))) => {
                let mut commands = vec![];
                if let Some(meta) = symbol.meta {
                    commands.push(Command::SetMeta(Box::new(meta)));
                }
                commands.push(Command::Create(Box::new(symbol.element)));
                commands.push(Command::ReplaceView(Box::new(v)));
                if self.apply_edit(commands, Some(shape.clone())) {
                    if parent.is_some() {
                        let pairs = self.unrelated_children(std::slice::from_ref(&shape));
                        self.offer_nesting(pairs);
                    }
                    self.start_rename(&shape);
                }
            }
            Some(Err(e)) => self.alert("That symbol could not be added", &e.to_string()),
            None => {}
        }
    }

    /// `MOTIF_SYMBOLS=<set>/<file>[;...]` turns the sets on for the open
    /// view and places those symbols in a row, for snapshots.
    pub(super) fn scripted_symbols(&self) {
        // MOTIF_ADD_MENU=<file>: write the add menu's tree, for checks.
        if let Ok(path) = std::env::var("MOTIF_ADD_MENU") {
            fn walk(m: &NSMenu, depth: usize, out: &mut String) {
                for i in 0..m.numberOfItems() {
                    let Some(item) = m.itemAtIndex(i) else {
                        continue;
                    };
                    if item.isSeparatorItem() {
                        out.push_str(&format!("{}---\n", "  ".repeat(depth)));
                        continue;
                    }
                    out.push_str(&format!("{}{}\n", "  ".repeat(depth), item.title()));
                    if let Some(sub) = item.submenu() {
                        walk(&sub, depth + 1, out);
                    }
                }
            }
            let mut out = String::new();
            walk(&self.types_menu(), 0, &mut out);
            if let Err(e) = std::fs::write(&path, out) {
                eprintln!("Motif: MOTIF_ADD_MENU: {e}");
            }
        }
        let Ok(spec) = std::env::var("MOTIF_SYMBOLS") else {
            return;
        };
        let wanted: Vec<(String, String)> = spec
            .split(';')
            .filter_map(|s| s.trim().split_once('/'))
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        for set in wanted
            .iter()
            .map(|(s, _)| s.clone())
            .collect::<std::collections::BTreeSet<_>>()
        {
            let on = self.current_view_clone().is_some_and(|v| {
                self.ivars()
                    .images
                    .borrow()
                    .chosen(&v.packs)
                    .iter()
                    .any(|p| p.id() == set)
            });
            if !on {
                self.toggle_pack(&set);
            }
        }
        for (i, (set, file)) in wanted.iter().enumerate() {
            let q = Point {
                x: 120.0 + 170.0 * (i % 6) as f64,
                y: 120.0 + 150.0 * (i / 6) as f64,
            };
            self.place_symbol(set, file, q);
            self.finish_rename(true);
        }
    }

    /// The toolbar's add button.
    pub(super) fn show_add_menu(&self, sender: &NSView) {
        if self.ivars().lens.borrow().is_some() || self.current_view().is_none() {
            return;
        }
        self.ivars().edit.borrow_mut().menu_at = None;
        let menu = self.types_menu();
        let at = NSPoint::new(0.0, sender.bounds().size.height + 4.0);
        menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(sender));
    }

    /// The canvas's right-click menu.
    pub(super) fn context_menu(&self, at: NSPoint) -> Option<Retained<NSMenu>> {
        let ivars = self.ivars();
        if ivars.lens.borrow().is_some() || self.current_view().is_none() {
            return None;
        }
        self.finish_rename(true);
        let q = ivars.canvas.borrow().to_scene(at);
        let hit = ivars.canvas.borrow().hit(at);
        self.clicked(hit.clone(), 1);
        let mtm = self.mtm();
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Canvas"));
        let concept = self.selected_concept();
        if let Some(hit) = &hit {
            let shape = ivars.canvas.borrow().decor.contains_key(hit);
            if concept.is_some() && shape {
                menu.addItem(&self.menu_item("Rename", sel!(renameSelected:)));
            }
            if concept.is_some() {
                menu.addItem(&self.menu_item("Explore in Lens", sel!(lensSelected:)));
            }
            if concept.is_some() && shape {
                // This shape only: ArchiMate or a picture, whatever the view.
                let current = self
                    .current_view()
                    .and_then(|v| {
                        let doc = ivars.doc.borrow();
                        let view = doc.as_ref()?.model().view(&actor(), &v).ok()?.clone();
                        Some(
                            view.objects()
                                .into_iter()
                                .find(|o| o.id == *hit)?
                                .picture
                                .clone(),
                        )
                    })
                    .flatten();
                let sub = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Show As"));
                for (tag, title, on) in [
                    (0, "As the View Shows It", current.is_none()),
                    (
                        1,
                        "ArchiMate",
                        current == Some(motif_model::view::PictureChoice::Notation),
                    ),
                    (
                        2,
                        "Picture",
                        matches!(
                            current,
                            Some(
                                motif_model::view::PictureChoice::Picture
                                    | motif_model::view::PictureChoice::PackImage { .. }
                            )
                        ),
                    ),
                ] {
                    let item = self.menu_item(title, sel!(showShapeAs:));
                    item.setTag(tag);
                    item.setState(if on { 1 } else { 0 });
                    sub.addItem(&item);
                }
                let holder = NSMenuItem::new(mtm);
                holder.setTitle(ns_string!("Show This Shape As"));
                holder.setSubmenu(Some(&sub));
                menu.addItem(&holder);
                menu.addItem(&self.menu_item("New Picture\u{2026}", sel!(newPicture:)));
            }
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            menu.addItem(&self.menu_item("Remove from View", sel!(deleteFromView:)));
            if concept.is_some() {
                menu.addItem(&self.menu_item("Delete from Model", sel!(deleteFromModel:)));
            }
            menu.addItem(&NSMenuItem::separatorItem(mtm));
        }
        let add = NSMenuItem::new(mtm);
        add.setTitle(ns_string!("Add Element Here"));
        add.setSubmenu(Some(&self.types_menu()));
        menu.addItem(&add);
        menu.addItem(&self.menu_item("Describe a Change\u{2026}", sel!(describeChange:)));
        // The view's notation, from anywhere on it.
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let draw_in = NSMenuItem::new(mtm);
        draw_in.setTitle(ns_string!("Show As"));
        draw_in.setSubmenu(Some(&super::c4::notation_menu(mtm, self)));
        menu.addItem(&draw_in);
        ivars.edit.borrow_mut().menu_at = Some(q);
        Some(menu)
    }

    /// Keys on the canvas.
    pub(super) fn canvas_key(&self, code: u16, flags: NSEventModifierFlags) -> bool {
        if self.ivars().lens.borrow().is_some() {
            // In Lens the arrow keys move round the picture.
            let step = 80.0;
            let (dx, dy) = match code {
                123 => (step, 0.0),
                124 => (-step, 0.0),
                125 => (0.0, -step),
                126 => (0.0, step),
                _ => return false,
            };
            self.pan(dx, dy);
            return true;
        }
        let plain = !flags.intersects(
            NSEventModifierFlags::Command
                | NSEventModifierFlags::Control
                | NSEventModifierFlags::Option,
        );
        match code {
            // V and H pick the select and hand tools.
            9 | 4 if plain => {
                let hand = code == 4;
                self.set_tool(if hand {
                    super::ToolState::Hand
                } else {
                    super::ToolState::Select
                });
                true
            }
            // Delete and forward delete.
            51 | 117 => {
                if flags.contains(NSEventModifierFlags::Command) {
                    self.delete_from_model();
                } else {
                    self.remove_from_view();
                }
                true
            }
            // Escape.
            53 => {
                self.cancel_gesture();
                true
            }
            // Return renames the selection.
            36 => {
                self.rename_selected();
                true
            }
            // W selects every shape like the selected one.
            13 if plain => {
                self.select_similar();
                true
            }
            // Tab hides the panels and brings them back.
            48 if plain => {
                self.toggle_panels();
                true
            }
            _ => false,
        }
    }

    pub(super) fn remove_from_view(&self) {
        // While an import is under review, Delete leaves a proposed item out.
        if let Some(c) = self.selected_concept() {
            if self.leave_out(&c) {
                return;
            }
        }
        let (Some(item), Some(view)) = (self.selected_item(), self.current_view()) else {
            return;
        };
        let built = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            edit_view::remove_from_view(doc.model(), &actor(), &view, &[item])
        };
        match built {
            Ok(cmds) => {
                self.apply_edit(cmds, None);
            }
            Err(e) => self.alert("That could not be removed", &e.to_string()),
        }
    }

    pub(super) fn delete_from_model(&self) {
        let Some(concept) = self.selected_concept() else {
            return;
        };
        if self.leave_out(&concept) {
            return;
        }
        self.apply_edit(edit_view::delete_from_model(&[concept]), None);
    }

    // -----------------------------------------------------------------------
    // Renaming in place

    pub(super) fn rename_selected(&self) {
        if let Some(sel) = self.selected_item() {
            let ok = self
                .ivars()
                .canvas
                .borrow()
                .decor
                .get(&sel)
                .is_some_and(|d| d.concept.is_some() && d.view_ref.is_none());
            if ok {
                self.start_rename(&sel);
            }
        }
    }

    pub(super) fn start_rename(&self, shape: &ObjectId) {
        let ivars = self.ivars();
        self.finish_rename(true);
        let (r, origin, concept) = {
            let c = ivars.canvas.borrow();
            let Some(r) = c.rect_of(shape) else { return };
            let Some(concept) = c.decor.get(shape).and_then(|d| d.concept.clone()) else {
                return;
            };
            (r, c.to_view(Point { x: r.x, y: r.y }), concept)
        };
        let name = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            match doc.model().get(&actor(), &concept) {
                Ok(c) => c.name.clone(),
                Err(_) => return,
            }
        };
        let ui = ivars.ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let mtm = self.mtm();
        // The field covers the whole box, so the old label doesn't show
        // through and the handles stay clear.
        let frame = rect(origin.x + 2.0, origin.y + 2.0, r.w - 4.0, r.h - 4.0);
        let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), frame);
        field.setStringValue(&NSString::from_str(&name));
        field.setAlignment(NSTextAlignment::Center);
        field.setBezeled(false);
        field.setDrawsBackground(true);
        field.setBackgroundColor(Some(&ns(theme::WHITE)));
        field.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(13.0)));
        unsafe {
            field.setTarget(Some(self));
            field.setAction(Some(sel!(renameDone:)));
        }
        ui.canvas.addSubview(&field);
        ui.window.makeFirstResponder(Some(&field));
        // SAFETY: the field is in the window and the sender may be nil.
        unsafe { field.selectText(None) };
        ivars.edit.borrow_mut().rename = Some((concept, field));
    }

    /// End renaming, keeping the typed name if `commit`. Returns whether a
    /// rename was open.
    pub(super) fn finish_rename(&self, commit: bool) -> bool {
        let ivars = self.ivars();
        let Some((concept, field)) = ivars.edit.borrow_mut().rename.take() else {
            return false;
        };
        let name = field.stringValue().to_string().trim().to_string();
        field.removeFromSuperview();
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.window.makeFirstResponder(Some(&ui.canvas));
        }
        if !commit || name.is_empty() {
            return true;
        }
        let unchanged = {
            let doc = ivars.doc.borrow();
            doc.as_ref()
                .and_then(|d| d.model().get(&actor(), &concept).ok())
                .map_or(true, |c| c.name == name)
        };
        if !unchanged {
            self.apply_edit(vec![Command::Rename { id: concept, name }], None);
        }
        true
    }

    // -----------------------------------------------------------------------
    // Undo, saving

    pub(super) fn undo_edit(&self, redo: bool) {
        self.finish_rename(false);
        self.cancel_gesture();
        let reviewing = self.ivars().edit.borrow().review;
        if reviewing {
            // Undo while reviewing discards the draft; redo keeps it first.
            self.settle_review(redo);
            if !redo {
                self.after_edit(None);
                return;
            }
        }
        let result = {
            let mut doc = self.ivars().doc.borrow_mut();
            let Some(doc) = doc.as_mut() else { return };
            if redo {
                if !doc.can_redo() {
                    return;
                }
                doc.redo(&actor())
            } else {
                if !doc.can_undo() {
                    return;
                }
                doc.undo(&actor())
            }
        };
        match result {
            Ok(()) => self.after_edit(None),
            Err(e) => self.alert("That could not be undone", &e.to_string()),
        }
    }

    /// Save to the model's folder, or ask where for a new model or an Archi
    /// file.
    pub(super) fn save(&self) {
        self.finish_rename(true);
        let folder = self
            .ivars()
            .doc
            .borrow()
            .as_ref()
            .map(|d| matches!(d.origin(), Origin::Folder(_)));
        match folder {
            Some(true) => {
                let result = {
                    let mut doc = self.ivars().doc.borrow_mut();
                    let Some(doc) = doc.as_mut() else { return };
                    doc.save(&actor())
                };
                match result {
                    Ok(_) => self.show_location(),
                    Err(e) => self.alert("The model could not be saved", &e.to_string()),
                }
                self.fit_panels();
            }
            Some(false) => self.save_as(),
            None => {}
        }
    }

    pub(super) fn model_name(&self) -> String {
        let s = self.ivars().sidebar.borrow().model.clone();
        if s.is_empty() {
            "Untitled".into()
        } else {
            s
        }
    }

    pub(super) fn ask_path(&self, message: &str, name: &str, prompt: &str) -> Option<PathBuf> {
        // A scripted export says where, in MOTIF_EXPORT_TO.
        if let Some(to) = std::env::var_os("MOTIF_EXPORT_TO") {
            return Some(PathBuf::from(to));
        }
        let panel = NSSavePanel::savePanel(self.mtm());
        panel.setMessage(Some(&NSString::from_str(message)));
        panel.setNameFieldStringValue(&NSString::from_str(name));
        panel.setPrompt(Some(&NSString::from_str(prompt)));
        panel.setCanCreateDirectories(true);
        if panel.runModal() != NSModalResponseOK {
            return None;
        }
        panel
            .URL()
            .and_then(|u| u.path())
            .map(|p| PathBuf::from(p.to_string()))
    }

    /// Save as a Motif model folder, which later saves go to.
    pub(super) fn save_as(&self) {
        self.finish_rename(true);
        let Some(dir) = self.ask_path(
            "Motif saves a model as a folder of small files that Git can track.",
            &self.model_name(),
            "Save",
        ) else {
            return;
        };
        let result = {
            let mut doc = self.ivars().doc.borrow_mut();
            let Some(doc) = doc.as_mut() else { return };
            doc.save_as(&actor(), &dir)
        };
        match result {
            Ok(()) => self.show_location(),
            Err(e) => self.alert("The model could not be saved", &e.to_string()),
        }
        self.fit_panels();
    }

    /// A new, empty model.
    pub(super) fn new_document(&self) {
        if !self.confirm_discard("start a new model") {
            return;
        }
        // Which notation the model starts in: its first view is drawn in
        // it, and the palette offers its types. Every element is still
        // typed and linked to the core underneath.
        let Some(start) = self.pick_start_notation() else {
            return;
        };
        let registry = std::sync::Arc::new(motif_archimate::registry());
        let notation = start.key().map(|k| (k, start.label()));
        match Document::new_in(registry, &actor(), "Untitled", notation) {
            Ok(doc) => self.install(doc),
            Err(e) => self.alert("A new model could not be made", &e.to_string()),
        }
    }

    /// A blank model to draw in at once, as the app opens: no design and
    /// no questions. Its elements are typed from the first; Design > Fit
    /// Model to Design fits it to an output later.
    pub(super) fn start_blank(&self) {
        let registry = std::sync::Arc::new(motif_archimate::registry());
        match Document::new_in(registry, &actor(), "Untitled", None) {
            Ok(doc) => self.install(doc),
            Err(e) => self.alert("A new model could not be made", &e.to_string()),
        }
    }

    /// Ask for something the view's notation needs (a technology, a
    /// description) and set it on the selected element.
    pub(super) fn fill_need(&self, key: &str) {
        let Some(id) = self.selected_concept() else {
            return;
        };
        let current = {
            let doc = self.ivars().doc.borrow();
            let Some(c) = doc.as_ref().and_then(|d| d.model().get(&actor(), &id).ok()) else {
                return;
            };
            if key == "documentation" {
                c.documentation.clone()
            } else {
                c.properties
                    .iter()
                    .find(|p| p.key.eq_ignore_ascii_case(key))
                    .map(|p| p.value.clone())
                    .unwrap_or_default()
            }
        };
        let label = if key == "documentation" {
            "Description"
        } else {
            key
        };
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(label));
        alert.setInformativeText(ns_string!(
            "Kept on the element in the model, so every notation that shows it has it."
        ));
        alert.addButtonWithTitle(ns_string!("Set"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let field =
            NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 360.0, 48.0));
        field.setStringValue(&NSString::from_str(&current));
        alert.setAccessoryView(Some(&field));
        alert.window().setInitialFirstResponder(Some(&field));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let text = field.stringValue().to_string().trim().to_string();
        if key == "documentation" {
            self.apply_edit(vec![Command::SetDocumentation { id, text }], None);
        } else {
            self.set_property(key, &text);
        }
    }

    /// Set (or, with an empty value, clear) a property of the selected
    /// element.
    pub(super) fn set_property(&self, key: &str, value: &str) {
        let Some(id) = self.selected_concept() else {
            return;
        };
        let properties = {
            let doc = self.ivars().doc.borrow();
            let Some(c) = doc.as_ref().and_then(|d| d.model().get(&actor(), &id).ok()) else {
                return;
            };
            let mut ps: Vec<motif_model::Property> = c
                .properties
                .iter()
                .filter(|p| !p.key.eq_ignore_ascii_case(key))
                .cloned()
                .collect();
            if !value.is_empty() {
                ps.push(motif_model::Property {
                    key: key.into(),
                    value: value.into(),
                });
            }
            ps
        };
        self.apply_edit(vec![Command::SetProperties { id, properties }], None);
    }

    /// Ask which notation a new model starts in.
    fn pick_start_notation(&self) -> Option<Notation> {
        if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            return Some(
                std::env::var("MOTIF_NEW_NOTATION")
                    .map(|n| Notation::parse(&n))
                    .unwrap_or(Notation::Own),
            );
        }
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(ns_string!("New model"));
        alert.setInformativeText(ns_string!(
            "Which notation do you want to start in? You can switch any view later; every element keeps its type and its link to the core."
        ));
        let pop = objc2_app_kit::NSPopUpButton::initWithFrame_pullsDown(
            objc2_app_kit::NSPopUpButton::alloc(mtm),
            rect(0.0, 0.0, 280.0, 26.0),
            false,
        );
        for n in Notation::ALL {
            pop.addItemWithTitle(&NSString::from_str(n.label()));
        }
        alert.setAccessoryView(Some(&pop));
        alert.addButtonWithTitle(ns_string!("Create"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        if alert.runModal() != objc2_app_kit::NSAlertFirstButtonReturn {
            return None;
        }
        Notation::ALL
            .get(pop.indexOfSelectedItem().max(0) as usize)
            .copied()
    }

    pub(super) fn alert(&self, title: &str, detail: &str) {
        // A scripted run has nobody to press OK.
        if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            eprintln!("Motif: {title}\n{detail}");
            return;
        }
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(detail));
        alert.runModal();
    }

    // -----------------------------------------------------------------------
    // Describing a change

    /// Ask what to change, then draft it in the background.
    pub(super) fn describe_change(&self) {
        let ivars = self.ivars();
        self.finish_rename(true);
        if ivars.edit.borrow().job.is_some()
            || ivars.edit.borrow().import_job.is_some()
            || ivars.lens.borrow().is_some()
        {
            return;
        }
        let Some(view) = self.current_view() else {
            return;
        };
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(ns_string!("Describe a change"));
        alert.setInformativeText(ns_string!(
            "Claude drafts typed ArchiMate elements and relationships for this view. You review the draft before anything is kept."
        ));
        alert.addButtonWithTitle(ns_string!("Draft"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let field =
            NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 440.0, 66.0));
        field.setPlaceholderString(Some(ns_string!(
            "For example: add a claims triage service that the call centre uses"
        )));
        field.setStringValue(&NSString::from_str(&ivars.edit.borrow().last_request));
        alert.setAccessoryView(Some(&field));
        alert.window().setInitialFirstResponder(Some(&field));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let text = field.stringValue().to_string().trim().to_string();
        self.draft_request(view, text);
    }

    /// Draft `text` onto `view` in the background, for review.
    pub(super) fn draft_request(&self, view: ObjectId, text: String) {
        let ivars = self.ivars();
        if text.is_empty()
            || ivars.edit.borrow().job.is_some()
            || ivars.edit.borrow().import_job.is_some()
        {
            return;
        }
        ivars.edit.borrow_mut().last_request = text.clone();
        self.settle_review(true);

        let config = motif_ai::store::load().config;
        let Some(provider_cfg) = config.default_provider().cloned() else {
            return;
        };
        let provider = match motif_ai::connect(&provider_cfg, &KeychainSecrets) {
            Ok(p) => p,
            Err(motif_ai::AiError::MissingKey { .. }) => {
                self.alert(
                    &format!("{} needs an API key", provider_cfg.display_name),
                    "Paste it in Motif ▸ Settings… (⌘,) and Save; Motif keeps it in your Keychain. Then describe the change again.",
                );
                self.show_settings();
                return;
            }
            Err(e) => {
                self.alert("Could not reach the AI provider", &e.to_string());
                return;
            }
        };
        let prepared = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_draft::prepare(&provider_cfg, doc.model(), &actor(), &view, &text)
        };
        let drafter = match prepared {
            Ok(d) => d,
            Err(e) => {
                self.alert("Could not draft that", &e.to_string());
                return;
            }
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let outcome = match drafter.run(provider.as_ref()) {
                Ok(d) => Outcome::Draft(d),
                Err(motif_draft::DraftError::Answered(q)) => Outcome::Question(q),
                Err(e) => Outcome::Failed(e.to_string()),
            };
            let _ = tx.send(outcome);
        });
        ivars.edit.borrow_mut().job = Some(rx);
        self.set_bar(
            &format!("Drafting \u{201c}{}\u{201d}\u{2026}", short(&text, 90)),
            "Claude is choosing typed elements and relationships. This can take a minute.",
            vec![("Cancel".into(), BarKey::Cancel)],
        );
        self.schedule_poll();
    }

    pub(super) fn schedule_poll(&self) {
        let none: Option<&AnyObject> = None;
        let delay: f64 = 0.3;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(draftPoll:),
                withObject: none,
                afterDelay: delay
            ];
        }
    }

    /// Hooks for checking editing without a person at the screen:
    /// `MOTIF_ADD=<type>` places an element right of the view's content and
    /// opens its name for editing; `MOTIF_DRAFT=<words>` drafts a change
    /// (waiting for the answer) and shows it for review.
    pub(super) fn scripted_edit(&self) {
        if let Ok(ty) = std::env::var("MOTIF_ADD") {
            let q = {
                let c = self.ivars().canvas.borrow();
                c.scene
                    .as_ref()
                    .map(|s| Point {
                        x: s.bounds.x + s.bounds.w + 80.0,
                        y: s.bounds.y + 60.0,
                    })
                    .unwrap_or(Point { x: 100.0, y: 100.0 })
            };
            self.place(&motif_archimate::t(&ty), q);
            if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                let c = self.ivars().canvas.borrow();
                if let Some(id) = c.selected.as_ref().and_then(|s| c.rect_of(s)) {
                    let o = c.to_view(Point { x: id.x, y: id.y });
                    ui.canvas
                        .scrollRectToVisible(rect(o.x - 300.0, o.y - 200.0, 700.0, 500.0));
                }
            }
        }
        if let Ok(text) = std::env::var("MOTIF_DRAFT") {
            let Some(view) = self.current_view() else {
                return;
            };
            let config = motif_ai::store::load().config;
            let Some(cfg) = config.default_provider().cloned() else {
                return;
            };
            let outcome = match motif_ai::connect(&cfg, &KeychainSecrets) {
                Err(e) => Outcome::Failed(e.to_string()),
                Ok(provider) => {
                    let prepared = {
                        let doc = self.ivars().doc.borrow();
                        let Some(doc) = doc.as_ref() else { return };
                        motif_draft::prepare(&cfg, doc.model(), &actor(), &view, &text)
                    };
                    match prepared.and_then(|d| d.run(provider.as_ref())) {
                        Ok(d) => Outcome::Draft(d),
                        Err(motif_draft::DraftError::Answered(q)) => Outcome::Question(q),
                        Err(e) => Outcome::Failed(e.to_string()),
                    }
                }
            };
            match &outcome {
                Outcome::Draft(d) => eprintln!(
                    "Motif: drafted {} elements, {} relationships; left out: {:?}",
                    d.elements.len(),
                    d.relationships.len(),
                    d.dropped
                ),
                Outcome::Question(q) => eprintln!("Motif: the model asked: {q}"),
                Outcome::Failed(e) => eprintln!("Motif: draft failed: {e}"),
            }
            let (tx, rx) = channel();
            let _ = tx.send(outcome);
            self.ivars().edit.borrow_mut().job = Some(rx);
            self.draft_poll();
        }
    }

    /// Check on the running draft.
    pub(super) fn draft_poll(&self) {
        if self.import_poll() {
            self.schedule_poll();
        }
        let ivars = self.ivars();
        let got = {
            let e = ivars.edit.borrow();
            match e.job.as_ref() {
                None => return,
                Some(rx) => rx.try_recv(),
            }
        };
        let outcome = match got {
            Err(TryRecvError::Empty) => {
                self.schedule_poll();
                return;
            }
            Err(TryRecvError::Disconnected) => Outcome::Failed("the request stopped".into()),
            Ok(o) => o,
        };
        ivars.edit.borrow_mut().job = None;
        match outcome {
            Outcome::Draft(d) => self.review_draft(d),
            Outcome::Question(q) => self.set_bar(
                "Claude asks:",
                &q,
                vec![
                    ("Close".into(), BarKey::Close),
                    ("Answer\u{2026}".into(), BarKey::Answer),
                ],
            ),
            Outcome::Failed(e) => self.set_bar(
                "Could not draft that change",
                &e,
                vec![("Close".into(), BarKey::Close)],
            ),
        }
    }

    /// Put a draft on the view, marked as proposed, for Keep or Discard.
    fn review_draft(&self, d: Draft) {
        let ivars = self.ivars();
        let Some(view) = self.current_view() else {
            return;
        };
        let built = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_draft::preview(doc.model(), &actor(), &view, &d)
        };
        let preview = match built {
            Ok(p) => p,
            Err(e) => {
                self.set_bar(
                    "Could not place the draft",
                    &e.to_string(),
                    vec![("Close".into(), BarKey::Close)],
                );
                return;
            }
        };
        let ghost: Vec<ObjectId> = preview
            .shapes
            .iter()
            .chain(&preview.lines)
            .cloned()
            .collect();
        let first = preview.shapes.first().cloned();
        if !self.apply_edit(preview.commands, None) {
            self.show_draft_bar(false);
            return;
        }
        ivars.edit.borrow_mut().review = true;
        ivars.canvas.borrow_mut().ghost = ghost.into_iter().collect();
        let mut detail = format!(
            "{} new element{}, {} relationship{}",
            d.elements.len(),
            if d.elements.len() == 1 { "" } else { "s" },
            d.relationships.len(),
            if d.relationships.len() == 1 { "" } else { "s" },
        );
        if !d.reused.is_empty() {
            detail.push_str(&format!(", {} reused", d.reused.len()));
        }
        if !d.dropped.is_empty() {
            detail.push_str(&format!(
                ". Left out as not valid ArchiMate: {}",
                d.dropped.join("; ")
            ));
        }
        let title = if d.summary.is_empty() {
            "Drafted change".to_string()
        } else {
            d.summary.clone()
        };
        self.set_bar(
            &title,
            &detail,
            vec![
                ("Discard".into(), BarKey::Discard),
                ("Keep".into(), BarKey::Keep),
            ],
        );
        // Bring the draft into sight.
        if let (Some(first), Some(ui)) = (first, ivars.ui.borrow().as_ref()) {
            let c = ivars.canvas.borrow();
            if let Some(r) = c.rect_of(&first) {
                let o = c.to_view(Point { x: r.x, y: r.y });
                ui.canvas.scrollRectToVisible(rect(
                    o.x - 60.0,
                    o.y - 60.0,
                    r.w + 400.0,
                    r.h + 240.0,
                ));
            }
            ui.canvas.redraw();
        }
    }

    /// End a review: keep the draft (it is already applied) or undo it.
    pub(super) fn settle_review(&self, keep: bool) {
        let ivars = self.ivars();
        let reviewing = std::mem::take(&mut ivars.edit.borrow_mut().review);
        if !reviewing {
            return;
        }
        ivars.canvas.borrow_mut().ghost.clear();
        self.show_draft_bar(false);
        let importing = ivars.edit.borrow_mut().importing.take();
        if !keep {
            let undone = {
                let mut doc = ivars.doc.borrow_mut();
                doc.as_mut().map(|d| d.undo(&actor()))
            };
            if let Some(Err(e)) = undone {
                self.alert("The draft could not be discarded", &e.to_string());
            }
        } else if let Some(im) = importing {
            self.kept_import(im);
        }
    }

    pub(super) fn bar_key(&self, key: BarKey) {
        match key {
            BarKey::Keep => {
                self.settle_review(true);
                if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                    ui.canvas.redraw();
                }
            }
            BarKey::Discard => {
                self.settle_review(false);
                self.after_edit(None);
            }
            BarKey::Cancel => {
                let mut e = self.ivars().edit.borrow_mut();
                e.job = None;
                e.import_job = None;
                drop(e);
                self.show_draft_bar(false);
            }
            BarKey::DropWeak => self.leave_out_weak(),
            BarKey::Close => self.show_draft_bar(false),
            BarKey::Answer => {
                self.show_draft_bar(false);
                let mut e = self.ivars().edit.borrow_mut();
                e.last_request.push_str("\n\n");
                drop(e);
                self.describe_change();
            }
        }
    }

    pub(super) fn set_bar(&self, title: &str, detail: &str, buttons: Vec<(String, BarKey)>) {
        {
            let mut b = self.ivars().bar.borrow_mut();
            b.title = title.to_string();
            b.detail = detail.to_string();
            b.buttons = buttons;
        }
        self.show_draft_bar(true);
    }

    pub(super) fn show_draft_bar(&self, show: bool) {
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.draft_bar.setHidden(!show);
            ui.draft_bar.redraw();
        }
    }
}

fn short(s: &str, n: usize) -> String {
    let one_line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.chars().count() <= n {
        one_line
    } else {
        let cut: String = one_line.chars().take(n).collect();
        format!("{}\u{2026}", cut.trim_end())
    }
}

/// A choice's name without what it means: "Cylinder" from
/// "Cylinder · Application Component".
fn short_label(label: &str) -> &str {
    label.split(" \u{00b7} ").next().unwrap_or(label)
}
