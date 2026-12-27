//! The top bar (goal, power, navigation, mode, tracking) and the music bar.

use super::{kit::*, menus::{Item, item}, sheets::Modal};
use crate::{model::{self as m, s as st}, state::{PAGES, S}, store, theme::{OK, T, WARN}};
use rune::{BackdropBlur, Color, Cursor, Curve, Easing, El, LoopSpec, Phase, PointerEvent, Spring, Transition, Tx, col, el, row};
use serde_json::json;

pub fn top(s: &S, t: &T, w: f32, narrow: bool) -> El {
    let big = s.pref_num("topbar", 100.0) as f32 / 100.0;
    let h = 64.0 * big;
    let tight = w < 860.0;
    if phone() {
        if s.corners() { return el().key("topbar"); }
        let bar = col().key("topbar").w_full().fill(t.panel.mix(t.bg, 0.35)).child(el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(1.0).fill(t.line));
        let bar = if t.blur > 0.5 { bar.backdrop_blur(BackdropBlur::new(t.blur.max(12.0)).saturate(1.3)) } else { bar };
        let add = press(row().key("add").size(42.0, 42.0).radius(21.0).center().gradient(t.accent.mix(Color::WHITE, 0.14), t.accent).shadow(6.0, 18.0, t.accent.alpha(0.4)).child(icon_w("plus", 20.0, 2.2, t.on_accent)), "New task", |s, tx| s.task_sheet(None, None, tx));
        return bar.child(row().w_full().h(h).mt(edge().top).px(14.0).gap(8.0).center_y().child(goal(s, t, w < 460.0)).child(power(s, t)).child(el().grow(1.0)).child(mode(s, t)).child(add));
    }
    if s.corners() {
        let out = (!s.bar_shown()).then(|| ghost_btn(t, "corner-x", "shrink", "Full view", 36.0, t.muted, |s, _| s.set_corners(false)));
        return row().key("topbar").w_full().h(h).px(20.0).justify_center().center_y().gap(6.0).window_drag().child(nav(s, t)).children(out).children(crate::os::WINDOWS.then(|| window_btns(t).pin(None, Some(0.0), Some(14.0), Some(0.0))));
    }
    let left = row().gap(8.0).center_y().child(goal(s, t, tight)).child(power(s, t));
    let right = row().gap(8.0).center_y().child(mode(s, t)).children((!tight).then(|| tracking(s, t)))
        .child(press(row().key("add").size(40.0, 40.0).radius(20.0).center().gradient(t.accent.mix(Color::WHITE, 0.14), t.accent).shadow(6.0, 18.0, t.accent.alpha(0.4)).hover_scale(1.06).child(icon_w("plus", 20.0, 2.2, t.on_accent)), "New task", |s, tx| s.task_sheet(None, None, tx)))
        .children(crate::os::WINDOWS.then(|| window_btns(t).pl(6.0)));
    let bar = col().key("topbar").w_full().fill(t.panel.mix(t.bg, 0.35)).window_drag().child(el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(1.0).fill(t.line));
    let bar = if t.blur > 0.5 { bar.backdrop_blur(BackdropBlur::new(t.blur.max(12.0)).saturate(1.3)) } else { bar };
    let side = |e: El, end: bool| { let r = row().grow(1.0).flex_basis(0.0).min_w(0.0).center_y(); if end { r.justify_end().child(e) } else { r.child(e) } };
    if narrow {
        bar.child(row().w_full().h(h).px(18.0).center_y().justify_between().child(left).child(right)).child(row().w_full().pb(10.0).justify_center().child(nav(s, t)))
    } else {
        bar.child(row().w_full().h(h).px(20.0).center_y().child(side(left, false)).child(nav(s, t)).child(side(right, true)))
    }
}
/// Windows' own three buttons, in Lockin's look. Closing keeps Lockin by the clock, as on the Mac.
fn window_btns(t: &T) -> El {
    row().key("win").center_y().gap(2.0).child(ghost_btn(t, "win-min", "minus", "Minimise", 32.0, t.muted, |_, tx| tx.minimize()))
        .child(ghost_btn(t, "win-max", "square", "Maximise", 32.0, t.muted, |_, tx| tx.toggle_maximized())).child(ghost_btn(t, "win-x", "x", "Close", 32.0, t.muted, |s, tx| crate::shell::hide(s, tx)))
}
impl S {
    pub fn new_goal(&mut self) { let s = self; s.modal = Some(Modal::prompt("New goal", "Name", "", "Create", |s, name, tx| { if s.act(tx, |d| m::create_goal(d, name)).is_some() { s.toast("Goal created", tx); true } else { false } })); }
    pub fn goal_menu(&mut self) { let s = self;
        let cur = m::goal_id(s.d());
        let mut v: Vec<Item> = m::arr(s.d(), "goals").iter().map(|g| { let id = st(g, "id").to_string(); let on = id == cur; item("target", st(g, "name"), move |s, _| { let id = id.clone(); s.store.data["activeGoalId"] = json!(id); s.save(); }).on(on) }).collect();
        v.push(Item::Line);
        v.push(item("plus", "New goal", |s, _| s.new_goal()));
        v.push(item("pencil", "Rename", |s, _| { let name = m::active_goal(s.d()).map(|g| st(g, "name").to_string()).unwrap_or_default(); s.modal = Some(Modal::prompt("Rename goal", "Name", &name, "Rename", |s, n, tx| { let id = m::goal_id(s.d()); s.act(tx, |d| m::rename_goal(d, &id, n)).is_some() })) }));
        v.push(item("image", "Change picture", |s, tx| { let id = m::goal_id(s.d()); s.pick_picture(tx, format!("assets/goal-images/{id}.png"), move |s, rel, _| { if let Some(g) = s.store.data["goals"].as_array_mut().and_then(|g| g.iter_mut().find(|g| st(g, "id") == id)) { g["imageAssetPath"] = json!(rel); } }) }));
        let n = m::arr(s.d(), "goals").len();
        let i = m::arr(s.d(), "goals").iter().position(|g| st(g, "id") == cur).unwrap_or(0);
        v.push(item("up", "Move up", |s, _| { let id = m::goal_id(s.d()); m::move_goal(&mut s.store.data, &id, -1); s.save(); }).off(i == 0));
        v.push(item("down", "Move down", |s, _| { let id = m::goal_id(s.d()); m::move_goal(&mut s.store.data, &id, 1); s.save(); }).off(i + 1 >= n));
        v.push(item("trash", "Delete goal", |s, _| { let name = m::active_goal(s.d()).map(|g| st(g, "name").to_string()).unwrap_or_default(); s.modal = Some(Modal::confirm(format!("Delete “{name}”?"), "Its tasks, app rules and tracked time go with it. This can't be undone.", "Delete goal", |s, tx| { let id = m::goal_id(s.d()); if let Some(pic) = s.act(tx, |d| m::delete_goal(d, &id)) { if let Some(p) = s.store.resolve(&pic).filter(|_| !pic.is_empty()) { std::fs::remove_file(p).ok(); } s.hist = m::History::parse(s.d()); } })) }).danger().off(n <= 1));
        s.open_menu(if phone() { 14.0 } else { 20.0 }, 70.0 + edge().top, "Goals", v);
    }
    pub fn flip_power(&mut self, tx: &mut Tx) { let sv = self.saver(); self.set_power(if sv { "full" } else { "saver" }, false); self.toast(if sv { "Full power" } else { "Battery Saver on" }, tx); }
    pub fn flip_tracking(&mut self, tx: &mut Tx) { let on = self.pref_on("tracking", true); if !self.trusted && on { crate::shell::ask_access(self); return; } self.set_pref("tracking", json!(!on)); self.toast(if on { "Tracking paused" } else { "Tracking" }, tx); }
    /// Switch to a mode for good, or for a while.
    pub fn mode_menu(&mut self, l: bool, x: f32, y: f32) {
        let mut v = vec![item("circle", "No timer", move |s, _| s.set_mode(l, None)), Item::Line];
        for (label, secs) in store::presets(self.d()) { v.push(item("clock", format!("For {label}"), move |s, _| s.set_mode(l, Some(secs)))); }
        if self.d()["modeSwitchTimer"]["active"] == json!(true) { v.push(Item::Line); v.push(item("x", "Cancel timer", |s, _| { s.store.data["modeSwitchTimer"] = store::default_mode_timer(); s.save(); crate::shell::tray_refresh(s); })); }
        self.open_menu(x, y, if l { "Lock-in" } else { "Normal" }, v);
    }
}
pub fn goal(s: &S, t: &T, tight: bool) -> El {
    let g = m::active_goal(s.d());
    let name = g.map_or("Goal", |g| st(g, "name"));
    let tint = g.and_then(|g| crate::theme::hex(st(g, "color"))).unwrap_or(t.accent);
    let r = row().key("goal").h(48.0).pl(5.0).pr(14.0).gap(11.0).radius(16.0).center_y().fill(t.item).hover_fill(t.item_hi).border(1.0, t.line)
        .child(art(t, g.and_then(|g| s.pic(st(g, "imageAssetPath"), 40.0)), 38.0, 12.0, "target", tint).key(format!("goal-pic-{}", s.d()["activeGoalId"])).transition(Transition::scale(0.7).combined(Transition::opacity())));
    let r = if tight { r } else { r.child(tx(name, t.d(17.0, 550.0), t.text).key(format!("goal-name-{name}")).transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))) };
    press(r.child(icon("down", 15.0, t.muted)), "Switch goal", |s, _| s.goal_menu())
}
fn power(s: &S, t: &T) -> El {
    let on = s.saver();
    let menu = |s: &mut S| { let (sv, auto) = (s.saver(), s.pref_on("powerAuto", true)); s.open_menu(if s.pref_on("_", false) { 0.0 } else { 160.0 }, 70.0 + edge().top, "Power", vec![
        item("zap", "Full power", |s, _| s.set_power("full", false)).on(!sv), item("leaf", "Battery Saver", |s, _| s.set_power("saver", false)).on(sv), Item::Line,
        item("battery", "Auto saver on low battery", move |s, _| s.set_pref("powerAuto", json!(!auto))).on(auto)]) };
    press(row().key("power").size(40.0, 40.0).radius(20.0).center().fill(if on { Color::srgb(OK).alpha(0.2) } else { t.item }).hover_fill(t.item_hi).border(1.0, t.line).child(icon(if on { "leaf" } else { "battery" }, 18.0, if on { Color::srgb(OK) } else { t.muted })),
        if on { "Battery Saver" } else { "Full power" }, |s, tx| s.flip_power(tx)).on_secondary_press(move |s: &mut S, _, _: &mut Tx| menu(s))
}
/// The page switcher of a phone, where the thumb is.
pub fn tabs(s: &S, t: &T) -> El {
    let low = edge().low;
    let bar = row().key("tabs-low").pin(Some(0.0), None, Some(0.0), Some(0.0)).h(TABS + low).pb(low).px(8.0 + edge().side).hit().fill(t.panel.mix(t.bg, 0.45)).child(el().pin(Some(0.0), Some(0.0), Some(0.0), None).h(1.0).fill(t.line));
    let bar = if t.blur > 0.5 { bar.backdrop_blur(BackdropBlur::new(t.blur.max(12.0)).saturate(1.3)) } else { bar };
    bar.children(PAGES.iter().enumerate().filter(|(_, p)| !matches!(p.0, "locks" | "about")).map(|(i, (id, label, ic))| {
        // (About opens from Settings)
        let on = s.page == i || (i == 5 && s.page == 6);
        let mut b = col().key(format!("nav-{id}")).grow(1.0).flex_basis(0.0).h_full().center().gap(3.0);
        let mut face = row().size(58.0, 30.0).radius(15.0).center();
        if on { face = face.child(el().key("pill").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(15.0).fill(t.item_hi.alpha(0.18)).border_gradient(1.0, t.rim, t.rim_low).matched("nav-pill").matched_motion(GLIDE)); }
        b = b.child(face.child(icon(ic, 19.0, if on { t.ink } else { t.muted }).key("ic"))).child(tx(*label, t.f(10.5, 620.0), if on { t.text } else { t.muted }).key("lb"));
        press(b, label, move |s, _| s.go(i)).checked(on)
    }))
}
/// The page switcher: one lit pill glides between icons and opens to show the page's name.
fn nav(s: &S, t: &T) -> El {
    row().key("nav").h(46.0).padding(4.0).gap(2.0).radius(23.0).fill(t.item).border(1.0, t.line).center_y().children(PAGES.iter().enumerate().map(|(i, (id, label, ic))| {
        let on = s.page == i;
        let mut b = row().key(format!("nav-{id}")).h_full().px(if on { 15.0 } else { 12.0 }).radius(19.0).center_y();
        // (the lit pill is outside the clip, or each tab would cut it as it glides past)
        if on { b = b.child(el().key("pill").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(19.0).fill(t.item_hi.alpha(0.16)).border_gradient(1.0, t.rim, t.rim_low).matched("nav-pill").matched_motion(GLIDE)); }
        let mut face = row().key("face").h_full().w_full().min_w(0.0).center_y().gap(9.0).clip_x().motion(GLIDE).child(icon(ic, 18.0, if on { t.ink } else { t.muted }).key("ic"));
        if on { face = face.child(tx(*label, t.f(13.5, 650.0), t.text).key("lb").transition(Transition::opacity().combined(Transition::offset(-8.0, 0.0)))); }
        press(b.child(face).hover(Color::WHITE.alpha(0.04)), label, move |s, _| s.go(i)).motion(GLIDE).checked(on)
    }))
}
pub fn mode(s: &S, t: &T) -> El {
    let on = s.mode() == "lockin";
    let left = store::mode_timer_remaining(s.d(), chrono::Utc::now());
    let timed = s.d()["modeSwitchTimer"]["active"] == json!(true);
    // (the same lit pill as the page switcher)
    let half = |id: &'static str, label: &'static str, ic: &'static str, me: bool| {
        let mut b = row().key(format!("mode-{id}")).h_full().px(if me { 15.0 } else { 12.0 }).radius(19.0).center_y();
        if me { b = b.child(el().key("pill").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(19.0).fill(t.item_hi.alpha(0.16)).border_gradient(1.0, t.rim, t.rim_low).matched(if s.corners() { "mode-pill-c" } else { "mode-pill" }).matched_motion(GLIDE)); }
        let mut face = row().key("face").h_full().w_full().min_w(0.0).center_y().gap(9.0).clip_x().motion(GLIDE).child(icon(ic, 18.0, if me { t.ink } else { t.muted }).key("ic"));
        if me { face = face.child(tx(label, t.f(13.5, 650.0), t.text).key("lb").transition(Transition::opacity().combined(Transition::offset(-8.0, 0.0)))); }
        press(b.child(face).hover(Color::WHITE.alpha(0.04)), label, move |s, tx| { let l = id == "lockin"; if (s.mode() == "lockin") != l { s.set_mode(l, None); s.toast(if l { "Lock-in mode on" } else { "Back to Normal" }, tx); } }).motion(GLIDE).checked(me)
            .on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.mode_menu(id == "lockin", e.window_x, e.window_y))
    };
    let r = row().key("mode").h(46.0).padding(4.0).gap(2.0).radius(23.0).fill(t.item).border(1.0, t.line).center_y().child(half("normal", "Normal", "sun", !on)).child(half("lockin", "Lock-in", "lock", on));
    if timed { r.child(tx(store::format_countdown(left), t.m(11.5), t.ink).px(10.0)) } else { r }
}
pub fn tracking(s: &S, t: &T) -> El {
    let on = s.pref_on("tracking", true);
    let c = if !on { t.faint } else if !s.trusted { Color::srgb(WARN) } else { t.accent };
    let when = s.last_track.map(|x| x.format("%-I:%M %p").to_string()).unwrap_or_default();
    let dot = el().size(9.0, 9.0).child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(4.5).fill(c));
    let dot = if on && !t.calm { dot.child(el().pin(Some(-4.0), Some(-4.0), Some(-4.0), Some(-4.0)).radius(9.0).fill(c.alpha(0.35)).looping(LoopSpec::opacity(2.4, 0.0, 0.15, 0.8))) } else { dot };
    press(row().key("track").h(42.0).px(15.0).gap(9.0).radius(21.0).center_y().fill(t.item).hover_fill(t.item_hi).border(1.0, t.line).child(dot).child(tx(if !on { "Paused" } else if s.trusted { "Tracking" } else { "Needs access" }, t.f(13.0, 600.0), t.text)).children((on && s.trusted && !when.is_empty()).then(|| tx(when, t.m(12.0), t.muted))),
        "Tracking", |s, tx| s.flip_tracking(tx))
}

// ───────── music bar ─────────
pub fn music(s: &S, t: &T, w: f32, narrow: bool) -> Option<El> {
    if !s.bar_shown() { return None; }
    let song = s.song()?;
    let name = st(song, "name").to_string();
    let small = s.pref_on("barMin", false);
    let (ends, off) = if phone() { (12.0 + edge().side, edge().low + TABS + 8.0) } else { (28.0, 18.0) };
    let playing = s.play.playing;
    let cover = |z: f32, r: f32| art(t, s.pic(st(song, "thumbAssetPath"), 120.0), z, r, "music", t.accent).matched("cover").key("cover");
    let play = |z: f32| press(row().key("play").size(z, z).radius(z / 2.0).center().gradient(t.accent.mix(Color::WHITE, 0.12), t.accent).shadow(5.0, 16.0, t.accent.alpha(0.42)).hover_scale(1.06)
        .child(icon_w(if playing { "pause" } else { "play" }, z * 0.46, if playing { 3.0 } else { 1.6 }, t.on_accent).key(if playing { "pa" } else { "pl" }).transition(Transition::scale(0.4).combined(Transition::opacity()))), if playing { "Pause" } else { "Play" }, |s, tx| { let p = s.play.playing; s.set_playing(!p, tx); });
    let slide = pop(Transition::offset(0.0, 90.0).combined(Transition::scale(0.96)));
    let shell = |e: El, r: f32| { let e = e.radius(r * t.round).continuous_corners().fill(t.pop.alpha(if t.calm { 0.97 } else { 0.62 })).border_gradient(1.0, t.rim, t.rim_low).shadow(16.0, 44.0, Color::BLACK.alpha(0.45)).hit().motion(SOFT); if t.calm { e } else { e.backdrop_blur(BackdropBlur::new(30.0).saturate(1.5)) } };
    // the cover sits the same distance from the bar's edge all round, so its corners share the bar's curve
    let inner = |r: f32, h: f32, gap: f32| ((r * t.round).min(h / 2.0) - gap).max(5.0);
    let corner = s.corners();
    let arrows = || ghost_btn(t, "corner", if corner { "shrink" } else { "expand" }, if corner { "Full view" } else { "Corner view" }, 32.0, if corner { t.ink } else { t.muted }, move |s, _| s.set_corners(!corner));
    if corner {
        let pill = shell(row(), 32.0).key("music-c").matched("music-bar").h(64.0).pl(9.0).pr(12.0).gap(12.0).center_y().fill(t.bg.alpha(if t.dark { 0.24 } else { 0.42 })).child(cover(46.0, inner(32.0, 64.0, 9.0)))
            .child(col().w(if phone() { 88.0 } else if narrow { 110.0 } else { 170.0 }).gap(1.0).child(line(name, t.f(13.0, 650.0), t.text)).child(tx("0:00:00", t.m(10.5), t.muted).live_text(&s.time_txt)))
            .child(ghost_btn(t, "prev", "prev", "Previous song", 32.0, t.text, |s, tx| { if s.play.pos > 4.0 { s.seek_to(0.0) } else { s.step(-1, false, tx) } })).child(play(40.0)).child(ghost_btn(t, "next", "next", "Next song", 32.0, t.text, |s, tx| s.step(1, false, tx)))
            .children((!narrow).then(|| row().w(170.0).child(seekbar(s, t)))).child(arrows());
        return Some(still(row()).key("music-row").pin(Some(0.0), None, Some(0.0), Some(off)).justify_center().child(pill.transition(slide)));
    }
    if small {
        let pill = shell(row(), 30.0).key("music").matched("music-bar").h(60.0).pl(8.0).pr(14.0).gap(12.0).center_y().child(cover(44.0, inner(30.0, 60.0, 8.0))).child(line(name, t.f(13.0, 600.0), t.text).max_w(180.0)).child(play(36.0)).child(arrows()).child(ghost_btn(t, "bar-up", "up", "Open the player", 30.0, t.muted, |s, _| s.set_pref("barMin", json!(false))));
        return Some(still(row()).key("music-row").pin(Some(0.0), None, Some(0.0), Some(off)).justify_center().child(pill.transition(slide)));
    }
    let lm = s.loop_mode();
    let (li, ln) = match lm { "playlist" => ("repeat", "Repeat playlist"), "track" => ("one", "Repeat song"), "shuffle" => ("shuffle", "Shuffle"), _ => ("repeat", "Loop off") };
    let bar = |e: El| Some(still(row()).key("music-row").pin(Some(ends), None, Some(ends), Some(off)).justify_center().child(e.key("music").matched("music-bar").w_full().max_w(1320.0).h(88.0).center_y().transition(slide.clone()).transition_motion(Spring::new(0.5, 0.2), Spring::new(0.3, 0.0))));
    let back = || ghost_btn(t, "prev", "prev", "Previous song", 34.0, t.text, |s, tx| { if s.play.pos > 4.0 { s.seek_to(0.0) } else { s.step(-1, false, tx) } });
    let next = || ghost_btn(t, "next", "next", "Next song", 34.0, t.text, |s, tx| s.step(1, false, tx));
    let shrink = || ghost_btn(t, "bar-min", "down", "Shrink the player", 30.0, t.muted, |s, _| s.set_pref("barMin", json!(true)));
    let close = || ghost_btn(t, "bar-x", "x", "Close the player", 30.0, t.muted, |s, tx| s.close_bar(tx));
    let loops = || ghost_btn(t, "loop", li, ln, 32.0, if lm == "off" { t.faint } else { t.ink }, |s, tx| s.next_loop(tx));
    let film = || ghost_btn(t, "vid", "video", if s.pref_on("songVideo", true) { "Hide the song's video" } else { "Show the song's video" }, 32.0, if s.pref_on("songVideo", true) && !st(song, "videoAssetPath").is_empty() { t.ink } else { t.faint }, |s, _| s.flip_video());
    // a phone-sized window has room for the main buttons only, in two lines
    if w < 600.0 {
        return bar(shell(row(), 26.0).pl(12.0).pr(12.0).gap(12.0).child(cover(62.0, inner(26.0, 88.0, 12.0))).child(col().grow(1.0).min_w(0.0).gap(3.0)
            .child(row().w_full().gap(2.0).center_y().child(row().grow(1.0).min_w(0.0).child(line(name, t.f(13.5, 650.0), t.text))).children((!st(song, "videoAssetPath").is_empty()).then(film)).child(arrows()).child(shrink()).child(close()))
            .child(row().w_full().gap(4.0).center_y().child(back()).child(play(38.0)).child(next()).child(row().grow(1.0).min_w(0.0).px(8.0).child(seekbar(s, t))).child(loops()))));
    }
    // the volume shortens, then goes, as the window narrows; the sides are never wider than what is left
    let (room, vw) = (w - 128.0, if w >= 1250.0 { 104.0 } else { 70.0 });
    let has_vol = w >= 820.0;
    let ends = 114.0 + if has_vol { vw + if vw > 100.0 { 96.0 } else { 51.0 } } else { 0.0 };
    let mid_w = (room - 2.0 * ends).min(if narrow { w * 0.42 } else { 460.0 }).max(230.0);
    let title = row().gap(9.0).center_y().min_w(0.0).grow(1.0).flex_basis(0.0).child(cover(66.0, inner(26.0, 88.0, 11.0))).child(col().min_w(0.0).shrink().gap(2.0)
        .child(title_line(s, t, &name).key(format!("ttl-{}", s.play.id)).transition(Transition::offset(0.0, 12.0).combined(Transition::opacity())))
        .child(line(m::playlist(s.d(), st(m::audio(s.d()), "activePlaylistId")).map_or("Focus audio".into(), |p| st(p, "name").to_string()), t.f(12.0, 500.0), t.muted).pl(4.0)));
    let mid = col().w(mid_w).items_center().gap(5.0)
        .child(row().gap(10.0).center_y().child(loops())
            .child(back()).child(play(42.0)).child(next())
            .child(film()))
        .child(row().w_full().gap(10.0).center_y().child(tx("0:00:00", t.m(11.0), t.muted).live_text(&s.time_txt).w(46.0).align(rune::Align::End)).child(seekbar(s, t)).child(tx(m::clock(s.play.dur), t.m(11.0), t.muted).w(46.0)));
    let vol = s.vol();
    let right = row().grow(1.0).flex_basis(0.0).min_w(0.0).justify_end().center_y().gap(10.0)
        .children(has_vol.then(|| row().gap(9.0).center_y().child(ghost_btn(t, "mute", if vol < 0.005 { "mute" } else { "volume" }, "Mute", 30.0, t.muted, |s, _| s.mute()))
            .child(el().w(vw).child(slider(t, "vol", "Volume", vol, 0.0, 1.0, 0.01, |s, v, _, _| s.set_vol(v)))).children((vw > 100.0).then(|| tx(format!("{:.0}%", vol * 100.0), t.m(11.0), t.muted).w(36.0)))))
        .child(arrows()).child(shrink()).child(close());
    bar(shell(row(), 26.0).pl(11.0).pr(18.0).gap(18.0).child(title).child(mid).child(right))
}
/// The song's name; when it is too long it slides along to show its end.
fn title_line(s: &S, t: &T, name: &str) -> El {
    let over = (s.marq_w[0] - s.marq_w[1]).max(0.0);
    let e = row().w_full().pl(4.0).min_w(0.0).on_layout(|s: &mut S, r: [f32; 4]| s.marq_w[1] = r[2] - 8.0)
        .child(tx(name, t.f(14.0, 650.0), t.text).nowrap().key("ttl").on_layout(|s: &mut S, r: [f32; 4]| s.marq_w[0] = r[2]).live_offset(s.marq.smooth_with(Curve::tween((over / 38.0).max(0.2), Easing::LINEAR))));
    if over > 2.0 { e.clip_fade_x_edges(4.0, 22.0) } else { e }
}
/// The song's position. It moves on its own live value, so nothing else redraws for it.
fn seekbar(s: &S, t: &T) -> El {
    let k = &s.seek;
    row().key("seek").role("slider").label("Song position").h(20.0).grow(1.0).center_y().hit().cursor(Cursor::Pointer)
        .child(el().w_full().h(5.0).radius(2.5).fill(t.item_hi).clip_rounded(2.5).child(el().w_full().h(5.0).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, t.accent.mix(t.accent2, 0.4)), (1.0, t.accent)]).origin(0.0, 0.5).live_w_frac(k)))
        .on_drag(|s: &mut S, d, tx| {
            let u = ((d.x / d.w.max(1.0)) as f64).clamp(0.0, 1.0);
            s.play.dragging = d.phase != Phase::Up;
            if d.phase == Phase::Up { let p = u * s.play.dur; s.seek_to(p); } else { s.play.pos = u * s.play.dur; s.seek.set(u as f32); s.time_txt.set(m::clock(s.play.pos)); tx.live_only(); }
        })
}
