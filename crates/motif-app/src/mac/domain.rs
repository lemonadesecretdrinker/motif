//! The design frame in the app: the Design menu, the frame sheet, the
//! palette and connect menu a domain gives, vendor symbols typed to domain
//! kinds, and model tests.
//!
//! The palette follows the view: a view drawn for a domain viewpoint (a
//! Network LLD's physical network) offers that viewpoint's kinds; a design
//! whose frame names domains offers their kinds; otherwise the palette is
//! ArchiMate's own types, cut to the view's viewpoint. Joining two
//! elements of a domain offers the domain's verbs, or says why nothing
//! fits and what to do instead.

use super::{actor, Delegate};
use motif_domain::connect::{self, Answer};
use motif_domain::frame::Frame;
use motif_domain::palette::{self, Choice, Group};
use motif_edit::view::{self as edit_view, Point as ViewPoint};
use motif_model::{Command, ObjectId};
use motif_render::Point;
use objc2::rc::Retained;
use objc2::{sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSButton, NSControlStateValueOff, NSControlStateValueOn,
    NSMenu, NSMenuItem, NSView,
};
use objc2_foundation::{ns_string, NSPoint, NSString};

/// Tags in the Design menu.
pub(super) const FRAME: isize = 1;
pub(super) const TEST: isize = 2;
pub(super) const MAP_CONTROLS: isize = 3;
pub(super) const FIT: isize = 4;

/// The Design menu: the frame, patterns, frameworks and tests.
pub(super) fn menu_item(mtm: objc2::MainThreadMarker, delegate: &Delegate) -> Retained<NSMenuItem> {
    let item = |title: &str, action, key: &str, tag: isize| {
        let i = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                action,
                &NSString::from_str(key),
            )
        };
        unsafe { i.setTarget(Some(delegate)) };
        i.setTag(tag);
        i
    };
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Design"));
    menu.addItem(&item(
        "Design Frame\u{2026}",
        Some(sel!(designAction:)),
        "",
        FRAME,
    ));
    menu.addItem(&item(
        "Fit Model to Design\u{2026}",
        Some(sel!(designAction:)),
        "",
        FIT,
    ));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    // Patterns to start from: the VCF blueprints for now.
    let patterns = super::infra::menu_item(mtm, delegate);
    patterns.setTitle(ns_string!("Add Pattern"));
    menu.addItem(&patterns);
    // Frameworks: NAF's grid and viewpoints.
    let frameworks = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Frameworks"));
    frameworks.addItem(&super::naf::menu_item(mtm, delegate));
    let holder = NSMenuItem::new(mtm);
    holder.setTitle(ns_string!("Frameworks"));
    holder.setSubmenu(Some(&frameworks));
    menu.addItem(&holder);
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    menu.addItem(&item(
        "Map Controls into Model",
        Some(sel!(designAction:)),
        "",
        MAP_CONTROLS,
    ));
    menu.addItem(&item("Test Model", Some(sel!(designAction:)), "t", TEST));
    let generate = item("Generate\u{2026} (coming later)", None, "", 0);
    generate.setEnabled(false);
    menu.addItem(&generate);
    let top = NSMenuItem::new(mtm);
    top.setTitle(ns_string!("Design"));
    top.setSubmenu(Some(&menu));
    top
}

impl Delegate {
    pub(super) fn design_action(&self, tag: isize) {
        match tag {
            FRAME => self.frame_sheet(),
            TEST => self.run_tests(),
            MAP_CONTROLS => self.map_controls(),
            FIT => self.fit_to_design(None),
            _ => {}
        }
    }

    /// Fit the open model to a design after the fact: pick the output
    /// (the one that takes most of the model first), start it on this
    /// model if it is not started, then show where each element belongs
    /// and offer to place and move them. `scripted` (MOTIF_FIT) names the
    /// output and places without asking.
    pub(super) fn fit_to_design(&self, scripted: Option<&str>) {
        use motif_guide::{design, fit, Design};
        let (ranked, current) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let current = Design::read(m).map(|d| {
                let s = self.ivars().guide.borrow().scope.clone();
                s.filter(|x| d.scopes().contains(x)).unwrap_or(d.scope)
            });
            (fit::rank(m, &actor()), current)
        };
        let id = match scripted {
            Some(id) => id.to_string(),
            None => {
                let mtm = self.mtm();
                let alert = NSAlert::new(mtm);
                alert.setMessageText(ns_string!("Fit model to design"));
                alert.setInformativeText(ns_string!(
                    "Which output is this model for? Motif makes a view for each section it owes and shows where your elements belong. Nothing is moved until you say so, and every element keeps its type."
                ));
                let pop = objc2_app_kit::NSPopUpButton::initWithFrame_pullsDown(
                    objc2_app_kit::NSPopUpButton::alloc(mtm),
                    super::draw::rect(0.0, 0.0, 360.0, 26.0),
                    false,
                );
                for (_, name, n) in &ranked {
                    let label = if *n > 0 {
                        format!("{name} \u{2014} takes {n} of your elements")
                    } else {
                        name.clone()
                    };
                    pop.addItemWithTitle(&NSString::from_str(&label));
                }
                if let Some(i) = current
                    .as_ref()
                    .and_then(|c| ranked.iter().position(|(id, _, _)| id == c))
                {
                    pop.selectItemAtIndex(i as isize);
                }
                alert.setAccessoryView(Some(&pop));
                alert.addButtonWithTitle(ns_string!("Show Fit"));
                alert.addButtonWithTitle(ns_string!("Cancel"));
                if alert.runModal() != NSAlertFirstButtonReturn {
                    return;
                }
                match ranked.get(pop.indexOfSelectedItem().max(0) as usize) {
                    Some((id, _, _)) => id.clone(),
                    None => return,
                }
            }
        };
        let Some(pack) = motif_guide::scope_pack(&id) else {
            eprintln!("Motif: no output {id:?} to fit to");
            return;
        };
        // Start the output on this model when it is not started yet.
        let start = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let started = Design::read(m).is_some_and(|d| d.scopes().contains(&pack.id));
            (!started).then(|| design::start(m, &actor(), &pack, "", "", &[]))
        };
        if let Some(cmds) = start {
            if !self.apply_edit(cmds, None) {
                return;
            }
        }
        {
            let mut g = self.ivars().guide.borrow_mut();
            g.scope = Some(pack.id.clone());
            g.current = None;
        }
        self.refresh_guide();
        let advice = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let Some(d) = Design::read(m) else { return };
            fit::advise(m, &actor(), &pack, &d)
        };
        let lines = advice.lines();
        let place = if scripted.is_some() {
            for l in &lines {
                eprintln!("Motif: {l}");
            }
            true
        } else {
            let mtm = self.mtm();
            let alert = NSAlert::new(mtm);
            alert.setMessageText(&NSString::from_str(&lines[0]));
            let mut body: Vec<String> = lines[1..].iter().take(28).cloned().collect();
            if lines.len() > 29 {
                body.push(format!("\u{2026} and {} more", lines.len() - 29));
            }
            if advice.is_fitted() {
                body.insert(0, "Every element is where its viewpoint expects it.".into());
            }
            alert.setInformativeText(&NSString::from_str(&body.join("\n")));
            let n = advice.actions();
            if n > 0 {
                alert.addButtonWithTitle(&NSString::from_str(&format!("Place and Move {n}")));
                alert.addButtonWithTitle(ns_string!("Not Now"));
            } else {
                alert.addButtonWithTitle(ns_string!("OK"));
            }
            n > 0 && alert.runModal() == NSAlertFirstButtonReturn
        };
        if place && advice.actions() > 0 {
            let cmds = {
                let doc = self.ivars().doc.borrow();
                let Some(doc) = doc.as_ref() else { return };
                fit::apply(doc.model(), &actor(), &advice)
            };
            self.apply_edit(cmds, None);
        }
        self.refresh_guide();
    }

    /// Attribute an element to one of the core's technology domains (or
    /// none). The domain rides on the element in every language.
    pub(super) fn pick_tech_domain(&self, id: &motif_model::ObjectId) {
        let concept = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let Ok(c) = doc.model().get(&actor(), id) else {
                return;
            };
            c.clone()
        };
        let now = motif_domain::domain_of(&concept).map(|d| d.id);
        let mtm = self.mtm();
        let alert = NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str(&format!(
            "Technology domain of {}",
            if concept.name.is_empty() {
                "this element"
            } else {
                &concept.name
            }
        )));
        alert.setInformativeText(ns_string!(
            "The core metamodel's domains. The choice is kept in every language the model is shown in, and the add menu files symbols by it."
        ));
        let pop = objc2_app_kit::NSPopUpButton::initWithFrame_pullsDown(
            objc2_app_kit::NSPopUpButton::alloc(mtm),
            super::draw::rect(0.0, 0.0, 320.0, 26.0),
            false,
        );
        pop.addItemWithTitle(ns_string!("None"));
        let mut ids: Vec<Option<&str>> = vec![None];
        for (fam, label) in motif_core::DOMAIN_FAMILIES {
            for dd in motif_core::DOMAINS.iter().filter(|x| x.family == fam) {
                pop.addItemWithTitle(&NSString::from_str(&format!(
                    "{label} \u{203a} {}",
                    dd.label
                )));
                ids.push(Some(dd.id));
            }
        }
        if let Some(i) = ids.iter().position(|x| *x == now) {
            pop.selectItemAtIndex(i as isize);
        }
        alert.setAccessoryView(Some(&pop));
        alert.addButtonWithTitle(ns_string!("Set"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        let Some(pick) = ids.get(pop.indexOfSelectedItem().max(0) as usize).copied() else {
            return;
        };
        if pick == now {
            return;
        }
        self.apply_edit(vec![motif_domain::attribute(&concept, pick)], None);
    }

    /// The open model's design frame.
    pub(super) fn frame(&self) -> Frame {
        self.ivars()
            .doc
            .borrow()
            .as_ref()
            .map(|d| Frame::read(d.model()))
            .unwrap_or_default()
    }

    fn pro(&self) -> bool {
        self.ivars().guide.borrow().pro
    }

    /// Write `frame` into the model as one undo step.
    fn set_frame(&self, frame: &Frame) {
        let meta = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            frame.write(doc.model().meta())
        };
        self.apply_edit(vec![Command::SetMeta(Box::new(meta))], None);
        self.refresh_guide();
    }

    /// Ask which domains, vendors and control catalogues the design uses.
    fn frame_sheet(&self) {
        if self.ivars().doc.borrow().is_none() {
            return;
        }
        let mut frame = self.frame();
        let mtm = self.mtm();
        let domains = motif_domain::builtin();
        let vendors = motif_infra::icons::Icons::sets();
        let catalogues = motif_domain::controls::catalogues();
        // Two columns of check boxes under each heading.
        let half = |n: usize| n.div_ceil(2);
        let rows = half(domains.len()) + half(vendors.len()) + half(catalogues.len()) + 3;
        let (width, col) = (560.0, 280.0);
        let height = rows as f64 * 24.0 + 8.0;
        let view = NSView::initWithFrame(NSView::alloc(mtm), super::rect(0.0, 0.0, width, height));
        let mut y = height - 24.0;
        let label = |text: &str, y: &mut f64| {
            let l = objc2_app_kit::NSTextField::labelWithString(&NSString::from_str(text), mtm);
            l.setFrame(super::rect(0.0, *y, width, 20.0));
            view.addSubview(&l);
            *y -= 24.0;
        };
        // (0 domain, 1 vendor, 2 controls), id, box
        let mut boxes: Vec<(u8, String, Retained<NSButton>)> = vec![];
        let mut column = |what: u8, items: Vec<(String, String, String, bool)>, y: &mut f64| {
            let n = half(items.len());
            for (i, (id, title, tip, on)) in items.into_iter().enumerate() {
                let b = unsafe {
                    NSButton::checkboxWithTitle_target_action(
                        &NSString::from_str(&title),
                        None,
                        None,
                        mtm,
                    )
                };
                let (x, row) = if i < n {
                    (12.0, i)
                } else {
                    (12.0 + col, i - n)
                };
                b.setFrame(super::rect(x, *y - row as f64 * 24.0, col - 16.0, 20.0));
                b.setToolTip(Some(&NSString::from_str(&tip)));
                b.setState(if on {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                view.addSubview(&b);
                boxes.push((what, id, b));
            }
            *y -= n as f64 * 24.0;
        };
        label("Domains: their kinds, joins and tests", &mut y);
        column(
            0,
            domains
                .iter()
                .map(|d| {
                    (
                        d.id.clone(),
                        d.name.clone(),
                        short(&d.description),
                        frame.has_domain(&d.id),
                    )
                })
                .collect(),
            &mut y,
        );
        label("Vendors: their products and symbols", &mut y);
        column(
            1,
            vendors
                .iter()
                .map(|v| {
                    let typed: Vec<&str> = motif_domain::symbols::domains_for(&v.id)
                        .iter()
                        .filter_map(|d| motif_domain::domain(d))
                        .map(|d| d.name.as_str())
                        .collect();
                    let tip = if typed.is_empty() {
                        v.description.clone()
                    } else {
                        format!("Typed to {}", typed.join(", "))
                    };
                    (v.id.clone(), v.name.clone(), tip, frame.has_vendor(&v.id))
                })
                .collect(),
            &mut y,
        );
        label(
            "Controls: the frameworks the tests hold the design to",
            &mut y,
        );
        column(
            2,
            catalogues
                .iter()
                .map(|c| {
                    (
                        c.id.clone(),
                        c.name.clone(),
                        format!("{} ({} controls)", c.version, c.controls.len()),
                        frame.has_controls(&c.id),
                    )
                })
                .collect(),
            &mut y,
        );
        let alert = NSAlert::new(mtm);
        alert.setMessageText(ns_string!("Design frame"));
        alert.setInformativeText(&NSString::from_str(&format!(
            "The model's language is {}. A domain gives the palette its kinds, the connect menu its joins and the tests their rules. A vendor's symbols draw those kinds; the meaning stays the same. Each control framework adds a test per control.",
            if frame.language == "archimate" { "ArchiMate" } else { &frame.language }
        )));
        alert.setAccessoryView(Some(&view));
        alert.addButtonWithTitle(ns_string!("Use This Frame"));
        alert.addButtonWithTitle(ns_string!("Cancel"));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return;
        }
        frame.domains.clear();
        frame.vendors.clear();
        frame.controls.clear();
        for (what, id, b) in boxes {
            if b.state() == NSControlStateValueOn {
                match what {
                    0 => frame.domains.push(id),
                    1 => frame.vendors.push(id),
                    _ => frame.controls.push(id),
                }
            }
        }
        self.set_frame(&frame);
        // A vendor turned on draws the open view's kinds with its symbols.
        self.use_frame_vendors();
    }

    /// Map the frame's control catalogues into the model (a control for
    /// each, joined from whatever can implement it), as one undo step,
    /// then run the tests.
    fn map_controls(&self) {
        let frame = self.frame();
        if frame.catalogues().is_empty() {
            self.alert(
                "No control framework",
                "Choose the frameworks the design is held to in Design > Design Frame first.",
            );
            return;
        }
        let mut changed = false;
        for cat in frame.catalogues() {
            let cmds = {
                let doc = self.ivars().doc.borrow();
                let Some(doc) = doc.as_ref() else { return };
                motif_domain::controls::map(doc.model(), &actor(), cat)
            };
            if !cmds.is_empty() {
                self.apply_edit(cmds, None);
                changed = true;
            }
        }
        if changed {
            self.refresh_guide();
        }
        self.run_tests();
    }

    /// Turn the frame's vendor symbol sets on for the open view.
    fn use_frame_vendors(&self) {
        let frame = self.frame();
        let Some(v) = self.current_view_clone() else {
            return;
        };
        for set in &frame.vendors {
            let on = self
                .ivars()
                .images
                .borrow()
                .chosen(&v.packs)
                .iter()
                .any(|p| p.id() == set);
            if !on && self.ivars().images.borrow().pack(set).is_some() {
                self.toggle_pack(set);
            }
        }
        self.dress_with_vendor();
    }

    /// Draw each element of a domain kind on the open view with the
    /// view's vendor symbol for its kind, where the shape has no picture
    /// of its own: a blueprint's ESXi hosts show as VMware hosts.
    pub(super) fn dress_with_vendor(&self) {
        let (Some(set), Some(view)) = (self.view_vendor(), self.current_view()) else {
            return;
        };
        let replaced = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let Ok(v) = m.view(&actor(), &view) else {
                return;
            };
            let mut v = v.clone();
            let mut changed = false;
            fn walk(
                objs: &mut [motif_model::view::ViewObject],
                m: &motif_model::Model,
                set: &str,
                changed: &mut bool,
            ) {
                for o in objs {
                    if o.picture.is_none() {
                        let icon = o
                            .concept
                            .as_ref()
                            .and_then(|id| m.get(&actor(), id).ok())
                            .and_then(motif_domain::kind_of)
                            .and_then(|(d, k)| motif_domain::symbols::icon_for(set, &d.id, &k.id));
                        if let Some(icon) = icon {
                            o.picture = Some(motif_model::view::PictureChoice::PackImage {
                                pack: set.to_string(),
                                file: format!("images/{}.svg", icon.file),
                            });
                            *changed = true;
                        }
                    }
                    walk(&mut o.children, m, set, changed);
                }
            }
            walk(&mut v.children, m, &set, &mut changed);
            changed.then_some(v)
        };
        if let Some(v) = replaced {
            self.apply_edit(vec![Command::ReplaceView(Box::new(v))], None);
        }
    }

    /// The open view's domain palette, if it has one.
    pub(super) fn domain_palette(&self) -> Option<Vec<Group>> {
        let frame = self.frame();
        let view = self.current_view_clone();
        palette::palette(view.as_ref(), &frame)
    }

    /// Whether the open view's language viewpoint lets the palette offer
    /// `ty`.
    pub(super) fn palette_allows(&self, ty: &motif_meta::TypeRef) -> bool {
        let doc = self.ivars().doc.borrow();
        let Some(doc) = doc.as_ref() else { return true };
        palette::allows(doc.model(), self.current_view_clone().as_ref(), ty)
    }

    /// The vendor set that draws the open view's kinds: one of the frame's
    /// vendors whose symbols the view uses.
    fn view_vendor(&self) -> Option<String> {
        let frame = self.frame();
        let v = self.current_view_clone()?;
        let images = self.ivars().images.borrow();
        let chosen: Vec<String> = images
            .chosen(&v.packs)
            .iter()
            .map(|p| p.id().to_string())
            .collect();
        frame
            .vendors
            .iter()
            .find(|s| chosen.contains(s) && !motif_domain::symbols::domains_for(s).is_empty())
            .cloned()
    }

    /// The add menu's domain groups, with the language's own types and the
    /// vendor symbols after them.
    pub(super) fn domain_menu(&self, groups: Vec<Group>) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let pro = self.pro();
        let vendor = self.view_vendor();
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Add Element"));
        let mut all = vec![];
        for g in groups {
            let head = NSMenuItem::new(mtm);
            head.setTitle(&NSString::from_str(&g.name));
            head.setEnabled(false);
            menu.addItem(&head);
            for c in g.choices {
                let label = if pro {
                    format!("{}  \u{2014}  {}", c.label, c.pro_label())
                } else {
                    c.label.clone()
                };
                let item = self.menu_item(&label, sel!(addDomainChoice:));
                item.setToolTip(Some(&NSString::from_str(&c.meaning)));
                if let (Some(set), Some((d, k))) = (&vendor, &c.kind) {
                    if let Some(icon) = motif_domain::symbols::icon_for(set, d, k) {
                        let file = format!("images/{}.svg", icon.file);
                        if let Some(img) = self
                            .ivars()
                            .images
                            .borrow()
                            .data_uri(set, &file)
                            .and_then(|h| super::pictures::menu_image(&h))
                        {
                            item.setImage(Some(&img));
                        }
                    }
                }
                item.setTag(all.len() as isize);
                menu.addItem(&item);
                all.push(c);
            }
        }
        self.ivars().edit.borrow_mut().domain_choices = all;
        menu
    }

    /// The add menu's domain choice: place at the context menu's point, or
    /// wait for a click on the view.
    pub(super) fn add_domain(&self, tag: isize) {
        let ivars = self.ivars();
        let (choice, at) = {
            let mut e = ivars.edit.borrow_mut();
            (
                e.domain_choices.get(tag as usize).cloned(),
                e.menu_at.take(),
            )
        };
        let Some(choice) = choice else { return };
        if self.current_view().is_none() || ivars.lens.borrow().is_some() {
            return;
        }
        match at {
            Some(q) => self.place_domain(&choice, q),
            None => {
                ivars.status.borrow_mut().hint = Some(format!(
                    "Click on the view to place a {}. Esc cancels.",
                    choice.label.to_lowercase()
                ));
                ivars.edit.borrow_mut().placing_domain = Some(choice);
                if let Some(ui) = ivars.ui.borrow().as_ref() {
                    ui.status.redraw();
                    ui.window.makeFirstResponder(Some(&ui.canvas));
                }
            }
        }
    }

    /// Place a new element of a domain kind centred on `q`: typed, with its
    /// kind kept, drawn with the view's vendor symbol when it has one.
    pub(super) fn place_domain(&self, choice: &Choice, q: Point) {
        let Some(view) = self.current_view() else {
            return;
        };
        let Some((d, k)) = choice.domain_kind() else {
            return;
        };
        let vendor = self.view_vendor();
        let (w, h) = edit_view::DEFAULT_SIZE;
        let at = ViewPoint {
            x: super::edit::snap(q.x - w as f64 / 2.0),
            y: super::edit::snap(q.y - h as f64 / 2.0),
        };
        let parent = self.container_at(q);
        let made = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let (mut commands, id) = motif_domain::create(doc.model(), d, k, &k.name);
            doc.model()
                .view(&actor(), &view)
                .ok()
                .cloned()
                .map(|mut v| {
                    edit_view::put_shape(&mut v, &id, at, (w, h), parent.as_ref()).map(|shape| {
                        let icon = vendor.as_deref().and_then(|s| {
                            motif_domain::symbols::icon_for(s, &d.id, &k.id).map(|i| (s, i))
                        });
                        if let (Some((set, icon)), Some(o)) = (icon, v.object_mut(&shape)) {
                            o.picture = Some(motif_model::view::PictureChoice::PackImage {
                                pack: set.to_string(),
                                file: format!("images/{}.svg", icon.file),
                            });
                        }
                        commands.push(Command::ReplaceView(Box::new(v)));
                        (commands, shape)
                    })
                })
        };
        match made {
            Some(Ok((commands, shape))) => {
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

    /// Offer the domain's joins between the elements two shapes show.
    /// Returns false when neither is of a domain kind, so ArchiMate's own
    /// list applies.
    pub(super) fn offer_domain_joins(&self, s: &ObjectId, t: &ObjectId, at: NSPoint) -> bool {
        let ivars = self.ivars();
        let concept = |shape: &ObjectId| {
            ivars
                .canvas
                .borrow()
                .decor
                .get(shape)
                .and_then(|d| d.concept.clone())
        };
        let (Some(cs), Some(ct)) = (concept(s), concept(t)) else {
            return false;
        };
        let (answer, names) = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else {
                return false;
            };
            let m = doc.model();
            let (Ok(a), Ok(b)) = (m.get(&actor(), &cs), m.get(&actor(), &ct)) else {
                return false;
            };
            (connect::between(m, a, b), (a.name.clone(), b.name.clone()))
        };
        let pro = self.pro();
        let mtm = self.mtm();
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Join"));
        menu.setAutoenablesItems(false);
        match answer {
            Answer::Language => return false,
            Answer::Joins(offers) => {
                {
                    let mut e = ivars.edit.borrow_mut();
                    e.domain_offers = offers.clone();
                    e.connect = Some((s.clone(), t.clone()));
                }
                if let [_] = offers.as_slice() {
                    self.connect_domain(0);
                    return true;
                }
                for (i, o) in offers.iter().enumerate() {
                    let mut label = o.sentence(&names.0, &names.1);
                    if pro {
                        label.push_str(&format!(
                            "  \u{2014}  {}",
                            o.relationship.local_name().trim_end_matches("Relationship")
                        ));
                    }
                    let item = self.menu_item(&label, sel!(connectDomain:));
                    item.setToolTip(Some(&NSString::from_str(&o.join.why)));
                    item.setTag(i as isize);
                    menu.addItem(&item);
                }
            }
            Answer::Refused {
                why,
                instead,
                language_allows,
            } => {
                let head = NSMenuItem::new(mtm);
                head.setTitle(&NSString::from_str(&format!("Not allowed: {why}")));
                head.setEnabled(false);
                menu.addItem(&head);
                if !instead.is_empty() {
                    let tip = NSMenuItem::new(mtm);
                    tip.setTitle(&NSString::from_str(&instead));
                    tip.setEnabled(false);
                    menu.addItem(&tip);
                }
                // Pro can still draw what ArchiMate alone allows.
                if pro && !language_allows.is_empty() {
                    menu.addItem(&NSMenuItem::separatorItem(mtm));
                    let sub = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("ArchiMate"));
                    for (i, ty) in language_allows.iter().enumerate() {
                        let item = self.menu_item(
                            &super::theme::relation_label(ty.local_name()),
                            sel!(connectWith:),
                        );
                        item.setTag(i as isize);
                        sub.addItem(&item);
                    }
                    let holder = NSMenuItem::new(mtm);
                    holder.setTitle(ns_string!("Draw in Plain ArchiMate Anyway"));
                    holder.setSubmenu(Some(&sub));
                    menu.addItem(&holder);
                    let mut e = ivars.edit.borrow_mut();
                    e.legal = language_allows;
                    e.connect = Some((s.clone(), t.clone()));
                }
                if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
                    eprintln!("Motif: join refused: {why} {instead}");
                }
            }
        }
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&ui.canvas));
        }
        true
    }

    /// The connect menu's domain join.
    pub(super) fn connect_domain(&self, tag: isize) {
        let ivars = self.ivars();
        let (pair, offer) = {
            let mut e = ivars.edit.borrow_mut();
            (e.connect.take(), e.domain_offers.get(tag as usize).cloned())
        };
        let (Some((s, t)), Some(offer), Some(view)) = (pair, offer, self.current_view()) else {
            return;
        };
        let made = {
            let doc = ivars.doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let concept = |shape: &ObjectId| {
                ivars
                    .canvas
                    .borrow()
                    .decor
                    .get(shape)
                    .and_then(|d| d.concept.clone())
                    .and_then(|id| m.get(&actor(), &id).ok().cloned())
            };
            let (Some(a), Some(b)) = (concept(&s), concept(&t)) else {
                return;
            };
            let rel = offer.relationship(&a, &b);
            let (from, to) = if offer.reversed { (t, s) } else { (s, t) };
            m.view(&actor(), &view).ok().cloned().map(|mut v| {
                edit_view::put_line(&mut v, &from, &to, &rel.id).map(|line| {
                    (
                        vec![
                            Command::Create(Box::new(rel)),
                            Command::ReplaceView(Box::new(v)),
                        ],
                        line,
                    )
                })
            })
        };
        match made {
            Some(Ok((commands, line))) => {
                self.apply_edit(commands, Some(line));
            }
            Some(Err(e)) => self.alert("That join could not be drawn", &e.to_string()),
            None => {}
        }
    }

    /// Run the model tests and show the report.
    pub(super) fn run_tests(&self) {
        let (report, name) = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let name = if m.meta().name.is_empty() {
                "Untitled".to_string()
            } else {
                m.meta().name.clone()
            };
            (
                motif_test::run(m, &actor(), &motif_test::Options::default()),
                name,
            )
        };
        let summary = format!(
            "Tests: {} error(s), {} gap(s), {} warning(s); {} of {} rules passed",
            report.count(motif_test::Severity::Error),
            report.count(motif_test::Severity::Gap),
            report.count(motif_test::Severity::Warning),
            report.passed(),
            report.rules.len()
        );
        self.show_test_result(Some(&report));
        if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            eprintln!("Motif: {summary}");
            for f in &report.findings {
                eprintln!("Motif:   {} {}", f.severity.label(), f.title);
            }
        }
        let file = format!(
            "model-tests-{}.html",
            name.to_lowercase()
                .replace(|c: char| !c.is_alphanumeric(), "-")
                .trim_matches('-')
        );
        match super::naf::show_page(&file, &motif_test::html(&report, &name)) {
            Ok(path) => {
                if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
                    eprintln!("Motif: test report at {}", path.display());
                }
            }
            Err(e) => self.alert("The test report could not be shown", &e.to_string()),
        }
    }

    /// Show the last test run in the status bar and on the toolbar's
    /// check button, or go back to the metamodel check after an edit.
    pub(super) fn show_test_result(&self, report: Option<&motif_test::Report>) {
        use motif_test::Severity;
        let ivars = self.ivars();
        let shown = report.map(|r| {
            let plural =
                |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
            let parts: Vec<String> = [
                (Severity::Error, "error"),
                (Severity::Gap, "gap"),
                (Severity::Warning, "warning"),
            ]
            .into_iter()
            .filter_map(|(s, word)| {
                let n = r.count(s);
                (n > 0).then(|| plural(n, word))
            })
            .collect();
            if parts.is_empty() {
                ("Tests pass".to_string(), true)
            } else {
                (parts.join(" \u{b7} "), false)
            }
        });
        if ivars.status.borrow().tests == shown {
            return;
        }
        if let Some(b) = ivars.valid.borrow().as_ref() {
            let (title, colour) = match &shown {
                Some((t, true)) => (t.clone(), super::theme::GOOD),
                Some((t, false)) => (t.clone(), motif_render::Colour(0xB0, 0x6A, 0x00)),
                None => ("Valid".to_string(), super::theme::GOOD),
            };
            b.setTitle(&NSString::from_str(&title));
            b.setContentTintColor(Some(&super::theme::ns(colour)));
        }
        ivars.status.borrow_mut().tests = shown;
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.status.redraw();
        }
    }

    /// Hooks for snapshots: `MOTIF_FRAME="net;cisco"` sets the frame (and
    /// turns the vendors' symbols on for the open view);
    /// `MOTIF_ADD_KIND="Router;CoreSwitch"` places those kinds in a row;
    /// `MOTIF_JOIN="AS1>CS1:uplinks to"` joins two named elements with
    /// the offer whose verb starts so; `MOTIF_TEST=1` runs the tests.
    /// `MOTIF_FRAME` may name control catalogues too (`cis-v8`);
    /// `MOTIF_MAP_CONTROLS=1` maps them before the tests.
    pub(super) fn scripted_domain(&self) {
        if let Ok(spec) = std::env::var("MOTIF_FRAME") {
            let mut f = self.frame();
            for id in spec.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                if motif_domain::domain(id).is_some() {
                    if !f.has_domain(id) {
                        f.toggle_domain(id);
                    }
                } else if motif_domain::controls::catalogue(id).is_some() {
                    if !f.has_controls(id) {
                        f.toggle_controls(id);
                    }
                } else if !f.has_vendor(id) {
                    f.toggle_vendor(id);
                }
            }
            self.set_frame(&f);
            self.use_frame_vendors();
        }
        if let Ok(spec) = std::env::var("MOTIF_ADD_KIND") {
            let choices: Vec<Choice> = self
                .domain_palette()
                .unwrap_or_default()
                .into_iter()
                .flat_map(|g| g.choices)
                .collect();
            for (i, want) in spec.split(';').map(str::trim).enumerate() {
                let (want, name) = want.split_once('=').unwrap_or((want, ""));
                let Some(c) = choices.iter().find(|c| {
                    c.kind.as_ref().is_some_and(|(_, k)| k == want)
                        || c.label.eq_ignore_ascii_case(want)
                }) else {
                    eprintln!("Motif: MOTIF_ADD_KIND: the palette has no {want:?}");
                    continue;
                };
                let q = Point {
                    x: 120.0 + 190.0 * (i % 5) as f64,
                    y: 120.0 + 150.0 * (i / 5) as f64,
                };
                self.place_domain(c, q);
                if !name.is_empty() {
                    if let Some((_, field)) = self.ivars().edit.borrow().rename.as_ref() {
                        field.setStringValue(&NSString::from_str(name));
                    }
                }
                self.finish_rename(true);
            }
        }
        if let Ok(spec) = std::env::var("MOTIF_JOIN") {
            for one in spec.split(';') {
                // Names may hold a colon ("web:1.4"); verbs never do.
                let Some((pair, verb)) = one.rsplit_once(':') else {
                    continue;
                };
                let Some((a, b)) = pair.split_once('>') else {
                    continue;
                };
                self.scripted_join(a.trim(), b.trim(), verb.trim());
            }
        }
        if let Ok(scope) = std::env::var("MOTIF_FIT") {
            self.fit_to_design(Some(scope.trim()));
        }
        if std::env::var_os("MOTIF_MAP_CONTROLS").is_some() {
            self.map_controls();
        } else if std::env::var_os("MOTIF_TEST").is_some() {
            self.run_tests();
        }
    }

    fn scripted_join(&self, a: &str, b: &str, verb: &str) {
        let shapes = {
            let c = self.ivars().canvas.borrow();
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let find = |name: &str| {
                c.decor.iter().find_map(|(shape, d)| {
                    let id = d.concept.as_ref()?;
                    let el = doc.model().get(&actor(), id).ok()?;
                    (el.name == name && el.endpoints.is_none()).then(|| shape.clone())
                })
            };
            (find(a), find(b))
        };
        let (Some(s), Some(t)) = shapes else {
            eprintln!("Motif: MOTIF_JOIN: no shapes named {a} and {b}");
            return;
        };
        let answer = {
            let doc = self.ivars().doc.borrow();
            let Some(doc) = doc.as_ref() else { return };
            let m = doc.model();
            let c = self.ivars().canvas.borrow();
            let get = |shape: &ObjectId| {
                c.decor
                    .get(shape)
                    .and_then(|d| d.concept.clone())
                    .and_then(|id| m.get(&actor(), &id).ok().cloned())
            };
            let (Some(x), Some(y)) = (get(&s), get(&t)) else {
                return;
            };
            connect::between(m, &x, &y)
        };
        match answer {
            Answer::Joins(offers) => {
                let Some(i) = offers.iter().position(|o| o.join.verb.starts_with(verb)) else {
                    eprintln!("Motif: MOTIF_JOIN: {a} and {b} have no join {verb:?}");
                    return;
                };
                {
                    let mut e = self.ivars().edit.borrow_mut();
                    e.domain_offers = offers;
                    e.connect = Some((s, t));
                }
                self.connect_domain(i as isize);
            }
            Answer::Refused { why, instead, .. } => {
                eprintln!("Motif: MOTIF_JOIN: {a} to {b} refused: {why} {instead}")
            }
            Answer::Language => eprintln!("Motif: MOTIF_JOIN: {a} and {b} are not domain kinds"),
        }
    }
}

/// The first sentence of a description, for a checkbox.
fn short(s: &str) -> String {
    let first = s.split(". ").next().unwrap_or(s);
    let mut t: String = first.chars().take(60).collect();
    if first.chars().count() > 60 {
        t.push('\u{2026}');
    }
    t
}
