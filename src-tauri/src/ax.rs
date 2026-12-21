//! Reading other apps through macOS Accessibility (the person allows it once
//! in System Settings → Privacy & Security → Accessibility). Small helpers
//! used to follow the call app's mute button and who it shows in the call.

use std::ptr::NonNull;

use objc2_app_kit::NSRunningApplication;
use objc2_application_services::{AXError, AXIsProcessTrustedWithOptions, AXUIElement, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_foundation::NSString;

pub type Element = CFRetained<AXUIElement>;

pub fn trusted(prompt: bool) -> bool {
    if !prompt {
        // SAFETY: plain query with no options.
        return unsafe { AXIsProcessTrustedWithOptions(None) };
    }
    // SAFETY: the documented option key with a CFBoolean value.
    unsafe {
        let key: &CFString = kAXTrustedCheckOptionPrompt;
        let value: &CFType = CFBoolean::new(true);
        let options = CFDictionary::<CFString, CFType>::from_slices(&[key], &[value]);
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()))
    }
}

/// The first running app with one of these bundle ids.
pub fn running(ids: &[&str]) -> Option<libc::pid_t> {
    for id in ids {
        let list = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(id));
        if let Some(app) = list.iter().find(|a| !a.isTerminated()) {
            return Some(app.processIdentifier());
        }
    }
    None
}

/// The app's root element, with a short timeout so a busy app can't stall us.
pub fn app(pid: libc::pid_t, wake_electron: bool) -> Element {
    // SAFETY: creating an element for a running process id.
    let app = unsafe { AXUIElement::new_application(pid) };
    unsafe {
        let _ = app.set_messaging_timeout(0.25);
        if wake_electron {
            // Electron apps (Teams, Slack, Discord…) only expose their window
            // contents when asked; harmless for other apps.
            let _ = app.set_attribute_value(&CFString::from_str("AXManualAccessibility"), CFBoolean::new(true));
        }
    }
    app
}

pub fn attr(el: &AXUIElement, name: &str) -> Option<CFRetained<CFType>> {
    let name = CFString::from_str(name);
    let mut out: *const CFType = std::ptr::null();
    // SAFETY: AXUIElementCopyAttributeValue writes a +1 CFType on success.
    let err = unsafe { el.copy_attribute_value(&name, NonNull::from(&mut out)) };
    if err != AXError::Success {
        return None;
    }
    NonNull::new(out as *mut CFType).map(|p| unsafe { CFRetained::from_raw(p) })
}

pub fn text(el: &AXUIElement, name: &str) -> Option<String> {
    attr(el, name)?.downcast::<CFString>().ok().map(|s| s.to_string()).filter(|s| !s.trim().is_empty())
}

pub fn number(el: &AXUIElement, name: &str) -> Option<i64> {
    attr(el, name)?.downcast::<CFNumber>().ok()?.as_i64()
}

fn elements(el: &AXUIElement, name: &str) -> Vec<Element> {
    let Some(v) = attr(el, name) else { return Vec::new() };
    let Ok(arr) = v.downcast::<CFArray>() else { return Vec::new() };
    // SAFETY: these attributes are documented as arrays of AXUIElements.
    let arr: &CFArray<AXUIElement> = unsafe { arr.cast_unchecked() };
    arr.iter().collect()
}

pub fn children(el: &AXUIElement) -> Vec<Element> {
    elements(el, "AXChildren")
}

/// The app's windows (not its menu bar).
pub fn windows(app: &AXUIElement) -> Vec<Element> {
    elements(app, "AXWindows")
}

/// The words an element shows a screen reader: title, description, help.
pub fn labels(el: &AXUIElement) -> Vec<String> {
    ["AXTitle", "AXDescription", "AXHelp"].iter().filter_map(|a| text(el, a)).collect()
}
