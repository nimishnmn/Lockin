//! Usage history and app rules: port of the Electron `upsertUsageSegment`,
//! `compactUsageHistory` and `maybeNotifyUnproductiveApp`.

use crate::store::{self, parse_date};
use chrono::{DateTime, Datelike, Local, TimeZone, Utc};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const RAW_USAGE_RETENTION_DAYS: i64 = 30;
pub const MAX_RECENT_USAGE_SEGMENTS: usize = 5000;

/// `upsertUsageSegment`. Returns true when a new segment was created.
pub fn upsert(data: &mut Value, app_name: &str, title: &str, now: DateTime<Utc>, merge_ms: f64, source: &str) -> bool {
    let goal = data["activeGoalId"].clone();
    let segs = match data["usageSegments"].as_array_mut() {
        Some(a) => a,
        None => {
            data["usageSegments"] = json!([]);
            data["usageSegments"].as_array_mut().unwrap()
        }
    };
    if let Some(last) = segs.last_mut() {
        let end = parse_date(&last["end"]).or_else(|| parse_date(&last["start"]));
        let fresh = end.map_or(false, |e| e.timestamp_millis() as f64 > now.timestamp_millis() as f64 - merge_ms * 2.5);
        if last["goalId"] == goal && last["appName"].as_str() == Some(app_name) && last["windowTitle"].as_str().unwrap_or("") == title && fresh {
            let start = parse_date(&last["start"]).unwrap_or(now);
            last["end"] = json!(now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
            last["durationSeconds"] = json!((((now - start).num_milliseconds() as f64) / 1000.0).round().max(1.0) as i64);
            return false;
        }
    }
    let iso = now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    segs.push(json!({
        "id": store::new_id("segment"), "goalId": goal, "appName": app_name, "windowTitle": title,
        "start": iso, "end": iso, "durationSeconds": 1, "source": source
    }));
    true
}

/// `tag` = comma-separated OR groups, each group = `+`-separated AND terms.
pub fn lock_matches(tag: &str, title_lower: &str) -> bool {
    tag.split(',').map(|g| g.trim().to_lowercase()).filter(|g| !g.is_empty()).any(|group| {
        let terms: Vec<&str> = group.split('+').map(str::trim).filter(|t| !t.is_empty()).collect();
        !terms.is_empty() && terms.iter().all(|t| title_lower.contains(t))
    })
}

/// `maybeNotifyUnproductiveApp`: returns (title, body, is_lockin) when an alert fires.
pub fn check_rules(
    data: &Value,
    last_alert_key: &mut String,
    app_name: &str,
    title: &str,
    previous: Option<&Value>,
) -> Option<(String, String, bool)> {
    let goal = data["activeGoalId"].as_str().unwrap_or("");
    let rule = data["appRules"][goal][app_name].as_str().unwrap_or("neutral");
    let title_lower = title.to_lowercase();
    let app_lower = app_name.to_lowercase();
    // Custom locks (Lockin Lite's rule): the app name matches and ANY of the
    // comma-separated tags is in the window title; "a + b" needs both words.
    let custom = data["customLocks"].as_array().map_or(false, |locks| {
        locks.iter().any(|lock| {
            let lock_app = lock["appName"].as_str().unwrap_or("").trim().to_lowercase();
            if lock_app.is_empty() || !app_lower.contains(&lock_app) {
                return false;
            }
            lock_matches(lock["keyword"].as_str().unwrap_or(""), &title_lower)
        })
    });
    if rule != "unproductive" && !custom {
        last_alert_key.clear();
        return None;
    }
    let key = if custom { format!("{goal}:{app_name}:{title}") } else { format!("{goal}:{app_name}") };
    let prev_key = previous.map(|p| {
        let (g, a, t) = (p["goalId"].as_str().unwrap_or(""), p["appName"].as_str().unwrap_or(""), p["windowTitle"].as_str().unwrap_or(""));
        if custom { format!("{g}:{a}:{t}") } else { format!("{g}:{a}") }
    });
    if prev_key.as_deref() == Some(key.as_str()) || key == *last_alert_key {
        return None;
    }
    // A custom lock always blocks (full-screen block screen), like Lite.
    let lockin = custom || data["lockinMode"].as_bool() == Some(true);
    if !lockin && data["settings"]["alertEnabled"].as_bool() != Some(true) {
        return None;
    }
    *last_alert_key = key;
    let body = data["settings"]["alertMessage"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Stay locked in. This app is marked unproductive.")
        .to_string();
    let t = if custom { format!("Locked: {app_name}") } else if lockin { format!("Blocked unproductive app: {app_name}") } else { format!("Unproductive app: {app_name}") };
    Some((t, body, lockin))
}

fn seg_range(seg: &Value) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let start = parse_date(&seg["start"])?;
    let fallback = start + chrono::Duration::seconds(seg["durationSeconds"].as_f64().unwrap_or(0.0).max(1.0) as i64);
    let mut end = parse_date(&seg["end"]).unwrap_or(fallback);
    if end <= start {
        end = fallback;
    }
    Some((start, end))
}

fn month_start(d: DateTime<Local>) -> DateTime<Local> {
    Local.with_ymd_and_hms(d.year(), d.month(), 1, 0, 0, 0).earliest().unwrap_or(d)
}

fn next_month(d: DateTime<Local>) -> DateTime<Local> {
    let (y, m) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
    Local.with_ymd_and_hms(y, m, 1, 0, 0, 0).earliest().unwrap_or(d + chrono::Duration::days(31))
}

type MonthMap = BTreeMap<(String, String, String), i64>;

fn rollup(map: &mut MonthMap, seg: &Value) {
    let Some((start, end)) = seg_range(seg) else { return };
    let app = seg["appName"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Unknown App").to_string();
    let goal = seg["goalId"].as_str().unwrap_or("").to_string();
    let mut cursor = start.with_timezone(&Local);
    let end = end.with_timezone(&Local);
    while cursor < end {
        let ms = month_start(cursor);
        let slice_end = next_month(ms).min(end);
        let secs = ((slice_end - cursor).num_milliseconds() as f64 / 1000.0).round() as i64;
        if secs > 0 {
            *map.entry((ms.format("%Y-%m").to_string(), goal.clone(), app.clone())).or_default() += secs;
        }
        cursor = slice_end;
    }
}

/// `compactUsageHistory`: raw segments older than 30 days (or beyond 5 000)
/// are rolled into per-month totals.
pub fn compact(data: &mut Value, now: DateTime<Local>) {
    let mut map: MonthMap = BTreeMap::new();
    if let Some(list) = data["usageMonthly"].as_array() {
        for e in list {
            let (Some(m), Some(a)) = (e["monthKey"].as_str(), e["appName"].as_str()) else { continue };
            let secs = e["durationSeconds"].as_f64().unwrap_or(0.0).round() as i64;
            if secs > 0 && !m.is_empty() && !a.is_empty() {
                *map.entry((m.to_string(), e["goalId"].as_str().unwrap_or("").to_string(), a.to_string())).or_default() += secs;
            }
        }
    }
    let today = Local.with_ymd_and_hms(now.year(), now.month(), now.day(), 0, 0, 0).earliest().unwrap_or(now);
    let cutoff = (today - chrono::Duration::days(RAW_USAGE_RETENTION_DAYS)).with_timezone(&Utc);
    let segs = data["usageSegments"].as_array().cloned().unwrap_or_default();
    let mut retained = Vec::with_capacity(segs.len());
    for seg in segs {
        match seg_range(&seg) {
            Some((_, end)) if end < cutoff => rollup(&mut map, &seg),
            _ => retained.push(seg),
        }
    }
    if retained.len() > MAX_RECENT_USAGE_SEGMENTS {
        let overflow = retained.len() - MAX_RECENT_USAGE_SEGMENTS;
        for seg in retained.drain(..overflow) {
            rollup(&mut map, &seg);
        }
    }
    data["usageSegments"] = Value::Array(retained);
    data["usageMonthly"] = Value::Array(
        map.into_iter()
            .filter(|(_, s)| *s > 0)
            .map(|((m, g, a), s)| json!({"monthKey": m, "goalId": g, "appName": a, "durationSeconds": s}))
            .collect(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_then_splits() {
        let mut d = store::default_data();
        let t0 = Utc::now();
        assert!(upsert(&mut d, "Safari", "a", t0, 20_000.0, "t"));
        assert!(!upsert(&mut d, "Safari", "a", t0 + chrono::Duration::seconds(20), 20_000.0, "t"));
        assert_eq!(d["usageSegments"][0]["durationSeconds"], 20);
        assert!(upsert(&mut d, "Safari", "b", t0 + chrono::Duration::seconds(40), 20_000.0, "t"));
        // Too old to merge (> 2.5 × interval).
        assert!(upsert(&mut d, "Safari", "b", t0 + chrono::Duration::seconds(200), 20_000.0, "t"));
        assert_eq!(d["usageSegments"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn compaction_rolls_old_segments() {
        let mut d = store::default_data();
        let old = Utc::now() - chrono::Duration::days(60);
        d["usageSegments"] = json!([
            {"goalId": "coding", "appName": "Xcode", "windowTitle": "", "start": old.to_rfc3339(), "end": (old + chrono::Duration::seconds(90)).to_rfc3339(), "durationSeconds": 90},
            {"goalId": "coding", "appName": "Xcode", "windowTitle": "", "start": Utc::now().to_rfc3339(), "end": Utc::now().to_rfc3339(), "durationSeconds": 1}
        ]);
        compact(&mut d, Local::now());
        assert_eq!(d["usageSegments"].as_array().unwrap().len(), 1);
        assert_eq!(d["usageMonthly"][0]["durationSeconds"], 90);
    }

    #[test]
    fn custom_lock_any_tag_plus_means_and() {
        let mut d = store::default_data();
        d["customLocks"] = json!([{"id": "1", "appName": "Safari", "keyword": "reels, youtube + shorts"}]);
        let mut key = String::new();
        // fires even with alerts off and lock-in mode off
        assert!(check_rules(&d, &mut key, "Safari", "YouTube Home", None).is_none());
        assert!(check_rules(&d, &mut key, "Safari", "YouTube Shorts", None).is_some());
        let mut key = String::new();
        let hit = check_rules(&d, &mut key, "Safari", "Instagram Reels", None).unwrap();
        assert!(hit.2, "a custom lock shows the block screen");
        assert!(check_rules(&d, &mut String::new(), "Chrome", "Instagram Reels", None).is_none());
    }
}
