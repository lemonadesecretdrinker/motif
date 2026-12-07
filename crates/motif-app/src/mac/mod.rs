//! AppKit shell: a toolbar, a sidebar of views and layers, the canvas, an
//! inspector for the selection and a status bar, laid out as in the
//! mockups.

mod canvas;
mod draw;
mod lens;
mod painted;
mod panels;
mod theme;

use canvas::{CanvasState, Decor, Kind};
use lens::LensUi;
use motif_model::security::Actor;
use motif_model::view::{View, ViewConnection, ViewObject};
use motif_model::{Concept, Model, ObjectId};
use motif_render::{Colour, Item};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSApplication, NSApplicationActivationPolicy,
    NSApplicationDelegate, NSAutoresizingMaskOptions, NSBackingStoreType, NSBitmapImageFileType,
    NSBorderType, NSButton, NSCellImagePosition, NSImage, NSMenu, NSMenuItem, NSModalResponseOK,
    NSOpenPanel, NSScrollView, NSScrollViewDidEndLiveMagnifyNotification, NSSegmentedControl,
    NSToolbar, NSToolbarDelegate, NSToolbarDisplayMode, NSToolbarFlexibleSpaceItemIdentifier,
    NSToolbarItem, NSWindow, NSWindowDelegate, NSWindowStyleMask, NSWindowToolbarStyle,
};
use objc2_foundation::{
    ns_string, NSArray, NSDictionary, NSNotification, NSNotificationCenter, NSObject,
    NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
};
use painted::Painted;
use panels::{Block, Hits, SidebarState, StatusState, ZoomAction};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use theme::{Layer, Swatch};

const STATUS_H: f64 = 30.0;
const SIDEBAR_W: f64 = 248.0;
const INSPECTOR_W: f64 = 300.0;

fn actor() -> Actor {
    Actor::person(std::env::var("USER").unwrap_or_else(|_| "motif".into()))
}

fn load(path: &Path) -> Result<Model, String> {
    let registry = Arc::new(motif_archimate::registry());
    if path.is_dir() {
        let mut m = Model::new(registry);
        motif_format::Store::default()
            .load(&mut m, &actor(), path)
            .map_err(|e| e.to_string())?;
        Ok(m)
    } else {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        motif_archi::import(&bytes, registry, &actor()).map_err(|e| e.to_string())
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

// ---------------------------------------------------------------------------
// Delegate

struct Ui {
    window: Retained<NSWindow>,
    scroll: Retained<NSScrollView>,
    canvas: Retained<Painted>,
    side_scroll: Retained<NSScrollView>,
    sidebar: Retained<Painted>,
    insp_scroll: Retained<NSScrollView>,
    inspector: Retained<Painted>,
    status: Retained<Painted>,
    zoom: Retained<Painted>,
    lens_bar: Retained<Painted>,
}

pub struct DelegateIvars {
    path: RefCell<Option<PathBuf>>,
    model: RefCell<Option<Model>>,
    views: RefCell<Vec<ObjectId>>,
    current: Cell<Option<usize>>,
    /// Diagram connection → the relationship it shows.
    lines: RefCell<HashMap<ObjectId, Option<ObjectId>>>,
    canvas: Rc<RefCell<CanvasState>>,
    sidebar: Rc<RefCell<SidebarState>>,
    inspector: Rc<RefCell<Vec<Block>>>,
    status: Rc<RefCell<StatusState>>,
    ui: RefCell<Option<Ui>>,
    valid: RefCell<Option<Retained<NSButton>>>,
    mode: RefCell<Option<Retained<NSSegmentedControl>>>,
    /// A Lens animation frame is queued.
    ticking: Cell<bool>,
    /// Where the inspector's buttons are.
    hits: Rc<RefCell<Hits>>,
    /// The Lens session, while Lens is showing.
    lens: Rc<RefCell<Option<LensUi>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MotifAppDelegate"]
    #[ivars = DelegateIvars]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _n: &NSNotification) {
            self.build_window();
            let path = self.ivars().path.borrow().clone();
            match path {
                Some(p) => self.open(p),
                None => self.open_panel(),
            }
            let app = NSApplication::sharedApplication(self.mtm());
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
            self.scripted_start();
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _n: &NSNotification) {
            self.refit();
            self.fit_panels();
        }
    }

    unsafe impl NSToolbarDelegate for Delegate {
        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn default_items(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar_items()
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn allowed_items(&self, _toolbar: &NSToolbar) -> Retained<NSArray<NSString>> {
            toolbar_items()
        }

        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn item(
            &self,
            _toolbar: &NSToolbar,
            id: &NSString,
            _insert: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.toolbar_item(id)
        }
    }

    impl Delegate {
        #[unsafe(method(openDocument:))]
        fn open_document(&self, _sender: Option<&AnyObject>) {
            self.open_panel();
        }

        #[unsafe(method(zoomIn:))]
        fn zoom_in(&self, _sender: Option<&AnyObject>) {
            self.zoom(ZoomAction::In);
        }

        #[unsafe(method(zoomOut:))]
        fn zoom_out(&self, _sender: Option<&AnyObject>) {
            self.zoom(ZoomAction::Out);
        }

        #[unsafe(method(zoomActual:))]
        fn zoom_actual(&self, _sender: Option<&AnyObject>) {
            self.zoom(ZoomAction::Actual);
        }

        #[unsafe(method(zoomFit:))]
        fn zoom_fit(&self, _sender: Option<&AnyObject>) {
            self.zoom(ZoomAction::Fit);
        }

        #[unsafe(method(modeChanged:))]
        fn mode_changed(&self, sender: &NSSegmentedControl) {
            match sender.selectedSegment() {
                1 => {
                    let centre = self.selected_concept();
                    self.enter_lens(centre);
                }
                _ => self.exit_lens(),
            }
        }

        #[unsafe(method(lensTick:))]
        fn lens_tick(&self, _sender: Option<&AnyObject>) {
            self.ivars().ticking.set(false);
            let running = self
                .ivars()
                .lens
                .borrow_mut()
                .as_mut()
                .is_some_and(|l| l.tick());
            self.lens_frame();
            if running {
                self.schedule_tick();
            }
        }

        #[unsafe(method(magnifyEnded:))]
        fn magnify_ended(&self, _n: &NSNotification) {
            self.refit();
            self.show_zoom();
        }
    }
);

const MODE_ID: &str = "motif.mode";
const VALID_ID: &str = "motif.valid";

fn toolbar_items() -> Retained<NSArray<NSString>> {
    let flex = unsafe { NSToolbarFlexibleSpaceItemIdentifier };
    let mode = NSString::from_str(MODE_ID);
    let valid = NSString::from_str(VALID_ID);
    NSArray::from_slice(&[flex, &*mode, flex, &*valid])
}

impl Delegate {
    fn new(mtm: MainThreadMarker, path: Option<PathBuf>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateIvars {
            path: RefCell::new(path),
            model: RefCell::new(None),
            views: RefCell::new(vec![]),
            current: Cell::new(None),
            lines: RefCell::new(HashMap::new()),
            canvas: Rc::default(),
            sidebar: Rc::default(),
            inspector: Rc::default(),
            status: Rc::default(),
            ui: RefCell::new(None),
            valid: RefCell::new(None),
            mode: RefCell::new(None),
            ticking: Cell::new(false),
            hits: Rc::default(),
            lens: Rc::default(),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn toolbar_item(&self, id: &NSString) -> Option<Retained<NSToolbarItem>> {
        let mtm = self.mtm();
        let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), id);
        let id = id.to_string();
        if id == MODE_ID {
            let seg = NSSegmentedControl::new(mtm);
            seg.setSegmentCount(4);
            for (i, label) in ["Model", "Lens", "Images", "Present"].iter().enumerate() {
                let i = i as isize;
                seg.setLabel_forSegment(&NSString::from_str(label), i);
                seg.setWidth_forSegment(74.0, i);
                if i == 1 {
                    seg.setToolTip_forSegment(
                        Some(ns_string!("Explore how everything is related")),
                        i,
                    );
                } else if i > 1 {
                    seg.setEnabled_forSegment(false, i);
                    seg.setToolTip_forSegment(Some(ns_string!("Coming in a later milestone")), i);
                }
            }
            seg.setSelectedSegment(0);
            seg.sizeToFit();
            unsafe {
                seg.setTarget(Some(self));
                seg.setAction(Some(sel!(modeChanged:)));
            }
            item.setView(Some(&seg));
            *self.ivars().mode.borrow_mut() = Some(seg);
        } else if id == VALID_ID {
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(ns_string!("Valid"), None, None, mtm)
            };
            button.setBordered(false);
            if let Some(img) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("checkmark.circle.fill"),
                Some(ns_string!("Valid")),
            ) {
                button.setImage(Some(&img));
                button.setImagePosition(NSCellImagePosition::ImageLeft);
            }
            button.setContentTintColor(Some(&theme::ns(theme::GOOD)));
            button.setToolTip(Some(ns_string!(
                "Every element and relationship conforms to the metamodel"
            )));
            button.setHidden(self.ivars().model.borrow().is_none());
            item.setView(Some(&button));
            *self.ivars().valid.borrow_mut() = Some(button);
        } else {
            return None;
        }
        Some(item)
    }

    fn build_window(&self) {
        let mtm = self.mtm();
        let frame = rect(0.0, 0.0, 1440.0, 900.0);
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                frame,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(ns_string!("Motif"));
        window.setContentMinSize(NSSize::new(980.0, 600.0));
        window.setDelegate(Some(ProtocolObject::from_ref(self)));

        let toolbar =
            NSToolbar::initWithIdentifier(NSToolbar::alloc(mtm), ns_string!("MotifMainToolbar"));
        toolbar.setDelegate(Some(ProtocolObject::from_ref(self)));
        toolbar.setAllowsUserCustomization(false);
        toolbar.setDisplayMode(NSToolbarDisplayMode::IconOnly);
        window.setToolbar(Some(&toolbar));
        window.setToolbarStyle(NSWindowToolbarStyle::Unified);

        let content = window.contentView().expect("window has a content view");
        content.setWantsLayer(true);
        let size = content.frame().size;
        let (w, h) = (size.width, size.height);
        let weak = Weak::new(self);

        // Status bar.
        let status = {
            let state = self.ivars().status.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| panels::status(&state.borrow(), v.bounds())),
            )
        };
        status.setFrame(rect(0.0, 0.0, w, STATUS_H));
        status.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        content.addSubview(&status);

        // Sidebar.
        let sidebar = {
            let state = self.ivars().sidebar.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    panels::sidebar(&mut state.borrow_mut(), v.bounds(), true);
                }),
            )
        };
        {
            let state = self.ivars().sidebar.clone();
            let weak = weak.clone();
            sidebar.on_click(Box::new(move |_, at, _| {
                let row = panels::sidebar_row(&state.borrow(), at);
                if let (Some(i), Some(d)) = (row, weak.load()) {
                    d.show_view(i);
                }
            }));
        }
        let side_scroll = panel_scroll(
            mtm,
            rect(0.0, STATUS_H, SIDEBAR_W, h - STATUS_H),
            &sidebar,
            theme::SIDEBAR,
        );
        side_scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewHeightSizable
                | NSAutoresizingMaskOptions::ViewMaxXMargin,
        );
        content.addSubview(&side_scroll);

        // Inspector.
        let inspector = {
            let blocks = self.ivars().inspector.clone();
            let hits = self.ivars().hits.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    panels::inspector(&blocks.borrow(), v.bounds(), true, &mut hits.borrow_mut());
                }),
            )
        };
        {
            let hits = self.ivars().hits.clone();
            let weak = weak.clone();
            inspector.on_click(Box::new(move |_, at, _| {
                let key = panels::hit(&hits.borrow(), at);
                if let (Some(k), Some(d)) = (key, weak.load()) {
                    d.inspector_key(&k);
                }
            }));
        }
        let insp_scroll = panel_scroll(
            mtm,
            rect(w - INSPECTOR_W, STATUS_H, INSPECTOR_W, h - STATUS_H),
            &inspector,
            theme::INSPECTOR,
        );
        insp_scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewHeightSizable
                | NSAutoresizingMaskOptions::ViewMinXMargin,
        );
        content.addSubview(&insp_scroll);

        // Canvas.
        let canvas = {
            let state = self.ivars().canvas.clone();
            Painted::new(
                mtm,
                Box::new(move |v, dirty| canvas::paint(&state.borrow(), v.bounds(), dirty)),
            )
        };
        {
            let click = weak.clone();
            canvas.on_click(Box::new(move |_, at, clicks| {
                if let Some(d) = click.load() {
                    d.canvas_click(at, clicks);
                }
            }));
            let weak = weak.clone();
            canvas.on_drag(Box::new(move |_, dx, dy| {
                if let Some(d) = weak.load() {
                    d.canvas_drag(dx, dy);
                }
            }));
        }
        let scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            rect(
                SIDEBAR_W,
                STATUS_H,
                w - SIDEBAR_W - INSPECTOR_W,
                h - STATUS_H,
            ),
        );
        scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        scroll.setHasVerticalScroller(true);
        scroll.setHasHorizontalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setBorderType(NSBorderType::NoBorder);
        scroll.setBackgroundColor(&theme::ns(theme::CANVAS));
        scroll.setAllowsMagnification(true);
        scroll.setMinMagnification(0.2);
        scroll.setMaxMagnification(4.0);
        scroll.setDocumentView(Some(&canvas));
        content.addSubview(&scroll);
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                self,
                sel!(magnifyEnded:),
                Some(NSScrollViewDidEndLiveMagnifyNotification),
                Some(&scroll),
            );
        }

        // Lens bar, shown above the canvas while Lens is on.
        let lens_bar = {
            let state = self.ivars().lens.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    if let Some(ui) = state.borrow_mut().as_mut() {
                        lens::paint_bar(ui, v.bounds());
                    }
                }),
            )
        };
        {
            let state = self.ivars().lens.clone();
            let weak = weak.clone();
            lens_bar.on_click(Box::new(move |_, at, _| {
                let action = state.borrow().as_ref().and_then(|l| lens::bar_hit(l, at));
                if let (Some(a), Some(d)) = (action, weak.load()) {
                    d.bar_action(a);
                }
            }));
        }
        lens_bar.setFrame(rect(
            SIDEBAR_W,
            h - lens::BAR_H,
            w - SIDEBAR_W - INSPECTOR_W,
            lens::BAR_H,
        ));
        lens_bar.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        lens_bar.setHidden(true);
        content.addSubview(&lens_bar);

        // Zoom control.
        let zoom = {
            let state = self.ivars().status.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| panels::zoom_control(state.borrow().zoom, v.bounds())),
            )
        };
        zoom.on_click(Box::new(move |_, at, _| {
            if let (Some(a), Some(d)) = (panels::zoom_hit(at), weak.load()) {
                d.zoom(a);
            }
        }));
        // The zoom control lives in the status bar, so it never covers the
        // diagram.
        zoom.setFrame(rect(
            w - panels::ZOOM_W - 10.0,
            (STATUS_H - panels::ZOOM_H) / 2.0,
            panels::ZOOM_W,
            panels::ZOOM_H,
        ));
        zoom.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        content.addSubview(&zoom);

        window.center();
        window.makeKeyAndOrderFront(None);
        *self.ivars().ui.borrow_mut() = Some(Ui {
            window,
            scroll,
            canvas,
            side_scroll,
            sidebar,
            insp_scroll,
            inspector,
            status,
            zoom,
            lens_bar,
        });
        self.fit_panels();
        self.refit();
    }

    /// Hooks for checking the app's look without a person at the screen:
    /// `MOTIF_VIEW` picks a view by name, `MOTIF_SELECT` selects an element
    /// by name, and `MOTIF_SNAPSHOT=out.png` saves the window and quits.
    fn scripted_start(&self) {
        let ivars = self.ivars();
        if let Ok(name) = std::env::var("MOTIF_VIEW") {
            let index = {
                let model = ivars.model.borrow();
                model.as_ref().and_then(|m| {
                    ivars.views.borrow().iter().position(|id| {
                        m.view(&actor(), id)
                            .is_ok_and(|v| v.name.eq_ignore_ascii_case(&name))
                    })
                })
            };
            match index {
                Some(i) => self.show_view(i),
                None => eprintln!("Motif: MOTIF_VIEW: no view named {name:?}"),
            }
        }
        if let Ok(name) = std::env::var("MOTIF_SELECT") {
            let target = {
                let model = ivars.model.borrow();
                let canvas = ivars.canvas.borrow();
                model.as_ref().and_then(|m| {
                    // An exact name wins over one that only contains it.
                    let want = motif_explore::loose(&name);
                    let mut found: Vec<(bool, ObjectId)> = canvas
                        .decor
                        .iter()
                        .filter(|(_, d)| d.kind == Kind::Element)
                        .filter_map(|(id, d)| {
                            let c = m.get(&actor(), d.concept.as_ref()?).ok()?;
                            let have = motif_explore::loose(&c.name);
                            have.contains(&want).then(|| (have != want, id.clone()))
                        })
                        .collect();
                    found.sort();
                    found.into_iter().next().map(|(_, id)| id)
                })
            };
            if target.is_some() {
                self.clicked(target, 1);
            } else {
                eprintln!("Motif: MOTIF_SELECT: no element in this view named like {name:?}");
            }
        }
        self.scripted_lens();
        if let Ok(out) = std::env::var("MOTIF_SNAPSHOT") {
            if let Some(ui) = ivars.ui.borrow().as_ref() {
                ui.window.displayIfNeeded();
                // The frame view holds the toolbar too.
                let content = ui.window.contentView().expect("content view");
                // SAFETY: the content view is in the window, so its superview is the
                // window's frame view and stays alive while we draw it.
                let view = unsafe { content.superview() }.unwrap_or(content);
                let bounds = view.bounds();
                if let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(bounds) {
                    view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
                    let png = unsafe {
                        rep.representationUsingType_properties(
                            NSBitmapImageFileType::PNG,
                            &NSDictionary::new(),
                        )
                    };
                    match png {
                        Some(data)
                            if data.writeToFile_atomically(&NSString::from_str(&out), true) =>
                        {
                            eprintln!("Motif: saved {out}")
                        }
                        _ => eprintln!("Motif: could not save {out}"),
                    }
                }
            }
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }

    fn open_panel(&self) {
        let mtm = self.mtm();
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(false);
        panel.setMessage(Some(ns_string!(
            "Choose a Motif model folder or an Archi .archimate file"
        )));
        if panel.runModal() == NSModalResponseOK {
            let urls: Retained<NSArray<NSURL>> = panel.URLs();
            if let Some(path) = urls.firstObject().and_then(|u| u.path()) {
                self.open(PathBuf::from(path.to_string()));
            }
        }
    }

    fn open(&self, path: PathBuf) {
        let ivars = self.ivars();
        let window = ivars.ui.borrow().as_ref().map(|u| u.window.clone());
        let model = match load(&path) {
            Ok(m) => m,
            Err(e) => {
                if let Some(w) = &window {
                    w.setTitle(ns_string!("Motif"));
                    w.setSubtitle(&NSString::from_str(&format!("Could not open: {e}")));
                }
                eprintln!("Motif: {}: {e}", path.display());
                return;
            }
        };
        let a = actor();
        let mut views: Vec<(String, String, ObjectId)> = model
            .visible_views(&a)
            .map(|v| (v.name.clone(), notation(v).to_string(), v.id.clone()))
            .collect();
        views.sort_by_key(|x| x.0.to_lowercase());

        let file_name = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = if model.meta().name.is_empty() {
            file_name
        } else {
            model.meta().name.clone()
        };
        let repo = repository(&path);
        if let Some(w) = &window {
            w.setTitle(&NSString::from_str(&name));
            let subtitle = match &repo.branch {
                Some(b) => format!("{} · branch {b}", repo.item),
                None => format!("{} · not in Git", repo.item),
            };
            w.setSubtitle(&NSString::from_str(&subtitle));
        }

        {
            let mut s = ivars.sidebar.borrow_mut();
            s.model = name;
            s.views = views
                .iter()
                .map(|(n, k, _)| (n.clone(), k.clone()))
                .collect();
            s.selected = None;
            let (layers, relationships) = layer_counts(&model, &a);
            s.layers = layers;
            s.relationships = relationships;
            s.repository = vec![
                (
                    if path.is_dir() { "Folder" } else { "File" }.into(),
                    repo.item.clone(),
                ),
                ("In".into(), repo.folder.clone()),
                (
                    "Branch".into(),
                    repo.branch.clone().unwrap_or_else(|| "Not in Git".into()),
                ),
            ];
        }
        *ivars.views.borrow_mut() = views.into_iter().map(|(_, _, id)| id).collect();
        *ivars.model.borrow_mut() = Some(model);
        *ivars.path.borrow_mut() = Some(path);
        ivars.status.borrow_mut().valid = Some(true);
        if let Some(b) = ivars.valid.borrow().as_ref() {
            b.setHidden(false);
        }
        let first = if ivars.views.borrow().is_empty() {
            None
        } else {
            Some(0)
        };
        match first {
            Some(i) => self.show_view(i),
            None => {
                ivars.canvas.borrow_mut().scene = None;
                self.refresh_all();
            }
        }
    }

    fn show_view(&self, index: usize) {
        self.leave_lens();
        let ivars = self.ivars();
        let a = actor();
        {
            let model = ivars.model.borrow();
            let Some(model) = model.as_ref() else { return };
            let Some(id) = ivars.views.borrow().get(index).cloned() else {
                return;
            };
            let Ok(view) = model.view(&a, &id) else {
                return;
            };
            let scene = motif_render::scene(model, &a, &id).ok();
            let (decor, lines) = decorate(model, &a, view);
            let elements = decor.values().filter(|d| d.kind == Kind::Element).count();
            let relationships = scene
                .as_ref()
                .map(|s| {
                    s.items
                        .iter()
                        .filter(|i| matches!(i, Item::Line { .. }))
                        .count()
                })
                .unwrap_or(0);
            let viewpoint = view
                .viewpoint
                .as_ref()
                .and_then(|vp| model.registry().viewpoint(view.ty.package(), vp))
                .map(|vp| format!("{} viewpoint", vp.name))
                .unwrap_or_else(|| format!("{} view", notation(view)));
            ivars.status.borrow_mut().left = format!(
                "{}   ·   {viewpoint}   ·   {elements} elements   ·   {relationships} relationships",
                display_name(&view.name)
            );
            *ivars.inspector.borrow_mut() = view_blocks(model, view, elements, relationships);
            let mut c = ivars.canvas.borrow_mut();
            c.scene = scene;
            c.decor = decor;
            c.selected = None;
            *ivars.lines.borrow_mut() = lines;
        }
        ivars.current.set(Some(index));
        ivars.sidebar.borrow_mut().selected = Some(index);
        ivars.status.borrow_mut().selection = None;
        self.zoom(ZoomAction::FitWidth);
        self.refresh_all();
    }

    /// The canvas was clicked on `hit` (a shape or line id, or nothing).
    fn clicked(&self, hit: Option<ObjectId>, clicks: isize) {
        let ivars = self.ivars();
        // Double-clicking a view reference opens that view.
        if clicks >= 2 {
            let target = hit.as_ref().and_then(|id| {
                ivars
                    .canvas
                    .borrow()
                    .decor
                    .get(id)
                    .and_then(|d| d.view_ref.clone())
            });
            if let Some(view) = target {
                let index = ivars.views.borrow().iter().position(|v| *v == view);
                if let Some(i) = index {
                    self.show_view(i);
                    return;
                }
            }
        }
        let concept = hit.as_ref().and_then(|id| {
            let c = ivars.canvas.borrow();
            match c.decor.get(id) {
                Some(d) => d.concept.clone(),
                None => ivars.lines.borrow().get(id).cloned().flatten(),
            }
        });
        let blocks = {
            let model = ivars.model.borrow();
            let Some(model) = model.as_ref() else { return };
            let a = actor();
            let selected = concept.as_ref().and_then(|id| model.get(&a, id).ok());
            ivars.status.borrow_mut().selection = selected.map(|c| {
                let kind = if c.endpoints.is_some() {
                    format!("{} relationship", theme::relation_label(c.ty.local_name()))
                } else {
                    theme::type_label(c.ty.local_name())
                };
                if c.name.is_empty() {
                    kind
                } else {
                    format!("{} ({kind})", c.name)
                }
            });
            match selected {
                Some(c) => concept_blocks(model, &a, c),
                None => {
                    let current = ivars.current.get();
                    let view = current
                        .and_then(|i| ivars.views.borrow().get(i).cloned())
                        .and_then(|id| model.view(&a, &id).ok().cloned());
                    match view {
                        Some(v) => {
                            let c = ivars.canvas.borrow();
                            let elements =
                                c.decor.values().filter(|d| d.kind == Kind::Element).count();
                            let relationships = ivars.lines.borrow().len();
                            view_blocks(model, &v, elements, relationships)
                        }
                        None => vec![],
                    }
                }
            }
        };
        ivars.canvas.borrow_mut().selected = hit;
        *ivars.inspector.borrow_mut() = blocks;
        self.refresh_all();
    }

    fn zoom(&self, action: ZoomAction) {
        {
            let ui = self.ivars().ui.borrow();
            let Some(ui) = ui.as_ref() else { return };
            let scroll = &ui.scroll;
            let now = scroll.magnification();
            let visible = scroll.documentVisibleRect();
            let centre = NSPoint::new(
                visible.origin.x + visible.size.width / 2.0,
                visible.origin.y + visible.size.height / 2.0,
            );
            match action {
                ZoomAction::In => scroll.setMagnification_centeredAtPoint(now * 1.25, centre),
                ZoomAction::Out => scroll.setMagnification_centeredAtPoint(now / 1.25, centre),
                ZoomAction::Actual => scroll.setMagnification_centeredAtPoint(1.0, centre),
                ZoomAction::Fit | ZoomAction::FitWidth => {
                    let room = scroll.contentSize();
                    let width_only = action == ZoomAction::FitWidth;
                    let fit = self
                        .ivars()
                        .canvas
                        .borrow()
                        .scene
                        .as_ref()
                        .map(|s| {
                            let pad = 2.0 * canvas::PAD;
                            let across = room.width / (s.bounds.w + pad);
                            if width_only {
                                // Opening a view: readable first, scroll for the rest.
                                across.max(0.8)
                            } else {
                                across.min(room.height / (s.bounds.h + pad))
                            }
                        })
                        .unwrap_or(1.0)
                        .clamp(0.25, 1.0);
                    scroll.setMagnification(fit);
                }
            }
        }
        self.refit();
        if matches!(action, ZoomAction::Fit | ZoomAction::FitWidth) {
            if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                ui.canvas.scrollPoint(NSPoint::new(0.0, 0.0));
            }
        }
        self.show_zoom();
    }

    fn show_zoom(&self) {
        let ui = self.ivars().ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        self.ivars().status.borrow_mut().zoom = ui.scroll.magnification();
        ui.status.redraw();
        ui.zoom.redraw();
    }

    /// Size the canvas to the visible area.
    fn refit(&self) {
        let ui = self.ivars().ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let visible = ui.scroll.contentView().bounds().size;
        let size = self.ivars().canvas.borrow_mut().fit(visible);
        ui.canvas.setFrameSize(size);
        ui.canvas.redraw();
    }

    /// Size the sidebar and inspector to their content.
    fn fit_panels(&self) {
        let ui = self.ivars().ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let side = ui.side_scroll.contentView().bounds().size;
        let h = panels::sidebar(
            &mut self.ivars().sidebar.borrow_mut(),
            rect(0.0, 0.0, side.width, side.height),
            false,
        );
        ui.sidebar
            .setFrameSize(NSSize::new(side.width, h.max(side.height)));
        let insp = ui.insp_scroll.contentView().bounds().size;
        let h = panels::inspector(
            &self.ivars().inspector.borrow(),
            rect(0.0, 0.0, insp.width, insp.height),
            false,
            &mut Hits::new(),
        );
        ui.inspector
            .setFrameSize(NSSize::new(insp.width, h.max(insp.height)));
        ui.sidebar.redraw();
        ui.inspector.redraw();
    }

    fn refresh_all(&self) {
        self.fit_panels();
        self.refit();
        self.show_zoom();
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.inspector.scrollPoint(NSPoint::new(0.0, 0.0));
            ui.status.redraw();
            ui.zoom.redraw();
        }
    }
}

// ---------------------------------------------------------------------------
// Lens

impl Delegate {
    /// The concept behind the canvas selection, if any.
    fn selected_concept(&self) -> Option<ObjectId> {
        let ivars = self.ivars();
        let c = ivars.canvas.borrow();
        let id = c.selected.as_ref()?;
        match c.decor.get(id) {
            Some(d) => d.concept.clone(),
            None => ivars.lines.borrow().get(id).cloned().flatten(),
        }
    }

    fn set_mode(&self, segment: isize) {
        if let Some(seg) = self.ivars().mode.borrow().as_ref() {
            seg.setSelectedSegment(segment);
        }
    }

    /// Open Lens centred on `centre`, or on the best-connected element.
    fn enter_lens(&self, centre: Option<ObjectId>) {
        let ivars = self.ivars();
        let made = {
            let model = ivars.model.borrow();
            model
                .as_ref()
                .and_then(|m| LensUi::new(m, &actor(), centre.as_ref()))
        };
        let Some(made) = made else {
            self.set_mode(0);
            return;
        };
        let was_on = ivars.lens.borrow().is_some();
        *ivars.lens.borrow_mut() = Some(made);
        if !was_on {
            if let Some(ui) = ivars.ui.borrow().as_ref() {
                ui.lens_bar.setHidden(false);
                let f = ui.scroll.frame();
                ui.scroll.setFrame(rect(
                    f.origin.x,
                    f.origin.y,
                    f.size.width,
                    f.size.height - lens::BAR_H,
                ));
            }
        }
        ivars.sidebar.borrow_mut().selected = None;
        ivars.lines.borrow_mut().clear();
        self.set_mode(1);
        self.show_lens(true);
    }

    /// Put the window back as it was before Lens, without showing a view.
    fn leave_lens(&self) {
        let ivars = self.ivars();
        if ivars.lens.borrow_mut().take().is_none() {
            return;
        }
        ivars.canvas.borrow_mut().lens = None;
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.lens_bar.setHidden(true);
            let f = ui.scroll.frame();
            ui.scroll.setFrame(rect(
                f.origin.x,
                f.origin.y,
                f.size.width,
                f.size.height + lens::BAR_H,
            ));
        }
        self.set_mode(0);
    }

    /// Back to Model mode, on the view that was showing.
    fn exit_lens(&self) {
        if self.ivars().lens.borrow().is_none() {
            return;
        }
        let index = self.ivars().current.get().unwrap_or(0);
        if index < self.ivars().views.borrow().len() {
            self.show_view(index);
        } else {
            self.leave_lens();
            self.ivars().canvas.borrow_mut().scene = None;
            self.refresh_all();
        }
    }

    /// Put the current Lens picture on the canvas. Only the canvas changes,
    /// so this is cheap enough for every animation frame.
    fn lens_frame(&self) {
        let ivars = self.ivars();
        {
            let lens = ivars.lens.borrow();
            let Some(l) = lens.as_ref() else { return };
            let model = ivars.model.borrow();
            let Some(model) = model.as_ref() else { return };
            let (scene, decor, overlay) = l.frame(model.registry());
            let mut c = ivars.canvas.borrow_mut();
            c.scene = Some(scene);
            c.decor = decor;
            c.lens = Some(overlay);
            c.selected = l.selected_id();
        }
        self.refit();
    }

    /// Show Lens after a change: canvas, inspector, status and bar. With
    /// `fit`, zoom so the whole picture shows.
    fn show_lens(&self, fit: bool) {
        let ivars = self.ivars();
        if std::env::var_os("MOTIF_SNAPSHOT").is_some() {
            if let Some(l) = ivars.lens.borrow_mut().as_mut() {
                l.settle();
            }
        }
        let animating = {
            let lens = ivars.lens.borrow();
            let Some(l) = lens.as_ref() else { return };
            let model = ivars.model.borrow();
            let Some(model) = model.as_ref() else { return };
            let a = actor();
            *ivars.inspector.borrow_mut() = l.inspector(model, &a);
            let mut st = ivars.status.borrow_mut();
            st.left = l.status();
            st.selection = l
                .session
                .selected
                .map(|n| l.graph.node(n))
                .map(|i| format!("{} ({})", i.name, theme::type_label(i.ty.local_name())));
            l.animating()
        };
        self.lens_frame();
        if fit {
            self.zoom(ZoomAction::Fit);
        }
        self.refresh_all();
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.lens_bar.redraw();
        }
        if animating {
            self.schedule_tick();
        }
    }

    fn schedule_tick(&self) {
        if self.ivars().ticking.replace(true) {
            return;
        }
        let none: Option<&AnyObject> = None;
        let delay: f64 = 1.0 / 60.0;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(lensTick:),
                withObject: none,
                afterDelay: delay
            ];
        }
    }

    /// A click on the canvas: in Lens, a "+N" badge grows that element, a
    /// click selects and a double-click centres; otherwise the diagram's own
    /// handling.
    fn canvas_click(&self, at: NSPoint, clicks: isize) {
        let ivars = self.ivars();
        if ivars.lens.borrow().is_none() {
            let hit = ivars.canvas.borrow().hit(at);
            self.clicked(hit, clicks);
            return;
        }
        let (badge, node) = {
            let c = ivars.canvas.borrow();
            let q = c.to_scene(at);
            let o = c.lens.as_ref();
            (o.and_then(|o| o.badge_at(q)), o.and_then(|o| o.node_at(q)))
        };
        let moved = {
            let mut lens = ivars.lens.borrow_mut();
            let Some(l) = lens.as_mut() else { return };
            l.note = None;
            let moved = match (badge, node) {
                (Some(n), _) => {
                    l.session.grow_at(&l.graph, n);
                    l.session.selected = Some(n);
                    true
                }
                (None, Some(n)) if clicks >= 2 => {
                    l.session.focus(&l.graph, n);
                    true
                }
                (None, Some(n)) => {
                    l.session.selected = Some(n);
                    // In 3D, a faded element brings its floor into focus.
                    l.follow(n)
                }
                (None, None) => {
                    l.session.selected = None;
                    false
                }
            };
            if moved && badge.is_some() || clicks >= 2 && node.is_some() {
                l.relayout(true);
            }
            moved
        };
        self.show_lens(moved);
    }

    /// Dragging turns the 3D picture.
    fn canvas_drag(&self, dx: f64, dy: f64) {
        let turned = self
            .ivars()
            .lens
            .borrow_mut()
            .as_mut()
            .is_some_and(|l| l.turn(dx, dy));
        if turned {
            self.lens_frame();
        }
    }

    /// A button in the inspector.
    fn inspector_key(&self, key: &str) {
        if let Some(id) = key.strip_prefix("lens:") {
            self.enter_lens(Some(ObjectId(id.to_string())));
            return;
        }
        if key == "save" {
            self.save_lens();
            return;
        }
        let fit = {
            let mut lens = self.ivars().lens.borrow_mut();
            let Some(l) = lens.as_mut() else { return };
            l.note = lens::inspector_action(l, key);
            !key.starts_with("go:")
        };
        self.show_lens(fit);
    }

    /// A control in the Lens bar.
    fn bar_action(&self, a: lens::BarAction) {
        if a == lens::BarAction::Save {
            self.save_lens();
            return;
        }
        {
            let mut lens = self.ivars().lens.borrow_mut();
            let Some(l) = lens.as_mut() else { return };
            l.note = lens::act(l, a);
        }
        self.show_lens(true);
    }

    /// Keep what Lens shows as an ordinary view in the model.
    fn save_lens(&self) {
        let ivars = self.ivars();
        let made = {
            let lens = ivars.lens.borrow();
            let Some(l) = lens.as_ref() else { return };
            let g = &l.graph;
            let name = match &l.session.mode {
                motif_explore::Mode::Explore => {
                    format!("Around {}", g.node(l.session.centre).name)
                }
                motif_explore::Mode::Impact(i) => match i.flow {
                    motif_explore::Flow::Downstream => {
                        format!("If {} fails", g.node(i.start).name)
                    }
                    motif_explore::Flow::Upstream => {
                        format!("What {} relies on", g.node(i.start).name)
                    }
                },
                motif_explore::Mode::Route { from, to, .. } => {
                    format!("From {} to {}", g.node(*from).name, g.node(*to).name)
                }
            };
            (name.clone(), l.to_view(&name))
        };
        let (name, view) = made;
        let id = view.id.clone();
        let result = {
            let mut model = ivars.model.borrow_mut();
            let Some(model) = model.as_mut() else { return };
            model.apply(
                &actor(),
                vec![motif_model::Command::CreateView(Box::new(view))],
            )
        };
        let note = match result {
            Ok(()) => {
                ivars.views.borrow_mut().push(id);
                ivars
                    .sidebar
                    .borrow_mut()
                    .views
                    .push((name.clone(), "ArchiMate".into()));
                format!(
                    "Saved as the view \u{201c}{name}\u{201d}. It is in the sidebar; writing it to disk comes with editing."
                )
            }
            Err(e) => format!("Could not save the view: {e}"),
        };
        if let Some(l) = ivars.lens.borrow_mut().as_mut() {
            l.note = Some(note);
        }
        self.show_lens(false);
    }

    /// `MOTIF_LENS=<element>` opens Lens for snapshots, with
    /// `MOTIF_LENS_LAYOUT=layers`, `MOTIF_LENS_HIDE=<layers>`,
    /// `MOTIF_LENS_GROW=<elements>`, `MOTIF_LENS_SELECT=<element>`,
    /// `MOTIF_LENS_LAYOUT=3d` with `MOTIF_LENS_TURN=<yaw>,<pitch>`,
    /// `MOTIF_LENS_IMPACT=down|up` and `MOTIF_LENS_ROUTE=<element>`.
    fn scripted_lens(&self) {
        let Ok(name) = std::env::var("MOTIF_LENS") else {
            return;
        };
        self.enter_lens(None);
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let mut key: Option<&str> = None;
        {
            let mut lens = self.ivars().lens.borrow_mut();
            let Some(l) = lens.as_mut() else { return };
            let warn =
                |what: &str, n: &str| eprintln!("Motif: {what}: no element named like {n:?}");
            if !name.is_empty() {
                match l.find(&name) {
                    // A fresh session, so the trail starts here.
                    Some(n) => l.session = motif_explore::Session::new(&l.graph, n),
                    None => warn("MOTIF_LENS", &name),
                }
            }
            match env("MOTIF_LENS_LAYOUT")
                .map(|v| v.to_lowercase())
                .as_deref()
            {
                Some("layers") => l.arrangement = motif_explore::Arrangement::Layers,
                Some("3d") | Some("depth") => l.arrangement = motif_explore::Arrangement::Depth,
                _ => {}
            }
            for part in env("MOTIF_LENS_HIDE").unwrap_or_default().split(',') {
                if let Some(layer) = motif_explore::Layer::parse(part.trim()) {
                    l.session.toggle_layer(&l.graph, layer);
                }
            }
            for part in env("MOTIF_LENS_GROW").unwrap_or_default().split(',') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                match l.find(part) {
                    Some(n) => l.session.grow_at(&l.graph, n),
                    None => warn("MOTIF_LENS_GROW", part),
                }
            }
            if let Some(n) = env("MOTIF_LENS_SELECT") {
                match l.find(&n) {
                    Some(found) => l.session.selected = Some(found),
                    None => warn("MOTIF_LENS_SELECT", &n),
                }
            }
            if let Some(n) = env("MOTIF_LENS_ROUTE") {
                match l.find(&n) {
                    Some(found) => {
                        l.session.selected = Some(found);
                        key = Some("route");
                    }
                    None => warn("MOTIF_LENS_ROUTE", &n),
                }
            } else if let Some(d) = env("MOTIF_LENS_IMPACT") {
                key = Some(if d == "up" { "up" } else { "down" });
            }
            l.relayout(false);
            // MOTIF_LENS_TURN=<yaw>,<pitch> in degrees, for 3D.
            if let Some(t) = env("MOTIF_LENS_TURN") {
                let v: Vec<f64> = t.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if let [yaw, pitch] = v[..] {
                    l.set_camera(motif_render::lens::Camera {
                        yaw: yaw.to_radians(),
                        pitch: pitch.to_radians(),
                        lift: 1.0,
                    });
                }
            }
        }
        match key {
            Some(k) => self.inspector_key(k),
            None => self.show_lens(true),
        }
        // MOTIF_LENS_FOCUS=<layer>|all picks the floor in focus, for 3D,
        // once the question has filled the floors.
        if let Some(f) = env("MOTIF_LENS_FOCUS") {
            if let Some(l) = self.ivars().lens.borrow_mut().as_mut() {
                l.focus_floor(motif_explore::Layer::parse(&f));
                l.settle();
            }
            self.show_lens(true);
        }
    }
}

/// A scroll view holding one hand-drawn panel.
fn panel_scroll(
    mtm: MainThreadMarker,
    frame: NSRect,
    panel: &Painted,
    background: Colour,
) -> Retained<NSScrollView> {
    let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), frame);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setBorderType(NSBorderType::NoBorder);
    scroll.setBackgroundColor(&theme::ns(background));
    scroll.setDocumentView(Some(panel));
    scroll
}

// ---------------------------------------------------------------------------
// Model → display data

fn notation(view: &View) -> &'static str {
    match view.ty.local_name() {
        "SketchModel" => "Sketch",
        "CanvasModel" => "Canvas",
        _ => "ArchiMate",
    }
}

fn display_name(name: &str) -> &str {
    if name.is_empty() {
        "(unnamed)"
    } else {
        name
    }
}

struct Repo {
    /// The file or folder opened.
    item: String,
    /// The folder it sits in, shown with a ~ for the home folder.
    folder: String,
    branch: Option<String>,
}

/// Where the model lives and, if it is in a Git work tree, which branch.
fn repository(path: &Path) -> Repo {
    let start = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().map(Path::to_path_buf).unwrap_or_default()
    };
    let start = start.canonicalize().unwrap_or(start);
    let item = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let shown = if path.is_dir() {
        start
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or(start.clone())
    } else {
        start.clone()
    };
    let folder = match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && shown.starts_with(&home) => format!(
            "~{}",
            shown
                .display()
                .to_string()
                .trim_start_matches(home.as_str())
        ),
        _ => shown.display().to_string(),
    };
    for dir in start.ancestors() {
        let head = dir.join(".git").join("HEAD");
        if let Ok(text) = std::fs::read_to_string(&head) {
            let branch = text
                .trim()
                .strip_prefix("ref: refs/heads/")
                .map(str::to_string)
                .unwrap_or_else(|| "detached".into());
            return Repo {
                item,
                folder,
                branch: Some(branch),
            };
        }
    }
    Repo {
        item,
        folder,
        branch: None,
    }
}

fn layer_counts(model: &Model, actor: &Actor) -> (Vec<(Layer, usize)>, usize) {
    let mut counts: HashMap<Layer, usize> = HashMap::new();
    let mut relationships = 0;
    for c in model.visible(actor) {
        if c.endpoints.is_some() {
            relationships += 1;
        } else {
            *counts
                .entry(Layer::of(model.registry(), &c.ty))
                .or_default() += 1;
        }
    }
    let layers = Layer::ALL
        .iter()
        .filter_map(|l| counts.get(l).map(|n| (*l, *n)))
        .collect();
    (layers, relationships)
}

type Decorations = (
    HashMap<ObjectId, Decor>,
    HashMap<ObjectId, Option<ObjectId>>,
);

/// What the canvas needs to know about each shape and line in a view.
fn decorate(model: &Model, actor: &Actor, view: &View) -> Decorations {
    fn connections(cs: &[ViewConnection], lines: &mut HashMap<ObjectId, Option<ObjectId>>) {
        for c in cs {
            lines.insert(c.id.clone(), c.relationship.clone());
            connections(&c.connections, lines);
        }
    }
    fn walk(
        model: &Model,
        actor: &Actor,
        objects: &[ViewObject],
        decor: &mut HashMap<ObjectId, Decor>,
        lines: &mut HashMap<ObjectId, Option<ObjectId>>,
    ) {
        let registry = model.registry();
        for o in objects {
            let fill = o.style.get("fillColor").and_then(|c| Colour::parse(c));
            let concept = o.concept.as_ref().and_then(|id| model.get(actor, id).ok());
            let d = match (o.ty.local_name(), concept) {
                ("Group", _) => Decor {
                    kind: Kind::Group,
                    icon: "Group".into(),
                    type_label: "Group".into(),
                    swatch: Swatch::around(fill.unwrap_or(theme::WHITE)),
                    concept: None,
                    view_ref: None,
                    has_children: !o.children.is_empty(),
                },
                ("Note", _) => Decor {
                    kind: Kind::Note,
                    icon: "Note".into(),
                    type_label: "Note".into(),
                    swatch: Swatch::around(fill.unwrap_or(theme::WHITE)),
                    concept: None,
                    view_ref: None,
                    has_children: !o.children.is_empty(),
                },
                ("DiagramModelReference", _) => Decor {
                    kind: Kind::Reference,
                    icon: "View".into(),
                    type_label: "View".into(),
                    swatch: match fill {
                        Some(f) => Swatch::around(f),
                        None => Layer::Other.swatch(),
                    },
                    concept: None,
                    view_ref: o.view_ref.clone(),
                    has_children: !o.children.is_empty(),
                },
                (_, Some(c)) => {
                    let local = c.ty.local_name().to_string();
                    let spec = c.specialisation.as_ref().and_then(|id| {
                        model
                            .meta()
                            .specialisations
                            .iter()
                            .find(|s| &s.id == id)
                            .map(|s| s.name.clone())
                    });
                    Decor {
                        kind: Kind::Element,
                        type_label: spec.unwrap_or_else(|| theme::type_label(&local)),
                        swatch: theme::swatch_for(registry, &c.ty, fill),
                        icon: local,
                        concept: Some(c.id.clone()),
                        view_ref: None,
                        has_children: !o.children.is_empty(),
                    }
                }
                (other, None) => Decor {
                    kind: Kind::Other,
                    icon: String::new(),
                    type_label: theme::type_label(other),
                    swatch: Swatch::around(fill.unwrap_or(theme::WHITE)),
                    concept: None,
                    view_ref: None,
                    has_children: !o.children.is_empty(),
                },
            };
            decor.insert(o.id.clone(), d);
            connections(&o.connections, lines);
            walk(model, actor, &o.children, decor, lines);
        }
    }
    let mut decor = HashMap::new();
    let mut lines = HashMap::new();
    walk(model, actor, &view.children, &mut decor, &mut lines);
    (decor, lines)
}

fn properties(blocks: &mut Vec<Block>, props: &[motif_model::Property]) {
    blocks.push(Block::Section("Properties".into()));
    if props.is_empty() {
        blocks.push(Block::Muted("No properties".into()));
    }
    for p in props {
        blocks.push(Block::Field(p.key.clone(), p.value.clone()));
    }
}

fn view_blocks(model: &Model, view: &View, elements: usize, relationships: usize) -> Vec<Block> {
    let viewpoint = view
        .viewpoint
        .as_ref()
        .and_then(|vp| model.registry().viewpoint(view.ty.package(), vp))
        .map(|vp| format!("{} viewpoint", vp.name))
        .unwrap_or_else(|| "No viewpoint".into());
    let mut b = vec![Block::Header {
        icon: "View".into(),
        swatch: Layer::Other.swatch(),
        title: display_name(&view.name).to_string(),
        subtitle: format!("{} view · {viewpoint}", notation(view)),
    }];
    if let Some(class) = view.label.as_ref().and_then(|l| l.classification.clone()) {
        b.push(Block::Badge(class));
    }
    if !view.documentation.is_empty() {
        b.push(Block::Section("Documentation".into()));
        b.push(Block::Para(view.documentation.clone()));
    }
    b.push(Block::Section("Contents".into()));
    b.push(Block::Field("Elements".into(), elements.to_string()));
    b.push(Block::Field(
        "Relationships".into(),
        relationships.to_string(),
    ));
    properties(&mut b, &view.properties);
    b.push(Block::Section("Tip".into()));
    b.push(Block::Muted(
        "Click an element or relationship to inspect it. Pinch or use ⌘+ and ⌘− to zoom.".into(),
    ));
    b
}

fn concept_blocks(model: &Model, actor: &Actor, c: &Concept) -> Vec<Block> {
    let registry = model.registry();
    let local = c.ty.local_name();
    let name_of = |id: &ObjectId| {
        model
            .get(actor, id)
            .map(|x| display_name(&x.name).to_string())
            .unwrap_or_else(|_| "(hidden)".into())
    };
    let spec = c.specialisation.as_ref().and_then(|id| {
        model
            .meta()
            .specialisations
            .iter()
            .find(|s| &s.id == id)
            .map(|s| s.name.clone())
    });
    let is_relationship = c.endpoints.is_some();
    let title = if c.name.is_empty() && is_relationship {
        theme::relation_label(local)
    } else {
        display_name(&c.name).to_string()
    };
    let type_name = if is_relationship {
        format!("{} relationship", theme::relation_label(local))
    } else {
        theme::type_label(local)
    };
    let subtitle = match &spec {
        Some(s) => format!("{s} · {type_name}"),
        None => type_name,
    };
    let swatch = if is_relationship {
        Layer::Other.swatch()
    } else {
        theme::swatch_for(registry, &c.ty, None)
    };
    let mut b = vec![Block::Header {
        icon: local.to_string(),
        swatch,
        title,
        subtitle,
    }];
    if let Some(class) = c.label.as_ref().and_then(|l| l.classification.clone()) {
        b.push(Block::Badge(class));
    }
    if !is_relationship {
        b.push(Block::Button {
            label: "Explore in Lens".into(),
            key: format!("lens:{}", c.id),
            primary: false,
        });
    }
    if let Some(e) = &c.endpoints {
        b.push(Block::Section("Connects".into()));
        b.push(Block::Field("From".into(), name_of(&e.source)));
        b.push(Block::Field("To".into(), name_of(&e.target)));
    }
    for (key, value) in &c.attributes {
        b.push(Block::Field(theme::type_label(key), value_text(value)));
    }
    if !c.documentation.is_empty() {
        b.push(Block::Section("Documentation".into()));
        b.push(Block::Para(c.documentation.clone()));
    }
    properties(&mut b, &c.properties);
    if !is_relationship {
        b.push(Block::Section("Relationships".into()));
        let mut rels: Vec<Block> = model
            .relationships_of(&c.id)
            .filter(|r| model.get(actor, &r.id).is_ok())
            .filter_map(|r| {
                let e = r.endpoints.as_ref()?;
                let outgoing = e.source == c.id;
                let other = if outgoing { &e.target } else { &e.source };
                Some(Block::Link {
                    outgoing,
                    kind: theme::relation_label(r.ty.local_name()),
                    name: name_of(other),
                })
            })
            .collect();
        if rels.is_empty() {
            b.push(Block::Muted("No relationships".into()));
        }
        let more = rels.len().saturating_sub(24);
        rels.truncate(24);
        b.extend(rels);
        if more > 0 {
            b.push(Block::Muted(format!("and {more} more")));
        }
    }
    let shown_in: Vec<String> = model
        .visible_views(actor)
        .filter(|v| view_shows(v, &c.id))
        .map(|v| display_name(&v.name).to_string())
        .collect();
    b.push(Block::Section("Shown in views".into()));
    if shown_in.is_empty() {
        b.push(Block::Muted("Not in any view".into()));
    }
    for v in shown_in.iter().take(12) {
        b.push(Block::Item(v.clone()));
    }
    if shown_in.len() > 12 {
        b.push(Block::Muted(format!("and {} more", shown_in.len() - 12)));
    }
    b
}

fn value_text(v: &impl std::fmt::Debug) -> String {
    let s = format!("{v:?}");
    // Values print as e.g. `Str("write")`; keep what's inside.
    match (s.find('('), s.rfind(')')) {
        (Some(a), Some(z)) if z > a => s[a + 1..z].trim_matches('"').to_string(),
        _ => s,
    }
}

fn view_shows(view: &View, concept: &ObjectId) -> bool {
    fn objects(os: &[ViewObject], id: &ObjectId) -> bool {
        os.iter().any(|o| {
            o.concept.as_ref() == Some(id) || objects(&o.children, id) || lines(&o.connections, id)
        })
    }
    fn lines(cs: &[ViewConnection], id: &ObjectId) -> bool {
        cs.iter()
            .any(|c| c.relationship.as_ref() == Some(id) || lines(&c.connections, id))
    }
    objects(&view.children, concept)
}

// ---------------------------------------------------------------------------
// Menu and start-up

fn menu(mtm: MainThreadMarker, delegate: &Delegate) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    let item = |title: &NSString, action, key: &NSString| unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), title, action, key)
    };
    let mine = |title: &NSString, action, key: &NSString| {
        let i = item(title, action, key);
        unsafe { i.setTarget(Some(delegate)) };
        i
    };
    // App menu.
    let app_item = NSMenuItem::new(mtm);
    let app_menu = NSMenu::new(mtm);
    app_menu.addItem(&item(
        ns_string!("Quit Motif"),
        Some(sel!(terminate:)),
        ns_string!("q"),
    ));
    app_item.setSubmenu(Some(&app_menu));
    bar.addItem(&app_item);
    // File menu.
    let file_item = NSMenuItem::new(mtm);
    let file_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("File"));
    file_menu.addItem(&mine(
        ns_string!("Open…"),
        Some(sel!(openDocument:)),
        ns_string!("o"),
    ));
    file_menu.addItem(&item(
        ns_string!("Close Window"),
        Some(sel!(performClose:)),
        ns_string!("w"),
    ));
    file_item.setSubmenu(Some(&file_menu));
    bar.addItem(&file_item);
    // View menu.
    let view_item = NSMenuItem::new(mtm);
    let view_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("View"));
    view_menu.addItem(&mine(
        ns_string!("Zoom In"),
        Some(sel!(zoomIn:)),
        ns_string!("="),
    ));
    view_menu.addItem(&mine(
        ns_string!("Zoom Out"),
        Some(sel!(zoomOut:)),
        ns_string!("-"),
    ));
    view_menu.addItem(&mine(
        ns_string!("Actual Size"),
        Some(sel!(zoomActual:)),
        ns_string!("0"),
    ));
    view_menu.addItem(&mine(
        ns_string!("Zoom to Fit"),
        Some(sel!(zoomFit:)),
        ns_string!("9"),
    ));
    view_item.setSubmenu(Some(&view_menu));
    bar.addItem(&view_item);
    bar
}

pub fn run(path: Option<PathBuf>) {
    let mtm = MainThreadMarker::new().expect("the app starts on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    // The palette is designed for light mode; dark mode comes later.
    let aqua = NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua });
    app.setAppearance(aqua.as_deref());
    let delegate = Delegate::new(mtm, path);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.setMainMenu(Some(&menu(mtm, &delegate)));
    app.run();
}
