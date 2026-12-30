//! Moves the window in front, which belongs to another program. macOS allows that only with the
//! Accessibility permission. Nothing else in boomrust uses it.

use std::{ffi::c_void, ptr::NonNull};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSScreen, NSWorkspace};
use objc2_application_services::{
    AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElement, AXValue, AXValueType,
    kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{
    CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint, CGSize,
};
use objc2_foundation::NSRect;

use super::permission::Permission;
use crate::core::{selection::PointRect, snap::Window};

pub type Id = CFRetained<AXUIElement>;

/// In seconds. A program that hangs must not hold up boomrust for longer.
const PATIENCE: f32 = 0.5;

/// Why this can't work here.
pub fn problem() -> Option<&'static str> {
    None
}

/// Whether the user has to allow it at all.
pub const fn needs_permission() -> bool {
    true
}

pub fn permission() -> Permission {
    // SAFETY: no arguments. macOS keeps the answer up to date while boomrust runs.
    if unsafe { AXIsProcessTrusted() } {
        Permission::Granted
    } else {
        Permission::Missing
    }
}

/// Lets macOS ask the user. Its question has a button that opens the right settings page.
pub fn ask() {
    // SAFETY: a constant of macOS, and a dictionary with the kinds that it wants.
    unsafe {
        let options =
            CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()));
    }
}

pub struct Front {
    pub window: Window<Id>,
    /// The free part of each display, with the origin at the top left of the first one.
    pub areas: Vec<PointRect>,
}

fn failed(error: AXError) -> String {
    match error {
        AXError::CannotComplete => "This program does not answer now",
        AXError::APIDisabled => "macOS does not allow it",
        _ => "This window can't be moved",
    }
    .into()
}

/// `None` if the element does not have it.
fn read(element: &AXUIElement, name: &'static str) -> Result<Option<CFRetained<CFType>>, String> {
    let mut value: *const CFType = std::ptr::null();
    // SAFETY: macOS writes one pointer, which then belongs to this function.
    let (error, value) = unsafe {
        let error = element
            .copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut value));
        let value = NonNull::new(value.cast_mut()).map(|value| CFRetained::from_raw(value));
        (error, value)
    };
    match error {
        AXError::Success => Ok(value),
        AXError::NoValue | AXError::AttributeUnsupported => Ok(None),
        error => Err(failed(error)),
    }
}

fn is_true(element: &AXUIElement, name: &'static str) -> bool {
    let value = read(element, name).ok().flatten();
    value.is_some_and(|value| {
        value
            .downcast_ref::<CFBoolean>()
            .is_some_and(CFBoolean::as_bool)
    })
}

fn can_set(element: &AXUIElement, name: &'static str) -> bool {
    let mut can = 0;
    // SAFETY: macOS writes one byte.
    let error = unsafe {
        element.is_attribute_settable(&CFString::from_static_str(name), NonNull::from(&mut can))
    };
    error == AXError::Success && can != 0
}

/// A value that macOS wraps, such as a point.
fn read_wrapped<T: Default>(
    element: &AXUIElement,
    name: &'static str,
    kind: AXValueType,
) -> Result<T, String> {
    let mut wrapped = T::default();
    let value = read(element, name)?;
    let value = value
        .as_ref()
        .and_then(|value| value.downcast_ref::<AXValue>());
    // SAFETY: macOS checks the kind, and callers name the one that belongs to `T`.
    let is_read = value.is_some_and(|value| unsafe {
        value.value(kind, NonNull::from(&mut wrapped).cast::<c_void>())
    });
    is_read
        .then_some(wrapped)
        .ok_or_else(|| failed(AXError::Failure))
}

fn frame(window: &AXUIElement) -> Result<PointRect, String> {
    let at: CGPoint = read_wrapped(window, "AXPosition", AXValueType::CGPoint)?;
    let size: CGSize = read_wrapped(window, "AXSize", AXValueType::CGSize)?;
    Ok(PointRect {
        x: at.x,
        y: at.y,
        width: size.width,
        height: size.height,
    })
}

fn set<T>(
    window: &AXUIElement,
    name: &'static str,
    kind: AXValueType,
    mut value: T,
) -> Result<(), String> {
    // SAFETY: callers name the kind that belongs to `T`, and macOS copies the value.
    let error = unsafe {
        let value = AXValue::new(kind, NonNull::from(&mut value).cast())
            .ok_or_else(|| failed(AXError::Failure))?;
        window.set_attribute_value(&CFString::from_static_str(name), &value)
    };
    match error {
        AXError::Success => Ok(()),
        error => Err(failed(error)),
    }
}

/// AppKit counts from the bottom of the first display, and this interface from its top.
fn from_top(area: NSRect, first: NSRect) -> PointRect {
    PointRect {
        x: area.origin.x,
        y: first.size.height - area.origin.y - area.size.height,
        width: area.size.width,
        height: area.size.height,
    }
}

pub fn find() -> Result<Front, String> {
    const NONE: &str = "There is no window in front";
    let mtm = MainThreadMarker::new().ok_or(NONE)?;
    let program = NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .ok_or(NONE)?;
    // SAFETY: any number is allowed here, and a wrong one only leads to errors later.
    let program = unsafe {
        let program = AXUIElement::new_application(program.processIdentifier());
        program.set_messaging_timeout(PATIENCE);
        program
    };
    let window = read(&program, "AXFocusedWindow")?.ok_or(NONE)?;
    let window = window.downcast::<AXUIElement>().map_err(|_| NONE)?;
    // SAFETY: a valid element.
    unsafe { window.set_messaging_timeout(PATIENCE) };
    // The desktop of the Finder is no window.
    let role = read(&window, "AXRole")?;
    let role = role
        .as_ref()
        .and_then(|role| role.downcast_ref::<CFString>());
    if role.is_none_or(|role| role.to_string() != "AXWindow") {
        return Err(NONE.into());
    }
    if is_true(&window, "AXFullScreen") {
        return Err("A full-screen window stays where it is".into());
    }
    if !can_set(&window, "AXPosition") {
        return Err(failed(AXError::Failure));
    }
    let screens = NSScreen::screens(mtm);
    let first = screens.firstObject().ok_or(NONE)?.frame();
    let areas = screens
        .iter()
        .map(|screen| from_top(screen.visibleFrame(), first))
        .collect();
    Ok(Front {
        window: Window {
            frame: frame(&window)?,
            is_sizable: can_set(&window, "AXSize"),
            is_maximized: false,
            id: window,
        },
        areas,
    })
}

impl Front {
    /// Returns where the window really is after that.
    pub fn put(&self, target: PointRect) -> Result<PointRect, String> {
        let window = &self.window.id;
        let size = || {
            let size = CGSize::new(target.width, target.height);
            set(window, "AXSize", AXValueType::CGSize, size)
        };
        // Smaller first, or macOS keeps it on the display where it does not fit any more. Again
        // after that, because the display from before may have been too small for it.
        if self.window.is_sizable {
            size()?;
        }
        let at = CGPoint::new(target.x, target.y);
        set(window, "AXPosition", AXValueType::CGPoint, at)?;
        if self.window.is_sizable {
            size()?;
        }
        frame(window)
    }

    /// macOS has no such state.
    pub fn maximize(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_are_counted_from_the_top() {
        let rect =
            |x, y, width, height| NSRect::new(CGPoint::new(x, y), CGSize::new(width, height));
        let first = rect(0.0, 0.0, 1000.0, 800.0);
        let free = from_top(rect(0.0, 60.0, 1000.0, 715.0), first);
        assert_eq!((free.x, free.y, free.height), (0.0, 25.0, 715.0));
        let above = from_top(rect(-200.0, 800.0, 500.0, 400.0), first);
        assert_eq!((above.x, above.y), (-200.0, -400.0));
    }
}
