//! LOCKIN2_SELFTEST=<file>: runs the live app through sound, film, windows and quitting, writing what it saw.
use crate::{shell, state::{HANDLE, S}, viz};
use std::{io::Write, sync::mpsc, time::Duration};

pub fn on() -> bool { std::env::var_os("LOCKIN2_SELFTEST").is_some() && std::env::var_os("LOCKIN2_HOME").is_some() }
fn ask<T: Send + 'static>(f: impl FnOnce(&mut S, &mut rune::Tx) -> T + Send + 'static) -> Option<T> {
    let (a, b) = mpsc::channel();
    HANDLE.get()?.update(move |s, tx| { let _ = a.send(f(s, tx)); });
    b.recv_timeout(Duration::from_secs(5)).ok()
}
pub fn note(s: &str) { if on() { eprintln!("[{}] {s}", chrono::Local::now().format("%S%.3f")); } }
pub fn start() {
    let short = std::env::var_os("LOCKIN2_SELFTEST_SHORT").is_some();
    std::thread::spawn(move || {
        let mut f = std::fs::File::create(std::env::var("LOCKIN2_SELFTEST").unwrap()).unwrap();
        let mut say = |k: &str, v: String| { let _ = writeln!(f, "{k}: {v}"); let _ = f.flush(); };
        let nap = |s: f64| std::thread::sleep(Duration::from_secs_f64(s));
        let look = |s: &S| format!("covered {:?} playing {} pos {:.2} dur {:.1} song film {:?} wall {:?} shapes {}", covered(), s.play.playing, s.play.pos, s.play.dur, s.play.video.as_ref().map(|v| (v.is_playing(), (v.time() * 100.0).round() / 100.0)), s.wall.as_ref().and_then(|w| w.player.as_ref()).map(|p| (p.is_playing(), (p.time() * 100.0).round() / 100.0)), !viz::LIVE.get().is_empty());
        let drift = || ask(|s, _| s.play.video.as_ref().map(|v| v.time())).flatten().zip(crate::svc::audio::position("song".into())).map(|(v, a)| format!("film minus sound {:+.3} s", v - a)).unwrap_or("no film".into());
        nap(if short { 1.0 } else { 4.0 });
        if std::env::var_os("LOCKIN2_SELFTEST_TOP").is_some() { ask(|_, _| float()); }
        nap(0.5);
        if std::env::var_os("LOCKIN2_SELFTEST_SAVER").is_some() {
            // Battery Saver: the wallpaper has its picture but doesn't move, with or without a song that has a video
            let see = |s: &S| format!("saver {} wall {:?} song film shown {} playing {}", s.saver(), s.wall.as_ref().and_then(|w| w.player.as_ref()).map(|p| (p.presented_time().is_some(), p.is_playing(), p.time())), s.film_shown(), s.play.playing);
            say("opened", ask(move |s, _| see(s)).unwrap_or_default());
            ask(|s, tx| { s.set_vol(0.01); s.set_playing(true, tx) }); nap(2.0); say("song on", ask(move |s, _| see(s)).unwrap_or_default());
            ask(|s, tx| s.flip_power(tx)); nap(3.0); say("full power", ask(move |s, _| see(s)).unwrap_or_default());
            ask(|s, tx| s.flip_power(tx)); nap(1.5); say("saver again", ask(move |s, _| see(s)).unwrap_or_default());
            ask(|s, tx| s.set_playing(false, tx));
        }
        if std::env::var_os("LOCKIN2_SELFTEST_FILM").is_some() {
            // how the picture passes from the wallpaper to a song, and from one song to the next
            let mut watch = |what: &str| { let from = std::time::Instant::now(); let mut last = String::new(); while from.elapsed().as_secs_f64() < 3.0 {
                let now = ask(|s, _| format!("film has picture {} shown {} settled {} old film {} wall moving {:?}", s.play.video.as_ref().is_some_and(|v| v.presented_time().is_some()), s.film_shown(), s.play.film_set, s.old_film.is_some(), s.wall.as_ref().and_then(|w| w.player.as_ref()).map(|p| p.is_playing()))).unwrap_or_default();
                if now != last { say(&format!("{what} +{:.2}s", from.elapsed().as_secs_f64()), now.clone()); last = now; } nap(0.03); } };
            ask(|s, tx| { s.set_vol(0.01); s.set_playing(true, tx) }); watch("wallpaper to song");
            ask(|s, tx| s.step(1, false, tx)); watch("next song"); ask(|s, tx| s.step(1, false, tx)); watch("song to song"); ask(|s, tx| s.step(1, false, tx)); watch("and again"); ask(|s, _| { s.set_pref("songVideo", false.into()); s.wall_state() }); watch("video off"); ask(|s, _| { s.set_pref("songVideo", true.into()); s.wall_state() }); watch("video back on");
            for i in 0..4 { nap(1.5); say(&format!("film {i}"), format!("{} {}", drift(), ask(move |s, _| look(s)).unwrap_or_default())); }
            ask(|s, _| s.seek_to(30.0)); for i in 0..3 { nap(1.2); say(&format!("after seek {i}"), drift()); }
            ask(|s, tx| s.step(1, false, tx)); for i in 0..3 { nap(1.5); say(&format!("next {i}"), drift()); }
            ask(|s, tx| s.set_playing(false, tx)); ask(|s, _| s.set_pref("songVideo", false.into()));
            ask(|s, _| { s.set_pref("wallSound", serde_json::json!({"on": true, "volume": 0.01, "viz": true})); s.wall_state(); s.feed_viz() });
            for i in 0..2 { nap(1.5); say(&format!("wallpaper {i}"), ask(move |s, _| look(s)).unwrap_or_default()); }
            ask(|s, _| { s.set_pref("wallSound", serde_json::json!({})); s.set_pref("songVideo", true.into()) });
        }
        if !short {
        say("start", ask(move |s, _| look(s)).unwrap_or("NO ANSWER".into()));
        ask(|s, tx| { s.set_vol(0.01); s.set_playing(true, tx) }); nap(5.0);
        say("song", ask(move |s, _| look(s)).unwrap_or_default());
        say("sync", drift());
        ask(|s, _| s.seek_to(60.0)); nap(3.0); say("sync after seek", drift());
        say("seek to 60", ask(move |s, _| look(s)).unwrap_or_default());
        ask(|s, tx| s.step(1, false, tx)); nap(4.0);
        for (e, st) in [("hits", "bars"), ("drums", "sparks"), ("pulse", "shock"), ("voice", "pills"), ("off", "bars")] {
            ask(move |s, _| { let mut v = s.viz(); v["engine"] = e.into(); v["style"] = st.into(); v["bars"] = 96.into(); s.set_pref("viz", v); s.feed_viz() }); nap(1.5); viz::probe(); nap(3.0);
            say(&format!("engine {e} on {st}"), viz::probe());
        }
        say("next", ask(move |s, _| format!("{} {}", s.play.id, look(s))).unwrap_or_default());
        ask(|s, _| { let d = s.play.dur; s.seek_to(d - 2.0) }); nap(6.0);
        say("ran off the end", ask(move |s, _| format!("{} {}", s.play.id, look(s))).unwrap_or_default());
        let wav = crate::os::cue("Glass");
        let n = ask(|s, _| crate::model::arr(crate::model::audio(s.d()), "tracks").len());
        let w = wav.clone(); ask(move |s, tx| s.add_songs(vec![w], tx)); nap(2.0);
        say("add a song", format!("{n:?} -> {:?}", ask(|s, _| crate::model::arr(crate::model::audio(s.d()), "tracks").len())));
        ask(|s, tx| s.set_playing(false, tx)); nap(2.0);
        say("pause", ask(move |s, _| look(s)).unwrap_or_default());
        ask(|s, _| s.set_pref("songVideo", false.into()));
        ask(|s, _| { s.set_pref("wallSound", serde_json::json!({"on": true, "volume": 0.01, "viz": true})); s.wall_state(); s.feed_viz() }); nap(8.0);
        say("wallpaper sound", ask(move |s, _| look(s)).unwrap_or_default());
        ask(|s, _| s.set_pref("songVideo", true.into()));
        ask(|s, _| { s.set_pref("wallSound", serde_json::json!({})); s.wall_state(); s.feed_viz() });
        for i in 0..7 { ask(move |s, _| s.go(i)); nap(0.5); }
        say("tracking", ask(|s, _| format!("{:?} last {:?} segments {}", s.now_app.as_ref().map(|a| !a.0.is_empty()), s.last_track.is_some(), crate::model::arr(s.d(), "usageSegments").len())).unwrap_or_default());
        ask(|s, _| shell::block_open(s, "Test")); nap(1.5);
        say("block up", format!("{}", shell::DRAWN.load(std::sync::atomic::Ordering::Relaxed)));
        ask(|s, _| s.end_block(false)); nap(0.8);
        say("block down", format!("{}", !shell::DRAWN.load(std::sync::atomic::Ordering::Relaxed)));
        }
        ask(|s, tx| shell::hide(s, tx)); nap(3.0);
        say("hidden", ask(move |s, _| format!("visible {} {}", s.visible, look(s))).unwrap_or("NO ANSWER".into()));
        say("window", format!("{:?}", HANDLE.get().map(|h| h.is_visible())));
        shell::show(); nap(3.0);
        say("shown again", ask(move |s, _| format!("visible {} {}", s.visible, look(s))).unwrap_or("NO ANSWER".into()));
        say("window", format!("{:?}", HANDLE.get().map(|h| h.is_visible())));
        say("done", "quitting".into());
        HANDLE.get().unwrap().update(|s, tx| shell::quit(s, tx));
    });
}

#[cfg(not(target_os = "macos"))] fn float() {}
#[cfg(not(target_os = "macos"))] fn covered() -> Vec<(i32, bool)> { vec![] }
#[cfg(target_os = "macos")] use appkit::{covered, float};
#[cfg(target_os = "macos")]
mod appkit {
/// Every window of this app, as AppKit objects.
fn windows(mut f: impl FnMut(*mut std::ffi::c_void)) {
    use std::ffi::c_void;
    unsafe {
        let get: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let at: extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
        let all = get(get(objc_getClass(c"NSApplication".as_ptr()), sel_registerName(c"sharedApplication".as_ptr())), sel_registerName(c"windows".as_ptr()));
        for i in 0..get(all, sel_registerName(c"count".as_ptr())) as usize { f(at(all, sel_registerName(c"objectAtIndex:".as_ptr()), i)); }
    }
}
#[link(name = "objc")]
unsafe extern "C" { fn objc_getClass(n: *const std::ffi::c_char) -> *mut std::ffi::c_void; fn sel_registerName(n: *const std::ffi::c_char) -> *mut std::ffi::c_void; fn objc_msgSend(); }
/// Keeps the test window in view, small, and out of the way of the mouse.
pub fn float() {
    use std::ffi::c_void;
    windows(|w| unsafe {
        let set: extern "C" fn(*mut c_void, *mut c_void, isize) = std::mem::transmute(objc_msgSend as *const ());
        let flag: extern "C" fn(*mut c_void, *mut c_void, bool) = std::mem::transmute(objc_msgSend as *const ());
        set(w, sel_registerName(c"setLevel:".as_ptr()), 3);
        flag(w, sel_registerName(c"setIgnoresMouseEvents:".as_ptr()), true);
        if wide(w) > 300.0 {
            set(w, sel_registerName(c"setCollectionBehavior:".as_ptr()), 1 | 256);
            let frame: extern "C" fn(*mut c_void, *mut c_void, R, bool) = std::mem::transmute(objc_msgSend as *const ());
            frame(w, sel_registerName(c"setFrame:display:".as_ptr()), R(20.0, 20.0, 520.0, 380.0), true);
        }
    });
}
#[repr(C)]
#[derive(Clone, Copy)]
struct R(f64, f64, f64, f64);
fn wide(w: *mut std::ffi::c_void) -> f64 {
    // SAFETY: `frame` returns an NSRect: four doubles.
    unsafe { let f: extern "C" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> R = std::mem::transmute(objc_msgSend as *const ()); f(w, sel_registerName(c"frame".as_ptr())).2 }
}
/// Whether each window is covered, as macOS sees it.
pub fn covered() -> Vec<(i32, bool)> {
    use std::ffi::c_void;
    let mut v = vec![];
    windows(|w| unsafe {
        let get: extern "C" fn(*mut c_void, *mut c_void) -> usize = std::mem::transmute(objc_msgSend as *const ());
        v.push((wide(w) as i32, get(w, sel_registerName(c"occlusionState".as_ptr())) & 2 == 0));
    });
    v
}
}
