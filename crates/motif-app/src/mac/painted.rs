//! One flipped NSView class whose drawing and clicks are Rust closures. The
//! canvas, sidebar, inspector, status bar and zoom control are all these.

use objc2::rc::Retained;
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSView};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::cell::RefCell;

pub type DrawFn = Box<dyn Fn(&Painted, NSRect)>;
/// Called with the click point in the view's own (flipped) coordinates and
/// the click count.
pub type ClickFn = Box<dyn Fn(&Painted, NSPoint, isize)>;
/// Called while the mouse is dragged, with how far it moved (x right, y
/// down).
pub type DragFn = Box<dyn Fn(&Painted, f64, f64)>;

#[derive(Default)]
pub struct PaintedIvars {
    draw: RefCell<Option<DrawFn>>,
    click: RefCell<Option<ClickFn>>,
    drag: RefCell<Option<DragFn>>,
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
        }
    }
);

impl Painted {
    pub fn new(mtm: MainThreadMarker, draw: DrawFn) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PaintedIvars {
            draw: RefCell::new(Some(draw)),
            click: RefCell::new(None),
            drag: RefCell::new(None),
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

    pub fn redraw(&self) {
        self.setNeedsDisplay(true);
    }
}
