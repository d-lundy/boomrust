//! A picture that stays on top of all windows.
//!
//! It lives in the menu bar process. A window of its own process would need far more memory
//! than the picture itself.

use std::cell::{Cell, OnceCell};

use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, Bool, Sel},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSColor, NSEvent, NSEventModifierFlags,
    NSFloatingWindowLevel, NSMenu, NSMenuItem, NSPanel, NSTrackingArea, NSTrackingAreaOptions,
    NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    kCGColorSpaceSRGB,
};
use objc2_foundation::{NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{CALayer, CATransaction};

use super::push_button::PushButton;
use crate::core::picture::Picture;

/// No side gets shorter than this, so the picture can always be found and moved.
const LEAST: f64 = 48.0;
/// How many times its own size a picture can have.
const MOST: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Copy,
    Save,
    Edit,
    Close,
}

/// Called with the number of the pin. The pin may be dropped only after this has returned.
type Done = fn(u32, Wish);

/// Disappears when dropped.
pub struct Pin {
    pub number: u32,
    size: (u32, u32),
    pixels: CFRetained<CFData>,
    panel: Retained<Panel>,
}

impl Pin {
    /// Shows `picture` at `frame`, in AppKit's coordinates.
    pub fn new(
        mtm: MainThreadMarker,
        number: u32,
        picture: Picture,
        frame: NSRect,
        done: Done,
    ) -> Result<Self, String> {
        let size = picture.size();
        // The image on the screen uses the same bytes.
        let pixels = CFData::from_bytes(picture.rgba());
        drop(picture);
        let image = image(&pixels, size).ok_or("macOS could not show the picture.")?;
        let panel = Panel::new(mtm, frame);
        let view = View::new(
            mtm,
            &image,
            frame.size,
            State {
                number,
                natural: Cell::new(frame.size),
                done,
                close: OnceCell::new(),
            },
        );
        panel.setContentView(Some(&view));
        panel.makeFirstResponder(Some(&view));
        panel.orderFrontRegardless();
        CATransaction::flush();
        Ok(Self {
            number,
            size,
            pixels,
            panel,
        })
    }

    pub fn picture(&self) -> Result<Picture, String> {
        Picture::new(self.size.0, self.size.1, self.pixels.to_vec())
    }

    pub fn frame(&self) -> NSRect {
        self.panel.frame()
    }
}

impl Drop for Pin {
    fn drop(&mut self) {
        self.panel.orderOut(None);
        self.panel.setContentView(None);
        self.panel.close();
    }
}

fn image(pixels: &CFData, (width, height): (u32, u32)) -> Option<CFRetained<CGImage>> {
    let provider = CGDataProvider::with_cf_data(Some(pixels))?;
    let (width, height) = (width as usize, height as usize);
    // SAFETY: the provider has four bytes for each pixel, and `decode` may be null.
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            width * 4,
            CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).as_deref(),
            CGBitmapInfo(CGImageAlphaInfo::Last.0),
            Some(&provider),
            std::ptr::null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

/// A place in the middle of the screen for a picture, which is made smaller if it has to.
pub fn in_middle(screen: NSRect, (width, height): (u32, u32), scale: f64) -> NSRect {
    const ROOM: f64 = 0.7;
    let (width, height) = (f64::from(width) / scale, f64::from(height) / scale);
    let shrink = (screen.size.width * ROOM / width)
        .min(screen.size.height * ROOM / height)
        .min(1.0);
    let size = NSSize::new((width * shrink).max(1.0), (height * shrink).max(1.0));
    NSRect::new(
        NSPoint::new(
            (screen.origin.x + (screen.size.width - size.width) / 2.0).round(),
            (screen.origin.y + (screen.size.height - size.height) / 2.0).round(),
        ),
        size,
    )
}

/// The frame made larger or smaller around `at`, which is a part of its size.
fn resized(frame: NSRect, natural: NSSize, factor: f64, at: (f64, f64)) -> NSRect {
    let least = LEAST / natural.width.min(natural.height).max(1.0);
    let now = frame.size.width / natural.width.max(1.0);
    // A picture that is small already may stay as it is.
    let scale = (now * factor).clamp(least.min(1.0), MOST);
    let size = NSSize::new(natural.width * scale, natural.height * scale);
    NSRect::new(
        NSPoint::new(
            frame.origin.x + (frame.size.width - size.width) * at.0,
            frame.origin.y + (frame.size.height - size.height) * at.1,
        ),
        size,
    )
}

define_class!(
    // SAFETY: NSPanel has no special subclassing rules, and this type does not implement Drop.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    struct Panel;

    impl Panel {
        // Windows without a title bar refuse the keyboard unless they ask for it.
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key_window(&self) -> bool {
            true
        }
    }

    unsafe impl NSObjectProtocol for Panel {}
);

impl Panel {
    fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        // Non-activating: a click on it leaves the user's app in front.
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        // SAFETY: this is NSWindow's designated initializer.
        let panel: Retained<Self> = unsafe {
            msg_send![
                super(Self::alloc(mtm).set_ivars(())),
                initWithContentRect: frame,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        // SAFETY: Rust owns the panel, so AppKit must not release it on close.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setLevel(NSFloatingWindowLevel);
        panel.setHidesOnDeactivate(false);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(true);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
        panel.setTitle(&NSString::from_str("Pinned picture"));
        panel
    }
}

struct State {
    number: u32,
    /// How large it was when it was pinned.
    natural: Cell<NSSize>,
    done: Done,
    close: OnceCell<Retained<PushButton>>,
}

define_class!(
    // SAFETY: the overridden methods follow NSView's rules, and this type does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    struct View;

    impl View {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if event.clickCount() == 2 {
                return self.finish(Wish::Edit);
            }
            if let Some(window) = self.window() {
                window.performWindowDragWithEvent(event);
            }
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.show_close(true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.show_close(false);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            const LINE: f64 = 10.0;
            let by = event.scrollingDeltaY();
            let by = if event.hasPreciseScrollingDeltas() { by } else { by * LINE };
            self.resize((by / 300.0).exp(), event);
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn magnify(&self, event: &NSEvent) {
            self.resize(1.0 + event.magnification(), event);
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            Some(self.menu())
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            const ESCAPE: u16 = 53;
            if event.keyCode() == ESCAPE {
                self.finish(Wish::Close);
            }
        }

        // Keys held together with Command arrive here.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> Bool {
            let held = event.modifierFlags() & NSEventModifierFlags::DeviceIndependentFlagsMask;
            if held - NSEventModifierFlags::CapsLock != NSEventModifierFlags::Command {
                return Bool::NO;
            }
            let key = event.charactersIgnoringModifiers();
            self.finish(match key.map(|key| key.to_string().to_lowercase()).as_deref() {
                Some("c") => Wish::Copy,
                Some("s") => Wish::Save,
                Some("e") => Wish::Edit,
                Some("w") => Wish::Close,
                _ => return Bool::NO,
            });
            Bool::YES
        }

        #[unsafe(method(pinCopy:))]
        fn pin_copy(&self, _sender: Option<&AnyObject>) {
            self.finish(Wish::Copy);
        }

        #[unsafe(method(pinSave:))]
        fn pin_save(&self, _sender: Option<&AnyObject>) {
            self.finish(Wish::Save);
        }

        #[unsafe(method(pinEdit:))]
        fn pin_edit(&self, _sender: Option<&AnyObject>) {
            self.finish(Wish::Edit);
        }

        #[unsafe(method(pinClose:))]
        fn pin_close(&self, _sender: Option<&AnyObject>) {
            self.finish(Wish::Close);
        }

        #[unsafe(method(pinActualSize:))]
        fn pin_actual_size(&self, _sender: Option<&AnyObject>) {
            let Some(window) = self.window() else { return };
            let (frame, natural) = (window.frame(), self.ivars().natural.get());
            let back = natural.width / frame.size.width;
            self.set_frame(resized(frame, natural, back, (0.5, 0.5)));
        }
    }

    unsafe impl NSObjectProtocol for View {}
);

impl View {
    fn new(mtm: MainThreadMarker, image: &CGImage, size: NSSize, state: State) -> Retained<Self> {
        // SAFETY: this is NSView's designated initializer.
        let view: Retained<Self> = unsafe {
            msg_send![
                super(Self::alloc(mtm).set_ivars(state)),
                initWithFrame: NSRect::new(NSPoint::default(), size),
            ]
        };
        let layer = CALayer::new();
        let image: &AnyObject = image.as_ref();
        // SAFETY: a CGImage is a documented value for `contents`.
        unsafe { layer.setContents(Some(image)) };
        layer.setCornerRadius(6.0);
        layer.setMasksToBounds(true);
        // Else a white picture would have no edge on a white page.
        layer.setBorderWidth(1.0);
        let gray = NSColor::grayColor().colorWithAlphaComponent(0.5);
        layer.setBorderColor(Some(&gray.CGColor()));
        // Setting the layer first means the view shows it as is and never draws by itself.
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        view.setAccessibilityElement(true);
        view.setAccessibilityLabel(Some(&NSString::from_str("Pinned picture")));
        // SAFETY: the owner is the view itself and handles both events.
        let tracking = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::default(),
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveAlways
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&view),
                None,
            )
        };
        view.addTrackingArea(&tracking);

        let this = Weak::from(&*view);
        let close = PushButton::new(mtm, "Close", Some("xmark"), "Close  Esc", true, move || {
            if let Some(view) = this.load() {
                view.finish(Wish::Close);
            }
        });
        view.addSubview(&close);
        let _ = view.ivars().close.set(close);
        view.place_close();
        view.show_close(false);
        view
    }

    fn finish(&self, wish: Wish) {
        let state = self.ivars();
        (state.done)(state.number, wish);
    }

    fn show_close(&self, on: bool) {
        if let Some(close) = self.ivars().close.get() {
            // Screen readers still find it.
            close.setAlphaValue(if on { 1.0 } else { 0.0 });
        }
    }

    /// In the top left corner, where macOS has it too.
    fn place_close(&self) {
        const GAP: f64 = 6.0;
        if let Some(close) = self.ivars().close.get() {
            let top = self.bounds().size.height - close.frame().size.height - GAP;
            close.setFrameOrigin(NSPoint::new(GAP, top));
        }
    }

    /// Keeps the point under the pointer where it is.
    fn resize(&self, factor: f64, event: &NSEvent) {
        let Some(window) = self.window() else { return };
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let (at, size) = (event.locationInWindow(), self.bounds().size);
        let part = |at: f64, size: f64| (at / size.max(1.0)).clamp(0.0, 1.0);
        let at = (part(at.x, size.width), part(at.y, size.height));
        let natural = self.ivars().natural.get();
        self.set_frame(resized(window.frame(), natural, factor, at));
    }

    fn set_frame(&self, frame: NSRect) {
        if let Some(window) = self.window() {
            window.setFrame_display(frame, true);
            self.place_close();
        }
    }

    fn menu(&self) -> Retained<NSMenu> {
        let mtm = self.mtm();
        let menu = NSMenu::new(mtm);
        let entries: [Option<(&str, Sel, &str)>; 7] = [
            Some(("Edit", sel!(pinEdit:), "e")),
            Some(("Copy", sel!(pinCopy:), "c")),
            Some(("Save", sel!(pinSave:), "s")),
            None,
            Some(("Actual Size", sel!(pinActualSize:), "")),
            None,
            Some(("Close", sel!(pinClose:), "w")),
        ];
        for entry in entries {
            let Some((title, action, key)) = entry else {
                menu.addItem(&NSMenuItem::separatorItem(mtm));
                continue;
            };
            // SAFETY: the view has all of these methods, and they take the sender.
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(mtm),
                    &NSString::from_str(title),
                    Some(action),
                    &NSString::from_str(key),
                )
            };
            // SAFETY: as above. The menu is gone before the view is.
            unsafe { item.setTarget(Some(self)) };
            menu.addItem(&item);
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
    }

    #[test]
    fn a_pin_starts_in_the_middle_and_fits() {
        let screen = rect(100.0, 0.0, 1000.0, 800.0);
        assert_eq!(
            in_middle(screen, (400, 200), 2.0),
            rect(500.0, 350.0, 200.0, 100.0)
        );
        let large = in_middle(screen, (20_000, 200), 2.0);
        assert!((large.size.width - 700.0).abs() < 0.01 && (large.size.height - 7.0).abs() < 0.01);
    }

    #[test]
    fn resizing_keeps_the_shape_the_point_and_the_limits() {
        let start = rect(100.0, 100.0, 200.0, 100.0);
        let larger = resized(start, start.size, 2.0, (0.5, 0.0));
        assert_eq!(larger, rect(0.0, 100.0, 400.0, 200.0));
        let most = resized(start, start.size, 99.0, (0.0, 0.0));
        assert_eq!(most.size.width, 800.0);
        let least = resized(start, start.size, 0.001, (0.0, 0.0));
        assert_eq!((least.size.width, least.size.height), (96.0, 48.0));
        // Already below the limit: it does not jump.
        let small = rect(0.0, 0.0, 20.0, 10.0);
        assert_eq!(resized(small, small.size, 0.5, (0.0, 0.0)).size, small.size);
    }
}
