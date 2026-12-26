//! Background loops: the lock-in / mode timers and the debounced saver.

use crate::state::AppState;
use crate::store::{self};
use chrono::Utc;
use serde_json::json;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use super::*;

/// 1 s ticks only while a mode timer or the lock-in timer runs; otherwise
/// the task sleeps until something starts one (no idle wake-ups).
pub fn spawn_timers(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        loop {
            let (mode_active, timer_running) = {
                let s = state.store.lock().unwrap();
                (
                    s.data["modeSwitchTimer"]["active"].as_bool() == Some(true),
                    s.data["lockIn"]["timer"]["isRunning"].as_bool() == Some(true),
                )
            };
            if !mode_active && !timer_running {
                update_tray_title(&app);
                state.wake_timers.notified().await;
                continue;
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                _ = state.wake_timers.notified() => { continue; }
            }
            let now = Utc::now();
            if mode_active {
                let remaining = store::mode_timer_remaining(&state.store.lock().unwrap().data, now);
                if remaining <= 0 {
                    finish_mode_timer(&app);
                } else {
                    update_tray_title(&app);
                    let rebuild = state.rt.lock().unwrap().tray_menu_built.map_or(true, |t| t.elapsed() > Duration::from_secs(15));
                    if rebuild {
                        refresh_tray(&app);
                    }
                }
            }
            if timer_running {
                let finished = {
                    let mut s = state.store.lock().unwrap();
                    store::refresh_timer(&mut s.data, now)
                };
                if finished {
                    timer_finished(&app);
                }
            }
        }
    });
}

pub(crate) fn timer_finished(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.mark_dirty(true);
    let alive = app.get_webview_window(MAIN).is_some();
    if alive {
        let lock_in = state.store.lock().unwrap().data["lockIn"].clone();
        let _ = app.emit("lk-patch", json!({"lockIn": lock_in}));
    }
    if !main_visible(app) {
        // The webview rings the bell when it is on screen; from the menu bar, notify and open.
        crate::services::notify::show("Lock-in timer finished", "Time's up. Nice work.");
        if alive {
            let _ = app.emit("lk-navigate", json!({"view": "lockin"}));
        } else {
            state.rt.lock().unwrap().pending_nav = Some("lockin".into());
        }
        show_main(app);
    }
}

/// Writes the document when a save is due (debounced user edits / autosave).
pub fn spawn_saver(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        loop {
            let due = state.rt.lock().unwrap().save_due;
            match due {
                None => state.wake_saver.notified().await,
                Some(due) => {
                    let wait = due.saturating_duration_since(Instant::now());
                    tokio::select! {
                        _ = tokio::time::sleep(wait) => {
                            let still_due = state.rt.lock().unwrap().save_due.map_or(false, |d| d <= Instant::now());
                            if still_due {
                                if let Err(e) = state.save_now() {
                                    eprintln!("[store] save failed: {e}");
                                }
                            }
                        }
                        _ = state.wake_saver.notified() => {}
                    }
                }
            }
        }
    });
}
