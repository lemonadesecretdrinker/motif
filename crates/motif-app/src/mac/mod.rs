//! AppKit shell: a toolbar, the guided Write and Publish panes, and the
//! Model workspace (tools strip, canvas, view drawer, Inspector / Layers /
//! History dock) over a status bar, laid out as in the mockups.

mod art;
mod c4;
mod canvas;
mod cardinality;
mod domain;
mod draw;
mod edit;
mod files;
mod fill;
mod guided;
mod guided_partner;
mod guided_surface;
mod guided_ui;
mod import;
mod infra;
mod lens;
mod naf;
mod nesting;
mod painted;
mod panels;
mod pictures;
mod settings;
mod switch;
mod theme;
mod tidy;
mod workbench;
mod workspace;

use canvas::{CanvasState, Decor, Kind};
use guided::{GuideState, Mode};
use guided_ui::GuideUi;
use lens::LensUi;
use motif_edit::Document;
use motif_model::security::Actor;
use motif_model::view::{PictureChoice, Representation, View, ViewConnection, ViewObject};
use motif_model::{Concept, Model, ObjectId};
use motif_render::{Colour, Item};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSApplication, NSApplicationActivationPolicy,
    NSApplicationDelegate, NSApplicationTerminateReply, NSAutoresizingMaskOptions,
    NSBackingStoreType, NSBezelStyle, NSBitmapImageFileType, NSBorderType, NSButton,
    NSCellImagePosition, NSControl, NSEvent, NSEventModifierFlags, NSImage, NSMenu, NSMenuItem,
    NSModalResponseOK, NSOpenPanel, NSScrollView, NSScrollViewDidEndLiveMagnifyNotification,
    NSSegmentedControl, NSToolbar, NSToolbarDelegate, NSToolbarDisplayMode,
    NSToolbarFlexibleSpaceItemIdentifier, NSToolbarItem, NSView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask, NSWindowToolbarStyle,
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
use workspace::{Tab, Tool, ToolState, WorkState, DRAWER_H, TABS_H, TOOLS_W};

const STATUS_H: f64 = 30.0;
const INSPECTOR_W: f64 = 300.0;

fn actor() -> Actor {
    Actor::person(std::env::var("USER").unwrap_or_else(|_| "motif".into()))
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
    tools: Retained<Painted>,
    drawer_scroll: Retained<NSScrollView>,
    drawer: Retained<Painted>,
    tabs: Retained<Painted>,
    insp_scroll: Retained<NSScrollView>,
    inspector: Retained<Painted>,
    status: Retained<Painted>,
    zoom: Retained<Painted>,
    lens_bar: Retained<Painted>,
    draft_bar: Retained<Painted>,
    /// The tool's options under the toolbar.
    optbar: Retained<Painted>,
    /// What a hop between views moved to, over the top of the canvas.
    hop_card: Retained<Painted>,
    /// Many-to-many lines as a matrix, in its own column beside the canvas.
    matrix: Retained<objc2_app_kit::NSImageView>,
    /// Room for the canvas and the matrix column, in window coordinates.
    canvas_area: std::cell::Cell<NSRect>,
}

pub struct DelegateIvars {
    path: RefCell<Option<PathBuf>>,
    doc: RefCell<Option<Document>>,
    views: RefCell<Vec<ObjectId>>,
    current: Cell<Option<usize>>,
    /// Diagram connection → the relationship it shows.
    lines: RefCell<HashMap<ObjectId, Option<ObjectId>>>,
    canvas: Rc<RefCell<CanvasState>>,
    sidebar: Rc<RefCell<SidebarState>>,
    /// The Model workspace: tools, the view drawer, Layers and History.
    work: Rc<RefCell<WorkState>>,
    inspector: Rc<RefCell<Vec<Block>>>,
    status: Rc<RefCell<StatusState>>,
    ui: RefCell<Option<Ui>>,
    valid: RefCell<Option<Retained<NSButton>>>,
    mode: RefCell<Option<Retained<NSSegmentedControl>>>,
    /// The ArchiMate / Pictures switch for the view on the canvas.
    pictures: RefCell<Option<Retained<NSSegmentedControl>>>,
    /// The image packs this document can draw with.
    images: RefCell<motif_pack::Images>,
    /// A Lens animation frame is queued.
    ticking: Cell<bool>,
    /// The person zoomed Lens themselves: growing keeps their zoom instead
    /// of fitting the whole picture again.
    lens_zoomed: Cell<bool>,
    /// Pictures or ArchiMate for every view this session, once chosen:
    /// moving to another view keeps the look. Each view still saves its own.
    pictures_everywhere: Cell<Option<Representation>>,
    /// Where the inspector's buttons are.
    hits: Rc<RefCell<Hits>>,
    /// The Lens session, while Lens is showing.
    lens: Rc<RefCell<Option<LensUi>>>,
    /// Editing in progress: gestures, renaming, a draft under review.
    edit: RefCell<edit::EditState>,
    /// The draft review bar.
    bar: Rc<RefCell<edit::BarState>>,
    /// The Settings window, once opened.
    settings: RefCell<Option<Retained<settings::SettingsController>>>,
    /// Guided design: the gallery, Write and Publish.
    guide: Rc<RefCell<GuideState>>,
    gui: RefCell<Option<GuideUi>>,
    /// Write / Model / Publish.
    guide_seg: RefCell<Option<Retained<NSSegmentedControl>>>,
    /// Guided / Pro wording.
    wording_seg: RefCell<Option<Retained<NSSegmentedControl>>>,
    /// "23 of 35 confirmed".
    progress: RefCell<Option<Retained<NSButton>>>,
    /// Toolbar controls that only work on a diagram.
    model_only: RefCell<Vec<Retained<NSControl>>>,
    /// (section, element type) behind each item of the guided Add menu.
    add_types: RefCell<Vec<(String, String)>>,
    /// Relationships offered by the Relate menu: source, target, type.
    relate_choices: RefCell<Vec<(ObjectId, ObjectId, motif_meta::TypeRef)>>,
    /// The partner's background job (front door or drafting).
    partner_job: RefCell<guided_partner::PartnerJob>,
    /// What the Changes overlay compares with.
    baseline: RefCell<Option<motif_edit::compare::Baseline>>,
    /// The Library's open reference model.
    reference: RefCell<Option<Model>>,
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
            // Right-click on the Show As switch: the toolbar would take it.
            match self.ivars().pictures.borrow().as_ref() {
                Some(seg) => switch::install_monitor(seg),
                None => eprintln!("Motif: the Show As switch is not in the toolbar"),
            }
            let path = self.ivars().path.borrow_mut().take();
            match path {
                Some(p) => self.open(p),
                // A scripted import needs no model to start from.
                None if std::env::var_os("MOTIF_SAMPLE").is_some() => self.open_sample(),
                None if std::env::var_os("MOTIF_IMPORT").is_some() => self.new_document(),
                // The gallery first only when asked (MOTIF_GALLERY=1).
                None if std::env::var_os("MOTIF_GALLERY").is_some() => self.open_gallery(),
                // Model at once: a blank model, fitted to a design later.
                None => self.start_blank(),
            }
            let app = NSApplication::sharedApplication(self.mtm());
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
            self.scripted_start();
        }

        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate_now(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
            if self.confirm_discard("quit Motif") {
                NSApplicationTerminateReply::TerminateNow
            } else {
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate(&self, _app: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> objc2::runtime::Bool {
            if !self.confirm_discard("close this window") {
                return objc2::runtime::Bool::NO;
            }
            // Asked once: quitting after the last window closes does not
            // ask again.
            self.ivars().doc.borrow_mut().take();
            objc2::runtime::Bool::YES
        }

        #[unsafe(method(windowDidResize:))]
        fn window_did_resize(&self, _n: &NSNotification) {
            self.refit();
            self.fit_panels();
            self.fit_guide();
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
        #[unsafe(method(showSettings:))]
        fn show_settings_action(&self, _sender: Option<&AnyObject>) {
            self.show_settings();
        }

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

        #[unsafe(method(picturesChanged:))]
        fn pictures_changed(&self, sender: &NSSegmentedControl) {
            let i = sender.selectedSegment().max(0) as usize;
            if let Some(&r) = Representation::ALL.get(i) {
                self.set_view_shown(r);
            }
        }

        #[unsafe(method(tickPack:))]
        fn tick_pack_item(&self, sender: &NSMenuItem) {
            self.tick_pack_tag(sender.tag());
        }

        #[unsafe(method(toggleDomainSymbols:))]
        fn toggle_domain_symbols(&self, _sender: Option<&AnyObject>) {
            let want = if self.shown_as() == Representation::Domain {
                Representation::Notation
            } else {
                Representation::Domain
            };
            self.set_view_shown(want);
        }

        #[unsafe(method(togglePictures:))]
        fn toggle_pictures(&self, _sender: Option<&AnyObject>) {
            self.set_view_pictures(None);
        }

        #[unsafe(method(showShapeAs:))]
        fn show_shape_as(&self, sender: &NSMenuItem) {
            let choice = match sender.tag() {
                1 => Some(PictureChoice::Notation),
                2 => Some(PictureChoice::Picture),
                _ => None,
            };
            self.set_shape_picture(choice);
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

        #[unsafe(method(guideModeChanged:))]
        fn guide_mode_changed(&self, sender: &NSSegmentedControl) {
            self.set_guide_mode(Mode::from_index(sender.selectedSegment()));
        }

        #[unsafe(method(wordingChanged:))]
        fn wording_changed(&self, sender: &NSSegmentedControl) {
            self.set_pro(sender.selectedSegment() == 1);
        }

        #[unsafe(method(writeMode:))]
        fn write_mode(&self, _sender: Option<&AnyObject>) {
            self.set_guide_mode(Mode::Write);
        }

        #[unsafe(method(modelMode:))]
        fn model_mode(&self, _sender: Option<&AnyObject>) {
            self.set_guide_mode(Mode::Model);
        }

        #[unsafe(method(publishMode:))]
        fn publish_mode(&self, _sender: Option<&AnyObject>) {
            self.set_guide_mode(Mode::Publish);
        }

        #[unsafe(method(guideSend:))]
        fn guide_send_action(&self, _sender: Option<&AnyObject>) {
            self.guide_send();
        }

        #[unsafe(method(guideAddType:))]
        fn guide_add_type_action(&self, sender: &NSMenuItem) {
            self.guide_add_type(sender.tag());
        }

        #[unsafe(method(guideRelate:))]
        fn guide_relate_action(&self, sender: &NSMenuItem) {
            self.guide_relate(sender.tag());
        }

        #[unsafe(method(newDesign:))]
        fn new_design_action(&self, _sender: Option<&AnyObject>) {
            self.open_gallery();
        }

        #[unsafe(method(guideSuggest:))]
        fn guide_suggest_action(&self, _sender: Option<&AnyObject>) {
            self.suggest_scope(false);
        }

        #[unsafe(method(guidePoll:))]
        fn guide_poll_action(&self, _sender: Option<&AnyObject>) {
            self.guide_poll();
        }

        #[unsafe(method(openSample:))]
        fn open_sample_action(&self, _sender: Option<&AnyObject>) {
            self.open_sample();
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

        #[unsafe(method(hopTick:))]
        fn hop_tick_action(&self, _sender: Option<&AnyObject>) {
            self.hop_tick();
        }

        #[unsafe(method(newDocument:))]
        fn new_document_action(&self, _sender: Option<&AnyObject>) {
            self.new_document();
        }

        #[unsafe(method(saveDocument:))]
        fn save_document(&self, _sender: Option<&AnyObject>) {
            self.save();
        }

        #[unsafe(method(saveDocumentAs:))]
        fn save_document_as(&self, _sender: Option<&AnyObject>) {
            self.save_as();
        }

        #[unsafe(method(exportAs:))]
        fn export_as_action(&self, sender: &NSMenuItem) {
            self.export_as(sender.tag());
        }

        #[unsafe(method(undoEdit:))]
        fn undo_action(&self, _sender: Option<&AnyObject>) {
            self.undo_edit(false);
        }

        #[unsafe(method(redoEdit:))]
        fn redo_action(&self, _sender: Option<&AnyObject>) {
            self.undo_edit(true);
        }

        #[unsafe(method(deleteFromView:))]
        fn delete_from_view_action(&self, _sender: Option<&AnyObject>) {
            self.remove_from_view();
        }

        #[unsafe(method(deleteFromModel:))]
        fn delete_from_model_action(&self, _sender: Option<&AnyObject>) {
            self.delete_from_model();
        }

        #[unsafe(method(renameSelected:))]
        fn rename_action(&self, _sender: Option<&AnyObject>) {
            self.rename_selected();
        }

        #[unsafe(method(lensSelected:))]
        fn lens_action(&self, _sender: Option<&AnyObject>) {
            let centre = self.selected_concept();
            if self.ivars().guide.borrow().mode != Mode::Model {
                self.set_guide_mode(Mode::Model);
            }
            self.set_mode(1);
            self.enter_lens(centre);
        }

        #[unsafe(method(addElementType:))]
        fn add_element_type(&self, sender: &NSMenuItem) {
            self.add_type(sender.tag());
        }

        #[unsafe(method(designAction:))]
        fn design_action_menu(&self, sender: &NSMenuItem) {
            self.design_action(sender.tag());
        }

        #[unsafe(method(addDomainChoice:))]
        fn add_domain_choice(&self, sender: &NSMenuItem) {
            self.add_domain(sender.tag());
        }

        #[unsafe(method(connectDomain:))]
        fn connect_domain_action(&self, sender: &NSMenuItem) {
            self.connect_domain(sender.tag());
        }

        #[unsafe(method(connectWith:))]
        fn connect_with_action(&self, sender: &NSMenuItem) {
            self.connect_with(sender.tag());
        }

        #[unsafe(method(renameDone:))]
        fn rename_done(&self, _sender: Option<&AnyObject>) {
            self.finish_rename(true);
        }

        #[unsafe(method(showAddMenu:))]
        fn show_add_menu_action(&self, sender: &NSView) {
            self.show_add_menu(sender);
        }

        #[unsafe(method(describeChange:))]
        fn describe_change_action(&self, _sender: Option<&AnyObject>) {
            self.describe_change();
        }

        #[unsafe(method(newPicture:))]
        fn new_picture_action(&self, _sender: Option<&AnyObject>) {
            self.new_picture();
        }

        #[unsafe(method(newC4View:))]
        fn new_c4_view_action(&self, sender: &NSMenuItem) {
            self.new_c4_view(sender.tag().max(0) as usize);
        }

        #[unsafe(method(nafAction:))]
        fn naf_action_action(&self, sender: &NSMenuItem) {
            self.naf_action(sender.tag());
        }

        #[unsafe(method(addBlueprint:))]
        fn add_blueprint_action(&self, sender: &NSMenuItem) {
            self.add_blueprint(sender.tag().max(0) as usize);
        }

        #[unsafe(method(newView:))]
        fn new_view_action(&self, _sender: Option<&AnyObject>) {
            self.new_view_dialog();
        }

        #[unsafe(method(addSymbol:))]
        fn add_symbol_action(&self, sender: &NSMenuItem) {
            self.add_symbol(sender.tag());
        }

        #[unsafe(method(turnOnSymbols:))]
        fn turn_on_symbols_action(&self, sender: &NSMenuItem) {
            self.turn_on_symbols(sender.tag());
        }

        #[unsafe(method(addNativeChoice:))]
        fn add_native_choice_action(&self, sender: &NSMenuItem) {
            self.add_native(sender.tag());
        }

        #[unsafe(method(connectNative:))]
        fn connect_native_action(&self, sender: &NSMenuItem) {
            self.connect_native_tag(sender.tag());
        }

        #[unsafe(method(setNotation:))]
        fn set_notation_action(&self, sender: &NSMenuItem) {
            self.set_notation(sender.tag().max(0) as usize);
        }

        #[unsafe(method(toggleC4:))]
        fn toggle_c4_action(&self, _sender: Option<&AnyObject>) {
            self.toggle_c4();
        }

        #[unsafe(method(probeSwitch:))]
        fn probe_switch_action(&self, _sender: Option<&AnyObject>) {
            let ivars = self.ivars();
            let ui = ivars.ui.borrow();
            let seg = ivars.pictures.borrow();
            if let (Some(ui), Some(seg)) = (ui.as_ref(), seg.as_ref()) {
                switch::probe(&switch::Probe {
                    target: self,
                    window: &ui.window,
                    switch: seg,
                    canvas: &ui.canvas,
                });
            }
        }

        #[unsafe(method(artPoll:))]
        fn art_poll_action(&self, _sender: Option<&AnyObject>) {
            self.art_poll();
        }

        #[unsafe(method(importDocument:))]
        fn import_document_action(&self, _sender: Option<&AnyObject>) {
            self.import_document();
        }

        #[unsafe(method(draftPoll:))]
        fn draft_poll_action(&self, _sender: Option<&AnyObject>) {
            self.draft_poll();
        }

        #[unsafe(method(magnifyEnded:))]
        fn magnify_ended(&self, _n: &NSNotification) {
            self.note_lens_zoom();
            self.refit();
            self.show_zoom();
        }
    }
);

const MODE_ID: &str = "motif.mode";
const VALID_ID: &str = "motif.valid";
const ADD_ID: &str = "motif.add";
const DRAFT_ID: &str = "motif.draft";
const PICTURES_ID: &str = "motif.pictures";
const GUIDE_ID: &str = "motif.guide";
const WORDING_ID: &str = "motif.wording";
const PROGRESS_ID: &str = "motif.progress";

fn toolbar_items() -> Retained<NSArray<NSString>> {
    let flex = unsafe { NSToolbarFlexibleSpaceItemIdentifier };
    let mode = NSString::from_str(MODE_ID);
    let pictures = NSString::from_str(PICTURES_ID);
    let valid = NSString::from_str(VALID_ID);
    let guide = NSString::from_str(GUIDE_ID);
    let wording = NSString::from_str(WORDING_ID);
    let progress = NSString::from_str(PROGRESS_ID);
    NSArray::from_slice(&[
        &*mode, &*pictures, flex, &*guide, flex, &*wording, &*progress, &*valid,
    ])
}

impl Delegate {
    /// Open Motif ▸ Settings…, where language models are attached.
    pub(crate) fn show_settings(&self) {
        let controller = self
            .ivars()
            .settings
            .borrow_mut()
            .get_or_insert_with(|| settings::SettingsController::new(self.mtm()))
            .clone();
        controller.show();
    }

    fn new(mtm: MainThreadMarker, path: Option<PathBuf>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateIvars {
            path: RefCell::new(path),
            doc: RefCell::new(None),
            views: RefCell::new(vec![]),
            current: Cell::new(None),
            lines: RefCell::new(HashMap::new()),
            canvas: Rc::default(),
            sidebar: Rc::default(),
            work: Rc::new(RefCell::new(WorkState {
                drawer: true,
                ..WorkState::default()
            })),
            inspector: Rc::default(),
            status: Rc::default(),
            ui: RefCell::new(None),
            valid: RefCell::new(None),
            mode: RefCell::new(None),
            pictures: RefCell::new(None),
            images: RefCell::default(),
            ticking: Cell::new(false),
            lens_zoomed: Cell::new(false),
            pictures_everywhere: Cell::new(None),
            hits: Rc::default(),
            lens: Rc::default(),
            edit: RefCell::default(),
            bar: Rc::default(),
            settings: RefCell::new(None),
            guide: Rc::default(),
            gui: RefCell::new(None),
            guide_seg: RefCell::new(None),
            wording_seg: RefCell::new(None),
            progress: RefCell::new(None),
            model_only: RefCell::default(),
            add_types: RefCell::default(),
            relate_choices: RefCell::default(),
            partner_job: RefCell::default(),
            baseline: RefCell::default(),
            reference: RefCell::default(),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn toolbar_item(&self, id: &NSString) -> Option<Retained<NSToolbarItem>> {
        let mtm = self.mtm();
        let item = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm), id);
        let id = id.to_string();
        if id == MODE_ID {
            // The diagram, or Lens exploring around it.
            let seg = NSSegmentedControl::new(mtm);
            seg.setSegmentCount(2);
            for (i, label) in ["Diagram", "Lens"].iter().enumerate() {
                let i = i as isize;
                seg.setLabel_forSegment(&NSString::from_str(label), i);
            }
            seg.setToolTip_forSegment(Some(ns_string!("Edit the view as a diagram")), 0);
            seg.setToolTip_forSegment(Some(ns_string!("Explore how everything is related")), 1);
            seg.setSelectedSegment(0);
            seg.sizeToFit();
            unsafe {
                seg.setTarget(Some(self));
                seg.setAction(Some(sel!(modeChanged:)));
            }
            item.setView(Some(&seg));
            item.setLabel(ns_string!("Show"));
            self.ivars()
                .model_only
                .borrow_mut()
                .push(seg.clone().into_super());
            *self.ivars().mode.borrow_mut() = Some(seg);
        } else if id == PICTURES_ID {
            // How the view on the canvas is drawn. Pictures change the
            // drawing only; every shape keeps its type.
            let seg: Retained<NSSegmentedControl> = switch::NotationSwitch::new(mtm).into_super();
            seg.setSegmentCount(3);
            for (i, label) in ["ArchiMate", "VMware", "Pictures"].iter().enumerate() {
                seg.setLabel_forSegment(&NSString::from_str(label), i as isize);
            }
            seg.setToolTip_forSegment(
                Some(ns_string!(
                    "Draw this view in its notation. Click again for ArchiMate, C4, SysML v2, UML or OmniGraffle."
                )),
                0,
            );
            seg.setToolTip_forSegment(
                Some(ns_string!(
                    "Draw this view with domain symbols (VMware, Cisco, AWS...). Click again to tick the sets. Elements keep their types."
                )),
                1,
            );
            seg.setToolTip_forSegment(
                Some(ns_string!(
                    "Draw this view as pictures from image packs (⇧⌘P). Click again to tick the packs. Elements keep their types."
                )),
                2,
            );
            seg.setSelectedSegment(0);
            seg.sizeToFit();
            unsafe {
                seg.setTarget(Some(self));
                seg.setAction(Some(sel!(picturesChanged:)));
            }
            // Right-click (or click and hold the first segment) picks the
            // notation: ArchiMate, C4, SysML v2, UML or OmniGraffle.
            let notations = c4::notation_menu(mtm, self);
            unsafe { seg.setMenu(Some(&notations)) };
            seg.setMenu_forSegment(Some(&c4::notation_menu(mtm, self)), 0);
            // The other two segments hold tick lists: the symbol sets and
            // the picture packs. They are built afresh with each view.
            seg.setMenu_forSegment(Some(&self.tick_menu(true)), 1);
            seg.setMenu_forSegment(Some(&self.tick_menu(false)), 2);
            // A small arrow says the segment has a menu (click and hold).
            for i in 0..3 {
                seg.setShowsMenuIndicator_forSegment(true, i);
            }
            item.setView(Some(&seg));
            item.setLabel(ns_string!("Show As"));
            self.ivars()
                .model_only
                .borrow_mut()
                .push(seg.clone().into_super());
            *self.ivars().pictures.borrow_mut() = Some(seg);
        } else if id == GUIDE_ID || id == WORDING_ID {
            let guide = id == GUIDE_ID;
            let labels: &[&str] = if guide {
                &["Write", "Model", "Publish"]
            } else {
                &["Guided", "Pro"]
            };
            let seg = NSSegmentedControl::new(mtm);
            seg.setSegmentCount(labels.len() as isize);
            for (i, label) in labels.iter().enumerate() {
                seg.setLabel_forSegment(&NSString::from_str(label), i as isize);
                if guide {
                    seg.setWidth_forSegment(70.0, i as isize);
                }
            }
            if guide {
                seg.setToolTip_forSegment(
                    Some(ns_string!(
                        "Write the design: sections, prose and the partner (⌘1)"
                    )),
                    0,
                );
                seg.setToolTip_forSegment(
                    Some(ns_string!(
                        "Edit the model behind it: every section is a view (⌘2)"
                    )),
                    1,
                );
                seg.setToolTip_forSegment(
                    Some(ns_string!("The document, rendered from the model (⌘3)")),
                    2,
                );
            } else {
                seg.setToolTip_forSegment(Some(ns_string!("Plain words")), 0);
                seg.setToolTip_forSegment(
                    Some(ns_string!("Method terms. The rigour is the same.")),
                    1,
                );
            }
            let selected = {
                let s = self.ivars().guide.borrow();
                if guide {
                    s.mode.index()
                } else {
                    s.pro as isize
                }
            };
            seg.setSelectedSegment(selected);
            seg.sizeToFit();
            unsafe {
                seg.setTarget(Some(self));
                seg.setAction(Some(if guide {
                    sel!(guideModeChanged:)
                } else {
                    sel!(wordingChanged:)
                }));
            }
            item.setView(Some(&seg));
            item.setLabel(if guide {
                ns_string!("Mode")
            } else {
                ns_string!("Wording")
            });
            if guide {
                *self.ivars().guide_seg.borrow_mut() = Some(seg);
            } else {
                *self.ivars().wording_seg.borrow_mut() = Some(seg);
            }
        } else if id == PROGRESS_ID {
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    ns_string!("0 of 0 confirmed"),
                    None,
                    None,
                    mtm,
                )
            };
            button.setBezelStyle(NSBezelStyle::Badge);
            button.setToolTip(Some(ns_string!(
                "Model items confirmed by their owners. Blank is not yes."
            )));
            button.setHidden(true);
            item.setView(Some(&button));
            item.setLabel(ns_string!("Confirmed"));
            *self.ivars().progress.borrow_mut() = Some(button);
        } else if id == ADD_ID || id == DRAFT_ID {
            let add = id == ADD_ID;
            let (symbol, label, tip, action) = if add {
                (
                    ns_string!("plus"),
                    ns_string!("Add Element"),
                    ns_string!("Add a typed ArchiMate element to this view"),
                    sel!(showAddMenu:),
                )
            } else {
                (
                    ns_string!("sparkles"),
                    ns_string!("Describe a Change"),
                    ns_string!("Describe a change in words and review Claude's typed draft"),
                    sel!(describeChange:),
                )
            };
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(label, Some(self), Some(action), mtm)
            };
            button.setBezelStyle(NSBezelStyle::Toolbar);
            if let Some(img) =
                NSImage::imageWithSystemSymbolName_accessibilityDescription(symbol, Some(label))
            {
                button.setImage(Some(&img));
                button.setImagePosition(if add {
                    NSCellImagePosition::ImageOnly
                } else {
                    NSCellImagePosition::ImageLeft
                });
            }
            if !add {
                button.setTitle(ns_string!("Describe"));
            }
            button.setToolTip(Some(tip));
            button.setContentTintColor(Some(&theme::ns(theme::INK)));
            item.setAutovalidates(false);
            item.setLabel(label);
            self.ivars()
                .model_only
                .borrow_mut()
                .push(button.clone().into_super());
            item.setView(Some(&button));
        } else if id == VALID_ID {
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(
                    ns_string!("Valid"),
                    Some(self),
                    Some(sel!(designAction:)),
                    mtm,
                )
            };
            button.setTag(domain::TEST);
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
                "Every element and relationship conforms to the metamodel. Click to test the model for gaps and consistency (\u{2318}T)."
            )));
            button.setHidden(self.ivars().doc.borrow().is_none());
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

        // Tools strip.
        let tools = {
            let state = self.ivars().work.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| workspace::paint_tools(&state.borrow(), v.bounds())),
            )
        };
        {
            let weak = weak.clone();
            tools.on_click(Box::new(move |v, at, _| {
                if let (Some((tool, r)), Some(d)) =
                    (workspace::tool_at(v.bounds(), at), weak.load())
                {
                    d.tool_action(tool, r);
                }
            }));
        }
        tools.setFrame(rect(0.0, STATUS_H, TOOLS_W, h - STATUS_H));
        // Tips: plain views pass their clicks on to the strip.
        for (r, tool, tip) in workspace::tips(tools.bounds()) {
            let v = NSView::initWithFrame(NSView::alloc(mtm), r);
            v.setToolTip(Some(&NSString::from_str(tip)));
            if tool == Tool::Drawer {
                v.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
            }
            tools.addSubview(&v);
        }
        tools.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewHeightSizable
                | NSAutoresizingMaskOptions::ViewMaxXMargin,
        );
        content.addSubview(&tools);

        // The view drawer under the canvas.
        let drawer = {
            let state = self.ivars().work.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| workspace::paint_drawer(&state.borrow(), v.bounds())),
            )
        };
        {
            let state = self.ivars().work.clone();
            let weak = weak.clone();
            drawer.on_click(Box::new(move |_, at, _| {
                let card = workspace::card_at(&state.borrow(), at);
                if let (Some(i), Some(d)) = (card, weak.load()) {
                    d.show_view(i);
                }
            }));
        }
        let drawer_scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            rect(TOOLS_W, STATUS_H, w - TOOLS_W - INSPECTOR_W, DRAWER_H),
        );
        drawer_scroll.setHasHorizontalScroller(true);
        drawer_scroll.setAutohidesScrollers(true);
        drawer_scroll.setBorderType(NSBorderType::NoBorder);
        drawer_scroll.setBackgroundColor(&theme::ns(theme::SIDEBAR));
        drawer_scroll.setDocumentView(Some(&drawer));
        drawer_scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        content.addSubview(&drawer_scroll);

        // Inspector / Layers / History tabs over the dock.
        let tabs = {
            let state = self.ivars().work.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| workspace::paint_tabs(state.borrow().tab, v.bounds())),
            )
        };
        {
            let weak = weak.clone();
            tabs.on_click(Box::new(move |v, at, _| {
                if let (Some(t), Some(d)) = (workspace::tab_at(v.bounds(), at), weak.load()) {
                    d.set_tab(t);
                }
            }));
        }
        tabs.setFrame(rect(w - INSPECTOR_W, h - TABS_H, INSPECTOR_W, TABS_H));
        tabs.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        content.addSubview(&tabs);

        // Inspector.
        let inspector = {
            let blocks = self.ivars().inspector.clone();
            let hits = self.ivars().hits.clone();
            let work = self.ivars().work.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    dock(
                        &blocks.borrow(),
                        &work.borrow(),
                        v.bounds(),
                        true,
                        &mut hits.borrow_mut(),
                    );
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
            rect(
                w - INSPECTOR_W,
                STATUS_H,
                INSPECTOR_W,
                h - STATUS_H - TABS_H,
            ),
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
            let drag = weak.clone();
            canvas.on_drag(Box::new(move |_, dx, dy| {
                if let Some(d) = drag.load() {
                    d.canvas_drag(dx, dy);
                }
            }));
            let moved = weak.clone();
            canvas.on_move(Box::new(move |_, at| {
                if let Some(d) = moved.load() {
                    d.edit_move(at);
                }
            }));
            let released = weak.clone();
            canvas.on_release(Box::new(move |_, at| {
                if let Some(d) = released.load() {
                    d.edit_release(at);
                }
            }));
            let key = weak.clone();
            canvas.on_key(Box::new(move |_, code, _, flags| {
                key.load().is_some_and(|d| d.canvas_key(code, flags))
            }));
            let menu = weak.clone();
            canvas.on_menu(Box::new(move |_, at| {
                menu.load().and_then(|d| d.context_menu(at))
            }));
            let wheel = weak.clone();
            canvas.on_wheel(Box::new(move |_, at, event| {
                wheel.load().is_some_and(|d| d.canvas_wheel(at, event))
            }));
        }
        let scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            rect(
                TOOLS_W,
                STATUS_H + DRAWER_H,
                w - TOOLS_W - INSPECTOR_W,
                h - STATUS_H - DRAWER_H,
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
            TOOLS_W,
            h - lens::BAR_H,
            w - TOOLS_W - INSPECTOR_W,
            lens::BAR_H,
        ));
        lens_bar.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        lens_bar.setHidden(true);
        content.addSubview(&lens_bar);

        // The draft review bar floats at the foot of the canvas.
        let draft_bar = {
            let state = self.ivars().bar.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| edit::paint_bar(&mut state.borrow_mut(), v.bounds())),
            )
        };
        {
            let state = self.ivars().bar.clone();
            let weak = weak.clone();
            draft_bar.on_click(Box::new(move |_, at, _| {
                let key = edit::bar_hit(&state.borrow(), at);
                if let (Some(k), Some(d)) = (key, weak.load()) {
                    d.bar_key(k);
                }
            }));
        }
        {
            let room = w - TOOLS_W - INSPECTOR_W;
            let bw = edit::BAR_W.min(room - 32.0);
            draft_bar.setFrame(rect(
                TOOLS_W + (room - bw) / 2.0,
                STATUS_H + DRAWER_H + 12.0,
                bw,
                edit::BAR_H,
            ));
        }
        draft_bar.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin
                | NSAutoresizingMaskOptions::ViewMaxXMargin
                | NSAutoresizingMaskOptions::ViewMaxYMargin,
        );
        draft_bar.setHidden(true);
        content.addSubview(&draft_bar);

        // Where a hop between views landed, over the top of the canvas.
        let hop_card = {
            let state = self.ivars().canvas.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| {
                    if let Some(card) = &state.borrow().card {
                        workbench::paint_hop_card(card, v.bounds());
                    }
                }),
            )
        };
        {
            let weak = weak.clone();
            hop_card.on_click(Box::new(move |_, _, _| {
                if let Some(d) = weak.load() {
                    d.dismiss_hop_card();
                }
            }));
        }
        hop_card.setHidden(true);

        // The tool's options, across the top of the canvas.
        let optbar = {
            let state = self.ivars().work.clone();
            Painted::new(
                mtm,
                Box::new(move |v, _| workspace::paint_optbar(&state.borrow(), v.bounds())),
            )
        };
        {
            let state = self.ivars().work.clone();
            let weak = weak.clone();
            optbar.on_click(Box::new(move |v, at, _| {
                let key = workspace::opt_at(&state.borrow(), v.bounds(), at);
                if let (Some(k), Some(d)) = (key, weak.load()) {
                    d.opt_key(k);
                }
            }));
        }
        optbar.setFrame(rect(
            TOOLS_W,
            h - workspace::OPT_H,
            w - TOOLS_W - INSPECTOR_W,
            workspace::OPT_H,
        ));
        for (r, tip) in workspace::opt_tips(optbar.bounds()) {
            let v = NSView::initWithFrame(NSView::alloc(mtm), r);
            v.setToolTip(Some(&NSString::from_str(tip)));
            optbar.addSubview(&v);
        }
        optbar.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        content.addSubview(&optbar);
        content.addSubview(&hop_card);
        let matrix = objc2_app_kit::NSImageView::initWithFrame(
            objc2_app_kit::NSImageView::alloc(mtm),
            rect(0.0, 0.0, 10.0, 10.0),
        );
        matrix.setImageScaling(objc2_app_kit::NSImageScaling::ScaleProportionallyUpOrDown);
        matrix.setToolTip(Some(ns_string!(
            "These lines are shown as a matrix. Choose Show as Lines in the inspector to draw them again."
        )));
        matrix.setHidden(true);
        content.addSubview(&matrix);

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
            tools,
            drawer_scroll,
            drawer,
            tabs,
            insp_scroll,
            inspector,
            status,
            zoom,
            lens_bar,
            draft_bar,
            optbar,
            hop_card,
            matrix,
            canvas_area: std::cell::Cell::new(rect(0.0, 0.0, 0.0, 0.0)),
        });
        self.build_guide(&content);
        self.load_library();
        self.relayout();
        self.fit_panels();
        self.refit();
    }

    /// Hooks for checking the app's look without a person at the screen:
    /// `MOTIF_VIEW` picks a view by name, `MOTIF_SELECT` selects an element
    /// by name, and `MOTIF_SNAPSHOT=out.png` saves the window and quits.
    fn scripted_start(&self) {
        self.scripted_import();
        // The guided mode first, so a view or selection asked for below is
        // not reset when the mode changes.
        self.scripted_guide();
        let ivars = self.ivars();
        if let Ok(name) = std::env::var("MOTIF_VIEW") {
            let index = {
                let model = ivars.doc.borrow();
                model.as_ref().map(Document::model).and_then(|m| {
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
        self.scripted_tidy();
        // A blueprint without MOTIF_BUILD goes into the model as it is.
        if std::env::var_os("MOTIF_BUILD").is_none() {
            self.scripted_blueprint();
        }
        self.scripted_c4();
        self.scripted_naf();
        self.scripted_symbols();
        self.scripted_notation();
        self.scripted_domain();
        if let Ok(name) = std::env::var("MOTIF_SELECT") {
            let target = {
                let model = ivars.doc.borrow();
                let canvas = ivars.canvas.borrow();
                model.as_ref().map(Document::model).and_then(|m| {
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
                self.clicked(target.clone(), 1);
                // Bring it into sight.
                if let (Some(t), Some(ui)) = (target, ivars.ui.borrow().as_ref()) {
                    let c = ivars.canvas.borrow();
                    if let Some(r) = c.rect_of(&t) {
                        let o = c.to_view(motif_render::Point { x: r.x, y: r.y });
                        ui.canvas.scrollRectToVisible(rect(
                            o.x - 200.0,
                            o.y - 160.0,
                            r.w + 400.0,
                            r.h + 320.0,
                        ));
                    }
                }
            } else {
                eprintln!("Motif: MOTIF_SELECT: no element in this view named like {name:?}");
            }
        }
        self.scripted_pictures();
        self.scripted_art();
        self.scripted_edit();
        self.scripted_lens();
        // `MOTIF_FLIP=archimate,pictures,diagram,lens`: press the switches
        // in turn after everything else, as a person would.
        if let Ok(list) = std::env::var("MOTIF_FLIP") {
            for step in list.split(',').map(str::trim) {
                match step {
                    "pictures" => self.set_view_pictures(Some(true)),
                    "archimate" => self.set_view_pictures(Some(false)),
                    "domain" => self.set_view_shown(Representation::Domain),
                    "lens" => {
                        let c = self.selected_concept();
                        self.set_mode(1);
                        self.enter_lens(c);
                    }
                    "diagram" => {
                        self.set_mode(0);
                        self.exit_lens();
                    }
                    "fit" => self.zoom(ZoomAction::Fit),
                    "write" => self.set_guide_mode(Mode::Write),
                    "model" => self.set_guide_mode(Mode::Model),
                    "publish" => self.set_guide_mode(Mode::Publish),
                    _ => eprintln!("Motif: MOTIF_FLIP: unknown step {step:?}"),
                }
            }
        }
        self.scripted_work();
        // MOTIF_SETTINGS=1 opens Settings; MOTIF_SETTINGS=<provider id>
        // opens it on that provider. A snapshot is then of that window.
        if let Ok(which) = std::env::var("MOTIF_SETTINGS") {
            self.show_settings();
            if let Some(c) = ivars.settings.borrow().as_ref() {
                c.select(&which);
            }
        }
        // MOTIF_EXPORT=<tag> runs one File > Export item, writing to
        // MOTIF_EXPORT_TO.
        if let Some(tag) = std::env::var("MOTIF_EXPORT")
            .ok()
            .and_then(|t| t.parse().ok())
        {
            self.export_as(tag);
        }
        // MOTIF_PROBE_SWITCH=1 presses the Show As switch every way a
        // person would, reports which ways open the notation menu, and quits.
        if std::env::var_os("MOTIF_PROBE_SWITCH").is_some() {
            let none: Option<&AnyObject> = None;
            let delay: f64 = 1.5;
            unsafe {
                let _: () = msg_send![
                    self,
                    performSelector: sel!(probeSwitch:),
                    withObject: none,
                    afterDelay: delay
                ];
            }
            return;
        }
        if let Ok(out) = std::env::var("MOTIF_SNAPSHOT") {
            let settings = ivars.settings.borrow().as_ref().and_then(|c| c.window());
            let main = ivars.ui.borrow().as_ref().map(|ui| ui.window.clone());
            if let Some(window) = settings.or(main) {
                if snapshot(&window, &out) {
                    eprintln!("Motif: saved {out}");
                } else {
                    eprintln!("Motif: could not save {out}");
                }
            }
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }

    fn open_panel(&self) {
        if !self.confirm_discard("open another model") {
            return;
        }
        let mtm = self.mtm();
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(false);
        panel.setMessage(Some(ns_string!(
            "Choose a Motif model folder, an Archi .archimate file, an OmniGraffle drawing or a BPMN file"
        )));
        if panel.runModal() == NSModalResponseOK {
            let urls: Retained<NSArray<NSURL>> = panel.URLs();
            if let Some(path) = urls.firstObject().and_then(|u| u.path()) {
                self.open(PathBuf::from(path.to_string()));
            }
        }
    }

    fn open(&self, path: PathBuf) {
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("graffle"))
        {
            self.open_graffle(path);
            return;
        }
        if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("bpmn"))
        {
            self.open_bpmn(path);
            return;
        }
        let registry = Arc::new(motif_archimate::registry());
        match Document::open(&path, registry, &actor()) {
            Ok(doc) => self.install(doc),
            Err(e) => {
                if let Some(w) = self.ivars().ui.borrow().as_ref().map(|u| u.window.clone()) {
                    w.setTitle(ns_string!("Motif"));
                    w.setSubtitle(&NSString::from_str(&format!("Could not open: {e}")));
                }
                eprintln!("Motif: {}: {e}", path.display());
            }
        }
    }

    /// A BPMN 2.0 file: every pool, lane, task, event, gateway and flow
    /// typed in ArchiMate through the baseline core, and its diagram as a
    /// view drawn in BPMN. Saving asks for a Motif folder or Archi file.
    fn open_bpmn(&self, path: PathBuf) {
        let window = self.ivars().ui.borrow().as_ref().map(|u| u.window.clone());
        let read = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|xml| {
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                motif_graffle::bpmn::import(&xml, &name)
            });
        match read {
            Ok((model, report)) => {
                self.install(Document::from_model(
                    model,
                    motif_edit::Origin::Archi(path.clone()),
                ));
                if let Some(w) = window {
                    let mut said = vec![format!(
                        "From BPMN: {} elements, {} relationships",
                        report.elements, report.relationships
                    )];
                    let _ = &report.view; // the only view: install opens it
                    if !report.skipped.is_empty() {
                        said.push(format!("{} not read", report.skipped.len()));
                    }
                    w.setSubtitle(&NSString::from_str(&said.join(" · ")));
                }
                for s in report.skipped.iter().chain(&report.stand_ins) {
                    eprintln!("Motif: {}: {s}", path.display());
                }
            }
            Err(e) => {
                if let Some(w) = window {
                    w.setTitle(ns_string!("Motif"));
                    w.setSubtitle(&NSString::from_str(&format!("Could not open: {e}")));
                }
                eprintln!("Motif: {}: {e}", path.display());
            }
        }
    }

    /// An OmniGraffle drawing, every shape and line typed in ArchiMate
    /// through the baseline core. Saving asks for a Motif folder.
    fn open_graffle(&self, path: PathBuf) {
        let window = self.ivars().ui.borrow().as_ref().map(|u| u.window.clone());
        match motif_graffle::import_path(&path, &motif_graffle::ImportOptions::default()) {
            Ok(got) => {
                eprintln!("Motif: {}\n{}", path.display(), got.report);
                let review = got.report.to_review().count();
                let left = got.report.left_out.values().map(Vec::len).sum::<usize>();
                self.install(Document::from_model(
                    got.model,
                    motif_edit::Origin::Archi(path.clone()),
                ));
                if let Some(w) = window {
                    let mut said = vec!["From OmniGraffle".to_string()];
                    if review > 0 {
                        said.push(format!("{review} typed from the drawing: check them"));
                    }
                    if left > 0 {
                        said.push(format!("{left} left out"));
                    }
                    w.setSubtitle(&NSString::from_str(&said.join(" · ")));
                }
            }
            Err(e) => {
                if let Some(w) = window {
                    w.setTitle(ns_string!("Motif"));
                    w.setSubtitle(&NSString::from_str(&format!("Could not open: {e}")));
                }
                eprintln!("Motif: {}: {e}", path.display());
            }
        }
    }

    /// Show a document: its views, where it lives, and its first view.
    fn install(&self, doc: Document) {
        let ivars = self.ivars();
        ivars.pictures_everywhere.set(None);
        *ivars.images.borrow_mut() = pictures::images_for(&doc);
        pictures::index(doc.model(), &ivars.images.borrow());
        let baseline = {
            let a = actor();
            match doc.committed(&a) {
                Ok(Some(b)) => b,
                _ => motif_edit::compare::Baseline::of(doc.model(), &a, "since you opened it"),
            }
        };
        *ivars.baseline.borrow_mut() = Some(baseline);
        *ivars.doc.borrow_mut() = Some(doc);
        ivars.edit.borrow_mut().reset();
        ivars.canvas.borrow_mut().ghost.clear();
        self.show_draft_bar(false);
        self.show_location();
        ivars.current.set(None);
        self.sync_views();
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
        // A design opens on its writing; a plain model on its diagrams.
        let has_design = ivars
            .doc
            .borrow()
            .as_ref()
            .is_some_and(|d| motif_guide::Design::read(d.model()).is_some());
        {
            let mut g = ivars.guide.borrow_mut();
            g.current = None;
            g.selected = None;
        }
        self.refresh_guide();
        self.set_guide_mode(if has_design { Mode::Write } else { Mode::Model });
    }

    /// The window title, and the model's name and where it lives.
    fn show_location(&self) {
        let ivars = self.ivars();
        let window = ivars.ui.borrow().as_ref().map(|u| u.window.clone());
        let doc = ivars.doc.borrow();
        let Some(doc) = doc.as_ref() else { return };
        let path = match doc.origin() {
            motif_edit::Origin::Folder(p) | motif_edit::Origin::Archi(p) => Some(p.clone()),
            motif_edit::Origin::New => None,
        };
        let file_name = path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into());
        let name = if doc.model().meta().name.is_empty() {
            file_name
        } else {
            doc.model().meta().name.clone()
        };
        let mut s = ivars.sidebar.borrow_mut();
        s.model = name.clone();
        match &path {
            Some(path) => {
                let repo = repository(path);
                if let Some(w) = &window {
                    w.setTitle(&NSString::from_str(&name));
                    let subtitle = match &repo.branch {
                        Some(b) => format!("{} · branch {b}", repo.item),
                        None => format!("{} · not in Git", repo.item),
                    };
                    w.setSubtitle(&NSString::from_str(&subtitle));
                    w.setDocumentEdited(doc.is_dirty());
                }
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
            None => {
                if let Some(w) = &window {
                    w.setTitle(&NSString::from_str(&name));
                    w.setSubtitle(ns_string!("Not saved yet"));
                    w.setDocumentEdited(doc.is_dirty());
                }
                s.repository = vec![("Folder".into(), "Not saved yet".into())];
            }
        }
        ivars.work.borrow_mut().place = s.repository.clone();
    }

    /// Rebuild the view list and layer counts from the model, keeping the
    /// current view if it is still there.
    fn sync_views(&self) {
        let ivars = self.ivars();
        let a = actor();
        let current = ivars
            .current
            .get()
            .and_then(|i| ivars.views.borrow().get(i).cloned());
        let doc = ivars.doc.borrow();
        let Some(doc) = doc.as_ref() else { return };
        let model = doc.model();
        let mut views: Vec<(String, String, ObjectId)> = model
            .visible_views(&a)
            .map(|v| (v.name.clone(), notation(v).to_string(), v.id.clone()))
            .collect();
        // Numbers in names sort as numbers: "2. Sites" before "10. Risks".
        views.sort_by_key(|x| natural_key(&x.0));
        let index = current.and_then(|c| views.iter().position(|(_, _, id)| *id == c));
        {
            let mut w = ivars.work.borrow_mut();
            w.thumbs = views
                .iter()
                .map(|(name, _, id)| {
                    let mut t = motif_render::scene(model, &a, id)
                        .map(|sc| workspace::thumb(model, &sc))
                        .unwrap_or_default();
                    t.name = display_name(name).to_string();
                    t
                })
                .collect();
            w.current = index;
            let (layers, relationships) = layer_counts(model, &a);
            w.layers = layers;
            w.relationships = relationships;
            w.done = model
                .history()
                .iter()
                .map(|t| workspace::summary(model, &a, t))
                .collect();
            w.undone = model
                .undone()
                .iter()
                .map(|t| workspace::summary(model, &a, t))
                .collect();
        }
        *ivars.views.borrow_mut() = views.into_iter().map(|(_, _, id)| id).collect();
        ivars.current.set(index);
    }

    fn show_view(&self, index: usize) {
        self.leave_lens();
        if !self.render_view(index) {
            return;
        }
        let ivars = self.ivars();
        ivars.canvas.borrow_mut().selected = None;
        ivars.current.set(Some(index));
        ivars.work.borrow_mut().current = Some(index);
        ivars.status.borrow_mut().selection = None;
        // render_view marked lines before this view was current: mark
        // again so a matrix saved on the view shows when it opens.
        self.refresh_marks();
        self.zoom(self.opening_zoom());
        self.refresh_all();
        self.reveal_card(index);
    }

    /// How a view opens: a diagram fits its width (readable, scroll for
    /// the rest); an operational scene is one picture, and a NAF view is
    /// read as a whole, so all of it shows.
    fn opening_zoom(&self) -> ZoomAction {
        let naf = self.current_view().is_some_and(|id| {
            let doc = self.ivars().doc.borrow();
            doc.as_ref()
                .and_then(|d| d.model().view(&actor(), &id).ok())
                .is_some_and(|v| {
                    // NAF views and domain views (a physical platform, a
                    // network) are read as a whole.
                    v.properties.iter().any(|p| {
                        p.key == "naf:viewpoint" || p.key == motif_domain::palette::DOMAIN_VIEW
                    })
                })
        });
        // A matrix beside the diagram leaves it too little room to be read
        // as a whole: open it readable and scroll instead.
        let matrix = self.ivars().work.borrow().overlays.matrix_svg.is_some();
        if (naf && !matrix) || self.ivars().canvas.borrow().art.is_some() {
            ZoomAction::Fit
        } else {
            ZoomAction::FitWidth
        }
    }

    /// Draw view `index` on the canvas, with its status line and inspector,
    /// leaving the selection and zoom alone.
    fn render_view(&self, index: usize) -> bool {
        let ivars = self.ivars();
        // While Lens shows, the canvas is Lens's: redraw that instead.
        if ivars.lens.borrow().is_some() {
            self.lens_frame();
            return true;
        }
        ivars.canvas.borrow_mut().lens = None;
        let a = actor();
        let model = ivars.doc.borrow();
        let Some(model) = model.as_ref().map(Document::model) else {
            return false;
        };
        let Some(id) = ivars.views.borrow().get(index).cloned() else {
            return false;
        };
        let Ok(view) = model.view(&a, &id) else {
            return false;
        };
        // A view that asks for matrices (control coverage) opens with them;
        // its lines are one switch away.
        {
            let mut w = ivars.work.borrow_mut();
            if w.overlays.seeded.insert(id.clone()) {
                if let Some(p) = view
                    .properties
                    .iter()
                    .find(|p| p.key == motif_guide::blueprints::MATRIX)
                {
                    for m in motif_render::matrix::many_to_many(model, &a, view) {
                        if p.value.split(',').any(|n| {
                            !n.trim().is_empty() && m.ty.local_name().starts_with(n.trim())
                        }) {
                            w.overlays.matrices.insert((id.clone(), m.ty.clone()));
                        }
                    }
                }
            }
        }
        let chosen = ivars.pictures_everywhere.get();
        let scene = motif_render::scene_as(model, &a, &id, &ivars.images.borrow(), chosen).ok();
        let shown = chosen.unwrap_or(view.representation);
        let pictures = shown == Representation::Pictures;
        if let Some(seg) = ivars.pictures.borrow().as_ref() {
            // The first segment names the notation the view is drawn in,
            // the second its symbol sets.
            let drawn_in = motif_render::notation::Notation::of(view).label();
            seg.setLabel_forSegment(&NSString::from_str(drawn_in), 0);
            let domain = pictures::domain_label(view, &ivars.images.borrow());
            seg.setLabel_forSegment(&NSString::from_str(&domain), 1);
            seg.sizeToFit();
            seg.setSelectedSegment(shown.index() as isize);
            seg.setMenu_forSegment(Some(&self.tick_menu_for(view, true)), 1);
            seg.setMenu_forSegment(Some(&self.tick_menu_for(view, false)), 2);
        }
        ivars.work.borrow_mut().pictures_on = pictures;
        let (mut decor, lines) = decorate(model, &a, view);
        let elements = decor.values().filter(|d| d.kind == Kind::Element).count();
        // Relationships the view shows, as lines or as nesting: the same
        // whatever way its lines are drawn.
        let relationships = view
            .connections()
            .iter()
            .filter(|c| c.relationship.is_some())
            .count();
        let viewpoint = view
            .viewpoint
            .as_ref()
            .and_then(|vp| model.registry().view_viewpoint(view.ty.package(), vp))
            .map(|vp| format!("{} view \u{00b7} {} viewpoint", notation(view), vp.name))
            .unwrap_or_else(|| format!("{} view", notation(view)));
        ivars.status.borrow_mut().left = format!(
            "{}   ·   {viewpoint}   ·   {elements} elements   ·   {relationships} relationships",
            display_name(&view.name)
        );
        // In pictures, a view an ArchiSense scene kit fits is drawn as its
        // operational scene (OV-1). Each element on it can still be clicked.
        let refit;
        let art = if pictures {
            scene_art(model, &a, view, &ivars.images.borrow(), &mut decor)
        } else {
            None
        };
        let mut scene = match &art {
            Some((_, s, note)) => {
                ivars.status.borrow_mut().left = format!(
                    "{}   ·   operational scene ({note})   ·   {elements} elements",
                    display_name(&view.name)
                );
                Some(s.clone())
            }
            None => scene,
        };
        *ivars.inspector.borrow_mut() = view_blocks(
            model,
            view,
            elements,
            relationships,
            &ivars.images.borrow(),
            shown,
            &ivars.work.borrow().overlays.matrices,
            art.as_ref().map(|(_, _, note)| note.as_str()),
        );
        if let Some(sc) = scene.as_mut().filter(|_| art.is_none()) {
            workspace::hide(sc, view, model, &ivars.work.borrow());
        }
        // The overlay row mirrors the view's own setting: the renderer
        // words unnamed lines by their type unless the view says not to.
        ivars.work.borrow_mut().overlays.verbs = view.shows_relationship_types();
        {
            let mut c = ivars.canvas.borrow_mut();
            c.scene = scene;
            let had_art = c.art.is_some();
            c.art = art.map(|(a, ..)| a);
            refit = had_art != c.art.is_some();
            c.decor = decor;
            c.anchored = true;
            c.line_ends = view
                .connections()
                .into_iter()
                .map(|l| (l.id.clone(), (l.source.clone(), l.target.clone())))
                .collect();
        }
        *ivars.lines.borrow_mut() = lines;
        self.refresh_marks();
        // A scene in place of the diagram, or back: fit the new drawing.
        if refit {
            self.zoom(self.opening_zoom());
        }
        true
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
            let model = ivars.doc.borrow();
            let Some(model) = model.as_ref().map(Document::model) else {
                return;
            };
            let a = actor();
            let selected = concept.as_ref().and_then(|id| model.get(&a, id).ok());
            // On a view in another notation, what the element is there,
            // beside the type the model keeps it as.
            let notation = self.view_notation();
            let native = selected.and_then(|c| {
                motif_graffle::native::native_type(notation, model, &a, c)
                    .filter(|t| t != &c.ty)
                    .map(|t| format!("{} {}", notation.label(), motif_render::type_words(&t)))
            });
            ivars.status.borrow_mut().selection = selected.map(|c| {
                let kind = if c.endpoints.is_some() {
                    format!("{} relationship", theme::relation_label(c.ty.local_name()))
                } else {
                    theme::type_label(c.ty.local_name())
                };
                let kind = match &native {
                    Some(n) => format!("{n} \u{00b7} {kind} in the model"),
                    None => kind,
                };
                if c.name.is_empty() {
                    kind
                } else {
                    format!("{} ({kind})", c.name)
                }
            });
            match selected {
                Some(c) => {
                    let mut b = concept_blocks(model, &a, c, self.proposed(&c.id).is_some());
                    if let (Some(n), Some(Block::Header { subtitle, .. })) =
                        (&native, b.first_mut())
                    {
                        *subtitle = format!("{n} \u{00b7} {subtitle} in the model");
                    }
                    // What the view's notation shows that the element does
                    // not say yet, to fill in here.
                    if matches!(
                        notation,
                        motif_render::notation::Notation::C4
                            | motif_render::notation::Notation::SysML
                            | motif_render::notation::Notation::Uml
                            | motif_render::notation::Notation::Bpmn
                    ) {
                        let needs = motif_graffle::native::needs(notation, model, &a, c);
                        b.push(Block::Section(format!("For {}", notation.label())));
                        if needs.is_empty() {
                            b.push(Block::Muted(format!(
                                "Everything {} shows is filled in.",
                                notation.label()
                            )));
                        }
                        for n in needs {
                            if n.options.is_empty() {
                                b.push(Block::Button {
                                    label: format!("Set {}\u{2026}", n.label),
                                    key: format!("need:{}", n.key),
                                    primary: false,
                                });
                            } else {
                                b.push(Block::Muted(format!(
                                    "{}: taken as {} until you pick one",
                                    n.label, n.default
                                )));
                                for (value, makes) in n.options {
                                    b.push(Block::Row {
                                        label: value.clone(),
                                        note: makes,
                                        key: format!("hint:{}={value}", n.key),
                                    });
                                }
                            }
                        }
                    }
                    if let Some(shape) = hit.as_ref() {
                        pictures::shape_section(
                            &mut b,
                            &ivars.canvas.borrow(),
                            shape,
                            &ivars.images.borrow(),
                        );
                    }
                    let view = ivars
                        .current
                        .get()
                        .and_then(|i| ivars.views.borrow().get(i).cloned())
                        .and_then(|id| model.view(&a, &id).ok());
                    if let (Some(shape), Some(v)) = (hit.as_ref(), view) {
                        nesting::shape_section(&mut b, model, &a, v, shape);
                        fill::shape_section(&mut b, v, shape);
                    }
                    b
                }
                None => {
                    let current = ivars.current.get();
                    let view = current
                        .and_then(|i| ivars.views.borrow().get(i).cloned())
                        .and_then(|id| model.view(&a, &id).ok().cloned());
                    match view {
                        Some(v) => {
                            let c = ivars.canvas.borrow();
                            let elements = c
                                .decor
                                .iter()
                                // Not the scene's extra elements from the
                                // model, whose key is the concept itself.
                                .filter(|(k, d)| {
                                    d.kind == Kind::Element && d.concept.as_ref() != Some(*k)
                                })
                                .count();
                            let relationships = ivars.lines.borrow().len();
                            let shown = ivars.pictures_everywhere.get().unwrap_or(v.representation);
                            view_blocks(
                                model,
                                &v,
                                elements,
                                relationships,
                                &ivars.images.borrow(),
                                shown,
                                &ivars.work.borrow().overlays.matrices,
                                c.art.as_ref().map(|a| a.kit.as_str()),
                            )
                        }
                        None => vec![],
                    }
                }
            }
        };
        let mut blocks = blocks;
        if let Some(c) = concept.as_ref() {
            self.appears_blocks(c, &mut blocks);
        }
        ivars.canvas.borrow_mut().selected = hit;
        *ivars.inspector.borrow_mut() = blocks;
        self.refresh_marks();
        self.refresh_all();
    }

    pub(super) fn zoom(&self, action: ZoomAction) {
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
            if self.ivars().lens.borrow().is_some() {
                self.ivars().lens_zoomed.set(matches!(
                    action,
                    ZoomAction::In | ZoomAction::Out | ZoomAction::Actual
                ));
            }
            match action {
                ZoomAction::In => scroll.setMagnification_centeredAtPoint(now * 1.25, centre),
                ZoomAction::Out => scroll.setMagnification_centeredAtPoint(now / 1.25, centre),
                ZoomAction::Actual => scroll.setMagnification_centeredAtPoint(1.0, centre),
                ZoomAction::Fit | ZoomAction::FitWidth => {
                    let room = scroll.contentSize();
                    let width_only = action != ZoomAction::Fit;
                    // Fit may enlarge a small diagram; opening keeps actual size.
                    let most = if action == ZoomAction::FitWidth {
                        1.0
                    } else {
                        1.5
                    };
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
                        .clamp(0.25, most);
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

    /// Size the drawer and the dock to their content.
    fn fit_panels(&self) {
        let ui = self.ivars().ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let room = ui.drawer_scroll.contentView().bounds().size;
        let n = self.ivars().work.borrow().thumbs.len();
        ui.drawer.setFrameSize(NSSize::new(
            workspace::drawer_width(n).max(room.width),
            room.height,
        ));
        let insp = ui.insp_scroll.contentView().bounds().size;
        let h = dock(
            &self.ivars().inspector.borrow(),
            &self.ivars().work.borrow(),
            rect(0.0, 0.0, insp.width, insp.height),
            false,
            &mut Hits::new(),
        );
        ui.inspector
            .setFrameSize(NSSize::new(insp.width, h.max(insp.height)));
        ui.tools.redraw();
        ui.drawer.redraw();
        ui.tabs.redraw();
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
// Workspace: tools, the view drawer, Layers and History

/// Paint the dock's current tab (or only measure it). Returns the height.
fn dock(blocks: &[Block], work: &WorkState, bounds: NSRect, draw_it: bool, hits: &mut Hits) -> f64 {
    match work.tab {
        Tab::Inspector => panels::inspector(blocks, bounds, draw_it, hits),
        Tab::Layers => workspace::layers(work, bounds, draw_it, hits),
        Tab::History => workspace::history(work, bounds, draw_it, hits),
        Tab::Library => workspace::library(work, bounds, draw_it, hits),
    }
}

impl Delegate {
    /// A tool in the strip was clicked; `r` is where it sits.
    fn tool_action(&self, tool: Tool, r: NSRect) {
        match tool {
            Tool::Select | Tool::Hand => {
                self.exit_lens();
                self.set_tool(if tool == Tool::Hand {
                    ToolState::Hand
                } else {
                    ToolState::Select
                });
            }
            Tool::Add => {
                self.exit_lens();
                self.set_tool(ToolState::Select);
                if self.current_view().is_none() {
                    return;
                }
                self.ivars().edit.borrow_mut().menu_at = None;
                let menu = self.types_menu();
                if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                    let at = NSPoint::new(r.origin.x + r.size.width + 6.0, r.origin.y);
                    menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&ui.tools));
                }
            }
            Tool::Describe => {
                self.exit_lens();
                self.describe_change();
            }
            Tool::Lens => {
                if self.ivars().lens.borrow().is_some() {
                    self.exit_lens();
                } else {
                    let centre = self.selected_concept();
                    self.set_mode(1);
                    self.enter_lens(centre);
                }
            }
            Tool::Pictures => {
                if self.ivars().lens.borrow().is_none() {
                    self.set_view_pictures(None);
                }
            }
            Tool::Fit => self.zoom(ZoomAction::Fit),
            Tool::Drawer => {
                let open = !self.ivars().work.borrow().drawer;
                self.set_drawer(open);
            }
            Tool::Swatch => {
                self.exit_lens();
                self.set_tool(ToolState::Select);
                if self.current_view().is_none() {
                    return;
                }
                self.ivars().edit.borrow_mut().menu_at = None;
                let menu = self.types_menu();
                if let Some(ui) = self.ivars().ui.borrow().as_ref() {
                    let at = NSPoint::new(r.origin.x + r.size.width + 6.0, r.origin.y);
                    menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&ui.tools));
                }
            }
        }
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.tools.redraw();
        }
    }

    fn set_tool(&self, tool: ToolState) {
        self.cancel_gesture();
        self.ivars().work.borrow_mut().tool = tool;
        let hint = (tool == ToolState::Hand).then(|| "Drag to move around the view".to_string());
        self.ivars().status.borrow_mut().hint = hint;
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.tools.redraw();
            ui.status.redraw();
        }
    }

    /// Show or hide the view drawer, giving its room to the canvas.
    fn set_drawer(&self, open: bool) {
        {
            let mut w = self.ivars().work.borrow_mut();
            if w.drawer == open {
                return;
            }
            w.drawer = open;
        }
        self.relayout();
        self.refresh_all();
    }

    /// Scroll the drawer so view `index`'s card shows whole, snapping to
    /// whole cards so none is cut at the left edge.
    fn reveal_card(&self, index: usize) {
        let ui = self.ivars().ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let clip = ui.drawer_scroll.contentView();
        let room = clip.bounds().size.width;
        let now = clip.bounds().origin.x;
        let pitch = workspace::drawer_width(1) - workspace::drawer_width(0);
        let left = index as f64 * pitch;
        let right = workspace::drawer_width(index + 1) + 4.0;
        let x = if left < now {
            left
        } else if right > now + room {
            ((right - room) / pitch).ceil() * pitch
        } else {
            now
        };
        let to = clip
            .constrainBoundsRect(NSRect::new(NSPoint::new(x, 0.0), clip.bounds().size))
            .origin;
        clip.scrollToPoint(to);
        ui.drawer_scroll.reflectScrolledClipView(&clip);
        ui.drawer.redraw();
    }

    fn set_tab(&self, tab: Tab) {
        self.ivars().work.borrow_mut().tab = tab;
        self.fit_panels();
        if let Some(ui) = self.ivars().ui.borrow().as_ref() {
            ui.inspector.scrollPoint(NSPoint::new(0.0, 0.0));
        }
    }

    /// Pan the canvas by a mouse movement.
    pub(super) fn pan(&self, dx: f64, dy: f64) {
        let ui = self.ivars().ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let clip = ui.scroll.contentView();
        let k = ui.scroll.magnification().max(0.01);
        let o = clip.bounds().origin;
        let to = NSPoint::new(o.x - dx / k, o.y - dy / k);
        let to = clip
            .constrainBoundsRect(NSRect::new(to, clip.bounds().size))
            .origin;
        clip.scrollToPoint(to);
        ui.scroll.reflectScrolledClipView(&clip);
    }

    /// The wheel on the canvas. Plain, it scrolls (the scroll view does
    /// that). With Command or Control held, it zooms about the pointer, as
    /// a pinch does.
    fn canvas_wheel(&self, at: NSPoint, event: &NSEvent) -> bool {
        let zoom_keys = NSEventModifierFlags::Command | NSEventModifierFlags::Control;
        if !event.modifierFlags().intersects(zoom_keys) {
            return false;
        }
        let dy = event.scrollingDeltaY();
        if dy.abs() < 0.01 {
            return true;
        }
        let step = painted::wheel_step(event, dy);
        {
            let ui = self.ivars().ui.borrow();
            let Some(ui) = ui.as_ref() else { return true };
            let scroll = &ui.scroll;
            let now = scroll.magnification();
            let to = (now * (step * 0.01).exp())
                .clamp(scroll.minMagnification(), scroll.maxMagnification());
            scroll.setMagnification_centeredAtPoint(to, at);
        }
        self.note_lens_zoom();
        self.refit();
        self.show_zoom();
        true
    }

    /// Remember that the person set Lens's zoom themselves.
    fn note_lens_zoom(&self) {
        if self.ivars().lens.borrow().is_some() {
            self.ivars().lens_zoomed.set(true);
        }
    }

    /// Bring a Lens element into sight, with room round it, without
    /// changing the zoom.
    fn reveal_in_lens(&self, id: &ObjectId) {
        let ivars = self.ivars();
        let ui = ivars.ui.borrow();
        let Some(ui) = ui.as_ref() else { return };
        let c = ivars.canvas.borrow();
        if let Some(r) = c.rect_of(id) {
            let o = c.to_view(motif_render::Point { x: r.x, y: r.y });
            ui.canvas
                .scrollRectToVisible(rect(o.x - 120.0, o.y - 90.0, r.w + 240.0, r.h + 180.0));
        }
    }

    /// The Layers and History tabs' buttons. True when `key` was theirs.
    fn work_key(&self, key: &str) -> bool {
        let (name, n) = match key.split_once(':') {
            Some((k, n)) => (k, n.parse::<usize>().ok()),
            None => (key, None),
        };
        match (name, n) {
            ("layer", Some(i)) => {
                {
                    let mut w = self.ivars().work.borrow_mut();
                    let Some((layer, _)) = w.layers.get(i).copied() else {
                        return true;
                    };
                    if !w.hidden.remove(&layer) {
                        w.hidden.insert(layer);
                    }
                }
                self.rerender();
            }
            ("lines", None) => {
                {
                    let mut w = self.ivars().work.borrow_mut();
                    w.hide_lines = !w.hide_lines;
                }
                self.rerender();
            }
            ("undo", None) => self.undo_edit(false),
            ("redo", None) => self.undo_edit(true),
            ("undo", Some(steps)) => {
                for _ in 0..steps {
                    self.undo_edit(false);
                }
            }
            ("redo", Some(steps)) => {
                for _ in 0..steps {
                    self.undo_edit(true);
                }
            }
            _ => return self.bench_key(key),
        }
        self.fit_panels();
        true
    }

    /// Snapshot hooks for the workspace: `MOTIF_TAB=layers|history`,
    /// `MOTIF_HIDE=<layer>,<layer>` (or `lines`), `MOTIF_DRAWER=0` and
    /// `MOTIF_TOOL=hand`.
    fn scripted_work(&self) {
        let env = |k: &str| std::env::var(k).ok();
        if let Some(hide) = env("MOTIF_HIDE") {
            {
                let mut w = self.ivars().work.borrow_mut();
                for part in hide.split(',').map(str::trim) {
                    if part.eq_ignore_ascii_case("lines") {
                        w.hide_lines = true;
                    } else if let Some(l) = Layer::ALL
                        .into_iter()
                        .find(|l| l.name().eq_ignore_ascii_case(part))
                    {
                        w.hidden.insert(l);
                    } else {
                        eprintln!("Motif: MOTIF_HIDE: no layer named {part:?}");
                    }
                }
            }
            self.rerender();
        }
        match env("MOTIF_TAB").as_deref() {
            Some("layers") => self.set_tab(Tab::Layers),
            Some("history") => self.set_tab(Tab::History),
            Some("library") => self.set_tab(Tab::Library),
            _ => {}
        }
        self.scripted_bench();
        if env("MOTIF_DRAWER").as_deref() == Some("0") {
            self.set_drawer(false);
        }
        if env("MOTIF_TOOL").as_deref() == Some("hand") {
            self.set_tool(ToolState::Hand);
        }
        self.fit_panels();
    }

    /// Draw the current view again, keeping the selection and zoom.
    fn rerender(&self) {
        if self.ivars().lens.borrow().is_some() {
            return;
        }
        if let Some(i) = self.ivars().current.get() {
            self.render_view(i);
            self.refit();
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
            let model = ivars.doc.borrow();
            model
                .as_ref()
                .and_then(|m| LensUi::new(m.model(), &actor(), centre.as_ref()))
        };
        let Some(made) = made else {
            self.set_mode(0);
            return;
        };
        let was_on = ivars.lens.borrow().is_some();
        if !was_on {
            ivars.lens_zoomed.set(false);
        }
        self.cancel_gesture();
        *ivars.lens.borrow_mut() = Some(made);
        ivars.canvas.borrow_mut().anchored = false;
        if !was_on {
            self.relayout();
        }
        {
            let mut w = ivars.work.borrow_mut();
            w.current = None;
            w.lens_on = true;
        }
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
        ivars.work.borrow_mut().lens_on = false;
        if let Some(ui) = ivars.ui.borrow().as_ref() {
            ui.tools.redraw();
        }
        self.relayout();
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
    pub(super) fn lens_frame(&self) {
        let ivars = self.ivars();
        {
            let lens = ivars.lens.borrow();
            let Some(l) = lens.as_ref() else { return };
            let model = ivars.doc.borrow();
            let Some(model) = model.as_ref().map(Document::model) else {
                return;
            };
            let (mut scene, decor, overlay) = l.frame(model.registry());
            // Lens follows the Pictures / ArchiMate switch.
            if self.pictures_on() {
                motif_render::as_pictures(&mut scene, model, &actor(), &ivars.images.borrow());
            }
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
            let model = ivars.doc.borrow();
            let Some(model) = model.as_ref().map(Document::model) else {
                return;
            };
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
        if fit && !ivars.lens_zoomed.get() {
            self.zoom(ZoomAction::Fit);
        } else if fit {
            // The person chose this zoom: keep it, and keep the element
            // they are working on in sight.
            let keep = ivars.lens.borrow().as_ref().and_then(|l| {
                l.selected_id()
                    .or_else(|| Some(l.graph.node(l.session.centre).id.clone()))
            });
            if let Some(id) = keep {
                self.reveal_in_lens(&id);
            }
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
            if ivars.work.borrow().tool == ToolState::Hand {
                if let Some(ui) = ivars.ui.borrow().as_ref() {
                    ui.window.makeFirstResponder(Some(&ui.canvas));
                }
                return;
            }
            let hop = {
                let c = ivars.canvas.borrow();
                if c.hop.as_ref().is_some_and(|h| h.t < 1.0) {
                    return;
                }
                c.hop_at(at)
            };
            if let Some(dir) = hop {
                self.hop(dir);
                return;
            }
            self.edit_press(at, clicks);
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
                    false
                }
                (None, None) => {
                    l.session.selected = None;
                    false
                }
            };
            if moved {
                l.relayout(true);
            }
            moved
        };
        self.show_lens(moved);
    }

    /// Dragging pans with the hand tool. In Lens a drag pans round the
    /// picture, except in 3D, where it turns the picture and Option-drag
    /// pans.
    fn canvas_drag(&self, dx: f64, dy: f64) {
        let hand = self.ivars().work.borrow().tool == ToolState::Hand;
        let lens_pans = self.ivars().lens.borrow().as_ref().map(|l| {
            l.arrangement != motif_explore::Arrangement::Depth
                || NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Option)
        });
        if lens_pans.unwrap_or(hand) {
            self.pan(dx, dy);
            return;
        }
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
        if self.work_key(key) {
            return;
        }
        if key == "pictures" {
            self.set_view_pictures(None);
            return;
        }
        if let Some(r) = key.strip_prefix("show:").and_then(Representation::parse) {
            self.set_view_shown(r);
            return;
        }
        if key == "scene" {
            self.toggle_view_scene();
            return;
        }
        if let Some(id) = key.strip_prefix("pack:") {
            self.toggle_pack(id);
            return;
        }
        if let Some(rest) = key.strip_prefix("card:") {
            self.pick_cardinality(rest);
            return;
        }
        if let Some(id) = key.strip_prefix("tech-domain:") {
            self.pick_tech_domain(&ObjectId(id.to_string()));
            return;
        }
        if let Some(hex) = key.strip_prefix("fill:") {
            self.set_shape_fill((hex != "none").then_some(hex));
            return;
        }
        if let Some(id) = key.strip_prefix("nest:") {
            self.relate_nested_shape(&ObjectId(id.to_string()));
            return;
        }
        if key == "contain" {
            self.contain_view(true);
            return;
        }
        if key == "arrange" {
            self.arrange_view();
            return;
        }
        if key == "manhattan" {
            self.toggle_manhattan();
            return;
        }
        if let Some(ty) = key.strip_prefix("matrix:") {
            self.toggle_matrix(ty);
            return;
        }
        if key == "nest-all" {
            self.relate_all_nested();
            return;
        }
        if let Some(id) = key.strip_prefix("import-out:") {
            self.leave_out(&ObjectId(id.to_string()));
            return;
        }
        if let Some(need) = key.strip_prefix("need:") {
            self.fill_need(need);
            return;
        }
        if let Some(kv) = key.strip_prefix("hint:") {
            if let Some((k, v)) = kv.split_once('=') {
                self.set_property(k, v);
            }
            return;
        }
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
        if matches!(a, lens::BarAction::Layout(_)) {
            self.ivars().lens_zoomed.set(false);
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
        let result = {
            let mut doc = ivars.doc.borrow_mut();
            let Some(doc) = doc.as_mut() else { return };
            doc.apply(
                &actor(),
                vec![motif_model::Command::CreateView(Box::new(view))],
            )
        };
        let note = match result {
            Ok(()) => {
                self.sync_views();
                self.show_location();
                self.fit_panels();
                format!(
                    "Saved as the view \u{201c}{name}\u{201d}. It is in the sidebar; Save (\u{2318}S) writes it to disk."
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
                Some("flow") => l.arrangement = motif_explore::Arrangement::Flow,
                Some("3d") | Some("depth") => l.arrangement = motif_explore::Arrangement::Depth,
                _ => {}
            }
            // `MOTIF_LENS_TIDY=nest,manhattan` for snapshots.
            for part in env("MOTIF_LENS_TIDY").unwrap_or_default().split(',') {
                match part.trim() {
                    "nest" => l.session.nest = true,
                    "manhattan" => l.session.manhattan = true,
                    _ => {}
                }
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
    }
}

/// A scroll view holding one hand-drawn panel.
/// Draw a window, title bar and toolbar included, into a PNG file.
fn snapshot(window: &NSWindow, out: &str) -> bool {
    window.displayIfNeeded();
    let content = window.contentView().expect("content view");
    // SAFETY: the content view is in the window, so its superview is the
    // window's frame view and stays alive while we draw it.
    let view = unsafe { content.superview() }.unwrap_or(content);
    let bounds = view.bounds();
    let Some(rep) = view.bitmapImageRepForCachingDisplayInRect(bounds) else {
        return false;
    };
    view.cacheDisplayInRect_toBitmapImageRep(bounds, &rep);
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    };
    png.is_some_and(|data| data.writeToFile_atomically(&NSString::from_str(out), true))
}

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
        // The notation it is drawn in: ArchiMate, C4, SysML v2, UML or
        // OmniGraffle.
        _ => motif_render::notation::Notation::of(view).label(),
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
/// A view drawn as its operational scene, when the view wants one and a
/// scene kit fits: the picture, a scene of clickable spots (one box per
/// element drawn, on the view's own shape where there is one) and a note
/// of the kit. Elements the scene adds from the model get decor too, so
/// clicking them shows them.
fn scene_art(
    model: &Model,
    a: &Actor,
    view: &View,
    images: &motif_pack::Images,
    decor: &mut HashMap<ObjectId, Decor>,
) -> Option<(canvas::SceneArt, motif_render::Scene, String)> {
    let d = motif_render::ov1::for_view(model, a, &view.id, images)?;
    let image = pictures::scene_image(&d.svg, d.width, d.height)?;
    let mut shape_of: HashMap<ObjectId, ObjectId> = HashMap::new();
    for o in view.objects() {
        if let Some(c) = &o.concept {
            shape_of.entry(c.clone()).or_insert_with(|| o.id.clone());
        }
    }
    let registry = model.registry();
    let mut items = vec![];
    for (concept, r) in &d.spots {
        let Ok(c) = model.get(a, concept) else {
            continue;
        };
        let id = match shape_of.get(concept) {
            Some(shape) => shape.clone(),
            None => {
                let local = c.ty.local_name().to_string();
                decor.entry(concept.clone()).or_insert_with(|| Decor {
                    kind: Kind::Element,
                    type_label: theme::type_label(&local),
                    swatch: theme::swatch_for(registry, &c.ty, None),
                    icon: local,
                    concept: Some(concept.clone()),
                    view_ref: None,
                    has_children: false,
                });
                concept.clone()
            }
        };
        items.push(Item::Box {
            id,
            rect: *r,
            figure: motif_render::Figure::Rectangle,
            fill: None,
            stroke: motif_render::Colour(0, 0, 0),
            shows: c.ty.clone(),
            look: motif_render::Look::Figure,
            label: None,
        });
    }
    let scene = motif_render::Scene {
        title: view.name.clone(),
        bounds: motif_render::Rect {
            x: 0.0,
            y: 0.0,
            w: d.width,
            h: d.height,
        },
        items,
    };
    let note = format!("{}/{}", d.kit.0, d.kit.1);
    Some((
        canvas::SceneArt {
            image,
            size: (d.width, d.height),
            kit: note.clone(),
        },
        scene,
        note,
    ))
}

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

#[allow(clippy::too_many_arguments)]
fn view_blocks(
    model: &Model,
    view: &View,
    elements: usize,
    relationships: usize,
    images: &motif_pack::Images,
    shown: Representation,
    matrices: &std::collections::HashSet<(ObjectId, motif_meta::TypeRef)>,
    scene: Option<&str>,
) -> Vec<Block> {
    let viewpoint = view
        .viewpoint
        .as_ref()
        .and_then(|vp| model.registry().view_viewpoint(view.ty.package(), vp))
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
    pictures::view_section(&mut b, view, images, shown, scene);
    nesting::view_section(&mut b, model, &actor(), view);
    tidy::view_section(&mut b, model, &actor(), view, matrices);
    b.push(Block::Section("Tip".into()));
    b.push(Block::Muted(
        "Click an element or relationship to inspect it. Pinch or use ⌘+ and ⌘− to zoom.".into(),
    ));
    b
}

fn concept_blocks(model: &Model, actor: &Actor, c: &Concept, proposed: bool) -> Vec<Block> {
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
        // What it means in the baseline core, and as a NAF concept when it
        // is specialised as one.
        let placing = motif_onto::Lexicon::default().place(model, c);
        if let Some(core) = &placing.core {
            b.push(Block::Section("Meaning".into()));
            let level = placing
                .level
                .map(|l| format!(" ({})", l.as_str().replace('_', " ")))
                .unwrap_or_default();
            b.push(Block::Field(
                "Core".into(),
                format!("{}{level}", theme::type_label(core.local_name())),
            ));
            if let (Some(fc), Some(_)) = (&placing.framework, &c.specialisation) {
                b.push(Block::Field("NAF".into(), fc.clone()));
            }
        } else {
            b.push(Block::Section("Meaning".into()));
        }
        // The core's technology domain axis, in any language: click to set.
        b.push(Block::Row {
            label: "Technology domain".into(),
            note: motif_domain::domain_of(c)
                .map(|d| d.label.to_string())
                .unwrap_or_else(|| "None".into()),
            key: format!("tech-domain:{}", c.id),
        });
    }
    if proposed {
        b.push(Block::Button {
            label: "Leave Out of Import".into(),
            key: format!("import-out:{}", c.id),
            primary: false,
        });
    } else if !is_relationship {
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
        b.push(Block::Muted(format!(
            "{} {} {}.",
            name_of(&e.source),
            motif_render::verb(c),
            name_of(&e.target)
        )));
        cardinality::blocks(&mut b, c, &name_of(&e.source), &name_of(&e.target));
    }
    for (key, value) in &c.attributes {
        b.push(Block::Field(theme::type_label(key), value_text(value)));
    }
    if !c.documentation.is_empty() {
        b.push(Block::Section("Documentation".into()));
        b.push(Block::Para(c.documentation.clone()));
    }
    // Where an imported item came from.
    let prop = |k: &str| {
        c.properties
            .iter()
            .find(|p| p.key == k)
            .map(|p| p.value.clone())
    };
    let provenance = [
        motif_ingest::apply::SOURCE,
        motif_ingest::apply::SOURCE_TEXT,
        motif_ingest::apply::CONFIDENCE,
    ];
    if let Some(quote) = prop(motif_ingest::apply::SOURCE_TEXT) {
        b.push(Block::Section("Source".into()));
        b.push(Block::Para(format!("\u{201c}{quote}\u{201d}")));
        if let Some(at) = prop(motif_ingest::apply::SOURCE) {
            b.push(Block::Muted(at));
        }
        if let Some(conf) = prop(motif_ingest::apply::CONFIDENCE) {
            b.push(Block::Field("Confidence".into(), conf));
        }
    }
    let rest: Vec<motif_model::Property> = c
        .properties
        .iter()
        .filter(|p| {
            !provenance.contains(&p.key.as_str())
                && p.key != motif_model::cardinality::SOURCE
                && p.key != motif_model::cardinality::TARGET
        })
        .cloned()
        .collect();
    properties(&mut b, &rest);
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
    app_menu.addItem(&mine(
        ns_string!("Settings…"),
        Some(sel!(showSettings:)),
        ns_string!(","),
    ));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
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
    // Modelling comes first: a new model is Cmd-N, a design Option-Cmd-N.
    file_menu.addItem(&mine(
        ns_string!("New Model\u{2026}"),
        Some(sel!(newDocument:)),
        ns_string!("n"),
    ));
    let design = mine(
        ns_string!("New Design…"),
        Some(sel!(newDesign:)),
        ns_string!("n"),
    );
    design.setKeyEquivalentModifierMask(
        objc2_app_kit::NSEventModifierFlags::Command | objc2_app_kit::NSEventModifierFlags::Option,
    );
    file_menu.addItem(&design);
    file_menu.addItem(&mine(
        ns_string!("Open Sample Design"),
        Some(sel!(openSample:)),
        ns_string!(""),
    ));
    file_menu.addItem(&mine(
        ns_string!("Open…"),
        Some(sel!(openDocument:)),
        ns_string!("o"),
    ));
    file_menu.addItem(&NSMenuItem::separatorItem(mtm));
    file_menu.addItem(&mine(
        ns_string!("Save"),
        Some(sel!(saveDocument:)),
        ns_string!("s"),
    ));
    file_menu.addItem(&mine(
        ns_string!("Save As…"),
        Some(sel!(saveDocumentAs:)),
        ns_string!("S"),
    ));
    let publish = mine(
        ns_string!("Publish Model…"),
        Some(sel!(exportAs:)),
        ns_string!("p"),
    );
    publish.setTag(files::MODEL_REPORT);
    publish.setKeyEquivalentModifierMask(
        objc2_app_kit::NSEventModifierFlags::Command | objc2_app_kit::NSEventModifierFlags::Option,
    );
    file_menu.addItem(&publish);
    file_menu.addItem(&files::export_menu(mtm, delegate));
    file_menu.addItem(&NSMenuItem::separatorItem(mtm));
    file_menu.addItem(&mine(
        ns_string!("Import from Document…"),
        Some(sel!(importDocument:)),
        ns_string!("I"),
    ));
    file_menu.addItem(&NSMenuItem::separatorItem(mtm));
    file_menu.addItem(&item(
        ns_string!("Close Window"),
        Some(sel!(performClose:)),
        ns_string!("w"),
    ));
    file_item.setSubmenu(Some(&file_menu));
    bar.addItem(&file_item);
    // Edit menu. Cut, copy, paste and select all go to whichever text
    // field is active; undo and redo change the model.
    let edit_item = NSMenuItem::new(mtm);
    let edit_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Edit"));
    edit_menu.addItem(&mine(
        ns_string!("Undo"),
        Some(sel!(undoEdit:)),
        ns_string!("z"),
    ));
    edit_menu.addItem(&mine(
        ns_string!("Redo"),
        Some(sel!(redoEdit:)),
        ns_string!("Z"),
    ));
    edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
    edit_menu.addItem(&item(ns_string!("Cut"), Some(sel!(cut:)), ns_string!("x")));
    edit_menu.addItem(&item(
        ns_string!("Copy"),
        Some(sel!(copy:)),
        ns_string!("c"),
    ));
    edit_menu.addItem(&item(
        ns_string!("Paste"),
        Some(sel!(paste:)),
        ns_string!("v"),
    ));
    edit_menu.addItem(&item(
        ns_string!("Select All"),
        Some(sel!(selectAll:)),
        ns_string!("a"),
    ));
    edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
    edit_menu.addItem(&mine(
        ns_string!("Rename"),
        Some(sel!(renameSelected:)),
        ns_string!(""),
    ));
    edit_menu.addItem(&mine(
        ns_string!("Remove from View"),
        Some(sel!(deleteFromView:)),
        ns_string!(""),
    ));
    edit_menu.addItem(&mine(
        ns_string!("Delete from Model"),
        Some(sel!(deleteFromModel:)),
        ns_string!(""),
    ));
    edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
    edit_menu.addItem(&mine(
        ns_string!("Describe a Change…"),
        Some(sel!(describeChange:)),
        ns_string!("k"),
    ));
    edit_menu.addItem(&mine(
        ns_string!("New Picture…"),
        Some(sel!(newPicture:)),
        ns_string!(""),
    ));
    edit_item.setSubmenu(Some(&edit_menu));
    bar.addItem(&edit_item);
    // View menu.
    let view_item = NSMenuItem::new(mtm);
    let view_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("View"));
    view_menu.addItem(&mine(
        ns_string!("Write"),
        Some(sel!(writeMode:)),
        ns_string!("1"),
    ));
    view_menu.addItem(&mine(
        ns_string!("Model"),
        Some(sel!(modelMode:)),
        ns_string!("2"),
    ));
    view_menu.addItem(&mine(
        ns_string!("Publish"),
        Some(sel!(publishMode:)),
        ns_string!("3"),
    ));
    view_menu.addItem(&NSMenuItem::separatorItem(mtm));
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
    view_menu.addItem(&NSMenuItem::separatorItem(mtm));
    for i in c4::menu_items(mtm, delegate) {
        view_menu.addItem(&i);
    }
    view_item.setSubmenu(Some(&view_menu));
    bar.addItem(&view_item);
    // Design menu: the frame, patterns, frameworks and tests.
    bar.addItem(&domain::menu_item(mtm, delegate));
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

/// A sort key that orders runs of digits by value, the rest ignoring case.
fn natural_key(name: &str) -> Vec<(u8, u64, String)> {
    let mut out = vec![];
    let mut chars = name.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            let mut n: u64 = 0;
            while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                n = n.saturating_mul(10).saturating_add(d as u64);
                chars.next();
            }
            out.push((0, n, String::new()));
        } else {
            let mut t = String::new();
            while let Some(&c) = chars.peek().filter(|c| !c.is_ascii_digit()) {
                t.extend(c.to_lowercase());
                chars.next();
            }
            out.push((1, 0, t));
        }
    }
    out
}
