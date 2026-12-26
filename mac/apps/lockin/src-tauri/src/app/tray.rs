//! Menu-bar icon: title countdown, tooltip and menu.

use crate::state::AppState;
use crate::store::{self, format_countdown, mode_label};
use chrono::Utc;
use std::time::Instant;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Manager};
use super::*;

pub(crate) fn tray_icon() -> tauri::image::Image<'static> {
    tauri::image::Image::from_bytes(include_bytes!("../../icons/tray.png")).expect("tray icon").to_owned()
}

pub(crate) fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let state = app.state::<AppState>();
    let (lockin, presets, mode_timer, remaining) = {
        let s = state.store.lock().unwrap();
        let now = Utc::now();
        (
            s.data["lockinMode"].as_bool() == Some(true),
            store::presets(&s.data),
            s.data["modeSwitchTimer"].clone(),
            store::mode_timer_remaining(&s.data, now),
        )
    };
    state.rt.lock().unwrap().tray_menu_built = Some(Instant::now());
    let target = if lockin { "normal" } else { "lockin" };
    let visible = main_visible(app);

    let show = MenuItem::with_id(app, "toggle", if visible { "Hide lockin'" } else { "Show lockin'" }, true, None::<&str>)?;
    let status = MenuItem::with_id(app, "status", format!("Mode: {}", mode_label(if lockin { "lockin" } else { "normal" })), false, None::<&str>)?;
    let mut items: Vec<Box<dyn tauri::menu::IsMenuItem<tauri::Wry>>> = vec![
        Box::new(MenuItem::with_id(app, "switch_now", "No timer", true, None::<&str>)?),
        Box::new(PredefinedMenuItem::separator(app)?),
    ];
    for (label, secs) in &presets {
        items.push(Box::new(MenuItem::with_id(app, format!("switch_for:{secs}"), label, true, None::<&str>)?));
    }
    let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = items.iter().map(|b| b.as_ref()).collect();
    let switch = Submenu::with_items(app, format!("Switch to {}", mode_label(target)), true, &refs)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit lockin'", true, None::<&str>)?;

    let timed = mode_timer["active"].as_bool() == Some(true) && remaining > 0;
    if timed {
        let ends = MenuItem::with_id(
            app,
            "ends",
            format!("{} ends in {}", mode_label(mode_timer["targetMode"].as_str().unwrap_or("normal")), format_countdown(remaining)),
            false,
            None::<&str>,
        )?;
        let cancel = MenuItem::with_id(app, "cancel_timer", "Cancel timer", true, None::<&str>)?;
        Menu::with_items(app, &[&show, &sep1, &status, &switch, &ends, &cancel, &sep2, &quit])
    } else {
        Menu::with_items(app, &[&show, &sep1, &status, &switch, &sep2, &quit])
    }
}

pub fn create_tray(app: &AppHandle) -> tauri::Result<TrayIcon> {
    let menu = build_menu(app)?;
    TrayIconBuilder::with_id(TRAY)
        .icon(tray_icon())
        .icon_as_template(true)
        .tooltip("lockin'")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            let id = event.id().as_ref().to_string();
            let lockin = app.state::<AppState>().store.lock().unwrap().data["lockinMode"].as_bool() == Some(true);
            let target = if lockin { "normal" } else { "lockin" };
            match id.as_str() {
                "toggle" => {
                    if main_visible(app) {
                        close_main(app);
                    } else {
                        show_main(app);
                    }
                }
                "switch_now" => set_lockin_mode(app, target == "lockin"),
                "cancel_timer" => cancel_mode_timer(app),
                "quit" => quit_for_real(app),
                other => {
                    if let Some(secs) = other.strip_prefix("switch_for:").and_then(|s| s.parse::<f64>().ok()) {
                        start_mode_timer(app, target, secs);
                    }
                }
            }
        })
        .build(app)
}

pub fn refresh_tray(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY) else { return };
    if let Ok(menu) = build_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }
    update_tray_title(app);
}

pub(crate) fn update_tray_title(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY) else { return };
    let state = app.state::<AppState>();
    let (lockin, remaining, target) = {
        let s = state.store.lock().unwrap();
        (
            s.data["lockinMode"].as_bool() == Some(true),
            store::mode_timer_remaining(&s.data, Utc::now()),
            s.data["modeSwitchTimer"]["targetMode"].as_str().unwrap_or("normal").to_string(),
        )
    };
    let title = if remaining > 0 {
        Some(format!(" {}", format_countdown(remaining)))
    } else if lockin {
        Some(" Lock-in".to_string())
    } else {
        None
    };
    let _ = tray.set_title(title.as_deref());
    let tip = if remaining > 0 {
        format!("lockin' • {} for {}", mode_label(&target), format_countdown(remaining))
    } else if main_visible(app) {
        "lockin'".into()
    } else {
        "lockin' is running in the menu bar".into()
    };
    let _ = tray.set_tooltip(Some(tip));
}
