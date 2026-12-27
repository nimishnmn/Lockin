//! Calendar: month or week, the chosen day beside it, and planner analytics.

use super::{kit::*, menus::{Item, item}, sheets::Modal, tasks::{check, prio_color}};
use crate::{model::{self as m, NewTask, s as st}, state::S, theme::{BAD, OK, T, WARN, hex}};
use chrono::{Datelike, NaiveDate};
use rune::{Color, Curve, Easing, El, PointerEvent, Spring, Transition, Tx, col, el, row};
use serde_json::json;

pub const COLORS: [&str; 6] = ["#60a5fa", "#f472b6", "#4ade80", "#fbbf24", "#a78bfa", "#f87171"];

impl S {
    pub fn cal_step(&mut self, k: i32) {
        let week = self.pref_str("calMode", "month") == "week";
        let c = &mut self.cal;
        c.dir = k; c.flip += 1;
        c.sel = if week { m::add(c.sel, 7 * k as i64) } else { let f = m::shift_month(m::month_first(c.y, c.m), k); let last = m::month_len(f.year(), f.month()); m::add(f, c.sel.day().min(last) as i64 - 1) };
        (c.y, c.m) = (c.sel.year(), c.sel.month());
    }
    pub fn cal_pick(&mut self, d: NaiveDate) {
        let c = &mut self.cal;
        if (d.year(), d.month()) != (c.y, c.m) { c.dir = if d > c.sel { 1 } else { -1 }; if self.prefs["calMode"] != json!("week") { c.flip += 1; } }
        c.sel = d; (c.y, c.m) = (d.year(), d.month());
    }
    pub fn day_menu(&mut self, d: NaiveDate, x: f32, y: f32, short: bool) {
        let k = m::ymd(d);
        let ts: Vec<_> = m::day_tasks(self.d(), &k).into_iter().cloned().collect();
        let open = ts.iter().filter(|t| !m::done(t)).count();
        let ids = |f: fn(&serde_json::Value) -> bool| ts.iter().filter(|t| f(t)).map(|t| st(t, "id").to_string()).collect::<Vec<_>>();
        let mut v = vec![item("plus", "Add task", move |s, tx| s.task_sheet(None, Some(d), tx)), item("star", "Add event", move |s, _| s.event_sheet(d))];
        if !short {
            let (n, clip, all, todo, k2) = (ts.len(), self.day_clip.len(), ids(|_| true), ids(|t| !m::done(t)), k.clone());
            let copy: Vec<NewTask> = ts.iter().map(|t| NewTask { title: st(t, "title").into(), notes: st(t, "notes").into(), priority: st(t, "priority").into(), repeat: t["repeat"].clone(), ..Default::default() }).collect();
            v.extend([item("chart", "Analytics", |s, _| s.open_analytics()), Item::Line,
                item("copy", if n > 0 { format!("Copy tasks ({n})") } else { "Copy tasks".into() }, move |s, tx| { s.day_clip = copy.clone(); s.toast("Tasks copied", tx); }).off(n == 0),
                item("paste", if clip > 0 { format!("Paste tasks ({clip})") } else { "Paste tasks".into() }, move |s, tx| for mut t in s.day_clip.clone() { t.due = k2.clone(); s.act(tx, |d| m::create_task(d, t)); }).off(clip == 0),
                item("done", "Mark all done", move |s, tx| { let mut left = 0; for i in &todo { if m::toggle_task(&mut s.store.data, i).is_err() { left += 1; } } s.save(); if left > 0 { s.toast(format!("{left} still have open subtasks"), tx); } }).off(open == 0),
                item("trash", "Clear day", move |s, _| { let all = all.clone(); s.modal = Some(Modal::confirm("Clear this day?", "Its tasks move to Deleted, where you can restore them.", "Clear day", move |s, _| for i in &all { m::trash_task(&mut s.store.data, i); })) }).danger().off(n == 0)]);
        }
        self.open_menu(x, y, d.format("%a, %-d %b").to_string(), v);
    }
    pub fn open_analytics(&mut self) { self.modal = Some(Modal::Analytics { span: "month", at: m::month_first(self.cal.y, self.cal.m) }); }
}

pub fn view(s: &S, t: &T, w: f32, h: f32) -> El {
    let (c, sow) = (&s.cal, m::starts_on(s.d()));
    let week = s.pref_str("calMode", "month") == "week";
    let first = if week { m::week_start(c.sel, sow) } else { m::week_start(m::month_first(c.y, c.m), sow) };
    let rows = if week { 1 } else { let off = (m::month_first(c.y, c.m) - first).num_days(); (off as u32 + m::month_len(c.y, c.m)).div_ceil(7) as i64 };
    let label = if week { format!("{} – {}", first.format("%-d %b"), m::add(first, 6).format("%-d %b %Y")) } else { m::month_first(c.y, c.m).format("%B %Y").to_string() };
    let side = w > 1000.0;
    let ctl = row().gap(if w < 480.0 { 5.0 } else { 9.0 }).center_y().child(frost(icon_btn(t, "ana", "chart", "Analytics", 38.0, |s, _| s.open_analytics()), t).border(1.0, t.line)).child(frost(seg(t, "calmode", &opts(&[("month", "Month"), ("week", "Week")]), if week { "week" } else { "month" }, |s, v, _| { s.cal.flip += 1; s.cal.dir = 0; s.set_pref("calMode", json!(v)); }), t))
        .child(frost(row().h(38.0).px(4.0).radius(19.0).center_y(), t).border(1.0, t.line).child(ghost_btn(t, "cal-prev", "left", "Previous", 30.0, t.text, |s, _| s.cal_step(-1)))
            .child(press(row().key("cal-now").min_w(if w < 480.0 { 104.0 } else { 136.0 }).h_full().center().child(tx(label.clone(), t.f(13.0, 650.0), t.text).key(label).transition(Transition::offset(0.0, 8.0 * c.dir as f32).combined(Transition::opacity()))), "Back to today", |s, _| { let d = m::today(); s.cal_pick(d); })).child(ghost_btn(t, "cal-next", "right", "Next", 30.0, t.text, |s, _| s.cal_step(1))));
    let cell_h = if week { (h - 330.0).max(300.0) } else { ((h - 330.0) / rows as f32).clamp(74.0, 150.0) };
    let grid = col().key(format!("grid-{}", c.flip)).w_full().gap(7.0).children((0..rows).map(|r| still(row()).w_full().gap(7.0).children((0..7).map(|i| day(s, t, m::add(first, r * 7 + i), week, cell_h)))))
        .transition(Transition::asymmetric(Transition::offset(60.0 * c.dir as f32, 0.0).combined(Transition::opacity()), Transition::offset(-60.0 * c.dir as f32, 0.0).combined(Transition::opacity()))).transition_motion(Spring::new(0.42, 0.1), Curve::tween(0.15, Easing::EASE_OUT));
    let main = (if side { still(col()).grow(1.0).flex_basis(0.0) } else { still(col()).w_full() }).min_w(0.0).gap(18.0).child(still(row()).w_full().flex_wrap().gap(12.0).justify_between().center_y().child(heading(t, "Calendar", "")).child(ctl))
        .child(rise(card(t).matched("c-3a").w_full().padding(16.0).gap(8.0).child(row().w_full().gap(7.0).children((0..7).map(|i| row().grow(1.0).flex_basis(0.0).justify_center().child(tx(m::add(first, i).format("%a").to_string(), t.f(11.5, 600.0), t.muted))))).child(el().w_full().h(rows as f32 * (cell_h + 7.0) - 7.0).child(grid.pin(Some(0.0), Some(0.0), Some(0.0), None))), 1, t));
    let aside = rise(day_list(s, t), 2, t);
    let body = if side { still(row()).w_full().gap(18.0).items_start().child(main).child(aside.w(312.0).mt(68.0)) } else { still(col()).w_full().gap(18.0).child(main).child(aside.w_full()) };
    scroller("cal-scroll").h_full().child(still(col()).w_full().max_w(1360.0).self_center().px(gutter()).pt(gutter()).pb(below()).child(body))
}
fn day(s: &S, t: &T, d: NaiveDate, week: bool, h: f32) -> El {
    let k = m::ymd(d);
    let (ts, ev) = (m::day_tasks(s.d(), &k), m::day_events(s.d(), &k));
    let (sel, now) = (d == s.cal.sel, d == m::today());
    let out = !week && d.month() != s.cal.m;
    let open: Vec<_> = ts.iter().filter(|x| !m::done(x)).collect();
    let num = row().size(26.0, 26.0).radius(13.0).center().fill(if now { t.accent } else { Color::TRANSPARENT }).child(tx(d.day().to_string(), t.f(13.0, 650.0), if now { t.on_accent } else { t.text }));
    let mut c = mark(col().key(format!("day-{k}")), s, t, &k, 15.0).grow(1.0).flex_basis(0.0).min_w(0.0).h(h).padding(8.0).gap(5.0).hover_scale(1.035).radius(15.0).clip_rounded(15.0).fill(if sel { t.accent.alpha(0.16) } else { t.item }).hover_fill(if sel { t.accent.alpha(0.2) } else { t.item_hi }).border(1.0, if sel { t.accent.alpha(0.75) } else { t.line }).motion(SNAP).opacity(if out { 0.38 } else { 1.0 }).child(num);
    let max = if week { 14 } else { (((h - 44.0) / 20.0) as usize).max(1) };
    let total = ev.len() + ts.len();
    let pill = |c: Color, txt: &str, ic: Option<&str>, dn: bool| { let r = row().w_full().h(18.0).px(6.0).gap(5.0).radius(6.0).center_y().fill(c.alpha(if dn { 0.08 } else { 0.18 })); let r = match ic { Some(i) => r.child(icon(i, 10.0, c)), None => r.child(el().size(5.0, 5.0).radius(2.5).fill(c)) }; let l = line(txt, t.f(10.5, 600.0), if dn { t.muted } else { t.text }); r.child(if dn { l.strike(0, txt.len(), None) } else { l }) };
    let keep = if total > max { max.saturating_sub(1) } else { max };
    c = c.children(ev.iter().map(|e| pill(hex(st(e, "color")).unwrap_or(t.accent), st(e, "title"), Some(match st(e, "icon") { "flag" => "flag", "bell" => "bell", "heart" => "heart", _ => "star" }), false)).chain(ts.iter().map(|x| pill(prio_color(st(x, "priority")), st(x, "title"), None, m::done(x)))).take(keep));
    if total > keep { c = c.child(tx(format!("+{} more", total - keep), t.f(10.5, 600.0), t.muted)); }
    else if !ts.is_empty() && open.is_empty() && h > 90.0 { c = c.child(row().gap(4.0).center_y().child(icon("done", 11.0, Color::srgb(OK))).child(tx("All done", t.f(10.0, 600.0), Color::srgb(OK)))); }
    press(c, &d.format("%A %-d %B").to_string(), move |s, _| s.cal_pick(d)).press_scale(0.98).on_double_press(move |s: &mut S, tx: &mut Tx| s.task_sheet(None, Some(d), tx)).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.day_menu(d, e.window_x, e.window_y, false))
}
fn day_list(s: &S, t: &T) -> El {
    let d = s.cal.sel;
    let k = m::ymd(d);
    let (ts, ev) = (m::day_tasks(s.d(), &k), m::day_events(s.d(), &k));
    let mut l = col().key(format!("dl-{k}")).w_full().gap(6.0).transition(Transition::opacity().combined(slide(10.0)));
    for e in &ev {
        let (id, c) = (st(e, "id").to_string(), hex(st(e, "color")).unwrap_or(t.accent));
        let txt = col().grow(1.0).min_w(0.0).child(line(st(e, "title"), t.f(13.0, 620.0), t.text)).children((!st(e, "notes").is_empty()).then(|| tx(st(e, "notes"), t.f(11.5, 450.0), t.muted).wrap()));
        l = l.child(row().key(format!("ev-{id}")).w_full().px(10.0).py(9.0).gap(10.0).radius(13.0).center_y().fill(c.alpha(0.12)).border(1.0, c.alpha(0.28)).child(icon(match st(e, "icon") { "flag" => "flag", "bell" => "bell", "heart" => "heart", _ => "star" }, 16.0, c)).child(txt).child(ghost_btn(t, &format!("evx-{id}"), "x", "Delete event", 26.0, t.muted, move |s, _| { m::remove(&mut s.store.data, "events", &id); s.save(); })));
    }
    for x in &ts {
        let (a, b, c2) = (st(x, "id").to_string(), st(x, "id").to_string(), st(x, "id").to_string());
        let dn = m::done(x);
        let n = line(st(x, "title"), t.f(13.0, 600.0), if dn { t.muted } else { t.text }).grow(1.0);
        l = l.child(row().key(format!("dt-{a}")).w_full().h(42.0).px(10.0).gap(10.0).radius(13.0).center_y().fill(t.item).hover_fill(t.item_hi).child(check(t, &format!("dck-{a}"), dn, 21.0, prio_color(st(x, "priority")), move |s, tx| s.tick_task(&a, tx))).child(if dn { n.strike(0, st(x, "title").len(), None) } else { n })
            .on_double_press(move |s: &mut S, tx: &mut Tx| s.task_sheet(Some(&b), None, tx)).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.task_menu(&c2, e.window_x, e.window_y)));
    }
    if ts.is_empty() && ev.is_empty() { l = l.child(col().w_full().py(26.0).gap(12.0).items_center().child(icon_w("cal", 34.0, 1.3, t.faint)).child(tx("Nothing planned", t.f(13.0, 550.0), t.muted)).child(row().gap(8.0).child(chip(t, "dl-task", "Add task", false, move |s, tx| s.task_sheet(None, Some(d), tx))).child(chip(t, "dl-event", "Add event", false, move |s, _| s.event_sheet(d))))); }
    card(t).matched("c-3b").padding(18.0).gap(14.0).child(row().w_full().justify_between().center_y().child(col().min_w(0.0).child(tx(d.format("%A").to_string(), t.d(19.0, 600.0), t.text)).child(tx(d.format("%-d %B %Y").to_string(), t.f(12.0, 500.0), t.muted)))
        .child(icon_btn(t, "dl-add", "plus", "Add task or event", 34.0, move |s, _| { let a = s.anchor("dl-add"); s.day_menu(d, a[0] - 180.0, a[1] + a[3] + 6.0, true); }).on_drawn_layout(|s: &mut S, r| { s.anchors.insert("dl-add".into(), r); }))).child(l)
}

pub fn analytics(s: &S, t: &T, span: &'static str, at: NaiveDate) -> El {
    let sow = m::starts_on(s.d());
    let (from, to) = match span { "week" => { let a = m::week_start(at, sow); (a, m::add(a, 7)) } "year" => (m::month_first(at.year(), 1), m::month_first(at.year() + 1, 1)), _ => (m::month_first(at.year(), at.month()), m::shift_month(at, 1)) };
    let title = match span { "week" => format!("{} – {}", from.format("%-d %b"), m::add(to, -1).format("%-d %b %Y")), "year" => from.format("%Y").to_string(), _ => from.format("%B %Y").to_string() };
    let edges: Vec<_> = if span == "year" { (0..=12).map(|i| m::midnight(m::shift_month(from, i))).collect() } else { (0..=(to - from).num_days()).map(|i| m::midnight(m::add(from, i))).collect() };
    let u = s.hist.usage(s.d(), edges[0], *edges.last().unwrap());
    let b = s.hist.buckets(s.d(), &edges);
    let (k0, k1) = (m::ymd(from), m::ymd(to));
    let ts: Vec<_> = m::tops(s.d()).filter(|x| st(x, "dueDate") >= k0.as_str() && st(x, "dueDate") < k1.as_str()).collect();
    let dn = ts.iter().filter(|x| m::done(x)).count();
    let days = b.iter().filter(|v| v.iter().sum::<f64>() > 0.0).count().max(1);
    let go = move |k: i64| move |s: &mut S, _: &mut Tx| s.modal = Some(Modal::Analytics { span, at: match span { "week" => m::add(at, 7 * k), "year" => m::shift_month(at, 12 * k as i32), _ => m::shift_month(at, k as i32) } });
    let max = b.iter().map(|v| v.iter().sum::<f64>()).fold(1.0, f64::max);
    let stat = |l: &str, v: String, c: u32| col().grow(1.0).flex_basis(0.0).min_w(118.0).padding(14.0).gap(4.0).radius(16.0).fill(t.item).border(1.0, t.line).child(tx(l, t.f(11.5, 600.0), t.muted)).child(tx(v, t.d(22.0, 650.0), Color::srgb(c).mix(t.text, 0.35)));
    let bars = row().w_full().h(150.0).gap(if b.len() > 20 { 3.0 } else { 8.0 }).items_end().children(b.iter().enumerate().map(|(i, v)| { let sum: f64 = v.iter().sum(); let p = |x: f64| (x / max * 122.0) as f32;
        col().grow(1.0).flex_basis(0.0).min_w(0.0).gap(6.0).items_center().child(col().w_full().h(p(sum).max(3.0)).radius(5.0).clip_rounded(5.0).fill(t.item_hi).child(el().w_full().h(p(v[1])).fill(Color::srgb(BAD))).child(el().w_full().h(p(v[2])).fill(t.muted.alpha(0.5))).child(el().w_full().h(p(v[0])).fill(Color::srgb(OK))).transition(Transition::reveal(rune::Edge::Bottom)).enter_delay(i as f32 * 0.012))
            .child(tx(if span == "year" { edges[i].format("%b").to_string() } else if span == "week" { edges[i].format("%a").to_string() } else if i % 3 == 0 { edges[i].format("%-d").to_string() } else { " ".into() }, t.m(9.5), t.muted)) }));
    let top = u.apps.first().map_or(1.0, |a| a.sec);
    col().w_full().gap(16.0).child(row().w_full().pr(40.0).justify_between().center_y().child(tx("Analytics", t.d(22.0, 600.0), t.text)).child(seg(t, "span", &opts(&[("week", "Week"), ("month", "Month"), ("year", "Year")]), span, move |s, v, _| s.modal = Some(Modal::Analytics { span: match v { "week" => "week", "year" => "year", _ => "month" }, at }))))
        .child(row().w_full().justify_center().gap(10.0).center_y().child(ghost_btn(t, "an-p", "left", "Before", 30.0, t.text, go(-1))).child(tx(title.clone(), t.f(14.0, 650.0), t.text)).child(ghost_btn(t, "an-n", "right", "After", 30.0, t.text, go(1))))
        .child(row().w_full().flex_wrap().gap(10.0).child(stat("Screen time", m::dur(u.total), 0x22d3ee)).child(stat("Daily average", m::dur(u.total / if span == "year" { days as f64 * 30.4 } else { days as f64 }), 0xa78bfa)).child(stat("Productive", format!("{:.0}%", u.score()), OK)).child(stat("Tasks done", format!("{dn}/{}", ts.len()), WARN)))
        .child(bars.key(format!("bars-{title}"))).child(tx("Top apps", t.f(12.5, 650.0), t.muted))
        .child(if u.apps.is_empty() { empty(t, "chart", "Nothing tracked here") } else { col().w_full().gap(7.0).children(u.apps.iter().take(6).map(|a| row().w_full().gap(12.0).center_y().child(line(a.name.clone(), t.f(12.5, 600.0), t.text).w(150.0)).child(el().grow(1.0).h(7.0).radius(3.5).fill(t.item).child(el().h(7.0).radius(3.5).w_frac((a.sec / top) as f32).fill(super::pulse::cat_color(a.cat)))).child(tx(m::dur(a.sec), t.m(11.0), t.muted).w(60.0).align(rune::Align::End)))) })
}
