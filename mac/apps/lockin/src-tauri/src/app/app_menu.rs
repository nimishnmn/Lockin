//! The macOS app menu (top-left "lockin'" menu).
//!
//! Lockin lives in the menu bar, so nothing in this menu quits it:
//! * "Hide lockin'" (Cmd+H) and "Close to menu bar" (Cmd+Q) both call `close_main`
//!   (window hidden, Dock icon gone, tray icon stays).
//! * The only real quit is the tray icon's menu → Quit, which sets `QUITTING`
//!   before `app.exit(0)`; `RunEvent::ExitRequested` refuses every other exit.
//! Edit items stay so Cmd+C / Cmd+V / Cmd+A work in text fields.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::AppHandle;

/// Set only by the tray's Quit item.
pub static QUITTING: AtomicBool = AtomicBool::new(false);

pub fn quit_for_real(app: &AppHandle) {
    QUITTING.store(true, Ordering::SeqCst);
    app.exit(0);
}

pub fn quitting() -> bool {
    QUITTING.load(Ordering::SeqCst)
}

pub fn build_app_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let about = PredefinedMenuItem::about(app, Some("About lockin'"), None)?;
    let hide = MenuItem::with_id(app, "app_hide", "Hide lockin'", true, Some("CmdOrCtrl+H"))?;
    let to_bar = MenuItem::with_id(app, "app_to_menubar", "Close to menu bar", true, Some("CmdOrCtrl+Q"))?;
    let app_menu = Submenu::with_items(
        app,
        "lockin'",
        true,
        &[&about, &PredefinedMenuItem::separator(app)?, &hide, &PredefinedMenuItem::separator(app)?, &to_bar],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[&PredefinedMenuItem::minimize(app, None)?, &PredefinedMenuItem::fullscreen(app, None)?],
    )?;
    Menu::with_items(app, &[&app_menu, &edit, &window])
}

/// Menu events from this menu; returns true when handled.
pub fn on_app_menu(app: &AppHandle, id: &str) -> bool {
    match id {
        "app_hide" | "app_to_menubar" => {
            super::close_main(app);
            true
        }
        _ => false,
    }
}

/// macOS "terminate" (Cmd+Q from any menu, Dock → Quit, `osascript … quit`) skips
/// Tauri's ExitRequested, because tao's app delegate has no `applicationShouldTerminate:`.
/// Add one at launch: it answers Cancel and hides to the menu bar, unless the tray's
/// Quit set `QUITTING` (then Now).
#[cfg(target_os = "macos")]
pub fn install_terminate_guard(app: &AppHandle) {
    use objc2::runtime::{AnyClass, AnyObject, Sel};
    use std::sync::OnceLock;
    static HANDLE: OnceLock<AppHandle> = OnceLock::new();
    let _ = HANDLE.set(app.clone());

    extern "C-unwind" fn should_terminate(_this: *mut AnyObject, _cmd: Sel, _sender: *mut AnyObject) -> usize {
        if quitting() {
            return 1; // NSTerminateNow
        }
        if let Some(h) = HANDLE.get() {
            super::close_main(h);
        }
        0 // NSTerminateCancel
    }

    unsafe {
        let ns_app: *mut AnyObject = objc2::msg_send![objc2::class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = objc2::msg_send![ns_app, delegate];
        if delegate.is_null() {
            eprintln!("[quit] no app delegate; Cmd+Q guard not installed");
            return;
        }
        let cls = objc2::ffi::object_getClass(delegate) as *mut AnyClass;
        let imp: objc2::runtime::Imp = std::mem::transmute(
            should_terminate as extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize,
        );
        let ok = objc2::ffi::class_addMethod(cls, objc2::sel!(applicationShouldTerminate:), imp, c"Q@:@".as_ptr());
        if !ok.as_bool() {
            eprintln!("[quit] applicationShouldTerminate: already defined; guard not added");
        }
    }
}
