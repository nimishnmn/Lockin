//! Normal / Lock-in mode switching and the delayed switch timer.

use crate::state::AppState;
use crate::store::{self, mode_label};
use chrono::Utc;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use super::*;

pub(crate) fn emit_mode(app: &AppHandle) {
    if app.get_webview_window(MAIN).is_some() {
        let s = app.state::<AppState>();
        let st = s.store.lock().unwrap();
        let _ = app.emit("lk-patch", json!({"lockinMode": st.data["lockinMode"], "modeSwitchTimer": st.data["modeSwitchTimer"]}));
    }
}

pub(crate) fn after_mode_change(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.mark_dirty(true);
    state.wake_tracker.notify_one();
    state.wake_timers.notify_one();
    emit_mode(app);
    refresh_tray(app);
}

pub fn set_lockin_mode(app: &AppHandle, enabled: bool) {
    let state = app.state::<AppState>();
    {
        let mut s = state.store.lock().unwrap();
        s.data["modeSwitchTimer"] = store::default_mode_timer();
        s.data["lockinMode"] = json!(enabled);
    }
    if enabled {
        state.rt.lock().unwrap().last_alert_key.clear();
    }
    after_mode_change(app);
}

pub fn start_mode_timer(app: &AppHandle, target: &str, seconds: f64) {
    let target = if target == "lockin" { "lockin" } else { "normal" };
    let secs = seconds.ceil().max(1.0) as i64;
    let now = Utc::now();
    let state = app.state::<AppState>();
    {
        let mut s = state.store.lock().unwrap();
        s.data["lockinMode"] = json!(target == "lockin");
        s.data["modeSwitchTimer"] = json!({
            "active": true, "targetMode": target,
            "revertMode": if target == "lockin" { "normal" } else { "lockin" },
            "durationSeconds": secs,
            "startedAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            "endsAt": (now + chrono::Duration::seconds(secs)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        });
    }
    after_mode_change(app);
}

pub fn cancel_mode_timer(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let mut s = state.store.lock().unwrap();
        if s.data["modeSwitchTimer"]["active"].as_bool() != Some(true) {
            return;
        }
        s.data["modeSwitchTimer"] = store::default_mode_timer();
    }
    after_mode_change(app);
}

pub(crate) fn finish_mode_timer(app: &AppHandle) {
    let state = app.state::<AppState>();
    let back_to_lockin = {
        let mut s = state.store.lock().unwrap();
        let revert = s.data["modeSwitchTimer"]["revertMode"].as_str() == Some("lockin");
        s.data["modeSwitchTimer"] = store::default_mode_timer();
        s.data["lockinMode"] = json!(revert);
        revert
    };
    state.rt.lock().unwrap().last_alert_key.clear();
    after_mode_change(app);
    crate::services::notify::show("lockin'", &format!("Timer finished. Back to {} mode.", mode_label(if back_to_lockin { "lockin" } else { "normal" })));
}
