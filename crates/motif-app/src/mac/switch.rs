//! The toolbar's Show As switch (notation | pictures, symbol sets included).
//! Each segment holds a menu: the notations (ArchiMate, C4, SysML v2, UML,
//! OmniGraffle), a tick list of domain symbol sets (VMware, Cisco...) and
//! a tick list of picture packs. Three ways open a segment's menu:
//!
//! - Right-click or control-click on the segment. A toolbar takes those
//!   for itself before the control sees them, so an event monitor catches
//!   them first ([`install_monitor`]).
//! - Click the segment when it is already chosen.
//! - Click and hold the segment (AppKit's own segment menu).
//!
//! `MOTIF_PROBE_SWITCH=1` sends each of those as real events through the
//! app's event queue, says on stderr whether a menu opened, and quits. It
//! needs no Accessibility permission, so a build can be checked unattended.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSApplication, NSControl, NSEvent, NSEventMask, NSEventModifierFlags,
    NSEventTrackingRunLoopMode, NSEventType, NSMenu, NSMenuDidBeginTrackingNotification,
    NSSegmentedControl, NSView, NSWindow,
};
use objc2_foundation::{
    NSArray, NSNotification, NSNotificationCenter, NSPoint, NSProcessInfo, NSRunLoop,
    NSRunLoopCommonModes,
};

thread_local! {
    /// Which route last opened the notation menu (for the probe).
    static OPENED: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// The last context menu the canvas handed out (for the probe).
    static CANVAS_MENU: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSSegmentedControl, NSControl, NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "MotifNotationSwitch"]
    pub struct NotationSwitch;

    impl NotationSwitch {
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.pop(event, "right-click on the switch");
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if event.modifierFlags().contains(NSEventModifierFlags::Control) {
                self.pop(event, "control-click on the switch");
                return;
            }
            let before = self.selectedSegment();
            let at = self.segment_at(event);
            let started = Instant::now();
            // AppKit tracks the click, shows the held segment's menu, and
            // sends the action.
            let _: () = unsafe { msg_send![super(self), mouseDown: event] };
            let quick = started.elapsed().as_secs_f64() < 0.45;
            // A quick click on the segment that is already chosen opens its
            // menu: the other notations, or its tick list.
            if quick && before == at && self.selectedSegment() == at {
                self.drop_down(at);
            }
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, event: &NSEvent) -> Option<Retained<NSMenu>> {
            self.menuForSegment(self.segment_at(event)).or_else(|| self.menu())
        }
    }
);

impl NotationSwitch {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }

    /// Where each segment starts and how wide it is.
    fn spans(&self) -> Vec<(f64, f64)> {
        let n = self.segmentCount().max(1);
        let fixed: Vec<f64> = (0..n).map(|i| self.widthForSegment(i)).collect();
        let widths: Vec<f64> = if fixed.iter().all(|w| *w > 0.0) {
            fixed
        } else {
            // Sized to fit: share out by the labels' lengths.
            let len: Vec<f64> = (0..n)
                .map(|i| {
                    self.labelForSegment(i)
                        .map(|s| s.length() as f64 + 3.0)
                        .unwrap_or(1.0)
                })
                .collect();
            let total: f64 = len.iter().sum();
            len.iter()
                .map(|l| self.bounds().size.width * l / total)
                .collect()
        };
        let mut x = 0.0;
        widths
            .into_iter()
            .map(|w| {
                let s = (x, w);
                x += w;
                s
            })
            .collect()
    }

    /// The segment under the event.
    fn segment_at(&self, event: &NSEvent) -> isize {
        let at = self.convertPoint_fromView(event.locationInWindow(), None);
        let spans = self.spans();
        spans
            .iter()
            .position(|(x, w)| at.x < x + w)
            .unwrap_or(spans.len().saturating_sub(1)) as isize
    }

    fn pop(&self, event: &NSEvent, route: &'static str) {
        let menu = self
            .menuForSegment(self.segment_at(event))
            .or_else(|| self.menu());
        if let Some(menu) = menu {
            OPENED.set(Some(route));
            NSMenu::popUpContextMenu_withEvent_forView(&menu, event, self);
        }
    }

    /// A segment's menu, dropped down under it.
    fn drop_down(&self, segment: isize) {
        if let Some(menu) = self.menuForSegment(segment) {
            OPENED.set(Some("click on the chosen notation"));
            let y = if self.isFlipped() {
                self.bounds().size.height + 4.0
            } else {
                -4.0
            };
            let x = self
                .spans()
                .get(segment.max(0) as usize)
                .map(|s| s.0)
                .unwrap_or(0.0);
            menu.popUpMenuPositioningItem_atLocation_inView(None, NSPoint::new(x, y), Some(self));
        }
    }
}

/// Catch right-clicks and control-clicks on the switch before the toolbar
/// does. Call once, after the toolbar is built.
pub fn install_monitor(switch: &NSSegmentedControl) {
    let Some(switch) = switch.downcast_ref::<NotationSwitch>() else {
        return;
    };
    let switch: Retained<NotationSwitch> = switch.retain();
    let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit hands the monitor a live event.
        let ev = unsafe { event.as_ref() };
        let right = ev.r#type() == NSEventType::RightMouseDown;
        let control = ev.r#type() == NSEventType::LeftMouseDown
            && ev.modifierFlags().contains(NSEventModifierFlags::Control);
        if (right || control) && over(&switch, ev) {
            let route = if right {
                "right-click on the switch"
            } else {
                "control-click on the switch"
            };
            switch.pop(ev, route);
            return std::ptr::null_mut();
        }
        event.as_ptr()
    });
    let mask = NSEventMask::RightMouseDown | NSEventMask::LeftMouseDown;
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &handler) };
    // The monitor lives as long as the app.
    std::mem::forget(monitor);
}

/// Whether the event lands on the switch while it can be used.
fn over(switch: &NotationSwitch, ev: &NSEvent) -> bool {
    let (Some(win), Some(mine)) = (ev.window(MainThreadMarker::from(switch)), switch.window())
    else {
        return false;
    };
    if !std::ptr::eq(&*win, &*mine) || switch.isHiddenOrHasHiddenAncestor() || !switch.isEnabled() {
        return false;
    }
    let at = switch.convertPoint_fromView(ev.locationInWindow(), None);
    // (Any segment: each holds its own menu.)
    let b = switch.bounds();
    at.x >= 0.0 && at.y >= 0.0 && at.x <= b.size.width && at.y <= b.size.height
}

/// The canvas reports the context menu it hands out, so the probe can
/// close it again.
pub fn canvas_menu_shown(menu: Option<&Retained<NSMenu>>) {
    CANVAS_MENU.with(|m| *m.borrow_mut() = menu.cloned());
}

// ---------------------------------------------------------------------------
// MOTIF_PROBE_SWITCH

const CASES: [&str; 5] = [
    "right-click on the switch",
    "control-click on the switch",
    "click on the chosen notation",
    "click and hold on the notation",
    "right-click on the canvas",
];

thread_local! {
    static STEP: Cell<usize> = const { Cell::new(0) };
    /// Whether any menu began tracking since the last press.
    static BEGAN: Cell<bool> = const { Cell::new(false) };
    static RESULTS: RefCell<Vec<(String, bool)>> = const { RefCell::new(Vec::new()) };
}

/// What the probe needs from the window.
pub struct Probe<'a> {
    pub target: &'a AnyObject,
    pub window: &'a NSWindow,
    pub switch: &'a NSSegmentedControl,
    pub canvas: &'a NSView,
}

/// Run the next probe step. Even steps press, odd steps look and close.
pub fn probe(p: &Probe) {
    let step = STEP.get();
    STEP.set(step + 1);
    let case = step / 2;
    if step == 0 {
        report_hit(p);
        let seen = RcBlock::new(|_n: NonNull<NSNotification>| BEGAN.set(true));
        let token = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(NSMenuDidBeginTrackingNotification),
                None,
                None,
                &seen,
            )
        };
        std::mem::forget(token);
    }
    if case >= CASES.len() {
        let results = RESULTS.with(|r| r.borrow().clone());
        let passed = results.iter().filter(|(_, ok)| *ok).count();
        eprintln!(
            "Motif probe: {passed} of {} routes opened a menu",
            results.len()
        );
        NSApplication::sharedApplication(p.target_mtm()).terminate(None);
        return;
    }
    if step % 2 == 0 {
        OPENED.set(None);
        BEGAN.set(false);
        press(p, CASES[case]);
        // Look while any menu is tracking: common modes include tracking.
        later(p.target, 1.0);
    } else {
        let mode = NSRunLoop::currentRunLoop().currentMode();
        let tracking = mode
            .as_deref()
            .is_some_and(|m| m == unsafe { NSEventTrackingRunLoopMode });
        let ours = OPENED.take();
        let ok = BEGAN.get();
        eprintln!(
            "Motif probe: {}: {} (tracking {tracking}, opened by {})",
            CASES[case],
            if ok { "MENU OPENED" } else { "no menu" },
            ours.unwrap_or("AppKit or nothing")
        );
        RESULTS.with(|r| r.borrow_mut().push((CASES[case].to_string(), ok)));
        close_menus(p);
        if CASES[case].contains("hold") {
            post(
                p,
                NSEventType::LeftMouseUp,
                first_segment(p),
                NSEventModifierFlags::empty(),
            );
        }
        later(p.target, 0.6);
    }
}

impl Probe<'_> {
    fn target_mtm(&self) -> MainThreadMarker {
        MainThreadMarker::from(self.window)
    }
}

fn report_hit(p: &Probe) {
    let at = first_segment(p);
    let top = p
        .window
        .contentView()
        .and_then(|c| unsafe { c.superview() });
    let hit = top.and_then(|t| t.hitTest(at));
    let name = hit
        .as_ref()
        .map(|v| v.class().name().to_string_lossy().into_owned())
        .unwrap_or_else(|| "nothing".into());
    eprintln!(
        "Motif probe: the switch is {} and {}; a click on it lands on {name}",
        if p.switch.isEnabled() {
            "enabled"
        } else {
            "DISABLED"
        },
        if p.switch.isHiddenOrHasHiddenAncestor() {
            "HIDDEN"
        } else {
            "visible"
        },
    );
}

/// The middle of the first segment, in window coordinates.
fn first_segment(p: &Probe) -> NSPoint {
    let b = p.switch.bounds();
    p.switch
        .convertPoint_toView(NSPoint::new(b.size.width * 0.12, b.size.height / 2.0), None)
}

fn press(p: &Probe, case: &str) {
    let none = NSEventModifierFlags::empty();
    if case.contains("canvas") {
        let b = p.canvas.visibleRect();
        let mid = NSPoint::new(
            b.origin.x + b.size.width / 2.0,
            b.origin.y + b.size.height / 2.0,
        );
        let at = p.canvas.convertPoint_toView(mid, None);
        post(p, NSEventType::RightMouseDown, at, none);
        post(p, NSEventType::RightMouseUp, at, none);
        return;
    }
    let at = first_segment(p);
    if case.starts_with("right") {
        post(p, NSEventType::RightMouseDown, at, none);
        post(p, NSEventType::RightMouseUp, at, none);
    } else if case.starts_with("control") {
        post(
            p,
            NSEventType::LeftMouseDown,
            at,
            NSEventModifierFlags::Control,
        );
        post(
            p,
            NSEventType::LeftMouseUp,
            at,
            NSEventModifierFlags::Control,
        );
    } else if case.contains("hold") {
        // The button stays down until the look step lets it go.
        post(p, NSEventType::LeftMouseDown, at, none);
    } else {
        p.switch.setSelectedSegment(0);
        post(p, NSEventType::LeftMouseDown, at, none);
        post(p, NSEventType::LeftMouseUp, at, none);
    }
}

fn post(p: &Probe, ty: NSEventType, at: NSPoint, flags: NSEventModifierFlags) {
    let now = NSProcessInfo::processInfo().systemUptime();
    let ev = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        ty,
        at,
        flags,
        now,
        p.window.windowNumber(),
        None,
        0,
        1,
        if matches!(ty, NSEventType::LeftMouseUp | NSEventType::RightMouseUp) { 0.0 } else { 1.0 },
    );
    if let Some(ev) = ev {
        NSApplication::sharedApplication(p.target_mtm()).postEvent_atStart(&ev, false);
    }
}

fn close_menus(p: &Probe) {
    if let Some(m) = p.switch.menu() {
        m.cancelTracking();
    }
    if let Some(m) = p.switch.menuForSegment(0) {
        m.cancelTracking();
    }
    CANVAS_MENU.with(|m| {
        if let Some(m) = m.borrow_mut().take() {
            m.cancelTracking();
        }
    });
}

fn later(target: &AnyObject, delay: f64) {
    let none: Option<&AnyObject> = None;
    let modes = NSArray::from_slice(&[unsafe { NSRunLoopCommonModes }]);
    unsafe {
        let _: () = msg_send![
            target,
            performSelector: sel!(probeSwitch:),
            withObject: none,
            afterDelay: delay,
            inModes: &*modes
        ];
    }
}
