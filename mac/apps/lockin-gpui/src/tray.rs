//! Menu-bar item (NSStatusItem via `tray-icon`). Menu clicks arrive through a
//! channel that a gpui task awaits, so nothing polls while Lockin is idle.

use crate::model::Lockin;
use futures::StreamExt;
use gpui::{App, Global};
use lockin_data::store;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub struct Tray {
    icon: TrayIcon,
    show: MenuItem,
    mode: MenuItem,
    switch: MenuItem,
}

pub struct TrayGlobal(pub Option<Tray>);
impl Global for TrayGlobal {}

fn load_icon() -> Option<Icon> {
    let bytes = include_bytes!("../assets/tray.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

pub fn install(cx: &mut App) {
    let menu = Menu::new();
    let show = MenuItem::with_id("show", "Open Lockin", true, None);
    let mode = MenuItem::with_id("mode-label", "Mode: Normal", false, None);
    let switch = MenuItem::with_id("switch", "Switch to Lock-in", true, None);
    let lock_for = Submenu::with_id("lock-for", "Lock in for…", true);
    for (label, secs) in [("15 min", 900), ("25 min", 1500), ("50 min", 3000), ("1 hour", 3600), ("2 hours", 7200)] {
        let _ = lock_for.append(&MenuItem::with_id(format!("lockfor:{secs}"), label, true, None));
    }
    let quit = MenuItem::with_id("quit", "Quit Lockin", true, None);
    let _ = menu.append_items(&[
        &show,
        &PredefinedMenuItem::separator(),
        &mode,
        &switch,
        &lock_for,
        &PredefinedMenuItem::separator(),
        &quit,
    ]);

    let mut builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Lockin").with_icon_as_template(true);
    if let Some(icon) = load_icon() {
        builder = builder.with_icon(icon);
    } else {
        builder = builder.with_title("Lockin");
    }
    let icon = match builder.build() {
        Ok(i) => i,
        Err(e) => {
            eprintln!("[lockin] tray unavailable: {e}");
            cx.set_global(TrayGlobal(None));
            return;
        }
    };
    cx.set_global(TrayGlobal(Some(Tray { icon, show, mode, switch })));

    let (tx, mut rx) = futures::channel::mpsc::unbounded::<String>();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        let _ = tx.unbounded_send(e.id.0);
    }));
    cx.spawn(async move |cx| {
        while let Some(id) = rx.next().await {
            let _ = cx.update(|cx| on_menu(&id, cx));
        }
    })
    .detach();
}

fn on_menu(id: &str, cx: &mut App) {
    let model = Lockin::global(cx);
    match id {
        "show" => {
            if crate::window_open(cx) {
                crate::close_main(cx);
            } else {
                crate::open_main(cx);
            }
        }
        "switch" => model.update(cx, |m, cx| {
            let to = !m.is_lockin();
            m.set_mode(to, cx);
        }),
        "quit" => crate::quit(cx),
        other => {
            if let Some(secs) = other.strip_prefix("lockfor:").and_then(|s| s.parse::<i64>().ok()) {
                model.update(cx, |m, cx| m.lock_in_for(secs, cx));
            }
        }
    }
    refresh(cx);
}

/// Update labels and the menu-bar title from the model.
pub fn refresh(cx: &mut App) {
    let model = Lockin::global(cx);
    let window = crate::window_open(cx);
    let (lockin, mode_left, timer) = model.update(cx, |m, _| {
        m.tray_dirty = false;
        let (rem, _, running) = m.timer();
        (m.is_lockin(), m.mode_timer_remaining(), running.then_some(rem))
    });
    let Some(tray) = cx.try_global::<TrayGlobal>().and_then(|t| t.0.as_ref()) else { return };
    tray.show.set_text(if window { "Hide Lockin" } else { "Open Lockin" });
    tray.mode.set_text(format!("Mode: {}", if lockin { "Lock-in" } else { "Normal" }));
    tray.switch.set_text(if lockin { "Switch to Normal" } else { "Switch to Lock-in" });
    let title = if let Some(rem) = timer {
        Some(format!(" {}", store::format_countdown(rem)))
    } else if mode_left > 0 {
        Some(format!(" {}", store::format_countdown(mode_left)))
    } else if lockin {
        Some(" Lock-in".to_string())
    } else {
        None
    };
    tray.icon.set_title(title.as_deref());
}
