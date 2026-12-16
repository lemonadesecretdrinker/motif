//! Guided design in the window: Write, Model and Publish, the scope gallery,
//! and the clicks on them. Model is the diagram editor that was already
//! here; Write and Publish lay the guided panes over it.

use super::guided::{self, GuideState, Hit, Mode, ASK_H, PARTNER_W, SPINE_W};
use super::painted::Painted;
use super::{actor, panel_scroll, rect, theme, Delegate, STATUS_H};
use motif_edit::view::Point;
use motif_edit::{Document, Origin};
use motif_guide::checks::Fix;
use motif_guide::design::{self, Design, Status, STATUS};
use motif_guide::surface;
use motif_model::{Command, ObjectId};
use objc2::rc::{Retained, Weak};
use objc2::{sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAutoresizingMaskOptions, NSBezelStyle, NSButton, NSMenu,
    NSMenuItem, NSModalResponseOK, NSSavePanel, NSScrollView, NSTextField, NSTextView, NSView,
};
use objc2_foundation::{ns_string, NSPoint, NSSize, NSString};
use std::path::PathBuf;
use std::sync::Arc;

/// The guided panes.
pub struct GuideUi {
    pub spine_scroll: Retained<NSScrollView>,
    pub spine: Retained<Painted>,
    pub page_scroll: Retained<NSScrollView>,
    pub page: Retained<Painted>,
    pub partner_scroll: Retained<NSScrollView>,
    pub partner: Retained<Painted>,
    pub ask: Retained<Painted>,
    pub ask_field: Retained<NSTextField>,
    pub _send: Retained<NSButton>,
    pub gallery_scroll: Retained<NSScrollView>,
    pub gallery: Retained<Painted>,
    pub name_field: Retained<NSTextField>,
    pub brief_field: Retained<NSTextField>,
    /// The front door: what are you designing, in your own words.
    pub door_field: Retained<NSTextField>,
}

impl Delegate {
    /// Lay the guided panes over the window's content, above the status bar.
    pub(super) fn build_guide(&self, content: &NSView) {
        let mtm = self.mtm();
        let size = content.frame().size;
        let (w, h) = (size.width, size.height);
        let weak = Weak::new(self);
        let state = self.ivars().guide.clone();

        let spine = {
            let s = state.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    guided::spine(&mut s.borrow_mut(), v.bounds(), true);
                }),
            )
        };
        {
            let s = state.clone();
            let weak = weak.clone();
            spine.on_click(Box::new(move |_, at, clicks| {
                let h = guided::hit(&s.borrow().spine_hits, at);
                if let (Some(h), Some(d)) = (h, weak.load()) {
                    d.guide_hit(h, clicks);
                }
            }));
        }
        let spine_scroll = panel_scroll(
            mtm,
            rect(0.0, STATUS_H, SPINE_W, h - STATUS_H),
            &spine,
            theme::SIDEBAR,
        );
        spine_scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewHeightSizable
                | NSAutoresizingMaskOptions::ViewMaxXMargin,
        );
        content.addSubview(&spine_scroll);

        let page = {
            let s = state.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    let b = v.bounds();
                    let mut st = s.borrow_mut();
                    if st.mode == Mode::Publish {
                        guided::publish_page(&mut st, b, b.size.height, true);
                    } else {
                        guided::page(&mut st, b, b.size.height, true);
                    }
                }),
            )
        };
        {
            let s = state.clone();
            let click = weak.clone();
            page.on_click(Box::new(move |_, at, clicks| {
                let h = guided::hit(&s.borrow().page_hits, at);
                // A requirement card can be dragged to another column.
                if let Some(Hit::ReqCard(id, _)) = &h {
                    s.borrow_mut().drag = Some((id.clone(), at));
                }
                if let Some(d) = click.load() {
                    d.guide_hit(h.unwrap_or(Hit::Deselect), clicks);
                }
            }));
            let s = state.clone();
            page.on_move(Box::new(move |v, at| {
                let moving = {
                    let mut st = s.borrow_mut();
                    match st.drag.as_mut() {
                        Some(d) => {
                            d.1 = at;
                            true
                        }
                        None => false,
                    }
                };
                if moving {
                    v.redraw();
                }
            }));
            let s = state.clone();
            let weak = weak.clone();
            page.on_release(Box::new(move |v, at| {
                let drag = s.borrow_mut().drag.take();
                if let (Some((id, _)), Some(d)) = (drag, weak.load()) {
                    d.drop_requirement(&id, at);
                }
                v.redraw();
            }));
        }
        let page_scroll = panel_scroll(
            mtm,
            rect(SPINE_W, STATUS_H, w - SPINE_W - PARTNER_W, h - STATUS_H),
            &page,
            theme::WINDOW,
        );
        page_scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        content.addSubview(&page_scroll);

        let partner = {
            let s = state.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    guided::partner(&mut s.borrow_mut(), v.bounds(), true);
                }),
            )
        };
        {
            let s = state.clone();
            let weak = weak.clone();
            partner.on_click(Box::new(move |_, at, clicks| {
                let h = guided::hit(&s.borrow().partner_hits, at);
                if let (Some(h), Some(d)) = (h, weak.load()) {
                    d.guide_hit(h, clicks);
                }
            }));
        }
        let partner_scroll = panel_scroll(
            mtm,
            rect(
                w - PARTNER_W,
                STATUS_H + ASK_H,
                PARTNER_W,
                h - STATUS_H - ASK_H,
            ),
            &partner,
            theme::INSPECTOR,
        );
        partner_scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewHeightSizable
                | NSAutoresizingMaskOptions::ViewMinXMargin,
        );
        content.addSubview(&partner_scroll);

        let ask = {
            let s = state.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| guided::ask_box(&s.borrow(), v.bounds())),
            )
        };
        ask.setFrame(rect(w - PARTNER_W, STATUS_H, PARTNER_W, ASK_H));
        ask.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        let ask_field = NSTextField::initWithFrame(
            NSTextField::alloc(mtm),
            rect(12.0, 32.0, PARTNER_W - 90.0, 26.0),
        );
        ask_field.setPlaceholderString(Some(ns_string!("Ask, or tell Motif what to add")));
        unsafe {
            ask_field.setTarget(Some(self));
            ask_field.setAction(Some(sel!(guideSend:)));
        }
        ask.addSubview(&ask_field);
        let send = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Send"),
                Some(self),
                Some(sel!(guideSend:)),
                mtm,
            )
        };
        send.setBezelStyle(NSBezelStyle::Push);
        send.setFrame(rect(PARTNER_W - 72.0, 31.0, 62.0, 28.0));
        send.setKeyEquivalent(ns_string!(""));
        ask.addSubview(&send);
        content.addSubview(&ask);

        let gallery = {
            let s = state.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    guided::gallery(&mut s.borrow_mut(), v.bounds(), true);
                }),
            )
        };
        {
            let s = state.clone();
            let weak = weak.clone();
            gallery.on_click(Box::new(move |_, at, clicks| {
                let h = guided::hit(&s.borrow().gallery_hits, at);
                if let (Some(h), Some(d)) = (h, weak.load()) {
                    d.guide_hit(h, clicks);
                }
            }));
        }
        let name_field =
            NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 200.0, 26.0));
        name_field.setPlaceholderString(Some(ns_string!("Name of the design")));
        gallery.addSubview(&name_field);
        let brief_field =
            NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 200.0, 58.0));
        brief_field.setPlaceholderString(Some(ns_string!(
            "What should it do, for whom, and why? A sentence or two is enough."
        )));
        brief_field.setUsesSingleLineMode(false);
        if let Some(cell) = brief_field.cell() {
            cell.setWraps(true);
            cell.setScrollable(false);
        }
        gallery.addSubview(&brief_field);
        let door_field =
            NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 200.0, 28.0));
        door_field.setPlaceholderString(Some(ns_string!(
            "For example: an online claims service so customers can file and track claims with photos"
        )));
        door_field.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(14.0)));
        unsafe { door_field.setTarget(Some(self)) };
        unsafe { door_field.setAction(Some(sel!(guideSuggest:))) };
        gallery.addSubview(&door_field);
        let gallery_scroll = panel_scroll(
            mtm,
            rect(0.0, STATUS_H, w, h - STATUS_H),
            &gallery,
            theme::WINDOW,
        );
        gallery_scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        content.addSubview(&gallery_scroll);

        *self.ivars().gui.borrow_mut() = Some(GuideUi {
            spine_scroll,
            spine,
            page_scroll,
            page,
            partner_scroll,
            partner,
            ask,
            ask_field,
            _send: send,
            gallery_scroll,
            gallery,
            name_field,
            brief_field,
            door_field,
        });
        self.apply_guide_mode();
    }

    /// Size the guided panes' contents to fit, and redraw them.
    pub(super) fn fit_guide(&self) {
        let gui = self.ivars().gui.borrow();
        let Some(g) = gui.as_ref() else { return };
        let state = &self.ivars().guide;
        let measure =
            |scroll: &NSScrollView,
             view: &Painted,
             f: &dyn Fn(&mut GuideState, objc2_foundation::NSRect) -> f64| {
                let size = scroll.contentView().bounds().size;
                let h = f(
                    &mut state.borrow_mut(),
                    rect(0.0, 0.0, size.width, size.height),
                );
                view.setFrameSize(NSSize::new(size.width, h.max(size.height)));
                view.redraw();
            };
        measure(&g.spine_scroll, &g.spine, &|s, b| {
            guided::spine(s, b, false)
        });
        measure(&g.partner_scroll, &g.partner, &|s, b| {
            guided::partner(s, b, false)
        });
        measure(&g.page_scroll, &g.page, &|s, b| {
            // The sheet's height depends on its content: measure with room
            // to spare, then use what it took.
            if s.mode == Mode::Publish {
                guided::publish_page(s, b, 100_000.0, false)
            } else {
                guided::page(s, b, 100_000.0, false)
            }
        });
        measure(&g.gallery_scroll, &g.gallery, &|s, b| {
            guided::gallery(s, b, false)
        });
        match state.borrow().gallery.door {
            Some(r) => {
                g.door_field.setFrame(r);
                g.door_field.setHidden(false);
            }
            None => g.door_field.setHidden(true),
        }
        // Put the gallery's text fields where it drew room for them.
        match state.borrow().gallery.fields {
            Some((name, brief)) => {
                g.name_field.setFrame(name);
                g.brief_field.setFrame(brief);
                g.name_field.setHidden(false);
                g.brief_field.setHidden(false);
            }
            None => {
                g.name_field.setHidden(true);
                g.brief_field.setHidden(true);
            }
        }
        g.ask.redraw();
    }

    /// Show the panes the mode needs.
    pub(super) fn apply_guide_mode(&self) {
        let (mode, gallery) = {
            let s = self.ivars().guide.borrow();
            (s.mode, s.gallery.open)
        };
        let guided = mode != Mode::Model;
        if let Some(g) = self.ivars().gui.borrow().as_ref() {
            for v in [&g.spine_scroll, &g.page_scroll, &g.partner_scroll] {
                v.setHidden(!guided || gallery);
            }
            g.ask.setHidden(!guided || gallery || mode == Mode::Publish);
            // Without the ask box, the partner runs down to the status bar.
            if let Some(content) = self
                .ivars()
                .ui
                .borrow()
                .as_ref()
                .and_then(|ui| ui.window.contentView())
            {
                let size = content.frame().size;
                let bottom = if mode == Mode::Publish {
                    STATUS_H
                } else {
                    STATUS_H + ASK_H
                };
                g.partner_scroll.setFrame(rect(
                    size.width - PARTNER_W,
                    bottom,
                    PARTNER_W,
                    size.height - bottom,
                ));
            }
            g.gallery_scroll.setHidden(!gallery);
            g.page_scroll.scrollPoint(NSPoint::new(0.0, 0.0));
        }
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.zoom.setHidden(guided || gallery);
            if guided || gallery {
                // Keys must not reach the diagram underneath.
                ui.window.makeFirstResponder(None);
            }
        }
        if let Some(seg) = self.ivars().guide_seg.borrow().as_ref() {
            seg.setSelectedSegment(mode.index());
        }
        for item in self.ivars().model_only.borrow().iter() {
            item.setEnabled(mode == Mode::Model && !gallery);
        }
        // The workspace's panels follow the mode.
        self.relayout();
        self.show_guide_status();
        self.fit_guide();
    }

    pub(super) fn set_guide_mode(&self, mode: Mode) {
        let previous = self.ivars().guide.borrow().mode;
        // Leaving Model on a section's view: Write picks up that section,
        // so coming back lands on the same view.
        if previous == Mode::Model && mode != Mode::Model {
            let section = self.current_view().and_then(|id| {
                let doc = self.ivars().doc.borrow();
                let v = doc.as_ref()?.model().view(&actor(), &id).ok()?;
                v.properties
                    .iter()
                    .find(|p| p.key == design::SECTION)
                    .map(|p| p.value.clone())
            });
            if section.is_some() {
                self.ivars().guide.borrow_mut().current = section;
            }
        }
        {
            let mut s = self.ivars().guide.borrow_mut();
            s.mode = mode;
            s.gallery.open = false;
        }
        if mode == Mode::Model && previous != Mode::Model {
            // Every section is a view: Model opens on the one being written.
            let current = self.ivars().guide.borrow().current.clone();
            if let Some(view) = current.and_then(|id| self.section_view_index(&id)) {
                if self.ivars().current.get() != Some(view) {
                    self.show_view(view);
                }
            }
        }
        if mode != Mode::Model {
            self.exit_lens();
        }
        if mode == Mode::Model {
            // Put back the diagram's own status line and subtitle.
            self.show_location();
            if let Some(i) = self.ivars().current.get() {
                self.render_view(i);
            }
            self.refresh_all();
        }
        self.apply_guide_mode();
        self.refresh_guide();
    }

    fn section_view_index(&self, section: &str) -> Option<usize> {
        let ivars = self.ivars();
        let doc = ivars.doc.borrow();
        let model = doc.as_ref()?.model();
        let a = actor();
        let id = design::section_view(model, &a, section)?.id.clone();
        ivars.views.borrow().iter().position(|v| *v == id)
    }

    /// Re-read the design from the model after a change.
    pub(super) fn refresh_guide(&self) {
        let commit = self.ivars().doc.borrow().as_ref().and_then(|d| {
            let folder = d.folder()?.to_path_buf();
            motif_format::provenance(&folder)
                .and_then(|p| p.commit)
                .map(|c| c[..c.len().min(7)].to_string())
        });
        {
            let doc = self.ivars().doc.borrow();
            let mut s = self.ivars().guide.borrow_mut();
            s.provider = super::guided_partner::provider_name();
            match doc.as_ref() {
                Some(d) => s.sync(d.model(), &actor(), commit.as_deref()),
                None => s.sync(
                    &motif_model::Model::new(Arc::new(motif_archimate::registry())),
                    &actor(),
                    None,
                ),
            }
        }
        self.show_progress();
        self.show_guide_status();
        self.fit_guide();
    }

    fn show_progress(&self) {
        let s = self.ivars().guide.borrow();
        if let Some(b) = self.ivars().progress.borrow().as_ref() {
            match &s.design {
                Some(d) => {
                    b.setHidden(false);
                    b.setTitle(&NSString::from_str(&format!(
                        "{} of {} confirmed",
                        d.progress.0, d.progress.1
                    )));
                }
                None => b.setHidden(true),
            }
        }
    }

    /// The status bar and window subtitle while writing or publishing.
    fn show_guide_status(&self) {
        let s = self.ivars().guide.borrow();
        if s.mode == Mode::Model && !s.gallery.open {
            return;
        }
        let ui = self.ivars().ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        {
            let mut status = self.ivars().status.borrow_mut();
            status.hint = None;
            status.selection = None;
            status.left = if s.gallery.open {
                if s.set_open {
                    "Design set: the outputs this design owes, from one model".into()
                } else if s.packs.is_some() {
                    "Packs: scopes, methods, languages, techniques and translations".into()
                } else {
                    "Choose a scope to begin".into()
                }
            } else {
                match &s.design {
                    Some(d) => format!(
                        "Checks: {} open   ·   {} of {} model items confirmed",
                        s.open_checks(),
                        d.progress.0,
                        d.progress.1
                    ),
                    None => "This model has no design yet".into(),
                }
            };
        }
        if let Some(d) = &s.design {
            let branch = self
                .ivars()
                .sidebar
                .borrow()
                .repository
                .iter()
                .find(|(k, _)| k == "Branch")
                .map(|(_, v)| format!(" · branch {v}"))
                .unwrap_or_default();
            ui.window.setSubtitle(&NSString::from_str(&format!(
                "{} · {}{branch}",
                d.scope, d.depth
            )));
        }
        ui.status.redraw();
    }

    /// Open the scope gallery over the window.
    pub(super) fn open_gallery(&self) {
        {
            let mut s = self.ivars().guide.borrow_mut();
            s.gallery.open = true;
            s.gallery.adding = false;
            s.packs = None;
            // Start from the design's own answers when tailoring.
            if let Some(d) = self
                .ivars()
                .doc
                .borrow()
                .as_ref()
                .and_then(|d| Design::read(d.model()))
            {
                let active = s.scope.clone().filter(|x| d.scopes().contains(x));
                let pick = active.unwrap_or_else(|| d.scope.clone());
                s.gallery.pick_one(&pick);
                s.gallery.ticked = d.triggers.clone();
            }
        }
        if let (Some(g), Some(doc)) = (
            self.ivars().gui.borrow().as_ref(),
            self.ivars().doc.borrow().as_ref(),
        ) {
            if let Some(d) = Design::read(doc.model()) {
                g.name_field
                    .setStringValue(&NSString::from_str(&doc.model().meta().name));
                g.brief_field.setStringValue(&NSString::from_str(&d.brief));
            }
        }
        self.apply_guide_mode();
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.window.setSubtitle(ns_string!("Choose a scope to begin"));
        }
    }

    /// Ask for a reason in words; None if cancelled or left empty. A
    /// scripted run has nobody to answer, so it gives a stock reason.
    pub(super) fn ask_reason(
        &self,
        title: &str,
        detail: &str,
        placeholder: &str,
    ) -> Option<String> {
        if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            return Some("set in a scripted run".into());
        }
        let mtm = self.mtm();
        let alert = objc2_app_kit::NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(detail));
        alert.addButtonWithTitle(ns_string!("OK"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let field = objc2_app_kit::NSTextField::initWithFrame(
            objc2_app_kit::NSTextField::alloc(mtm),
            rect(0.0, 0.0, 380.0, 44.0),
        );
        field.setPlaceholderString(Some(&NSString::from_str(placeholder)));
        alert.setAccessoryView(Some(&field));
        alert.window().setInitialFirstResponder(Some(&field));
        if alert.runModal() != objc2_app_kit::NSAlertFirstButtonReturn {
            return None;
        }
        let text = field.stringValue().to_string().trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    /// Open the worked sample design.
    pub(super) fn open_sample(&self) {
        if !self.confirm_discard("open the sample design") {
            return;
        }
        let registry = Arc::new(motif_archimate::registry());
        match motif_guide::sample::sample(registry, &actor()) {
            Ok(model) => {
                self.ivars().guide.borrow_mut().current = None;
                self.install(Document::from_model(model, Origin::New));
                self.set_guide_mode(Mode::Write);
            }
            Err(e) => self.alert("The sample could not be built", &e.to_string()),
        }
    }

    /// Build the picked scope: on this model if it has no design yet,
    /// otherwise as a new model.
    fn build_design(&self) {
        let (packs, ticked, adding) = {
            let s = self.ivars().guide.borrow();
            let mut packs: Vec<_> = s.gallery.chosen_packs().into_iter().cloned().collect();
            if packs.is_empty() {
                packs.extend(s.gallery.workable().cloned());
            }
            (
                packs,
                s.gallery.ticked.clone(),
                s.gallery.adding && s.design.is_some(),
            )
        };
        let Some(pack) = packs.first().cloned() else {
            return;
        };
        let (name, brief) = match self.ivars().gui.borrow().as_ref() {
            Some(g) => (
                g.name_field.stringValue().to_string(),
                g.brief_field.stringValue().to_string(),
            ),
            None => (String::new(), String::new()),
        };
        let reuse = self.ivars().doc.borrow().as_ref().is_some_and(|d| {
            Design::read(d.model()).map_or(true, |x| {
                adding || packs.iter().all(|p| x.scopes().contains(&p.id))
            })
        });
        if !reuse {
            if !self.confirm_discard("start a new design") {
                return;
            }
            let registry = Arc::new(motif_archimate::registry());
            let title = if name.trim().is_empty() {
                "Untitled design"
            } else {
                name.trim()
            };
            match Document::new(registry, &actor(), title) {
                Ok(doc) => self.install(doc),
                Err(e) => {
                    self.alert("A new design could not be made", &e.to_string());
                    return;
                }
            }
        }
        let commands = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let a = actor();
            let refs: Vec<&motif_guide::pack::ScopePack> = packs.iter().collect();
            let mut commands = design::start_many(model, &a, &refs, &name, &brief, &ticked);
            // A brand-new model's empty first view is not part of the design.
            if !adding && (!reuse || matches!(doc.origin(), Origin::New)) {
                for v in model.visible_views(&a) {
                    if v.children.is_empty()
                        && v.name == "Default View"
                        && design::prop(&v.properties, design::SECTION).is_none()
                    {
                        commands.push(Command::DeleteView { id: v.id.clone() });
                    }
                }
            }
            commands
        };
        if self.apply_edit(commands, None) {
            {
                let mut s = self.ivars().guide.borrow_mut();
                s.current = None;
                s.scope = Some(pack.id.clone());
                s.gallery.adding = false;
            }
            self.set_guide_mode(Mode::Write);
        }
    }

    /// A click on a guided pane.
    pub(super) fn guide_hit(&self, hit: Hit, clicks: isize) {
        match hit {
            Hit::Section(id) => self.go_to_section(&id),
            Hit::Ste(step) => {
                let commands = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    let Some(d) = Design::read(doc.model()) else {
                        return;
                    };
                    let to = (d.ste as i16 + step as i16).clamp(0, 100) as u8;
                    if to == d.ste {
                        return;
                    }
                    vec![design::set_ste(doc.model(), to)]
                };
                self.apply_edit(commands, None);
            }
            Hit::Chip(id) => {
                let chip = {
                    let s = self.ivars().guide.borrow();
                    s.sections
                        .iter()
                        .flat_map(|x| x.elements.iter())
                        .find(|c| c.id == id)
                        .cloned()
                };
                self.ivars().guide.borrow_mut().selected = chip;
                self.fit_guide();
            }
            Hit::Deselect => {
                self.ivars().guide.borrow_mut().selected = None;
                self.fit_guide();
            }
            Hit::Action(card, action) => {
                let fix = guided::action_fix(&self.ivars().guide.borrow(), card, action);
                match fix {
                    Some(Fix::GoTo(id)) => self.go_to_section(&id),
                    Some(Fix::AddScope(id)) => {
                        self.guide_hit(Hit::AddScope, 1);
                        let mut s = self.ivars().guide.borrow_mut();
                        if s.gallery.packs.iter().any(|p| p.id == id) {
                            s.gallery.pick_one(&id);
                        }
                        drop(s);
                        self.fit_guide();
                    }
                    Some(fix) => {
                        let commands = {
                            let doc = self.ivars().doc.borrow();
                            let Some(doc) = doc.as_ref() else { return };
                            motif_guide::checks::fix_commands(doc.model(), &actor(), &fix)
                        };
                        self.apply_edit(commands, None);
                    }
                    None => {}
                }
            }
            Hit::SetStatus(id, status) => {
                let commands = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    match doc.model().get(&actor(), &id) {
                        Ok(c) => vec![design::set_prop(c, STATUS, status.as_str())],
                        Err(_) => vec![],
                    }
                };
                self.apply_edit(commands, None);
            }
            Hit::ShowInModel(id) => self.show_in_model(&id),
            Hit::EditProse(id) => self.edit_prose(&id),
            Hit::EditItem(id, item) => self.edit_item(&id, &item),
            Hit::ProseArea(id) => {
                if clicks >= 2 {
                    self.edit_prose(&id);
                } else {
                    self.set_current_section(&id);
                }
            }
            Hit::Add(id) => self.add_menu(&id),
            Hit::Pick(id) => {
                self.ivars().guide.borrow_mut().gallery.click(&id);
                self.fit_guide();
            }
            Hit::Choose(id) => {
                self.ivars().guide.borrow_mut().gallery.choose(&id);
                self.fit_guide();
            }
            Hit::Tick(t) => {
                {
                    let mut s = self.ivars().guide.borrow_mut();
                    let ticked = &mut s.gallery.ticked;
                    match ticked.iter().position(|x| *x == t) {
                        Some(i) => {
                            ticked.remove(i);
                        }
                        None => ticked.push(t),
                    }
                }
                self.fit_guide();
            }
            Hit::Build => self.build_design(),
            Hit::Sample => self.open_sample(),
            Hit::OpenGallery => self.open_gallery(),
            Hit::AddScope => {
                self.open_gallery();
                {
                    let mut s = self.ivars().guide.borrow_mut();
                    s.gallery.adding = true;
                    let have: Vec<String> = s
                        .design
                        .as_ref()
                        .map(|d| d.scopes.iter().map(|(id, _)| id.clone()).collect())
                        .unwrap_or_default();
                    // Offer the first workable scope the design lacks.
                    if let Some(p) = s.gallery.packs.iter().find(|p| !have.contains(&p.id)) {
                        let id = p.id.clone();
                        s.gallery.pick_one(&id);
                        s.gallery.ticked.clear();
                    }
                }
                self.fit_guide();
            }
            Hit::ScopeTab(id) => {
                let closing = std::mem::take(&mut self.ivars().guide.borrow_mut().set_open);
                if closing {
                    self.ivars().guide.borrow_mut().gallery.open = false;
                    self.apply_guide_mode();
                }
                {
                    let mut s = self.ivars().guide.borrow_mut();
                    if s.scope.as_ref() == Some(&id) {
                        return;
                    }
                    s.scope = Some(id);
                    s.current = None;
                }
                self.refresh_guide();
                if let Some(g) = self.ivars().gui.borrow().as_ref() {
                    g.page_scroll
                        .contentView()
                        .scrollToPoint(NSPoint::new(0.0, 0.0));
                }
            }
            Hit::OpenSet => {
                {
                    let mut s = self.ivars().guide.borrow_mut();
                    s.set_open = true;
                    s.packs = None;
                    s.gallery.open = true;
                }
                self.apply_guide_mode();
                if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                    ui.window.setSubtitle(ns_string!("Design set"));
                }
            }
            Hit::CloseSet => {
                {
                    let mut s = self.ivars().guide.borrow_mut();
                    s.set_open = false;
                    s.gallery.open = false;
                }
                self.apply_guide_mode();
            }
            Hit::Module(id) => {
                let commands = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    let model = doc.model();
                    let Some(d) = Design::read(model) else { return };
                    let mut m = motif_guide::set::modules_of(&d);
                    match m.iter().position(|x| *x == id) {
                        Some(i) => {
                            m.remove(i);
                        }
                        None => m.push(id),
                    }
                    motif_guide::set::set_modules(model, &actor(), &d, &m)
                };
                self.apply_edit(commands, None);
                self.fit_guide();
            }
            Hit::AddOutput(pack, part) => {
                // TARS: anything added beyond what the method owes, and a
                // document for one part, says why.
                let (owed, part_name) = {
                    let g = self.ivars().guide.borrow();
                    let owed = g.design.as_ref().is_some_and(|d| {
                        d.set.rows.iter().any(|r| {
                            r.pack == pack
                                && matches!(
                                    r.state,
                                    motif_guide::set::State::Owed
                                        | motif_guide::set::State::Struck(_)
                                )
                        })
                    });
                    let name = part.as_ref().and_then(|id| {
                        g.design.as_ref().and_then(|d| {
                            d.set.system.as_ref().and_then(|(_, _, parts)| {
                                parts
                                    .iter()
                                    .find(|(_, p, _)| p == id)
                                    .map(|(_, _, n)| n.clone())
                            })
                        })
                    });
                    (owed && part.is_none(), name)
                };
                let added = if owed {
                    None
                } else {
                    let what = match &part_name {
                        Some(n) => format!("a {} for {n}", pack.to_uppercase()),
                        None => format!("the {}", pack.to_uppercase()),
                    };
                    match self.ask_reason(
                        &format!("Why add {what}?"),
                        "The method does not ask for it here. The reason goes in the tailoring statement, so a reviewer knows it is there on purpose.",
                        "For example: a partner team builds this part",
                    ) {
                        Some(r) => Some(r),
                        None => return,
                    }
                };
                let commands = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    let model = doc.model();
                    let Some(d) = Design::read(model) else { return };
                    motif_guide::set::add_output(
                        model,
                        &actor(),
                        &d,
                        &pack,
                        part.as_ref(),
                        added.as_deref(),
                    )
                };
                self.apply_edit(commands, None);
                self.fit_guide();
            }
            Hit::StrikeOutput(key) => {
                let Some(reason) = self.ask_reason(
                    "Why strike this output out?",
                    "Removing a document is fine; removing it silently is not. The reason goes in the tailoring statement. Its pages and words stay in the model, so you can put it back.",
                    "For example: the client's own service design covers this",
                ) else {
                    return;
                };
                let command = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    let model = doc.model();
                    let Some(d) = Design::read(model) else { return };
                    motif_guide::set::strike_output(model, &d, &key, &reason)
                };
                {
                    let mut g = self.ivars().guide.borrow_mut();
                    if g.scope.as_ref() == Some(&key) {
                        g.scope = None;
                        g.current = None;
                    }
                }
                self.apply_edit(vec![command], None);
                self.fit_guide();
            }
            Hit::SetSystem(id) => {
                let command = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    motif_guide::set::set_system(doc.model(), Some(&id))
                };
                self.apply_edit(vec![command], None);
                self.fit_guide();
            }
            Hit::OpenPacks => {
                {
                    let mut s = self.ivars().guide.borrow_mut();
                    s.packs = Some(Default::default());
                    s.gallery.open = true;
                }
                self.apply_guide_mode();
                if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                    ui.window.setSubtitle(ns_string!("Packs"));
                }
            }
            Hit::ClosePacks => {
                {
                    let mut s = self.ivars().guide.borrow_mut();
                    s.packs = None;
                    s.gallery.open = false;
                }
                self.apply_guide_mode();
            }
            Hit::PackItem(key) => {
                if let Some(p) = self.ivars().guide.borrow_mut().packs.as_mut() {
                    p.pick = key;
                }
                self.fit_guide();
            }
            Hit::CloseGallery => {
                self.ivars().guide.borrow_mut().gallery.open = false;
                self.apply_guide_mode();
                self.refresh_guide();
            }
            Hit::ExportMarkdown => self.export_markdown(),
            Hit::ExportWord => self.export_word(None),
            Hit::WordTemplate => self.choose_word_template(),
            Hit::ReqCard(id, _) => self.guide_hit(Hit::Chip(id), clicks),
            Hit::MoscowColumn(..) => self.guide_hit(Hit::Deselect, clicks),
            Hit::Verify(id) => {
                let commands = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    match doc.model().get(&actor(), &id) {
                        Ok(c) => vec![surface::next_verify(c)],
                        Err(_) => vec![],
                    }
                };
                self.apply_edit(commands, None);
            }
            Hit::RaciCell(role, activity) => self.cycle_raci(&role, &activity),
            Hit::GoalField(id, key) => self.edit_goal_field(&id, &key),
            Hit::Level(id, target, level) => {
                let commands = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    let key = if target {
                        design::LEVEL_TARGET
                    } else {
                        design::LEVEL
                    };
                    match doc.model().get(&actor(), &id) {
                        Ok(c) => {
                            // Clicking the level it has already clears it.
                            let now =
                                design::prop(&c.properties, key).and_then(|v| v.parse::<u8>().ok());
                            let level = if now == Some(level) { 0 } else { level };
                            vec![surface::set_level(c, key, level)]
                        }
                        Err(_) => vec![],
                    }
                };
                self.apply_edit(commands, None);
            }
            Hit::Relate(id) => self.relate_menu(&id),
            Hit::StartHld(id) => self.start_hld(&id),
            Hit::OpenHld(id) => self.open_hld(&id),
            Hit::OpenParent => self.open_parent(),
            Hit::PlaceFed(section) => {
                let commands = {
                    let doc = self.ivars().doc.borrow();
                    let Some(doc) = doc.as_ref() else { return };
                    let model = doc.model();
                    let a = actor();
                    let Some(d) = Design::read(model) else { return };
                    design::locate(&d, &section)
                        .map(|(d, pack, _)| {
                            design::sections(model, &a, &pack, &d)
                                .iter()
                                .find(|s| s.key == section)
                                .map(|s| design::place_fed(model, &a, s))
                                .unwrap_or_default()
                        })
                        .unwrap_or_default()
                };
                self.apply_edit(commands, None);
            }
            Hit::DiagramStyle(archimate) => {
                let mut g = self.ivars().guide.borrow_mut();
                g.archimate = Some(archimate);
                g.c4 = false;
                drop(g);
                self.fit_guide();
            }
            Hit::DiagramC4 => {
                self.ivars().guide.borrow_mut().c4 = true;
                self.fit_guide();
            }
            Hit::Suggest | Hit::DraftProse(_) | Hit::KeepDraft | Hit::DiscardDraft => {
                self.partner_hit(hit)
            }
            Hit::OpenDiagram(section) => {
                self.set_current_section(&section);
                self.set_guide_mode(Mode::Model);
            }
        }
    }

    /// A requirement card was dropped at `at` on the page: move it to the
    /// column under it.
    pub(super) fn drop_requirement(&self, id: &ObjectId, at: objc2_foundation::NSPoint) {
        // The section and column the card is in now, and its board if any.
        let (target, now, board) = {
            let s = self.ivars().guide.borrow();
            let Some((section, now, board)) = s.works().find_map(|(sec, work)| match work {
                guided::Work::Moscow(cols) => cols
                    .iter()
                    .position(|col| col.iter().any(|r| &r.id == id))
                    .map(|c| (sec.id.clone(), c, Lanes::Moscow)),
                guided::Work::Board(spec, cols) => cols
                    .iter()
                    .position(|col| col.iter().any(|k| &k.id == id))
                    .map(|c| (sec.id.clone(), c, Lanes::Board(*spec))),
                guided::Work::Plateaus(road) => road
                    .work
                    .iter()
                    .position(|col| col.iter().any(|k| &k.id == id))
                    .map(|c| {
                        (
                            sec.id.clone(),
                            c,
                            Lanes::Plateaus(road.plateaus.iter().map(|p| p.id.clone()).collect()),
                        )
                    }),
                _ => None,
            }) else {
                return;
            };
            let target = s.page_hits.iter().rev().find_map(|(r, h)| match h {
                Hit::MoscowColumn(sec, c)
                    if *sec == section
                        && at.x >= r.origin.x
                        && at.x <= r.origin.x + r.size.width
                        && at.y >= r.origin.y
                        && at.y <= r.origin.y + r.size.height =>
                {
                    Some(*c)
                }
                _ => None,
            });
            (target, now, board)
        };
        let Some(target) = target else { return };
        if target == now {
            return;
        }
        let commands = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let a = actor();
            let model = doc.model();
            match (model.get(&a, id), board) {
                (Ok(c), Lanes::Board(spec)) => vec![surface::set_column(c, &spec, target)],
                (Ok(c), Lanes::Moscow) => vec![surface::set_priority(c, target)],
                // Work lands in a plateau by realising it.
                (Ok(_), Lanes::Plateaus(plateaus)) => {
                    let section = self.ivars().guide.borrow().sections.iter().find_map(|sec| {
                        matches!(&sec.work, guided::Work::Plateaus(r) if r.work.iter().flatten().any(|k| &k.id == id))
                            .then(|| sec.id.clone())
                    });
                    match section.and_then(|sec| design::section_view(model, &a, &sec)) {
                        Some(view) => {
                            surface::set_plateau(model, &a, view, id, plateaus.get(target))
                        }
                        None => vec![],
                    }
                }
                (Err(_), _) => vec![],
            }
        };
        self.apply_edit(commands, None);
    }

    fn cycle_raci(&self, role: &ObjectId, activity: &ObjectId) {
        let section = self
            .ivars()
            .guide
            .borrow()
            .works()
            .find_map(|(sec, work)| match work {
                guided::Work::Raci(g) if g.rows.iter().any(|r| &r.id == activity) => {
                    Some(sec.id.clone())
                }
                _ => None,
            });
        let Some(section) = section else { return };
        let commands = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let a = actor();
            let Some(view) = design::section_view(doc.model(), &a, &section) else {
                return;
            };
            surface::cycle_raci(doc.model(), &a, view, role, activity)
        };
        if commands.is_empty() {
            self.alert(
                "That role cannot be assigned here",
                "ArchiMate has no assignment between these two elements.",
            );
            return;
        }
        self.apply_edit(commands, None);
    }

    /// Ask for one of a goal's measures, owner or target.
    fn edit_goal_field(&self, id: &ObjectId, key: &str) {
        let (goal, current) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let Ok(c) = doc.model().get(&actor(), id) else {
                return;
            };
            (
                c.name.clone(),
                design::prop(&c.properties, key).unwrap_or("").to_string(),
            )
        };
        let label = surface::GOAL_FIELDS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, l)| *l)
            .unwrap_or("Value");
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&format!("{goal}: {label}")));
        alert.setInformativeText(&NSString::from_str(match label {
            "Measure" => "What you will count to know the goal is met.",
            "Now" => "Where the measure stands today.",
            "Target" => "The value that means the goal is met.",
            _ => "Who answers for this goal.",
        }));
        alert.addButtonWithTitle(ns_string!("Done"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let field =
            NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 320.0, 24.0));
        field.setStringValue(&NSString::from_str(&current));
        alert.setAccessoryView(Some(&field));
        alert.window().setInitialFirstResponder(Some(&field));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let value = field.stringValue().to_string().trim().to_string();
        if value == current {
            return;
        }
        let commands = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            match doc.model().get(&actor(), id) {
                Ok(c) => vec![design::set_prop(c, key, &value)],
                Err(_) => vec![],
            }
        };
        self.apply_edit(commands, None);
    }

    fn set_current_section(&self, id: &str) {
        self.ivars().guide.borrow_mut().current = Some(id.to_string());
        if let Some(g) = self.ivars().gui.borrow().as_ref() {
            g.spine.redraw();
            g.ask.redraw();
        }
    }

    /// Show a section: on the page in Write, its view in Model.
    pub(super) fn go_to_section(&self, id: &str) {
        self.set_current_section(id);
        let mode = self.ivars().guide.borrow().mode;
        if mode == Mode::Model {
            if let Some(i) = self.section_view_index(id) {
                self.show_view(i);
            }
            return;
        }
        if mode == Mode::Publish {
            self.set_guide_mode(Mode::Write);
        }
        self.fit_guide();
        let top = self
            .ivars()
            .guide
            .borrow()
            .tops
            .iter()
            .find(|(s, _)| s == id)
            .map(|(_, y)| *y);
        if let (Some(y), Some(g)) = (top, self.ivars().gui.borrow().as_ref()) {
            g.page.scrollPoint(NSPoint::new(0.0, y));
        }
    }

    /// Switch to Model on a view holding the element, and select it.
    fn show_in_model(&self, id: &ObjectId) {
        let index =
            {
                let ivars = self.ivars();
                let doc = ivars.doc.borrow();
                let Some(doc) = doc.as_ref() else { return };
                let a = actor();
                let holding: Vec<ObjectId> = doc
                    .model()
                    .visible_views(&a)
                    .filter(|v| {
                        design::elements_on(doc.model(), &a, v)
                            .iter()
                            .any(|c| &c.id == id)
                    })
                    .map(|v| v.id.clone())
                    .collect();
                let views = ivars.views.borrow();
                // Prefer the current section's view.
                let current =
                    ivars.guide.borrow().current.as_ref().and_then(|s| {
                        design::section_view(doc.model(), &a, s).map(|v| v.id.clone())
                    });
                current
                    .filter(|c| holding.contains(c))
                    .or_else(|| holding.first().cloned())
                    .and_then(|v| views.iter().position(|x| *x == v))
            };
        {
            let mut s = self.ivars().guide.borrow_mut();
            s.mode = Mode::Model;
            s.gallery.open = false;
        }
        self.exit_lens();
        self.apply_guide_mode();
        if let Some(i) = index {
            self.show_view(i);
            let shape = self
                .ivars()
                .canvas
                .borrow()
                .decor
                .iter()
                .find(|(_, d)| d.concept.as_ref() == Some(id))
                .map(|(k, _)| k.clone());
            if shape.is_some() {
                self.clicked(shape, 1);
            }
        }
        self.refresh_all();
    }

    /// Edit a section's prose in a sheet-like dialog.
    fn edit_prose(&self, section: &str) {
        self.set_current_section(section);
        let (view, title, current) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let a = actor();
            let Some(v) = design::section_view(doc.model(), &a, section) else {
                return;
            };
            (v.clone(), v.name.clone(), v.documentation.clone())
        };
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&title));
        alert.setInformativeText(ns_string!(
            "Write it as you would say it. The name of any element in this section becomes a chip bound to it."
        ));
        alert.addButtonWithTitle(ns_string!("Done"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let scroll =
            NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(0.0, 0.0, 520.0, 200.0));
        scroll.setHasVerticalScroller(true);
        scroll.setBorderType(objc2_app_kit::NSBorderType::BezelBorder);
        let text = NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0.0, 0.0, 516.0, 200.0));
        text.setString(&NSString::from_str(&current));
        text.setRichText(false);
        text.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(14.0)));
        text.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        scroll.setDocumentView(Some(&text));
        alert.setAccessoryView(Some(&scroll));
        alert.window().setInitialFirstResponder(Some(&text));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let new = text.string().to_string();
        if new.trim() == current.trim() {
            return;
        }
        self.apply_edit(vec![design::set_prose(&view, new.trim())], None);
    }

    /// Write one of a section's items: the method's question above, the
    /// words below, kept on the section's view.
    fn edit_item(&self, section: &str, item: &str) {
        self.set_current_section(section);
        let found = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let a = actor();
            let Some(d) = Design::read(model) else { return };
            let Some(v) = design::section_view(model, &a, section) else {
                return;
            };
            let def = design::locate(&d, section).and_then(|(_, p, id)| {
                p.section(&id)
                    .and_then(|s| s.items.iter().find(|i| i.reference == item).cloned())
            });
            let Some(def) = def else { return };
            let current = design::prop(&v.properties, &format!("{}{item}", design::ITEM))
                .unwrap_or("")
                .to_string();
            (v.clone(), def, current)
        };
        let (view, def, current) = found;
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&format!(
            "{} {}",
            def.reference, def.title
        )));
        let mut info = def.purpose.clone();
        for q in &def.ask {
            info.push_str(&format!("\n• {q}"));
        }
        if !def.good.is_empty() {
            info.push_str(&format!("\n\nGood enough: {}", def.good));
        }
        alert.setInformativeText(&NSString::from_str(&info));
        alert.addButtonWithTitle(ns_string!("Done"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let scroll =
            NSScrollView::initWithFrame(NSScrollView::alloc(mtm), rect(0.0, 0.0, 520.0, 180.0));
        scroll.setHasVerticalScroller(true);
        scroll.setBorderType(objc2_app_kit::NSBorderType::BezelBorder);
        let text = NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0.0, 0.0, 516.0, 180.0));
        text.setString(&NSString::from_str(&current));
        text.setRichText(false);
        text.setFont(Some(&objc2_app_kit::NSFont::systemFontOfSize(14.0)));
        text.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        scroll.setDocumentView(Some(&text));
        alert.setAccessoryView(Some(&scroll));
        alert.window().setInitialFirstResponder(Some(&text));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let new = text.string().to_string();
        if new.trim() == current.trim() {
            return;
        }
        self.apply_edit(vec![design::set_item_words(&view, item, &new)], None);
    }

    /// The types a section usually holds, to add one.
    fn add_menu(&self, section: &str) {
        self.set_current_section(section);
        let types: Vec<String> = {
            let pack = self
                .ivars()
                .doc
                .borrow()
                .as_ref()
                .and_then(|d| Design::read(d.model()))
                .and_then(|d| design::locate(&d, section));
            pack.and_then(|(_, p, id)| p.section(&id).map(|s| s.types.clone()))
                .unwrap_or_default()
        };
        if types.is_empty() {
            return;
        }
        let pro = self.ivars().guide.borrow().pro;
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        *self.ivars().add_types.borrow_mut() = types
            .iter()
            .map(|t| (section.to_string(), t.clone()))
            .collect();
        for (i, t) in types.iter().enumerate() {
            let label = if pro {
                design::type_label(t)
            } else {
                format!("{} ({})", design::plain_word(t), design::type_label(t))
            };
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(&label),
                    Some(sel!(guideAddType:)),
                    ns_string!(""),
                )
            };
            unsafe { item.setTarget(Some(self)) };
            item.setTag(i as isize);
            menu.addItem(&item);
        }
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            let at = ui.window.mouseLocationOutsideOfEventStream();
            if let Some(content) = ui.window.contentView() {
                menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&content));
            }
        }
    }

    /// Relate an element to any other in the design, whatever its scope:
    /// a menu of scopes, their elements, and the relationships the
    /// metamodel allows between the two, both ways.
    fn relate_menu(&self, id: &ObjectId) {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let mut choices: Vec<(ObjectId, ObjectId, motif_meta::TypeRef)> = vec![];
        {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let a = actor();
            let Ok(me) = model.get(&a, id) else { return };
            let Some(d) = Design::read(model) else { return };
            for out in d.live_outputs() {
                let Some(pack) = motif_guide::scope_pack(&out.pack) else {
                    continue;
                };
                let d = d.on(&out.key);
                let secs = design::sections(model, &a, &pack, &d);
                let others: Vec<&motif_model::Concept> = design::design_elements(&secs)
                    .into_iter()
                    .filter(|c| c.id != *id)
                    .collect();
                if others.is_empty() {
                    continue;
                }
                let sub = NSMenu::new(mtm);
                for o in others {
                    let links = design::allowed_links(model.registry(), me, o);
                    if links.is_empty() {
                        continue;
                    }
                    let inner = NSMenu::new(mtm);
                    for (ty, forward) in links {
                        let verb = design::relation_verb(ty.local_name(), forward);
                        let label = format!("{} {verb} {}", me.name, o.name);
                        let item = unsafe {
                            NSMenuItem::initWithTitle_action_keyEquivalent(
                                NSMenuItem::alloc(mtm),
                                &NSString::from_str(&label),
                                Some(sel!(guideRelate:)),
                                ns_string!(""),
                            )
                        };
                        unsafe { item.setTarget(Some(self)) };
                        item.setTag(choices.len() as isize);
                        inner.addItem(&item);
                        let (s, t) = if forward {
                            (id.clone(), o.id.clone())
                        } else {
                            (o.id.clone(), id.clone())
                        };
                        choices.push((s, t, ty));
                    }
                    let entry = NSMenuItem::new(mtm);
                    entry.setTitle(&NSString::from_str(&format!(
                        "{}  ({})",
                        o.name,
                        design::type_label(o.ty.local_name())
                    )));
                    entry.setSubmenu(Some(&inner));
                    sub.addItem(&entry);
                }
                let entry = NSMenuItem::new(mtm);
                entry.setTitle(&NSString::from_str(&pack.name));
                entry.setSubmenu(Some(&sub));
                menu.addItem(&entry);
            }
        }
        if choices.is_empty() {
            return;
        }
        *self.ivars().relate_choices.borrow_mut() = choices;
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            let at = ui.window.mouseLocationOutsideOfEventStream();
            if let Some(content) = ui.window.contentView() {
                menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&content));
            }
        }
    }

    /// The folder the open model is saved in, if it is.
    fn model_folder(&self) -> Option<PathBuf> {
        match self.ivars().doc.borrow().as_ref()?.origin() {
            Origin::Folder(p) => Some(p.clone()),
            _ => None,
        }
    }

    /// Open a model folder in a window of its own. A scripted run opens it
    /// in this window instead, so a snapshot shows it.
    fn open_beside(&self, path: PathBuf) {
        if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            self.open(path);
            return;
        }
        let spawned = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).arg(&path).spawn());
        if let Err(e) = spawned {
            self.alert("The design could not be opened", &e.to_string());
        }
    }

    /// Start an HLD for a work package: a model of its own beside this one,
    /// started from the work, its capabilities and goals, and opened in a
    /// new window. The roadmap has to be saved first, so the two can find
    /// each other.
    fn start_hld(&self, work: &ObjectId) {
        if self.model_folder().is_none() {
            match std::env::var("MOTIF_HLD_DIR") {
                // A scripted run saves where it is told.
                Ok(dir) => {
                    let name = motif_guide::handoff::folder_name(&self.model_name_now(), "");
                    let path = PathBuf::from(dir).join(name);
                    let result = {
                        let mut doc = self.ivars().doc.borrow_mut();
                        let Some(doc) = doc.as_mut() else { return };
                        doc.save_as(&actor(), &path)
                    };
                    if let Err(e) = result {
                        self.alert("The model could not be saved", &e.to_string());
                        return;
                    }
                }
                Err(_) => {
                    self.alert(
                        "Save this design first",
                        "The HLD is a model of its own beside this one, and each keeps the way back to the other. Choose where to save this one.",
                    );
                    self.save_as();
                }
            }
        }
        let Some(parent_dir) = self.model_folder() else {
            return;
        };
        let a = actor();
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let Ok(w) = model.get(&a, work) else { return };
            let parent_folder = parent_dir
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default();
            let base = motif_guide::handoff::folder_name(&parent_folder, &w.name);
            let up = parent_dir.parent().map(PathBuf::from).unwrap_or_default();
            let mut child_dir = up.join(&base);
            let mut n = 2;
            while child_dir.exists() {
                child_dir = up.join(format!("{base}-{n}"));
                n += 1;
            }
            let child_name = child_dir
                .file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_default();
            match motif_guide::handoff::start_hld(model, &a, work, &format!("../{parent_folder}")) {
                Ok(child) => Ok((
                    child,
                    child_dir,
                    motif_guide::handoff::link_work(w, &format!("../{child_name}")),
                )),
                Err(e) => Err(e.to_string()),
            }
        };
        let (child, child_dir, link) = match made {
            Ok(x) => x,
            Err(e) => {
                self.alert("The HLD could not be started", &e);
                return;
            }
        };
        let mut doc = Document::from_model(child, Origin::New);
        if let Err(e) = doc.save_as(&a, &child_dir) {
            self.alert("The HLD could not be saved", &e.to_string());
            return;
        }
        if self.apply_edit(vec![link], None) {
            self.save();
        }
        self.open_beside(child_dir);
    }

    /// Open the HLD a work package started.
    fn open_hld(&self, work: &ObjectId) {
        let rel = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            doc.model()
                .get(&actor(), work)
                .ok()
                .and_then(motif_guide::handoff::hld_of)
                .map(str::to_string)
        };
        let (Some(rel), Some(dir)) = (rel, self.model_folder()) else {
            return;
        };
        let path = dir.join(rel);
        if path.exists() {
            self.open_beside(path);
        } else {
            self.alert(
                "That HLD is not where it was",
                &format!("Motif looked for it at {}.", path.display()),
            );
        }
    }

    /// Open the roadmap this HLD was started from.
    fn open_parent(&self) {
        let rel = {
            let doc = self.ivars().doc.borrow();
            doc.as_ref()
                .and_then(|d| motif_guide::handoff::parent_of(d.model()))
                .map(|(p, _)| p)
        };
        let (Some(rel), Some(dir)) = (rel, self.model_folder()) else {
            return;
        };
        let path = dir.join(rel);
        if path.exists() {
            self.open_beside(path);
        } else {
            self.alert(
                "The roadmap is not where it was",
                &format!("Motif looked for it at {}.", path.display()),
            );
        }
    }

    fn model_name_now(&self) -> String {
        self.ivars()
            .doc
            .borrow()
            .as_ref()
            .map(|d| d.model().meta().name.clone())
            .unwrap_or_default()
    }

    /// Make the chosen relationship, drawn on every section view that
    /// shows both ends.
    pub(super) fn guide_relate(&self, index: isize) {
        let Some((s, t, ty)) = self
            .ivars()
            .relate_choices
            .borrow()
            .get(index as usize)
            .cloned()
        else {
            return;
        };
        let commands = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let a = actor();
            let shape = |v: &motif_model::view::View, c: &ObjectId| {
                v.objects()
                    .into_iter()
                    .find(|o| o.concept.as_ref() == Some(c))
                    .map(|o| o.id.clone())
            };
            // A view that shows both: draw it there; else the model alone.
            let both = model.visible_views(&a).find_map(|v| {
                design::prop(&v.properties, design::SECTION)?;
                Some((v.id.clone(), shape(v, &s)?, shape(v, &t)?))
            });
            match both {
                Some((view, ss, ts)) => {
                    match motif_edit::view::connect(model, &a, &view, &ss, &ts, &ty) {
                        Ok(done) => done.commands,
                        Err(_) => vec![],
                    }
                }
                None => vec![motif_model::Command::Create(Box::new(
                    motif_model::Concept::relationship(ty, s, t),
                ))],
            }
        };
        self.apply_edit(commands, None);
    }

    /// Add an element of the chosen type to a section, asking its name.
    pub(super) fn guide_add_type(&self, index: isize) {
        let Some((section, ty)) = self.ivars().add_types.borrow().get(index as usize).cloned()
        else {
            return;
        };
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&format!(
            "New {}",
            design::type_label(&ty)
        )));
        alert.setInformativeText(ns_string!(
            "It is added to this section's view as proposed, until its owner confirms it."
        ));
        alert.addButtonWithTitle(ns_string!("Add"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let field =
            NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 320.0, 24.0));
        alert.setAccessoryView(Some(&field));
        alert.window().setInitialFirstResponder(Some(&field));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let name = field.stringValue().to_string().trim().to_string();
        if name.is_empty() {
            return;
        }
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let model = doc.model();
            let a = actor();
            let Some(view) = design::section_view(model, &a, &section) else {
                return;
            };
            let n = view.objects().len();
            let at = Point {
                x: 40.0 + (n % 4) as f64 * 180.0,
                y: 40.0 + (n / 4) as f64 * 120.0,
            };
            motif_edit::view::add_element(
                model,
                &a,
                &view.id,
                &motif_archimate::t(&ty),
                &name,
                at,
                None,
            )
        };
        match made {
            Ok(mut placed) => {
                placed.commands.push(Command::SetProperties {
                    id: placed.element.clone(),
                    properties: design::with_prop(&[], STATUS, Status::Proposed.as_str()),
                });
                self.apply_edit(placed.commands, None);
            }
            Err(e) => self.alert("That could not be added", &e.to_string()),
        }
    }

    /// Send the ask box: draft onto the current section's view, for review
    /// in Model.
    pub(super) fn guide_send(&self) {
        let text = {
            let g = self.ivars().gui.borrow();
            let Some(g) = g.as_ref() else { return };
            let t = g.ask_field.stringValue().to_string();
            g.ask_field.setStringValue(ns_string!(""));
            t.trim().to_string()
        };
        if text.is_empty() {
            return;
        }
        let section = self.ivars().guide.borrow().current.clone();
        let Some(index) = section.and_then(|s| self.section_view_index(&s)) else {
            return;
        };
        self.set_guide_mode(Mode::Model);
        self.show_view(index);
        if let Some(view) = self.ivars().views.borrow().get(index).cloned() {
            self.draft_request(view, text);
        }
    }

    pub(super) fn export_markdown(&self) {
        let (md, name, figures) = {
            let s = self.ivars().guide.borrow();
            let Some(doc) = s.doc.as_ref() else { return };
            let name = s
                .design
                .as_ref()
                .map(|d| d.title.clone())
                .unwrap_or_else(|| "Design".into());
            // Each figure as an SVG picture beside the document.
            let figures: Vec<(String, String)> = doc
                .blocks
                .iter()
                .filter_map(|b| match b {
                    motif_guide::publish::Block::Figure { view, file, .. } => s
                        .figures
                        .get(view)
                        .map(|d| (file.clone(), motif_render::svg(&d.scene))),
                    _ => None,
                })
                .collect();
            (doc.to_markdown(), name, figures)
        };
        let panel = NSSavePanel::savePanel(self.mtm());
        panel.setNameFieldStringValue(&NSString::from_str(&format!("{name}.md")));
        if panel.runModal() != NSModalResponseOK {
            return;
        }
        let Some(path) = panel.URL().and_then(|u| u.path()) else {
            return;
        };
        let path = std::path::PathBuf::from(path.to_string());
        let dir = path
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let written = std::fs::write(&path, md).and_then(|_| {
            for (file, svg) in &figures {
                let out = dir.join(file);
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(out, svg)?;
            }
            Ok(())
        });
        if let Err(e) = written {
            self.alert("The document could not be written", &e.to_string());
        }
    }

    /// The design's Word template as a path on this Mac: relative paths
    /// are inside the model folder.
    fn word_template_path(&self) -> Option<PathBuf> {
        let stored = self.ivars().guide.borrow().word_template.clone()?;
        let p = PathBuf::from(&stored);
        if p.is_absolute() {
            return Some(p);
        }
        let doc = self.ivars().doc.borrow();
        doc.as_ref()?.folder().map(|f| f.join(p))
    }

    /// Choose the Word template (.dotx or .docx) the design's documents
    /// are written in. Kept in the model, relative to the model folder
    /// when it is inside it, so the team shares it through Git.
    pub(super) fn choose_word_template(&self) {
        let current = self.ivars().guide.borrow().word_template.clone();
        if current.is_some() {
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(ns_string!("Word template"));
            alert.setInformativeText(&NSString::from_str(&format!(
                "Documents are written in {}. Choose another, or use Motif's own plain look.",
                current.as_deref().unwrap_or_default()
            )));
            alert.addButtonWithTitle(ns_string!("Choose Another…"));
            alert.addButtonWithTitle(ns_string!("Use Motif's Own"));
            alert.addButtonWithTitle(ns_string!("Cancel"));
            match alert.runModal() {
                r if r == NSAlertFirstButtonReturn => {}
                r if r == objc2_app_kit::NSAlertSecondButtonReturn => {
                    let commands = {
                        let doc = self.ivars().doc.borrow();
                        let Some(doc) = doc.as_ref() else { return };
                        vec![design::set_word_template(doc.model(), "")]
                    };
                    self.apply_edit(commands, None);
                    return;
                }
                _ => return,
            }
        }
        let panel = objc2_app_kit::NSOpenPanel::openPanel(self.mtm());
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(false);
        panel.setMessage(Some(ns_string!(
            "Choose a Word template (.dotx) or document (.docx). Put {{content}} where the design goes, and {{title}}, {{version}}, {{date}} where you want them."
        )));
        if panel.runModal() != NSModalResponseOK {
            return;
        }
        let Some(path) = panel
            .URLs()
            .firstObject()
            .and_then(|u| u.path())
            .map(|p| PathBuf::from(p.to_string()))
        else {
            return;
        };
        self.set_word_template(&path);
    }

    fn set_word_template(&self, path: &std::path::Path) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.alert("The template could not be read", &e.to_string());
                return;
            }
        };
        if let Err(e) = motif_word::template_info(&bytes) {
            self.alert("That is not a Word template Motif can use", &e.to_string());
            return;
        }
        let commands = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let stored = doc
                .folder()
                .and_then(|f| path.strip_prefix(f).ok())
                .map(|r| r.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            vec![design::set_word_template(doc.model(), &stored)]
        };
        self.apply_edit(commands, None);
    }

    /// Write the document as Word (.docx): in the design's template, with
    /// a table of contents and lists of figures and tables that Word
    /// brings up to date as it opens. `to`: where, without asking.
    pub(super) fn export_word(&self, to: Option<PathBuf>) {
        let template = match self.word_template_path() {
            Some(p) => match std::fs::read(&p) {
                Ok(b) => Some(b),
                Err(e) => {
                    self.alert(
                        "The Word template could not be read",
                        &format!("{}: {e}. Choose it again with Word template.", p.display()),
                    );
                    return;
                }
            },
            None => None,
        };
        let (doc, name, figures) = {
            let s = self.ivars().guide.borrow();
            let Some(doc) = s.doc.clone() else { return };
            let name = s
                .design
                .as_ref()
                .map(|d| d.title.clone())
                .unwrap_or_else(|| "Design".into());
            let figures: Vec<(
                ObjectId,
                motif_render::Scene,
                std::collections::HashMap<ObjectId, super::canvas::Decor>,
            )> = s
                .figures
                .iter()
                .map(|(v, d)| (v.clone(), d.scene.clone(), d.decor.clone()))
                .collect();
            (doc, name, figures)
        };
        // Each figure drawn as the canvas draws it, at twice size for print.
        let mut drawn: std::collections::HashMap<ObjectId, motif_word::Figure> = Default::default();
        for (view, scene, decor) in figures {
            if let Some((png, w, h)) = self.scene_png(&scene, decor, 2.0) {
                drawn.insert(
                    view,
                    motif_word::Figure {
                        png,
                        svg: Some(motif_render::svg(&scene)),
                        width_pt: w,
                        height_pt: h,
                    },
                );
            }
        }
        let date = today();
        let written = motif_word::write(
            &doc,
            template.as_deref(),
            &|v| drawn.get(v).cloned(),
            &motif_word::Options {
                date,
                ..Default::default()
            },
        );
        let written = match written {
            Ok(w) => w,
            Err(e) => {
                self.alert("The Word document could not be made", &e.to_string());
                return;
            }
        };
        let path = match to {
            Some(p) => p,
            None => {
                let Some(mut p) = self.ask_path(
                    "Write the document for Word. Word fills in page numbers in the contents as it opens.",
                    &format!("{name}.docx"),
                    "Export",
                ) else {
                    return;
                };
                if p.extension().map_or(true, |e| e != "docx") {
                    p.set_extension("docx");
                }
                p
            }
        };
        if let Err(e) = std::fs::write(&path, &written.bytes) {
            self.alert("The document could not be written", &e.to_string());
        } else if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            for n in &written.notes {
                eprintln!("Motif: {n}");
            }
        }
    }

    /// Hooks for checking the guided window without a person at the
    /// screen: `MOTIF_MODE=write|model|publish|gallery`, `MOTIF_PRO=1`,
    /// `MOTIF_SECTION=<id>` scrolls to a section, `MOTIF_CHIP=<name>`
    /// selects an element on the page, `MOTIF_PICK=<scope>` picks a scope
    /// in the gallery.
    pub(super) fn scripted_guide(&self) {
        // MOTIF_PAGE_C4=1 draws page diagrams in C4.
        if std::env::var_os("MOTIF_PAGE_C4").is_some() {
            self.ivars().guide.borrow_mut().c4 = true;
        }
        // MOTIF_STE=<0-100> sets the STE strength, and
        // MOTIF_PROSE=<section>=<text> writes a section's words.
        let mut commands = vec![];
        {
            let doc = self.ivars().doc.borrow();
            if let Some(doc) = doc.as_ref() {
                let model = doc.model();
                if let Some(n) = std::env::var("MOTIF_STE")
                    .ok()
                    .and_then(|n| n.parse::<u8>().ok())
                {
                    commands.push(design::set_ste(model, n));
                }
                if let Ok(spec) = std::env::var("MOTIF_PROSE") {
                    if let Some((id, text)) = spec.split_once('=') {
                        if let Some(v) = design::section_view(model, &actor(), id) {
                            commands.push(design::set_prose(v, text));
                        }
                    }
                }
            }
        }
        if !commands.is_empty() {
            self.apply_edit(commands, None);
        }
        // MOTIF_WORD_TEMPLATE=<path> sets the design's Word template, and
        // MOTIF_WORD=<out.docx> writes the document for Word.
        if let Some(t) = std::env::var_os("MOTIF_WORD_TEMPLATE") {
            self.set_word_template(std::path::Path::new(&t));
        }
        if let Some(out) = std::env::var_os("MOTIF_WORD") {
            self.export_word(Some(PathBuf::from(out)));
        }
        if std::env::var_os("MOTIF_PRO").is_some() {
            self.set_pro(true);
        }
        match std::env::var("MOTIF_MODE").as_deref() {
            Ok("write") => self.set_guide_mode(Mode::Write),
            Ok("model") => self.set_guide_mode(Mode::Model),
            Ok("publish") => self.set_guide_mode(Mode::Publish),
            Ok("gallery") => self.open_gallery(),
            _ => {}
        }
        // MOTIF_SCOPE=<id> shows another scope of the design,
        // MOTIF_ADD_SCOPE=1 opens the gallery to add one, and
        // MOTIF_PACK_BROWSER=<key> opens the packs browser on a pack.
        if let Ok(scope) = std::env::var("MOTIF_SCOPE") {
            self.guide_hit(Hit::ScopeTab(scope), 1);
        }
        if std::env::var_os("MOTIF_ADD_SCOPE").is_some() {
            self.guide_hit(Hit::AddScope, 1);
        }
        // MOTIF_SET=1 opens the design set sheet.
        if std::env::var_os("MOTIF_SET").is_some() {
            self.guide_hit(Hit::OpenSet, 1);
        }
        if let Ok(key) = std::env::var("MOTIF_PACK_BROWSER") {
            self.guide_hit(Hit::OpenPacks, 1);
            if !key.is_empty() {
                self.guide_hit(Hit::PackItem(key), 1);
            }
        }
        if let Ok(pick) = std::env::var("MOTIF_PICK") {
            // Several scopes, comma separated, are chosen to build together.
            {
                let mut s = self.ivars().guide.borrow_mut();
                let mut ids = pick.split(',').map(str::trim).filter(|x| !x.is_empty());
                if let Some(first) = ids.next() {
                    s.gallery.pick_one(first);
                }
                for id in ids {
                    s.gallery.choose(id);
                }
            }
            self.fit_guide();
            // MOTIF_BUILD=1 then starts the picked scope on the open model.
            if std::env::var_os("MOTIF_BUILD").is_some() {
                self.build_design();
                // A blueprint goes into the design just built.
                self.scripted_blueprint();
                // Building opens Write; honour a later mode asked for.
                match std::env::var("MOTIF_MODE").as_deref() {
                    Ok("model") => self.set_guide_mode(Mode::Model),
                    Ok("publish") => self.set_guide_mode(Mode::Publish),
                    _ => {}
                }
            }
        }
        // MOTIF_START_HLD=<work package> starts its HLD, saving the model
        // under MOTIF_HLD_DIR first when it is new.
        if let Ok(name) = std::env::var("MOTIF_START_HLD") {
            let id = self.ivars().doc.borrow().as_ref().and_then(|d| {
                d.model()
                    .visible(&actor())
                    .find(|c| c.name == name && c.ty.local_name() == "WorkPackage")
                    .map(|c| c.id.clone())
            });
            match id {
                Some(id) => self.start_hld(&id),
                None => eprintln!("Motif: MOTIF_START_HLD: no work package named {name:?}"),
            }
        }
        if let Ok(name) = std::env::var("MOTIF_CHIP") {
            let id = self
                .ivars()
                .guide
                .borrow()
                .sections
                .iter()
                .flat_map(|s| s.elements.iter())
                .find(|c| c.name.eq_ignore_ascii_case(&name))
                .map(|c| c.id.clone());
            match id {
                Some(id) => self.guide_hit(Hit::Chip(id), 1),
                None => eprintln!("Motif: MOTIF_CHIP: no element named {name:?} in the design"),
            }
        }
        if let Ok(section) = std::env::var("MOTIF_SECTION") {
            self.go_to_section(&section);
        }
        // MOTIF_DOOR=<words> fills the front door and reads it with the
        // rules; MOTIF_PROPOSAL=<section>:<words> shows a drafted text.
        if let Ok(words) = std::env::var("MOTIF_DOOR") {
            if let Some(g) = self.ivars().gui.borrow().as_ref() {
                g.door_field.setStringValue(&NSString::from_str(&words));
            }
            self.suggest_scope(true);
        }
        if let Ok(p) = std::env::var("MOTIF_PROPOSAL") {
            if let Some((section, text)) = p.split_once(':') {
                self.ivars().guide.borrow_mut().proposal =
                    Some((section.to_string(), text.trim().to_string()));
                self.fit_guide();
            }
        }
    }

    pub(super) fn set_pro(&self, pro: bool) {
        self.ivars().guide.borrow_mut().pro = pro;
        if let Some(seg) = self.ivars().wording_seg.borrow().as_ref() {
            seg.setSelectedSegment(pro as isize);
        }
        self.refresh_guide();
    }
}

/// The lanes a dragged card moves between.
enum Lanes {
    Moscow,
    Board(surface::Board),
    /// The plateaus, in lane order.
    Plateaus(Vec<ObjectId>),
}

/// Today as "16 December 2026", for `{{date}}` in a template.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    format!("{d} {} {y}", MONTHS[(m - 1) as usize])
}
