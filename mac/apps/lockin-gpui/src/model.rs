//! The Lockin model: the shared `lockin-data.json` document plus runtime state.
//! Every change goes through here; saving is debounced to one write per 1.5 s.

use chrono::{DateTime, Local, TimeZone, Utc};
use gpui::{App, AppContext, Context, Entity, Global, Task};
use lockin_data::store::{self, now_iso, parse_date, Store};
use lockin_data::usage;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

pub const OWN_APP_NAME: &str = "Lockin";
const IDLE_APPS: &[&str] = &["loginwindow", "ScreenSaverEngine"];
const GOAL_COLORS: &[&str] = &["#42d392", "#5bc0eb", "#f7b267", "#ff6b6b", "#b084f5", "#4ecdc4", "#ff9f1c", "#ef5da8"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Pulse,
    Tasks,
    Timer,
    Settings,
}

impl View {
    pub const ALL: [View; 4] = [View::Pulse, View::Tasks, View::Timer, View::Settings];
    pub fn label(self) -> &'static str {
        match self {
            View::Pulse => "Pulse",
            View::Tasks => "Tasks",
            View::Timer => "Timer",
            View::Settings => "Settings",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            View::Pulse => "◉",
            View::Tasks => "☰",
            View::Timer => "◷",
            View::Settings => "⚙",
        }
    }
}

/// An in-app banner (unproductive app / timer finished).
pub struct Banner {
    pub title: String,
    pub body: String,
    pub danger: bool,
    pub seq: u64,
}

/// Per-app time for today (active goal).
pub struct AppTotal {
    pub name: String,
    pub seconds: i64,
    pub rule: String,
}

pub struct Lockin {
    pub store: Store,
    pub view: View,
    pub banner: Option<Banner>,
    pub last_app: Option<String>,
    pub tracking_error: Option<String>,
    banner_seq: u64,
    last_alert_key: String,
    sample_count: u64,
    save_task: Option<Task<()>>,
    /// Set by the tray when the menu-bar item must refresh.
    pub tray_dirty: bool,
}

pub struct LockinGlobal(pub Entity<Lockin>);
impl Global for LockinGlobal {}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"))
}

impl Lockin {
    pub fn load() -> Lockin {
        let h = home();
        let store = Store::load(&h.join("Library/Application Support"), &h.join("Documents"));
        Lockin {
            store,
            view: View::Pulse,
            banner: None,
            last_app: None,
            tracking_error: None,
            banner_seq: 0,
            last_alert_key: String::new(),
            sample_count: 0,
            save_task: None,
            tray_dirty: true,
        }
    }

    pub fn global(cx: &App) -> Entity<Lockin> {
        cx.global::<LockinGlobal>().0.clone()
    }

    pub fn data(&self) -> &Value {
        &self.store.data
    }

    // ───────────────────────── persistence ─────────────────────────

    /// Schedule one save shortly; repeated calls coalesce.
    pub fn changed(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.save_task.is_some() {
            return;
        }
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let _ = this.update(cx, |m, _| {
                m.save_task = None;
                m.save_now();
            });
        }));
    }

    pub fn save_now(&mut self) {
        if let Err(e) = self.store.save() {
            eprintln!("[lockin] save failed: {e}");
        }
    }

    // ───────────────────────── reading ─────────────────────────

    pub fn is_lockin(&self) -> bool {
        self.data()["lockinMode"].as_bool() == Some(true)
    }

    pub fn glass(&self) -> bool {
        self.data()["settings"]["gpuiGlass"].as_bool() == Some(true)
    }

    pub fn tracking_enabled(&self) -> bool {
        self.data()["settings"]["autoStartTracking"].as_bool() != Some(false)
    }

    pub fn tick_seconds(&self) -> f64 {
        if self.is_lockin() {
            0.5
        } else {
            self.data()["settings"]["trackingIntervalSeconds"].as_f64().unwrap_or(20.0).max(5.0)
        }
    }

    fn merge_ms(&self) -> f64 {
        if self.is_lockin() {
            2500.0
        } else {
            self.tick_seconds() * 1000.0
        }
    }

    pub fn goals(&self) -> Vec<(String, String, String)> {
        self.data()["goals"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|g| {
                        (
                            g["id"].as_str().unwrap_or("").to_string(),
                            g["name"].as_str().unwrap_or("Goal").to_string(),
                            g["color"].as_str().unwrap_or("#42d392").to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn active_goal(&self) -> String {
        self.data()["activeGoalId"].as_str().unwrap_or("").to_string()
    }

    pub fn active_goal_name(&self) -> String {
        let id = self.active_goal();
        self.goals().into_iter().find(|g| g.0 == id).map(|g| g.1).unwrap_or_else(|| "Goal".into())
    }

    /// Wallpaper image for the current mode (videos are a web-UI feature).
    pub fn wallpaper(&self) -> Option<PathBuf> {
        let mode = if self.is_lockin() { "lockin" } else { "normal" };
        let rel = self.data()["settings"]["appearanceModes"][mode]["wallpaperAssetPath"].as_str()?;
        let lower = rel.to_lowercase();
        if !["png", "jpg", "jpeg", "webp", "gif"].iter().any(|e| lower.ends_with(&format!(".{e}"))) {
            return None;
        }
        self.store.resolve(rel).filter(|p| p.exists())
    }

    pub fn tasks(&self) -> Vec<(String, String, bool)> {
        let goal = self.active_goal();
        let mut v: Vec<(String, String, bool)> = self.data()["tasks"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter(|t| t["goalId"].as_str() == Some(goal.as_str()))
                    .map(|t| {
                        (
                            t["id"].as_str().unwrap_or("").to_string(),
                            t["title"].as_str().unwrap_or("").to_string(),
                            t["status"].as_str() == Some("done"),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        v.sort_by_key(|t| t.2);
        v
    }

    /// Today's time per app for the active goal, longest first.
    pub fn today(&self) -> Vec<AppTotal> {
        let goal = self.active_goal();
        let now = Local::now();
        let midnight = Local
            .from_local_datetime(&now.date_naive().and_hms_opt(0, 0, 0).unwrap())
            .earliest()
            .unwrap_or(now)
            .with_timezone(&Utc);
        let mut map: HashMap<String, i64> = HashMap::new();
        if let Some(segs) = self.data()["usageSegments"].as_array() {
            for s in segs {
                if s["goalId"].as_str() != Some(goal.as_str()) {
                    continue;
                }
                let (Some(start), end) = (parse_date(&s["start"]), parse_date(&s["end"])) else { continue };
                let end: DateTime<Utc> = end.unwrap_or(start);
                if end <= midnight {
                    continue;
                }
                let from = start.max(midnight);
                let secs = if start >= midnight {
                    s["durationSeconds"].as_i64().unwrap_or(((end - from).num_seconds()).max(1))
                } else {
                    (end - from).num_seconds().max(0)
                };
                let name = s["appName"].as_str().unwrap_or("Unknown App").to_string();
                *map.entry(name).or_default() += secs;
            }
        }
        let rules = &self.data()["appRules"][goal.as_str()];
        let mut v: Vec<AppTotal> = map
            .into_iter()
            .map(|(name, seconds)| {
                let rule = rules[name.as_str()].as_str().unwrap_or("neutral").to_string();
                AppTotal { name, seconds, rule }
            })
            .collect();
        v.sort_by(|a, b| b.seconds.cmp(&a.seconds).then(a.name.cmp(&b.name)));
        v
    }

    pub fn timer(&mut self) -> (i64, i64, bool) {
        store::refresh_timer(&mut self.store.data, Utc::now());
        let t = &self.store.data["lockIn"]["timer"];
        (
            t["remainingSeconds"].as_i64().unwrap_or(0),
            t["durationSeconds"].as_i64().unwrap_or(1).max(1),
            t["isRunning"].as_bool() == Some(true),
        )
    }

    pub fn mode_timer_remaining(&self) -> i64 {
        store::mode_timer_remaining(self.data(), Utc::now())
    }

    // ───────────────────────── changes ─────────────────────────

    pub fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        if self.view != view {
            self.view = view;
            cx.notify();
        }
    }

    pub fn set_mode(&mut self, lockin: bool, cx: &mut Context<Self>) {
        self.store.data["lockinMode"] = json!(lockin);
        self.store.data["modeSwitchTimer"] = store::default_mode_timer();
        self.last_alert_key.clear();
        self.tray_dirty = true;
        self.changed(cx);
    }

    /// Lock in for `secs`, then return to Normal.
    pub fn lock_in_for(&mut self, secs: i64, cx: &mut Context<Self>) {
        let now = Utc::now();
        self.store.data["lockinMode"] = json!(true);
        self.store.data["modeSwitchTimer"] = json!({
            "active": true, "targetMode": "lockin", "revertMode": "normal", "durationSeconds": secs,
            "startedAt": now_iso(),
            "endsAt": (now + chrono::Duration::seconds(secs)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        });
        self.last_alert_key.clear();
        self.tray_dirty = true;
        self.changed(cx);
    }

    pub fn set_active_goal(&mut self, id: &str, cx: &mut Context<Self>) {
        self.store.data["activeGoalId"] = json!(id);
        self.changed(cx);
    }

    pub fn add_goal(&mut self, name: &str, cx: &mut Context<Self>) {
        let n = self.goals().len();
        let id = store::new_id("goal");
        if let Some(goals) = self.store.data["goals"].as_array_mut() {
            goals.push(json!({
                "id": id, "name": name, "icon": "Target", "color": GOAL_COLORS[n % GOAL_COLORS.len()],
                "imageDataUrl": "", "imageAssetPath": "", "createdAt": now_iso()
            }));
        }
        self.store.data["activeGoalId"] = json!(id);
        self.changed(cx);
    }

    pub fn add_task(&mut self, title: &str, cx: &mut Context<Self>) {
        let task = json!({
            "id": store::new_id("task"), "goalId": self.active_goal(), "title": title, "notes": "",
            "dueDate": Local::now().format("%Y-%m-%d").to_string(), "status": "open", "priority": "medium",
            "createdAt": now_iso(), "completedAt": Value::Null
        });
        if !self.store.data["tasks"].is_array() {
            self.store.data["tasks"] = json!([]);
        }
        self.store.data["tasks"].as_array_mut().unwrap().push(task);
        self.changed(cx);
    }

    pub fn toggle_task(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(t) = self.store.data["tasks"].as_array_mut().and_then(|a| a.iter_mut().find(|t| t["id"].as_str() == Some(id))) {
            let done = t["status"].as_str() == Some("done");
            t["status"] = json!(if done { "open" } else { "done" });
            t["completedAt"] = if done { Value::Null } else { json!(now_iso()) };
        }
        self.changed(cx);
    }

    pub fn delete_task(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(a) = self.store.data["tasks"].as_array_mut() {
            a.retain(|t| t["id"].as_str() != Some(id));
        }
        self.changed(cx);
    }

    pub fn clear_done(&mut self, cx: &mut Context<Self>) {
        let goal = self.active_goal();
        if let Some(a) = self.store.data["tasks"].as_array_mut() {
            a.retain(|t| !(t["goalId"].as_str() == Some(goal.as_str()) && t["status"].as_str() == Some("done")));
        }
        self.changed(cx);
    }

    /// neutral → productive → unproductive → neutral
    pub fn cycle_rule(&mut self, app: &str, cx: &mut Context<Self>) {
        let goal = self.active_goal();
        if !self.store.data["appRules"].is_object() {
            self.store.data["appRules"] = json!({});
        }
        if !self.store.data["appRules"][goal.as_str()].is_object() {
            self.store.data["appRules"][goal.as_str()] = json!({});
        }
        let rules = self.store.data["appRules"][goal.as_str()].as_object_mut().unwrap();
        match rules.get(app).and_then(Value::as_str).unwrap_or("neutral") {
            "neutral" => {
                rules.insert(app.to_string(), json!("productive"));
            }
            "productive" => {
                rules.insert(app.to_string(), json!("unproductive"));
            }
            _ => {
                rules.remove(app);
            }
        }
        self.changed(cx);
    }

    pub fn set_setting(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        self.store.data["settings"][key] = value;
        self.changed(cx);
    }

    pub fn timer_select(&mut self, secs: i64, cx: &mut Context<Self>) {
        let t = &mut self.store.data["lockIn"]["timer"];
        *t = json!({"durationSeconds": secs, "remainingSeconds": secs, "isRunning": false, "startedAt": Value::Null, "endsAt": Value::Null, "completedAt": Value::Null});
        if let Some(p) = self.store.data["lockIn"]["presets"].as_array().and_then(|a| {
            a.iter().find(|p| p["durationSeconds"].as_i64() == Some(secs)).and_then(|p| p["id"].as_str().map(str::to_string))
        }) {
            self.store.data["lockIn"]["selectedPresetId"] = json!(p);
        }
        self.changed(cx);
    }

    pub fn timer_toggle(&mut self, cx: &mut Context<Self>) {
        let (remaining, duration, running) = self.timer();
        let t = &mut self.store.data["lockIn"]["timer"];
        if running {
            t["isRunning"] = json!(false);
            t["startedAt"] = Value::Null;
            t["endsAt"] = Value::Null;
            t["remainingSeconds"] = json!(remaining);
        } else {
            let rem = if remaining > 0 { remaining } else { duration };
            let now = Utc::now();
            t["isRunning"] = json!(true);
            t["startedAt"] = json!(now_iso());
            t["endsAt"] = json!((now + chrono::Duration::seconds(rem)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
            t["remainingSeconds"] = json!(rem);
            t["completedAt"] = Value::Null;
        }
        self.tray_dirty = true;
        self.changed(cx);
    }

    pub fn timer_reset(&mut self, cx: &mut Context<Self>) {
        let (_, duration, _) = self.timer();
        let t = &mut self.store.data["lockIn"]["timer"];
        t["isRunning"] = json!(false);
        t["startedAt"] = Value::Null;
        t["endsAt"] = Value::Null;
        t["completedAt"] = Value::Null;
        t["remainingSeconds"] = json!(duration);
        self.tray_dirty = true;
        self.changed(cx);
    }

    pub fn show_banner(&mut self, title: String, body: String, danger: bool, cx: &mut Context<Self>) {
        self.banner_seq += 1;
        let seq = self.banner_seq;
        self.banner = Some(Banner { title, body, danger, seq });
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |m, cx| {
                if m.banner.as_ref().map(|b| b.seq) == Some(seq) {
                    m.banner = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// True while the lock-in timer or a timed lock-in is counting down.
    pub fn counting(&self) -> bool {
        self.data()["lockIn"]["timer"]["isRunning"].as_bool() == Some(true)
            || self.data()["modeSwitchTimer"]["active"].as_bool() == Some(true)
    }

    /// One-second tick while something counts down. Returns `counting()`.
    pub fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        if store::refresh_timer(&mut self.store.data, Utc::now()) {
            self.show_banner("Timer finished".into(), "Nice work. Take a short break.".into(), false, cx);
            notify_macos("Timer finished", "Nice work. Take a short break.");
            self.changed(cx);
        }
        if self.data()["modeSwitchTimer"]["active"].as_bool() == Some(true) && self.mode_timer_remaining() <= 0 {
            self.set_mode(false, cx);
            self.show_banner("Lock-in finished".into(), "You're back in Normal mode.".into(), false, cx);
            notify_macos("Lock-in finished", "You're back in Normal mode.");
        }
        self.tray_dirty = true;
        cx.notify();
        self.counting()
    }

    // ───────────────────────── tracking ─────────────────────────

    /// Called once per sample with the frontmost app. Returns
    /// `Some(lockin)` when an unproductive app was hit.
    pub fn on_sample(&mut self, front: Option<lockin_core::active::ActiveApp>, cx: &mut Context<Self>) -> Option<bool> {
        let Some(front) = front else {
            self.tracking_error = Some("Could not read the frontmost app".into());
            cx.notify();
            return None;
        };
        if IDLE_APPS.contains(&front.name.as_str()) {
            return None;
        }
        self.tracking_error = None;
        let name = if front.name.trim().is_empty() { "Unknown App".to_string() } else { front.name.trim().to_string() };
        let title = front.title.trim().to_string();
        let merge = self.merge_ms();
        let data = &mut self.store.data;
        let previous = data["usageSegments"].as_array().and_then(|a| a.last()).cloned();
        usage::upsert(data, &name, &title, Utc::now(), merge, "darwin-frontmost-app");
        let mut hit = None;
        if name != OWN_APP_NAME {
            if let Some((t, body, lockin)) = usage::check_rules(data, &mut self.last_alert_key, &name, &title, previous.as_ref()) {
                if lockin {
                    usage::upsert(data, OWN_APP_NAME, "lockin'", Utc::now(), merge, "lockin-refocus");
                    self.last_alert_key.clear();
                }
                hit = Some(lockin);
                self.show_banner(t.clone(), body.clone(), true, cx);
                if !lockin {
                    notify_macos(&t, &body);
                }
            }
        }
        self.sample_count += 1;
        if self.sample_count % 50 == 0 {
            usage::compact(&mut self.store.data, Local::now());
        }
        let changed = self.last_app.as_deref() != Some(name.as_str());
        self.last_app = Some(name);
        // Usage is saved at the autosave pace, not per sample.
        if self.sample_count % 6 == 0 || hit.is_some() || changed {
            self.changed(cx);
        } else {
            cx.notify();
        }
        hit
    }
}

/// Native notification without linking a notification framework.
fn notify_macos(title: &str, body: &str) {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("display notification \"{}\" with title \"{}\"", esc(body), esc(title));
    let _ = std::process::Command::new("/usr/bin/osascript").arg("-e").arg(script).spawn();
}

/// Format seconds as "1h 05m" / "12m" / "40s".
pub fn fmt_duration(secs: i64) -> String {
    let s = secs.max(0);
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, (s % 3600) / 60)
    } else if s >= 60 {
        format!("{}m", s / 60)
    } else {
        format!("{s}s")
    }
}

pub fn new_model(cx: &mut App) -> Entity<Lockin> {
    cx.new(|_| Lockin::load())
}
