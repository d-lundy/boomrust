//! A button for the capture screen.
//!
//! macOS draws its own buttons with SwiftUI. Loading that costs the menu bar process 2 to 3 MB
//! that never come back, and makes the capture screen open later.

use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, rc::Retained,
    runtime::Bool,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSColor, NSEvent, NSFont, NSImage, NSImageView,
    NSTextField, NSView,
};
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};

use crate::core::design::{ACCENT, fractions};

const SIDE: f64 = 13.0;
const HEIGHT: f64 = 30.0;

/// To be read on the blue of the main button.
fn on_main() -> Retained<NSColor> {
    NSColor::whiteColor()
}

pub struct State {
    press: Box<dyn Fn()>,
    /// What Return does stands out.
    is_main: bool,
}

define_class!(
    // SAFETY: the overridden methods follow NSView's rules, and this type does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    pub struct PushButton;

    impl PushButton {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        // The words on the button must not take the click.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            // SAFETY: NSView's `hitTest:` has this signature.
            let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: point] };
            hit.map(|_| Retained::into_super(self.retain()))
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            self.show_down(true);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            self.show_down(self.has_inside(event));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.show_down(false);
            // As usual, letting go somewhere else does nothing.
            if self.has_inside(event) {
                (self.ivars().press)();
            }
        }

        // A right click cancels everywhere on the capture screen. NSView passes it on.

        #[unsafe(method(accessibilityPerformPress))]
        fn perform_press(&self) -> Bool {
            (self.ivars().press)();
            Bool::YES
        }
    }

    unsafe impl NSObjectProtocol for PushButton {}
);

impl PushButton {
    /// `help` is the tooltip. With `icon`, the name of a system symbol, the title is only read
    /// aloud.
    pub fn new(
        mtm: MainThreadMarker,
        title: &str,
        icon: Option<&str>,
        help: &str,
        is_main: bool,
        press: impl Fn() + 'static,
    ) -> Retained<Self> {
        let title = NSString::from_str(title);
        let image = icon.and_then(|name| {
            let name = NSString::from_str(name);
            NSImage::imageWithSystemSymbolName_accessibilityDescription(&name, None)
        });
        let face: Retained<NSView> = if let Some(image) = image {
            let view = NSImageView::imageViewWithImage(&image, mtm);
            let color = if is_main {
                on_main()
            } else {
                NSColor::labelColor()
            };
            view.setContentTintColor(Some(&color));
            view.setFrameSize(image.size());
            view.setAccessibilityElement(false);
            Retained::into_super(Retained::into_super(view))
        } else {
            let words = NSTextField::labelWithString(&title, mtm);
            words.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, 0.23)));
            if is_main {
                words.setTextColor(Some(&on_main()));
            }
            words.sizeToFit();
            words.setAccessibilityElement(false);
            Retained::into_super(Retained::into_super(words))
        };
        let size = face.frame().size;
        // Symbols differ in size, and the buttons should not.
        let width = if icon.is_some() {
            HEIGHT + 6.0
        } else {
            (size.width + SIDE * 2.0).ceil()
        };
        face.setFrameOrigin(NSPoint::new(
            ((width - size.width) / 2.0).round(),
            ((HEIGHT - size.height) / 2.0).round(),
        ));

        let this = Self::alloc(mtm).set_ivars(State {
            press: Box::new(press),
            is_main,
        });
        let frame = NSRect::new(NSPoint::default(), NSSize::new(width, HEIGHT));
        // SAFETY: NSView's `initWithFrame:` has this signature.
        let this: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        this.addSubview(&face);
        this.setWantsLayer(true);
        if let Some(layer) = this.layer() {
            layer.setCornerRadius(8.0);
        }
        this.show_down(false);
        let help = NSString::from_str(help);
        this.setToolTip(Some(&help));
        this.setAccessibilityElement(true);
        // SAFETY: the constant is provided by the system.
        this.setAccessibilityRole(Some(unsafe { NSAccessibilityButtonRole }));
        this.setAccessibilityLabel(Some(&title));
        this.setAccessibilityHelp(Some(&help));
        this
    }

    fn has_inside(&self, event: &NSEvent) -> bool {
        let at = self.convertPoint_fromView(event.locationInWindow(), None);
        self.mouse_inRect(at, self.bounds())
    }

    fn show_down(&self, is_down: bool) {
        if let Some(layer) = self.layer() {
            let fill = if self.ivars().is_main {
                let strength = if is_down { 0.75 } else { 1.0 };
                let [r, g, b] = fractions(ACCENT);
                NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, strength)
            } else {
                let strength = if is_down { 0.3 } else { 0.1 };
                NSColor::labelColor().colorWithAlphaComponent(strength)
            };
            layer.setBackgroundColor(Some(&fill.CGColor()));
        }
    }
}
