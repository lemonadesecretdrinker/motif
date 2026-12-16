//! C4 views of the model.
//!
//! View > New C4 View makes a view that fills itself from the model: a
//! landscape of every system and person, or a context, container,
//! component or deployment view about one element. The element is the one
//! selected when it fits, else one picked from a list. The view shows the
//! model's own elements and relationships, drawn in C4 notation (people,
//! systems, containers, boundaries, "Uses" lines), so the model keeps its
//! types and nothing is copied. View > Draw This View In switches any view
//! between ArchiMate, C4, SysML v2, UML and OmniGraffle notation.

use super::{actor, Delegate, Document};
use motif_model::{Command, ObjectId};
use motif_render::notation::Notation;
use objc2::{sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSMenu, NSMenuItem, NSPopUpButton};
use objc2_foundation::{ns_string, NSString};

/// The C4 diagrams, by menu tag: (viewpoint id, menu title).
pub(super) const DIAGRAMS: &[(&str, &str)] = &[
    ("landscape", "System Landscape"),
    ("context", "System Context\u{2026}"),
    ("container", "Container\u{2026}"),
    ("component", "Component\u{2026}"),
    ("deployment", "Deployment\u{2026}"),
];

/// The View menu's C4 items.
pub(super) fn menu_items(
    mtm: objc2::MainThreadMarker,
    delegate: &Delegate,
) -> Vec<objc2::rc::Retained<NSMenuItem>> {
    let item = |title: &NSString, action, key: &NSString| {
        let i = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                title,
                action,
                key,
            )
        };
        unsafe { i.setTarget(Some(delegate)) };
        i
    };
    // One New View for every notation; C4's self-filling views are among
    // its choices.
    let new = item(
        ns_string!("New View\u{2026}"),
        Some(sel!(newView:)),
        ns_string!(""),
    );
    // Any view in any notation: appearance only, the model keeps its types.
    let notations = notation_menu(mtm, delegate);
    let draw_in = NSMenuItem::new(mtm);
    draw_in.setTitle(ns_string!("Show As"));
    draw_in.setSubmenu(Some(&notations));
    vec![new, draw_in]
}

/// A menu of the notations a view can be drawn in, for the View menu and
/// the toolbar's Show As switch.
pub(super) fn notation_menu(
    mtm: objc2::MainThreadMarker,
    delegate: &Delegate,
) -> objc2::rc::Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Show As"));
    for (tag, n) in Notation::ALL.iter().enumerate() {
        let i = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(n.label()),
                Some(sel!(setNotation:)),
                ns_string!(""),
            )
        };
        unsafe { i.setTarget(Some(delegate)) };
        i.setTag(tag as isize);
        menu.addItem(&i);
    }
    // Pictures are the other half of how a view looks: one Show As holds
    // both, in the menu bar, the toolbar and the canvas menu.
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    let pictures = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            ns_string!("Pictures On or Off"),
            Some(sel!(togglePictures:)),
            ns_string!("P"),
        )
    };
    unsafe { pictures.setTarget(Some(delegate)) };
    menu.addItem(&pictures);
    let symbols = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            ns_string!("Domain Symbols On or Off"),
            Some(sel!(toggleDomainSymbols:)),
            ns_string!(""),
        )
    };
    unsafe { symbols.setTarget(Some(delegate)) };
    menu.addItem(&symbols);
    menu
}

impl Delegate {
    /// Make the C4 view `DIAGRAMS[tag]` and show it.
    pub(super) fn new_c4_view(&self, tag: usize) {
        let Some(&(diagram, title)) = DIAGRAMS.get(tag) else {
            return;
        };
        let title = title.trim_end_matches('\u{2026}');
        let choices = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            motif_render::c4::focus_choices(doc.model(), &actor(), diagram)
        };
        let choices = match choices {
            Ok(c) => c,
            Err(e) => {
                self.alert("That C4 view could not be made", &e.to_string());
                return;
            }
        };
        let focus = if diagram == "landscape" {
            None
        } else if choices.is_empty() {
            let what = match diagram {
                "component" => "a container (an application component inside a system)",
                "deployment" => "a deployment environment",
                _ => "a software system (an application component)",
            };
            self.alert(
                &format!("No {title} view yet"),
                &format!("A {title} view is about {what}. The model has none yet."),
            );
            return;
        } else {
            let selected = self.selected_concept();
            match selected.filter(|s| choices.iter().any(|(id, _)| id == s)) {
                Some(s) => Some(s),
                None => match self.pick_focus(title, &choices) {
                    Some(id) => Some(id),
                    None => return,
                },
            }
        };
        self.make_c4_view(diagram, focus.as_ref());
    }

    /// Make and show a C4 view; returns whether it was made.
    pub(super) fn make_c4_view(&self, diagram: &str, focus: Option<&ObjectId>) -> bool {
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else {
                return false;
            };
            motif_render::c4::view(doc.model(), &actor(), diagram, focus)
        };
        let view = match made {
            Ok(v) => v,
            Err(e) => {
                self.alert("That C4 view could not be made", &e.to_string());
                return false;
            }
        };
        let id = view.id.clone();
        if !self.apply_edit(vec![Command::CreateView(Box::new(view))], None) {
            return false;
        }
        let index = self.ivars().views.borrow().iter().position(|v| *v == id);
        if let Some(i) = index {
            self.show_view(i);
            // The whole view in sight: C4 views are read as a whole.
            self.zoom(super::ZoomAction::Fit);
        }
        true
    }

    /// Ask which notation to start a view in, then make it. C4 can also
    /// start from the model (a landscape, context, container, component or
    /// deployment view that fills itself).
    pub(super) fn new_view_dialog(&self) {
        let mut entries: Vec<(String, Notation, Option<usize>)> = vec![];
        for n in Notation::ALL {
            entries.push((format!("{}: empty", n.label()), n, None));
            if n == Notation::C4 {
                for (tag, (_, title)) in DIAGRAMS.iter().enumerate() {
                    entries.push((format!("C4: {title} (from the model)"), n, Some(tag)));
                }
            }
        }
        let picked = if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            std::env::var("MOTIF_NEW_VIEW").ok().and_then(|want| {
                entries
                    .iter()
                    .position(|(l, ..)| l.to_lowercase().starts_with(&want.to_lowercase()))
            })
        } else {
            let mtm = self.mtm();
            let alert = NSAlert::new(mtm);
            alert.setMessageText(ns_string!("New view"));
            alert.setInformativeText(ns_string!(
                "Which notation does it start in? You can switch notation any time; the model keeps every element's type."
            ));
            let pop = NSPopUpButton::initWithFrame_pullsDown(
                NSPopUpButton::alloc(mtm),
                super::rect(0.0, 0.0, 320.0, 26.0),
                false,
            );
            for (label, ..) in &entries {
                pop.addItemWithTitle(&NSString::from_str(label));
            }
            alert.setAccessoryView(Some(&pop));
            alert.addButtonWithTitle(ns_string!("Make View"));
            alert.addButtonWithTitle(ns_string!("Cancel"));
            if alert.runModal() != NSAlertFirstButtonReturn {
                return;
            }
            Some(pop.indexOfSelectedItem().max(0) as usize)
        };
        let Some(&(_, n, diagram)) = picked.and_then(|i| entries.get(i)) else {
            return;
        };
        if let Some(tag) = diagram {
            return self.new_c4_view(tag);
        }
        let mut view = motif_model::view::View::new(
            ObjectId::new(),
            motif_archimate::t("ArchimateDiagramModel"),
            format!("New {} View", n.label()),
        );
        view.set_notation(n.key());
        let id = view.id.clone();
        if !self.apply_edit(vec![Command::CreateView(Box::new(view))], None) {
            return;
        }
        let index = self.ivars().views.borrow().iter().position(|v| *v == id);
        if let Some(i) = index {
            self.show_view(i);
        }
    }

    /// Ask which element the view is about.
    fn pick_focus(&self, title: &str, choices: &[(ObjectId, String)]) -> Option<ObjectId> {
        if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            return choices.first().map(|(id, _)| id.clone());
        }
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&format!("New {title} view")));
        alert.setInformativeText(ns_string!(
            "Which element is the view about? It fills itself from the model around it."
        ));
        let pop = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            super::rect(0.0, 0.0, 280.0, 26.0),
            false,
        );
        for (_, name) in choices {
            pop.addItemWithTitle(&NSString::from_str(name));
        }
        alert.setAccessoryView(Some(&pop));
        alert.addButtonWithTitle(ns_string!("Make View"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return None;
        }
        let i = pop.indexOfSelectedItem();
        choices.get(i.max(0) as usize).map(|(id, _)| id.clone())
    }

    /// Draw the view on the canvas in C4, or back in its own notation.
    pub(super) fn toggle_c4(&self) {
        let Some(id) = self.current_view() else {
            return;
        };
        let view = {
            let doc = self.ivars().doc.borrow();
            doc.as_ref()
                .and_then(|d: &Document| d.model().view(&actor(), &id).ok().cloned())
        };
        let Some(mut view) = view else { return };
        let on = view.is_c4();
        view.set_notation(if on { None } else { Some("c4") });
        self.apply_edit(vec![Command::ReplaceView(Box::new(view))], None);
    }

    /// Draw the view on the canvas in `Notation::ALL[tag]`.
    pub(super) fn set_notation(&self, tag: usize) {
        let Some(&n) = Notation::ALL.get(tag) else {
            return;
        };
        let Some(id) = self.current_view() else {
            return;
        };
        // Picking a notation while pictures or symbols show draws it in
        // that notation.
        if self.shown_as() != motif_model::view::Representation::Notation {
            self.set_view_shown(motif_model::view::Representation::Notation);
        }
        let view = {
            let doc = self.ivars().doc.borrow();
            doc.as_ref()
                .and_then(|d: &Document| d.model().view(&actor(), &id).ok().cloned())
        };
        let Some(mut view) = view else { return };
        if Notation::of(&view) == n {
            return;
        }
        view.set_notation(n.key());
        self.apply_edit(vec![Command::ReplaceView(Box::new(view))], None);
    }

    /// `MOTIF_NOTATION=uml` (or archimate, c4, sysml, graffle) draws the
    /// open view in that notation, for snapshots.
    pub(super) fn scripted_notation(&self) {
        // MOTIF_NEW_VIEW="uml" (or "c4: container") makes a new view as
        // View > New View does.
        if std::env::var_os("MOTIF_NEW_VIEW").is_some() {
            self.new_view_dialog();
        }
        let Ok(name) = std::env::var("MOTIF_NOTATION") else {
            return;
        };
        let n = Notation::parse(&name);
        if let Some(tag) = Notation::ALL.iter().position(|x| *x == n) {
            self.set_notation(tag);
        }
        // MOTIF_ADD_NATIVE="Use Case;Cylinder" adds those elements from the
        // notation's own palette, left to right along the top.
        if let Ok(adds) = std::env::var("MOTIF_ADD_NATIVE") {
            self.scripted_add(&adds);
        }
    }

    /// `MOTIF_C4=<diagram>[:<element name>]` makes a C4 view for snapshots,
    /// e.g. `MOTIF_C4=container:Home & Away Policy Administration`.
    pub(super) fn scripted_c4(&self) {
        let Ok(spec) = std::env::var("MOTIF_C4") else {
            return;
        };
        let (diagram, name) = match spec.split_once(':') {
            Some((d, n)) => (d.trim().to_string(), Some(n.trim().to_string())),
            None => (spec.trim().to_string(), None),
        };
        let focus = match &name {
            None => None,
            Some(n) => {
                let doc = self.ivars().doc.borrow();
                let Some(doc) = doc.as_ref() else { return };
                let found = motif_render::c4::focus_choices(doc.model(), &actor(), &diagram)
                    .ok()
                    .and_then(|c| {
                        c.into_iter()
                            .find(|(_, cn)| cn.eq_ignore_ascii_case(n))
                            .map(|(id, _)| id)
                    });
                if found.is_none() {
                    eprintln!("Motif: MOTIF_C4: nothing called {n:?} for a {diagram} view");
                    return;
                }
                found
            }
        };
        self.make_c4_view(&diagram, focus.as_ref());
    }
}
