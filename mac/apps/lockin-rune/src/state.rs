//! Lockin 2's state and everything that changes it: saving, tracking, timers, music, pictures.

use crate::model::{self as m, History, s};
use crate::store::{self, Store};
use crate::svc::{audio::{self, Cmd}, files};
use crate::{theme::{self, T}, ui::menus::{Menu, Modal}, viz};
use chrono::{Local, NaiveDate, Utc, Timelike};
use rune::{AppHandle, Image, ImageCache, Live, LiveText, Pixels, Player, TextEdit, Tx};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

pub static HANDLE: OnceLock<AppHandle<S>> = OnceLock::new();
/// Run `f` on the app from any thread, then redraw. Does nothing in a headless run.
pub fn post(f: impl FnOnce(&mut S, &mut Tx) + Send + 'static) { if let Some(h) = HANDLE.get() { h.update(f); } }
/// Slow work off the UI thread, its answer back on it.
pub fn job<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static, then: impl FnOnce(&mut S, R, &mut Tx) + Send + 'static) {
    std::thread::spawn(move || { let r = work(); post(move |s, tx| then(s, r, tx)); });
}

pub const PAGES: [(&str, &str, &str); 7] = [("pulse", "Pulse", "pulse"), ("tools", "Tools", "timer"), ("tasks", "Tasks", "todo"), ("calendar", "Calendar", "cal"), ("locks", "Locks", "lock"), ("settings", "Settings", "gear"), ("about", "About", "info")];
const SONG: &str = "song";
const CUE: &str = "cue";
const BLOCK: &str = "block";

#[derive(Clone)]
pub struct Toast { pub id: u64, pub text: String, pub bad: bool }
pub struct Calendar { pub y: i32, pub m: u32, pub sel: NaiveDate, pub dir: i32, pub flip: u32 }
/// The song that is loaded. The audio engine is the clock; the picture follows it.
#[derive(Default)]
pub struct Play { pub id: String, pub playing: bool, pub pos: f64, pub dur: f64, pub loaded: bool, pub dragging: bool, pub video: Option<Player>, pub ends: u32,
    /// Which load this is; whether its film is moving, so it may be shown; and whether it has faded fully in.
    pub n: u32, pub film_on: bool, pub film_set: bool, film_seen_on: bool, film_first: Option<f64>, film_when: Option<Instant> }
pub struct Wall { pub path: PathBuf, pub player: Option<Player>, pub image: Option<Pixels> }
pub struct Yt { pub url: TextEdit, pub video: bool, pub job: Option<String>, pub note: String, pub pct: f64, pub stage: &'static str, pub size: String, pub version: String, pub bad: bool }

pub struct S {
    /// Draws the visualiser without a song (test pictures only).
    pub demo_viz: bool, pub demo_block: bool, pub demo_guide: bool,
    /// The song title's sideways travel: its live offset, then its own width and the room it has.
    pub marq: Live<[f32; 2]>, pub marq_w: [f32; 2], pub marq_t: f64, pub film_seen: f64, pub crop0: [f64; 2],
    pub store: Store, pub prefs: Value, pub hist: History,
    pub page: usize, pub dir: i32,
    pub expanded: HashSet<String>, pub sub_draft: Option<(String, TextEdit)>, pub shake: String, pub swipe: Option<String>,
    pub cal: Calendar, pub day_clip: Vec<m::NewTask>,
    pub search: TextEdit, pub playlist: String, pub lock_app: TextEdit, pub lock_tags: TextEdit,
    /// The row the keyboard is on.
    pub cursor: Option<String>,
    pub zoomed: std::cell::Cell<f32>, pub menu: Option<Menu>, pub modal: Option<Modal>, pub toasts: Vec<Toast>, toast_n: u64,
    pub focus_view: bool, pub full: bool, pub visible: bool,
    pub play: Play, /// The last song's film, held until the next one has a picture.
    pub old_film: Option<(u32, Player)>, pub seek: Live<f32>, pub time_txt: LiveText, pub ring: Live<[f32; 2]>, pub tring: Live<[f32; 2]>, pub nudge: Live<[f32; 2]>, pub drag: Live<[f32; 2]>, pub wall: Option<Wall>, pub yt: Yt,
    pub now_app: Option<(String, String, chrono::DateTime<Utc>)>, pub last_track: Option<chrono::DateTime<Local>>, pub trusted: bool,
    pub block: Option<(String, Instant)>, snooze_until: Option<Instant>,
    pub low_power_auto: bool, pub power_need: Option<bool>,
    pub backups: Vec<Value>, pub hover_bucket: Option<usize>, pub login_item: bool, pub drop_hover: bool, pub anchors: HashMap<String, [f32; 4]>, pub fields: HashMap<&'static str, TextEdit>, pub set_mode_tab: String, pub picking: &'static str, pub look_tab: &'static str, pub hsv: Option<rune_kit::Hsv>, pub placing: Option<[f64; 3]>, pub chart_w: f32,
    images: Option<ImageCache>, tones: RefCell<Option<(String, Option<[rune_kit::Hsv; 2]>)>>, pub hex: TextEdit,  pics: RefCell<HashMap<PathBuf, Image>>, stamp: HashMap<String, u32>,
    pub headless: bool, dirty: bool, save_at: Option<Instant>, last_sec: i64, mode_left: i64, pub tick_n: u64,
}

// ───────── where things live ─────────
/// (application support, documents). `LOCKIN2_HOME` points both at a test folder.
pub fn roots() -> (PathBuf, PathBuf) {
    match std::env::var("LOCKIN2_HOME") { Ok(h) => (PathBuf::from(&h).join("support"), PathBuf::from(h).join("documents")), _ => crate::os::roots() }
}
pub fn documents() -> PathBuf { roots().1 }
pub fn data_dir() -> PathBuf { documents().join("Lockin 2 data") }

/// First launch: copy the first Lockin's data once. The original is only read. APFS clones the
/// files, so the copy is instant and takes no extra room until something changes.
fn first_run(support: &Path, dst: &Path) {
    if dst.join(store::DATA_FILE).exists() { return; }
    let old: Value = std::fs::read(support.join("lockin_app").join(store::CONFIG_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let src = old["storageDirectory"].as_str().map(PathBuf::from).unwrap_or_else(|| documents().join("lockin data"));
    if !src.join(store::DATA_FILE).is_file() || src == dst { return; }
    let part = dst.with_extension("partial");
    let _ = std::fs::remove_dir_all(&part);
    let _ = dst.parent().map(std::fs::create_dir_all);
    let ok = crate::os::copy_tree(&src, &part);
    if ok && !dst.exists() { let _ = std::fs::rename(&part, dst); } else { let _ = std::fs::remove_dir_all(&part); }
}

pub fn load() -> S {
    let headless = std::env::args().any(|a| matches!(a.as_str(), "--snap" | "--script" | "--tree" | "--video" | "--frames" | "--bench")) || cfg!(test);
    let (support, docs) = roots();
    let support2 = support.join("Lockin 2");
    let cfg = store::config_dir(&support2).join(store::CONFIG_FILE);
    let fresh = !cfg.exists();
    if fresh {
        first_run(&support, &data_dir());
        let _ = cfg.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&cfg, json!({"storageDirectory": data_dir()}).to_string());
    }
    let mut store = Store::load(&support2, &docs);
    // a phone's own buttons set the volume
    if fresh && crate::os::PHONE { store.data["lockIn"]["audio"]["volume"] = json!(1.0); }
    if fresh {
        let b = &mut store.data["settings"]["autoBackup"];
        for k in ["folder", "lastAt", "lastPath", "lastError"] { b[k] = json!(""); }
        store.data["settings"]["launchAtLogin"] = json!(false);
    }
    m::sync_audio(&mut store.data);
    let prefs = store.config["ui"].clone();
    let hist = History::parse(&store.data);
    let t = m::today();
    use chrono::Datelike;
    let a = m::audio(&store.data);
    let (id, pos) = (s(a, "activeTrackId").to_string(), a["currentTimeSeconds"].as_f64().unwrap_or(0.0));
    let playlist = Some(s(a, "activePlaylistId")).filter(|p| !p.is_empty()).unwrap_or(m::OFFLINE).to_string();
    let dur = m::track(&store.data, &id).and_then(|t| t["durationSeconds"].as_f64()).unwrap_or(0.0);
    let page = prefs["page"].as_u64().unwrap_or(0).min(6) as usize;
    let mut st = S { demo_viz: false, demo_block: false, demo_guide: false, marq: Live::new([0.0, 0.0]), marq_w: [0.0, 0.0], marq_t: 0.0, film_seen: -1.0, crop0: [0.0, 0.0],
        store, prefs, hist, page, dir: 1, expanded: HashSet::new(), sub_draft: None, shake: String::new(), swipe: None,
        cal: Calendar { y: t.year(), m: t.month(), sel: t, dir: 0, flip: 0 }, day_clip: vec![],
        search: TextEdit::new(""), playlist, lock_app: TextEdit::new(""), lock_tags: TextEdit::new(""),
        cursor: None, menu: None, modal: None, toasts: vec![], toast_n: 0, focus_view: false, zoomed: std::cell::Cell::new(1.0), full: false, visible: true,
        play: Play { id, pos, dur, ..Default::default() }, old_film: None, seek: Live::new(0.0), time_txt: LiveText::new(m::clock(pos)), ring: Live::new([0.0, 0.0]), tring: Live::new([0.0, 0.0]), nudge: Live::new([0.0, 0.0]), drag: Live::new([0.0, 0.0]), wall: None,
        yt: Yt { url: TextEdit::new(""), video: true, job: None, note: String::new(), pct: 0.0, stage: "", size: String::new(), version: String::new(), bad: false },
        now_app: None, last_track: None, trusted: true, block: None, snooze_until: None, low_power_auto: false, power_need: None,
        tones: RefCell::new(None), hex: TextEdit::new(""), backups: vec![], hover_bucket: None, login_item: false, drop_hover: false, anchors: HashMap::new(), fields: HashMap::new(), set_mode_tab: String::new(), picking: "", look_tab: "theme", hsv: None, placing: None, chart_w: 760.0, images: None, pics: RefCell::default(), stamp: HashMap::new(),
        headless, dirty: fresh, save_at: None, last_sec: -1, mode_left: -1, tick_n: 0,
    };
    st.show_pos();
    st.sync_wall();
    st
}

impl S {
    /// Where a control was last drawn: x, y, width, height.
    pub fn anchor(&self, k: &str) -> [f32; 4] { self.anchors.get(k).copied().unwrap_or([200.0, 100.0, 0.0, 0.0]) }
    pub fn d(&self) -> &Value { &self.store.data }
    pub fn set(&self, k: &str) -> &Value { &self.store.data["settings"][k] }

    // ───────── saved interface settings ─────────
    pub fn pref(&self, k: &str) -> &Value { &self.prefs[k] }
    pub fn pref_on(&self, k: &str, d: bool) -> bool { self.prefs[k].as_bool().unwrap_or(d) }
    pub fn pref_num(&self, k: &str, d: f64) -> f64 { self.prefs[k].as_f64().unwrap_or(d) }
    pub fn pref_str<'a>(&'a self, k: &str, d: &'a str) -> &'a str { self.prefs[k].as_str().unwrap_or(d) }
    pub fn set_pref(&mut self, k: &str, v: Value) {
        if !self.prefs.is_object() { self.prefs = json!({}); }
        self.prefs[k] = v;
        self.store.config["ui"] = self.prefs.clone();
        self.dirty_soon();
    }
    pub fn set_in(&mut self, group: &str, k: &str, v: Value) {
        let mut g = self.prefs[group].clone();
        if !g.is_object() { g = json!({}); }
        g[k] = v;
        self.set_pref(group, g);
    }
    /// Visualiser options with the defaults filled in.
    pub fn viz(&self) -> Value {
        let mut v = viz::defaults();
        if let Some(o) = self.prefs["viz"].as_object() { for (k, x) in o { v[k] = x.clone(); } }
        v
    }
    pub fn block_cfg(&self) -> Value {
        let mut v = json!({"title": "LOCK IN.", "text": "", "img": "", "dim": 0.55, "sound": "", "soundName": "", "vol": 0.8, "loop": true});
        if let Some(o) = self.prefs["block"].as_object() { for (k, x) in o { v[k] = x.clone(); } }
        v
    }

    // ───────── saving ─────────
    /// Something changed: write it to disk in a moment, off the UI thread.
    pub fn save(&mut self) { self.dirty = true; self.save_at = Some(Instant::now() + Duration::from_millis(700)); }
    fn dirty_soon(&mut self) { self.dirty = true; if self.save_at.is_none() { self.save_at = Some(Instant::now() + Duration::from_millis(700)); } }
    fn copy_for_save(&self) -> Store { Store { data: self.store.data.clone(), config: self.store.config.clone(), config_path: self.store.config_path.clone(), storage_dir: self.store.storage_dir.clone() } }
    pub fn flush(&mut self) {
        self.dirty = false; self.save_at = None;
        self.store.data["lockIn"]["audio"]["currentTimeSeconds"] = json!(self.play.pos);
        if self.headless && !cfg!(test) { return; }
        self.store.data["settings"]["lastSavedAt"] = json!(store::now_iso());
        saver().send(Job::Save(Box::new(self.copy_for_save()))).ok();
    }
    /// Save now and wait for the disk (quitting, or "Save now").
    pub fn flush_wait(&mut self) -> bool {
        self.flush();
        let (a, b) = mpsc::channel();
        saver().send(Job::Ack(a)).ok();
        b.recv_timeout(Duration::from_secs(20)).unwrap_or(false)
    }

    // ───────── messages ─────────
    pub fn toast(&mut self, text: impl Into<String>, tx: &mut Tx) { self.say(text.into(), false, tx) }
    pub fn oops(&mut self, text: impl Into<String>, tx: &mut Tx) { self.say(text.into(), true, tx) }
    fn say(&mut self, text: String, bad: bool, tx: &mut Tx) {
        self.toast_n += 1;
        self.toasts.push(Toast { id: self.toast_n, text, bad });
        if self.toasts.len() > 3 { self.toasts.remove(0); }
        let id = self.toast_n;
        let _ = tx;
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(if bad { 4200 } else { 2600 })); post(move |s, _| s.toasts.retain(|t| t.id != id)); });
    }
    /// Apply a change that can fail: saves on success, says why otherwise.
    pub fn act<R>(&mut self, tx: &mut Tx, f: impl FnOnce(&mut Value) -> m::Res<R>) -> Option<R> {
        match f(&mut self.store.data) { Ok(r) => { self.save(); Some(r) } Err(e) => { self.oops(e, tx); None } }
    }
    pub fn notify(&self, title: &str, body: &str) {
        if self.headless { return; }
        let (t, b) = (title.to_string(), body.to_string());
        std::thread::spawn(move || {
            if !crate::os::PHONE && rune_notify::available() && rune_notify::post(&rune_notify::Notification::new(store::new_id("n"), t.clone()).body(b.clone())) { return; }
            crate::os::tell(t, b);
        });
    }

    /// Shake whatever is bound to `nudge`: that can't be done yet.
    pub fn wobble(&self) { self.nudge.set([13.0, 0.0]); let n = self.nudge.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(60)); n.set([0.0, 0.0]); }); }

    // ───────── look ─────────
    pub fn mode(&self) -> &'static str { if self.d()["lockinMode"] == json!(true) { "lockin" } else { "normal" } }
    pub fn look(&self, mode: &str) -> &Value { &self.d()["settings"]["appearanceModes"][mode] }
    pub fn set_look(&mut self, mode: &str, k: &str, v: Value) { self.store.data["settings"]["appearanceModes"][mode][k] = v; self.save(); }
    pub fn saver(&self) -> bool { self.pref_str("power", "full") == "saver" }
    pub fn theme(&self, system_dark: bool) -> T { theme::build(self.look(self.mode()), self.pref("glass"), self.set("fontScale").as_f64().unwrap_or(1.0), system_dark, self.saver()) }

    /// See-through window: how much desktop shows, and whether it is blurred.
    pub fn window_glass(&self, tx: &mut Tx) {
        let clear = self.pref_num("winAlpha", 100.0) < 99.5;
        tx.set_window_transparent(clear);
        tx.set_window_backdrop(if clear && self.pref_on("winBlur", true) { rune::WindowBackdrop::Blur } else { rune::WindowBackdrop::None });
    }

    // ───────── pictures ─────────
    pub fn wake(&mut self, w: rune::Waker) { self.images = Some(ImageCache::new(w)); }
    /// A picture from the data folder at `size` points; None until it has loaded.
    pub fn pic(&self, rel: &str, size: f32) -> Option<Pixels> {
        if rel.is_empty() { return None; }
        let p = self.store.resolve(rel)?;
        let key = p.join(format!("{}-{}", size as u32, self.stamp.get(rel).unwrap_or(&0)));
        let mut pics = self.pics.borrow_mut();
        if !pics.contains_key(&key) {
            if !p.is_file() { return None; }
            let img = self.images.as_ref()?.file_scaled(&p, size, 2.0);
            if self.headless { img.wait().ok(); }
            pics.insert(key.clone(), img);
        }
        let i = &pics[&key];
        i.is_ready().then(|| i.pixels().clone())
    }
    /// The app's own icon, drawn by macOS's rules for icons rather than ours.
    pub fn app_icon(&self) -> Option<Pixels> { let i = self.images.as_ref()?.load_scaled(include_bytes!("../assets/icon.png").to_vec(), 80.0, 2.0); i.wait().ok(); i.is_ready().then(|| i.pixels().clone()) }
    // ───────── corner view ─────────
    /// The page as small clear panels in the corners, so the film shows.
    pub fn corners(&self) -> bool { self.pref_on("corner", false) }
    pub fn set_corners(&mut self, on: bool) { self.menu = None; self.dir = 0; self.set_pref("corner", json!(on)); }
    /// The file at `rel` was replaced: show the new one.
    pub fn restamp(&mut self, rel: &str) { *self.stamp.entry(rel.into()).or_default() += 1; }

    // ───────── wallpaper ─────────
    /// Makes the wallpaper match the current mode's setting.
    pub fn sync_wall(&mut self) {
        let rel = s(self.look(self.mode()), "wallpaperAssetPath").to_string();
        let path = if rel.is_empty() { None } else { self.store.resolve(&rel).filter(|p| p.is_file()) };
        if self.wall.as_ref().map(|w| &w.path) != path.as_ref() {
            if let Some(w) = self.wall.take() { if let Some(p) = w.player { p.pause(); } }
            self.wall = path.map(|path| {
                let video = files::VIDEO_EXTS.contains(&files::ext_of(&path).as_str());
                let player = video.then(|| { let p = Player::new(path.clone().into()); p.set_looping(true); p.set_muted(true); p });
                Wall { path, player, image: None }
            });
        }
        self.wall_state();
    }
    /// Plays, pauses and mutes the wallpaper to match what is on screen.
    pub fn wall_state(&mut self) {
        let covered = self.song_video_on();
        // Switched back on, its last picture is stale: wait for it to move, as for a new one.
        if covered && !self.play.film_seen_on && !self.headless { (self.play.film_on, self.play.film_set, self.play.film_first, self.play.film_when) = (false, false, None, None); }
        self.play.film_seen_on = covered;
        // (it keeps moving until the song's film has faded in over it)
        let hidden = covered && self.play.film_set;
        let (on, vol) = (self.prefs["wallSound"]["on"] == json!(true), self.prefs["wallSound"]["volume"].as_f64().unwrap_or(0.5));
        let run = self.visible && !self.saver() && !hidden;
        if let Some(p) = self.wall.as_ref().and_then(|w| w.player.as_ref()) {
            // Battery Saver shows it still. One that has never moved has no picture yet, so it runs up to its first.
            let first = self.visible && self.saver() && !self.headless && p.presented_time().is_none();
            p.set_muted(!on || covered || !self.visible || self.saver());
            p.set_volume((vol * vol * vol) as f32);
            if first || run || (on && self.visible && !covered && !self.saver()) { if !p.is_playing() { p.play(); } } else { p.pause(); }
        }
        if let Some(v) = &self.play.video { if self.play.playing && self.visible && !self.saver() { v.play(); } else { v.pause(); } }
        self.feed_viz();
    }

    // ───────── music ─────────
    pub fn vol(&self) -> f64 { m::audio(self.d())["volume"].as_f64().unwrap_or(0.5) }
    pub fn loop_mode(&self) -> &str { match s(m::audio(self.d()), "loopMode") { "" => "off", x => x } }
    pub fn song(&self) -> Option<&Value> { m::track(self.d(), &self.play.id) }
    pub fn song_video_on(&self) -> bool { self.play.video.is_some() && self.pref_on("songVideo", true) && self.bar_shown() && !self.saver() }
    pub fn bar_shown(&self) -> bool { !self.pref_on("barHidden", false) && self.song().is_some() }
    /// Whether the song's film has a picture to show. Drawn sooner, it flashes an empty frame.
    pub fn film_shown(&self) -> bool { self.song_video_on() && self.play.film_on }
    /// Watches a new film until it is moving, then lets it fade in over what was there. Returns whether to redraw.
    fn tick_film(&mut self) -> bool {
        let Some(v) = &self.play.video else { self.old_film = None; return false };
        if self.play.film_set { return false; }
        if self.headless { (self.play.film_on, self.play.film_set) = (true, true); self.old_film = None; return true; }
        if !self.play.film_on {
            let Some(at) = v.presented_time().filter(|_| !v.is_seeking()) else { return false };
            let (first, since) = (*self.play.film_first.get_or_insert(at), self.play.film_when.get_or_insert_with(Instant::now).elapsed());
            if at == first && self.play.playing && since < Duration::from_secs(2) { return false; }
            self.play.film_on = true;
            self.play.film_when = Some(Instant::now());
            return true;
        }
        if self.play.film_when.is_some_and(|t| t.elapsed() < Duration::from_millis(900)) { return false; }
        self.play.film_set = true;
        self.old_film = None;
        self.wall_state();
        true
    }
    /// The slider is 0–1; loudness follows its cube, the way ears hear it.
    pub fn set_vol(&mut self, v: f64) {
        let v = v.clamp(0.0, 1.0);
        self.store.data["lockIn"]["audio"]["volume"] = json!((v * 1000.0).round() / 1000.0);
        self.sound(Cmd::Volume { id: SONG.into(), volume: (v * v * v) as f32 });
        self.save();
        self.feed_viz();
    }
    fn sound(&self, c: Cmd) { if !self.headless { audio::send(c); } }
    pub fn play_song(&mut self, id: &str, tx: &mut Tx) {
        if id == self.play.id && self.play.loaded { return self.set_playing(!self.play.playing, tx); }
        self.load_song(id, 0.0);
        self.set_playing(true, tx);
    }
    fn load_song(&mut self, id: &str, pos: f64) {
        self.marq.set([0.0, 0.0]); self.marq_t = Utc::now().timestamp_millis() as f64 / 1000.0;
        let Some(t) = m::track(self.d(), id).cloned() else { return };
        let Some(path) = self.store.resolve(s(&t, "assetPath")) else { return };
        self.sound(Cmd::Pause { id: SONG.into(), pos: 0.0 });
        self.sound(Cmd::Load { id: SONG.into(), path });
        let v = self.vol();
        self.sound(Cmd::Volume { id: SONG.into(), volume: (v * v * v) as f32 });
        let shown = self.film_shown();
        if let Some(v) = self.play.video.take() { v.pause(); if shown { self.old_film = Some((self.play.n, v)); } }
        let video = Some(s(&t, "videoAssetPath")).filter(|p| !p.is_empty()).and_then(|p| self.store.resolve(p)).filter(|p| p.is_file()).map(|p| { let p = Player::new(p.into()); p.set_muted(true); if pos > 0.5 { p.seek(pos); } p });
        self.play = Play { id: id.into(), pos, dur: t["durationSeconds"].as_f64().unwrap_or(0.0), loaded: true, video, n: self.play.n + 1, ..Default::default() };
        self.play.film_seen_on = self.song_video_on();
        self.tick_film();
        let a = &mut self.store.data["lockIn"]["audio"];
        a["activeTrackId"] = json!(id);
        a["currentTimeSeconds"] = json!(pos);
        if self.pref_on("barHidden", false) { self.set_pref("barHidden", json!(false)); }
        self.show_pos();
        self.save();
    }
    /// The current song's picture changed on disk.
    pub fn reload_video(&mut self) {
        if let Some(v) = self.play.video.take() { v.pause(); }
        self.play.video = self.song().map(|t| s(t, "videoAssetPath").to_string()).filter(|p| !p.is_empty()).and_then(|p| self.store.resolve(&p)).filter(|p| p.is_file()).map(|p| { let v = Player::new(p.into()); v.set_muted(true); v.seek(self.play.pos); v });
        self.play.n += 1;
        (self.play.film_on, self.play.film_set, self.play.film_first, self.play.film_when) = (false, false, None, None);
        self.tick_film();
        self.wall_state();
    }
    pub fn set_playing(&mut self, on: bool, tx: &mut Tx) {
        if self.song().is_none() {
            let Some(id) = m::playlist_tracks(self.d(), &self.playlist).first().or(m::playlist_tracks(self.d(), m::OFFLINE).first()).map(|t| s(t, "id").to_string()) else { return self.toast("Add a song in Tools first.", tx) };
            self.load_song(&id, 0.0);
        }
        if !self.play.loaded { let (id, pos) = (self.play.id.clone(), self.play.pos); self.load_song(&id, pos); }
        if self.play.dur > 0.0 && self.play.pos >= self.play.dur - 0.3 { self.play.pos = 0.0; if let Some(v) = &self.play.video { v.seek(0.0); } }
        self.play.playing = on;
        crate::selftest::note(&format!("play {on}"));
        self.play.ends = 0;
        let (id, pos) = (SONG.to_string(), self.play.pos);
        self.sound(if on { Cmd::Play { id, pos } } else { Cmd::Pause { id, pos } });
        if !on { self.save(); }
        self.wall_state();
        self.lock_screen();
        kick();
    }
    /// The phone's lock screen shows the song too.
    fn lock_screen(&self) {
        if !crate::os::PHONE { return; }
        let Some(t) = self.song() else { return crate::os::media_off() };
        let cover = Some(s(t, "thumbAssetPath")).filter(|p| !p.is_empty()).and_then(|p| self.store.resolve(p)).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let list = m::playlist(self.d(), s(m::audio(self.d()), "activePlaylistId")).map_or("Lockin", |p| s(p, "name"));
        crate::os::media(s(t, "name"), list, &cover, self.play.playing, self.play.pos, self.play.dur);
    }
    pub fn seek_to(&mut self, pos: f64) {
        let pos = pos.clamp(0.0, (self.play.dur - 0.1).max(0.0));
        self.play.pos = pos;
        crate::selftest::note(&format!("seek {pos:.1}"));
        if !self.play.loaded { self.show_pos(); return; }
        self.sound(Cmd::Seek { id: SONG.into(), pos });
        if let Some(v) = &self.play.video { v.seek(pos); }
        self.show_pos();
        self.lock_screen();
    }
    fn show_pos(&self) {
        self.seek.set(if self.play.dur > 0.0 { (self.play.pos / self.play.dur).clamp(0.0, 1.0) as f32 } else { 0.0 });
        self.time_txt.set(m::clock(self.play.pos));
    }
    pub fn step(&mut self, by: i64, auto: bool, tx: &mut Tx) {
        let pl = s(m::audio(self.d()), "activePlaylistId").to_string();
        let ids: Vec<String> = m::playlist_tracks(self.d(), &pl).iter().map(|t| s(t, "id").to_string()).collect();
        let rnd = Utc::now().timestamp_subsec_nanos() as u64 / 7;
        match m::step_track(&ids, &self.play.id, by, &self.loop_mode().to_string(), auto, rnd) {
            Some(id) => { self.load_song(&id, 0.0); self.set_playing(true, tx); }
            None => { self.set_playing(false, tx); self.play.pos = 0.0; self.show_pos(); if let Some(v) = &self.play.video { v.seek(0.0); } }
        }
    }
    pub fn cycle_loop(&mut self) {
        let n = match self.loop_mode() { "off" => "playlist", "playlist" => "track", "track" => "shuffle", _ => "off" };
        self.store.data["lockIn"]["audio"]["loopMode"] = json!(n);
        self.save();
    }
    /// × on the bar: stop, and fade the song's picture away.
    pub fn close_bar(&mut self, tx: &mut Tx) {
        if self.play.playing { self.set_playing(false, tx); }
        self.set_pref("barHidden", json!(true));
        crate::os::media_off();
        self.wall_state();
    }
    /// Tells the visualiser what is playing and how it should look.
    /// The two strongest colours of the playing song's cover. None while it loads, or without a cover.
    pub fn song_tones(&self) -> Option<[rune_kit::Hsv; 2]> {
        let rel = s(self.song()?, "thumbAssetPath").to_string();
        let key = format!("{rel}-{}", self.stamp.get(&rel).unwrap_or(&0));
        if let Some((k, v)) = &*self.tones.borrow() { if *k == key { return *v; } }
        self.pic(&rel, 120.0)?;
        let at = self.store.resolve(&rel)?.join(format!("120-{}", self.stamp.get(&rel).unwrap_or(&0)));
        let (w, h, px) = self.pics.borrow().get(&at)?.to_rgba()?;
        let v = crate::tones::from_cover(w, h, &px);
        *self.tones.borrow_mut() = Some((key, v));
        v
    }
    /// The visualiser's two colours.
    pub fn viz_tones(&self, o: &Value, t: &theme::T) -> (rune::Color, rune::Color) {
        match s(o, "color") {
            "white" => (rune::Color::WHITE.alpha(0.7), rune::Color::WHITE), "wall" | "glass" => (rune::Color::WHITE, rune::Color::WHITE),
            "custom" => (theme::hex(s(o, "c0")).unwrap_or(t.accent), theme::hex(s(o, "c1")).unwrap_or(t.accent2)),
            "song" => self.song_tones().map_or((t.accent, t.accent2), |[a, b]| (theme::hex(&a.hex()).unwrap_or(t.accent), theme::hex(&b.hex()).unwrap_or(t.accent2))),
            _ => (t.accent, t.accent2),
        }
    }
    pub fn feed_viz(&self) {
        if self.headless { return; }
        let o = self.viz();
        let t = self.theme(true);
        let v = self.vol();
        let ring = s(&o, "style").to_string();
        let (c0, c1) = self.viz_tones(&o, &t);
        let path = self.song().and_then(|x| self.store.resolve(s(x, "assetPath"))).map(|p| p.to_string_lossy().into_owned());
        let wall = self.prefs["wallSound"].clone();
        let wall_on = wall["on"] == json!(true) && wall["viz"] == json!(true) && !self.play.playing && !self.song_video_on();
        let idle_ring = viz::style(&ring).ring && !self.play.playing && !wall_on;
        let active = self.visible && !self.saver() && !idle_ring && self.bar_or(wall_on);
        let (audio, voice) = if wall_on { (self.wall.as_ref().map(|w| w.path.to_string_lossy().into_owned()), None) } else { (path, Some(SONG.to_string())) };
        viz::update(viz::Cfg::new(&o, c0, c1, audio, voice, self.play.playing || wall_on, v > 0.0 || wall_on, active));
    }
    fn bar_or(&self, wall: bool) -> bool { wall || self.bar_shown() }

    // ───────── cues: timer bell, alerts, block screen ─────────
    pub fn cue(&self, sound: &Value, fallback: &str) {
        let rel = s(sound, "assetPath");
        let path = if rel.is_empty() { None } else { self.store.resolve(rel).filter(|p| p.is_file()) }.unwrap_or_else(|| crate::os::cue(fallback));
        let v = sound["volume"].as_f64().unwrap_or(0.82);
        self.play_file(CUE, path, v);
    }
    pub fn play_file(&self, id: &str, path: PathBuf, v: f64) {
        self.sound(Cmd::Unload { id: id.into() });
        self.sound(Cmd::Load { id: id.into(), path });
        self.sound(Cmd::Volume { id: id.into(), volume: v as f32 });
        self.sound(Cmd::Play { id: id.into(), pos: 0.0 });
    }
    pub fn stop_cue(&self) { self.sound(Cmd::Unload { id: CUE.into() }); }

    // ───────── modes and timers ─────────
    pub fn set_mode(&mut self, lockin: bool, secs: Option<i64>) {
        let was = self.mode();
        self.store.data["lockinMode"] = json!(lockin);
        self.store.data["modeSwitchTimer"] = match secs {
            None => store::default_mode_timer(),
            Some(n) => { let now = Utc::now(); let iso = |t: chrono::DateTime<Utc>| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
                json!({"active": true, "targetMode": if lockin { "lockin" } else { "normal" }, "revertMode": if lockin { "normal" } else { "lockin" }, "durationSeconds": n, "startedAt": iso(now), "endsAt": iso(now + chrono::Duration::seconds(n))}) }
        };
        reset_alert();
        if was != self.mode() { self.sync_wall(); }
        self.save();
        crate::shell::tray_refresh(self);
    }
    pub fn go(&mut self, page: usize) {
        if page == self.page { return; }
        self.dir = if page > self.page { 1 } else { -1 };
        crate::ui::kit::whoosh(self.dir as f32);
        self.page = page;
        self.menu = None; self.cursor = None;
        self.sub_draft = None;
        self.set_pref("page", json!(page));
    }
    pub fn set_power(&mut self, mode: &str, auto: bool) {
        self.low_power_auto = auto && mode == "saver";
        self.set_pref("power", json!(mode));
        self.wall_state();
    }

    // ───────── the clock: called a few times a second ─────────
    /// Returns whether anything on screen changed.
    pub fn tick(&mut self, pos: Option<f64>, tx: &mut Tx) -> bool {
        self.tick_n += 1;
        if self.visible && !self.play.playing && self.prefs["wallSound"]["viz"] == json!(true) { if let Some(p) = self.wall.as_ref().and_then(|w| w.player.as_ref()) { viz::wall_clock(p.time(), p.duration().unwrap_or(0.0)); } }
        if self.saver() && self.visible && self.wall.as_ref().and_then(|w| w.player.as_ref()).is_some_and(|p| p.is_playing() && p.presented_time().is_some()) { self.wall_state(); }
        // a song's colours come once its cover is read
        if s(&self.prefs["viz"], "color") == "song" && !self.headless { let had = self.tones.borrow().as_ref().map(|x| x.0.clone()); self.song_tones(); if self.tones.borrow().as_ref().map(|x| x.0.clone()) != had { self.feed_viz(); } }
        let mut redraw = self.tick_song(pos, tx) | self.tick_film() | crate::ui::menus::sweep();
        let now = Utc::now();
        if self.dirty && self.save_at.is_some_and(|t| t <= Instant::now()) { self.flush(); }
        if now.timestamp() == self.last_sec { return redraw; }
        self.last_sec = now.timestamp();
        let every = self.set("autoSaveIntervalSeconds").as_i64().unwrap_or(15).clamp(5, 300);
        if self.last_sec % every == 0 && self.dirty { self.flush(); }
        // the mode timer
        if self.d()["modeSwitchTimer"]["active"] == json!(true) {
            let left = store::mode_timer_remaining(self.d(), now);
            if left <= 0 {
                let back = s(&self.d()["modeSwitchTimer"], "revertMode") == "lockin";
                self.set_mode(back, None);
                self.notify("Timer finished", &format!("Back to {} mode.", store::mode_label(self.mode())));
            } else if left != self.mode_left { self.mode_left = left; crate::shell::tray_refresh(self); }
            redraw = true;
        }
        // the lock-in timer
        if self.d()["lockIn"]["timer"]["isRunning"] == json!(true) {
            if store::refresh_timer(&mut self.store.data, now) {
                // (hidden on a phone, its alarm clock rings instead)
                if self.visible || !crate::os::PHONE { self.cue(&self.d()["lockIn"]["bell"].clone(), "Glass"); }
                if !self.visible && !crate::os::PHONE { self.notify("Lock-in timer finished", "Time's up. Nice work."); }
                self.go(1);
                self.toast("Time's up. Nice work.", tx);
                self.save();
            }
            redraw = true;
        }
        self.sync_fields();
        if self.last_sec % 3600 == 0 { self.daily_backup(); }
        redraw || (self.visible && (self.page <= 1))
    }
    /// A title too long for its place waits 3 s, slides to its end, waits 2 s and slides back.
    pub fn slide_title(&mut self, now: f64) {
        let over = (self.marq_w[0] - self.marq_w[1]).max(0.0);
        let d = over as f64 / 38.0;
        let at = (now - self.marq_t).rem_euclid(5.0 + 2.0 * d);
        let to = if self.play.playing && over > 2.0 && at > 3.0 && at < 5.0 + d { -over } else { 0.0 };
        if !self.play.playing { self.marq_t = now; }
        if self.marq.get()[0] != to { self.marq.set([to, 0.0]); }
    }
    fn tick_song(&mut self, pos: Option<f64>, tx: &mut Tx) -> bool {
        self.slide_title(Utc::now().timestamp_millis() as f64 / 1000.0);
        if !self.play.playing || self.headless { return false; }
        match pos {
            Some(p) => {
                self.play.ends = 0;
                if !self.play.dragging { self.play.pos = p; self.show_pos(); }
                if self.play.dur < p { self.play.dur = p; }
                // the picture follows the sound
                // (small gaps are closed by nudging its speed, which nobody sees; only big ones jump)
                if let Some(v) = self.play.video.as_ref().filter(|v| v.is_playing() && self.visible && !v.is_seeking()) {
                    // its clock only moves with drawn frames: a covered window tells nothing, so leave it be
                    let (at, late) = (v.time(), p - v.time());
                    let stale = at == self.film_seen;
                    self.film_seen = at;
                    if stale { if v.rate() != 1.0 { v.set_rate(1.0); } }
                    else if late.abs() > 1.5 { if self.tick_n % 4 == 0 { v.seek(p + 0.1); } }
                    else { let r = if late.abs() < 0.035 { 1.0 } else { ((1.0 + late * 0.6).clamp(0.8, 1.3) * 50.0).round() as f32 / 50.0 }; if (v.rate() - r).abs() > 0.005 { v.set_rate(r); } }
                }
                false
            }
            // No position twice in a row, well into the song: it ended.
            None => { self.play.ends += 1; if self.play.ends < 3 { return false; } self.play.ends = 0; self.step(1, true, tx); true }
        }
    }

    // ───────── tracking ─────────
    /// One look at the app in front. Returns whether to redraw.
    pub fn sample(&mut self, app: &str, title: &str, tx: &mut Tx) -> bool {
        if !self.pref_on("tracking", true) || matches!(app, "" | "loginwindow" | "ScreenSaverEngine") { return false; }
        let now = Utc::now();
        let lockin = self.mode() == "lockin";
        let step = if lockin { 0.5 } else { self.set("trackingIntervalSeconds").as_f64().unwrap_or(20.0).max(5.0) };
        let merge = if lockin { 2500.0 } else { step * 1000.0 };
        let prev = m::arr(self.d(), "usageSegments").last().cloned();
        let new = lockin_data::usage::upsert(&mut self.store.data, app, title, now, merge, "active-window");
        if self.now_app.as_ref().is_none_or(|a| a.0 != app) { self.now_app = Some((app.into(), title.into(), now)); }
        self.last_track = Some(Local::now());
        self.dirty = true;
        let hit = { let mut k = ALERT.lock().unwrap(); lockin_data::usage::check_rules(&self.store.data, &mut k, app, title, prev.as_ref()) };
        if let Some((head, body, block)) = hit {
            if block {
                lockin_data::usage::upsert(&mut self.store.data, "Lockin", "lockin'", now, 2500.0, "lockin-refocus");
                reset_alert();
                if self.snooze_until.is_none_or(|t| t <= Instant::now()) && self.block.as_ref().is_none_or(|b| b.1.elapsed() > Duration::from_millis(1200)) { self.show_block(app); }
            } else {
                self.cue(&self.set("alertSound").clone(), "Sosumi");
                self.notify(&head, &body);
                self.oops(format!("{head}. {body}"), tx);
            }
        }
        if self.tick_n % 40 == 0 { lockin_data::usage::compact(&mut self.store.data, Local::now()); }
        if self.visible && self.page == 0 { self.hist = History::parse(self.d()); }
        let _ = new;
        self.visible
    }
    /// Android's log since `from`. Read again from the same place it gives the same list, so what was added from there on is replaced.
    pub fn add_usage(&mut self, from: i64, now: i64, open: i64, rows: Vec<(i64, i64, String)>) -> bool {
        // the last few seconds may still be missing something
        let next = if open > 0 { open } else { now - 10_000 };
        USED_TO.store(next, Relaxed);
        self.set_pref("usageTo", json!(next));
        if !self.pref_on("tracking", true) { return false; }
        let goal = self.d()["activeGoalId"].clone();
        let at = |ms: i64| chrono::DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let Some(v) = self.store.data["usageSegments"].as_array_mut() else { return false };
        while v.last().is_some_and(|x| s(x, "source") == "android-usage" && store::parse_date(&x["start"]).is_some_and(|d| d.timestamp_millis() >= from)) { v.pop(); }
        let mut before: Option<(i64, i64, String)> = None;
        let mut put = |r: (i64, i64, String)| v.push(json!({"id": store::new_id("segment"), "goalId": goal, "appName": r.2, "windowTitle": "", "start": at(r.0), "end": at(r.1), "durationSeconds": ((r.1 - r.0) as f64 / 1000.0).round().max(1.0) as i64, "source": "android-usage"}));
        for r in rows {
            // moving between an app's own screens isn't leaving it
            match &mut before { Some(b) if b.2 == r.2 && r.0 - b.1 < 3000 => b.1 = r.1, _ => if let Some(b) = before.replace(r) { put(b) } }
        }
        if let Some(b) = before { put(b); }
        self.last_track = Some(Local::now());
        self.dirty_soon();
        lockin_data::usage::compact(&mut self.store.data, Local::now());
        self.hist = History::parse(self.d());
        self.visible
    }
    pub fn show_block(&mut self, app: &str) {
        self.block = Some((app.into(), Instant::now()));
        let b = self.block_cfg();
        let snd = s(&b, "sound");
        if snd.is_empty() { self.cue(&self.set("alertSound").clone(), "Sosumi"); }
        else if let Some(p) = self.store.resolve(snd).filter(|p| p.is_file()) { self.play_file(BLOCK, p, b["vol"].as_f64().unwrap_or(0.8)); }
        crate::shell::block_open(self, app);
    }
    pub fn end_block(&mut self, snooze: bool) {
        self.block = None;
        if snooze { self.snooze_until = Some(Instant::now() + Duration::from_secs(60)); }
        self.sound(Cmd::Unload { id: BLOCK.into() });
        self.stop_cue();
        crate::shell::block_close();
    }
    /// Keeps the block screen's own sound going while it is up.
    pub fn loop_block_sound(&self, playing: bool) {
        let b = self.block_cfg();
        if self.block.is_some() && b["loop"] == json!(true) && !s(&b, "sound").is_empty() && !self.headless && !playing {
            if let Some(p) = self.store.resolve(s(&b, "sound")).filter(|p| p.is_file()) { self.play_file(BLOCK, p, b["vol"].as_f64().unwrap_or(0.8)); }
        }
    }

    // ───────── power ─────────
    pub fn power(&mut self, battery: bool, pct: u32, low: bool) -> bool {
        if !self.pref_on("powerAuto", true) { return false; }
        let need = battery && (low || pct <= 30);
        let fine = !battery || (!low && pct >= 35);
        let changed = self.power_need.replace(need) != Some(need);
        if need && changed && !self.saver() { self.set_power("saver", true); return true; }
        if fine && self.saver() && self.low_power_auto { self.set_power("full", false); return true; }
        false
    }

    // ───────── backups ─────────
    pub fn backup_dir(&self) -> PathBuf {
        match s(self.set("autoBackup"), "folder") { "" => crate::svc::backup::default_dir(&documents()), f => PathBuf::from(f) }
    }
    /// Today's backup, once a day, if it is switched on.
    pub fn daily_backup(&mut self) {
        let b = self.set("autoBackup").clone();
        if self.headless || b["enabled"] != json!(true) { return; }
        let last = store::parse_date(&b["lastAt"]).map(|t| t.with_timezone(&Local).date_naive());
        if last != Some(m::today()) { self.run_backup(None); }
    }
    pub fn run_backup(&mut self, say: Option<&'static str>) {
        let b = self.set("autoBackup").clone();
        let (dir, keep) = (self.backup_dir(), b["keep"].as_u64().unwrap_or(7).max(1) as usize);
        let assets = (b["includeAssets"] == json!(true)).then(|| self.store.assets_dir());
        let data = store::storage_snapshot(self.d());
        job(move || crate::svc::backup::write_daily(&dir, keep, &data, assets.as_deref()).map(|r| (r, crate::svc::backup::list(&dir))), move |st, r, tx| {
            let b = &mut st.store.data["settings"]["autoBackup"];
            match r {
                Ok((r, list)) => { b["lastAt"] = json!(store::now_iso()); b["lastPath"] = r["path"].clone(); b["lastError"] = json!(""); st.backups = list; if let Some(t) = say { st.toast(t, tx); } }
                Err(e) => { b["lastError"] = json!(e); st.oops(format!("Backup failed: {e}"), tx); }
            }
            st.save();
        });
    }
    /// Replaces everything with a restored document.
    pub fn adopt(&mut self, mut data: Value) {
        store::prepare_loaded(&mut data);
        self.store.data = data;
        m::sync_audio(&mut self.store.data);
        self.hist = History::parse(self.d());
        self.pics.borrow_mut().clear();
        self.sound(Cmd::Unload { id: SONG.into() });
        self.old_film = None;
        self.play = Play { id: s(m::audio(self.d()), "activeTrackId").into(), n: self.play.n + 1, ..Default::default() };
        self.wall = None;
        self.sync_wall();
        self.save();
    }
    pub fn hidden(&mut self, tx: &mut Tx) {
        if self.play.playing { self.set_playing(false, tx); }
        self.visible = false;
        self.menu = None;
        self.wall_state();
        self.flush();
    }
    pub fn shown(&mut self) { self.visible = true; self.hist = History::parse(self.d()); self.wall_state(); kick(); }
    /// Clock face as [HH, MM, SS, AM/PM].
    pub fn clock(&self) -> (String, String, &'static str) {
        let n = Local::now();
        (n.format("%I:%M").to_string(), n.format("%S").to_string(), if n.hour() < 12 { "AM" } else { "PM" })
    }
}

static ALERT: Mutex<String> = Mutex::new(String::new());
pub fn reset_alert() { ALERT.lock().unwrap().clear(); }

// ───────── background threads ─────────
enum Job { Save(Box<Store>), Ack(mpsc::Sender<bool>) }
fn saver() -> mpsc::Sender<Job> {
    static TX: OnceLock<Mutex<mpsc::Sender<Job>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new().name("saver".into()).spawn(move || {
            let mut ok = true;
            for j in rx { match j {
                Job::Save(mut s) => { s.save_config(); ok = s.save().is_ok(); }
                Job::Ack(a) => { a.send(ok).ok(); }
            } }
        }).expect("saver thread");
        Mutex::new(tx)
    }).lock().unwrap().clone()
}
static TICKER: OnceLock<std::thread::Thread> = OnceLock::new();
/// Wake the ticker now (playback just started, or the window came back).
pub fn kick() { if let Some(t) = TICKER.get() { t.unpark(); } }
static FAST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LOCKIN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(20_000);
use std::sync::atomic::Ordering::Relaxed;

static POWER: OnceLock<std::thread::Thread> = OnceLock::new();
static USAGE: OnceLock<std::thread::Thread> = OnceLock::new();
static USED_TO: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);
static SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Android keeps the log itself, also while Lockin is closed, so this only reads it, and only while Lockin is on screen.
fn read_usage() {
    USAGE.set(std::thread::current()).ok();
    if let Some(h) = HANDLE.get() { h.update_if(|s, _| { USED_TO.store(s.prefs["usageTo"].as_i64().unwrap_or(0), Relaxed); if let Some(t) = USAGE.get() { t.unpark(); } false }); }
    loop {
        let from = USED_TO.load(Relaxed);
        if from >= 0 && SEEN.load(Relaxed) && crate::os::trusted() {
            let now = Utc::now().timestamp_millis();
            // the first time, as far back as Android remembers
            if let Some((open, rows)) = crate::os::usage(if from == 0 { now - 9 * 86_400_000 } else { from }) {
                if let Some(h) = HANDLE.get() { h.update_if(move |s, _| s.add_usage(from, now, open, rows)); }
            }
        }
        std::thread::park_timeout(Duration::from_secs(20));
    }
}
/// What the phone tells Lockin (`Bridge.kt`).
#[cfg(target_os = "android")]
pub fn command(what: String, value: i64) {
    match what.as_str() {
        "show" => { SEEN.store(true, Relaxed); for t in [&USAGE, &POWER] { if let Some(t) = t.get() { t.unpark(); } } }
        "hide" => SEEN.store(false, Relaxed),
        "end" => { audio::send(Cmd::StopAll); return; }
        _ => {}
    }
    let Some(h) = HANDLE.get() else { return };
    h.update(move |s, tx| match what.as_str() {
        "show" => { crate::os::alarm(0); if !s.visible { s.shown(); } }
        "hide" => {
            s.visible = false; s.menu = None;
            let t = &s.d()["lockIn"]["timer"];
            if t["isRunning"] == json!(true) && let Some(e) = store::parse_date(&t["endsAt"]) { crate::os::alarm(e.timestamp_millis()); }
            s.wall_state(); s.flush();
        }
        "play" => if !s.play.playing { s.set_playing(true, tx) },
        "pause" => if s.play.playing { s.set_playing(false, tx) },
        "next" => s.step(1, false, tx),
        "prev" => if s.play.pos > 4.0 { s.seek_to(0.0) } else { s.step(-1, false, tx) },
        "seek" => s.seek_to(value as f64 / 1000.0),
        _ => {}
    });
}
pub fn start_threads() {
    // the clock: 4 times a second while music plays, else on each whole second
    std::thread::Builder::new().name("ticker".into()).spawn(|| {
        TICKER.set(std::thread::current()).ok();
        loop {
            // asked here, never on the UI thread: the engine may be busy opening a device
            let fast = FAST.load(Relaxed);
            let (pos, cue) = if fast { (audio::position(SONG.into()), audio::position(BLOCK.into()).is_some()) } else { (None, false) };
            if let Some(h) = HANDLE.get() { h.update_if(move |s, tx| {
                FAST.store(s.play.playing || s.block.is_some(), Relaxed);
                LOCKIN.store(if s.mode() == "lockin" { 500 } else { (s.set("trackingIntervalSeconds").as_f64().unwrap_or(20.0).max(5.0) * 1000.0) as u64 }, Relaxed);
                s.loop_block_sound(cue);
                s.tick(pos, tx)
            }); }
            let ms = Utc::now().timestamp_subsec_millis() as u64;
            std::thread::park_timeout(Duration::from_millis(if FAST.load(Relaxed) { 250 } else { (1000 - ms % 1000).max(20) + 4 }));
        }
    }).expect("ticker");
    if crate::os::PHONE { std::thread::Builder::new().name("tracker".into()).spawn(read_usage).expect("tracker"); }
    // which app is in front
    else { std::thread::Builder::new().name("tracker".into()).spawn(|| {
        let mut last = Instant::now() - Duration::from_secs(99);
        let mut last_app = String::new();
        loop {
            let gap = LOCKIN.load(Relaxed);
            std::thread::sleep(Duration::from_millis(if gap <= 500 { 500 } else { 1500 }));
            // Between samples, notice an app switch straight away; it costs one cheap look.
            let Some((name, title)) = crate::os::front() else { continue };
            if last.elapsed().as_millis() as u64 + 20 < gap && name == last_app { continue; }
            last = Instant::now();
            last_app = name.clone();
            if let Some(h) = HANDLE.get() { h.update_if(move |s, tx| s.sample(&name, &title, tx)); }
        }
    }).expect("tracker"); }
    // power source, and whether macOS lets us read window titles
    std::thread::Builder::new().name("power".into()).spawn(|| loop {
        let (b, p, l) = crate::os::power();
        let ok = crate::os::trusted();
        if let Some(h) = HANDLE.get() { h.update_if(move |s, _| { let c = s.trusted != ok; s.trusted = ok; s.power(b, p, l) || c }); }
        std::thread::park_timeout(Duration::from_secs(60));
    }).map(|t| POWER.set(t.thread().clone())).expect("power").ok();
}
