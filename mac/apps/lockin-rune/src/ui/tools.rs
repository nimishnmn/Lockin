//! Tools: the lock-in timer, and the songs that go with it.

use super::{kit::*, menus::{Item, item}, sheets::Modal};
use crate::{model::{self as m, s as st}, state::{S, job, post}, store, svc::{audio, files, youtube::{self, Want}}, theme::{BAD, OK, T}};
use rune::{Color, El, FileDialogOptions, PointerEvent, Spring, TextEdit, Transition, Tx, col, el, row};
use rune_kit::{Kit, RollingText};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const AUDIO_EXTS: [&str; 9] = ["mp3", "m4a", "aac", "wav", "flac", "ogg", "aif", "aiff", "mp4"];

impl S {
    /// Copy chosen or dropped songs into the library.
    pub fn add_songs(&mut self, paths: Vec<PathBuf>, tx: &mut Tx) {
        let paths: Vec<_> = paths.into_iter().filter(|p| AUDIO_EXTS.contains(&files::ext_of(p).as_str())).collect();
        if paths.is_empty() { return self.oops("Those files aren't songs Lockin can play.", tx); }
        let (assets, pl, n) = (self.store.assets_dir(), self.playlist.clone(), paths.len());
        self.toast(if n == 1 { "Adding the song…".into() } else { format!("Adding {n} songs…") }, tx);
        job(move || paths.into_iter().rev().map(|src| {
            let name = src.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            if !audio::can_decode(&src) { return Err(format!("“{name}” can't be played.")); }
            let id = store::new_id("track");
            let file = format!("{id}.{}", files::ext_of(&src));
            files::copy_file(&src, &assets.join("audio").join(&file))?;
            Ok(json!({"id": id, "name": name, "fileName": file, "sourceType": "offline", "sourceUrl": "", "videoId": "", "playlistSourceId": "", "thumbnailUrl": "", "thumbAssetPath": "", "videoAssetPath": "", "videoHasAudio": false, "assetPath": format!("assets/audio/{file}"), "durationSeconds": crate::os::length(&src).round(), "fileUrl": "", "createdAt": store::now_iso()}))
        }).collect::<Vec<Result<Value, String>>>(), move |s, r, tx| {
            let mut ok = 0;
            for t in r { match t { Ok(t) => { let id = st(&t, "id").to_string(); m::add_track(&mut s.store.data, t); m::in_playlist(&mut s.store.data, &pl, &id, true); ok += 1; } Err(e) => s.oops(e, tx) } }
            if ok > 0 { s.save(); s.toast(if ok == 1 { "Song added".into() } else { format!("{ok} songs added") }, tx); }
        });
    }
    fn delete_song(&mut self, id: &str, tx: &mut Tx) {
        if self.play.id == id { self.set_playing(false, tx); audio::send(audio::Cmd::Unload { id: "song".into() }); self.play = Default::default(); crate::os::media_off(); self.wall_state(); }
        for f in m::remove_track(&mut self.store.data, id) { if let Some(p) = self.store.resolve(&f) { std::fs::remove_file(p).ok(); } }
        self.save();
        self.toast("Song deleted", tx);
    }
    /// Give a song a new video (or none), and drop the old file.
    fn set_video(&mut self, id: &str, rel: &str) {
        let Some(t) = m::track_mut(&mut self.store.data, id) else { return };
        let old = st(t, "videoAssetPath").to_string();
        t["videoAssetPath"] = json!(rel); t["videoHasAudio"] = json!(false);
        if !old.is_empty() && old != rel { if let Some(p) = self.store.resolve(&old) { std::fs::remove_file(p).ok(); } }
        self.save();
        if self.play.id == id { self.reload_video(); }
    }
    fn yt_start(&mut self, url: String, id: String, want: Want, tx: &mut Tx) {
        if self.yt.job.is_some() { return self.oops("One download at a time.", tx); }
        if url.trim().is_empty() { return self.oops("Paste a YouTube link first.", tx); }
        let jid = store::new_id("dl");
        crate::os::fetching(true);
        (self.yt.job, self.yt.pct, self.yt.note, self.yt.bad) = (Some(jid.clone()), 0.0, "Starting…".into(), false);
        (self.yt.stage, self.yt.size) = ("ready", String::new());
        let (assets, whole, pl) = (self.store.assets_dir(), want.audio, self.playlist.clone());
        let (id2, url2) = (id.clone(), url.trim().to_string());
        let u = url2.clone();
        job(move || youtube::download(|v| post(move |s, _| {
            let video = st(&v, "part") == "video";
            let mb = |k: &str| v[k].as_f64().map(|b| b / 1_048_576.0);
            s.yt.pct = v["percent"].as_f64().unwrap_or(0.0);
            // (Windows and Android bring their own yt-dlp, set up once)
            let tools = st(&v, "part") == "tools";
            (s.yt.stage, s.yt.note) = match (st(&v, "stage"), video) {
                ("process", _) if tools => ("process", "Setting up the downloader".into()),
                _ if tools => ("download", "Getting the downloader, only this once".into()),
                ("process", _) => ("process", match st(&v, "step") { "ExtractAudio" => "Processing the sound", x if x.starts_with("Thumbnails") => "Processing the cover", _ => "Processing" }.into()),
                ("ready", true) => ("ready", "Finding the video".into()), ("ready", _) => ("ready", "Finding the song".into()),
                (_, true) => ("download", "Downloading the video".into()), _ => ("download", "Downloading the song".into()),
            };
            s.yt.size = match (s.yt.stage, mb("got"), mb("total")) {
                ("download", Some(g), t) => format!("{g:.1}{} MB{}", t.map(|t| format!(" of {t:.1}")).unwrap_or_default(), mb("speed").map(|x| format!(", {x:.1} MB/s")).unwrap_or_default()),
                _ => String::new(),
            };
        }), &jid, &u, &assets, &id2, want), move |s, r, tx| {
            s.yt.job = None; s.yt.pct = 0.0; s.yt.version.clear(); s.yt_version();
            crate::os::fetching(false);
            match r {
                Err(e) if e == "Cancelled." => { s.yt.note = String::new(); s.toast("Download cancelled", tx); }
                Err(e) => { if s.modal.is_none() { s.oops(format!("Download failed. {e}"), tx); } s.yt.note = e; s.yt.bad = true; }
                Ok(v) => {
                    let video = Some(st(&v, "videoFile")).filter(|x| !x.is_empty()).map(|x| format!("assets/videos/{x}")).unwrap_or_default();
                    s.yt.note = match v["videoError"].as_str() { Some(e) => { s.yt.bad = true; format!("The song is in. Its video failed: {e}") } None => String::new() };
                    if whole {
                        let file = st(&v, "fileName");
                        m::add_track(&mut s.store.data, json!({"id": id, "name": st(&v, "title"), "fileName": file, "sourceType": "offline", "sourceUrl": url2, "videoId": st(&v, "videoId"), "playlistSourceId": "", "thumbnailUrl": st(&v, "thumbnail"),
                            "thumbAssetPath": v["thumbFile"].as_str().map(|t| format!("assets/thumbs/{t}")).unwrap_or_default(), "videoAssetPath": video, "videoHasAudio": false, "assetPath": format!("assets/audio/{file}"), "durationSeconds": v["duration"].as_f64().unwrap_or(0.0).round(), "fileUrl": "", "createdAt": store::now_iso()}));
                        m::in_playlist(&mut s.store.data, &pl, &id, true);
                        s.yt.url = TextEdit::new("");
                        s.toast("Song added", tx);
                    } else { s.set_video(&id, &video); s.toast("Video added", tx); }
                    s.save();
                }
            }
        });
    }
    pub fn song_menu(&mut self, id: &str, x: f32, y: f32) {
        let Some(t) = m::track(self.d(), id).cloned() else { return };
        let i = || id.to_string();
        let has = |k: &str| !st(&t, k).is_empty();
        let (a, b, c, d, e, f, g) = (i(), i(), i(), i(), i(), i(), i());
        let name = st(&t, "name").to_string();
        let mut v = vec![item("play", "Play", move |s, tx| if s.play.id == a && s.play.loaded { s.set_playing(true, tx) } else { s.play_song(&a, tx) }),
            item("pencil", "Rename", move |s, _| { let b = b.clone(); s.modal = Some(Modal::prompt("Rename song", "Name", &name, "Rename", move |s, n, tx| { if n.trim().is_empty() { s.oops("A song needs a name.", tx); return false; } if let Some(t) = m::track_mut(&mut s.store.data, &b) { t["name"] = json!(n.trim()); } true })) }),
            item("image", if has("thumbAssetPath") { "Change cover" } else { "Add cover" }, move |s, tx| { let c2 = c.clone(); s.pick_picture(tx, format!("assets/thumbs/{c}.png"), move |s, rel, _| { let old = m::track(s.d(), &c2).map(|t| st(t, "thumbAssetPath").to_string()).unwrap_or_default(); if !old.is_empty() && old != rel { if let Some(p) = s.store.resolve(&old) { std::fs::remove_file(p).ok(); } } if let Some(t) = m::track_mut(&mut s.store.data, &c2) { t["thumbAssetPath"] = json!(rel); } }) })];
        if has("thumbAssetPath") { v.push(item("x", "Remove cover", move |s, _| { if let Some(p) = m::track(s.d(), &d).and_then(|t| s.store.resolve(st(t, "thumbAssetPath"))) { std::fs::remove_file(p).ok(); } if let Some(t) = m::track_mut(&mut s.store.data, &d) { t["thumbAssetPath"] = json!(""); } s.save(); })); }
        v.push(Item::Line);
        v.push(item("video", if has("videoAssetPath") { "Replace video" } else { "Add video" }, move |s, tx| { let e = e.clone(); s.pick_file(tx, "Choose a video", "Videos", files::VIDEO_EXTS, move |s, src, _| {
            let rel = format!("assets/videos/{e}-{}.{}", store::now_iso().replace([':', '.'], ""), files::ext_of(&src));
            let Some(dst) = s.store.resolve(&rel) else { return };
            let e = e.clone();
            job(move || files::copy_file(&src, &dst), move |s, r, tx| match r { Ok(()) => { s.set_video(&e, &rel); s.toast("Video added", tx); } Err(x) => s.oops(x, tx) });
        }) }));
        if has("sourceUrl") && !has("videoAssetPath") { let url = st(&t, "sourceUrl").to_string(); v.push(item("download", "Download video", move |s, tx| s.yt_start(url.clone(), f.clone(), Want { audio: false, video: true }, tx))); }
        if has("videoAssetPath") { let i = i(); v.push(item("x", "Remove video", move |s, tx| { s.set_video(&i, ""); s.toast("Video removed", tx); })); }
        let lists: Vec<_> = m::arr(m::audio(self.d()), "playlists").iter().filter(|p| p["system"] != json!(true)).map(|p| (st(p, "id").to_string(), st(p, "name").to_string(), m::arr(p, "trackIds").contains(&json!(id)))).collect();
        if !lists.is_empty() { v.push(Item::Line); v.push(Item::Note("In playlists".into())); for (pid, n, on) in lists { let i = i(); v.push(item("list", n, move |s, _| { m::in_playlist(&mut s.store.data, &pid, &i, !on); s.save(); }).on(on)); } }
        v.push(Item::Line);
        v.push(item("trash", "Delete song", move |s, _| { let g = g.clone(); s.modal = Some(Modal::confirm("Delete this song?", "Its sound, cover and video are removed from Lockin. This can't be undone.", "Delete song", move |s, tx| s.delete_song(&g, tx))) }).danger());
        self.open_menu(x, y, st(&t, "name"), v);
    }
    pub fn list_menu(&mut self, id: &str, x: f32, y: f32) {
        let Some(p) = m::playlist(self.d(), id) else { return };
        let (name, sys, pic) = (st(p, "name").to_string(), p["system"] == json!(true), !st(p, "imageAssetPath").is_empty());
        if sys { return self.open_menu(x, y, name, vec![item("plus", "Add songs", |s, tx| s.choose_songs(tx))]); }
        let i = || id.to_string();
        let (a, b, c, d, e, n2) = (i(), i(), i(), i(), i(), name.clone());
        let mut v = vec![item("music", "Choose songs", move |s, _| s.modal = Some(Modal::Songs(a.clone()))),
            item("pencil", "Rename", move |s, _| { let b = b.clone(); s.modal = Some(Modal::prompt("Rename playlist", "Name", &n2, "Rename", move |s, n, tx| { if n.trim().is_empty() { s.oops("A playlist needs a name.", tx); return false; } if let Some(p) = m::playlist_mut(&mut s.store.data, &b) { p["name"] = json!(n.trim().chars().take(64).collect::<String>()); } true })) }),
            item("image", if pic { "Change picture" } else { "Add picture" }, move |s, tx| { let c2 = c.clone(); s.pick_picture(tx, format!("assets/playlist-images/{c}.png"), move |s, rel, _| if let Some(p) = m::playlist_mut(&mut s.store.data, &c2) { p["imageAssetPath"] = json!(rel); }) })];
        if pic { v.push(item("x", "Remove picture", move |s, _| { if let Some(p) = m::playlist_mut(&mut s.store.data, &d) { p["imageAssetPath"] = json!(""); } s.save(); })); }
        v.extend([Item::Line, item("trash", "Delete playlist", move |s, _| { let e = e.clone(); s.modal = Some(Modal::confirm("Delete this playlist?", "The songs stay in your library.", "Delete playlist", move |s, _| { m::delete_playlist(&mut s.store.data, &e); s.playlist = m::OFFLINE.into(); })) }).danger()]);
        self.open_menu(x, y, name, v);
    }
    pub fn new_playlist(&mut self) { self.modal = Some(Modal::prompt("New playlist", "Name", "", "Create", |s, n, _| { let id = m::create_playlist(&mut s.store.data, n); s.playlist = id; true })); }
    fn yt_version(&mut self) {
        if self.yt.version.is_empty() { job(youtube::status, |s, v, _| { s.yt.version = if v["ok"] == json!(true) { st(&v, "version").into() } else { String::new() }; if v["ok"] != json!(true) { s.yt.note = st(&v, "error").into(); s.yt.bad = crate::os::MAC; } }); }
    }
    pub fn open_youtube(&mut self) {
        self.modal = Some(Modal::YouTube);
        self.yt_version();
    }
    pub fn choose_songs(&mut self, tx: &mut Tx) {
        let o = FileDialogOptions { title: "Add songs".into(), ..Default::default() }.filter("Songs", &AUDIO_EXTS);
        crate::pick::many(tx, o, |s, v, tx| s.add_songs(v, tx));
    }
}

pub fn view(s: &S, t: &T, w: f32) -> El {
    let two = w > 1040.0;
    let (a, b) = (rise(timer(s, t), 1, t), rise(music(s, t, w), 2, t));
    let body = if two { still(row()).w_full().gap(18.0).items_start().child(a.w(372.0)).child(b.grow(1.0).flex_basis(0.0).min_w(0.0)) } else { still(col()).w_full().gap(18.0).child(a.w_full()).child(b.w_full()) };
    scroller("tools-scroll").h_full().child(still(col()).w_full().max_w(1320.0).self_center().px(gutter()).pt(gutter()).pb(below()).gap(18.0).child(rise(heading(t, "Tools", ""), 0, t)).child(body))
}
pub fn left(s: &S) -> i64 {
    let tm = &s.d()["lockIn"]["timer"];
    if tm["isRunning"] == json!(true) { store::parse_date(&tm["endsAt"]).map_or(0, |e| ((e - chrono::Utc::now()).num_milliseconds() as f64 / 1000.0).ceil() as i64).max(0) } else { tm["remainingSeconds"].as_i64().unwrap_or(0) }
}
fn timer(s: &S, t: &T) -> El {
    let tm = &s.d()["lockIn"]["timer"];
    let (total, left, run) = (tm["durationSeconds"].as_i64().unwrap_or(1500), left(s), tm["isRunning"] == json!(true));
    let k = Kit::from_palette(rune_kit::PaletteSeed { bg: t.bg, fg: t.text, accent: t.accent });
    let z = 236.0;
    let face = el().size(z, z).self_center().child(ring("timer-ring", z, 12.0, left as f32 / total.max(1) as f32, t.item_hi, t.accent, t.accent2, &s.tring))
        .child(col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().gap(5.0).child(RollingText::new("timer-t", store::format_countdown(left)).font(t.d(if left >= 3600 { 38.0 } else { 50.0 }, 600.0)).color(t.text).motion_blur(!t.calm).build(&k)).child(tx(if run { format!("ends {}", store::parse_date(&tm["endsAt"]).map(|d| d.with_timezone(&chrono::Local).format("%-I:%M %p").to_string()).unwrap_or_default()) } else if left == 0 { "Done".into() } else if left < total { "Paused".into() } else { "Ready".into() }, t.f(12.5, 550.0), t.muted)));
    let ctl = row().w_full().justify_center().gap(12.0).center_y().child(icon_btn(t, "t-reset", "restore", "Reset", 44.0, move |s, _| { m::timer_set(&mut s.store.data, total); s.save(); }))
        .child(press(row().key("t-go").h(50.0).px(28.0).gap(10.0).radius(25.0).center().gradient(t.accent.mix(Color::WHITE, 0.12), t.accent).shadow(8.0, 24.0, t.accent.alpha(0.4)).child(icon_w(if run { "pause" } else { "play" }, 19.0, if run { 3.0 } else { 1.6 }, t.on_accent)).child(tx(if run { "Pause" } else if left < total && left > 0 { "Resume" } else { "Start" }, t.f(15.0, 680.0), t.on_accent)), if run { "Pause the timer" } else { "Start the timer" }, |s, _| { s.stop_cue(); m::timer_toggle(&mut s.store.data); crate::os::ask_notices(); s.save(); }))
        .child(icon_btn(t, "t-bell", "bell", "Timer bell", 44.0, |s, _| s.open_settings(3)));
    let unit = |key: &'static str, name: &str, v: i64, by: i64| {
        let b = |dir: i64| move |s: &mut S, _: &mut Tx| { let d = &s.d()["lockIn"]["timer"]; if d["isRunning"] == json!(true) { return; } let n = d["durationSeconds"].as_i64().unwrap_or(1500) + by * dir; if n > 0 { m::timer_set(&mut s.store.data, n); s.save(); } };
        col().grow(1.0).flex_basis(0.0).items_center().gap(1.0).py(5.0).radius(16.0).fill(t.item).border(1.0, t.line).opacity(if run { 0.45 } else { 1.0 })
            .child(ghost_btn(t, &format!("{key}-u"), "up", &format!("More {name}"), 28.0, t.muted, b(1))).child(tx(format!("{v:02}"), t.d(21.0, 600.0), t.text)).child(tx(name, t.f(10.5, 550.0), t.muted)).child(ghost_btn(t, &format!("{key}-d"), "down", &format!("Fewer {name}"), 28.0, t.muted, b(-1)))
    };
    let units = row().w_full().gap(9.0).child(unit("uh", "hours", total / 3600, 3600)).child(unit("um", "minutes", total / 60 % 60, 60)).child(unit("us", "seconds", total % 60, 1));
    let list = m::arr(&s.d()["lockIn"], "presets");
    let have = list.iter().any(|p| p["durationSeconds"].as_i64() == Some(total));
    let presets = row().w_full().flex_wrap().gap(8.0).justify_center().children(list.iter().map(|p| {
        let (id, secs) = (st(p, "id").to_string(), p["durationSeconds"].as_i64().unwrap_or(1500));
        let c = chip(t, &format!("tp-{id}"), st(p, "label"), secs == total, move |s, _| { m::timer_set(&mut s.store.data, secs); s.save(); });
        let i2 = id.clone();
        c.motion(SNAP).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| { let i = i2.clone(); s.open_menu(e.window_x, e.window_y, "Preset", vec![item("x", "Remove preset", move |s, _| { if let Some(l) = s.store.data["lockIn"]["presets"].as_array_mut() { l.retain(|p| st(p, "id") != i); } s.save(); crate::shell::tray_refresh(s); }).danger()]) })
    })).children((!have).then(|| press(row().key("tp-add").h(30.0).px(12.0).gap(6.0).radius(15.0).center().border(1.0, t.accent.alpha(0.5)).fill(t.accent.alpha(0.1)).child(icon("plus", 12.0, t.ink)).child(tx(format!("Save {}", store::format_preset(total)), t.f(12.5, 600.0), t.ink)), "Save as a preset", move |s, tx| { let l = store::format_preset(total); if let Some(v) = s.store.data["lockIn"]["presets"].as_array_mut() { v.push(json!({"id": store::new_id("preset"), "label": l, "durationSeconds": total})); v.sort_by_key(|p| p["durationSeconds"].as_i64()); } s.save(); crate::shell::tray_refresh(s); s.toast("Preset saved", tx); }).transition(Transition::scale(0.8).combined(Transition::opacity()))));
    card(t).key("timer").matched("c-1a").padding(24.0).gap(18.0).child(row().w_full().gap(10.0).center_y().child(icon("timer", 17.0, t.ink)).child(tx("Lock-in timer", t.d(17.0, 600.0), t.text))).child(face).child(ctl).child(units).child(presets)
}

fn music(s: &S, t: &T, w: f32) -> El {
    let au = m::audio(s.d());
    let lists = m::arr(au, "playlists");
    let cur = m::playlist(s.d(), &s.playlist).or(lists.first());
    let cid = cur.map(|p| st(p, "id").to_string()).unwrap_or_default();
    let sys = cid == m::OFFLINE;
    let q = s.search.text.trim().to_lowercase();
    let songs: Vec<_> = m::playlist_tracks(s.d(), &cid).into_iter().filter(|x| q.is_empty() || st(x, "name").to_lowercase().contains(&q)).collect();
    let shelf = row().key("shelf").w_full().scroll_x().gap(10.0).py(2.0).children(lists.iter().map(|p| {
        let id = st(p, "id").to_string();
        let on = id == cid;
        let n = m::arr(p, "trackIds").len();
        let cover = s.pic(st(p, "imageAssetPath"), 60.0).or_else(|| m::playlist_tracks(s.d(), &id).iter().find_map(|x| s.pic(st(x, "thumbAssetPath"), 120.0)));
        let i2 = id.clone();
        press(row().key(format!("pl-{id}")).w(208.0).h(64.0).padding(8.0).gap(11.0).radius(17.0).center_y().fill(if on { t.accent.alpha(0.18) } else { t.item }).hover_fill(if on { t.accent.alpha(0.24) } else { t.item_hi }).border(1.0, if on { t.accent.alpha(0.6) } else { t.line })
            .child(art(t, cover, 48.0, 12.0, "list", t.accent)).child(col().min_w(0.0).gap(1.0).child(line(st(p, "name"), t.f(13.5, 650.0), t.text)).child(tx(format!("{n} song{}", if n == 1 { "" } else { "s" }), t.f(11.5, 500.0), t.muted))), st(p, "name"), move |s, _| { s.playlist = id.clone(); }).checked(on)
            .on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.list_menu(&i2, e.window_x, e.window_y))
    })).child(press(row().key("pl-new").h(64.0).px(18.0).gap(9.0).radius(17.0).center().fill(Color::TRANSPARENT).hover_fill(t.item).border(1.0, t.line).child(icon("plus", 15.0, t.ink)).child(tx("New playlist", t.f(13.0, 600.0), t.muted)), "New playlist", |s, _| s.new_playlist()));
    let c2 = cid.clone();
    let tools = row().w_full().flex_wrap().gap(9.0).center_y().child(el().grow(1.0).min_w(170.0).child(input(t, "search", &s.search, "Search songs", |s| Some(&mut s.search)).h(38.0).py((38.0 - 14.0 * t.fs * 1.36) / 2.0).radius(19.0)))
        .children((!sys).then(|| btn(t, "pl-pick", "music", "Choose songs", false, move |s, _| s.modal = Some(Modal::Songs(c2.clone()))))).child(btn(t, "add-songs", "plus", "Add files", false, |s, tx| s.choose_songs(tx))).child(btn(t, "yt-open", "download", "YouTube", true, |s, _| s.open_youtube()));
    let list = if songs.is_empty() { empty(t, "music", if !q.is_empty() { "No songs match." } else if sys && phone() { "No songs yet." } else if sys { "No songs yet. Drop some here." } else { "This playlist is empty." }) } else { col().w_full().gap(3.0).children(songs.iter().enumerate().map(|(i, x)| song_row(s, t, x, &cid, i, w))) };
    (if s.drop_hover { card(t).border(2.0, t.accent) } else { card(t) }).key("music-card").matched("c-1b").padding(22.0).gap(15.0)
        .child(row().w_full().justify_between().center_y().child(row().gap(10.0).center_y().child(icon("music", 17.0, t.ink)).child(tx("Focus audio", t.d(17.0, 600.0), t.text))).children(s.yt.job.is_some().then(|| press(row().key("dl-chip").h(28.0).px(12.0).gap(8.0).radius(14.0).center().fill(t.accent.alpha(0.16)).child(icon("download", 13.0, t.ink)).child(tx(match s.yt.stage { "download" => format!("{:.0}%", s.yt.pct), "process" => "Processing".into(), _ => "Getting ready".into() }, t.m(11.5), t.text)), "Show the download", |s, _| s.modal = Some(Modal::YouTube)))))
        .child(shelf).child(tools).child(list.key(format!("songs-{cid}")).transition(Transition::opacity().combined(slide(10.0))))
        .on_drop_files(|s: &mut S, p: &[PathBuf], tx: &mut Tx| { s.drop_hover = false; s.add_songs(p.to_vec(), tx) }).on_drop_hover(|s: &mut S, on: bool, _: &mut Tx| s.drop_hover = on)
}
fn song_row(s: &S, t: &T, x: &Value, pl: &str, i: usize, w: f32) -> El {
    let id = st(x, "id").to_string();
    let cur = s.play.id == id;
    let on = cur && s.play.playing;
    let (a, b, c, p) = (id.clone(), id.clone(), id.clone(), pl.to_string());
    let cover = el().size(46.0, 46.0).child(art(t, s.pic(st(x, "thumbAssetPath"), 120.0), 46.0, 12.0, "music", t.accent)).children(cur.then(|| row().key("eq").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(12.0).center().gap(3.0).fill(Color::BLACK.alpha(0.5)).children((0..3).map(|k| el().w(3.0).h(if on { 16.0 } else { 4.0 }).radius(1.5).fill(Color::WHITE).motion(Spring::new(0.3, 0.2)).looping_if(on && !t.calm, k))).transition(Transition::opacity())));
    let secs = x["durationSeconds"].as_f64().unwrap_or(0.0);
    mark(row().key(format!("song-{id}")), s, t, &id, 16.0).w_full().h(60.0).px(8.0).gap(13.0).radius(16.0).center_y().motion(SOFT).fill(if cur { t.accent.alpha(0.13) } else { Color::TRANSPARENT }).hover_fill(if cur { t.accent.alpha(0.18) } else { t.item }).cursor(rune::Cursor::Pointer).role("button").label(st(x, "name").to_string())
        .on_press(move |s: &mut S, tx: &mut Tx| { s.store.data["lockIn"]["audio"]["activePlaylistId"] = json!(p); s.play_song(&a, tx); }).on_secondary_press_local(move |s: &mut S, e: PointerEvent, _: &mut Tx| s.song_menu(&b, e.window_x, e.window_y))
        .child(tx(format!("{}", i + 1), t.m(11.0), t.faint).w(20.0).align(rune::Align::End)).child(cover).child(line(st(x, "name"), t.f(13.5, if cur { 680.0 } else { 580.0 }), if cur { t.ink } else { t.text }).grow(1.0))
        .children((!st(x, "videoAssetPath").is_empty() && w > 620.0).then(|| icon("video", 14.0, t.faint))).child(tx(m::clock(secs), t.m(11.5), t.muted))
        .child(ghost_btn(t, &format!("sm-{id}"), "more", "More", 30.0, t.faint, move |s, _| { let a = s.anchor(&format!("sm-{c}")); s.song_menu(&c, a[0] - 200.0, a[1] + a[3]) }).on_drawn_layout({ let k = format!("sm-{id}"); move |s: &mut S, r| { s.anchors.insert(k.clone(), r); } }))
        .transition(Transition::opacity().combined(slide(8.0))).enter_delay(0.02 * i.min(12) as f32)
}
pub trait LoopIf { fn looping_if(self, on: bool, k: usize) -> El; }
impl LoopIf for El { fn looping_if(self, on: bool, k: usize) -> El { if on { self.looping(rune::LoopSpec::scale(0.62 + 0.17 * k as f64, k as f64 * 0.13, 0.45, 1.0)) } else { self } } }

/// Tick the songs a playlist holds.
pub fn song_picker(s: &S, t: &T, pl: &str) -> El {
    let has = m::playlist(s.d(), pl).map(|p| m::arr(p, "trackIds").to_vec()).unwrap_or_default();
    let all = m::arr(m::audio(s.d()), "tracks");
    col().w_full().gap(12.0).child(tx("Choose songs", t.d(21.0, 600.0), t.text)).child(tx(format!("{} of {} in this playlist", has.len(), all.len()), t.f(12.5, 500.0), t.muted)).children(all.iter().map(|x| {
        let (id, p, on) = (st(x, "id").to_string(), pl.to_string(), has.contains(&x["id"]));
        press(row().key(format!("pk-{id}")).w_full().h(50.0).px(9.0).gap(12.0).radius(14.0).center_y().fill(if on { t.accent.alpha(0.14) } else { t.item }).hover_fill(t.item_hi).child(art(t, s.pic(st(x, "thumbAssetPath"), 120.0), 36.0, 10.0, "music", t.accent)).child(line(st(x, "name"), t.f(13.0, 600.0), t.text).grow(1.0)).children(on.then(|| icon("check", 16.0, t.ink).key("on").transition(Transition::draw().combined(Transition::scale(0.6))))), st(x, "name"), move |s, _| { m::in_playlist(&mut s.store.data, &p, &id, !on); s.save(); }).checked(on)
    }))
}
/// The download's bar. While there is no amount to show (finding it, processing it) a light runs along
/// it, so it never looks stuck.
fn dl_bar(t: &T, y: &crate::state::Yt, h: f32) -> El {
    let run = |c: Color| el().key("run").pin(Some(0.0), Some(0.0), None, Some(0.0)).w_frac(0.3).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, c.alpha(0.0)), (0.5, c), (1.0, c.alpha(0.0))])
        .looping(rune::LoopSpec::slide(1.3, [-1.0, 0.0], [3.4, 0.0])).transition(Transition::opacity());
    let fill = el().key("fill").h(h).radius(h / 2.0).w_frac((y.pct / 100.0) as f32).gradient(t.accent2, t.accent).clip_rounded(h / 2.0).motion(SOFT).children((y.stage == "process").then(|| run(t.bg.alpha(0.55))));
    el().w_full().h(h).radius(h / 2.0).fill(t.item_hi).clip_rounded(h / 2.0).child(fill).children((y.stage == "ready").then(|| run(t.accent)))
}
pub fn youtube(s: &S, t: &T) -> El {
    let y = &s.yt;
    let busy = y.job.is_some();
    let go = |s: &mut S, tx: &mut Tx| { let (u, v) = (s.yt.url.text.clone(), s.yt.video); s.yt_start(u, store::new_id("track"), Want { audio: true, video: v }, tx) };
    let mut c = col().w_full().gap(14.0).child(tx("From YouTube", t.d(22.0, 600.0), t.text)).child(input(t, "yt-url", &y.url, "https://www.youtube.com/watch?v=…", |s| Some(&mut s.yt.url)).autofocus().on_submit(go))
        .child(row().child(seg(t, "yt-want", &opts(&[("audio", "Song only"), ("video", "Song and video")]), if y.video { "video" } else { "audio" }, |s, v, _| s.yt.video = v == "video")));
    if busy {
        c = c.child(col().key("yt-busy").w_full().gap(8.0)
            .child(row().w_full().justify_between().child(tx(y.note.clone(), t.f(12.5, 550.0), t.text)).children((y.stage == "download").then(|| tx(format!("{:.0}%", y.pct), t.m(12.0), t.muted))))
            .child(dl_bar(t, y, 7.0))
            .child(row().h(16.0).child(tx(if y.size.is_empty() { " ".to_string() } else { y.size.clone() }, t.m(11.0), t.faint))).transition(Transition::opacity()));
    } else if !y.note.is_empty() { c = c.child(row().w_full().padding(12.0).gap(10.0).radius(13.0).fill(Color::srgb(if y.bad { BAD } else { OK }).alpha(0.12)).child(icon(if y.bad { "alert" } else { "done" }, 16.0, Color::srgb(if y.bad { BAD } else { OK }))).child(tx(y.note.clone(), t.f(12.5, 500.0), t.text).wrap().shrink())); }
    let foot = row().w_full().justify_between().center_y().child(row().gap(8.0).center_y().children((!phone()).then(|| tx(if y.version.is_empty() { "yt-dlp".into() } else { format!("yt-dlp {}", y.version) }, t.m(11.0), t.faint))).child(chip(t, "yt-up", "Check for update", false, |s, tx| {
        s.toast("Checking yt-dlp…", tx);
        job(|| { let c = youtube::check_update(); if c["ok"] != json!(true) { return Err(st(&c, "error").to_string()); } if c["outdated"] != json!(true) { return Ok((st(&c, "version").to_string(), false)); } youtube::update().map(|v| (st(&v, "version").to_string(), v["changed"] == json!(true))) },
            |s, r, tx| match r { Ok((v, ch)) => { s.toast(if ch { format!("yt-dlp updated to {v}") } else { "yt-dlp is up to date".into() }, tx); s.yt.version = v; } Err(e) => s.oops(e, tx) });
    })));
    c.child(foot.child(if busy { btn(t, "yt-stop", "x", "Cancel", false, |s, _| if let Some(j) = s.yt.job.clone() { std::thread::spawn(move || youtube::cancel(&j)); }) } else { btn(t, "yt-go", "download", "Download", true, go) }))
}
