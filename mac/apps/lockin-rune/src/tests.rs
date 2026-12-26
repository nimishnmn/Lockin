//! The real window driven without a screen, on a throwaway copy of a small data file.
use crate::{model as m, state::{self, S}, ui};
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::{Value, json};
use std::path::PathBuf;

type Rt = Runtime<S>;
fn home() -> PathBuf { std::env::temp_dir().join(format!("lockin2-ui-test-{}", std::process::id())) }
fn open() -> Rt {
    let h = home();
    let _ = std::fs::remove_dir_all(&h);
    std::fs::create_dir_all(h.join("documents")).unwrap();
    unsafe { std::env::set_var("LOCKIN2_HOME", &h) };
    let mut rt = Runtime::new(state::load(), ui::view, (1440.0, 2400.0), Env { system_dark: true, scale: 1.0, ..Default::default() });
    run(&mut rt, 1.0);
    rt
}
fn run(rt: &mut Rt, secs: f64) { let mut t = 0.0; while t < secs { rt.frame(1.0 / 60.0); t += 1.0 / 60.0; } }
fn at(rt: &Rt, name: &str) -> Option<(f32, f32)> {
    let all = rt.elements();
    let hit = |e: &&rune::ElementInfo| !e.inert && !e.exiting && e.rect[2] > 0.0 && [&e.accessible_name, &e.label, &e.text].iter().any(|x| x.as_deref() == Some(name));
    // whatever floats on top wins; within it, a real button before plain words
    let top = |p: &str| if p.starts_with("#0/menu") { 2 } else if p.starts_with("#0/modal") { 1 } else { 0 };
    all.iter().rev().filter(hit).max_by_key(|e| (top(&e.path), e.focusable)).map(|e| (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0))
}
#[track_caller]
fn tap(rt: &mut Rt, name: &str) {
    let Some((x, y)) = at(rt, name) else { let mut v: Vec<String> = rt.elements().iter().filter(|e| !e.inert).filter_map(|e| e.accessible_name.clone().or(e.text.clone())).collect(); v.dedup(); panic!("nothing called {name:?} in {v:?}") };
    rt.pointer_move(x, y); rt.frame(0.016); rt.pointer_down(x, y); rt.frame(0.03); rt.pointer_up(x, y); run(rt, 0.9);
}
#[track_caller]
fn right(rt: &mut Rt, name: &str) { let (x, y) = at(rt, name).unwrap_or_else(|| panic!("nothing called {name:?}")); rt.pointer_move(x, y); rt.secondary_down(x, y); rt.frame(0.03); rt.secondary_up(x, y); run(rt, 0.6); }
fn swipe(rt: &mut Rt, name: &str, dx: f32) {
    let (x, y) = at(rt, name).unwrap_or_else(|| panic!("nothing called {name:?}"));
    rt.pointer_move(x, y); rt.pointer_down(x, y);
    for i in 1..=12 { rt.pointer_move(x + dx * i as f32 / 12.0, y); rt.frame(0.016); }
    rt.pointer_up(x + dx, y); run(rt, 0.9);
}
fn typ(rt: &mut Rt, s: &str) { rt.key(KeyEvent { key: Key::Text(s.into()), mods: Mods::default() }); run(rt, 0.2); }
fn key(rt: &mut Rt, k: Key) { rt.key(KeyEvent { key: k, mods: Mods::default() }); run(rt, 0.8); }
fn titles(rt: &Rt) -> Vec<String> { m::arr(rt.state.d(), "tasks").iter().filter(|t| t["deletedAt"].is_null()).map(|t| m::s(t, "title").to_string()).collect() }
fn status(rt: &Rt, title: &str) -> String { m::arr(rt.state.d(), "tasks").iter().find(|t| m::s(t, "title") == title).map(|t| m::s(t, "status").to_string()).unwrap_or_default() }

#[test]
fn every_button_does_its_job() {
    let _g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut rt = open();
    // ── pages ──
    for (i, p) in ["Pulse", "Tools", "Tasks", "Calendar", "Locks", "Settings", "About"].iter().enumerate() { tap(&mut rt, p); assert_eq!(rt.state.page, i, "{p}"); }
    // ── tasks ──
    tap(&mut rt, "Tasks");
    let n = titles(&rt).len();
    tap(&mut rt, "New task"); typ(&mut rt, "Cut the trailer"); tap(&mut rt, "Add task");
    assert!(rt.state.modal.is_none(), "the sheet closes");
    assert_eq!(titles(&rt).len(), n + 1);
    right(&mut rt, "Cut the trailer"); tap(&mut rt, "Add subtask"); typ(&mut rt, "Pick shots"); key(&mut rt, Key::Enter);
    assert!(titles(&rt).contains(&"Pick shots".to_string()));
    key(&mut rt, Key::Escape);
    swipe(&mut rt, "Cut the trailer", 130.0);
    assert_ne!(status(&rt, "Cut the trailer"), "done", "an open subtask blocks it");
    m::arr(rt.state.d(), "tasks"); // still fine
    rt.update(|s, tx| { let id = m::arr(s.d(), "tasks").iter().find(|t| m::s(t, "title") == "Pick shots").map(|t| m::s(t, "id").to_string()).unwrap(); s.tick_task(&id, tx) });
    run(&mut rt, 0.5);
    swipe(&mut rt, "Cut the trailer", 130.0);
    assert_eq!(status(&rt, "Cut the trailer"), "done");
    tap(&mut rt, "Completed");
    right(&mut rt, "Cut the trailer"); tap(&mut rt, "Mark not done");
    assert_ne!(status(&rt, "Cut the trailer"), "done");
    tap(&mut rt, "Today");
    swipe(&mut rt, "Cut the trailer", -130.0);
    assert!(!titles(&rt).contains(&"Cut the trailer".to_string()), "swiping left bins it");
    tap(&mut rt, "Deleted"); tap(&mut rt, "Restore");
    assert!(titles(&rt).contains(&"Cut the trailer".to_string()));
    // ── goals ──
    tap(&mut rt, "Switch goal"); tap(&mut rt, "New goal"); typ(&mut rt, "Editing"); key(&mut rt, Key::Enter);
    assert!(m::arr(rt.state.d(), "goals").iter().any(|g| m::s(g, "title") == "Editing" || m::s(g, "name") == "Editing"));
    // ── mode ──
    tap(&mut rt, "Lock-in"); assert_eq!(rt.state.mode(), "lockin");
    tap(&mut rt, "Normal"); assert_eq!(rt.state.mode(), "normal");
    // ── timer ──
    tap(&mut rt, "Tools"); tap(&mut rt, "25 min"); tap(&mut rt, "Start");
    assert_eq!(rt.state.d()["lockIn"]["timer"]["isRunning"], json!(true));
    tap(&mut rt, "Pause"); assert_eq!(rt.state.d()["lockIn"]["timer"]["isRunning"], json!(false));
    tap(&mut rt, "New playlist"); typ(&mut rt, "Late night"); key(&mut rt, Key::Enter);
    assert!(at(&rt, "Late night").is_some());
    // ── calendar ──
    tap(&mut rt, "Calendar"); tap(&mut rt, "Week"); tap(&mut rt, "Month"); tap(&mut rt, "Add event"); typ(&mut rt, "Client call"); 
    tap(&mut rt, "Add event");
    assert!(rt.state.d().to_string().contains("Client call"));
    // ── locks ──
    tap(&mut rt, "Locks");
    rt.update(|s, _| { s.lock_app = rune::TextEdit::new("Safari"); s.lock_tags = rune::TextEdit::new("shorts"); });
    run(&mut rt, 0.3); tap(&mut rt, "Add");
    assert!(rt.state.d().to_string().contains("shorts"));
    // ── settings ──
    tap(&mut rt, "Settings");
    for t in ["Appearance", "Audio Player", "Alert", "Timer Bell", "Lock-in Mode Enforcement", "Tracker", "Offline Data"] {
        tap(&mut rt, t); assert!(rt.state.modal.is_some(), "{t}"); key(&mut rt, Key::Escape); assert!(rt.state.modal.is_none(), "Escape closes {t}");
    }
    tap(&mut rt, "Appearance"); tap(&mut rt, "Ocean");
    assert_eq!(rt.state.look("normal")["theme"], json!("ocean"));
    key(&mut rt, Key::Escape);
    assert!(rt.duplicate_keys().is_empty(), "{:?}", rt.duplicate_keys());
    // ── it all survives a restart ──
    rt.state.flush_wait();
    let d: Value = serde_json::from_slice(&std::fs::read(home().join("documents/Lockin 2 data/lockin-data.json")).unwrap()).unwrap();
    let txt = d.to_string();
    for w in ["Cut the trailer", "Editing", "Late night", "Client call", "shorts"] { assert!(txt.contains(w), "{w} was not saved"); }
    std::fs::remove_dir_all(home()).ok();
}

fn shortcut(rt: &mut Rt, k: Key, mods: Mods) -> bool { let mut hit = false; let e = KeyEvent { key: k, mods }; rt.update(|s, tx| hit = crate::keys::keys(s, &e, tx)); run(rt, 0.4); hit }

#[test]
fn shortcuts_and_songs() {
    // its own process-wide home: run after the other test has let go of the variable
    let _g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut rt = open();
    let (cmd, shift) = (Mods { cmd: true, ..Default::default() }, Mods { shift: true, ..Default::default() });
    for i in 0..7 { shortcut(&mut rt, Key::Command((b'1' + i) as char), cmd); assert_eq!(rt.state.page, i as usize); }
    shortcut(&mut rt, Key::Up, shift); assert_eq!(rt.state.page, 5); shortcut(&mut rt, Key::Down, shift); assert_eq!(rt.state.page, 6);
    shortcut(&mut rt, Key::Command('+'), cmd); assert!(rt.state.pref_num("scale", 100.0) > 100.0); shortcut(&mut rt, Key::Command('0'), cmd); assert_eq!(rt.state.pref_num("scale", 100.0), 100.0);
    shortcut(&mut rt, Key::Text("f".into()), Mods::default()); assert!(rt.state.focus_view); shortcut(&mut rt, Key::Escape, Mods::default()); assert!(!rt.state.focus_view);
    // the corner view: every page, then back out
    shortcut(&mut rt, Key::Text("c".into()), Mods::default()); assert!(rt.state.corners());
    for i in 0..7 { rt.update(move |s, _| s.go(i)); run(&mut rt, 0.4); }
    // a deleted task in the corner list offers to come back, and does
    rt.update(|s, _| { m::create_task(&mut s.store.data, m::NewTask { title: "Bin me".into(), due: m::ymd(m::today()), ..Default::default() }).unwrap(); let id = m::arr(s.d(), "tasks").iter().find(|t| m::s(t, "title") == "Bin me").map(|t| m::s(t, "id").to_string()).unwrap(); m::trash_task(&mut s.store.data, &id); s.set_pref("tab", json!("deleted")); s.go(2); }); run(&mut rt, 0.6);
    assert_eq!(m::tab_count(rt.state.d(), "deleted"), 1); tap(&mut rt, "Restore"); assert_eq!(m::tab_count(rt.state.d(), "deleted"), 0, "restored from the corner view");
    rt.update(|s, _| s.set_pref("tab", json!("today")));
    shortcut(&mut rt, Key::Escape, Mods::default()); assert!(!rt.state.corners());
    // songs
    // (copying files in runs on a thread that needs the live window; the self-test covers it)
    let a = rt.state.store.assets_dir().join("audio"); std::fs::create_dir_all(&a).unwrap();
    for i in 1..=3 { wav(&a.join(format!("s{i}.wav"))); let id = format!("track_{i}"); m::add_track(&mut rt.state.store.data, json!({"id": id, "name": format!("Song {i}"), "fileName": format!("s{i}.wav"), "sourceType": "offline", "assetPath": format!("assets/audio/s{i}.wav"), "durationSeconds": 0.5})); m::in_playlist(&mut rt.state.store.data, m::OFFLINE, &id, true); }
    rt.update(|s, _| s.go(1)); run(&mut rt, 0.5);
    let ids: Vec<String> = m::arr(m::audio(rt.state.d()), "tracks").iter().map(|t| m::s(t, "id").to_string()).collect();
    assert_eq!(ids.len(), 3, "three songs added");
    let first = ids[0].clone(); rt.update(move |s, tx| s.play_song(&first, tx)); run(&mut rt, 0.5);
    assert_eq!(rt.state.play.id, ids[0]); assert!(rt.state.play.playing);
    // a long title waits, slides to its end, then comes back
    rt.update(|s, _| { let id = s.play.id.clone(); for t in s.store.data["lockIn"]["audio"]["tracks"].as_array_mut().unwrap() { if t["id"] == json!(id) { t["name"] = json!("A very long song title that cannot possibly fit in the little music bar at the bottom of the window ".repeat(3)); } } }); run(&mut rt, 0.5);
    let over = rt.state.marq_w[0] - rt.state.marq_w[1]; assert!(over > 50.0, "title is wider than its place: {:?}", rt.state.marq_w);
    let (t0, d) = (rt.state.marq_t, over as f64 / 38.0);
    for (at, to) in [(1.0, 0.0), (3.5, -over), (4.5 + d, -over), (5.5 + d, 0.0)] { rt.update(move |s, _| s.slide_title(t0 + at)); assert_eq!(rt.state.marq.get()[0], to, "title at {at} s"); }
    // the picture in the ring keeps its zoom
    rt.update(|s, _| s.viz_ps("iz", json!(250.0))); let o = rt.state.viz(); assert_eq!(o["ps"][m::s(&o, "style")]["iz"], json!(250.0));
    let v = rt.state.vol(); shortcut(&mut rt, Key::Down, Mods::default()); assert!(rt.state.vol() < v);
    shortcut(&mut rt, Key::Text(" ".into()), Mods::default()); assert!(!rt.state.play.playing);
    let was = rt.state.loop_mode().to_string(); let mut seen = vec![was];
    for _ in 0..4 { rt.update(|s, tx| { let _ = tx; s.cycle_loop() }); seen.push(rt.state.loop_mode().to_string()); }
    seen.sort(); seen.dedup(); assert_eq!(seen.len(), 4, "four loop modes: {seen:?}");
    right(&mut rt, "Song 2"); assert!(rt.state.menu.is_some()); key(&mut rt, Key::Escape); assert!(rt.state.menu.is_none(), "Escape closes the menu");
    std::fs::remove_dir_all(home()).ok();
}
/// Half a second of a quiet tone.
fn wav(p: &std::path::Path) {
    let n = 8000u32; let mut b = Vec::new();
    b.extend(b"RIFF"); b.extend((36 + n * 2).to_le_bytes()); b.extend(b"WAVEfmt "); b.extend(16u32.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(16000u32.to_le_bytes()); b.extend(32000u32.to_le_bytes()); b.extend(2u16.to_le_bytes()); b.extend(16u16.to_le_bytes()); b.extend(b"data"); b.extend((n * 2).to_le_bytes());
    for i in 0..n { b.extend((((i as f32 * 0.17).sin() * 900.0) as i16).to_le_bytes()); }
    std::fs::write(p, b).unwrap();
}
static GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Every new key does its job, and the keyboard alone can work a list and a menu.
#[test]
fn keyboard_only() {
    let _g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut rt = open();
    let none = Mods::default();
    let shift = Mods { shift: true, ..Mods::default() };
    let key = |c: &str| Key::Text(c.into());
    // goals: the menu opens, its rows are reached by arrows, and Return picks one
    shortcut(&mut rt, key("g"), none); assert_eq!(rt.state.menu.as_ref().unwrap().title, "Goals");
    shortcut(&mut rt, Key::Down, none); assert!(rt.state.menu.as_ref().unwrap().sel.is_some());
    shortcut(&mut rt, Key::Escape, none); assert!(rt.state.menu.is_none());
    shortcut(&mut rt, Key::Text("G".into()), shift); assert!(rt.state.modal.is_some()); rt.update(|s, _| s.modal = None); run(&mut rt, 0.4);
    // the shortcut list opens and closes on the same key
    shortcut(&mut rt, key("h"), none); assert!(matches!(rt.state.modal, Some(crate::ui::sheets::Modal::Keys))); shortcut(&mut rt, key("h"), none); assert!(rt.state.modal.is_none());
    // tasks: into the list, tick, edit, delete
    rt.update(|s, _| { s.go(2); for n in ["One", "Two"] { m::create_task(&mut s.store.data, m::NewTask { title: n.into(), ..Default::default() }).unwrap(); } }); run(&mut rt, 0.5);
    let n = m::tab_list(rt.state.d(), "today").len(); assert!(n >= 2);
    shortcut(&mut rt, key("j"), none); let a = rt.state.cursor.clone().unwrap();
    shortcut(&mut rt, Key::Down, none); let b = rt.state.cursor.clone().unwrap(); assert_ne!(a, b);
    shortcut(&mut rt, key("."), none); assert!(rt.state.menu.is_some()); shortcut(&mut rt, Key::Escape, none); assert_eq!(rt.state.cursor.as_ref(), Some(&b));
    shortcut(&mut rt, Key::Backspace, none); assert_eq!(m::tab_list(rt.state.d(), "today").len(), n - 1);
    shortcut(&mut rt, Key::Escape, none); assert!(rt.state.cursor.is_none());
    // tabs by number, the calendar by arrows and brackets
    shortcut(&mut rt, key("2"), none); assert_eq!(rt.state.pref_str("tab", ""), m::TABS[1].0);
    shortcut(&mut rt, Key::Command('4'), Mods { cmd: true, ..Mods::default() }); shortcut(&mut rt, key("j"), none);
    let d = rt.state.cal.sel; shortcut(&mut rt, Key::Right, none); assert_eq!(rt.state.cal.sel, m::add(d, 1)); shortcut(&mut rt, Key::Escape, none);
    shortcut(&mut rt, key("2"), none); assert_eq!(rt.state.pref_str("calMode", ""), "week");
    // switches
    let l = rt.state.mode() == "lockin"; shortcut(&mut rt, key("l"), none); assert_ne!(rt.state.mode() == "lockin", l);
    shortcut(&mut rt, key("s"), none); assert!(rt.state.saver()); shortcut(&mut rt, key("s"), none); assert!(!rt.state.saver());
    let v = rt.state.vol(); shortcut(&mut rt, key("m"), none); assert!(rt.state.vol() < 0.005); shortcut(&mut rt, key("m"), none); assert!((rt.state.vol() - v).abs() < 0.01);
    shortcut(&mut rt, key("t"), none); assert_eq!(rt.state.d()["lockIn"]["timer"]["isRunning"], serde_json::json!(true)); shortcut(&mut rt, key("t"), none);
    shortcut(&mut rt, key("n"), none); assert!(rt.state.modal.is_some());
    // letters belong to the window while one is open
    assert!(!shortcut(&mut rt, key("g"), none)); assert!(rt.state.menu.is_none());
}
