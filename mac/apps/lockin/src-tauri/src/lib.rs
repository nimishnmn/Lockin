//! Lockin: the original lockin' interface on a Tauri shell.
//!
//! Rust owns the document, persistence, tracking, timers, the menu bar and
//! the window. The webview runs the original React UI plus a bridge
//! (`ui/js/bridge.js`) that keeps the old `window.lockin` API.
//!
//! Layout:
//! * `commands/` – everything the webview can `invoke`, one file per area;
//! * `app/`      – native behaviour: window, modes, timers, menu bar;
//! * `services/` – UI-independent work: tracking, files, backups, yt-dlp;
//! * `state.rs`  – the shared `AppState`.

mod app;
mod commands;
mod services;
mod state;

pub use lockin_data::store;

use commands::{allow_assets, apply_launch_at_login};
use serde_json::json;
use state::{AppState, Runtime};
use std::sync::Mutex;
use std::time::Instant;
use store::Store;
use tauri::{Emitter, Manager, RunEvent, WindowEvent};

pub(crate) type R<T> = Result<T, String>;

/// When the main window was last destroyed (to tell "last window closed" from Quit).
static WINDOW_CLOSED_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Release builds abort on panic and strip symbols, so a crash leaves no clue.
/// Write the message and place to `~/Library/Logs/com.epicn.lockin/panic.log` first.
fn install_panic_log() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(home) = std::env::var_os("HOME") {
            let dir = std::path::Path::new(&home).join("Library/Logs/com.epicn.lockin");
            let _ = std::fs::create_dir_all(&dir);
            let thread = std::thread::current().name().unwrap_or("?").to_string();
            let bt = std::backtrace::Backtrace::force_capture();
            let line = format!("{} [{}] {}\n{}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), thread, info, bt);
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("panic.log")) {
                let _ = f.write_all(line.as_bytes());
            }
        }
        prev(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_log();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| app::show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .invoke_handler(tauri::generate_handler![
            // document
            commands::document::lk_boot,
            commands::document::lk_commit,
            commands::document::lk_replace,
            commands::document::lk_purge_goal_usage,
            commands::document::lk_save_now,
            commands::document::lk_take_pending,
            // modes
            commands::modes::lk_set_mode,
            commands::modes::lk_start_mode_timer,
            commands::modes::lk_cancel_mode_timer,
            // window / system
            commands::window::lk_log,
            commands::window::lk_block_fullscreen,
            commands::window::lk_fill_screen,
            commands::window::lk_set_zoom,
            commands::window::lk_snooze_block,
            commands::window::lk_window_action,
            commands::window::lk_reveal,
            commands::window::lk_app_menu,
            commands::window::lk_open_external,
            commands::window::lk_documents_path,
            // assets
            commands::assets::lk_write_data_url,
            commands::assets::lk_remove_asset,
            commands::assets::lk_import_file,
            commands::assets::lk_square_image,
            commands::assets::lk_read_image,
            commands::assets::lk_import_wallpaper,
            // media
            commands::media::lk_youtube_status,
            commands::media::lk_youtube_audio,
            commands::media::lk_merge_av,
            commands::media::lk_media_base,
            commands::media::lk_youtube_cancel,
            commands::media::lk_fetch_cover,
            // native music output
            commands::audio::lk_audio,
            commands::audio::lk_audio_pos,
            commands::media::lk_ytdlp_check,
            commands::media::lk_ytdlp_update,
            // storage, backups, presets
            commands::storage::lk_set_storage_dir,
            commands::storage::lk_refresh_storage,
            commands::storage::lk_write_backup,
            commands::storage::lk_read_backup,
            commands::storage::lk_write_preset,
            commands::storage::lk_read_preset,
            commands::storage::lk_backup_default_dir,
            commands::storage::lk_auto_backup,
            commands::storage::lk_backup_list,
            commands::storage::lk_reveal_path,
        ])
        .menu(|app| app::build_app_menu(app))
        .on_menu_event(|app, event| {
            if app::on_app_menu(app, event.id().as_ref()) {
                return;
            }
            if let Some(status) = event.id().as_ref().strip_prefix("rule:") {
                if let Some((goal, name)) = commands::window::APP_MENU.lock().unwrap().take() {
                    let _ = app.emit("lk-app-rule", json!({"goalId": goal, "appName": name, "status": status}));
                }
            }
        })
        .on_window_event(|w, event| {
            if w.label() != app::MAIN {
                return;
            }
            match event {
                // File drops (wallpaper zone): forward with CSS-pixel positions.
                WindowEvent::DragDrop(dd) => {
                    let scale = w.scale_factor().unwrap_or(1.0);
                    let pos = |p: &tauri::PhysicalPosition<f64>| json!({"x": p.x / scale, "y": p.y / scale});
                    let payload = match dd {
                        tauri::DragDropEvent::Enter { paths, position } => json!({"type": "enter", "paths": paths, "position": pos(position)}),
                        tauri::DragDropEvent::Over { position } => json!({"type": "over", "position": pos(position)}),
                        tauri::DragDropEvent::Drop { paths, position } => json!({"type": "drop", "paths": paths, "position": pos(position)}),
                        _ => json!({"type": "leave"}),
                    };
                    let _ = w.app_handle().emit("lk-drag", payload);
                }
                // macOS can put the traffic lights back after resizing / full screen: keep them hidden.
                WindowEvent::Resized(_) | WindowEvent::Focused(true) => {
                    if let Some(ww) = w.app_handle().get_webview_window(app::MAIN) {
                        app::set_window_buttons_hidden(&ww, true);
                    }
                }
                // Red close button: hide to the menu bar instead of destroying.
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    app::close_main(w.app_handle());
                }
                WindowEvent::Destroyed => {
                    *WINDOW_CLOSED_AT.lock().unwrap() = Some(Instant::now());
                    app::on_main_destroyed(w.app_handle());
                }
                _ => {}
            }
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let app_support = app.path().data_dir()?;
            let documents = app.path().document_dir()?;
            let store = Store::load(&app_support, &documents);
            allow_assets(&handle, &store.storage_dir);
            let first_ax_prompt = store.config["axPrompted"].as_bool() != Some(true);
            app.manage(AppState {
                store: Mutex::new(store),
                rt: Mutex::new(Runtime::default()),
                wake_tracker: Default::default(),
                wake_timers: Default::default(),
                wake_saver: Default::default(),
            });
            // songs stream from a local server, not asset:// (services/media_server.rs)
            {
                let h = handle.clone();
                services::media_server::start(std::sync::Arc::new(move || {
                    h.try_state::<AppState>().map(|s| s.store.lock().unwrap().storage_dir.clone())
                }));
            }
            let state = app.state::<AppState>();
            let _ = state.save_now();
            if first_ax_prompt && !lockin_core::accessibility_trusted(false) {
                let _ = lockin_core::accessibility_trusted(true);
                let mut s = state.store.lock().unwrap();
                s.config["axPrompted"] = json!(true);
                s.save_config();
            }
            apply_launch_at_login(&handle, &state);
            app::create_tray(&handle)?;
            #[cfg(target_os = "macos")]
            app::install_terminate_guard(&handle);
            if std::env::args().any(|a| a == "--minimized") {
                let _ = handle.set_activation_policy(tauri::ActivationPolicy::Accessory);
            } else {
                app::show_main(&handle);
            }
            services::tracker::spawn(handle.clone());
            app::spawn_timers(handle.clone());
            app::spawn_saver(handle);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building lockin");

    app.run(|app, event| match event {
        // Only the tray menu's Quit really quits (app::QUITTING). Cmd+Q, Hide, closing the
        // last window or anything else that asks to exit sends Lockin to the menu bar.
        RunEvent::ExitRequested { api, .. } => {
            if !app::quitting() {
                api.prevent_exit();
                app::close_main(app);
            }
        }
        RunEvent::Exit => {
            if let Some(state) = app.try_state::<AppState>() {
                let _ = state.save_now();
            }
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => app::show_main(app),
        _ => {}
    });
}
