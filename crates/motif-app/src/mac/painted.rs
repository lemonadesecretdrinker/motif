//! One flipped NSView class whose drawing and clicks are Rust closures. The
//! canvas, sidebar, inspector, status bar and zoom control are all these.

use objc2::rc::Retained;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSMenu, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::RefCell;

pub type DrawFn = Box<dyn Fn(&Painted, NSRect)>;
/// Called with the click point in the view's own (flipped) coordinates and
/// the click count.
pub type ClickFn = Box<dyn Fn(&Painted, NSPoint, isize)>;
/// Called while the mouse is dragged, with how far it moved (x right, y
/// down).
pub type DragFn = Box<dyn Fn(&Painted, f64, f64)>;
/// Called with a point in the view's own coordinates (mouse dragged to, or
/// released at).
pub type PointFn = Box<dyn Fn(&Painted, NSPoint)>;
/// Called with a key's code, its characters and the modifier flags.
/// Returns whether the key was handled.
pub type KeyFn = Box<dyn Fn(&Painted, u16, String, NSEventModifierFlags) -> bool>;
/// Called for a scroll-wheel or trackpad scroll at a point, with the event.
/// Returns whether it was handled; if not, the view scrolls as usual.
pub type WheelFn = Box<dyn Fn(&Painted, NSPoint, &NSEvent) -> bool>;
/// Builds the context menu for a right-click at a point.
pub type MenuFn = Box<dyn Fn(&Painted, NSPoint) -> Option<Retained<NSMenu>>>;

#[derive(Default)]
pub struct PaintedIvars {
    draw: RefCell<Option<DrawFn>>,
    click: RefCell<Option<ClickFn>>,
    drag: RefCell<Option<DragFn>>,
    moved: RefCell<Option<PointFn>>,
    released: RefCell<Option<PointFn>>,
    key: RefCell<Option<KeyFn>>,
    menu: RefCell<Option<MenuFn>>,
    wheel: RefCell<Option<WheelFn>>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "MotifPainted"]
    #[ivars = PaintedIvars]
    pub struct Painted;

    impl Painted {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, dirty: NSRect) {
            if let Some(f) = self.ivars().draw.borrow().as_ref() {
                f(self, dirty);
            }
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let at = self.convertPoint_fromView(event.locationInWindow(), None);
            if let Some(f) = self.ivars().click.borrow().as_ref() {
                f(self, at, event.clickCount());
            }
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if let Some(f) = self.ivars().drag.borrow().as_ref() {
                f(self, event.deltaX(), event.deltaY());
            }
            if let Some(f) = self.ivars().moved.borrow().as_ref() {
                let at = self.convertPoint_fromView(event.locationInWindow(), None);
                f(self, at);
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if let Some(f) = self.ivars().released.borrow().as_ref() {
                let at = self.convertPoint_fromView(event.locationInWindow(), None);
                f(self, at);
            }
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let at = self.convertPoint_fromView(event.locationInWindow(), None);
            let handled = self
                .ivars()
                .wheel
                .borrow()
                .as_ref()
                .is_some_and(|f| f(self, at, event));
            if handled || self.wheel_across(event) {
                return;
            }
            unsafe { msg_send![super(self), scrollWheel: event] }
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            self.ivars().key.borrow().is_some()
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let handled = self.ivars().key.borrow().as_ref().is_some_and(|f| {
                let chars = event
                    .charactersIgnoringModifiers()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                f(self, event.keyCode(), chars, event.modifierFlags())
            });
            if !handled {
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, event: &NSEvent) -> Option<Retained<NSMenu>> {
            let at = self.convertPoint_fromView(event.locationInWindow(), None);
            let menu = self.ivars().menu.borrow().as_ref().and_then(|f| f(self, at));
            super::switch::canvas_menu_shown(menu.as_ref());
            menu
        }
    }
);

impl Painted {
    pub fn new(mtm: MainThreadMarker, draw: DrawFn) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PaintedIvars {
            draw: RefCell::new(Some(draw)),
            click: RefCell::new(None),
            drag: RefCell::new(None),
            moved: RefCell::new(None),
            released: RefCell::new(None),
            key: RefCell::new(None),
            menu: RefCell::new(None),
            wheel: RefCell::new(None),
        });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(100.0, 100.0));
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    pub fn on_click(&self, f: ClickFn) {
        *self.ivars().click.borrow_mut() = Some(f);
    }

    pub fn on_drag(&self, f: DragFn) {
        *self.ivars().drag.borrow_mut() = Some(f);
    }

    pub fn on_move(&self, f: PointFn) {
        *self.ivars().moved.borrow_mut() = Some(f);
    }

    pub fn on_release(&self, f: PointFn) {
        *self.ivars().released.borrow_mut() = Some(f);
    }

    pub fn on_key(&self, f: KeyFn) {
        *self.ivars().key.borrow_mut() = Some(f);
    }

    pub fn on_menu(&self, f: MenuFn) {
        *self.ivars().menu.borrow_mut() = Some(f);
    }

    pub fn on_wheel(&self, f: WheelFn) {
        *self.ivars().wheel.borrow_mut() = Some(f);
    }

    /// A mouse wheel only turns up and down. Where this view scrolls only
    /// across (the view drawer), turn that into scrolling across, so the
    /// wheel scrolls everywhere. True when the event was used.
    fn wheel_across(&self, event: &NSEvent) -> bool {
        let Some(scroll) = self.enclosingScrollView() else {
            return false;
        };
        let (dx, dy) = (event.scrollingDeltaX(), event.scrollingDeltaY());
        if dx.abs() > 0.01 || dy.abs() < 0.01 {
            return false;
        }
        let clip = scroll.contentView();
        let room = clip.bounds();
        let size = self.frame().size;
        let only_across =
            size.height <= room.size.height + 0.5 && size.width > room.size.width + 0.5;
        if !only_across {
            return false;
        }
        let step = wheel_step(event, dy);
        let to = NSPoint::new(room.origin.x - step, room.origin.y);
        let to = clip.constrainBoundsRect(NSRect::new(to, room.size)).origin;
        clip.scrollToPoint(to);
        scroll.reflectScrolledClipView(&clip);
        true
    }

    pub fn redraw(&self) {
        self.setNeedsDisplay(true);
    }
}

/// How far a wheel turn moves, in points: a trackpad gives points already,
/// a mouse wheel gives lines.
pub fn wheel_step(event: &NSEvent, delta: f64) -> f64 {
    if event.hasPreciseScrollingDeltas() {
        delta
    } else {
        delta * 12.0
    }
}
