//! The corner view: every page as a few small clear panels in the corners, so the film stays in sight.

use super::{bars, kit::*, menus::item, pulse, tasks::{check, prio_color}, tools};
use crate::{model::{self as m, Cat, s as st}, state::S, store, theme::{BAD, T}};
use chrono::{Datelike, Local};
use rune::{Color, Curve, Easing, El, PointerEvent, Spring, Transition, Tx, col, el, row};
use rune_kit::{Kit, RollingText};
use serde_json::{Value, json};

const EDGE: f32 = 22.0;
/// What a corner panel holds on one page: its width and its rows. The panel itself is `shell`.
fn pane(_: &T, id: &str, _: f32, _: f32, w: f32, _: usize) -> El { col().key(format!("in-{id}")).w(w).padding(18.0).gap(12.0) }
/// How the panels change size from page to page, and how their insides pass.
const FIT: Spring = Spring::new(0.46, 0.1);
/// A clear panel in a corner. It stays where it is while pages change: it grows or shrinks to fit the
/// next page, whose rows pass sideways inside it and fade out at its edges.
/// `x` is -1 on the left and 1 on the right.
fn shell(s: &S, t: &T, x: f32, id: String, inside: El) -> El {
    let r = 24.0 * t.round.min(1.2);
    let e = el().key(if x < 0.0 { "shell-l" } else { "shell-r" }).matched(id).radius(r).continuous_corners().fill(t.bg.alpha(if t.dark { 0.16 } else { 0.34 })).border_gradient(1.0, t.rim.alpha(t.rim.a * 0.7), t.rim_low.alpha(t.rim_low.a * 0.4)).hit();
    if t.calm { return e.transition(Transition::opacity()).child(inside.transition(Transition::opacity())); }
    let d = s.dir as f32;
    let pass = |by: f32| Transition::offset(by, 0.0).combined(Transition::opacity());
    let inside = if s.dir == 0 { inside.transition(Transition::none()) } else { inside.transition(pass(230.0 * d)).transition_motion(Spring::new(0.46, 0.06), Curve::tween(0.24, Easing::EASE_OUT)) };
    // a page without this panel sends it off its own side of the window
    let e = e.motion(FIT).transition(Transition::offset(360.0 * x, 0.0).fade_last(0.3)).transition_motion(Spring::new(0.5, 0.08), Curve::tween(0.26, Easing::EASE_IN));
    e.child(el().key("win").motion(FIT).clip_fade_x_edges(16.0, 16.0).child_exit(if d == 0.0 { Transition::opacity() } else { pass(-230.0 * d) }).child_exit_motion(Curve::tween(0.26, Easing::EASE_OUT)).child(inside))
}
fn at(key: &str, x: f32, y: f32, top: f32, e: El) -> El {
    let side = |on: bool| on.then_some(EDGE);
    still(row()).key(key.to_string()).pin(side(x < 0.0), (y < 0.0).then_some(top), side(x > 0.0), side(y > 0.0)).child(e)
}
fn head(t: &T, title: &str, end: Option<El>) -> El { row().w_full().h(30.0).justify_between().center_y().gap(8.0).child(line(title, t.d(16.0, 600.0), t.text)).children(end) }
fn kit(t: &T) -> Kit { Kit::from_palette(rune_kit::PaletteSeed { bg: t.bg, fg: t.text, accent: t.accent }) }
fn quiet(t: &T, msg: &str) -> El { tx(msg, t.f(12.5, 500.0), t.muted) }

pub fn view(s: &S, t: &T, w: f32, h: f32, narrow: bool) -> El {
    // what the panels may take: beside each other, and above the bottom corners
    // (a small window has them under the page switcher, and a narrow one stacks them)
    let (wide, top) = (w > 700.0, if phone() { edge().top + 14.0 } else if w > 1080.0 { EDGE } else { 78.0 });
    let room = if wide { (h - 310.0 - top).max(120.0) } else { ((h - 420.0) * 0.4).max(90.0) };
    let (a, b) = match s.page { 0 => clock(s, t, room), 1 => sound(s, t, room), 2 => todo(s, t, room), 3 => month(s, t, room), 4 => locks(s, t, room), 5 => (settings(s, t), None), _ => (about(t), None) };
    let a = shell(s, t, -1.0, format!("c-{}a", s.page), a);
    let b = b.map(|b| shell(s, t, 1.0, format!("c-{}b", s.page), b));
    let mut root = still(el()).w_full().h_full();
    if wide { root = root.child(at("at-l", -1.0, -1.0, top, a)).child(at("at-r", 1.0, -1.0, top, still(el()).children(b))); }
    else { root = root.child(at("at-l", -1.0, -1.0, top, still(col()).gap(12.0).child(a).children(b))); }
    // the mode switch, tracking and New task are the same on every page, so they stay put
    if w > 1000.0 || (narrow && w > 780.0) {
        let low = |k: &str, x: f32, e: El| at(k, x, 1.0, 0.0, e.key(format!("{k}-in")).transition(Transition::offset(70.0 * x, 0.0).combined(Transition::opacity())).transition_motion(Spring::new(0.55, 0.16), Curve::tween(0.12, Easing::EASE_OUT)));
        root = root.child(low("low-l", -1.0, bars::mode(s, t))).child(low("low-r", 1.0, row().gap(8.0).center_y().child(bars::tracking(s, t)).child(icon_btn(t, "c-add", "plus", "New task", 42.0, |s, tx| s.task_sheet(None, None, tx)))));
    }
    root
}

// ───────── Pulse: the time, and the apps ─────────
fn clock(s: &S, t: &T, room: f32) -> (El, Option<El>) {
    let k = kit(t);
    let (hm, sec, ap) = s.clock();
    let mut a = pane(t, "clock", -1.0, -1.0, 268.0, 0).gap(4.0)
        .child(row().gap(8.0).items_end().child(RollingText::new("clock-hm", hm).font(t.d(56.0, 650.0).tracking(-1.5)).color(t.text).motion_blur(!t.calm).build(&k)).child(col().pb(8.0).child(tx(ap, t.f(10.5, 700.0).tracking(1.2), t.muted)).child(RollingText::new("clock-s", sec).font(t.d(20.0, 550.0)).color(t.ink).motion_blur(!t.calm).build(&k))))
        .child(tx(Local::now().format("%A, %-d %B").to_string(), t.f(13.0, 550.0), t.muted));
    if let Some((app, _, since)) = &s.now_app {
        a = a.child(row().key(format!("now-{app}")).pt(8.0).gap(8.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(t.accent)).child(line(app.clone(), t.f(12.5, 650.0), t.text).max_w(150.0)).child(tx(m::dur((chrono::Utc::now() - *since).num_seconds() as f64), t.m(11.5), t.muted)));
    }
    let u = s.hist.usage(s.d(), m::midnight(m::today()), m::midnight(m::add(m::today(), 1)));
    let max = u.apps.first().map_or(1.0, |a| a.sec.max(1.0));
    let n = ((room / 39.0) as usize).clamp(3, 8);
    let b = pane(t, "apps", 1.0, -1.0, 268.0, 1).child(head(t, "Apps used", Some(tx(m::dur(u.total), t.m(12.0), t.muted)))).children(u.apps.is_empty().then(|| quiet(t, "Nothing yet")))
        .child(col().w_full().gap(11.0).children(u.apps.iter().take(n).map(|x| {
            let app = x.name.clone();
            mark(col().key(format!("app-{}", x.name)), s, t, &x.name, 8.0).w_full().gap(6.0).motion(SOFT).hit().child(row().w_full().gap(10.0).justify_between().child(line(x.name.clone(), t.f(12.5, 600.0), t.text)).child(tx(m::dur(x.sec), t.m(11.5), t.muted)))
                .child(el().w_full().h(3.0).radius(1.5).fill(t.text.alpha(0.12)).child(el().h(3.0).radius(1.5).w_frac((x.sec / max) as f32).fill(if x.cat == Cat::Neutral { t.accent.alpha(0.9) } else { pulse::cat_color(x.cat) }).motion(SOFT)))
                .on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| pulse::open_rule_menu(s, &app, e))
        })));
    (a, Some(b))
}

// ───────── Tools: the timer, and the songs ─────────
fn sound(s: &S, t: &T, room: f32) -> (El, Option<El>) {
    let k = kit(t);
    let tm = &s.d()["lockIn"]["timer"];
    let (total, left, run) = (tm["durationSeconds"].as_i64().unwrap_or(1500), tools::left(s), tm["isRunning"] == json!(true));
    let z = 92.0;
    let go = press(row().key("t-go").size(z, z).center().radius(z / 2.0).child(ring("timer-ring", z, 6.0, left as f32 / total.max(1) as f32, t.text.alpha(0.14), t.accent, t.accent2, &s.tring).pin(Some(0.0), Some(0.0), None, None)).child(icon_w(if run { "pause" } else { "play" }, 28.0, if run { 2.6 } else { 1.6 }, t.text)), if run { "Pause the timer" } else { "Start the timer" }, |s, _| { s.stop_cue(); m::timer_toggle(&mut s.store.data); crate::os::ask_notices(); s.save(); });
    let chips = m::arr(&s.d()["lockIn"], "presets").iter().take(4).map(|p| { let n = p["durationSeconds"].as_i64().unwrap_or(1500); chip(t, &format!("tp-{}", st(p, "id")), st(p, "label"), n == total, move |s, _| { m::timer_set(&mut s.store.data, n); s.save(); }) });
    let a = pane(t, "timer", -1.0, -1.0, 296.0, 0).gap(14.0).child(row().w_full().gap(16.0).center_y().child(go).child(col().gap(4.0).child(RollingText::new("timer-t", store::format_countdown(left)).font(t.d(if left >= 3600 { 30.0 } else { 40.0 }, 600.0)).color(t.text).motion_blur(!t.calm).build(&k)).child(ghost_btn(t, "t-reset", "restore", "Reset", 28.0, t.muted, move |s, _| { m::timer_set(&mut s.store.data, total); s.save(); }))))
        .child(row().w_full().flex_wrap().gap(7.0).children(chips));
    let lists = m::arr(m::audio(s.d()), "playlists");
    let cur = m::playlist(s.d(), &s.playlist).or(lists.first());
    let pl = cur.map(|p| st(p, "id").to_string()).unwrap_or_default();
    let pick = ghost_btn(t, "c-lists", "list", "Playlists", 30.0, t.muted, |s, _| { let (a, cur) = (s.anchor("c-lists"), s.playlist.clone()); let v = m::arr(m::audio(s.d()), "playlists").iter().map(|p| { let id = st(p, "id").to_string(); let on = id == cur; item("list", st(p, "name"), move |s, _| s.playlist = id.clone()).on(on) }).collect(); s.open_menu(a[0] - 180.0, a[1] + a[3] + 6.0, "Playlists", v) }).on_drawn_layout(|s: &mut S, r| { s.anchors.insert("c-lists".into(), r); });
    let songs = m::playlist_tracks(s.d(), &pl);
    let b = pane(t, "songs", 1.0, -1.0, 296.0, 1).child(head(t, cur.map_or("Songs", |p| st(p, "name")), Some(pick)))
        .child(if songs.is_empty() { quiet(t, "No songs") } else { list(t, "c-songs", songs.len(), 48.0, room.min(312.0), songs.iter().map(|x| {
            let (id, on, p) = (st(x, "id").to_string(), st(x, "id") == s.play.id, pl.clone());
            let i2 = id.clone();
            press(mark(row().key(format!("cs-{id}")), s, t, &id, 13.0).w_full().h(46.0).px(6.0).gap(11.0).radius(13.0).center_y().fill(if on { t.text.alpha(0.12) } else { Color::TRANSPARENT }).hover_fill(t.text.alpha(0.09)).child(art(t, s.pic(st(x, "thumbAssetPath"), 120.0), 34.0, 10.0, "music", t.accent)).child(line(st(x, "name"), t.f(12.5, if on { 680.0 } else { 580.0 }), t.text).grow(1.0)), st(x, "name"), move |s, tx| { s.store.data["lockIn"]["audio"]["activePlaylistId"] = json!(p); s.play_song(&id, tx); })
                .press_scale(0.98).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.song_menu(&i2, e.window_x, e.window_y))
        }).collect()) });
    (a, Some(b))
}
/// Rows that scroll once they are taller than the room there is.
fn list(t: &T, key: &str, n: usize, each: f32, room: f32, rows: Vec<El>) -> El {
    let _ = t;
    let h = n as f32 * each;
    if h <= room { col().w_full().gap(2.0).children(rows) } else { scroll_h(key, room).gap(2.0).mask_fade_y(0.0, 0.08).children(rows) }
}

// ───────── Tasks: the chosen list, and what comes after ─────────
fn task(s: &S, t: &T, x: &Value, due: bool) -> El {
    let (a, b, c) = (st(x, "id").to_string(), st(x, "id").to_string(), st(x, "id").to_string());
    let (dn, late) = (m::done(x), !m::done(x) && st(x, "dueDate") < m::ymd(m::today()).as_str());
    if m::trashed(x) {
        let (b, i) = (a.clone(), a.clone());
        return mark(row().key(format!("ct-{a}")), s, t, &a, 12.0).w_full().h(38.0).px(4.0).gap(4.0).center_y().motion(SOFT).child(line(st(x, "title"), t.f(13.0, 600.0), t.muted).grow(1.0))
            .child(ghost_btn(t, &format!("rs-{a}"), "restore", "Restore", 28.0, t.text, move |s, tx| { m::restore_task(&mut s.store.data, &b); s.save(); s.toast("Task restored", tx); })).child(ghost_btn(t, &format!("pg-{a}"), "x", "Delete for good", 28.0, Color::srgb(BAD), move |s, _| s.ask_purge(&i)));
    }
    let n = line(st(x, "title"), t.f(13.0, 600.0), if dn { t.muted } else { t.text }).grow(1.0);
    let e = mark(row().key(format!("ct-{a}")), s, t, &a, 12.0).w_full().h(38.0).px(4.0).gap(10.0).radius(12.0).center_y().motion(SOFT).fill(Color::TRANSPARENT).hover_fill(t.text.alpha(0.08)).child(check(t, &format!("cck-{a}"), dn, 20.0, prio_color(st(x, "priority")), move |s, tx| s.tick_task(&a, tx))).child(if dn { n.strike(0, st(x, "title").len(), None) } else { n })
        .children((due || late).then(|| tx(m::due_text(st(x, "dueDate")), t.f(11.0, 600.0), if late { Color::srgb(BAD) } else { t.muted }))).on_double_press(move |s: &mut S, tx: &mut Tx| s.task_sheet(Some(&b), None, tx)).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.task_menu(&c, e.window_x, e.window_y));
    if s.shake == st(x, "id") { e.live_offset(s.nudge.smooth(WOBBLE)) } else { e }
}
fn todo(s: &S, t: &T, room: f32) -> (El, Option<El>) {
    let tab = s.pref_str("tab", "today").to_string();
    let name = m::TABS.iter().find(|x| x.0 == tab).map_or("Today", |x| x.1);
    let l = m::tab_list(s.d(), &tab);
    let pick = ghost_btn(t, "c-tabs", "down", "Lists", 30.0, t.muted, |s, _| { let (a, cur) = (s.anchor("c-tabs"), s.pref_str("tab", "today").to_string()); let v = m::TABS.iter().map(|(id, n)| item("list", *n, move |s, _| s.set_pref("tab", json!(id))).on(cur == *id)).collect(); s.open_menu(a[0] - 180.0, a[1] + a[3] + 6.0, "Tasks", v) }).on_drawn_layout(|s: &mut S, r| { s.anchors.insert("c-tabs".into(), r); });
    let a = pane(t, "todo", -1.0, -1.0, 304.0, 0).gap(8.0).child(head(t, name, Some(pick))).child(if l.is_empty() { quiet(t, "All clear") } else { list(t, "c-todo", l.len(), 40.0, room, l.iter().map(|x| task(s, t, x, tab != "today")).collect()) });
    let td = m::ymd(m::today());
    let mut next: Vec<&Value> = m::tops(s.d()).filter(|x| !m::done(x) && st(x, "dueDate") > td.as_str()).collect();
    next.sort_by(|a, b| st(a, "dueDate").cmp(st(b, "dueDate")));
    next.truncate(((room / 40.0) as usize).clamp(3, 7));
    let b = (tab == "today").then(|| pane(t, "next", 1.0, -1.0, 304.0, 1).gap(8.0).child(head(t, "Coming up", None)).children(next.is_empty().then(|| quiet(t, "Nothing planned"))).children(next.into_iter().map(|x| task(s, t, x, true))));
    (a, b)
}

// ───────── Calendar: a small month, and the chosen day ─────────
fn month(s: &S, t: &T, room: f32) -> (El, Option<El>) {
    let (c, sow) = (&s.cal, m::starts_on(s.d()));
    let first = m::month_first(c.y, c.m);
    let from = m::week_start(first, sow);
    let rows = ((first - from).num_days() as u32 + m::month_len(c.y, c.m)).div_ceil(7) as i64;
    let cell = |d: chrono::NaiveDate| {
        let k = m::ymd(d);
        let (sel, now, busy) = (d == c.sel, d == m::today(), !m::day_tasks(s.d(), &k).is_empty() || !m::day_events(s.d(), &k).is_empty());
        press(mark(col().key(format!("cd-{k}")), s, t, &k, 17.0).size(34.0, 34.0).radius(17.0).center().fill(if now { t.accent } else if sel { t.text.alpha(0.16) } else { Color::TRANSPARENT }).hover_fill(if now { t.accent } else { t.text.alpha(0.12) }).border(1.0, if sel { t.accent.alpha(0.8) } else { Color::TRANSPARENT }).opacity(if d.month() == c.m { 1.0 } else { 0.35 })
            .child(tx(d.day().to_string(), t.f(12.0, 620.0), if now { t.on_accent } else { t.text })).children(busy.then(|| el().absolute(15.0, 27.0).size(4.0, 4.0).radius(2.0).fill(if now { t.on_accent } else { t.accent }))), &d.format("%A %-d %B").to_string(), move |s, _| s.cal_pick(d))
            .on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.day_menu(d, e.window_x, e.window_y, false))
    };
    let days = row().w_full().justify_between().children((0..7).map(|i| row().w(34.0).justify_center().child(tx(m::add(from, i).format("%a").to_string().chars().take(1).collect::<String>(), t.f(10.5, 600.0), t.muted))));
    let nav = row().child(ghost_btn(t, "cal-prev", "left", "Previous", 28.0, t.muted, |s, _| s.cal_step(-1))).child(ghost_btn(t, "cal-next", "right", "Next", 28.0, t.muted, |s, _| s.cal_step(1)));
    let grid = col().key(format!("cg-{}", c.flip)).w_full().gap(3.0).children((0..rows).map(|r| row().w_full().justify_between().children((0..7).map(|i| cell(m::add(from, r * 7 + i)))))).transition(Transition::opacity().combined(Transition::offset(24.0 * c.dir as f32, 0.0)));
    let a = pane(t, "month", -1.0, -1.0, 296.0, 0).gap(8.0).child(head(t, &first.format("%B %Y").to_string(), Some(nav))).child(days).child(grid);
    let (d, k) = (c.sel, m::ymd(c.sel));
    let (ts, ev) = (m::day_tasks(s.d(), &k), m::day_events(s.d(), &k));
    let add = icon_btn(t, "dl-add", "plus", "Add task or event", 30.0, move |s, _| { let a = s.anchor("dl-add"); s.day_menu(d, a[0] - 180.0, a[1] + a[3] + 6.0, true); }).on_drawn_layout(|s: &mut S, r| { s.anchors.insert("dl-add".into(), r); });
    let n = ts.len() + ev.len();
    let rows = ev.iter().map(|e| { let c = crate::theme::hex(st(e, "color")).unwrap_or(t.accent); row().key(format!("ce-{}", st(e, "id"))).w_full().h(38.0).px(6.0).gap(10.0).center_y().child(icon(match st(e, "icon") { "flag" => "flag", "bell" => "bell", "heart" => "heart", _ => "star" }, 16.0, c)).child(line(st(e, "title"), t.f(13.0, 600.0), t.text).grow(1.0)) }).chain(ts.iter().map(|x| task(s, t, x, false))).collect();
    let b = pane(t, "day", 1.0, -1.0, 288.0, 1).gap(8.0).child(head(t, &d.format("%A %-d").to_string(), Some(add))).child(if n == 0 { quiet(t, "Nothing planned") } else { list(t, "c-day", n, 40.0, room, rows) });
    (a, Some(b))
}

// ───────── Locks, Settings, About ─────────
fn locks(s: &S, t: &T, room: f32) -> (El, Option<El>) {
    let l = m::arr(s.d(), "customLocks");
    let rows = l.iter().map(|x| { let id = st(x, "id").to_string(); mark(row().key(format!("cl-{id}")), s, t, &id, 12.0).w_full().h(44.0).gap(11.0).center_y().child(icon("lock", 15.0, t.ink)).child(col().grow(1.0).min_w(0.0).child(line(st(x, "appName"), t.f(13.0, 650.0), t.text)).child(line(st(x, "keyword"), t.f(11.0, 500.0), t.muted))).child(ghost_btn(t, &format!("clx-{id}"), "x", "Remove lock", 26.0, t.muted, move |s, tx| s.drop_lock(&id, tx))) }).collect();
    let a = pane(t, "locks", -1.0, -1.0, 288.0, 0).gap(8.0).child(head(t, "Locks", None)).child(if l.is_empty() { quiet(t, "No locks yet") } else { list(t, "c-locks", l.len(), 46.0, room, rows) });
    let b = pane(t, "lock-new", 1.0, -1.0, 288.0, 1).child(head(t, "New lock", Some(icon_btn(t, "lk-add", "plus", "Add", 30.0, |s, tx| s.new_lock(tx)))))
        .child(input(t, "lk-app", &s.lock_app, "App name", |s| Some(&mut s.lock_app)).on_submit(|s: &mut S, tx: &mut Tx| s.new_lock(tx))).child(input(t, "lk-tag", &s.lock_tags, "Words: youtube, shorts + funny", |s| Some(&mut s.lock_tags)).on_submit(|s: &mut S, tx: &mut Tx| s.new_lock(tx)));
    (a, Some(b))
}
fn settings(s: &S, t: &T) -> El {
    pane(t, "settings", -1.0, -1.0, 268.0, 0).gap(2.0).padding(12.0).children(super::settings::tiles().iter().enumerate().filter(|(i, _)| super::settings::here(*i)).map(|(i, (ic, name))| press(mark(row().key(format!("cset-{i}")), s, t, &i.to_string(), 13.0).w_full().h(42.0).px(10.0).gap(12.0).radius(13.0).center_y().fill(Color::TRANSPARENT).hover_fill(t.text.alpha(0.1)).child(icon(ic, 17.0, t.ink)).child(line(*name, t.f(13.5, 600.0), t.text)), name, move |s, _| s.open_settings(i)).press_scale(0.98)))
}
fn about(t: &T) -> El { pane(t, "about", -1.0, -1.0, 240.0, 0).gap(2.0).child(tx("Lockin", t.d(28.0, 650.0), t.text)).child(tx(format!("Version {}", env!("CARGO_PKG_VERSION")), t.m(12.0), t.muted)) }
