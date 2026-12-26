//! The saved document: boot, edits from the UI, replace, save.

use crate::state::AppState;
use crate::store;
use crate::{app, R};
use serde_json::{json, Map, Value};
use tauri::{AppHandle, Emitter, State};
use super::apply_launch_at_login;

#[tauri::command]
pub fn lk_boot(state: State<AppState>) -> Value {
    let s = state.store.lock().unwrap();
    let mut rt = state.rt.lock().unwrap();
    json!({
        "data": s.data,
        "storageDirectory": s.storage_dir.to_string_lossy(),
        "trackingStatus": rt.tracking,
        "pendingAlert": rt.pending_alert.take(),
        "pendingNavigate": rt.pending_nav.take(),
    })
}

#[tauri::command]
/// `quiet`: background bookkeeping (e.g. playback position) – saved at the
/// autosave pace, without waking timers or rebuilding the tray menu.
pub fn lk_commit(app: AppHandle, state: State<AppState>, patch: Map<String, Value>, quiet: Option<bool>) {
    let settings_changed = patch.contains_key("settings");
    let goal_changed = patch.contains_key("activeGoalId") || patch.contains_key("appRules") || patch.contains_key("customLocks");
    let timer_changed = patch.contains_key("lockIn");
    {
        let mut s = state.store.lock().unwrap();
        store::merge_top_level(&mut s.data, patch);
        store::strip_urls(&mut s.data);
    }
    if quiet == Some(true) {
        state.mark_dirty(false);
        return;
    }
    state.mark_dirty(true);
    if settings_changed {
        apply_launch_at_login(&app, &state);
        state.wake_tracker.notify_one();
    }
    if goal_changed {
        state.rt.lock().unwrap().last_alert_key.clear();
    }
    if timer_changed || settings_changed {
        state.wake_timers.notify_one();
        app::refresh_tray(&app);
    }
}

/// Replace the whole document (first-open normalisation, backup restore).
#[tauri::command]
pub fn lk_replace(app: AppHandle, state: State<AppState>, data: Value, keep_usage: bool) -> R<()> {
    if !data.is_object() {
        return Err("Invalid document.".into());
    }
    {
        let mut s = state.store.lock().unwrap();
        let mut data = data;
        if keep_usage {
            data["usageSegments"] = s.data["usageSegments"].clone();
            data["usageMonthly"] = s.data["usageMonthly"].clone();
            data["lockinMode"] = s.data["lockinMode"].clone();
            data["modeSwitchTimer"] = s.data["modeSwitchTimer"].clone();
        }
        store::strip_urls(&mut data);
        s.data = data;
    }
    state.mark_dirty(true);
    apply_launch_at_login(&app, &state);
    state.wake_tracker.notify_one();
    state.wake_timers.notify_one();
    app::refresh_tray(&app);
    Ok(())
}

#[tauri::command]
pub fn lk_purge_goal_usage(app: AppHandle, state: State<AppState>, goal_id: String) {
    let op = {
        let mut s = state.store.lock().unwrap();
        for key in ["usageSegments", "usageMonthly"] {
            if let Some(a) = s.data[key].as_array_mut() {
                a.retain(|e| e["goalId"].as_str() != Some(goal_id.as_str()));
            }
        }
        json!({"op": "full", "usageSegments": s.data["usageSegments"], "usageMonthly": s.data["usageMonthly"]})
    };
    state.mark_dirty(true);
    let _ = app.emit("lk-usage", op);
}

#[tauri::command]
pub fn lk_save_now(state: State<AppState>) -> R<String> {
    state.store.lock().unwrap().save_config();
    state.save_now()
}

#[tauri::command]
pub fn lk_take_pending(state: State<AppState>) -> Value {
    let mut rt = state.rt.lock().unwrap();
    json!({"alert": rt.pending_alert.take(), "navigate": rt.pending_nav.take()})
}
