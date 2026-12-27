//! Pulse: the day at a glance.

use super::{kit::*, menus::{Item, item}};
use crate::{model::{self as m, Cat, s as st}, state::S, theme::{BAD, NEUTRAL, OK, PALETTE, T, WARN}};
use chrono::{Local, Timelike};
use rune::{Color, Cursor, El, LineCap, LoopSpec, Path, PointerEvent, Shape, ShapeGradient, Spring, Transition, Tx, canvas, col, el, row};
use rune_kit::{Kit, RollingText};
use serde_json::json;

pub fn cat_color(c: Cat) -> Color { Color::srgb(match c { Cat::Productive => OK, Cat::Unproductive => BAD, Cat::Neutral => NEUTRAL }) }

pub fn view(s: &S, t: &T, w: f32) -> El {
    let now = Local::now();
    let day = s.hist.usage(s.d(), m::midnight(m::today()), m::midnight(m::add(m::today(), 1)));
    let range = s.pref_str("range", "today").to_string();
    let (edges, labels) = m::range_edges(&range, now);
    let shown = s.hist.usage(s.d(), edges[0], *edges.last().unwrap());
    let left = m::tops(s.d()).filter(|x| !m::done(x) && st(x, "dueDate") <= m::ymd(m::today()).as_str()).count();
    let two = w > 980.0;
    let k = Kit::from_palette(rune_kit::PaletteSeed { bg: t.bg, fg: t.text, accent: t.accent });
    let stats = [("clock", "Screen time", m::dur(day.total), 0x22d3ee), ("grid", "Apps used", day.apps.len().to_string(), 0xf472b6), ("tasks", "Tasks left", left.to_string(), OK), ("zap", "Productive", m::dur(day.productive), WARN)];
    let cards = still(row()).w_full().gap(16.0).equal_columns(if two { 4 } else { 2 }).children(stats.into_iter().enumerate().map(|(i, (ic, name, val, c))| {
        let c = Color::srgb(c);
        rise(card(t).key(format!("stat-{i}")).padding(18.0).gap(9.0).hover_scale(1.012)
            .child(row().gap(11.0).center_y().child(row().size(32.0, 32.0).radius(10.0).center().fill(c.alpha(0.17)).border(1.0, c.alpha(0.24)).child(icon(ic, 16.0, c))).child(cap(t, name)))
            .child(RollingText::new(format!("stat-val-{i}"), val).font(t.d(32.0, 600.0)).color(t.text).build(&k)), i + 1, t)
    }));
    let graph = rise(focus(s, t, &shown, &edges, &labels, &range), 5, t);
    let apps = rise(used(s, t, &shown, &range), 6, t);
    let mid = if two { still(row()).w_full().gap(16.0).items_stretch().child(graph.grow(1.0).flex_basis(0.0).min_w(0.0)).child(apps.w(318.0)) } else { still(col()).w_full().gap(16.0).child(graph.w_full()).child(apps.w_full()) };
    let (a, b) = (rise(live(s, t), 7, t), rise(pressure(s, t), 8, t));
    let low = if two { still(row()).w_full().gap(16.0).items_stretch().child(a.grow(1.0).flex_basis(0.0).min_w(0.0)).child(b.grow(1.0).flex_basis(0.0).min_w(0.0)) } else { still(col()).w_full().gap(16.0).child(a.w_full()).child(b.w_full()) };
    scroller("pulse-scroll").h_full().child(still(col()).w_full().max_w(1320.0).self_center().px(gutter()).pt(gutter() - 4.0).pb(below()).gap(16.0).child(rise(hero(s, t, &day, w, &k), 0, t)).children((phone() && !s.trusted && s.pref_on("tracking", true)).then(|| rise(card(t).key("ask").w_full().padding(16.0).gap(12.0).child(row().gap(12.0).center_y().w_full().child(icon("eye", 20.0, t.ink)).child(tx("Turn on “Usage access” for Lockin to see your time in each app.", t.f(13.5, 550.0), t.text).wrap().grow(1.0).flex_basis(0.0))).child(row().w_full().justify_end().child(btn(t, "ask-go", "", "Open settings", true, |s, _| crate::shell::ask_access(s)))), 1, t))).child(cards).child(mid).child(low))
}

fn hero(s: &S, t: &T, day: &m::Usage, w: f32, k: &Kit) -> El {
    let now = Local::now();
    let hi = match now.hour() { 0..=4 => "Good Night", 5..=11 => "Good Morning", 12..=16 => "Good Afternoon", 17..=20 => "Good Evening", _ => "Good Night" };
    let (hm, sec, ap) = s.clock();
    let slim = w < 620.0;
    let z = if slim { 50.0 } else if w < 700.0 { 58.0 } else { 86.0 };
    let g = if slim { 104.0 } else { 138.0 };
    let clock = row().gap(12.0).items_end().child(RollingText::new("clock-hm", hm).font(t.d(z, 650.0).tracking(-2.0)).color(t.text).motion_blur(!t.calm).build(k))
        .child(row().pb(z * 0.12).gap(9.0).items_end().child(RollingText::new("clock-s", sec).font(t.d(z * 0.36, 550.0)).color(t.ink).motion_blur(!t.calm).build(k)).child(tx(ap, t.f(12.0, 700.0).tracking(1.4), t.muted).pb(4.0)));
    let mut left = col().gap(8.0).grow(1.0).min_w(0.0).child(tx(hi, t.f(15.5, 500.0), t.muted)).child(clock).child(tx(now.format("%A, %-d %B %Y").to_string(), t.f(15.0, 500.0), t.muted));
    if let Some((app, _, since)) = &s.now_app {
        let d = (chrono::Utc::now() - *since).num_seconds() as f64;
        let c = cat_color(match m::rule(s.d(), app) { "productive" => Cat::Productive, "unproductive" => Cat::Unproductive, _ => Cat::Neutral });
        left = left.child(row().child(row().key(format!("live-{app}")).mt(5.0).h(32.0).px(13.0).gap(8.0).radius(16.0).center_y().fill(t.accent.alpha(0.13)).border(1.0, t.accent.alpha(0.42))
            .child(el().size(8.0, 8.0).radius(4.0).fill(c).looping(LoopSpec::opacity(1.8, 0.0, 0.35, 1.0))).child(line(app.clone(), t.f(12.5, 650.0), t.text).max_w(260.0)).child(tx(m::dur(d), t.m(12.0), t.ink)).transition(Transition::scale(0.85).combined(Transition::opacity()))));
    }
    let score = day.score();
    let c = Color::srgb(if score >= 60.0 { OK } else if score >= 30.0 { WARN } else { BAD });
    let gauge = col().items_center().gap(14.0).child(el().size(g, g)
        .child(ring("score", g, if slim { 8.0 } else { 10.0 }, (score / 100.0) as f32, t.item_hi, c, t.accent2, &s.ring))
        .child(col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().gap(1.0).child(RollingText::new("score-n", format!("{score:.0}")).font(t.d(if slim { 27.0 } else { 36.0 }, 650.0)).color(t.text).build(k)).child(tx("SCORE", t.f(10.0, 700.0).tracking(1.6), t.muted))));
    card(t).key("hero").matched("c-0a").w_full().radius(30.0).child(el().pin(Some(0.0), Some(0.0), None, None).size(520.0, 260.0).radial_gradient([0.05, 0.1], [440.0, 230.0], [(0.0, t.glow), (1.0, t.glow.alpha(0.0))]).radius(30.0))
        .child(row().w_full().px(if slim { 22.0 } else { 38.0 }).py(if slim { 24.0 } else { 32.0 }).gap(24.0).center_y().child(left).child(gauge))
}

pub fn open_rule_menu(s: &mut S, app: &str, e: PointerEvent) { rule_menu(s, app, e.window_x, e.window_y) }
pub fn rule_menu(s: &mut S, app: &str, x: f32, y: f32) {
    let cur = m::rule(s.d(), app).to_string();
    let mk = |id: &'static str, label: &'static str, ic: &'static str| { let a = app.to_string(); item(ic, label, move |s, _| { m::set_rule(&mut s.store.data, &a, id); crate::state::reset_alert(); s.save(); }).on(cur == id) };
    s.open_menu(x, y, app, vec![mk("productive", "Productive", "zap"), mk("unproductive", "Unproductive", "alert"), mk("neutral", "Neutral", "circle")]);
}

fn focus(s: &S, t: &T, u: &m::Usage, edges: &[chrono::DateTime<Local>], labels: &[String], range: &str) -> El {
    let neutral = (u.total - u.productive - u.unproductive).max(0.0);
    let top = s.set("topAppsLimit").as_u64().unwrap_or(25);
    let by_app = s.pref_on("appView", false);
    let leg = |c: u32, n: &str, v: f64| row().h(28.0).px(11.0).gap(7.0).radius(14.0).center_y().fill(t.item).child(el().size(8.0, 8.0).radius(4.0).fill(Color::srgb(c))).child(tx(format!("{n} {}", m::dur(v)), t.f(12.0, 550.0), t.muted));
    let label = m::RANGES.iter().find(|r| r.0 == range).map_or("Today", |r| r.1);
    let drop = |key: &str, text: String, f: fn(&mut S, f32, f32)| press(row().key(key.to_string()).h(36.0).px(14.0).gap(9.0).radius(18.0).center_y().fill(t.item).hover_fill(t.item_hi).border(1.0, t.line).child(tx(text.clone(), t.f(12.5, 600.0), t.text)).child(icon("down", 13.0, t.muted)), &text, { let k = key.to_string(); move |s, _| { let a = s.anchor(&k); f(s, a[0], a[1] + a[3] + 6.0) } }).on_drawn_layout({ let k = key.to_string(); move |s: &mut S, r| { s.anchors.insert(k.clone(), r); } });
    let head = row().w_full().justify_between().center_y().child(row().gap(10.0).center_y().child(icon("activity", 17.0, t.ink)).child(tx("Focus shape", t.d(17.0, 600.0), t.text)))
        .child(btn(t, "pulse-new", "plus", "New task", false, |s, tx| s.task_sheet(None, None, tx)));
    let ctl = row().w_full().flex_wrap().gap(8.0).center_y().child(leg(OK, "Productive", u.productive)).child(leg(BAD, "Unproductive", u.unproductive)).child(leg(NEUTRAL, "Neutral", neutral)).child(el().grow(1.0))
        .child(drop("top-n", format!("Top {top}"), |s, x, y| { let cur = s.set("topAppsLimit").as_u64().unwrap_or(25); let v = [10u64, 25, 50, 100, 250].into_iter().map(|n| item("list", format!("Top {n} apps"), move |s, _| { s.store.data["settings"]["topAppsLimit"] = json!(n); s.save(); }).on(n == cur)).collect(); s.open_menu(x, y, "Show", v) }))
        .child(seg(t, "gview", &opts(&[("shape", "Default"), ("apps", "App view")]), if by_app { "apps" } else { "shape" }, |s, v, _| s.set_pref("appView", json!(v == "apps"))))
        .child(drop("range", label.into(), |s, x, y| { let cur = s.pref_str("range", "today").to_string(); let v = m::RANGES.iter().map(|(k, l)| item("cal", *l, move |s, _| { s.set_pref("range", json!(k)); s.hover_bucket = None; }).on(cur == *k)).collect(); s.open_menu(x, y, "Range", v) }));
    let body = if by_app { app_bars(s, t, u, top as usize) } else { chart(s, t, &s.hist.buckets(s.d(), edges), labels, range) };
    card(t).key("focus").padding(22.0).gap(15.0).child(head).child(ctl).child(body.key(format!("graph-{by_app}-{range}")).transition(Transition::opacity().combined(slide(10.0))))
}
/// Smooth stacked-by-kind areas, with a guide line and numbers under the pointer.
fn chart(s: &S, t: &T, b: &[[f64; 3]], labels: &[String], range: &str) -> El {
    let (w, h) = (s.chart_w, 236.0f32);
    let n = b.len().max(1);
    let peak = b.iter().flatten().cloned().fold(0.0, f64::max);
    let nice = [5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 240.0, 480.0, 720.0, 1440.0].into_iter().find(|x| *x >= peak).unwrap_or((peak / 600.0).ceil() * 600.0);
    let x = |i: usize| (i as f32 + 0.5) / n as f32 * w;
    let y = |v: f64| h - (v / nice) as f32 * (h - 8.0);
    let mut sh = Shape::new();
    for (k, c) in [(2usize, NEUTRAL), (1, BAD), (0, OK)] {
        if b.iter().all(|v| v[k] <= 0.0) { continue; }
        let c = Color::srgb(c);
        let p: Vec<[f32; 2]> = std::iter::once([0.0, y(b[0][k])]).chain((0..n).map(|i| [x(i), y(b[i][k])])).chain(std::iter::once([w, y(b[n - 1][k])])).collect();
        let (mut ln, mut ar) = (Path::new().move_to(p[0]), Path::new().move_to([0.0, h]).line_to(p[0]));
        for q in p.windows(2) { let mx = (q[0][0] + q[1][0]) / 2.0; let (a, z) = ([mx, q[0][1]], [mx, q[1][1]]); ln = ln.cubic_to(a, z, q[1]); ar = ar.cubic_to(a, z, q[1]); }
        ar = ar.line_to([w, h]).line_to([0.0, h]);
        sh = sh.fill_path_gradient(&ar, ShapeGradient::linear([0.0, 0.0], [0.0, h], [(0.0, c.alpha(0.42)), (1.0, c.alpha(0.03))])).stroke_path(&ln, 2.4, LineCap::Round, c);
    }
    let unit = |v: f64| if nice >= 120.0 { format!("{:.0}h", v / 60.0) } else { format!("{v:.0}m") };
    let mut plot = el().key("plot").grow(1.0).min_w(0.0).h(h).hit().cursor(Cursor::Default).on_layout(|s: &mut S, r: [f32; 4]| if (s.chart_w - r[2]).abs() > 0.5 { s.chart_w = r[2]; });
    for i in 0..=4 { plot = plot.child(el().pin(Some(0.0), Some(8.0 + (h - 8.0) * i as f32 / 4.0), Some(0.0), None).h(1.0).fill(t.line)); }
    plot = plot.child(canvas(sh).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).key(format!("areas-{range}")).transition(Transition::reveal(rune::Edge::Leading)).transition_motion(Spring::new(0.9, 0.0), Spring::new(0.2, 0.0)));
    if let Some(i) = s.hover_bucket.filter(|i| *i < n) {
        let f = (i as f32 + 0.5) / n as f32;
        let tip = floating(t, 14.0).padding(11.0).gap(5.0).w(168.0).child(tx(labels[i].clone(), t.f(12.0, 650.0), t.text)).children([(0, OK, "Productive"), (1, BAD, "Unproductive"), (2, NEUTRAL, "Neutral")].map(|(k, c, l)| row().w_full().gap(7.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(Color::srgb(c))).child(tx(l, t.f(11.5, 500.0), t.muted).grow(1.0)).child(tx(m::dur(b[i][k] * 60.0), t.m(11.0), t.text))));
        plot = plot.child(el().key("guide").left_frac(f).w(1.0).h(h).fill(t.text.alpha(0.35)).motion(SNAP).transition(Transition::opacity()))
            .child(el().key("tip").left_frac(f).size(0.0, 0.0).motion(SNAP).child(tip.absolute(if f > 0.6 { -180.0 } else { 12.0 }, 0.0)).transition(Transition::opacity()));
    }
    plot = plot.on_pointer_move_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| { let i = ((e.x / e.w.max(1.0)) * n as f32) as usize; let i = Some(i.min(n - 1)); if s.hover_bucket != i { s.hover_bucket = i; } }).on_hover_change(|s: &mut S, on, _: &mut Tx| if !on { s.hover_bucket = None });
    let every = (n as f32 / 8.0).ceil() as usize;
    col().w_full().gap(8.0).child(row().w_full().gap(10.0).child(col().w(34.0).h(h).justify_between().items_end().children((0..=4).rev().map(|i| tx(unit(nice * i as f64 / 4.0), t.m(10.0), t.muted)))).child(plot))
        .child(row().w_full().pl(44.0).children(labels.iter().enumerate().map(|(i, l)| row().grow(1.0).flex_basis(0.0).min_w(0.0).justify_center().children((i % every == 0).then(|| tx(l.clone(), t.m(10.0), t.muted))))))
        .children((peak <= 0.0).then(|| row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(tx("Nothing tracked in this range yet", t.f(13.0, 500.0), t.muted))))
}
fn app_bars(_s: &S, t: &T, u: &m::Usage, top: usize) -> El {
    if u.apps.is_empty() { return empty(t, "activity", "Nothing tracked in this range yet"); }
    let max = u.apps[0].sec.max(1.0);
    scroll_h("bars-scroll", 262.0).gap(4.0).children(u.apps.iter().take(top).enumerate().map(|(i, a)| {
        let app = a.name.clone();
        row().key(format!("bar-{}", a.name)).w_full().h(30.0).px(6.0).gap(12.0).center_y().radius(9.0).hover_fill(t.item).fill(Color::TRANSPARENT).child(line(a.name.clone(), t.f(12.5, 600.0), t.text).w(150.0))
            .child(el().grow(1.0).h(9.0).radius(4.5).fill(t.item).child(el().h(9.0).radius(4.5).w_frac((a.sec / max) as f32).fill(cat_color(a.cat)).transition(Transition::reveal(rune::Edge::Leading)).enter_delay(i.min(14) as f32 * 0.02)))
            .child(tx(m::dur(a.sec), t.m(11.5), t.muted).w(62.0).align(rune::Align::End)).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| open_rule_menu(s, &app, e))
    }))
}
/// One slice of the donut, as a closed outline.
fn ring_part(c: f32, r0: f32, r1: f32, a: f32, b: f32) -> Vec<[f32; 2]> {
    let n = (((b - a).abs() * 28.0) as usize).max(3);
    let at = |r: f32, i: usize| { let g = a + (b - a) * i as f32 / n as f32; [c + r * g.cos(), c + r * g.sin()] };
    (0..=n).map(|i| at(r1, i)).chain((0..=n).rev().map(|i| at(r0, i))).collect()
}
fn used(s: &S, t: &T, u: &m::Usage, range: &str) -> El {
    let z = 176.0f32;
    let mut sh = Shape::new();
    let show: Vec<&m::AppUse> = u.apps.iter().take(8).collect();
    let mut a0 = -std::f32::consts::FRAC_PI_2;
    let rest = u.total - show.iter().map(|a| a.sec).sum::<f64>();
    let mut parts: Vec<(f64, Color)> = show.iter().enumerate().map(|(i, a)| (a.sec, Color::srgb(PALETTE[i % 8]))).collect();
    if rest > 0.0 { parts.push((rest, t.faint)); }
    if u.total <= 0.0 { sh = sh.stroke_path(&Path::arc([z / 2.0; 2], z / 2.0 - 14.0, 0.0, std::f32::consts::TAU), 24.0, LineCap::Butt, t.item_hi); }
    for (v, c) in parts { let d = (v / u.total.max(1.0)) as f32 * std::f32::consts::TAU; let gap = if d > 0.08 { 0.025 } else { 0.0 }; if d > 0.004 { sh = sh.fill(ring_part(z / 2.0, z / 2.0 - 26.0, z / 2.0 - 2.0, a0 + gap, a0 + d - gap), c); } a0 += d; }
    let donut = el().size(z, z).self_center().child(canvas(sh).size(z, z).key(format!("donut-{range}")).transition(Transition::scale(0.8).combined(Transition::opacity())).transition_motion(Spring::new(0.7, 0.25), Spring::new(0.2, 0.0)))
        .child(col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(tx(m::dur(u.total), t.d(21.0, 650.0), t.text)).child(tx(format!("{} apps", u.apps.len()), t.f(11.5, 500.0), t.muted)));
    let top = s.set("topAppsLimit").as_u64().unwrap_or(25) as usize;
    let list = scroll_h("apps-list", 208.0).gap(2.0).mask_fade_y(0.0, 0.06).children(u.apps.iter().take(top).enumerate().map(|(i, a)| {
        let app = a.name.clone();
        row().key(format!("app-{}", a.name)).w_full().h(36.0).px(9.0).gap(10.0).center_y().radius(11.0).fill(Color::TRANSPARENT).hover_fill(t.item_hi).motion(SNAP).child(el().size(9.0, 9.0).radius(4.5).fill(if i < 8 { Color::srgb(PALETTE[i]) } else { t.faint }))
            .child(line(a.name.clone(), t.f(13.0, 600.0), t.text).grow(1.0)).children((a.cat != Cat::Neutral).then(|| icon(if a.cat == Cat::Productive { "zap" } else { "alert" }, 12.0, cat_color(a.cat)))).child(tx(m::dur(a.sec), t.m(11.5), t.muted)).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| open_rule_menu(s, &app, e))
    }));
    card(t).key("used").matched("c-0b").padding(22.0).gap(16.0).child(row().gap(10.0).center_y().child(icon("spark", 17.0, t.ink)).child(tx("Apps used", t.d(17.0, 600.0), t.text))).child(donut).child(list)
}
fn live(s: &S, t: &T) -> El {
    let v: Vec<_> = m::arr(s.d(), "usageSegments").iter().rev().take(8).collect();
    let c = card(t).key("live").padding(22.0).gap(8.0).child(row().gap(10.0).center_y().pb(5.0).child(icon("clock", 17.0, t.ink)).child(tx("Live records", t.d(17.0, 600.0), t.text)));
    if v.is_empty() { return c.child(empty(t, "clock", "Tracking starts as you switch apps")); }
    c.children(v.into_iter().map(|x| {
        let app = st(x, "appName");
        let when = crate::store::parse_date(&x["start"]).map(|d| d.with_timezone(&Local).format("%-I:%M %p").to_string()).unwrap_or_default();
        let cat = match m::rule(s.d(), app) { "productive" => Cat::Productive, "unproductive" => Cat::Unproductive, _ => Cat::Neutral };
        row().key(format!("rec-{}", st(x, "id"))).w_full().h(42.0).px(12.0).gap(12.0).radius(13.0).center_y().fill(t.item).motion(SOFT).child(el().w(3.0).h(20.0).radius(1.5).fill(cat_color(cat))).child(col().grow(1.0).min_w(0.0).child(line(app, t.f(13.0, 600.0), t.text)).children((!st(x, "windowTitle").trim().is_empty()).then(|| line(st(x, "windowTitle"), t.f(11.0, 450.0), t.muted))))
            .child(tx(when, t.m(11.0), t.muted)).child(tx(m::dur(x["durationSeconds"].as_f64().unwrap_or(0.0)), t.m(11.0), t.text).w(54.0).align(rune::Align::End)).transition(slide(-14.0).combined(Transition::opacity()))
    }))
}
fn pressure(s: &S, t: &T) -> El {
    let td = m::ymd(m::today());
    let mut v: Vec<_> = m::tops(s.d()).filter(|x| !m::done(x)).collect();
    v.sort_by(|a, b| st(a, "dueDate").cmp(st(b, "dueDate")).then(m::prio(st(a, "priority")).cmp(&m::prio(st(b, "priority")))));
    let over = v.iter().filter(|x| st(x, "dueDate") < td.as_str()).count();
    let c = card(t).key("pressure").padding(22.0).gap(8.0).child(row().w_full().justify_between().center_y().pb(5.0).child(row().gap(10.0).center_y().child(icon("target", 17.0, t.ink)).child(tx("Task pressure", t.d(17.0, 600.0), t.text))).child(tx(if over > 0 { format!("{over} overdue") } else { format!("{} open", v.len()) }, t.f(12.0, 600.0), if over > 0 { Color::srgb(BAD) } else { t.muted })));
    if v.is_empty() { return c.child(empty(t, "done", "Nothing waiting. Enjoy it.")); }
    c.children(v.into_iter().take(8).map(|x| {
        let id = st(x, "id").to_string();
        let (i2, late) = (id.clone(), st(x, "dueDate") < td.as_str());
        row().key(format!("press-{id}")).w_full().h(42.0).px(10.0).gap(10.0).radius(13.0).center_y().fill(t.item).hover_fill(t.item_hi).motion(SOFT)
            .child(ghost_btn(t, &format!("pc-{id}"), "circle", "Mark done", 28.0, super::tasks::prio_color(st(x, "priority")), move |s, tx| s.tick_task(&id, tx))).child(line(st(x, "title"), t.f(13.0, 600.0), t.text).grow(1.0)).child(tx(m::due_text(st(x, "dueDate")), t.f(12.0, 550.0), if late { Color::srgb(BAD) } else { t.muted }))
            .on_double_press(move |s: &mut S, tx: &mut Tx| s.task_sheet(Some(&i2), None, tx)).transition(Transition::opacity())
    }))
}
#[allow(unused)] fn _i() -> Item { Item::Line }
