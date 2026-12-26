//! Persistence: the same `lockin-data.json` + `lockin-config.json` the
//! Electron build used, so existing data opens unchanged.
//!
//! The document is held as a `serde_json::Value` in its *stored* form (no
//! base64 images, no file URLs). The webview derives display URLs itself.

use chrono::{DateTime, Local, Utc};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const DATA_FILE: &str = "lockin-data.json";
pub const CONFIG_FILE: &str = "lockin-config.json";
pub const ASSETS_DIR: &str = "assets";

pub struct Store {
    pub data: Value,
    pub config: Value,
    pub config_path: PathBuf,
    pub storage_dir: PathBuf,
}

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn parse_date(v: &Value) -> Option<DateTime<Utc>> {
    v.as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc))
}

pub fn new_id(prefix: &str) -> String {
    // Random enough for local record ids (time + counter + address entropy).
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let t = Utc::now().timestamp_nanos_opt().unwrap_or_default() as u64;
    let x = t ^ (n.wrapping_mul(0x9E37_79B9_7F4A_7C15)) ^ (&N as *const _ as u64).rotate_left(17);
    format!("{prefix}_{:016x}{:08x}", x, n as u32)
}

fn default_appearance() -> Value {
    json!({
        "theme": "system", "accent": "#42d392",
        "wallpaperImageDataUrl": "", "wallpaperImageName": "", "wallpaperAssetPath": "",
        "wallpaperBlur": 14, "widgetBlur": 22, "widgetTransparency": 0.12,
        "primaryColor": "#42d392", "secondaryColor": "#5bc0eb",
        "motionBlur": 50, "motionBlurEnabled": false
    })
}

/// Minimal default document (the webview normalizes it fully on first open).
pub fn default_data() -> Value {
    let now = now_iso();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let presets = json!([
        {"id": "pomodoro", "label": "25 min", "durationSeconds": 1500},
        {"id": "30-min", "label": "30 min", "durationSeconds": 1800},
        {"id": "45-min", "label": "45 min", "durationSeconds": 2700},
        {"id": "50-min", "label": "50 min", "durationSeconds": 3000}
    ]);
    let mut settings = default_appearance();
    let extra = json!({
        "fontScale": 1,
        "appearanceModes": {"normal": default_appearance(), "lockin": default_appearance()},
        "alertEnabled": false,
        "alertMessage": "Stay locked in. This app is marked unproductive.",
        "alertStopButtonLabel": "Stop sound",
        "alertSound": {"fileName": "", "assetPath": "", "fileUrl": "", "volume": 0.82},
        "autoSaveIntervalSeconds": 15, "lastSavedAt": null, "trackingIntervalSeconds": 20,
        "topAppsLimit": 25, "autoStartTracking": true, "launchAtLogin": false,
        "minimizeToTrayOnClose": false, "lastSyncAt": null, "weekStartsOn": 1,
        "lowMemoryMode": false, "enableCaching": true
    });
    for (k, v) in extra.as_object().unwrap() {
        settings[k] = v.clone();
    }
    let goal = |id: &str, name: &str, icon: &str, color: &str| {
        json!({"id": id, "name": name, "icon": icon, "color": color, "imageDataUrl": "", "imageAssetPath": "", "createdAt": now})
    };
    json!({
        "version": 5, "createdAt": now, "updatedAt": now, "activeGoalId": "coding",
        "goals": [
            goal("studying", "Studying", "BookOpen", "#42d392"),
            goal("editing", "Editing", "Clapperboard", "#5bc0eb"),
            goal("blender", "Blender", "Box", "#f7b267"),
            goal("coding", "Coding", "Code2", "#ff6b6b")
        ],
        "tasks": [{
            "id": new_id("task"), "goalId": "coding", "title": "Build the first lockin' dashboard",
            "notes": "Starter task. Replace it with your actual work.", "dueDate": today,
            "status": "open", "priority": "high", "createdAt": now, "completedAt": null
        }],
        "usageSegments": [], "usageMonthly": [], "appRules": {}, "customLocks": [],
        "lockinMode": false, "modeSwitchTimer": default_mode_timer(),
        "lockIn": {
            "selectedPresetId": "50-min", "presets": presets,
            "timer": {"durationSeconds": 3000, "remainingSeconds": 3000, "isRunning": false, "startedAt": null, "endsAt": null, "completedAt": null},
            "audio": {
                "tracks": [], "playlists": [{"id": "offline-playlist", "name": "Offline playlist", "kind": "offline", "system": true, "imageDataUrl": "", "imageAssetPath": "", "createdAt": now, "trackIds": []}],
                "activeTrackId": "", "activePlaylistId": "offline-playlist", "volume": 0.82, "loopMode": "off", "currentTimeSeconds": 0, "isPlaying": false
            },
            "bell": {"fileName": "", "assetPath": "", "fileUrl": "", "volume": 0.82}
        },
        "settings": settings
    })
}

pub fn default_mode_timer() -> Value {
    json!({"active": false, "targetMode": "normal", "revertMode": "normal", "durationSeconds": 0, "startedAt": null, "endsAt": null})
}

fn valid_data(v: &Value) -> bool {
    v.is_object() && v["goals"].is_array() && v["tasks"].is_array() && v["usageSegments"].is_array()
}

/// Newest readable snapshot among the data file, its `.tmp` and `.broken-*` copies.
pub fn find_latest_snapshot(dir: &Path) -> Option<(String, Value)> {
    let mut files: Vec<(std::time::SystemTime, PathBuf, String)> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let ok = name == DATA_FILE || name == format!("{DATA_FILE}.tmp") || name.starts_with(&format!("{DATA_FILE}.broken-"));
            if !ok || !e.file_type().ok()?.is_file() {
                return None;
            }
            Some((e.metadata().ok()?.modified().ok()?, e.path(), name))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().find_map(|(_, p, name)| {
        let raw = fs::read_to_string(&p).ok()?;
        let v: Value = serde_json::from_str(&raw).ok()?;
        valid_data(&v).then_some((name, v))
    })
}

pub fn config_dir(app_support: &Path) -> PathBuf {
    // Same folder the Electron build used (`app.setPath("userData", …/lockin_app)`).
    app_support.join("lockin_app")
}

impl Store {
    pub fn load(app_support: &Path, documents: &Path) -> Store {
        let config_path = config_dir(app_support).join(CONFIG_FILE);
        // Recover a config stranded mid-write.
        let tmp = config_path.with_extension("json.tmp");
        if fs::metadata(&tmp).map(|m| m.len() > 0).unwrap_or(false)
            && fs::metadata(&config_path).map(|m| m.len() == 0).unwrap_or(true)
        {
            let _ = fs::copy(&tmp, &config_path);
        }
        let mut config: Value = fs::read_to_string(&config_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        let default_dir = documents.join("lockin data");
        if config["storageDirectory"].as_str().map(str::trim).unwrap_or("").is_empty() {
            config["storageDirectory"] = json!(default_dir.to_string_lossy());
        }
        let storage_dir = PathBuf::from(config["storageDirectory"].as_str().unwrap());
        let _ = fs::create_dir_all(storage_dir.join(ASSETS_DIR));

        let mut data = find_latest_snapshot(&storage_dir).map(|(_, v)| v).unwrap_or_else(default_data);
        prepare_loaded(&mut data);
        let store = Store { data, config, config_path, storage_dir };
        store.save_config();
        store
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.storage_dir.join(ASSETS_DIR)
    }

    pub fn resolve(&self, rel: &str) -> Option<PathBuf> {
        let rel = rel.replace('\\', "/");
        if rel.is_empty() || rel.split('/').any(|p| p == "..") || rel.starts_with('/') {
            return None;
        }
        Some(self.storage_dir.join(rel))
    }

    pub fn save_config(&self) {
        if let Some(dir) = self.config_path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let tmp = self.config_path.with_extension("json.tmp");
        if let Ok(s) = serde_json::to_string_pretty(&self.config) {
            if fs::write(&tmp, s).is_ok() {
                let _ = fs::rename(&tmp, &self.config_path);
            }
        }
    }

    /// Atomic write of the stored snapshot. Returns the save time.
    pub fn save(&mut self) -> std::io::Result<String> {
        let now = now_iso();
        self.data["updatedAt"] = json!(now);
        if self.data["settings"].is_object() {
            self.data["settings"]["lastSavedAt"] = json!(now);
        }
        fs::create_dir_all(self.assets_dir())?;
        let snapshot = storage_snapshot(&self.data);
        let target = self.storage_dir.join(DATA_FILE);
        let tmp = self.storage_dir.join(format!("{DATA_FILE}.tmp"));
        fs::write(&tmp, serde_json::to_vec(&snapshot)?)?;
        fs::rename(&tmp, &target)?;
        Ok(now)
    }
}

/// What `loadState` did after reading: modes always start in Normal.
pub fn prepare_loaded(data: &mut Value) {
    if !data.is_object() {
        *data = default_data();
    }
    data["lockinMode"] = json!(false);
    data["modeSwitchTimer"] = default_mode_timer();
    for key in ["usageSegments", "usageMonthly", "tasks", "goals", "customLocks"] {
        if !data[key].is_array() {
            data[key] = json!([]);
        }
    }
    if !data["appRules"].is_object() {
        data["appRules"] = json!({});
    }
    if !data["settings"].is_object() {
        data["settings"] = default_data()["settings"].clone();
    }
    strip_urls(data);
    refresh_timer(data, Utc::now());
}

fn blank(v: &mut Value, key: &str) {
    if let Some(o) = v.as_object_mut() {
        if o.contains_key(key) {
            o.insert(key.into(), json!(""));
        }
    }
}

/// Remove transient display fields (base64 images, file URLs).
pub fn strip_urls(data: &mut Value) {
    if let Some(goals) = data["goals"].as_array_mut() {
        for g in goals {
            blank(g, "imageDataUrl");
        }
    }
    if let Some(tracks) = data["lockIn"]["audio"]["tracks"].as_array_mut() {
        for t in tracks {
            // Direct (online) tracks keep their source URL; only cached file URLs go.
            if t["sourceType"].as_str() != Some("direct") {
                blank(t, "fileUrl");
            }
        }
    }
    if let Some(pls) = data["lockIn"]["audio"]["playlists"].as_array_mut() {
        for p in pls {
            blank(p, "imageDataUrl");
        }
    }
    blank(&mut data["lockIn"]["bell"], "fileUrl");
    let settings = &mut data["settings"];
    blank(settings, "wallpaperImageDataUrl");
    blank(&mut settings["alertSound"], "fileUrl");
    for mode in ["normal", "lockin"] {
        blank(&mut settings["appearanceModes"][mode], "wallpaperImageDataUrl");
    }
}

pub fn storage_snapshot(data: &Value) -> Value {
    let mut s = data.clone();
    strip_urls(&mut s);
    s
}

/// `refreshLockInTimerState`. Returns true when a running timer just finished.
pub fn refresh_timer(data: &mut Value, now: DateTime<Utc>) -> bool {
    let timer = &mut data["lockIn"]["timer"];
    if !timer.is_object() {
        return false;
    }
    let duration = timer["durationSeconds"].as_f64().filter(|d| *d > 0.0).unwrap_or(3000.0).ceil().max(1.0);
    timer["durationSeconds"] = json!(duration as i64);
    if timer["isRunning"].as_bool() != Some(true) {
        let rem = timer["remainingSeconds"].as_f64().filter(|r| *r > 0.0).unwrap_or(duration).ceil().max(0.0);
        timer["remainingSeconds"] = json!(rem as i64);
        return false;
    }
    let Some(ends) = parse_date(&timer["endsAt"]) else {
        timer["isRunning"] = json!(false);
        timer["startedAt"] = Value::Null;
        timer["endsAt"] = Value::Null;
        return false;
    };
    let remaining = ((ends - now).num_milliseconds() as f64 / 1000.0).ceil().max(0.0) as i64;
    timer["remainingSeconds"] = json!(remaining);
    if remaining <= 0 {
        timer["isRunning"] = json!(false);
        timer["startedAt"] = Value::Null;
        timer["endsAt"] = Value::Null;
        timer["completedAt"] = json!(now_iso());
        return true;
    }
    false
}

pub fn mode_timer_remaining(data: &Value, now: DateTime<Utc>) -> i64 {
    let t = &data["modeSwitchTimer"];
    if t["active"].as_bool() != Some(true) {
        return 0;
    }
    parse_date(&t["endsAt"])
        .map(|e| ((e - now).num_milliseconds() as f64 / 1000.0).ceil().max(0.0) as i64)
        .unwrap_or(0)
}

pub fn merge_top_level(data: &mut Value, patch: Map<String, Value>) {
    if let Some(o) = data.as_object_mut() {
        for (k, v) in patch {
            o.insert(k, v);
        }
    }
}

pub fn presets(data: &Value) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    if let Some(list) = data["lockIn"]["presets"].as_array() {
        for p in list {
            let secs = p["durationSeconds"]
                .as_f64()
                .filter(|s| *s > 0.0)
                .or_else(|| p["minutes"].as_f64().map(|m| m * 60.0))
                .unwrap_or(0.0)
                .round() as i64;
            if secs > 0 {
                let label = p["label"].as_str().map(str::to_string).unwrap_or_else(|| format_preset(secs));
                out.push((label, secs));
            }
        }
    }
    if out.is_empty() {
        out = vec![(format_preset(1500), 1500), (format_preset(1800), 1800), (format_preset(2700), 2700), (format_preset(3000), 3000)];
    }
    out
}

pub fn format_preset(total: i64) -> String {
    let total = total.max(1);
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    match (h, m, s) {
        (h, m, _) if h > 0 && m > 0 => format!("{h}h {m}m"),
        (h, _, s) if h > 0 => if s > 0 { format!("{h}h {s}s") } else { format!("{h}h") },
        (_, m, s) if m > 0 => if s > 0 { format!("{m}m {s}s") } else { format!("{m} min") },
        (_, _, s) => format!("{s}s"),
    }
}

pub fn format_countdown(total: i64) -> String {
    let total = total.max(0);
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

pub fn mode_label(mode: &str) -> &'static str {
    if mode == "lockin" { "Lock-in" } else { "Normal" }
}
