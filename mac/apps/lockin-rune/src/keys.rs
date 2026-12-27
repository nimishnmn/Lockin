//! The keyboard: every shortcut, and moving through a page's list without the mouse.

use crate::{model::{self as m, s as st}, state::{PAGES, S}, store, ui::{menus::{Item, item}, sheets::Modal}};
use rune::{Key, KeyEvent, Tx};
use serde_json::json;

/// Every shortcut, by what it is for. The shortcut window and the About page both draw this.
/// The way this system writes a shortcut: ⌘W, or Ctrl W.
pub fn written(k: &str) -> String { if crate::os::MAC { k.to_string() } else { k.replace('⌘', "Ctrl ").replace('⇧', "Shift ") } }
pub const ALL: [(&str, &[(&str, &str)]); 5] = [
    ("Music", &[("Space  K", "Play or pause"), ("←  →", "Back or forward 10 seconds"), ("⇧←  ⇧→", "Previous or next song"), ("↑  ↓", "Volume"), ("M", "Mute"), ("R", "Loop, repeat, shuffle"), ("B", "Shrink or open the sound bar"), ("⇧B", "Close or bring back the sound bar"), ("V", "Song's video on or off"), ("O", "Visualiser on or off"), ("P", "Playlists"), ("⇧P", "New playlist"), ("A", "Add songs"), ("Y", "Add from YouTube")]),
    ("View", &[("F", "Hide everything but the picture"), ("⇧F", "Fill the screen"), ("C", "Corner view"), ("⌘+  ⌘−  ⌘0", "Interface size"), ("S", "Battery Saver"), ("H  ?", "This list"), ("Esc", "Back"), ("⌘W", "Close the window")]),
    ("Go", &[("⌘1 – ⌘7", "Go to a page"), ("⇧↑  ⇧↓", "Page before or after"), ("⌘,", "Settings"), ("1 – 9", "Tabs and choices on the page"), ("[  ]", "Month, or timer length, before or after"), ("/", "Search songs, or type a new lock"), ("Tab  ⏎", "Any button, one by one")]),
    ("Do", &[("N", "New task"), ("E", "New event"), ("G", "Goals"), ("⇧G", "New goal"), ("L", "Normal or Lock-in"), ("⇧L", "Lock-in for a set time"), ("T", "Start or pause the timer"), ("⇧T", "Reset the timer"), ("D", "Tracking on or off"), ("⌘⏎", "Save the task or event")]),
    ("Lists and menus", &[("J", "Step into the page's list"), ("↑  ↓", "Move through it"), ("⏎", "Tick, play or open"), ("E", "Edit a task"), (".", "The right-click menu"), ("⌫", "Delete"), ("1 – 9", "Pick from an open menu")]),
];

impl S {
    /// What J and the arrows step through on this page.
    fn rows(&self) -> Vec<String> {
        let ids = |l: Vec<&serde_json::Value>| l.iter().map(|x| st(x, "id").to_string()).collect::<Vec<_>>();
        match self.page {
            0 => { let r = if self.corners() { "today" } else { self.pref_str("range", "today") }; let (e, _) = m::range_edges(r, chrono::Local::now()); self.hist.usage(self.d(), e[0], *e.last().unwrap()).apps.iter().take(8).map(|a| a.name.clone()).collect() }
            1 => { let q = self.search.text.trim().to_lowercase(); ids(m::playlist_tracks(self.d(), &self.playlist).into_iter().filter(|x| q.is_empty() || self.corners() || st(x, "name").to_lowercase().contains(&q)).collect()) }
            2 => ids(m::tab_list(self.d(), self.pref_str("tab", "today"))),
            3 => vec![m::ymd(self.cal.sel)],
            4 => ids(m::arr(self.d(), "customLocks").iter().collect()),
            5 => (0..7).map(|i| i.to_string()).collect(),
            _ => vec![],
        }
    }
    fn row_key(&self, id: &str) -> String { let c = self.corners(); let p = match (self.page, c) { (0, _) => "app", (1, false) => "song", (1, _) => "cs", (2, false) => "task", (2, _) => "ct", (3, false) => "day", (3, _) => "cd", (4, false) => "lock", (4, _) => "cl", (_, false) => "tile", _ => "cset" }; format!("{p}-{id}") }
    /// Whether the keyboard is on this row.
    pub fn on_row(&self, id: &str) -> bool { self.cursor.as_deref() == Some(id) }
    fn move_row(&mut self, by: i64, tx: &mut Tx) {
        let l = self.rows();
        if l.is_empty() { self.cursor = None; return; }
        let at = self.cursor.as_ref().and_then(|c| l.iter().position(|x| x == c));
        let i = match at { None => if by < 0 { l.len() - 1 } else { 0 }, Some(i) => (i as i64 + by).clamp(0, l.len() as i64 - 1) as usize };
        self.cursor = Some(l[i].clone());
        tx.scroll_into_view(self.row_key(&l[i]));
    }
    fn row_menu(&mut self, id: String, tx: &mut Tx) {
        let page = self.page;
        tx.read_layout(self.row_key(&id), move |s: &mut S, r, _| {
            let r = r.unwrap_or([200.0, 160.0, 0.0, 0.0]);
            let (x, y) = (r[0] + (r[2] * 0.3).min(90.0), r[1] + r[3].min(60.0) + 4.0);
            match page { 0 => crate::ui::rule_menu(s, &id, x, y), 1 => s.song_menu(&id, x, y), 2 => s.task_menu(&id, x, y), 3 => s.day_menu(s.cal.sel, x, y, false),
                4 => { let i = id.clone(); s.open_menu(x, y, "Lock", vec![item("trash", "Remove lock", move |s, tx| s.drop_lock(&i, tx)).danger()]) }, _ => {} }
            // opened from the keyboard: the first choice is ready
            if let Some(m) = &mut s.menu { m.sel = m.items.iter().position(|i| matches!(i, Item::Row { off: false, .. })); }
        });
    }
    fn row_go(&mut self, id: String, tx: &mut Tx) {
        match self.page {
            1 => { let p = self.playlist.clone(); self.store.data["lockIn"]["audio"]["activePlaylistId"] = json!(p); self.play_song(&id, tx) }
            2 if m::task(self.d(), &id).is_some_and(m::trashed) => { m::restore_task(&mut self.store.data, &id); self.save(); self.toast("Task restored", tx); }
            2 => self.tick_task(&id, tx),
            5 => self.open_settings(id.parse().unwrap_or(0)),
            _ => self.row_menu(id, tx),
        }
    }
    fn row_del(&mut self, id: String, tx: &mut Tx) {
        match self.page {
            2 => { let l = self.rows(); let i = l.iter().position(|x| *x == id).unwrap_or(0); if m::task(self.d(), &id).is_some_and(m::trashed) { self.ask_purge(&id); return; } self.bin_task(&id, tx); self.cursor = l.get(i + 1).or(if i > 0 { l.get(i - 1) } else { None }).cloned(); }
            4 => { self.cursor = None; self.drop_lock(&id, tx) }
            _ => self.row_menu(id, tx),
        }
    }
    pub fn drop_lock(&mut self, id: &str, tx: &mut Tx) { m::remove(&mut self.store.data, "customLocks", id); self.save(); self.toast("Lock removed", tx); }
    /// 1 – 9: the page's own tabs and choices.
    fn choose(&mut self, i: usize, tx: &mut Tx) -> bool {
        match self.page {
            0 => { let Some(r) = m::RANGES.get(i) else { return false }; self.set_pref("range", json!(r.0)); self.hover_bucket = None; }
            1 => { let Some(n) = m::arr(&self.d()["lockIn"], "presets").get(i).and_then(|p| p["durationSeconds"].as_i64()) else { return false }; m::timer_set(&mut self.store.data, n); self.save(); }
            2 => { let Some(t) = m::TABS.get(i) else { return false }; self.set_pref("tab", json!(t.0)); self.sub_draft = None; self.cursor = None; }
            3 => match i { 0 | 1 => { self.cal.flip += 1; self.cal.dir = 0; self.set_pref("calMode", json!(if i == 0 { "month" } else { "week" })) } 2 => self.open_analytics(), _ => return false },
            5 if i < 7 => self.open_settings(i),
            _ => return false,
        }
        let _ = tx; true
    }
    /// [ and ]: the month on Calendar, the timer's length anywhere else.
    fn shift(&mut self, by: i32, tx: &mut Tx) {
        if self.page == 3 { return self.cal_step(by); }
        let l: Vec<i64> = m::arr(&self.d()["lockIn"], "presets").iter().filter_map(|p| p["durationSeconds"].as_i64()).collect();
        let cur = self.d()["lockIn"]["timer"]["durationSeconds"].as_i64().unwrap_or(1500);
        let n = if by > 0 { l.iter().find(|x| **x > cur) } else { l.iter().rev().find(|x| **x < cur) };
        if let Some(n) = n.copied() { m::timer_set(&mut self.store.data, n); self.save(); self.toast(format!("Timer: {}", store::format_preset(n)), tx); }
    }
    pub fn timer_go(&mut self, tx: &mut Tx) { self.stop_cue(); m::timer_toggle(&mut self.store.data); crate::os::ask_notices(); self.save(); if self.page != 1 { let on = self.d()["lockIn"]["timer"]["isRunning"] == json!(true); self.toast(if on { "Timer started" } else { "Timer paused" }, tx); } }
    fn timer_reset(&mut self, tx: &mut Tx) { let n = self.d()["lockIn"]["timer"]["durationSeconds"].as_i64().unwrap_or(1500); m::timer_set(&mut self.store.data, n); self.save(); if self.page != 1 { self.toast("Timer reset", tx); } }
    pub fn mute(&mut self) { let v = self.vol(); if v > 0.005 { self.set_pref("volBack", json!(v)); self.set_vol(0.0) } else { let b = self.pref_num("volBack", 0.5); self.set_vol(b) } }
    pub fn next_loop(&mut self, tx: &mut Tx) { self.cycle_loop(); let l = match self.loop_mode() { "playlist" => "Repeat playlist", "track" => "Repeat song", "shuffle" => "Shuffle", _ => "Loop off" }; self.toast(l, tx); }
    pub fn flip_video(&mut self) { let v = self.pref_on("songVideo", true); self.set_pref("songVideo", json!(!v)); self.wall_state(); }
    fn lists_menu(&mut self) {
        let cur = self.playlist.clone();
        let v = m::arr(m::audio(self.d()), "playlists").iter().map(|p| { let id = st(p, "id").to_string(); let on = id == cur; item("list", st(p, "name"), move |s, _| { s.playlist = id.clone(); s.cursor = None; if s.page != 1 { s.go(1); } }).on(on) }).collect();
        self.open_menu(24.0, 92.0, "Playlists", v);
    }
}

/// Every shortcut. Typing in a field, or an open window or menu, keeps its keys.
pub fn keys(s: &mut S, e: &KeyEvent, tx: &mut Tx) -> bool {
    let sh = e.mods.shift;
    if e.mods.cmd || matches!(e.key, Key::Command(_)) {
        if e.key == Key::Enter { return match &s.modal { Some(Modal::Task(_)) => { s.save_task(tx); true } Some(Modal::Event(_)) => { s.save_event(tx); true } _ => false }; }
        let c = match &e.key { Key::Command(c) => *c, Key::Text(t) => t.chars().next().unwrap_or(' '), _ => return false };
        match c {
            '1'..='7' if matches!(s.modal, Some(Modal::Settings(_))) => { s.sync_fields(); s.open_settings(c as usize - '1' as usize) }
            '1'..='7' if s.modal.is_none() => s.go(c as usize - '1' as usize),
            ',' if s.modal.is_none() => s.go(5),
            '=' | '+' => s.zoom(1), '-' => s.zoom(-1), '0' => s.zoom(0),
            'w' | 'h' | 'q' => crate::shell::hide(s, tx), _ => return false,
        }
        return true;
    }
    if s.placing.is_some() { match e.key { Key::Escape => s.placed(false), Key::Enter => s.placed(true), _ => return false } return true; }
    if s.menu.is_some() { return !(e.mods.ctrl || e.mods.alt) && s.menu_key(&e.key, sh, tx); }
    let typing = tx.focused().is_some_and(|k| k.rsplit('/').next().is_some_and(|k| k.starts_with("in-")));
    if e.key == Key::Escape && s.modal.is_none() {
        if typing { tx.blur(); return true; }
        if s.cursor.take().is_some() { return true; }
        if s.focus_view { s.focus_view = false; return true; }
        if s.corners() { s.set_corners(false); return true; }
        if s.full { s.full = false; tx.set_full_screen(false); return true; }
    }
    if matches!(s.modal, Some(Modal::Keys)) && matches!(&e.key, Key::Text(t) if matches!(t.as_str(), "h" | "H" | "?")) { s.modal = None; return true; }
    if s.modal.is_some() || e.mods.ctrl || e.mods.alt || typing { return false; }
    // on a row of the page's list, the arrows and a few letters are about that row
    if let Some(id) = s.cursor.clone().filter(|_| !s.focus_view) {
        let day = s.page == 3;
        let mut step = |s: &mut S, d: i64| { let to = m::add(s.cal.sel, d); s.cal_pick(to); s.cursor = Some(m::ymd(to)); };
        match &e.key {
            Key::Left if day && !sh => step(s, -1), Key::Right if day && !sh => step(s, 1),
            Key::Up if day && !sh => step(s, -7), Key::Down if day && !sh => step(s, 7),
            Key::Up if !sh => s.move_row(-1, tx), Key::Down if !sh => s.move_row(1, tx),
            Key::Enter if !tx.focus_visible() => s.row_go(id, tx),
            Key::Backspace | Key::Delete => s.row_del(id, tx),
            Key::ContextMenu => s.row_menu(id, tx),
            Key::Text(c) if c == "." => s.row_menu(id, tx),
            Key::Text(c) if c.eq_ignore_ascii_case("e") && s.page == 2 => if !m::task(s.d(), &id).is_some_and(m::trashed) { s.task_sheet(Some(&id), None, tx) },
            _ => return page_keys(s, e, sh, tx),
        }
        return true;
    }
    page_keys(s, e, sh, tx)
}
fn page_keys(s: &mut S, e: &KeyEvent, sh: bool, tx: &mut Tx) -> bool {
    match &e.key {
        Key::Left => if sh { s.step(-1, false, tx) } else { let p = s.play.pos - 10.0; s.seek_to(p) },
        Key::Right => if sh { s.step(1, false, tx) } else { let p = s.play.pos + 10.0; s.seek_to(p) },
        Key::Up | Key::Down => { let d = if e.key == Key::Up { 1 } else { -1 }; if sh { let n = (s.page as i64 - d).clamp(0, PAGES.len() as i64 - 1); s.go(n as usize) } else { let v = s.vol() + 0.05 * d as f64; s.set_vol(v) } }
        Key::Text(t) => {
            let sh = sh || t.chars().any(char::is_uppercase);
            match (t.to_lowercase().as_str(), sh) {
                (" ", _) | ("k", _) => { let p = s.play.playing; s.set_playing(!p, tx); }
                ("f", true) => { s.full = !s.full; tx.set_full_screen(s.full); }
                ("f", _) => { s.focus_view = !s.focus_view; s.cursor = None; }
                ("c", _) => { let c = s.corners(); s.cursor = None; s.set_corners(!c); }
                ("b", true) => { if s.bar_shown() { s.close_bar(tx) } else if s.song().is_some() { s.set_pref("barHidden", json!(false)); s.wall_state(); } }
                ("b", _) => { if !s.bar_shown() { if s.song().is_some() { s.set_pref("barHidden", json!(false)); s.wall_state(); } } else { let v = s.pref_on("barMin", false); s.set_pref("barMin", json!(!v)); } }
                ("m", _) => { s.mute(); let v = s.vol(); s.toast(if v < 0.005 { "Muted" } else { "Sound on" }, tx); }
                ("r", _) => s.next_loop(tx),
                ("v", _) => { s.flip_video(); let v = s.pref_on("songVideo", true); s.toast(if v { "Song's video on" } else { "Song's video off" }, tx); }
                ("o", _) => { let on = s.viz()["on"] != json!(false); s.set_in("viz", "on", json!(!on)); s.feed_viz(); s.toast(if on { "Visualiser off" } else { "Visualiser on" }, tx); }
                ("p", true) => s.new_playlist(), ("p", _) => s.lists_menu(),
                ("a", _) => s.choose_songs(tx), ("y", _) => s.open_youtube(),
                ("n", _) => { let d = (s.page == 3).then_some(s.cal.sel); s.task_sheet(None, d, tx) }
                ("e", _) => { let d = if s.page == 3 { s.cal.sel } else { m::today() }; s.event_sheet(d) }
                ("g", true) => s.new_goal(), ("g", _) => s.goal_menu(),
                ("l", true) => { let l = s.mode() != "lockin"; s.mode_menu(l, 40.0, 92.0) }
                ("l", _) => { let l = s.mode() != "lockin"; s.set_mode(l, None); s.toast(if l { "Lock-in mode on" } else { "Back to Normal" }, tx); }
                ("t", true) => s.timer_reset(tx), ("t", _) => s.timer_go(tx),
                ("s", _) => s.flip_power(tx), ("d", _) => s.flip_tracking(tx),
                ("h", _) | ("?", _) => s.modal = Some(Modal::Keys),
                ("[", _) => s.shift(-1, tx), ("]", _) => s.shift(1, tx),
                ("/", _) => { if s.page == 4 { tx.focus("in-lk-app", false) } else { if s.corners() { return true; } if s.page != 1 { s.go(1); } tx.focus_when_shown("in-search", false) } }
                ("j", _) if !s.focus_view => { if s.page == 3 { s.cursor = Some(m::ymd(s.cal.sel)); } else if s.cursor.is_none() { s.move_row(1, tx) } }
                (d, _) => return d.parse::<usize>().is_ok_and(|n| n > 0 && s.choose(n - 1, tx)),
            }
        }
        _ => return false,
    }
    true
}
