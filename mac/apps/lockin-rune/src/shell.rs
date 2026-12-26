//! What lives outside the page: the menu bar item, the block screen, the window and its keys.

use crate::{model as m, state::{HANDLE, PAGES, S}, store, theme::hex, ui::kit::*};
use rune::{AppHandle, Color, Cx, DisplayTarget, El, Family, Key, KeyEvent, KeyPolicy, LoopSpec, OverlayHandle, OverlayInput, OverlayLevel, OverlayOptions, OverlayPlacement, OverlaySpec, Pixels, Spring, SurfaceFit, TextStyle, Transition, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx, col, el, row};
use serde_json::json;
use std::cell::RefCell;
use std::sync::{Mutex, OnceLock, atomic::{AtomicBool, Ordering::Relaxed}};

pub const APP_ID: &str = "com.epicn.lockin";
pub fn login() -> rune::login_item::LoginItemOptions { rune::login_item::LoginItemOptions::new().app_id(APP_ID).display_name("Lockin") }

// ───────── menu bar ─────────
thread_local! { static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) }; }
static LAST: Mutex<String> = Mutex::new(String::new());
pub static QUITTING: AtomicBool = AtomicBool::new(false);

fn menu(s: &S) -> Vec<TrayItem> {
    let (cur, to) = if s.mode() == "lockin" { ("Lock-in", "Normal") } else { ("Normal", "Lock-in") };
    let row = |id: &str, l: String, on: bool| TrayItem::Action { id: id.into(), label: l, enabled: on };
    let mut times = vec![row("mode:0", "No timer".into(), true), TrayItem::Separator];
    for (l, n) in store::presets(s.d()) { times.push(row(&format!("mode:{n}"), l, true)); }
    let mut v = vec![row("toggle", if s.visible { "Hide Lockin" } else { "Show Lockin" }.into(), true), TrayItem::Separator, row("m", format!("Mode: {cur}"), false), TrayItem::Submenu { label: format!("Switch to {to}"), enabled: true, items: times }];
    if s.d()["modeSwitchTimer"]["active"] == json!(true) { v.push(row("left", format!("{cur} ends in {}", store::format_countdown(store::mode_timer_remaining(s.d(), chrono::Utc::now()))), false)); v.push(row("cancel", "Cancel timer".into(), true)); }
    v.extend([TrayItem::Separator, row("quit", "Quit Lockin".into(), true)]);
    v
}
/// Runs on the UI thread. Touches the menu bar only when something in it changed.
pub fn tray_refresh(s: &S) {
    if s.headless { return; }
    let left = (s.d()["modeSwitchTimer"]["active"] == json!(true)).then(|| store::format_countdown(store::mode_timer_remaining(s.d(), chrono::Utc::now())));
    let title = match &left { Some(l) => format!(" {l}"), None if s.mode() == "lockin" => " Lock-in".into(), None => String::new() };
    let key = format!("{title}{}{}{}", s.visible, s.mode(), s.d()["lockIn"]["presets"]);
    if std::mem::replace(&mut *LAST.lock().unwrap(), key.clone()) == key { return; }
    TRAY.with(|t| if let Some(t) = &*t.borrow() { t.set_title(&title); t.set_menu(menu(s)); });
}
pub fn start_tray(s: &S, h: AppHandle<S>) {
    let Ok(ic) = TrayIcon::from_png(include_bytes!("../assets/tray.png")) else { return };
    let spec = TraySpec::new(APP_ID, "Lockin", ic.point_size(18.0, 18.0).template(true)).tooltip("Lockin").menu(menu(s)).menu_on_primary_click(true);
    let t = Tray::new(spec, move |e| if let TrayEvent::Menu(id) = e {
        match id.as_str() {
            "toggle" => h.update(|s, tx| if s.visible { hide(s, tx) } else { show() }),
            "cancel" => h.update(|s, _| { s.store.data["modeSwitchTimer"] = store::default_mode_timer(); s.save(); tray_refresh(s); }),
            "quit" => { h.update(|s, tx| quit(s, tx)); }
            x => if let Some(n) = x.strip_prefix("mode:").and_then(|n| n.parse::<i64>().ok()) { h.update(move |s, _| { let l = s.mode() != "lockin"; s.set_mode(l, (n > 0).then_some(n)); }) }
        }
    });
    match t { Ok(t) => TRAY.with(|x| *x.borrow_mut() = Some(t)), Err(e) => eprintln!("menu bar: {e:?}") }
}
pub fn quit(s: &mut S, tx: &mut Tx) { crate::selftest::note("quit"); QUITTING.store(true, Relaxed); s.flush_wait(); tx.quit(); }
/// Bring the window back, with its Dock icon.
pub fn show() { if let Some(h) = HANDLE.get() { h.set_dock_icon(true); h.open(); h.update(|s, _| { if !s.visible { s.shown(); } tray_refresh(s); }); } }
/// Everything stops except tracking, timers and the menu bar.
pub fn hide(s: &mut S, tx: &mut Tx) { s.hidden(tx); tray_refresh(s); if let Some(h) = HANDLE.get() { h.close(); h.set_dock_icon(false); } }
pub fn closed(s: &mut S, tx: &mut Tx) { if QUITTING.load(Relaxed) || !s.visible { return; } s.hidden(tx); tray_refresh(s); if let Some(h) = HANDLE.get() { h.set_dock_icon(false); } }

// ───────── block screen ─────────
pub struct Block { pub title: String, text: String, pic: Option<Pixels>, dim: f32, up: bool }
impl Default for Block { fn default() -> Block { Block { title: "LOCK IN.".into(), text: String::new(), pic: None, dim: 0.55, up: false } } }
static OVER: OnceLock<OverlayHandle<Block>> = OnceLock::new();
pub fn set_overlay(o: OverlayHandle<Block>) { OVER.set(o).ok(); }
pub fn overlay() -> OverlaySpec<Block> {
    OverlaySpec::new("Lockin block", (1440.0, 900.0), |b: &Block, cx: &mut Cx<Block>| block_view(b, cx)).options(OverlayOptions { display: DisplayTarget::UnderPointer, placement: Some(if crate::selftest::on() { OverlayPlacement::Rect { x: 20.0, y: 500.0, width: 480.0, height: 300.0 } } else { OverlayPlacement::FullScreen }), level: OverlayLevel::AboveStatus, input: OverlayInput::All, keys: KeyPolicy::OnDemand, prewarm: false, ..Default::default() })
}
pub fn block_text(t: &str, app: &str) -> String { let app = if app.is_empty() { "this app" } else { app }; if t.trim().is_empty() { format!("You marked {app} unproductive.") } else { t.replace("{app}", app) } }
pub fn block_open(s: &S, app: &str) {
    let b = s.block_cfg();
    let (title, text, dim) = (m::s(&b, "title").trim().to_string(), block_text(m::s(&b, "text"), app), b["dim"].as_f64().unwrap_or(0.55) as f32);
    let pic = s.pic(m::s(&b, "img"), 1600.0);
    if let Some(o) = OVER.get() { o.update(move |x, _| *x = Block { title: if title.is_empty() { "LOCK IN.".into() } else { title }, text, pic, dim, up: true }); o.show(); }
}
/// Whether the screen was last drawn up or empty.
pub static DRAWN: AtomicBool = AtomicBool::new(false);
pub fn block_close() { if let Some(o) = OVER.get() { o.after_hidden(|_, _| DRAWN.store(false, Relaxed)); o.update(|x, _| x.up = false); o.hide(); } }

fn block_view(b: &Block, cx: &mut Cx<Block>) -> El { let (w, h) = cx.window_size(); DRAWN.store(b.up, Relaxed); block_draw(b, w, h) }
/// The same screen inside the main window, for headless pictures.
pub fn demo_block(w: f32, h: f32) -> El { let b = Block { text: block_text("", "YouTube"), up: true, ..Default::default() }; block_draw(&b, w, h).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)) }
fn block_draw(b: &Block, w: f32, h: f32) -> El {
    let end = |snooze: bool| move |_: &mut Block, _: &mut Tx| { if let Some(h) = HANDLE.get() { h.update(move |s, _| s.end_block(snooze)); } };
    let root = el().w_full().h_full();
    if !b.up { return root; }
    let btn = |key: &str, label: &str, main: bool| row().key(key.to_string()).role("button").label(label.to_string()).focusable(true).cursor(rune::Cursor::Pointer).h(54.0).px(30.0).radius(27.0).center().fill(if main { Color::WHITE } else { Color::WHITE.alpha(0.1) }).border(1.0, Color::WHITE.alpha(0.35)).hover_scale(1.04).press_scale(0.96).motion(SNAP).child(tx(label, TextStyle::new(16.0, 680.0), if main { Color::srgb(0x5a0710) } else { Color::WHITE }));
    root.child(block_face(b.pic.clone(), &b.title, &b.text, b.dim, (w.min(h * 1.7) / 1440.0).max(0.6), true, [w, h]).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).key("face").transition(Transition::opacity()))
        .child(row().pin(Some(0.0), None, Some(0.0), Some(h * 0.17)).justify_center().gap(14.0).child(btn("back", "OK, I'm back.", true).on_press(end(false))).child(btn("minute", "Give me a minute", false).on_press(end(true))).transition(Transition::offset(0.0, 30.0).combined(Transition::opacity())).enter_delay(0.35))
}
/// The red screen itself, at scale `k`; Settings shows a small still one.
pub fn block_face(pic: Option<Pixels>, title: &str, text: &str, dim: f32, k: f32, live: bool, [w, h]: [f32; 2]) -> El {
    let r = |h: u32| Color::srgb(h);
    let pinned = || el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let mut f = el().fill(r(0x2a0409)).child(pinned().radial_gradient([0.5, 0.42], [w * 0.75, h * 0.8], [(0.0, r(0xd31a2b)), (0.55, r(0x7a0a17)), (1.0, r(0x24030a))]));
    if let Some(p) = pic { f = f.child(pinned().pixels_fit(&p, SurfaceFit::Fill)).child(pinned().fill(r(0x140205).alpha(dim))); }
    let glow = pinned().radial_gradient([0.5, 0.42], [w * 0.5, h * 0.55], [(0.0, r(0xff4a55).alpha(0.32)), (1.0, r(0xff4a55).alpha(0.0))]);
    f = f.child(if live { glow.looping(LoopSpec::opacity(2.6, 0.0, 0.25, 1.0)) } else { glow });
    let mut words = row().gap(34.0 * k).justify_center();
    for (i, w) in title.split_whitespace().enumerate() {
        let e = tx(w, TextStyle::new(188.0 * k, 700.0).lh(190.0 * k).tracking(-5.0 * k).family(Family::Named("Space Grotesk")), Color::WHITE).key(format!("w{i}"));
        words = words.child(if live { e.transition(Transition::scale(1.7).combined(Transition::opacity()).combined(Transition::blur(18.0))).transition_motion(Spring::new(0.5, 0.18), Spring::new(0.2, 0.0)).enter_delay(0.06 + 0.12 * i as f32) } else { e });
    }
    f.child(col().pin(Some(0.0), Some(0.0), Some(0.0), Some(if live { 120.0 * k } else { 0.0 })).center().gap(18.0 * k).child(words).child(tx(text, TextStyle::new((23.0 * k).max(11.0), 550.0).lh(32.0 * k.max(0.5)), Color::WHITE.alpha(0.82))))
}

// ───────── asking for access ─────────
/// The card that floats over System Settings while access is missing. Its icon can be dragged into the list too.
#[derive(Default)]
pub struct Guide { app: Option<std::path::PathBuf>, pic: Option<Pixels>, done: bool, up: bool }
static GUIDE: OnceLock<OverlayHandle<Guide>> = OnceLock::new();
static WATCHING: AtomicBool = AtomicBool::new(false);
pub fn set_guide(o: OverlayHandle<Guide>) { GUIDE.set(o).ok(); }
pub fn guide() -> OverlaySpec<Guide> {
    OverlaySpec::new("Lockin access", (560.0, 116.0), |g: &Guide, _: &mut Cx<Guide>| guide_view(g)).options(OverlayOptions { display: DisplayTarget::UnderPointer, placement: Some(OverlayPlacement::Edge { edge: rune::ScreenEdge::Top, margin: 44.0, align: rune::Align::Center, inset: 0.0 }), level: OverlayLevel::AboveStatus, input: OverlayInput::Regions, ..Default::default() })
}
/// The app this copy runs from.
fn bundle() -> Option<std::path::PathBuf> { std::env::current_exe().ok()?.ancestors().find(|p| p.extension().is_some_and(|e| e == "app")).map(Into::into) }
/// Opens the Accessibility list in System Settings and the app in Finder, side by side, ready to drag across.
pub fn ask_access(s: &S) {
    if s.headless { return; }
    let app = bundle();
    if let Some(o) = GUIDE.get() { let (app, pic) = (app.clone(), s.app_icon()); o.update(move |g, _| *g = Guide { app, pic, done: false, up: true }); o.show(); }
    std::thread::spawn(move || {
        let open = |a: &[&std::ffi::OsStr]| { let _ = std::process::Command::new("/usr/bin/open").args(a).status(); };
        open(&["x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility".as_ref()]);
        std::thread::sleep(std::time::Duration::from_millis(900));
        if let Some(p) = &app { open(&["-R".as_ref(), p.as_os_str()]); }
        // notice the moment it is switched on, for up to ten minutes
        if WATCHING.swap(true, Relaxed) { return; }
        for _ in 0..600 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if !lockin_core::accessibility_trusted(false) { continue; }
            if let Some(h) = HANDLE.get() { h.update(|s, _| s.trusted = true); }
            if let Some(o) = GUIDE.get() { o.update(|g, _| g.done = true); std::thread::sleep(std::time::Duration::from_millis(2200)); shut_guide(); }
            break;
        }
        WATCHING.store(false, Relaxed);
    });
}
fn shut_guide() { if let Some(o) = GUIDE.get() { o.update(|g, _| g.up = false); o.hide(); } }
/// The same card inside the main window, for headless pictures.
pub fn demo_guide(s: &S) -> El { row().pin(Some(0.0), Some(44.0), Some(0.0), None).justify_center().child(guide_view(&Guide { app: None, pic: s.app_icon(), done: false, up: true }).size(560.0, 116.0)) }
fn guide_view(g: &Guide) -> El {
    let root = el().w_full().h_full().padding(8.0);
    if !g.up { return root; }
    let (f, w) = (|z: f32, b: f32| TextStyle::new(z, b).lh(z * 1.36), Color::WHITE);
    let face = match &g.pic { Some(p) => el().size(68.0, 68.0).pixels_fit(p, SurfaceFit::Fit), None => el().size(68.0, 68.0).radius(16.0).fill(w.alpha(0.12)) };
    let app = g.app.clone();
    let face = face.key("app").hit().cursor(rune::Cursor::Grab).hover_scale(1.06).motion(SNAP).drag_out(move |_: &Guide| app.as_ref().map(|p| rune::DragItem::new().file(p)));
    let words = if g.done { col().grow(1.0).gap(3.0).child(tx("Lockin has access", f(16.0, 680.0), w)) }
        else { col().grow(1.0).min_w(0.0).gap(4.0).child(tx("Drag Lockin into the list, then switch it on", f(15.5, 680.0), w).wrap()).child(tx("Already there? Remove it with − first.", f(12.5, 500.0), w.alpha(0.62)).wrap()) };
    let end = if g.done { row().size(30.0, 30.0).radius(15.0).center().fill(Color::srgb(crate::theme::OK)).child(icon_w("check", 17.0, 3.0, Color::srgb(0x08130c))) }
        else { row().key("shut").role("button").label("Close").size(28.0, 28.0).radius(14.0).center().hit().cursor(rune::Cursor::Pointer).fill(w.alpha(0.08)).hover_fill(w.alpha(0.18)).on_press(|_: &mut Guide| shut_guide()).child(icon("x", 14.0, w.alpha(0.8))) };
    root.child(row().w_full().h_full().hit().px(18.0).gap(16.0).center_y().radius(28.0).continuous_corners().fill(Color::srgb(0x141519).alpha(0.96)).border(1.0, w.alpha(0.14)).child(face).child(words).child(end)
        .transition(Transition::offset(0.0, -40.0).combined(Transition::opacity())).transition_motion(Spring::new(0.5, 0.2), Spring::new(0.25, 0.0)))
}

// ───────── keys ─────────
/// Every shortcut. Typing in a field, or an open window or menu, keeps its keys.
pub fn keys(s: &mut S, e: &KeyEvent, tx: &mut Tx) -> bool {
    if e.mods.cmd || matches!(e.key, Key::Command(_)) {
        let c = match &e.key { Key::Command(c) => *c, Key::Text(t) => t.chars().next().unwrap_or(' '), _ => return false };
        match c {
            '1'..='7' if s.modal.is_none() => s.go(c as usize - '1' as usize),
            '=' | '+' => s.zoom(1), '-' => s.zoom(-1), '0' => s.zoom(0),
            'w' | 'h' | 'q' => hide(s, tx), _ => return false,
        }
        return true;
    }
    if s.placing.is_some() { match e.key { Key::Escape => s.placed(false), Key::Enter => s.placed(true), _ => return false } return true; }
    if e.key == Key::Escape && s.menu.is_none() && s.modal.is_none() {
        if s.focus_view { s.focus_view = false; return true; }
        if s.corners() { s.set_corners(false); return true; }
        if s.full { s.full = false; tx.set_full_screen(false); return true; }
    }
    if s.modal.is_some() || s.menu.is_some() || e.mods.ctrl || e.mods.alt || tx.focused().is_some_and(|k| k.rsplit('/').next().is_some_and(|k| k.starts_with("in-"))) { return false; }
    let sh = e.mods.shift;
    match &e.key {
        Key::Text(t) if t == " " || t.eq_ignore_ascii_case("k") => { let p = s.play.playing; s.set_playing(!p, tx); }
        Key::Text(t) if t.eq_ignore_ascii_case("f") => if sh || t == "F" { s.full = !s.full; tx.set_full_screen(s.full); } else { s.focus_view = !s.focus_view; },
        Key::Text(t) if t.eq_ignore_ascii_case("c") => { let c = s.corners(); s.set_corners(!c); }
        Key::Left => if sh { s.step(-1, false, tx) } else { let p = s.play.pos - 10.0; s.seek_to(p) },
        Key::Right => if sh { s.step(1, false, tx) } else { let p = s.play.pos + 10.0; s.seek_to(p) },
        Key::Up | Key::Down => { let d = if e.key == Key::Up { 1 } else { -1 }; if sh { let n = (s.page as i64 - d).clamp(0, PAGES.len() as i64 - 1); s.go(n as usize) } else { let v = s.vol() + 0.05 * d as f64; s.set_vol(v) } }
        _ => return false,
    }
    true
}
#[allow(unused)] fn _h() { hex(""); }

/// The Dock's Quit, and utilities that quit apps without a window, only send it to the menu bar.
/// Its own Quit, a log out and a shutdown really end it.
pub fn asked_to_quit(s: &mut S, why: rune::QuitReason, tx: &mut Tx) -> rune::QuitResponse {
    if QUITTING.load(Relaxed) || why != rune::QuitReason::User { s.flush_wait(); return rune::QuitResponse::Quit; }
    crate::selftest::note("kept alive");
    if s.visible { hide(s, tx); }
    rune::QuitResponse::Defer
}
