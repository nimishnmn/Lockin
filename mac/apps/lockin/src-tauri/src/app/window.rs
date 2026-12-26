//! The main window: show / hide to the menu bar, refocus on a lock-in
//! violation and the full-screen block screen.
//!
//! Close, Cmd+W, Cmd+H and Cmd+Q send Lockin to the menu bar: music stops and,
//! a moment later, the webview is destroyed, so its WebKit processes (~400 MB)
//! go away. Blocking, tracking and timers live in Rust and keep running.
//! Showing the window again builds a fresh webview (`show_main`).

use crate::state::AppState;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tauri::{ActivationPolicy, AppHandle, Emitter, LogicalPosition, Manager, TitleBarStyle, WebviewUrl, WebviewWindowBuilder};
use super::*;

pub const MAIN: &str = "main";
pub const TRAY: &str = "lockin-tray";

pub fn show_main(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        let h = app.clone();
        let _ = app.run_on_main_thread(move || show_main(&h));
        return;
    };
    let _ = app.set_activation_policy(ActivationPolicy::Regular);
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        let _ = app.emit("lk-window", json!({"visible": true}));
        refresh_tray(app);
        return;
    }
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title("lockin'")
        .inner_size(1440.0, 920.0)
        .min_inner_size(1100.0, 720.0)
        .title_bar_style(TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(LogicalPosition::new(20.0, 25.0)) // centred in the 64 px top rail
        .background_color(tauri::window::Color(11, 11, 13, 255))
        .visible(true)
        .focused(true);
    // Allow the muted live wallpaper and focus music to start without a click.
    #[cfg(target_os = "macos")]
    let builder = {
        use objc2_web_kit::{WKAudiovisualMediaTypes, WKWebViewConfiguration};
        let config = unsafe { WKWebViewConfiguration::new(mtm) };
        unsafe { config.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::None) };
        builder.with_webview_configuration(config)
    };
    match builder.build() {
        Ok(w) => {
            let _ = w.set_focus();
            // No traffic lights: Lockin has its own window controls (Cmd+W, Cmd+H and Cmd+Q hide to the menu bar; only the tray menu quits).
            set_window_buttons_hidden(&w, true);
        }
        Err(e) => eprintln!("[window] could not create main window: {e}"),
    }
    refresh_tray(app);
}

/// The red close button, Hide and Cmd+Q put Lockin in the menu bar: the window
/// hides at once, the Dock icon goes away, music stops, and after 1.5 s (if it is
/// still hidden) the webview is destroyed to free its memory. The delay lets
/// replies already on their way to the page land first (destroying mid-reply
/// used to abort the app).
pub fn close_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.set_always_on_top(false);
        let _ = w.hide();
    }
    let _ = app.set_activation_policy(ActivationPolicy::Accessory);
    let _ = app.emit("lk-window", json!({"visible": false}));
    crate::services::audio::send(crate::services::audio::Cmd::StopAll);
    refresh_tray(app);
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let h2 = h.clone();
        let _ = h.run_on_main_thread(move || {
            if let Some(w) = h2.get_webview_window(MAIN) {
                if !w.is_visible().unwrap_or(true) {
                    if let Some(st) = h2.try_state::<AppState>() {
                        let _ = st.save_now();
                    }
                    let _ = w.destroy();
                }
            }
        });
    });
}

/// Is the main window on screen (it can exist while hidden in the menu bar)?
pub fn main_visible(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN).map_or(false, |w| w.is_visible().unwrap_or(false))
}

pub fn on_main_destroyed(app: &AppHandle) {
    let _ = app.set_activation_policy(ActivationPolicy::Accessory);
    refresh_tray(app);
}

/// `enforceLockinFocus`: pull Lockin above everything for a moment.
pub fn enforce_focus(app: &AppHandle, alert: Option<Value>) {
    let state = app.state::<AppState>();
    let existed = app.get_webview_window(MAIN).is_some();
    {
        let mut rt = state.rt.lock().unwrap();
        if let Some(a) = &alert {
            if !existed {
                rt.pending_alert = Some(a.clone());
            }
        }
        if rt.last_refocus.map_or(false, |t| t.elapsed() < Duration::from_millis(1200)) {
            drop(rt);
            if existed {
                if let Some(a) = alert {
                    let _ = app.emit("lk-alert", a);
                }
            }
            return;
        }
        rt.last_refocus = Some(Instant::now());
    }
    show_main(app);
    if existed {
        if let Some(a) = alert {
            let _ = app.emit("lk-alert", a);
        }
    }
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last = 0u64;
        for delay in [0u64, 120, 280, 560, 960] {
            tokio::time::sleep(Duration::from_millis(delay - last)).await;
            last = delay;
            let h2 = h.clone();
            let _ = h.run_on_main_thread(move || {
                if let Some(w) = h2.get_webview_window(MAIN) {
                    let _ = w.set_visible_on_all_workspaces(true);
                    let _ = w.set_always_on_top(true);
                    let _ = w.unminimize();
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            });
        }
        tokio::time::sleep(Duration::from_millis(1500 - 960)).await;
        let h2 = h.clone();
        let _ = h.run_on_main_thread(move || {
            if let Some(w) = h2.get_webview_window(MAIN) {
                let _ = w.set_always_on_top(false);
                let _ = w.set_visible_on_all_workspaces(false);
            }
        });
    });
}

/// Shift+F "fill screen": the window covers the whole screen it is on (no
/// rounded window corners, menu bar and Dock hidden) and the close /
/// minimise / zoom buttons are hidden. Not macOS full screen: no new Space,
/// no animation, and the block screen can still go on top of it.
static FILL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn fill_screen(_app: &AppHandle) -> bool {
    FILL.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_fill_screen(app: &AppHandle, on: bool) {
    FILL.store(on, std::sync::atomic::Ordering::Relaxed);
    let Some(w) = app.get_webview_window(MAIN) else { return };
    let _ = w.unminimize();
    let _ = w.set_simple_fullscreen(on);
    set_window_buttons_hidden(&w, true);
    let _ = on;
}

/// Hide or show the three traffic-light buttons (main thread only).
pub fn set_window_buttons_hidden(w: &tauri::WebviewWindow, hidden: bool) {
    let Ok(ptr) = w.ns_window() else { return };
    let ptr = ptr as usize;
    let _ = w.run_on_main_thread(move || unsafe {
        use objc2::runtime::AnyObject;
        let ns = ptr as *mut AnyObject;
        if ns.is_null() {
            return;
        }
        for kind in 0usize..3 {
            // NSWindowButton: 0 close, 1 minimise, 2 zoom
            let b: *mut AnyObject = objc2::msg_send![ns, standardWindowButton: kind];
            if !b.is_null() {
                let _: () = objc2::msg_send![b, setHidden: hidden];
            }
        }
    });
}

/// Lock-in block screen (like Lockin Lite): the window covers the whole screen,
/// stays above every app and every Space until the user dismisses it.
pub fn set_block_fullscreen(app: &AppHandle, on: bool) {
    let Some(w) = app.get_webview_window(MAIN) else { return };
    if on {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_visible_on_all_workspaces(true);
        let _ = w.set_always_on_top(true);
        let _ = w.set_simple_fullscreen(true);
        let _ = w.set_focus();
    } else {
        // Back to fill-screen if Shift+F had it on, else a normal window.
        let keep = FILL.load(std::sync::atomic::Ordering::Relaxed);
        if !keep {
            let _ = w.set_simple_fullscreen(false);
        }
        let _ = w.set_always_on_top(false);
        let _ = w.set_visible_on_all_workspaces(false);
        set_window_buttons_hidden(&w, keep);
    }
}
