#![allow(dead_code)]
//! Lockin: tasks, time and focus. Drawn by Rune; its data model is the first Lockin's.
#[cfg(test)] mod tests; mod icons; mod keys; mod tones;
mod model; mod selftest; mod shell; mod state; mod svc; mod theme; mod ui; mod beats;
mod viz;
use lockin_data::store;
use rune::{App, AppSpec};
use state::S;

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" { fn VTRegisterSupplementalVideoDecoderIfAvailable(codec: u32); }

fn main() {
    // VP9 and AV1 decoders are opt-in on macOS; song videos use both.
    unsafe { VTRegisterSupplementalVideoDecoderIfAvailable(0x7670_3039); VTRegisterSupplementalVideoDecoderIfAvailable(0x6176_3031); }
    // "Lockin 2" was this app's trial name and it saves to the same place: never run beside it.
    if std::env::args().len() == 1 && std::env::var_os("LOCKIN2_HOME").is_none() && std::process::Command::new("/usr/bin/pgrep").args(["-f", "Lockin 2.app/Contents/MacOS/lockin2$"]).output().is_ok_and(|o| !o.stdout.is_empty()) {
        let _ = std::process::Command::new("/usr/bin/osascript").args(["-e", r#"display dialog "Lockin 2 is still open. Quit it from its menu bar icon, then open Lockin again." with title "Lockin" buttons {"OK"} default button 1"#]).spawn();
        return;
    }
    let spec = AppSpec::<S> {
        scenes: SCENES,
        setup: Some(|s, w| s.wake(w)), min_size: Some((420.0, 600.0)),
        fonts: &[include_bytes!("../assets/fonts/PlusJakartaSans.ttf"), include_bytes!("../assets/fonts/SpaceGrotesk.ttf"), include_bytes!("../assets/fonts/JetBrainsMono.ttf")],
        families: ("Plus Jakarta Sans", "JetBrains Mono"),
        ..AppSpec::new("Lockin", (1440.0, 920.0), state::load, ui::view)
    };
    let mut app = App::new(spec).keep_running().app_id(shell::APP_ID).on_key_capture(keys::keys).on_close(shell::closed).transparent(true)
        .titlebar(rune::Titlebar::new(64.0).controls(false)).on_quit_request_with_reason(shell::asked_to_quit)
        .on_reopen(|_, _, _| { shell::show(); true });
    // a test must never take the keyboard from whoever is at the Mac
    if selftest::on() && std::env::var_os("LOCKIN2_SELFTEST_DOCK").is_none() { app = app.accessory(); }
    let headless = std::env::args().skip(1).any(|a| a.starts_with("--"));
    if !headless {
        shell::set_overlay(app.overlay(shell::overlay(), shell::Block::default()));
        shell::set_guide(app.overlay(shell::guide(), shell::Guide::default()));
        let h = app.handle();
        state::HANDLE.set(h.clone()).ok();
        h.clone().update(move |s, tx| { shell::start_tray(s, h.clone()); s.window_glass(tx); s.wall_state(); s.daily_backup(); rune_notify::prepare(); });
        state::start_threads();
        if selftest::on() { selftest::start(); }
    }
    app.run();
}

fn viz_demo(s: &mut S, c: &str) { s.demo_viz = true; s.focus_view = true; s.prefs = serde_json::json!({"viz": {"color": c, "height": 45}}); viz::demo(&s.viz()); }
type Scene = (&'static str, fn(&mut S));
/// Named states for headless pictures and tests.
const SCENES: &[Scene] = &[
    ("pulse", |s| s.page = 0), ("tools", |s| s.page = 1), ("tasks", |s| s.page = 2), ("calendar", |s| s.page = 3), ("locks", |s| s.page = 4), ("settings", |s| s.page = 5), ("about", |s| s.page = 6),
    ("set0", |s| { s.page = 5; s.open_settings(0) }), ("set0-panels", |s| { s.page = 5; s.look_tab = "panels"; s.open_settings(0) }), ("set0-motion", |s| { s.page = 5; s.look_tab = "motion"; s.open_settings(0) }), ("set1", |s| { s.page = 5; s.open_settings(1) }), ("set1-beat", |s| { s.prefs["viz"] = serde_json::json!({"style": "pills", "engine": "hits"}); s.page = 5; s.open_settings(1) }), ("set2", |s| { s.page = 5; s.open_settings(2) }), ("set3", |s| { s.page = 5; s.open_settings(3) }),
    ("set4", |s| { s.page = 5; s.open_settings(4) }), ("set5", |s| { s.page = 5; s.open_settings(5) }), ("set6", |s| { s.page = 5; s.open_settings(6) }),
    ("task-sheet", |s| { s.page = 2; s.sheet_task(None, None) }), ("event-sheet", |s| { s.page = 3; s.event_sheet(model::today()) }), ("yt", |s| { s.page = 1; s.modal = Some(ui::sheets::Modal::YouTube) }),
    ("yt-get", |s| { s.page = 1; s.modal = Some(ui::sheets::Modal::YouTube); s.yt.job = Some("x".into()); (s.yt.stage, s.yt.pct, s.yt.note, s.yt.size) = ("download", 43.0, "Downloading the video".into(), "18.4 of 61.2 MB, 6.3 MB/s".into()) }), ("yt-do", |s| { s.page = 1; s.modal = Some(ui::sheets::Modal::YouTube); s.yt.job = Some("x".into()); (s.yt.stage, s.yt.pct, s.yt.note) = ("process", 98.0, "Processing".into()) }), ("yt-ready", |s| { s.page = 1; s.modal = Some(ui::sheets::Modal::YouTube); s.yt.job = Some("x".into()); (s.yt.stage, s.yt.pct, s.yt.note) = ("ready", 20.0, "Finding the video".into()) }), ("analytics", |s| { s.page = 3; s.modal = Some(ui::sheets::Modal::Analytics { span: "month", at: model::today() }) }), ("apps", |s| { s.prefs = serde_json::json!({"appView": true, "range": "week"}) }), ("week", |s| { s.page = 3; s.prefs = serde_json::json!({"calMode": "week"}) }),
    ("access", |s| { s.page = 5; s.demo_guide = true }), ("corner", |s| { s.set_corners(true); s.page = std::env::var("LOCKIN2_PAGE").ok().and_then(|p| p.parse().ok()).unwrap_or(0) }),
    ("block", |s| { s.focus_view = true; s.demo_block = true }),
    ("viz-ring", |s| { let img = std::env::var("LOCKIN2_PIC").unwrap_or_default(); viz_demo(s, "accent"); s.play.playing = true; s.prefs = serde_json::json!({"viz": {"style": "radial", "color": "accent", "ps": {"radial": {"img": img, "iz": 250, "ix": 60}}}}); viz::demo(&s.viz()) }),
    ("viz-ring-set", |s| { s.prefs = serde_json::json!({"viz": {"style": "radial", "ps": {"radial": {"img": std::env::var("LOCKIN2_PIC").unwrap_or_default(), "iz": 250, "ix": 60}}}}); s.page = 5; s.open_settings(1) }),
    ("viz-any", |s| { viz_demo(s, "accent"); s.play.playing = true; s.prefs["viz"] = serde_json::json!({"color": "accent", "height": 45, "style": std::env::var("LOCKIN2_VIZ").unwrap_or_default(), "fx": std::env::var("LOCKIN2_FX").unwrap_or("none".into())}); viz::demo(&s.viz()) }),
    ("viz-wall", |s| viz_demo(s, "wall")), ("viz-glass", |s| viz_demo(s, "glass")), ("set1-custom", |s| { s.page = 5; s.prefs["viz"] = serde_json::json!({"color": "custom", "c0": "#3494e6", "c1": "#ec6ead"}); s.open_settings(1) }), ("set1-song", |s| { s.page = 5; s.prefs["viz"] = serde_json::json!({"color": "song"}); s.open_settings(1) }), ("set1-sound", |s| { s.page = 5; s.prefs["viz"] = serde_json::json!({"color": "sound"}); s.open_settings(1) }), ("viz-theme", |s| viz_demo(s, "accent")),
    ("menu", |s| { s.page = 2; let id = model::tops(s.d()).next().map(|t| model::s(t, "id").to_string()).unwrap_or_default(); s.task_menu(&id, 700.0, 300.0) }), ("mini", |s| s.prefs = serde_json::json!({"barMin": true})), ("keys", |s| s.modal = Some(ui::sheets::Modal::Keys)), ("focus", |s| s.focus_view = true),
    ("glass", |s| { s.page = 5; s.demo_viz = true; s.play.playing = true; let c = std::env::var("LOCKIN2_VIZ").unwrap_or("accent".into()); let mut v = s.viz(); v["color"] = c.into(); v["engine"] = "off".into(); v["height"] = 60.into(); s.prefs["viz"] = v; viz::demo(&s.viz()); }),
    ("look", |s| { for kv in std::env::var("LOCKIN2_LOOK").unwrap_or_default().split(',') { if let Some((k, v)) = kv.split_once('=') { s.set_look("normal", k, v.parse::<f64>().map_or_else(|_| v.into(), |n| n.into())); } } s.page = 2; }),
    ("light", |s| { s.set_look("normal", "theme", serde_json::json!("light")); s.set_look("normal", "wallpaperAssetPath", serde_json::json!("")); s.wall = None }), ("saver", |s| s.prefs = serde_json::json!({"power": "saver"})), ("lockin", |s| { s.store.data["lockinMode"] = true.into(); s.sync_wall() }),
];
