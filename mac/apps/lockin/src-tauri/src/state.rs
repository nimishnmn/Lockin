use crate::store::Store;
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

pub struct Runtime {
    pub last_alert_key: String,
    pub sample_count: u64,
    /// `{running, lastSampleAt, lastError, permissionHint}` as the UI expects.
    pub tracking: Value,
    /// When the document must be written next (None = clean).
    pub save_due: Option<Instant>,
    /// Alert/navigation raised while the webview did not exist yet.
    pub pending_alert: Option<Value>,
    pub pending_nav: Option<String>,
    pub last_usage_emit: Instant,
    pub last_refocus: Option<Instant>,
    /// "Give me a minute" on the block screen: no block before this.
    pub block_snooze_until: Option<Instant>,
    pub tray_menu_built: Option<Instant>,
}

impl Default for Runtime {
    fn default() -> Self {
        Runtime {
            last_alert_key: String::new(),
            sample_count: 0,
            tracking: json!({"running": false, "lastSampleAt": null, "lastError": null, "permissionHint": null}),
            save_due: None,
            pending_alert: None,
            pending_nav: None,
            last_usage_emit: Instant::now(),
            last_refocus: None,
            block_snooze_until: None,
            tray_menu_built: None,
        }
    }
}

pub struct AppState {
    pub store: Mutex<Store>,
    pub rt: Mutex<Runtime>,
    pub wake_tracker: Notify,
    pub wake_timers: Notify,
    pub wake_saver: Notify,
}

impl AppState {
    /// Schedule a save: user edits soon, tracker samples at the autosave pace.
    pub fn mark_dirty(&self, urgent: bool) {
        let autosave = {
            let s = self.store.lock().unwrap();
            s.data["settings"]["autoSaveIntervalSeconds"].as_f64().unwrap_or(15.0).clamp(5.0, 300.0)
        };
        let delay = if urgent { Duration::from_millis(800) } else { Duration::from_secs_f64(autosave) };
        let due = Instant::now() + delay;
        let mut rt = self.rt.lock().unwrap();
        rt.save_due = Some(rt.save_due.map_or(due, |d| d.min(due)));
        drop(rt);
        self.wake_saver.notify_one();
    }

    pub fn save_now(&self) -> Result<String, String> {
        self.rt.lock().unwrap().save_due = None;
        self.store.lock().unwrap().save().map_err(|e| e.to_string())
    }
}
