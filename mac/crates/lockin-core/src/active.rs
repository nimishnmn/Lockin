//! Front-most application + focused window title on macOS.

/// The app the user is looking at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveApp {
    /// Localized app name, e.g. "Brave Browser".
    pub name: String,
    /// Bundle identifier, e.g. "com.brave.Browser" (may be empty).
    pub bundle_id: String,
    /// Process id of the app.
    pub pid: i32,
    /// Title of the focused window (empty when Accessibility access is not
    /// granted or the app has no titled window).
    pub title: String,
}

#[cfg(target_os = "macos")]
mod imp {
    use super::ActiveApp;
    use core_foundation::base::{CFRelease, CFTypeRef, TCFType};
    use core_foundation::boolean::CFBoolean;
    use core_foundation::dictionary::CFDictionary;
    use core_foundation::string::{CFString, CFStringRef};
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
    use std::ffi::c_void;

    type AXUIElementRef = *const c_void;
    const AX_SUCCESS: i32 = 0;

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> i32;
        fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, timeout: f32) -> i32;
        fn AXIsProcessTrusted() -> bool;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
        fn CFGetTypeID(cf: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
    }

    /// Copy an AX attribute; caller owns the returned ref (must CFRelease).
    unsafe fn copy_attr(element: AXUIElementRef, name: &str) -> Option<CFTypeRef> {
        let key = CFString::new(name);
        let mut value: CFTypeRef = std::ptr::null();
        let err = AXUIElementCopyAttributeValue(element, key.as_concrete_TypeRef(), &mut value);
        if err == AX_SUCCESS && !value.is_null() {
            Some(value)
        } else {
            None
        }
    }

    unsafe fn cf_to_string(value: CFTypeRef) -> Option<String> {
        if CFGetTypeID(value) != CFStringGetTypeID() {
            return None;
        }
        let s = CFString::wrap_under_get_rule(value as CFStringRef);
        Some(s.to_string())
    }

    /// Focused window title of `pid`, via the Accessibility API.
    fn window_title(pid: i32) -> String {
        if pid <= 0 || !unsafe { AXIsProcessTrusted() } {
            return String::new();
        }
        unsafe {
            let app = AXUIElementCreateApplication(pid);
            if app.is_null() {
                return String::new();
            }
            // Never let a hung app stall the tracker.
            AXUIElementSetMessagingTimeout(app, 0.25);
            let mut title = String::new();
            let window = copy_attr(app, "AXFocusedWindow").or_else(|| copy_attr(app, "AXMainWindow"));
            if let Some(win) = window {
                if let Some(t) = copy_attr(win as AXUIElementRef, "AXTitle") {
                    title = cf_to_string(t).unwrap_or_default();
                    CFRelease(t);
                }
                CFRelease(win);
            }
            CFRelease(app as CFTypeRef);
            title.trim().to_string()
        }
    }

    pub fn frontmost() -> Option<ActiveApp> {
        autoreleasepool(|_| {
            let workspace = NSWorkspace::sharedWorkspace();
            let app = workspace.frontmostApplication()?;
            let name = app
                .localizedName()
                .map(|s| s.to_string())
                .unwrap_or_default();
            let bundle_id = app
                .bundleIdentifier()
                .map(|s| s.to_string())
                .unwrap_or_default();
            let pid = app.processIdentifier();
            let name = if name.trim().is_empty() { "Unknown App".to_string() } else { name };
            Some(ActiveApp {
                title: window_title(pid),
                name,
                bundle_id,
                pid,
            })
        })
    }

    pub fn accessibility_trusted(prompt: bool) -> bool {
        unsafe {
            if !prompt {
                return AXIsProcessTrusted();
            }
            let key = CFString::from_static_string("AXTrustedCheckOptionPrompt");
            let dict = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), CFBoolean::true_value().as_CFType())]);
            AXIsProcessTrustedWithOptions(dict.as_concrete_TypeRef() as *const c_void)
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::ActiveApp;
    pub fn frontmost() -> Option<ActiveApp> {
        None
    }
    pub fn accessibility_trusted(_prompt: bool) -> bool {
        false
    }
}

/// The app currently in front, with its focused window title.
pub fn frontmost() -> Option<ActiveApp> {
    imp::frontmost()
}

/// Whether this process may read window titles (Accessibility access).
/// With `prompt = true`, macOS shows its "allow in Privacy & Security" dialog
/// when access is missing.
pub fn accessibility_trusted(prompt: bool) -> bool {
    imp::accessibility_trusted(prompt)
}

#[cfg(test)]
mod tests {
    #[test]
    fn samples_frontmost_quickly() {
        let start = std::time::Instant::now();
        let mut last = None;
        for _ in 0..50 {
            last = super::frontmost();
        }
        let per = start.elapsed() / 50;
        eprintln!("frontmost = {:?}, {:?} per sample", last, per);
        assert!(last.is_some());
    }
}
