//! Active-app tracking, usage history and lock-in enforcement.
//!
//! Port of the Electron `sampleActiveApp` / `upsertUsageSegment` /
//! `compactUsageHistory` / `maybeNotifyUnproductiveApp`, with these fixes:
//! * a sample costs one NSWorkspace + Accessibility call (no `osascript`
//!   child process per sample);
//! * the old `recordActiveApp` threw `nowIso is not defined` on every
//!   sample, so it never saved and always reported a tracking error;
//! * the 5 000-segment document is written at the autosave pace instead of
//!   on every sample (up to twice a second in lock-in mode);
//! * a locked screen / screensaver is not counted as usage.

use crate::state::AppState;
use crate::store::now_iso;
use lockin_data::usage::{check_rules, compact, upsert};
use crate::app;
use chrono::{Local, Utc};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const COMPACT_EVERY_N_SAMPLES: u64 = 50;
const IDLE_APPS: &[&str] = &["loginwindow", "ScreenSaverEngine"];
pub const OWN_APP_NAME: &str = "Lockin";

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move { run(app).await });
}

/// Seconds between samples: 0.5 s in lock-in mode, the user's interval otherwise.
fn tick_seconds(data: &Value) -> f64 {
    if data["lockinMode"].as_bool() == Some(true) {
        0.5
    } else {
        data["settings"]["trackingIntervalSeconds"].as_f64().unwrap_or(20.0).max(5.0)
    }
}

/// Merge window used by `upsertUsageSegment` (`trackingIntervalMs`).
fn merge_ms(data: &Value) -> f64 {
    if data["lockinMode"].as_bool() == Some(true) {
        2500.0
    } else {
        data["settings"]["trackingIntervalSeconds"].as_f64().unwrap_or(20.0).max(5.0) * 1000.0
    }
}

async fn run(app: AppHandle) {
    let state = app.state::<AppState>();
    let mut ax_checked: Option<Instant> = None;
    loop {
        let (enabled, secs) = {
            let s = state.store.lock().unwrap();
            (s.data["settings"]["autoStartTracking"].as_bool() != Some(false), tick_seconds(&s.data))
        };
        if !enabled {
            set_running(&app, false);
            state.wake_tracker.notified().await;
            continue;
        }
        set_running(&app, true);
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs_f64(secs)) => {}
            _ = state.wake_tracker.notified() => { continue; }
        }

        let sample = tauri::async_runtime::spawn_blocking(lockin_core::frontmost).await.ok().flatten();

        // Window titles need Accessibility; surface a hint instead of failing silently.
        if ax_checked.map_or(true, |t| t.elapsed() > Duration::from_secs(60)) {
            ax_checked = Some(Instant::now());
            let trusted = lockin_core::accessibility_trusted(false);
            let hint = (!trusted).then_some(
                "Window titles need Accessibility: System Settings > Privacy & Security > Accessibility > allow Lockin.",
            );
            state.rt.lock().unwrap().tracking["permissionHint"] = json!(hint);
        }

        let Some(sample) = sample else { continue };
        if IDLE_APPS.contains(&sample.name.as_str()) {
            continue;
        }
        record(&app, &sample.name, &sample.title);
    }
}

fn set_running(app: &AppHandle, running: bool) {
    let state = app.state::<AppState>();
    let changed = {
        let mut rt = state.rt.lock().unwrap();
        let was = rt.tracking["running"].as_bool() == Some(true);
        rt.tracking["running"] = json!(running);
        was != running
    };
    if changed {
        emit_status(app);
    }
}

pub fn emit_status(app: &AppHandle) {
    if app.get_webview_window(app::MAIN).is_some() {
        let status = app.state::<AppState>().rt.lock().unwrap().tracking.clone();
        let _ = app.emit("lk-status", status);
    }
}

/// One sample: extend or open a segment, check rules, compact now and then.
fn record(app: &AppHandle, app_name: &str, title: &str) {
    let state = app.state::<AppState>();
    let now = Utc::now();
    let app_name = if app_name.trim().is_empty() { "Unknown App" } else { app_name.trim() };
    let title = title.trim();

    let mut usage_ops: Vec<Value> = Vec::new();
    let mut alert: Option<(String, String, bool)> = None; // (title, body, lockin)
    {
        let mut s = state.store.lock().unwrap();
        let mut rt = state.rt.lock().unwrap();
        let data = &mut s.data;
        let merge = merge_ms(data);
        let previous = data["usageSegments"].as_array().and_then(|a| a.last()).cloned();

        let created = upsert(data, app_name, title, now, merge, "darwin-frontmost-app");
        usage_ops.push(json!({"op": if created { "push" } else { "last" }, "segment": data["usageSegments"].as_array().and_then(|a| a.last()).cloned()}));

        if let Some((t, body, lockin)) = check_rules(data, &mut rt.last_alert_key, app_name, title, previous.as_ref()) {
            if lockin {
                // The refocus itself is recorded as time in Lockin, like the original.
                let created = upsert(data, OWN_APP_NAME, "lockin'", Utc::now(), merge, "lockin-refocus");
                usage_ops.push(json!({"op": if created { "push" } else { "last" }, "segment": data["usageSegments"].as_array().and_then(|a| a.last()).cloned()}));
                rt.last_alert_key.clear();
            }
            alert = Some((t, body, lockin));
        }

        rt.sample_count += 1;
        if rt.sample_count % COMPACT_EVERY_N_SAMPLES == 0 {
            compact(data, Local::now());
            usage_ops = vec![json!({"op": "full", "usageSegments": data["usageSegments"].clone(), "usageMonthly": data["usageMonthly"].clone()})];
        }
        rt.tracking["lastSampleAt"] = json!(now_iso());
        rt.tracking["lastError"] = Value::Null;
    }
    state.mark_dirty(false);

    // Tell the webview (if any). Merges into the last segment are throttled.
    if app.get_webview_window(app::MAIN).is_some() {
        let structural = usage_ops.iter().any(|o| o["op"] != "last");
        let mut rt = state.rt.lock().unwrap();
        if structural || rt.last_usage_emit.elapsed() >= Duration::from_secs(5) {
            rt.last_usage_emit = Instant::now();
            drop(rt);
            for op in usage_ops {
                let _ = app.emit("lk-usage", op);
            }
            emit_status(app);
        }
    }

    if let Some((title, body, lockin)) = alert {
        let payload = json!({"title": title, "body": body, "appName": app_name});
        let snoozed = state.rt.lock().unwrap().block_snooze_until.map_or(false, |t| Instant::now() < t);
        if lockin && snoozed {
            // "Give me a minute": no block until the snooze ends.
        } else if lockin {
            app::enforce_focus(app, Some(payload));
        } else {
            if app.get_webview_window(app::MAIN).is_some() {
                let _ = app.emit("lk-alert", payload);
            }
            crate::services::notify::show(&title, &body);
        }
    }
}

