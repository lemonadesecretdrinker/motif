//! The toolbar's Show As switch (notation | Pictures). A plain segmented
//! control in a toolbar never sees its own right-click: the toolbar takes it
//! for its Customize menu. This one pops up its menu itself, so a right-click
//! (or a control-click) offers the notations.

use objc2::rc::Retained;
use objc2::{define_class, msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSControl, NSEvent, NSEventModifierFlags, NSMenu, NSSegmentedControl, NSView};

define_class!(
    #[unsafe(super(NSSegmentedControl, NSControl, NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "MotifNotationSwitch"]
    pub struct NotationSwitch;

    impl NotationSwitch {
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.pop(event);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if event.modifierFlags().contains(NSEventModifierFlags::Control) {
                self.pop(event);
            } else {
                let _: () = unsafe { msg_send![super(self), mouseDown: event] };
            }
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            self.menu()
        }
    }
);

impl NotationSwitch {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), init] }
    }

    fn pop(&self, event: &NSEvent) {
        if let Some(menu) = self.menu() {
            NSMenu::popUpContextMenu_withEvent_forView(&menu, event, self);
        }
    }
}
