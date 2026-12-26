//! Everything Lockin knows how to do to its document: goals, tasks, repeats, events, locks,
//! rules, songs and playlists. Plain functions over the stored JSON, the same shape the first
//! Lockin writes, so data moves between the two. No UI in here.

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Utc};
use lockin_data::store::{new_id, now_iso, parse_date};
use serde_json::{Value, json};
use std::collections::HashMap;

pub type Res<T = ()> = Result<T, String>;

pub fn today() -> NaiveDate { Local::now().date_naive() }
pub fn ymd(d: NaiveDate) -> String { d.format("%Y-%m-%d").to_string() }
pub fn day(s: &str) -> NaiveDate { NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").unwrap_or_else(|_| today()) }
pub fn add(d: NaiveDate, n: i64) -> NaiveDate { d + Duration::days(n) }
pub fn month_first(y: i32, m: u32) -> NaiveDate { NaiveDate::from_ymd_opt(y, m, 1).unwrap_or_else(today) }
pub fn shift_month(d: NaiveDate, n: i32) -> NaiveDate {
    let k = d.year() * 12 + d.month0() as i32 + n;
    month_first(k.div_euclid(12), k.rem_euclid(12) as u32 + 1)
}
pub fn month_len(y: i32, m: u32) -> u32 { add(shift_month(month_first(y, m), 1), -1).day() }
pub fn week_start(d: NaiveDate, starts_on: u32) -> NaiveDate {
    add(d, -(((d.weekday().num_days_from_sunday() + 7 - starts_on) % 7) as i64))
}
pub fn midnight(d: NaiveDate) -> DateTime<Local> {
    let n = d.and_hms_opt(0, 0, 0).unwrap();
    Local.from_local_datetime(&n).earliest().unwrap_or_else(|| Local.from_utc_datetime(&n))
}

pub fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
pub fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] { v[k].as_array().map_or(&[], |a| a.as_slice()) }
fn arr_mut<'a>(v: &'a mut Value, k: &str) -> &'a mut Vec<Value> {
    if !v[k].is_array() { v[k] = json!([]); }
    v[k].as_array_mut().unwrap()
}
pub fn done(t: &Value) -> bool { s(t, "status") == "done" }
pub fn trashed(t: &Value) -> bool { t["deletedAt"].is_string() }

// ───────── goals ─────────
pub fn goal_id(d: &Value) -> String { s(d, "activeGoalId").to_string() }
pub fn goal<'a>(d: &'a Value, id: &str) -> Option<&'a Value> { arr(d, "goals").iter().find(|g| s(g, "id") == id) }
pub fn active_goal(d: &Value) -> Option<&Value> { goal(d, s(d, "activeGoalId")).or_else(|| arr(d, "goals").first()) }
const GOAL_COLORS: [&str; 8] = ["#42d392", "#5bc0eb", "#f7b267", "#ff6b6b", "#a78bfa", "#f472b6", "#fbbf24", "#22d3ee"];
pub fn create_goal(d: &mut Value, name: &str) -> Res<String> {
    let name = name.trim();
    if name.is_empty() { return Err("Goal name cannot be empty.".into()); }
    let id = new_id("goal");
    let n = arr(d, "goals").len();
    arr_mut(d, "goals").push(json!({"id": id, "name": name, "icon": "Target", "color": GOAL_COLORS[n % 8], "imageDataUrl": "", "imageAssetPath": "", "createdAt": now_iso()}));
    d["activeGoalId"] = json!(id);
    Ok(id)
}
pub fn rename_goal(d: &mut Value, id: &str, name: &str) -> Res {
    if name.trim().is_empty() { return Err("Goal name cannot be empty.".into()); }
    let g = arr_mut(d, "goals").iter_mut().find(|g| s(g, "id") == id).ok_or("That goal no longer exists.")?;
    g["name"] = json!(name.trim());
    Ok(())
}
/// Removes a goal with its tasks, rules and usage. Returns the picture to delete, if any.
pub fn delete_goal(d: &mut Value, id: &str) -> Res<String> {
    if arr(d, "goals").len() <= 1 { return Err("Keep at least one goal in Lockin.".into()); }
    let i = arr(d, "goals").iter().position(|g| s(g, "id") == id).ok_or("That goal no longer exists.")?;
    let g = arr_mut(d, "goals").remove(i);
    for k in ["tasks", "usageSegments", "usageMonthly", "events"] { arr_mut(d, k).retain(|t| s(t, "goalId") != id); }
    if let Some(r) = d["appRules"].as_object_mut() { r.remove(id); }
    if s(d, "activeGoalId") == id {
        let k = i.min(arr(d, "goals").len() - 1);
        d["activeGoalId"] = d["goals"][k]["id"].clone();
    }
    Ok(s(&g, "imageAssetPath").to_string())
}
pub fn move_goal(d: &mut Value, id: &str, by: i64) {
    let g = arr_mut(d, "goals");
    if let Some(i) = g.iter().position(|x| s(x, "id") == id) {
        let j = i as i64 + by;
        if j >= 0 && (j as usize) < g.len() { g.swap(i, j as usize); }
    }
}

// ───────── tasks ─────────
pub fn task<'a>(d: &'a Value, id: &str) -> Option<&'a Value> { arr(d, "tasks").iter().find(|t| s(t, "id") == id) }
fn task_mut<'a>(d: &'a mut Value, id: &str) -> Res<&'a mut Value> {
    arr_mut(d, "tasks").iter_mut().find(|t| s(t, "id") == id).ok_or_else(|| "That task no longer exists.".to_string())
}
pub fn subs<'a>(d: &'a Value, id: &str) -> Vec<&'a Value> { arr(d, "tasks").iter().filter(|t| s(t, "parentId") == id && !trashed(t)).collect() }
fn mine(d: &Value) -> impl Iterator<Item = &Value> {
    let g = s(d, "activeGoalId");
    arr(d, "tasks").iter().filter(move |t| s(t, "goalId") == g)
}
pub fn tops(d: &Value) -> impl Iterator<Item = &Value> { mine(d).filter(|t| !t["parentId"].is_string() && !trashed(t)) }
pub fn prio(p: &str) -> usize { match p { "extreme" => 0, "high" => 1, "low" => 3, _ => 2 } }

pub const TABS: [(&str, &str); 7] = [("today", "Today"), ("tomorrow", "Tomorrow"), ("week", "This Week"), ("month", "This Month"), ("all", "All"), ("completed", "Completed"), ("deleted", "Deleted")];
pub fn starts_on(d: &Value) -> u32 { d["settings"]["weekStartsOn"].as_u64().unwrap_or(1) as u32 % 7 }
fn local_day(iso: &Value) -> Option<NaiveDate> { parse_date(iso).map(|t| t.with_timezone(&Local).date_naive()) }

pub fn tab_match(t: &Value, tab: &str, now: NaiveDate, sow: u32) -> bool {
    let due = s(t, "dueDate");
    let td = ymd(now);
    match tab {
        "today" => due <= td.as_str() && (!done(t) || local_day(&t["completedAt"]) == Some(now)),
        "tomorrow" => due == ymd(add(now, 1)),
        "week" => { let a = week_start(now, sow); due > td.as_str() && due >= ymd(a).as_str() && due <= ymd(add(a, 6)).as_str() }
        "month" => due > td.as_str() && due <= ymd(add(shift_month(now, 1), -1)).as_str(),
        "completed" => done(t),
        _ => true,
    }
}
fn order(a: &Value, b: &Value) -> std::cmp::Ordering {
    done(a).cmp(&done(b)).then(prio(s(a, "priority")).cmp(&prio(s(b, "priority")))).then(s(a, "dueDate").cmp(s(b, "dueDate")))
}
pub fn tab_list<'a>(d: &'a Value, tab: &str) -> Vec<&'a Value> {
    if tab == "deleted" {
        let mut v: Vec<&Value> = mine(d).filter(|t| trashed(t) && !(t["parentId"].is_string() && task(d, s(t, "parentId")).is_some_and(trashed))).collect();
        v.sort_by(|a, b| s(b, "deletedAt").cmp(s(a, "deletedAt")));
        return v;
    }
    let (now, sow) = (today(), starts_on(d));
    let mut v: Vec<&Value> = tops(d).filter(|t| tab_match(t, tab, now, sow)).collect();
    if tab == "completed" { v.sort_by(|a, b| s(b, "completedAt").cmp(s(a, "completedAt"))) } else { v.sort_by(|a, b| order(a, b)) }
    v
}
pub fn tab_count(d: &Value, tab: &str) -> usize {
    if tab == "deleted" { return mine(d).filter(|t| trashed(t) && !t["parentId"].is_string()).count(); }
    let (now, sow) = (today(), starts_on(d));
    tops(d).filter(|t| tab_match(t, tab, now, sow)).count()
}
pub fn day_tasks<'a>(d: &'a Value, k: &str) -> Vec<&'a Value> {
    let mut v: Vec<&Value> = tops(d).filter(|t| s(t, "dueDate") == k).collect();
    v.sort_by(|a, b| order(a, b));
    v
}

#[derive(Clone, Debug, Default)]
pub struct NewTask { pub title: String, pub notes: String, pub due: String, pub priority: String, pub repeat: Value, pub parent: Option<String> }

fn repeats(r: &Value) -> bool { !matches!(s(r, "mode"), "" | "none") }
pub fn create_task(d: &mut Value, t: NewTask) -> Res<String> {
    if t.title.trim().is_empty() { return Err("Task title cannot be empty.".into()); }
    let id = new_id("task");
    let mut goal = goal_id(d);
    let mut due = if t.due.is_empty() { ymd(today()) } else { t.due };
    if let Some(p) = &t.parent {
        let p = task(d, p).ok_or("That task no longer exists.")?;
        goal = s(p, "goalId").into();
        due = s(p, "dueDate").into();
    }
    let mut v = json!({"id": id, "goalId": goal, "title": t.title.trim(), "notes": t.notes, "dueDate": due, "status": "open",
        "priority": if t.priority.is_empty() { "medium" } else { &t.priority }, "createdAt": now_iso(), "completedAt": null});
    if let Some(p) = t.parent { v["parentId"] = json!(p); }
    if repeats(&t.repeat) { v["repeat"] = t.repeat; }
    arr_mut(d, "tasks").push(v);
    Ok(id)
}
pub fn update_task(d: &mut Value, id: &str, n: NewTask) -> Res {
    if n.title.trim().is_empty() { return Err("Task title cannot be empty.".into()); }
    let t = task_mut(d, id)?;
    t["title"] = json!(n.title.trim());
    t["notes"] = json!(n.notes);
    t["priority"] = json!(n.priority);
    let o = t.as_object_mut().unwrap();
    o.remove("spawnedNext");
    if repeats(&n.repeat) { o.insert("repeat".into(), n.repeat); } else { o.remove("repeat"); }
    set_due(d, id, &n.due)
}
pub fn set_due(d: &mut Value, id: &str, due: &str) -> Res {
    let t = task_mut(d, id)?;
    t["dueDate"] = json!(due);
    if !t["parentId"].is_string() {
        for x in arr_mut(d, "tasks") { if s(x, "parentId") == id && !done(x) { x["dueDate"] = json!(due); } }
    }
    Ok(())
}

pub fn next_occurrence(due: NaiveDate, r: &Value, now: NaiveDate) -> Option<NaiveDate> {
    match s(r, "mode") {
        "daily" => {
            let n = r["everyN"].as_i64().unwrap_or(1).max(1);
            let mut c = add(due, n);
            while c < now { c = add(c, n); }
            Some(c)
        }
        "weekly" => {
            let mut days: Vec<i64> = arr(r, "daysOfWeek").iter().filter_map(Value::as_i64).collect();
            days.sort();
            let dow = due.weekday().num_days_from_sunday() as i64;
            (0..8).flat_map(|w| days.iter().map(move |x| add(due, w * 7 + x - dow))).find(|c| *c > due)
        }
        "monthly" => {
            let mut dates: Vec<i64> = arr(r, "dates").iter().filter_map(Value::as_i64).filter(|n| *n != 0).collect();
            dates.sort_by_key(|a| if *a < 0 { 40 + a } else { *a });
            (1..=24).find_map(|mo| {
                let m = shift_month(due, mo);
                let last = month_len(m.year(), m.month()) as i64;
                dates.iter().map(|sp| if *sp < 0 { (last + sp + 1).max(1) } else { (*sp).min(last) }).map(|x| add(m, x - 1)).find(|c| *c > due)
            })
        }
        _ => None,
    }
}
/// Ticks or unticks. A repeating task makes its next copy (with its subtasks) once.
pub fn toggle_task(d: &mut Value, id: &str) -> Res<bool> {
    let t = task(d, id).ok_or("That task no longer exists.")?.clone();
    if done(&t) {
        let t = task_mut(d, id)?;
        t["status"] = json!("open");
        t["completedAt"] = Value::Null;
        return Ok(false);
    }
    if subs(d, id).iter().any(|x| !done(x)) { return Err("Finish its subtasks first.".into()); }
    let m = task_mut(d, id)?;
    m["status"] = json!("done");
    m["completedAt"] = json!(now_iso());
    if repeats(&t["repeat"]) && t["spawnedNext"].as_bool() != Some(true) && !t["parentId"].is_string() {
        if let Some(next) = next_occurrence(day(s(&t, "dueDate")), &t["repeat"], today()) {
            m["spawnedNext"] = json!(true);
            let kids: Vec<Value> = subs(d, id).into_iter().cloned().collect();
            let nid = new_id("task");
            let copy = |x: &Value, id: &str| json!({"id": id, "goalId": x["goalId"], "title": x["title"], "notes": s(x, "notes"), "dueDate": ymd(next),
                "status": "open", "priority": x["priority"], "createdAt": now_iso(), "completedAt": null});
            let mut c = copy(&t, &nid);
            c["repeat"] = t["repeat"].clone();
            let list = arr_mut(d, "tasks");
            list.push(c);
            for k in kids { let mut c = copy(&k, &new_id("task")); c["parentId"] = json!(nid); list.push(c); }
        }
    }
    Ok(true)
}
pub fn trash_task(d: &mut Value, id: &str) {
    let at = now_iso();
    for t in arr_mut(d, "tasks") { if (s(t, "id") == id || s(t, "parentId") == id) && !trashed(t) { t["deletedAt"] = json!(at); } }
}
pub fn restore_task(d: &mut Value, id: &str) {
    let Some(t) = task(d, id).cloned() else { return };
    let (at, parent) = (s(&t, "deletedAt").to_string(), s(&t, "parentId").to_string());
    for x in arr_mut(d, "tasks") {
        let hit = s(x, "id") == id || (s(x, "parentId") == id && s(x, "deletedAt") == at) || (!parent.is_empty() && s(x, "id") == parent);
        if hit { x.as_object_mut().unwrap().remove("deletedAt"); }
    }
}
pub fn purge_task(d: &mut Value, id: &str) { arr_mut(d, "tasks").retain(|t| s(t, "id") != id && s(t, "parentId") != id); }
pub fn empty_trash(d: &mut Value) {
    let gone: Vec<String> = mine(d).filter(|t| trashed(t)).map(|t| s(t, "id").to_string()).collect();
    arr_mut(d, "tasks").retain(|t| !gone.iter().any(|g| g == s(t, "id") || g == s(t, "parentId")));
}
pub fn describe_repeat(r: &Value, sow: u32) -> String {
    match s(r, "mode") {
        "daily" => { let n = r["everyN"].as_i64().unwrap_or(1); if n > 1 { format!("Every {n} days") } else { "Daily".into() } }
        "weekly" => {
            let mut v: Vec<u64> = arr(r, "daysOfWeek").iter().filter_map(Value::as_u64).collect();
            v.sort_by_key(|x| (x + 7 - sow as u64) % 7);
            format!("Weekly · {}", v.iter().map(|x| ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][*x as usize % 7]).collect::<Vec<_>>().join(", "))
        }
        "monthly" => format!("Monthly · {}", arr(r, "dates").iter().filter_map(Value::as_i64).map(|x| match x { -1 => "last day".into(), x if x < 0 => format!("{} days from end", -x), x => ordinal(x) }).collect::<Vec<_>>().join(", ")),
        _ => String::new(),
    }
}
fn ordinal(n: i64) -> String { format!("{n}{}", match (n % 10, n % 100) { (_, 11..=13) => "th", (1, _) => "st", (2, _) => "nd", (3, _) => "rd", _ => "th" }) }
pub fn due_text(k: &str) -> String {
    let (d, t) = (day(k), today());
    match (d - t).num_days() { 0 => "Today".into(), 1 => "Tomorrow".into(), -1 => "Yesterday".into(), _ if d.year() == t.year() => d.format("%-d %b").to_string(), _ => d.format("%-d %b %Y").to_string() }
}

// ───────── events, locks, rules ─────────
pub fn create_event(d: &mut Value, title: &str, notes: &str, date: &str, icon: &str, color: &str) -> Res {
    if title.trim().is_empty() { return Err("Event title cannot be empty.".into()); }
    let g = goal_id(d);
    arr_mut(d, "events").push(json!({"id": new_id("event"), "goalId": g, "title": title.trim(), "notes": notes, "date": date, "icon": icon, "color": color, "createdAt": now_iso()}));
    Ok(())
}
pub fn day_events<'a>(d: &'a Value, k: &str) -> Vec<&'a Value> { let g = s(d, "activeGoalId"); arr(d, "events").iter().filter(|e| s(e, "goalId") == g && s(e, "date") == k).collect() }
pub fn remove(d: &mut Value, list: &str, id: &str) { arr_mut(d, list).retain(|x| s(x, "id") != id); }
pub fn add_lock(d: &mut Value, app: &str, tags: &str) -> Res {
    if app.trim().is_empty() || tags.trim().is_empty() { return Err("Add an app and at least one tag.".into()); }
    let l = arr_mut(d, "customLocks");
    l.push(json!({"id": new_id("lock"), "appName": app.trim(), "keyword": tags.trim()}));
    l.sort_by_key(|x| s(x, "appName").to_lowercase());
    Ok(())
}
pub fn rule<'a>(d: &'a Value, app: &str) -> &'a str { match d["appRules"][s(d, "activeGoalId")][app].as_str() { Some(r @ ("productive" | "unproductive")) => r, _ => "neutral" } }
pub fn set_rule(d: &mut Value, app: &str, r: &str) {
    let g = goal_id(d);
    if !d["appRules"].is_object() { d["appRules"] = json!({}); }
    if !d["appRules"][&g].is_object() { d["appRules"][&g] = json!({}); }
    let o = d["appRules"][&g].as_object_mut().unwrap();
    if r == "neutral" { o.remove(app); } else { o.insert(app.into(), json!(r)); }
}

// ───────── usage ─────────
#[derive(Clone, Debug, PartialEq)]
pub struct AppUse { pub name: String, pub sec: f64, pub cat: Cat }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cat { Productive, Unproductive, Neutral }
#[derive(Clone, Debug, Default)]
pub struct Usage { pub apps: Vec<AppUse>, pub total: f64, pub productive: f64, pub unproductive: f64 }
impl Usage { pub fn score(&self) -> f64 { if self.total > 0.0 { self.productive / self.total * 100.0 } else { 0.0 } } }
/// One parsed session: start and end in ms, and which app.
#[derive(Clone, Copy, Debug)]
pub struct Seg { pub a: i64, pub b: i64, pub app: u32 }
/// The usage history parsed once, so drawing a chart never touches text dates.
#[derive(Default)]
pub struct History { pub segs: Vec<Seg>, pub names: Vec<String>, months: Vec<(NaiveDate, u32, f64)> }
impl History {
    pub fn parse(d: &Value) -> History {
        let mut h = History::default();
        let mut idx: HashMap<String, u32> = HashMap::new();
        let mut id = |names: &mut Vec<String>, n: &str| *idx.entry(n.to_string()).or_insert_with(|| { names.push(n.to_string()); names.len() as u32 - 1 });
        for x in arr(d, "usageSegments") {
            let Some(a) = parse_date(&x["start"]) else { continue };
            let dur = x["durationSeconds"].as_f64().unwrap_or(0.0);
            if dur <= 0.0 { continue }
            let app = id(&mut h.names, s(x, "appName"));
            h.segs.push(Seg { a: a.timestamp_millis(), b: a.timestamp_millis() + (dur * 1000.0) as i64, app });
        }
        for m in arr(d, "usageMonthly") {
            let k = s(m, "monthKey");
            let (Some(y), Some(mo)) = (k.get(..4).and_then(|x| x.parse().ok()), k.get(5..7).and_then(|x| x.parse().ok())) else { continue };
            let app = id(&mut h.names, s(m, "appName"));
            h.months.push((month_first(y, mo), app, m["durationSeconds"].as_f64().unwrap_or(0.0)));
        }
        h
    }
    /// Time per app inside [from, to). A session across the edge counts only its part inside.
    pub fn usage(&self, d: &Value, from: DateTime<Local>, to: DateTime<Local>) -> Usage {
        let (f, e) = (from.timestamp_millis(), to.timestamp_millis());
        let mut sec = vec![0f64; self.names.len()];
        for x in &self.segs { let o = x.b.min(e) - x.a.max(f); if o > 0 { sec[x.app as usize] += o as f64 / 1000.0; } }
        for (m, app, v) in &self.months { if midnight(*m) >= from && midnight(shift_month(*m, 1)) <= to { sec[*app as usize] += v; } }
        let mut u = Usage::default();
        for (i, v) in sec.into_iter().enumerate() {
            if v <= 0.0 { continue }
            let cat = match rule(d, &self.names[i]) { "productive" => Cat::Productive, "unproductive" => Cat::Unproductive, _ => Cat::Neutral };
            u.total += v;
            match cat { Cat::Productive => u.productive += v, Cat::Unproductive => u.unproductive += v, _ => {} }
            u.apps.push(AppUse { name: self.names[i].clone(), sec: v, cat });
        }
        u.apps.sort_by(|a, b| b.sec.total_cmp(&a.sec));
        u
    }
    /// Minutes per bucket for each kind of app: [productive, unproductive, neutral].
    pub fn buckets(&self, d: &Value, edges: &[DateTime<Local>]) -> Vec<[f64; 3]> {
        let cats: Vec<usize> = self.names.iter().map(|n| match rule(d, n) { "productive" => 0, "unproductive" => 1, _ => 2 }).collect();
        let e: Vec<i64> = edges.iter().map(|x| x.timestamp_millis()).collect();
        let mut out = vec![[0.0; 3]; e.len().saturating_sub(1)];
        for x in &self.segs {
            let first = e.partition_point(|v| *v <= x.a).saturating_sub(1);
            for i in first..out.len() {
                if e[i] >= x.b { break }
                let o = x.b.min(e[i + 1]) - x.a.max(e[i]);
                if o > 0 { out[i][cats[x.app as usize]] += o as f64 / 60000.0; }
            }
        }
        for (m, app, v) in &self.months {
            let (a, b) = (midnight(*m).timestamp_millis(), midnight(shift_month(*m, 1)).timestamp_millis());
            if let Some(i) = (0..out.len()).find(|i| e[*i] <= a && e[*i + 1] >= b) { out[i][cats[*app as usize]] += v / 60.0; }
        }
        out
    }
}
pub const RANGES: [(&str, &str); 8] = [("hour", "Last hour"), ("6h", "Last 6 hours"), ("today", "Today"), ("yesterday", "Yesterday"), ("week", "Last week"), ("month", "Last month"), ("year", "Last year"), ("5y", "Last 5 years")];
/// Bucket edges and a label per bucket for a range name.
pub fn range_edges(key: &str, now: DateTime<Local>) -> (Vec<DateTime<Local>>, Vec<String>) {
    let t = now.date_naive();
    let steps = |from: DateTime<Local>, mins: i64, n: i64, f: &str| { let e: Vec<_> = (0..=n).map(|i| from + Duration::minutes(i * mins)).collect(); let l = e[..n as usize].iter().map(|x| x.format(f).to_string()).collect(); (e, l) };
    let days = |n: i64, f: &str| { let e: Vec<_> = (0..=n).map(|i| midnight(add(t, 1 - n + i))).collect(); let l = e[..n as usize].iter().map(|x| x.format(f).to_string()).collect(); (e, l) };
    let months = |n: i32, step: i32, f: &str| { let e: Vec<_> = (0..=n / step).map(|i| midnight(shift_month(t, 1 - n + i * step))).collect(); let l = e[..e.len() - 1].iter().map(|x| x.format(f).to_string()).collect(); (e, l) };
    match key {
        "hour" => steps(now - Duration::minutes(60), 5, 12, "%-I:%M"),
        "6h" => steps(now - Duration::hours(6), 15, 24, "%-I:%M"),
        "yesterday" => steps(midnight(add(t, -1)), 60, 24, "%-I %p"),
        "week" => days(7, "%a"),
        "month" => days(30, "%-d %b"),
        "year" => months(12, 1, "%b"),
        "5y" => months(60, 3, "%b %y"),
        _ => steps(midnight(t), 60, 24, "%-I %p"),
    }
}
pub fn dur(sec: f64) -> String {
    let t = sec.max(0.0).round() as i64;
    match (t / 3600, t % 3600 / 60, t % 60) { (0, 0, s) => format!("{s}s"), (0, m, _) => format!("{m}m"), (h, 0, _) => format!("{h}h"), (h, m, _) => format!("{h}h {m}m") }
}

// ───────── songs ─────────
pub const OFFLINE: &str = "offline-playlist";
pub fn audio(d: &Value) -> &Value { &d["lockIn"]["audio"] }
pub fn track<'a>(d: &'a Value, id: &str) -> Option<&'a Value> { arr(audio(d), "tracks").iter().find(|t| s(t, "id") == id) }
pub fn track_mut<'a>(d: &'a mut Value, id: &str) -> Option<&'a mut Value> { arr_mut(&mut d["lockIn"]["audio"], "tracks").iter_mut().find(|t| s(t, "id") == id) }
/// The library playlist always lists every song, newest first; custom ones drop missing songs.
pub fn sync_audio(d: &mut Value) {
    let a = &mut d["lockIn"]["audio"];
    let ids: Vec<Value> = arr(a, "tracks").iter().map(|t| t["id"].clone()).collect();
    let pls = arr_mut(a, "playlists");
    if !pls.iter().any(|p| s(p, "id") == OFFLINE) {
        pls.insert(0, json!({"id": OFFLINE, "name": "Offline playlist", "kind": "offline", "system": true, "imageDataUrl": "", "imageAssetPath": "", "createdAt": now_iso(), "trackIds": []}));
    }
    for p in pls.iter_mut() {
        if s(p, "id") == OFFLINE { p["trackIds"] = json!(ids); } else { arr_mut(p, "trackIds").retain(|t| ids.contains(t)); }
    }
    let names: Vec<String> = pls.iter().map(|p| s(p, "id").to_string()).collect();
    let cur = s_of(&d["lockIn"]["audio"]["activePlaylistId"]);
    if !names.iter().any(|n| n == cur) { d["lockIn"]["audio"]["activePlaylistId"] = json!(OFFLINE); }
    if !ids.contains(&d["lockIn"]["audio"]["activeTrackId"]) { d["lockIn"]["audio"]["activeTrackId"] = json!(""); d["lockIn"]["audio"]["currentTimeSeconds"] = json!(0); }
}
fn s_of(v: &Value) -> &str { v.as_str().unwrap_or("") }
pub fn playlist<'a>(d: &'a Value, id: &str) -> Option<&'a Value> { arr(audio(d), "playlists").iter().find(|p| s(p, "id") == id) }
pub fn playlist_tracks<'a>(d: &'a Value, id: &str) -> Vec<&'a Value> { playlist(d, id).map(|p| arr(p, "trackIds").iter().filter_map(|t| track(d, t.as_str()?)).collect()).unwrap_or_default() }
pub fn add_track(d: &mut Value, t: Value) { arr_mut(&mut d["lockIn"]["audio"], "tracks").insert(0, t); sync_audio(d); }
/// Drops a song everywhere; returns its files.
pub fn remove_track(d: &mut Value, id: &str) -> Vec<String> {
    let files = track(d, id).map(|t| ["assetPath", "thumbAssetPath", "videoAssetPath"].iter().map(|k| s(t, k).to_string()).filter(|p| !p.is_empty()).collect()).unwrap_or_default();
    arr_mut(&mut d["lockIn"]["audio"], "tracks").retain(|t| s(t, "id") != id);
    sync_audio(d);
    files
}
pub fn create_playlist(d: &mut Value, name: &str) -> String {
    let id = new_id("playlist");
    let name: String = name.trim().chars().take(64).collect();
    arr_mut(&mut d["lockIn"]["audio"], "playlists").push(json!({"id": id, "name": if name.is_empty() { "New playlist" } else { &name }, "kind": "custom", "system": false, "imageDataUrl": "", "imageAssetPath": "", "createdAt": now_iso(), "trackIds": []}));
    id
}
pub fn playlist_mut<'a>(d: &'a mut Value, id: &str) -> Option<&'a mut Value> { arr_mut(&mut d["lockIn"]["audio"], "playlists").iter_mut().find(|p| s(p, "id") == id && p["system"] != json!(true)) }
pub fn delete_playlist(d: &mut Value, id: &str) { arr_mut(&mut d["lockIn"]["audio"], "playlists").retain(|p| s(p, "id") != id || p["system"] == json!(true)); sync_audio(d); }
pub fn in_playlist(d: &mut Value, pl: &str, tr: &str, on: bool) {
    if let Some(p) = playlist_mut(d, pl) { let l = arr_mut(p, "trackIds"); l.retain(|t| t != tr); if on { l.push(json!(tr)); } }
}
/// The song after (or before) `cur`; None stops at the end of the list.
pub fn step_track(ids: &[String], cur: &str, by: i64, mode: &str, auto: bool, rnd: u64) -> Option<String> {
    if ids.is_empty() { return None; }
    let i = ids.iter().position(|t| t == cur);
    if auto && mode == "track" { return Some(cur.to_string()); }
    if mode == "shuffle" && ids.len() > 1 {
        let k = (rnd % (ids.len() as u64 - 1)) as usize;
        return Some(ids[match i { Some(i) if k >= i => k + 1, _ => k }].clone());
    }
    let Some(i) = i else { return Some(ids[0].clone()) };
    let n = i as i64 + by;
    if auto && mode == "off" && n >= ids.len() as i64 { return None; }
    Some(ids[n.rem_euclid(ids.len() as i64) as usize].clone())
}
pub fn clock(sec: f64) -> String { let t = sec.max(0.0) as i64; if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, t % 3600 / 60, t % 60) } else { format!("{}:{:02}", t / 60, t % 60) } }

/// Lock-in timer controls.
pub fn timer_set(d: &mut Value, secs: i64) {
    let secs = secs.clamp(1, 359_999);
    d["lockIn"]["timer"] = json!({"durationSeconds": secs, "remainingSeconds": secs, "isRunning": false, "startedAt": null, "endsAt": null, "completedAt": null});
}
pub fn timer_toggle(d: &mut Value) {
    let now = Utc::now();
    lockin_data::store::refresh_timer(d, now);
    let t = &mut d["lockIn"]["timer"];
    if t["isRunning"] == json!(true) {
        t["isRunning"] = json!(false); t["startedAt"] = Value::Null; t["endsAt"] = Value::Null;
    } else {
        let mut rem = t["remainingSeconds"].as_i64().unwrap_or(0);
        if rem <= 0 { rem = t["durationSeconds"].as_i64().unwrap_or(1500); }
        t["remainingSeconds"] = json!(rem);
        t["isRunning"] = json!(true);
        t["startedAt"] = json!(now_iso());
        t["endsAt"] = json!((now + Duration::seconds(rem)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true));
        t["completedAt"] = Value::Null;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lockin_data::store::default_data;
    fn d() -> Value { let mut d = default_data(); d["tasks"] = json!([]); d["events"] = json!([]); d }
    fn mk(d: &mut Value, title: &str) -> String { create_task(d, NewTask { title: title.into(), ..Default::default() }).unwrap() }

    #[test]
    fn parent_waits_for_subtasks_and_repeat_spawns_once() {
        let mut d = d();
        let p = create_task(&mut d, NewTask { title: "Edit".into(), repeat: json!({"mode": "daily", "everyN": 1}), ..Default::default() }).unwrap();
        let c = create_task(&mut d, NewTask { title: "Cut".into(), parent: Some(p.clone()), ..Default::default() }).unwrap();
        assert_eq!(toggle_task(&mut d, &p).unwrap_err(), "Finish its subtasks first.");
        assert!(toggle_task(&mut d, &c).unwrap());
        assert!(toggle_task(&mut d, &p).unwrap());
        assert_eq!(arr(&d, "tasks").len(), 4, "the next copy brings its subtask");
        let next = tops(&d).find(|t| !done(t)).unwrap();
        assert_eq!(s(next, "dueDate"), ymd(add(today(), 1)));
        assert_eq!(subs(&d, s(next, "id")).len(), 1);
        toggle_task(&mut d, &p).unwrap(); toggle_task(&mut d, &p).unwrap();
        assert_eq!(arr(&d, "tasks").len(), 4, "ticking again makes no second copy");
    }
    #[test]
    fn repeat_dates() {
        let n = |d: &str, r: Value| next_occurrence(day(d), &r, day("2026-01-01")).map(ymd);
        assert_eq!(n("2026-12-26", json!({"mode": "weekly", "daysOfWeek": [1, 3]})).unwrap(), "2026-12-28");
        assert_eq!(n("2026-12-28", json!({"mode": "weekly", "daysOfWeek": [1]})).unwrap(), "2027-01-04");
        assert_eq!(n("2027-01-31", json!({"mode": "monthly", "dates": [-1]})).unwrap(), "2027-02-28");
        assert_eq!(n("2026-12-15", json!({"mode": "monthly", "dates": [15, 1]})).unwrap(), "2027-01-01");
        assert_eq!(next_occurrence(day("2026-12-01"), &json!({"mode": "daily", "everyN": 3}), day("2026-12-26")).map(ymd).unwrap(), "2026-12-28");
        assert!(n("2026-12-15", json!({"mode": "weekly", "daysOfWeek": []})).is_none());
    }
    #[test]
    fn tabs_split_by_date() {
        let mut d = d();
        for (t, k) in [("late", -2), ("now", 0), ("tm", 1)] { let id = mk(&mut d, t); set_due(&mut d, &id, &ymd(add(today(), k))).unwrap(); }
        let names = |d: &Value, k: &str| tab_list(d, k).iter().map(|t| s(t, "title").to_string()).collect::<Vec<_>>();
        assert_eq!(names(&d, "today"), ["late", "now"]);
        assert_eq!(names(&d, "tomorrow"), ["tm"]);
        assert_eq!(tab_count(&d, "all"), 3);
        let id = s(tab_list(&d, "tomorrow")[0], "id").to_string();
        trash_task(&mut d, &id);
        assert_eq!((tab_count(&d, "all"), tab_count(&d, "deleted")), (2, 1));
        restore_task(&mut d, &id);
        assert_eq!((tab_count(&d, "all"), tab_count(&d, "deleted")), (3, 0));
        trash_task(&mut d, &id); empty_trash(&mut d);
        assert_eq!(arr(&d, "tasks").len(), 2);
    }
    #[test]
    fn trash_keeps_a_subtask_with_its_parent() {
        let mut d = d();
        let p = mk(&mut d, "p");
        create_task(&mut d, NewTask { title: "c".into(), parent: Some(p.clone()), ..Default::default() }).unwrap();
        trash_task(&mut d, &p);
        assert_eq!(tab_list(&d, "deleted").len(), 1);
        restore_task(&mut d, &p);
        assert_eq!(subs(&d, &p).len(), 1);
    }
    #[test]
    fn goals_and_rules() {
        let mut d = d();
        let g = create_goal(&mut d, " Film ").unwrap();
        assert_eq!(s(active_goal(&d).unwrap(), "name"), "Film");
        set_rule(&mut d, "Safari", "unproductive"); assert_eq!(rule(&d, "Safari"), "unproductive");
        set_rule(&mut d, "Safari", "neutral"); assert_eq!(rule(&d, "Safari"), "neutral");
        mk(&mut d, "x"); move_goal(&mut d, &g, -1); assert_eq!(s(&d["goals"][3], "id"), g);
        delete_goal(&mut d, &g).unwrap();
        assert!(arr(&d, "tasks").is_empty() && goal(&d, &goal_id(&d)).is_some());
        while arr(&d, "goals").len() > 1 { let id = s(&d["goals"][0], "id").to_string(); delete_goal(&mut d, &id).unwrap(); }
        let id = goal_id(&d); assert!(delete_goal(&mut d, &id).is_err());
    }
    #[test]
    fn usage_cuts_sessions_at_the_edges() {
        let mut d = d();
        let t0 = midnight(today());
        d["usageSegments"] = json!([{"appName": "Blender", "start": (t0 - Duration::minutes(30)).to_rfc3339(), "durationSeconds": 3600}, {"appName": "Safari", "start": (t0 + Duration::minutes(90)).to_rfc3339(), "durationSeconds": 600}]);
        set_rule(&mut d, "Blender", "productive");
        let h = History::parse(&d);
        let u = h.usage(&d, t0, t0 + Duration::hours(24));
        assert_eq!((u.total, u.productive, u.apps[0].name.as_str()), (2400.0, 1800.0, "Blender"));
        assert_eq!(u.score(), 75.0);
        let b = h.buckets(&d, &[t0, t0 + Duration::hours(1), t0 + Duration::hours(2)]);
        assert_eq!(b, vec![[30.0, 0.0, 0.0], [0.0, 0.0, 10.0]]);
        for (k, _) in RANGES { let (e, l) = range_edges(k, Local::now()); assert_eq!(e.len(), l.len() + 1, "{k}"); assert!(e.windows(2).all(|w| w[0] < w[1])); assert!(*e.last().unwrap() >= Local::now() - Duration::hours(24)); }
    }
    #[test]
    fn songs_step_and_loop() {
        let ids: Vec<String> = ["a", "b", "c"].iter().map(|x| x.to_string()).collect();
        let f = |c: &str, by, m: &str, auto| step_track(&ids, c, by, m, auto, 7);
        assert_eq!(f("c", 1, "off", true), None);
        assert_eq!(f("c", 1, "off", false).unwrap(), "a");
        assert_eq!(f("c", 1, "playlist", true).unwrap(), "a");
        assert_eq!(f("b", 1, "track", true).unwrap(), "b");
        assert_eq!(f("b", 1, "track", false).unwrap(), "c");
        assert_eq!(f("a", -1, "off", false).unwrap(), "c");
        for r in 0..20 { assert_ne!(step_track(&ids, "b", 1, "shuffle", true, r).unwrap(), "b"); }
        let mut d = d();
        add_track(&mut d, json!({"id": "t1", "name": "x", "assetPath": "assets/audio/x.m4a"}));
        let p = create_playlist(&mut d, "Mix"); in_playlist(&mut d, &p, "t1", true);
        assert_eq!((playlist_tracks(&d, OFFLINE).len(), playlist_tracks(&d, &p).len()), (1, 1));
        assert_eq!(remove_track(&mut d, "t1"), ["assets/audio/x.m4a"]);
        assert!(playlist_tracks(&d, &p).is_empty());
    }
    #[test]
    fn timer_runs_pauses_and_finishes() {
        let mut d = d();
        timer_set(&mut d, 90); timer_toggle(&mut d);
        assert_eq!(d["lockIn"]["timer"]["isRunning"], true);
        assert!(lockin_data::store::refresh_timer(&mut d, Utc::now() + Duration::seconds(91)));
        timer_toggle(&mut d); assert_eq!(d["lockIn"]["timer"]["remainingSeconds"], 90); timer_toggle(&mut d);
        assert_eq!(d["lockIn"]["timer"]["isRunning"], false);
    }
}
