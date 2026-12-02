//! AppKit shell: a window with a view picker and a canvas.

use motif_model::security::Actor;
use motif_model::{Model, ObjectId};
use motif_render::{Align, Colour, Dash, Figure, HeadShape, Item, Point, Rect, Scene};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAffineTransformNSAppKitAdditions, NSApplication, NSApplicationActivationPolicy,
    NSApplicationDelegate, NSAutoresizingMaskOptions, NSBackingStoreType, NSBezierPath, NSColor,
    NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSMenu, NSMenuItem,
    NSModalResponseOK, NSOpenPanel, NSPopUpButton, NSScrollView, NSStringDrawing, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{
    ns_string, NSAffineTransform, NSArray, NSDictionary, NSNotification, NSObject,
    NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

const BAR: f64 = 36.0;

fn actor() -> Actor {
    Actor::person(std::env::var("USER").unwrap_or_else(|_| "motif".into()))
}

fn load(path: &std::path::Path) -> Result<Model, String> {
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

// ---------------------------------------------------------------------------
// Canvas

#[derive(Default)]
pub struct CanvasIvars {
    scene: RefCell<Option<Scene>>,
}

define_class!(
    /// Draws one `Scene`. Flipped, so y grows downwards as in Archi.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "MotifCanvas"]
    #[ivars = CanvasIvars]
    pub struct Canvas;

    impl Canvas {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            NSColor::whiteColor().setFill();
            NSBezierPath::fillRect(self.bounds());
            if let Some(scene) = self.ivars().scene.borrow().as_ref() {
                draw_scene(scene);
            }
        }
    }
);

impl Canvas {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(CanvasIvars::default());
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 300.0));
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    fn show(&self, scene: Option<Scene>) {
        let size = scene
            .as_ref()
            .map(|s| NSSize::new(s.bounds.w, s.bounds.h))
            .unwrap_or(NSSize::new(400.0, 300.0));
        *self.ivars().scene.borrow_mut() = scene;
        self.setFrameSize(size);
        self.setNeedsDisplay(true);
    }
}

fn colour(c: Colour) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(
        c.0 as f64 / 255.0,
        c.1 as f64 / 255.0,
        c.2 as f64 / 255.0,
        1.0,
    )
}

fn rect(r: &Rect) -> NSRect {
    NSRect::new(NSPoint::new(r.x, r.y), NSSize::new(r.w, r.h))
}

fn pt(p: Point) -> NSPoint {
    NSPoint::new(p.x, p.y)
}

fn draw_scene(scene: &Scene) {
    // Scene coordinates can start anywhere; move them to the view's origin.
    let shift = NSAffineTransform::transform();
    shift.translateXBy_yBy(-scene.bounds.x, -scene.bounds.y);
    shift.concat();
    for item in &scene.items {
        match item {
            Item::Box {
                rect: r,
                figure,
                fill,
                stroke,
                label,
                ..
            } => {
                let path = match figure {
                    Figure::Rectangle | Figure::Note | Figure::Group => {
                        NSBezierPath::bezierPathWithRect(rect(r))
                    }
                    Figure::Rounded => {
                        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect(r), 10.0, 10.0)
                    }
                    Figure::Junction { .. } => NSBezierPath::bezierPathWithOvalInRect(rect(r)),
                };
                if let Some(f) = fill {
                    colour(*f).setFill();
                    path.fill();
                }
                if let Figure::Junction { or: false } = figure {
                    colour(*stroke).setFill();
                    path.fill();
                }
                colour(*stroke).setStroke();
                path.setLineWidth(1.0);
                path.stroke();
                if *figure == Figure::Group {
                    let tab = NSBezierPath::bezierPathWithRect(NSRect::new(
                        NSPoint::new(r.x, r.y),
                        NSSize::new(r.w, 18.0),
                    ));
                    tab.stroke();
                }
                if let Some(l) = label {
                    let placed = motif_render::place_label(r, *figure, l);
                    for (text, p) in &placed.lines {
                        draw_text(text, p, placed.align, l.size, l.colour);
                    }
                }
            }
            Item::Line {
                points,
                stroke,
                width,
                dash,
                source_head,
                target_head,
                label,
                ..
            } => {
                if points.len() < 2 {
                    continue;
                }
                let path = NSBezierPath::bezierPath();
                path.moveToPoint(pt(points[0]));
                for p in &points[1..] {
                    path.lineToPoint(pt(*p));
                }
                path.setLineWidth(*width);
                let pattern: &[f64] = match dash {
                    Dash::Solid => &[],
                    Dash::Dashed => &[6.0, 4.0],
                    Dash::Dotted => &[2.0, 3.0],
                };
                if !pattern.is_empty() {
                    // AppKit copies the pattern.
                    unsafe {
                        path.setLineDash_count_phase(pattern.as_ptr(), pattern.len() as isize, 0.0)
                    };
                }
                colour(*stroke).setStroke();
                path.stroke();
                let n = points.len();
                for (from, tip, h) in [
                    (points[1], points[0], *source_head),
                    (points[n - 2], points[n - 1], *target_head),
                ] {
                    if let Some(shape) = motif_render::head_shape(from, tip, h) {
                        draw_head(&shape, *stroke);
                    }
                }
                if let Some(l) = label {
                    let m = motif_render::midpoint(points);
                    draw_text(
                        &l.text,
                        &Point {
                            x: m.x,
                            y: m.y - 3.0,
                        },
                        Align::Centre,
                        l.size,
                        l.colour,
                    );
                }
            }
        }
    }
}

fn draw_head(shape: &HeadShape, stroke: Colour) {
    let path = NSBezierPath::bezierPath();
    match shape {
        HeadShape::Open(points) | HeadShape::Closed { points, .. } => {
            path.moveToPoint(pt(points[0]));
            for p in &points[1..] {
                path.lineToPoint(pt(*p));
            }
            if let HeadShape::Closed { filled, .. } = shape {
                path.closePath();
                if *filled {
                    colour(stroke).setFill();
                } else {
                    NSColor::whiteColor().setFill();
                }
                path.fill();
            }
        }
        HeadShape::Dot { centre, radius } => {
            let p = NSBezierPath::bezierPathWithOvalInRect(NSRect::new(
                NSPoint::new(centre.x - radius, centre.y - radius),
                NSSize::new(2.0 * radius, 2.0 * radius),
            ));
            colour(stroke).setFill();
            p.fill();
            return;
        }
    }
    colour(stroke).setStroke();
    path.setLineWidth(1.0);
    path.stroke();
}

/// Draw one line of text whose baseline starts at, is centred on, or ends
/// at `p`, as the scene decided.
fn draw_text(text: &str, p: &Point, align: Align, size: f64, c: Colour) {
    let font = NSFont::systemFontOfSize(size * 0.9);
    let colour = colour(c);
    let keys: [&objc2_foundation::NSString; 2] =
        unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [&font, &colour];
    let attrs = NSDictionary::from_slices(&keys, &values);
    let s = NSString::from_str(text);
    let measured = unsafe { s.sizeWithAttributes(Some(&attrs)) };
    let x = match align {
        Align::Start => p.x,
        Align::Centre => p.x - measured.width / 2.0,
        Align::End => p.x - measured.width,
    };
    // In a flipped view the point is the top-left of the text; the scene
    // gives the baseline.
    let y = p.y - font.ascender();
    unsafe { s.drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&attrs)) };
}

// ---------------------------------------------------------------------------
// Window and app

pub struct DelegateIvars {
    path: RefCell<Option<PathBuf>>,
    model: RefCell<Option<Model>>,
    views: RefCell<Vec<ObjectId>>,
    window: RefCell<Option<Retained<NSWindow>>>,
    picker: RefCell<Option<Retained<NSPopUpButton>>>,
    canvas: RefCell<Option<Retained<Canvas>>>,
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
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    impl Delegate {
        #[unsafe(method(viewChosen:))]
        fn view_chosen(&self, _sender: Option<&AnyObject>) {
            self.show_selected();
        }

        #[unsafe(method(openDocument:))]
        fn open_document(&self, _sender: Option<&AnyObject>) {
            self.open_panel();
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, path: Option<PathBuf>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateIvars {
            path: RefCell::new(path),
            model: RefCell::new(None),
            views: RefCell::new(vec![]),
            window: RefCell::new(None),
            picker: RefCell::new(None),
            canvas: RefCell::new(None),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn build_window(&self) {
        let mtm = self.mtm();
        let frame = NSRect::new(NSPoint::new(120.0, 120.0), NSSize::new(1100.0, 760.0));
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
        let content = window.contentView().expect("window has a content view");
        let size = content.frame().size;

        let picker = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            NSRect::new(
                NSPoint::new(12.0, size.height - BAR + 4.0),
                NSSize::new(420.0, 28.0),
            ),
            false,
        );
        picker.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        unsafe {
            picker.setTarget(Some(self));
            picker.setAction(Some(sel!(viewChosen:)));
        }
        content.addSubview(&picker);

        let scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(size.width, size.height - BAR),
            ),
        );
        scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        scroll.setHasVerticalScroller(true);
        scroll.setHasHorizontalScroller(true);
        let canvas = Canvas::new(mtm);
        scroll.setDocumentView(Some(&canvas));
        content.addSubview(&scroll);

        window.center();
        window.makeKeyAndOrderFront(None);
        *self.ivars().window.borrow_mut() = Some(window);
        *self.ivars().picker.borrow_mut() = Some(picker);
        *self.ivars().canvas.borrow_mut() = Some(canvas);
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
        let window = ivars.window.borrow().clone();
        match load(&path) {
            Ok(model) => {
                let a = actor();
                let mut views: Vec<(String, ObjectId)> = model
                    .visible_views(&a)
                    .map(|v| (v.name.clone(), v.id.clone()))
                    .collect();
                views.sort_by_key(|x| x.0.to_lowercase());
                if let Some(p) = ivars.picker.borrow().as_ref() {
                    p.removeAllItems();
                    for (name, _) in &views {
                        let title = if name.is_empty() {
                            "(unnamed view)"
                        } else {
                            name
                        };
                        p.addItemWithTitle(&NSString::from_str(title));
                    }
                }
                *ivars.views.borrow_mut() = views.into_iter().map(|(_, id)| id).collect();
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if let Some(w) = &window {
                    w.setTitle(&NSString::from_str(&format!("{name} — Motif")));
                }
                *ivars.model.borrow_mut() = Some(model);
                *ivars.path.borrow_mut() = Some(path);
                self.show_selected();
            }
            Err(e) => {
                if let Some(w) = &window {
                    w.setTitle(&NSString::from_str(&format!("Could not open: {e}")));
                }
                eprintln!("Motif: {}: {e}", path.display());
            }
        }
    }

    fn show_selected(&self) {
        let ivars = self.ivars();
        let index = ivars
            .picker
            .borrow()
            .as_ref()
            .map(|p| p.indexOfSelectedItem())
            .unwrap_or(-1);
        let scene = (|| {
            let model = ivars.model.borrow();
            let model = model.as_ref()?;
            let id = ivars
                .views
                .borrow()
                .get(usize::try_from(index).ok()?)?
                .clone();
            motif_render::scene(model, &actor(), &id).ok()
        })();
        if let Some(c) = ivars.canvas.borrow().as_ref() {
            c.show(scene);
        }
    }
}

fn menu(mtm: MainThreadMarker, delegate: &Delegate) -> Retained<NSMenu> {
    let bar = NSMenu::new(mtm);
    let item = |title: &NSString, action, key: &NSString| unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), title, action, key)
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
    let open = item(
        ns_string!("Open…"),
        Some(sel!(openDocument:)),
        ns_string!("o"),
    );
    unsafe { open.setTarget(Some(delegate)) };
    file_menu.addItem(&open);
    file_menu.addItem(&item(
        ns_string!("Close Window"),
        Some(sel!(performClose:)),
        ns_string!("w"),
    ));
    file_item.setSubmenu(Some(&file_menu));
    bar.addItem(&file_item);
    bar
}

pub fn run(path: Option<PathBuf>) {
    let mtm = MainThreadMarker::new().expect("the app starts on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let delegate = Delegate::new(mtm, path);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.setMainMenu(Some(&menu(mtm, &delegate)));
    app.run();
}
