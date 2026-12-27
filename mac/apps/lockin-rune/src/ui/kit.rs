//! The building blocks every screen is made of: glass, text, buttons, pills, sliders, inputs.

use crate::{icons, state::S, theme::T};
use rune::{BackdropBlur, Color, Cursor, Curve, Easing, El, LineCap, Live, MotionBlur, Phase, Tween, Pixels, ScrollSpec, Shape, Spring, SurfaceFit, TextEdit, TextStyle, Transition, Tx, canvas, col, el, row, text, text_input};

use std::{cell::{Cell, RefCell}, collections::HashMap, time::{Duration, Instant}};

pub const SNAP: Spring = Spring::new(0.34, 0.16);
pub const SOFT: Spring = Spring::new(0.5, 0.12);
pub const GLIDE: Spring = Spring::new(0.42, 0.24);
/// A quick side-to-side "no".
pub const WOBBLE: Spring = Spring::new(0.3, 0.72);
pub type Do = std::rc::Rc<dyn Fn(&mut S, &mut Tx)>;
pub fn act(f: impl Fn(&mut S, &mut Tx) + 'static) -> Do { std::rc::Rc::new(f) }

// ───────── text and icons ─────────
pub fn tx(s: impl Into<String>, f: TextStyle, c: Color) -> El { text(s.into()).font(f).color(c) }
/// One line that ends in a soft fade instead of being cut.
pub fn line(s: impl Into<String>, f: TextStyle, c: Color) -> El { text(s.into()).font(f).color(c).truncate_fade().min_w(0.0).shrink() }
pub fn cap(t: &T, s: &str) -> El { tx(s.to_uppercase(), t.f(10.5, 600.0).tracking(1.3), t.muted) }
pub fn icon(name: &str, size: f32, c: Color) -> El { icon_w(name, size, 1.9, c) }
pub fn icon_w(name: &str, size: f32, w: f32, c: Color) -> El {
    let mut s = Shape::new().view_box(24.0, 24.0);
    for d in icons::paths(name) { s = if matches!(name, "play" | "pause_fill") { s.fill_svg(d, c).stroke_svg(d, w, LineCap::Round, c) } else { s.stroke_svg(d, w, LineCap::Round, c) }; }
    canvas(s).size(size, size)
}

// ───────── surfaces ─────────
/// A glass card: tint over a live blur, lit along the top edge, with a faint corner glow.
pub fn card(t: &T) -> El { glass(col(), t, t.panel, 24.0) }
pub fn glass(e: El, t: &T, fill: Color, r: f32) -> El {
    let e = e.radius(r * t.round).continuous_corners().fill(fill).border_gradient(1.0, t.rim, t.rim_low);
    if t.blur > 0.5 { e.backdrop_blur(BackdropBlur::new(t.blur).saturate(1.35)) } else { e }
}
/// Menus and windows that float over everything.
pub fn floating(t: &T, r: f32) -> El {
    let e = col().radius(r * t.round).continuous_corners().fill(t.pop).border_gradient(1.0, t.rim, t.rim_low).shadow(24.0, 60.0, Color::BLACK.alpha(0.5));
    if t.calm { e.fill(t.pop.alpha(0.98)) } else { e.backdrop_blur(BackdropBlur::new(38.0).saturate(1.5)) }
}
// ───────── motion ─────────
struct Scrolled { at: [f32; 2], when: Instant, v: [f32; 2], live: Live<[f32; 2]> }
// ───────── phones ─────────
/// What a phone keeps for itself: the camera's edge, its own bar below, the keyboard. All 0 on a computer.
#[derive(Clone, Copy, Default)]
pub struct Edge { pub top: f32, pub low: f32, pub keys: f32, pub side: f32, /** what the bottom bars cover */ pub bars: f32 }
thread_local! { static EDGE: Cell<Edge> = const { Cell::new(Edge { top: 0.0, low: 0.0, keys: 0.0, side: 0.0, bars: 0.0 }) }; }
pub fn set_edge(e: Edge) { EDGE.set(e) }
pub fn edge() -> Edge { EDGE.get() }
pub fn phone() -> bool { crate::os::phone() }
/// The height of the page buttons at the bottom of a phone.
pub const TABS: f32 = 60.0;
/// The space around a page, and what it leaves free below its last card.
pub fn gutter() -> f32 { if phone() { 16.0 } else { 28.0 } }
pub fn below() -> f32 { if phone() { edge().bars + 20.0 } else { 140.0 } }

thread_local! {
    /// Which way pages are sliding, how strong the motion blur is (0 = off), and whether it's for pages and for scrolling.
    static MOVE: Cell<(f32, f32, bool, bool)> = const { Cell::new((1.0, 0.0, true, true)) };
    static ENTER: RefCell<Option<Tween<[f32; 4]>>> = const { RefCell::new(None) };
    static SCROLLS: RefCell<HashMap<String, Scrolled>> = RefCell::new(HashMap::new());
}
pub fn set_motion(dir: f32, blur: f32, pages: bool, scroll: bool) { MOVE.set((if dir == 0.0 { 1.0 } else { dir }, blur, pages, scroll)); }
/// A sideways step in the direction the pages are moving.
pub fn slide(by: f32) -> Transition { Transition::offset(by * MOVE.get().0, 0.0) }
fn scrolled(key: &str) -> Live<[f32; 2]> { SCROLLS.with_borrow_mut(|m| m.entry(key.to_string()).or_insert_with(|| Scrolled { at: [f32::NAN; 2], when: Instant::now(), v: [0.0; 2], live: Live::new([0.0, 0.0]) }).live.clone()) }
/// The pages start sliding: smear their cards sideways, then let go as the slide settles.
/// The page leaving is on screen already, so a pulse reaches it. New cards join a pulse at rest, so
/// theirs is a track that starts when they appear.
pub fn whoosh(dir: f32) {
    if !MOVE.get().2 { return ENTER.set(None); }
    scrolled("page").pulse([dir * 1300.0, 0.0], [0.0, 0.0], Duration::from_millis(120));
    ENTER.set(Some(Tween::linear([dir * 1700.0, 0.0, 0.0, 0.0], [0.0; 4], Duration::from_millis(380))));
}
/// Turns scroll positions into speed, in points a second.
fn watch(e: El, key: &str) -> El {
    if MOVE.get().1 <= 0.0 || !MOVE.get().3 { return e; }
    let key = key.to_string();
    e.on_scroll_offset(move |p| SCROLLS.with_borrow_mut(|m| {
        let Some(s) = m.get_mut(&key) else { return };
        let dt = s.when.elapsed().as_secs_f32();
        let d = [p.offset[0] - s.at[0], p.offset[1] - s.at[1]];
        (s.at, s.when) = (p.offset, Instant::now());
        // the first report, or a jump rather than a scroll: nothing to smear
        if !(d[0].is_finite() && d[1].is_finite()) || dt > 0.12 { s.v = [0.0; 2]; return; }
        let dt = dt.max(1.0 / 240.0);
        for i in 0..2 { s.v[i] = s.v[i] * 0.45 + (d[i] / dt).clamp(-6000.0, 6000.0) * 0.55; }
        // lets go by itself when the reports stop, as a scroll view says nothing when it comes to rest
        s.live.pulse(s.v, [0.0, 0.0], Duration::from_millis(40));
    }))
}
/// Blur along the way a thing moves, like a camera shutter: its own motion, and the scroll it sits in.
/// Each card carries its own, so the glass behind it stays put.
pub fn smear(e: El, scroll: Option<&str>) -> El {
    let k = MOVE.get().1;
    if k <= 0.0 { return e; }
    let e = e.motion_blur(MotionBlur::auto().with_frame_dt(k / 24.0).with_shutter_angle(360.0).with_max_radius(6.0 + 34.0 * k).with_smooth_shutter(true));
    match scroll { Some(key) => e.live_motion_blur(scrolled(key).smooth(Spring::new(0.16, 0.0))), None => e }
}
/// A plain wrapper between a page and its cards. Rune fades in anything new by default, and a fading
/// wrapper takes the frost off all the glass inside it, so wrappers say they just appear.
pub fn still(e: El) -> El { e.transition(Transition::none()) }
/// How windows, menus and messages arrive. Frost shows nothing while its panel is itself being blurred
/// or sits in something that is fading, so these only move, and their own fade is over at once.
pub fn pop(way: Transition) -> Transition {
    let mut way = way.combined(Transition::opacity());
    way.insertion.opacity_window = (0.0, 0.3);
    way
}
/// A small control lying straight on the wallpaper: frosted like the panels around it.
pub fn frost(e: El, t: &T) -> El { let e = e.fill(t.panel.alpha(t.panel.a.max(0.10))); if t.blur > 0.5 { e.backdrop_blur(BackdropBlur::new(t.blur).saturate(1.35)) } else { e } }
/// Cards glide in sideways one after another when a page opens.
pub fn rise(e: El, i: usize, t: &T) -> El {
    if t.calm { return e.transition(Transition::opacity()); }
    let e = smear(e, Some("page"));
    let e = if t.motion > 0.0 { ENTER.with_borrow(|w| match w { Some(w) => e.live_motion_blur_affine(w), None => e }) } else { e };
    let mut way = Transition::opacity().combined(slide(110.0));
    // Frosted glass only shows once a card has finished fading in, so that is over early, under the blur.
    way.insertion.opacity_window = (0.0, 0.22);
    e.transition(way).transition_motion(Spring::new(0.5, 0.06), Curve::tween(0.12, Easing::EASE_OUT)).enter_delay(0.02 * i.min(10) as f32)
}
/// Scrolls inside a set height, or (`fit`) takes its content's height until it runs out of room.
pub fn scroll_h(key: &str, h: f32) -> El { smear(watch(col().key(key.to_string()).w_full().h(h).scroll(ScrollSpec::default()), key), Some(key)) }
pub fn scroll_fit(key: &str) -> El { smear(watch(col().key(key.to_string()).w_full().min_h(0.0).shrink().scroll(ScrollSpec::default()), key), Some(key)) }
/// A page's own scroller: its cards blur one by one (see `rise`).
pub fn scroller(key: &str) -> El { scrolled("page"); watch(col().key(key.to_string()).w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()), "page") }

/// The ring the keyboard moves from row to row.
pub fn mark(e: El, s: &S, t: &T, id: &str, r: f32) -> El {
    // (a stand-in keeps the row's other parts in the same places, or they would all re-enter)
    if !s.on_row(id) { return e.child(el().key("no-cursor").pin(Some(0.0), Some(0.0), None, None)); }
    e.child(el().key("cursor").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(r).border(2.0, t.ink).fill(t.accent.alpha(0.10)).matched("cursor").matched_motion(SNAP).transition(Transition::opacity()))
}

// ───────── buttons ─────────
pub fn press(e: El, label: &str, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    e.role("button").label(label.to_string()).focusable(true).cursor(Cursor::Pointer).press_scale(0.95).motion(SNAP).on_press(f)
}
pub fn icon_btn(t: &T, key: &str, name: &str, label: &str, size: f32, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    press(row().key(key.to_string()).size(size, size).radius(size / 2.0).center().fill(t.item).hover_fill(t.item_hi).child(icon(name, size * 0.46, t.text)), label, f)
}
pub fn ghost_btn(t: &T, key: &str, name: &str, label: &str, size: f32, c: Color, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    press(row().key(key.to_string()).size(size, size).radius(size / 2.0).center().fill(Color::TRANSPARENT).hover_fill(t.item_hi).child(icon(name, size * 0.54, c)), label, f)
}
pub fn btn(t: &T, key: &str, ic: &str, label: &str, primary: bool, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let c = if primary { t.on_accent } else { t.text };
    let b = row().key(key.to_string()).h(36.0).px(15.0).gap(7.0).radius(18.0).center();
    let b = if primary { b.gradient(t.accent.mix(Color::WHITE, 0.10), t.accent).shadow(6.0, 18.0, t.accent.alpha(0.32)) } else { b.fill(t.item).hover_fill(t.item_hi).border(1.0, t.line) };
    let b = if ic.is_empty() { b } else { b.child(icon(ic, 15.0, if primary { c } else { t.ink })) };
    press(b.child(tx(label, t.f(13.0, 600.0), c)), label, f)
}
pub fn chip(t: &T, key: &str, label: &str, on: bool, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    press(row().key(key.to_string()).h(30.0).px(13.0).radius(15.0).center().fill(if on { t.accent.alpha(0.22) } else { t.item }).hover_fill(if on { t.accent.alpha(0.3) } else { t.item_hi }).border(1.0, if on { t.accent.alpha(0.6) } else { t.line }).child(tx(label, t.f(12.5, 600.0), if on { t.text } else { t.muted })), label, f).checked(on)
}
/// A pill with one highlight that glides to the chosen option.
pub fn seg(t: &T, key: &str, opts: &[(String, String)], cur: &str, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> El {
    let f = std::rc::Rc::new(f);
    row().key(key.to_string()).h(36.0).padding(3.0).radius(18.0).fill(t.item).border(1.0, t.line).children(opts.iter().map(|(id, label)| {
        let on = id == cur;
        let (g, v) = (f.clone(), id.clone());
        let b = row().key(format!("{key}-{id}")).h_full().px(if phone() && opts.len() > 4 { 9.0 } else { 13.0 }).radius(15.0).center();
        let b = if on { b.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(15.0).fill(t.item_hi.alpha(0.17)).border_gradient(1.0, t.rim, t.rim_low).matched(format!("{key}-pill")).matched_motion(GLIDE)) } else { b };
        press(b.child(tx(label.clone(), t.f(12.5, 600.0), if on { t.text } else { t.muted }).key("lb")), label, move |s: &mut S, tx: &mut Tx| g(s, &v, tx)).checked(on)
    }))
}
pub fn opts(l: &[(&str, &str)]) -> Vec<(String, String)> { l.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }
pub fn switch(t: &T, key: &str, label: &str, on: bool, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    el().key(key.to_string()).role("switch").label(label.to_string()).checked(on).focusable(true).cursor(Cursor::Pointer).size(44.0, 26.0).radius(13.0)
        .fill(if on { t.accent } else { t.item_hi }).motion(GLIDE).on_press(f)
        .child(el().size(20.0, 20.0).radius(10.0).fill(Color::WHITE).shadow(2.0, 5.0, Color::BLACK.alpha(0.3)).absolute(if on { 21.0 } else { 3.0 }, 3.0))
}
/// A slider. `f` gets the value and whether the drag ended.
pub fn slider(t: &T, key: &str, label: &str, v: f64, lo: f64, hi: f64, step: f64, f: impl Fn(&mut S, f64, bool, &mut Tx) + 'static) -> El {
    let k = (((v - lo) / (hi - lo)).clamp(0.0, 1.0)) as f32;
    let f = std::rc::Rc::new(f);
    let g = f.clone();
    row().key(key.to_string()).role("slider").label(label.to_string()).focusable(true).h(22.0).w_full().center_y().cursor(Cursor::Pointer).hit()
        .child(el().w_full().h(5.0).radius(2.5).fill(t.item_hi).child(el().h(5.0).radius(2.5).w_frac(k).gradient(t.accent.mix(t.accent2, 0.35), t.accent).motion(Spring::new(0.16, 0.0))))
        .child(row().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center_y().child(el().w_frac(k).h(1.0).motion(Spring::new(0.16, 0.0))).child(el().size(0.0, 0.0).child(el().size(15.0, 15.0).radius(7.5).fill(Color::WHITE).shadow(2.0, 6.0, Color::BLACK.alpha(0.35)).absolute(-7.5, -7.5))))
        .on_drag(move |s: &mut S, d, tx| { let u = ((d.x / d.w.max(1.0)) as f64).clamp(0.0, 1.0); let v = ((lo + u * (hi - lo)) / step).round() * step; f(s, v.clamp(lo, hi), d.phase == Phase::Up, tx); })
        .on_key(move |s: &mut S, k, tx| { let by = match k.key { rune::Key::Left => -step, rune::Key::Right => step, _ => return false }; g(s, (v + by).clamp(lo, hi), true, tx); true })
}
/// A slider under its label, with the value on the right.
pub fn field_slider(t: &T, key: &str, label: &str, val: String, v: f64, lo: f64, hi: f64, step: f64, f: impl Fn(&mut S, f64, bool, &mut Tx) + 'static) -> El {
    col().w_full().gap(4.0).child(row().w_full().justify_between().child(tx(label, t.f(12.5, 500.0), t.muted)).child(tx(val, t.m(11.5), t.text))).child(slider(t, key, label, v, lo, hi, step, f))
}
pub fn input(t: &T, key: &str, e: &TextEdit, ph: &str, edit: impl Fn(&mut S) -> Option<&mut TextEdit> + 'static) -> El {
    text_input(e, t.f(14.0, 500.0)).key(format!("in-{key}")).label(ph.to_string()).single_line().placeholder(ph.to_string(), t.faint).color(t.text).caret(t.accent, t.accent.alpha(0.32))
        .h(42.0).px(14.0).py((42.0 - 14.0 * t.fs * 1.36) / 2.0).w_full().radius(13.0).fill(t.item).border(1.0, t.line).focus_border(t.accent.alpha(0.75)).motion(SNAP).cursor(Cursor::Text)
        .on_edit_opt(edit)
}
pub fn toggle_row(t: &T, key: &str, title: &str, on: bool, f: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let c = tx(title, t.f(13.5, 600.0), t.text).grow(1.0).min_w(0.0);
    row().w_full().gap(14.0).center_y().child(c).child(switch(t, key, title, on, f))
}

// ───────── pictures ─────────
/// A rounded picture, or a tinted tile with an icon until there is one.
pub fn art(t: &T, px: Option<Pixels>, size: f32, r: f32, ic: &str, tint: Color) -> El {
    match px {
        Some(p) => el().size(size, size).radius(r).continuous_corners().pixels_fit(&p, SurfaceFit::Fill).border(1.0, t.line),
        None => row().size(size, size).radius(r).continuous_corners().center().fill(tint.alpha(0.18)).border(1.0, t.line).child(icon(ic, size * 0.44, tint)),
    }
}
/// A ring that fills to `v` (0-1); `live` carries the sweep, so it glides without a rebuild.
#[allow(clippy::too_many_arguments)]
pub fn ring(key: &str, size: f32, w: f32, v: f32, track: Color, a: Color, b: Color, live: &Live<[f32; 2]>) -> El {
    let r = (size - w) / 2.0;
    let c = [size / 2.0, size / 2.0];
    let arc = || -> Vec<[f32; 2]> { (0..=96).map(|i| { let g = -std::f32::consts::FRAC_PI_2 + i as f32 / 96.0 * std::f32::consts::TAU; [c[0] + g.cos() * r, c[1] + g.sin() * r] }).collect() };
    live.set([0.0, v.clamp(0.0, 1.0)]);
    el().key(key.to_string()).size(size, size)
        .child(canvas(Shape::new().stroke(arc(), w, track)).size(size, size).absolute(0.0, 0.0))
        .child(canvas(Shape::new().stroke_with(arc(), false, w, LineCap::Round, a.mix(b, 0.12))).live_trim(live.smooth(Spring::new(0.9, 0.05))).opacity(if v > 0.004 { 1.0 } else { 0.0 }).size(size, size).absolute(0.0, 0.0))
}
pub fn empty(t: &T, ic: &str, msg: &str) -> El {
    col().w_full().py(46.0).gap(12.0).items_center().child(icon_w(ic, 42.0, 1.2, t.faint)).child(tx(msg, t.f(13.5, 500.0), t.muted))
}
pub fn heading(t: &T, title: &str, sub: &str) -> El { col().gap(3.0).min_w(0.0).child(tx(title, t.d(27.0, 600.0), t.text)).children((!sub.is_empty()).then(|| tx(sub, t.f(13.0, 500.0), t.muted))) }
