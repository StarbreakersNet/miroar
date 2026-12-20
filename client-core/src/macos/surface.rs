//! The view that holds the stream's picture. A click on it can take control of the host: the
//! window decides, this view only tells it a click happened, where, and with which keys held.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSResponder, NSView};
use objc2_foundation::{NSObject, NSPoint, NSRect};

use crate::actions::{CLICK_MAX_S, CLICK_SLOP, Modifiers};

/// A click, in the view's coordinates; the `count`-th in a row.
pub type ClickHandler = Rc<dyn Fn(NSPoint, isize, Modifiers)>;

#[derive(Default)]
pub struct SurfaceIvars {
    handler: RefCell<Option<ClickHandler>>,
    /// Where and when the button went down, in the window's coordinates.
    press: Cell<Option<(NSPoint, f64)>>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MiroarStreamSurface"]
    #[ivars = SurfaceIvars]
    pub struct StreamSurface;

    impl StreamSurface {
        /// Otherwise the first click on an inactive window would only activate it.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().press.set(Some((event.locationInWindow(), event.timestamp())));
        }

        /// A drag or a long press is not a click.
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let Some((start, pressed_at)) = self.ivars().press.take() else {
                return;
            };
            let end = event.locationInWindow();
            let moved = (end.x - start.x).hypot(end.y - start.y);
            if moved > CLICK_SLOP || event.timestamp() - pressed_at > CLICK_MAX_S {
                return;
            }
            let handler = self.ivars().handler.borrow().clone();
            if let Some(handler) = handler {
                handler(self.convertPoint_fromView(end, None), event.clickCount(), modifiers(event));
            }
        }
    }
);

impl StreamSurface {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(SurfaceIvars::default());
        // SAFETY: NSView's designated initializer, which `StreamSurface` inherits without redefining it.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    pub fn set_handler(&self, handler: ClickHandler) {
        *self.ivars().handler.borrow_mut() = Some(handler);
    }
}

fn modifiers(event: &NSEvent) -> Modifiers {
    let flags = event.modifierFlags();
    Modifiers {
        command: flags.contains(NSEventModifierFlags::Command),
        control: flags.contains(NSEventModifierFlags::Control),
        option: flags.contains(NSEventModifierFlags::Option),
        shift: flags.contains(NSEventModifierFlags::Shift),
    }
}
