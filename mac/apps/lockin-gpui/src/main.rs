//! Lockin on GPUI: Zed's GPU-drawn UI framework, no webview.
//!
//! * The window is optional: close it (⌘W) and Lockin keeps tracking from the
//!   menu bar with no window, no GPU surface and no Dock icon.
//! * Reads and writes the same `lockin-data.json` as Lockin (Tauri) through
//!   the shared `lockin-data` crate.

mod input;
mod model;
mod theme;
mod tray;
mod ui;

use gpui::{
    actions, point, prelude::*, px, size, AnyWindowHandle, App, Application, Bounds, Focusable, Global, KeyBinding, Menu,
    MenuItem, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowOptions,
};
use model::{Lockin, LockinGlobal};
use std::time::Duration;

actions!(lockin_app, [Quit]);

struct MainWindow(Option<AnyWindowHandle>);
impl Global for MainWindow {}

/// Whether the one-second countdown ticker is running.
struct Ticking(bool);
impl Global for Ticking {}

fn set_regular_app(regular: bool) {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(mtm);
            let policy = if regular { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
            #[allow(unused_unsafe)]
            let _ = unsafe { app.setActivationPolicy(policy) };
        }
    }
}

pub fn window_open(cx: &App) -> bool {
    cx.try_global::<MainWindow>().and_then(|w| w.0).is_some() && !cx.windows().is_empty()
}

pub fn open_main(cx: &mut App) {
    if let Some(handle) = cx.try_global::<MainWindow>().and_then(|w| w.0) {
        if handle.update(cx, |_, window, _| window.activate_window()).is_ok() {
            cx.activate(true);
            return;
        }
    }
    set_regular_app(true);
    let glass = Lockin::global(cx).read(cx).glass();
    let bounds = Bounds::centered(None, size(px(1180.), px(780.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Lockin".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.), px(18.))),
        }),
        window_background: if glass { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Opaque },
        window_min_size: Some(size(px(900.), px(600.))),
        app_id: Some("com.epicn.lockin.gpui".into()),
        ..Default::default()
    };
    match cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| ui::Root::new(window, cx));
        window.focus(&view.focus_handle(cx));
        view
    }) {
        Ok(handle) => {
            cx.set_global(MainWindow(Some(handle.into())));
            cx.activate(true);
        }
        Err(e) => eprintln!("[lockin] could not open window: {e}"),
    }
    tray::refresh(cx);
}

pub fn close_main(cx: &mut App) {
    if let Some(handle) = cx.try_global::<MainWindow>().and_then(|w| w.0) {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

pub fn quit(cx: &mut App) {
    Lockin::global(cx).update(cx, |m, _| m.save_now());
    cx.quit();
}

/// One-second ticks only while a countdown runs; idle otherwise.
fn ensure_ticker(cx: &mut App) {
    let counting = Lockin::global(cx).read(cx).counting();
    if !counting || cx.global::<Ticking>().0 {
        return;
    }
    cx.set_global(Ticking(true));
    cx.spawn(async move |cx| loop {
        cx.background_executor().timer(Duration::from_secs(1)).await;
        let still = cx
            .update(|cx| {
                let model = Lockin::global(cx);
                let still = model.update(cx, |m, cx| m.tick(cx));
                tray::refresh(cx);
                if !still {
                    cx.set_global(Ticking(false));
                }
                still
            })
            .unwrap_or(false);
        if !still {
            break;
        }
    })
    .detach();
}

/// Sample the frontmost app at the user's interval (0.5 s in Lock-in mode).
fn spawn_tracker(cx: &mut App) {
    cx.spawn(async move |cx| loop {
        let Ok((secs, enabled)) = cx.update(|cx| {
            let m = Lockin::global(cx);
            let m = m.read(cx);
            (m.tick_seconds(), m.tracking_enabled())
        }) else {
            break;
        };
        cx.background_executor().timer(Duration::from_secs_f64(secs)).await;
        if !enabled {
            continue;
        }
        let front = cx.background_executor().spawn(async { lockin_core::active::frontmost() }).await;
        let _ = cx.update(|cx| {
            let model = Lockin::global(cx);
            let hit = model.update(cx, |m, cx| m.on_sample(front, cx));
            if hit == Some(true) {
                enforce_focus(cx);
            }
        });
    })
    .detach();
}

/// Lock-in mode: pull Lockin back to the front a few times (like the original).
fn enforce_focus(cx: &mut App) {
    open_main(cx);
    cx.spawn(async move |cx| {
        for ms in [150u64, 350, 700] {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            let _ = cx.update(|cx| cx.activate(true));
        }
    })
    .detach();
}

fn main() {
    let minimized = std::env::args().any(|a| a == "--minimized");
    let app = Application::new();
    app.on_reopen(|cx| open_main(cx));
    app.run(move |cx: &mut App| {
        let model = model::new_model(cx);
        cx.set_global(LockinGlobal(model.clone()));
        cx.set_global(MainWindow(None));
        cx.set_global(Ticking(false));

        // One-time Accessibility prompt (window titles for custom locks).
        model.update(cx, |m, _| {
            if m.store.config["axPrompted"].as_bool() != Some(true) {
                let _ = lockin_core::active::accessibility_trusted(true);
                m.store.config["axPrompted"] = serde_json::json!(true);
                m.store.save_config();
            }
        });

        input::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("cmd-w", ui::CloseWindow, None), KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_action(|_: &Quit, cx| quit(cx));
        cx.set_menus(vec![Menu {
            name: "Lockin".into(),
            items: vec![MenuItem::action("Close Window", ui::CloseWindow), MenuItem::separator(), MenuItem::action("Quit Lockin", Quit)],
        }]);

        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.set_global(MainWindow(None));
                set_regular_app(false);
                Lockin::global(cx).update(cx, |m, _| m.save_now());
                tray::refresh(cx);
            }
        })
        .detach();
        cx.on_app_quit(|cx| {
            Lockin::global(cx).update(cx, |m, _| m.save_now());
            async {}
        })
        .detach();

        // Model changes: keep the menu bar current and start the ticker on demand.
        cx.observe(&model, |model, cx| {
            if model.read(cx).tray_dirty {
                tray::refresh(cx);
            }
            ensure_ticker(cx);
        })
        .detach();

        tray::install(cx);
        spawn_tracker(cx);
        ensure_ticker(cx);
        if minimized {
            set_regular_app(false);
            tray::refresh(cx);
        } else {
            open_main(cx);
        }
    });
}
