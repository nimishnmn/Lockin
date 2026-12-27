//! Windows over the page: task and event forms, prompts, confirmations, planner analytics.

use super::{calendar, kit::*, settings, tasks, tools};
use crate::{model::{self as m, NewTask, s as st}, state::S, svc::files, theme::T};
use rune::{BackdropBlur, Color, Curve, Easing, El, FileDialogOptions, Spring, TextEdit, Transition, Tx, el, row, col};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::rc::Rc;

pub struct TaskForm { pub id: Option<String>, pub parent: Option<String>, pub title: TextEdit, pub notes: TextEdit, pub due: chrono::NaiveDate, pub prio: String, pub repeat: Value, pub dates: TextEdit, pub pick: Option<chrono::NaiveDate>, pub bad: u32 }
pub struct EventForm { pub title: TextEdit, pub notes: TextEdit, pub date: chrono::NaiveDate, pub icon: &'static str, pub color: &'static str, pub pick: Option<chrono::NaiveDate>, pub bad: u32 }
type Ask = Rc<dyn Fn(&mut S, &str, &mut Tx) -> bool>;
pub enum Modal {
    Task(Box<TaskForm>), Event(Box<EventForm>),
    Prompt { title: String, label: String, edit: TextEdit, ok: String, f: Ask },
    Confirm { title: String, body: String, ok: String, f: Do },
    Settings(usize), Songs(String), YouTube, Keys, Analytics { span: &'static str, at: chrono::NaiveDate },
}
impl Modal {
    pub fn prompt(title: &str, label: &str, start: &str, ok: &str, f: impl Fn(&mut S, &str, &mut Tx) -> bool + 'static) -> Modal { let mut e = TextEdit::new(start); e.anchor = 0; Modal::Prompt { title: title.into(), label: label.into(), edit: e, ok: ok.into(), f: Rc::new(f) } }
    pub fn confirm(title: impl Into<String>, body: &str, ok: &str, f: impl Fn(&mut S, &mut Tx) + 'static) -> Modal { Modal::Confirm { title: title.into(), body: body.into(), ok: ok.into(), f: act(f) } }
    fn id(&self) -> String { match self { Modal::Task(_) => "task".into(), Modal::Event(_) => "event".into(), Modal::Prompt { title, .. } => format!("prompt-{title}"), Modal::Confirm { title, .. } => format!("confirm-{title}"), Modal::Settings(i) => format!("set-{i}"), Modal::Songs(_) => "songs".into(), Modal::YouTube => "yt".into(), Modal::Keys => "keys".into(), Modal::Analytics { .. } => "ana".into() } }
}

impl S {
    pub fn task_sheet(&mut self, id: Option<&str>, due: Option<chrono::NaiveDate>, _: &mut Tx) { self.sheet_task(id, due) }
    pub fn sheet_task(&mut self, id: Option<&str>, due: Option<chrono::NaiveDate>) {
        let t = id.and_then(|i| m::task(self.d(), i)).cloned();
        let e = Value::Null;
        let v = t.as_ref().unwrap_or(&e);
        let first = if self.page == 2 && self.pref_str("tab", "today") == "tomorrow" { m::add(m::today(), 1) } else { m::today() };
        self.modal = Some(Modal::Task(Box::new(TaskForm {
            id: id.map(String::from), parent: v["parentId"].as_str().map(String::from), title: TextEdit::new(st(v, "title")), notes: TextEdit::new(st(v, "notes")),
            due: if t.is_some() { m::day(st(v, "dueDate")) } else { due.unwrap_or(first) }, prio: if t.is_some() { st(v, "priority").into() } else { "medium".into() },
            dates: TextEdit::new(m::arr(&v["repeat"], "dates").iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")),
            repeat: if v["repeat"].is_object() { v["repeat"].clone() } else { json!({"mode": "none"}) }, pick: None, bad: 0 })));
    }
    pub fn event_sheet(&mut self, date: chrono::NaiveDate) { self.modal = Some(Modal::Event(Box::new(EventForm { title: TextEdit::new(""), notes: TextEdit::new(""), date, icon: "star", color: calendar::COLORS[0], pick: None, bad: 0 }))); }
    pub fn save_task(&mut self, tx: &mut Tx) {
        let Some(Modal::Task(f)) = &mut self.modal else { return };
        if f.title.text.trim().is_empty() { f.bad += 1; return self.wobble(); }
        let mut r = f.repeat.clone();
        match st(&r, "mode") {
            "monthly" => { let d: Vec<i64> = f.dates.text.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|x| x.parse().ok()).filter(|n| *n != 0 && (-28..=31).contains(n)).collect(); r["dates"] = json!(d); if d.is_empty() { r = json!({"mode": "none"}); } }
            "weekly" if m::arr(&r, "daysOfWeek").is_empty() => r = json!({"mode": "none"}),
            _ => {}
        }
        let n = NewTask { title: f.title.text.clone(), notes: f.notes.text.clone(), due: m::ymd(f.due), priority: f.prio.clone(), repeat: r, parent: f.parent.clone() };
        let id = f.id.clone();
        let ok = match &id { Some(id) => self.act(tx, |d| m::update_task(d, id, n)).is_some(), None => self.act(tx, |d| m::create_task(d, n)).is_some() };
        if ok { self.modal = None; self.toast(if id.is_some() { "Task saved" } else { "Task added" }, tx); }
    }
    pub fn save_event(&mut self, tx: &mut Tx) {
        let Some(Modal::Event(f)) = &mut self.modal else { return };
        if f.title.text.trim().is_empty() { f.bad += 1; return self.wobble(); }
        let (a, b, d, i, c) = (f.title.text.clone(), f.notes.text.clone(), m::ymd(f.date), f.icon, f.color);
        if self.act(tx, |v| m::create_event(v, &a, &b, &d, i, c)).is_some() { self.modal = None; }
    }
    fn answer(&mut self, tx: &mut Tx) {
        let Some(Modal::Prompt { edit, f, .. }) = &self.modal else { return };
        let (v, f) = (edit.text.clone(), f.clone());
        if f(self, &v, tx) { self.modal = None; self.save(); }
    }
    /// Choose a picture, square it, store it at `rel`, then `f` records it.
    pub fn pick_picture(&mut self, tx: &mut Tx, rel: String, f: impl Fn(&mut S, &str, &mut Tx) + Send + 'static) {
        let o = FileDialogOptions { title: "Choose a picture".into(), ..Default::default() }.filter("Pictures", &["png", "jpg", "jpeg", "webp", "heic"]);
        crate::pick::one(tx, o, move |s, src, _| {
            let Some(dst) = s.store.resolve(&rel) else { return };
            crate::state::job(move || files::square_image(&src, &dst), move |s, r, tx| match r { Ok(()) => { s.restamp(&rel); f(s, &rel, tx); s.save(); } Err(e) => s.oops(e, tx) });
        });
    }
    pub fn pick_file(&mut self, tx: &mut Tx, title: &str, kind: &str, ext: &[&str], f: impl Fn(&mut S, PathBuf, &mut Tx) + Send + 'static) {
        let o = FileDialogOptions { title: title.into(), ..Default::default() }.filter(kind, ext);
        crate::pick::one(tx, o, f);
    }
}

pub fn view(s: &S, t: &T, w: f32, h: f32) -> Option<El> {
    let md = s.modal.as_ref()?;
    let id = md.id();
    let (body, wide): (El, f32) = match md {
        Modal::Task(f) => (task(s, t, f), 480.0),
        Modal::Event(f) => (event(s, t, f), 440.0),
        Modal::Prompt { title, label, edit, ok, .. } => (col().w_full().gap(14.0).child(tx(title.clone(), t.d(21.0, 600.0), t.text))
            .child(input(t, "prompt", edit, label, |s| match &mut s.modal { Some(Modal::Prompt { edit, .. }) => Some(edit), _ => None }).autofocus().on_submit(|s: &mut S, tx: &mut Tx| s.answer(tx)))
            .child(foot(t, ok, "check", |s, tx| s.answer(tx))), 400.0),
        Modal::Confirm { title, body, ok, f } => { let f = f.clone(); (col().w_full().gap(12.0).child(tx(title.clone(), t.d(20.0, 600.0), t.text).wrap()).child(tx(body.clone(), t.f(13.5, 450.0), t.muted).wrap()).child(row().w_full().pt(6.0).gap(10.0).justify_end().child(btn(t, "no", "", "Cancel", false, |s, _| s.modal = None))
            .child(press(row().key("yes").h(36.0).px(16.0).radius(18.0).center().fill(Color::srgb(0xe5484d)).child(tx(ok.clone(), t.f(13.0, 650.0), Color::WHITE)), ok, move |s, tx| { s.modal = None; f(s, tx); s.save(); }))), 400.0) }
        Modal::Settings(i) => settings::window(s, t, *i),
        Modal::Songs(p) => (tools::song_picker(s, t, p), 480.0), Modal::YouTube => (tools::youtube(s, t), 500.0),
        Modal::Keys => (col().w_full().gap(20.0).child(tx("Shortcuts", t.d(22.0, 600.0), t.text)).child(settings::shortcuts(t, w > 760.0)), 800.0),
        Modal::Analytics { span, at } => (calendar::analytics(s, t, span, *at), 720.0),
    };
    let e = edge();
    let wide = wide.min(w - if phone() { 20.0 } else { 32.0 } - 2.0 * e.side);
    let boxx = floating(t, 28.0).key(format!("sheet-{id}")).role("dialog").w(wide).max_h(h - 48.0 - e.top - e.low.max(e.keys)).hit().on_press(|_: &mut S| {})
        .child(scroll_fit(&format!("sheet-{id}-in")).child(col().w_full().padding(if phone() { 20.0 } else { 26.0 }).child(body)))
        .child(ghost_btn(t, "close", "x", "Close", 32.0, t.muted, |s, _| s.shut_modal()).pin(None, Some(16.0), Some(16.0), None))
        .transition(if t.calm { Transition::opacity() } else { pop(Transition::scale(0.94).combined(Transition::offset(0.0, 18.0))) }).transition_motion(Spring::new(0.44, 0.2), Curve::tween(0.16, Easing::EASE_IN));
    let dim = el().key(format!("dim-{id}")).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(Color::BLACK.alpha(if t.dark { 0.42 } else { 0.24 })).transition(Transition::opacity());
    let dim = if t.calm { dim } else { dim.backdrop_blur(BackdropBlur::new(7.0)) };
    Some(el().key(format!("modal-{id}")).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).transition(Transition::none()).child(dim).child(still(row().pin(Some(0.0), Some(e.top), Some(0.0), Some(e.low.max(e.keys))).center().motion(SNAP)).child(boxx)).modal_tx(true, |s: &mut S, _: &mut Tx| s.shut_modal()))
}
pub fn foot(t: &T, label: &str, ic: &str, f: impl Fn(&mut S, &mut Tx) + 'static) -> El { row().w_full().pt(8.0).justify_end().child(btn(t, "save", ic, label, true, f)) }
fn label(t: &T, s: &str) -> El { tx(s, t.f(12.0, 600.0), t.muted) }
/// ‹ Thu, 26 Dec 2026 › with a month picker underneath.
fn dater(t: &T, d: chrono::NaiveDate, pick: Option<chrono::NaiveDate>, sow: u32, set: impl Fn(&mut S, chrono::NaiveDate) + Clone + 'static, open: impl Fn(&mut S, Option<chrono::NaiveDate>) + Clone + 'static) -> El {
    let (a, b, o, s2, o2) = (set.clone(), set.clone(), open.clone(), set.clone(), open.clone());
    let top = row().w_full().h(42.0).px(5.0).radius(13.0).center_y().fill(t.item).border(1.0, t.line).child(ghost_btn(t, "d-prev", "left", "Day before", 32.0, t.muted, move |s, _| a(s, m::add(d, -1))))
        .child(press(row().key("d-lab").grow(1.0).h_full().center().gap(9.0).child(icon("cal", 15.0, t.ink)).child(tx(d.format("%a, %-d %b %Y").to_string(), t.f(13.5, 600.0), t.text)), "Pick a date", move |s, _| o(s, if pick.is_some() { None } else { Some(m::month_first(chrono::Datelike::year(&d), chrono::Datelike::month(&d))) })))
        .child(ghost_btn(t, "d-next", "right", "Day after", 32.0, t.muted, move |s, _| b(s, m::add(d, 1))));
    let cal = pick.map(|mo| {
        let (o1, o3) = (o2.clone(), o2.clone());
        let first = m::week_start(mo, sow);
        col().w_full().pt(8.0).gap(6.0).child(row().w_full().justify_between().center_y().child(ghost_btn(t, "m-prev", "left", "Month before", 28.0, t.muted, move |s, _| o1(s, Some(m::shift_month(mo, -1))))).child(tx(mo.format("%B %Y").to_string(), t.f(13.0, 650.0), t.text)).child(ghost_btn(t, "m-next", "right", "Month after", 28.0, t.muted, move |s, _| o3(s, Some(m::shift_month(mo, 1))))))
            .child(row().w_full().children((0..7).map(|i| row().grow(1.0).flex_basis(0.0).justify_center().child(tx(m::add(first, i).format("%a").to_string()[..2].to_string(), t.f(10.5, 600.0), t.faint)))))
            .children((0..6).map(|r| row().w_full().children((0..7).map(|c| { let x = m::add(first, r * 7 + c); let on = x == d; let inn = x.format("%m").to_string() == mo.format("%m").to_string(); let (s3, o4) = (s2.clone(), o2.clone());
                row().grow(1.0).flex_basis(0.0).justify_center().child(press(row().key(format!("md-{x}")).size(30.0, 30.0).radius(15.0).center().fill(if on { t.accent } else { Color::TRANSPARENT }).hover_fill(if on { t.accent } else { t.item_hi }).child(tx(x.format("%-d").to_string(), t.f(12.5, 600.0), if on { t.on_accent } else if x == m::today() { t.ink } else if inn { t.text } else { t.faint })), &x.to_string(), move |s, _| { s3(s, x); o4(s, None) })) }))))
    });
    col().w_full().child(top).child(el().w_full().clip_rounded(0.0).animated_height_auto(pick.is_some(), SOFT).children(cal))
}
fn tf(s: &mut S) -> Option<&mut TaskForm> { match &mut s.modal { Some(Modal::Task(f)) => Some(f), _ => None } }
fn ef(s: &mut S) -> Option<&mut EventForm> { match &mut s.modal { Some(Modal::Event(f)) => Some(f), _ => None } }

fn task(s: &S, t: &T, f: &TaskForm) -> El {
    let sow = m::starts_on(s.d());
    let sub = f.parent.is_some();
    let mode = st(&f.repeat, "mode").to_string();
    let title = input(t, "t-title", &f.title, "What needs doing?", |s| tf(s).map(|f| &mut f.title)).autofocus().on_submit(|s: &mut S, tx: &mut Tx| s.save_task(tx));
    let title = if f.bad > 0 { title.live_offset(s.nudge.smooth(WOBBLE)).border(1.0, Color::srgb(crate::theme::BAD)) } else { title };
    let set = |s: &mut S, d| if let Some(f) = tf(s) { f.due = d };
    let quick = |k: &'static str, l: &str, d: chrono::NaiveDate| chip(t, k, l, f.due == d, move |s, _| set(s, d));
    let next = m::add(m::week_start(m::today(), sow), 7);
    let mut c = col().w_full().gap(11.0).child(tx(match (&f.id, sub) { (None, _) => "New task", (_, true) => "Edit subtask", _ => "Edit task" }, t.d(22.0, 600.0), t.text)).child(label(t, "Name")).child(title)
        .child(label(t, "Notes")).child(input(t, "t-notes", &f.notes, "Optional", |s| tf(s).map(|f| &mut f.notes)).on_submit(|s: &mut S, tx: &mut Tx| s.save_task(tx)))
        .child(label(t, "Date")).child(dater(t, f.due, f.pick, sow, set, |s, p| if let Some(f) = tf(s) { f.pick = p })).child(row().gap(8.0).child(quick("q0", "Today", m::today())).child(quick("q1", "Tomorrow", m::add(m::today(), 1))).child(quick("q2", "Next week", next)))
        .child(label(t, "Priority")).child(row().w_full().flex_wrap().gap(8.0).children([("low", "Low"), ("medium", "Medium"), ("high", "High"), ("extreme", "Extreme")].map(|(id, l)| { let on = f.prio == id; let c = tasks::prio_color(id);
            press(row().key(format!("pr-{id}")).h(32.0).px(13.0).gap(7.0).radius(16.0).center().fill(if on { c.alpha(0.2) } else { t.item }).border(1.0, if on { c.alpha(0.7) } else { t.line }).child(el().size(8.0, 8.0).radius(4.0).fill(c)).child(tx(l, t.f(12.5, 600.0), if on { t.text } else { t.muted })), l, move |s, _| if let Some(f) = tf(s) { f.prio = id.into() }).checked(on) })));
    if !sub {
        c = c.child(label(t, "Repeat")).child(row().child(seg(t, "rep", &opts(&[("none", "Never"), ("daily", "Daily"), ("weekly", "Weekly"), ("monthly", "Monthly")]), &mode, |s, v, _| if let Some(f) = tf(s) {
            f.repeat["mode"] = json!(v);
            if v == "daily" && f.repeat["everyN"].is_null() { f.repeat["everyN"] = json!(1); }
            if v == "weekly" && m::arr(&f.repeat, "daysOfWeek").is_empty() { f.repeat["daysOfWeek"] = json!([chrono::Datelike::weekday(&f.due).num_days_from_sunday()]); }
            if v == "monthly" && f.dates.text.is_empty() { f.dates = TextEdit::new(chrono::Datelike::day(&f.due).to_string()); }
        })));
        let extra = match mode.as_str() {
            "daily" => { let n = f.repeat["everyN"].as_i64().unwrap_or(1); Some(stepper(t, "every", format!("Every {n} day{}", if n == 1 { "" } else { "s" }), move |s, by| if let Some(f) = tf(s) { f.repeat["everyN"] = json!((n + by).clamp(1, 365)) })) }
            "weekly" => Some(row().gap(6.0).children((0..7).map(|i| { let d = (sow + i) % 7; let on = m::arr(&f.repeat, "daysOfWeek").contains(&json!(d)); chip(t, &format!("wd-{d}"), ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][d as usize], on, move |s, _| if let Some(f) = tf(s) { let mut v = m::arr(&f.repeat, "daysOfWeek").to_vec(); if on { v.retain(|x| x != &json!(d)) } else { v.push(json!(d)) } f.repeat["daysOfWeek"] = json!(v) }).px(9.0) }))),
            "monthly" => Some(col().w_full().gap(5.0).child(input(t, "t-dates", &f.dates, "1, 15, -1", |s| tf(s).map(|f| &mut f.dates))).child(tx("Days of the month, separated by commas. −1 means the last day.", t.f(11.5, 450.0), t.muted))),
            _ => None,
        };
        c = c.child(el().w_full().animated_height_auto(extra.is_some(), SOFT).children(extra.map(|e| e.key(format!("rx-{mode}")))));
    }
    c.child(foot(t, if f.id.is_some() { "Save" } else { "Add task" }, if f.id.is_some() { "check" } else { "plus" }, |s, tx| s.save_task(tx)))
}
pub fn stepper(t: &T, key: &str, val: String, f: impl Fn(&mut S, i64) + 'static) -> El {
    let f = Rc::new(f); let g = f.clone();
    row().child(row().h(38.0).px(4.0).gap(4.0).radius(19.0).center_y().fill(t.item).border(1.0, t.line).child(ghost_btn(t, &format!("{key}-dn"), "minus", "Less", 30.0, t.muted, move |s, _| f(s, -1))).child(row().min_w(64.0).justify_center().child(tx(val, t.f(13.0, 600.0), t.text))).child(ghost_btn(t, &format!("{key}-up"), "plus", "More", 30.0, t.muted, move |s, _| g(s, 1))))
}
fn event(s: &S, t: &T, f: &EventForm) -> El {
    let title = input(t, "e-title", &f.title, "What's happening?", |s| ef(s).map(|f| &mut f.title)).autofocus().on_submit(|s: &mut S, tx: &mut Tx| s.save_event(tx));
    let title = if f.bad > 0 { title.live_offset(s.nudge.smooth(WOBBLE)).border(1.0, Color::srgb(crate::theme::BAD)) } else { title };
    let c = crate::theme::hex(f.color).unwrap_or(t.accent);
    col().w_full().gap(11.0).child(tx("New event", t.d(22.0, 600.0), t.text)).child(label(t, "Title")).child(title).child(label(t, "Notes")).child(input(t, "e-notes", &f.notes, "Optional", |s| ef(s).map(|f| &mut f.notes)).on_submit(|s: &mut S, tx: &mut Tx| s.save_event(tx)))
        .child(label(t, "Date")).child(dater(t, f.date, f.pick, m::starts_on(s.d()), |s, d| if let Some(f) = ef(s) { f.date = d }, |s, p| if let Some(f) = ef(s) { f.pick = p })).child(label(t, "Icon and colour"))
        .child((if phone() { row().flex_wrap() } else { row() }).w_full().gap(8.0).center_y().children(["star", "flag", "bell", "heart"].map(|i| { let on = f.icon == i; press(row().key(format!("ei-{i}")).size(38.0, 38.0).radius(12.0).center().fill(if on { c.alpha(0.22) } else { t.item }).border(1.0, if on { c.alpha(0.8) } else { t.line }).child(icon(i, 17.0, if on { c } else { t.muted })), i, move |s, _| if let Some(f) = ef(s) { f.icon = i }) })).children((!phone()).then(|| el().grow(1.0)))
            .children(calendar::COLORS.map(|h| { let on = f.color == h; let x = crate::theme::hex(h).unwrap(); press(row().key(format!("ec-{h}")).size(26.0, 26.0).radius(13.0).center().border(2.0, if on { t.text } else { Color::TRANSPARENT }).child(el().size(18.0, 18.0).radius(9.0).fill(x)), h, move |s, _| if let Some(f) = ef(s) { f.color = h }) })))
        .child(foot(t, "Add event", "plus", |s, tx| s.save_event(tx)))
}
