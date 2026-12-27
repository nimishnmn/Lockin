//! Settings: seven tiles, each opening its own window. And the About page.

use super::{kit::*, menus::{Item, item}, sheets::{Modal, stepper}};
use crate::{model::{self as m, s as st}, state::{S, documents, job}, store, svc::{backup, files}, theme::{self, BAD, NEUTRAL, OK, T, THEMES}, beats, viz};
use rune::{Color, El, FileDialogOptions, SurfaceFit, TextEdit, Tx, col, el, row};
use rune_kit::{ColorPicker, Hsv, Kit};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const TILES: [(&str, &str); 7] = [("palette", "Appearance"), ("music", "Audio Player"), ("alert", "Alert"), ("bell", "Timer Bell"), ("shield", "Lock-in Mode Enforcement"), ("eye", "Tracker"), ("folder", "Offline Data")];
/// Blocking isn't on phones yet, so neither are its settings.
pub fn here(i: usize) -> bool { !phone() || !matches!(i, 2 | 4) }
/// The tiles, for the corner view.
pub fn tiles() -> &'static [(&'static str, &'static str)] { &TILES }
fn field<'a>(s: &'a S, k: &str) -> &'a TextEdit { static E: std::sync::OnceLock<TextEdit> = std::sync::OnceLock::new(); s.fields.get(k).unwrap_or_else(|| E.get_or_init(|| TextEdit::new(""))) }
fn hsv(h: &str) -> Hsv { Hsv::from_hex(h).unwrap_or_else(|| Hsv::from_hex("#42d392").unwrap()) }

impl S {
    pub fn open_settings(&mut self, i: usize) {
        let b = self.block_cfg();
        let v = [("msg", st(&self.store.data["settings"], "alertMessage").to_string()), ("stop", st(&self.store.data["settings"], "alertStopButtonLabel").into()), ("bt", st(&b, "title").into()), ("bx", st(&b, "text").into())];
        for (k, x) in v { self.fields.insert(k, TextEdit::new(x)); }
        if self.set_mode_tab.is_empty() { self.set_mode_tab = self.mode().into(); }
        if i == 1 { self.hold_end(0); }
        if i == 6 { let d = self.backup_dir(); job(move || backup::list(&d), |s, l, _| s.backups = l); }
        if i == 5 { self.login_item = rune::login_item::status_with(&crate::shell::login()).is_enabled(); }
        self.modal = Some(Modal::Settings(i));
    }
    /// Copy what was typed in a settings window into the saved settings.
    pub fn sync_fields(&mut self) {
        if !matches!(self.modal, Some(Modal::Settings(_))) { return; }
        let get = |s: &S, k: &str, n: usize| s.fields.get(k).map(|e| e.text.chars().take(n).collect::<String>());
        for (k, key, n) in [("msg", "alertMessage", 240), ("stop", "alertStopButtonLabel", 48)] { if let Some(v) = get(self, k, n) { if self.set(key) != &json!(v) { self.store.data["settings"][key] = json!(v); self.save(); } } }
        let b = self.block_cfg();
        for (k, key) in [("bt", "title"), ("bx", "text")] { if let Some(v) = get(self, k, 160) { if b[key] != json!(v) { self.set_in("block", key, json!(v)); } } }
    }
    pub fn shut_modal(&mut self) { self.sync_fields(); self.modal = None; }
    /// A look setting for the profile being edited.
    fn lk(&mut self, k: &str, v: Value) { let md = self.set_mode_tab.clone(); self.set_look(&md, k, v); if md == self.mode() { self.feed_viz(); } }
    /// Put on a theme. An empty colour keeps the one in use.
    fn wear(&mut self, id: &str, a: &str, b: &str) { self.lk("theme", json!(id)); if !a.is_empty() { self.lk_color("primaryColor", a.into()); } if !b.is_empty() { self.lk("secondaryColor", json!(b)); } }
    fn lk_color(&mut self, k: &str, h: String) { self.lk(k, json!(h)); if k == "primaryColor" { self.lk("accent", json!(h)); } }
    pub fn set_wallpaper(&mut self, src: PathBuf, tx: &mut Tx) {
        let md = self.set_mode_tab.clone();
        let md = if md.is_empty() { self.mode().to_string() } else { md };
        let ext = files::ext_of(&src);
        let video = files::VIDEO_EXTS.contains(&ext.as_str());
        if !video && !files::IMAGE_EXTS.contains(&ext.as_str()) { return self.oops("Choose a picture or a video.", tx); }
        let assets = self.store.assets_dir();
        let rel = format!("assets/wallpaper-{md}.{}", if video { ext.as_str() } else { "png" });
        let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.toast("Setting the wallpaper…", tx);
        let (m2, r2) = (md.clone(), rel.clone());
        if self.mode() == md { if let Some(w) = self.wall.take() { if let Some(p) = w.player { p.pause(); } } }
        job(move || {
            // Prepared beside the old one, so a file that can't be read never costs you the old wallpaper.
            let tmp = assets.join(format!("incoming.{}", files::ext_of(Path::new(&r2))));
            if video { files::copy_file(&src, &tmp)? } else { files::wallpaper_image(&src, &tmp)? }
            files::remove_wallpapers(&assets, &m2);
            std::fs::rename(&tmp, assets.join(Path::new(&r2).file_name().unwrap())).map_err(|e| e.to_string())
        }, move |s, r, tx| {
            match r { Ok(()) => { s.set_look(&md, "wallpaperAssetPath", json!(rel)); s.set_look(&md, "wallpaperImageName", json!(name)); s.restamp(&rel); s.toast("Wallpaper set", tx); } Err(e) => s.oops(e, tx) }
            s.sync_wall();
        });
    }
    fn preset_out(&mut self, tx: &mut Tx) {
        let md = self.set_mode_tab.clone();
        let mut a = self.look(&md).clone();
        let wall = Some(st(&a, "wallpaperAssetPath")).filter(|p| !p.is_empty()).and_then(|p| self.store.resolve(p));
        for (k, v) in [("base", st(self.look(&md), "theme")), ("theme", "custom"), ("wallpaperImageDataUrl", ""), ("wallpaperAssetPath", "")] { a[k] = json!(v); }
        let p = json!({"app": "lockin", "type": "appearance-preset", "version": 1, "createdAt": store::now_iso(), "appearance": a, "vizSettings": self.viz()});
        let o = FileDialogOptions { title: "Export theme preset".into(), file_name: Some(format!("lockin-{md}-theme-{}.zip", chrono::Local::now().format("%Y-%m-%d-%H%M%S"))), ..Default::default() }.filter("Zip preset", &["zip"]);
        crate::pick::save(tx, o, move |out| files::write_preset(out, &md, &p, wall.as_deref()), |s, r, tx| match r { Ok(()) => s.toast("Theme exported", tx), Err(e) => s.oops(e, tx) });
    }
    fn preset_in(&mut self, tx: &mut Tx) {
        let md = self.set_mode_tab.clone();
        self.pick_file(tx, "Import a theme preset", "Zip preset", &["zip"], move |s, p, _| {
            let (assets, md, m2) = (s.store.assets_dir(), md.clone(), md.clone());
            job(move || files::read_preset(&p, &assets, &m2), move |s, r, tx| match r {
                Ok((c, rel, name)) if st(&c, "type") == "appearance-preset" && c["appearance"].is_object() => {
                    if let Some(o) = c["appearance"].as_object() { for (k, v) in o { if ["wallpaperBlur", "widgetBlur", "widgetTransparency", "primaryColor", "secondaryColor", "motionBlur", "motionBlurEnabled", "accent", "themeTint", "corners"].contains(&k.as_str()) { s.set_look(&md, k, v.clone()); } } }
                    s.set_look(&md, "theme", json!(theme::preset(st(&c["appearance"], "base")).id)); s.set_look(&md, "wallpaperAssetPath", json!(rel)); s.set_look(&md, "wallpaperImageName", json!(name));
                    if !rel.is_empty() { s.restamp(&rel); }
                    if let Some(v) = c["vizSettings"].as_object().filter(|v| !v.is_empty()) { let mut cur = s.viz(); for (k, x) in v { cur[k] = x.clone(); } s.set_pref("viz", cur); }
                    s.wall = None; s.sync_wall(); s.toast("Theme imported", tx);
                }
                Ok(_) => s.oops("That zip isn't a Lockin theme.", tx), Err(e) => s.oops(e, tx),
            });
        });
    }
    /// A sound (or picture) of the user's, kept in the data folder at `assets/<stem>.<ext>`.
    fn keep_file(&mut self, tx: &mut Tx, title: &'static str, exts: &'static [&'static str], stem: &'static str, f: fn(&mut S, &str, String)) {
        self.pick_file(tx, title, "Files", exts, move |s, src, _| {
            let rel = format!("assets/{stem}.{}", files::ext_of(&src));
            let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let Some(dst) = s.store.resolve(&rel) else { return };
            job(move || files::copy_file(&src, &dst), move |s, r, tx| match r { Ok(()) => { s.restamp(&rel); f(s, &rel, name); s.save(); } Err(e) => s.oops(e, tx) });
        });
    }
    fn backup_now(&mut self, full: bool, tx: &mut Tx) {
        let mut d = store::storage_snapshot(self.d());
        if !full {
            // Data only: nothing in it may point at a file that isn't in the zip.
            for g in d["goals"].as_array_mut().into_iter().flatten() { g["imageAssetPath"] = json!(""); }
            let a = &mut d["lockIn"]["audio"];
            for p in a["playlists"].as_array_mut().into_iter().flatten() { p["imageAssetPath"] = json!(""); p["trackIds"] = json!([]); }
            (a["tracks"], a["activeTrackId"], a["activePlaylistId"], a["currentTimeSeconds"]) = (json!([]), json!(""), json!(m::OFFLINE), json!(0));
            for k in ["fileName", "assetPath", "fileUrl"] { d["lockIn"]["bell"][k] = json!(""); }
            for md in ["normal", "lockin"] { for k in ["wallpaperImageName", "wallpaperAssetPath"] { d["settings"]["appearanceModes"][md][k] = json!(""); } }
        }
        let kind = if full { "full" } else { "data" };
        let assets = full.then(|| self.store.assets_dir());
        let o = FileDialogOptions { title: "Save a backup".into(), file_name: Some(format!("lockin-{kind}-backup-{}.zip", chrono::Local::now().format("%Y-%m-%d-%H%M"))), ..Default::default() }.filter("Zip", &["zip"]);
        crate::pick::save(tx, o, move |out| { crate::state::post(|s, tx| s.toast("Writing the backup…", tx)); files::write_backup(out, kind, &d, assets.as_deref()) }, |s, r, tx| match r { Ok(()) => s.toast("Backup saved", tx), Err(e) => s.oops(e, tx) });
    }
    fn restore(&mut self, zip: PathBuf) {
        self.modal = Some(Modal::confirm("Restore this backup?", "Everything in Lockin now is replaced by what's in the backup. The older Lockin's own data isn't touched.", "Restore", move |s, tx| {
            let (zip, assets) = (zip.clone(), s.store.assets_dir());
            s.toast("Restoring…", tx);
            job(move || files::read_backup(&zip, &assets), |s, r, tx| match r { Ok(d) => { s.adopt(d); s.toast("Backup restored", tx); } Err(e) => s.oops(e, tx) });
        }));
    }
    fn move_data(&mut self, tx: &mut Tx) {
        tx.open_folder(FileDialogOptions { title: "Choose Lockin's data folder".into(), ..Default::default() }, |s: &mut S, r, tx| {
            let Ok(Some(dir)) = r else { return };
            if dir == s.store.storage_dir { return; }
            let old = s.store.storage_dir.clone();
            if dir.join(store::DATA_FILE).exists() {
                // It already holds Lockin data: ask, never overwrite it.
                s.modal = Some(Modal::confirm("Use the data in that folder?", "It already has Lockin data, so Lockin will open that instead. Don't pick a folder an older Lockin still uses: the two would overwrite each other.", "Open it", move |s, tx| {
                    s.flush_wait();
                    let v = std::fs::read(dir.join(store::DATA_FILE)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
                    match v { Some(v) => { s.store.storage_dir = dir.clone(); s.store.config["storageDirectory"] = json!(dir); s.adopt(v); s.toast("Data folder changed", tx); } None => s.oops("That folder's data can't be read.", tx) }
                }));
                return;
            }
            let rels = files::referenced_assets(s.d());
            s.toast("Copying your files…", tx);
            job(move || { files::migrate_assets(&old, &dir, &rels); dir }, |s, dir, tx| { s.store.storage_dir = dir.clone(); s.store.config["storageDirectory"] = json!(dir); s.save(); s.wall = None; s.sync_wall(); s.toast("Data folder moved. The old copy is still there.", tx); });
        });
    }
}

pub fn view(s: &S, t: &T, w: f32) -> El {
    let n = if w > 1080.0 { 3 } else if w > 700.0 || phone() { 2 } else { 1 };
    let tiles: Vec<El> = TILES.iter().enumerate().filter(|(i, _)| here(*i)).map(|(i, (ic, name))| rise(press(mark(card(t), s, t, &i.to_string(), 24.0 * t.round).key(format!("tile-{i}")).grow(1.0).flex_basis(0.0).min_w(0.0).h(if phone() { 100.0 } else { 124.0 }).padding(if phone() { 16.0 } else { 20.0 }).justify_between().hover_scale(1.015).hover_border(t.accent.alpha(0.5))
        .child(row().w_full().justify_between().child(row().size(42.0, 42.0).radius(13.0).center().fill(t.accent.alpha(0.16)).border(1.0, t.accent.alpha(0.24)).child(icon(ic, 20.0, t.ink))).child(icon("right", 16.0, t.faint)))
        .child(line(*name, t.d(16.5, 600.0), t.text)), name, move |s, _| s.open_settings(i)), i + 1, t)).collect();
    let mut grid = still(col()).w_full().gap(16.0);
    let mut it = tiles.into_iter().peekable();
    while it.peek().is_some() { let mut r = still(row()).w_full().gap(16.0); for _ in 0..n { r = r.child(it.next().unwrap_or_else(|| el().grow(1.0).flex_basis(0.0).min_w(0.0).padding(20.0))); } grid = grid.child(r); }
    scroller("set-scroll").h_full().child(still(col()).w_full().max_w(1180.0).self_center().px(gutter()).pt(gutter()).pb(below()).gap(20.0).child(rise(row().w_full().justify_between().center_y().child(heading(t, "Settings", "")).children(phone().then(|| btn(t, "to-about", "info", "About", false, |s, _| s.go(6)))), 0, t)).child(grid))
}

// ───────── the windows ─────────
fn sec(t: &T, title: &str) -> El { let c = col().w_full().gap(13.0); if title.is_empty() { c } else { c.pt(6.0).child(cap(t, title)) } }
fn rule(t: &T) -> El { el().w_full().h(1.0).fill(t.line) }
fn lab(t: &T, title: &str, e: El) -> El { row().w_full().gap(12.0).justify_between().center_y().child(tx(title, t.f(13.5, 600.0), t.text)).child(e) }

pub fn window(s: &S, t: &T, i: usize) -> (El, f32) {
    let head = row().w_full().gap(13.0).center_y().pr(36.0).child(row().size(40.0, 40.0).radius(13.0).center().fill(t.accent.alpha(0.16)).child(icon(TILES[i].0, 19.0, t.ink))).child(line(TILES[i].1, t.d(20.0, 600.0), t.text).grow(1.0));
    let (body, w) = match i { 0 => (appearance(s, t), 640.0), 1 => (player(s, t), 640.0), 2 => (alert(s, t), 480.0), 3 => (bell(s, t), 480.0), 4 => (block(s, t), 540.0), 5 => (tracker(s, t), 480.0), _ => (data(s, t), 600.0) };
    (col().w_full().gap(18.0).child(head).child(body), w)
}
/// A colour well that unfolds into a picker.
fn colour(s: &S, t: &T, k: &'static str, name: &str, cur: String, set: impl Fn(&mut S, String) + Clone + 'static) -> El {
    let kit = Kit::from_palette(rune_kit::PaletteSeed { bg: t.bg2, fg: t.text, accent: t.accent });
    let open = s.picking == k;
    let c2 = cur.to_lowercase();
    let well = row().key(format!("pc-{k}")).h(34.0).px(6.0).pr(13.0).gap(9.0).radius(17.0).center().fill(t.item).hover_fill(t.item_hi).border(1.0, t.line)
        .child(el().size(22.0, 22.0).radius(11.0).fill(crate::theme::hex(&cur).unwrap_or(t.accent)).border(1.0, Color::WHITE.alpha(0.3))).child(tx(cur.clone(), t.m(12.0), t.text));
    let wheel = open.then(|| row().w_full().justify_center().py(6.0).child(ColorPicker::new(s.hsv.filter(|h| h.hex().eq_ignore_ascii_case(&cur)).unwrap_or_else(|| hsv(&cur))).size(300.0, 140.0)
        .swatches(["#ff2600", "#fb923c", "#fbbf24", "#42d392", "#22d3ee", "#60a5fa", "#a78bfa", "#f472b6", "#f5f5f7"].map(hsv)).hex_field(&s.hex, |s: &mut S| &mut s.hex).on_change(move |s: &mut S, h, _| { s.hsv = Some(h); set(s, h.hex()); }).build(&kit)));
    col().w_full().gap(8.0).child(lab(t, name, press(well, name, move |s, _| { s.picking = if s.picking == k { "" } else { k }; s.hex = TextEdit::new(c2.clone()); }))).child(el().w_full().animated_height_auto(open, SOFT).children(wheel))
}
fn appearance(s: &S, t: &T) -> El {
    let md = s.set_mode_tab.clone();
    let a = s.look(&md);
    let g = s.pref("glass");
    let num = |k: &str, d: f64| a[k].as_f64().unwrap_or(d);
    let pick = |k: &'static str, name: &str, d: &str| { let cur = Some(st(a, k)).filter(|x| !x.is_empty()).unwrap_or(d).to_string(); colour(s, t, k, name, cur, move |s, h| s.lk_color(k, h)) };
    let cur = st(a, "theme").to_string();
    let grid = |light: bool| {
        let mut all: Vec<El> = THEMES.iter().filter(|x| x.light == light).map(|x| swatch(t, &format!("th-{}", x.id), x.name, x, if x.a.is_empty() { t.accent } else { theme::hex(x.a).unwrap_or(t.accent) }, theme::hex(x.b).unwrap_or(t.accent2), cur == x.id, move |s| s.wear(x.id, x.a, x.b))).collect();
        rows_of(&mut all, if phone() { 4 } else { 5 })
    };
    let mine: Vec<Value> = s.pref("myThemes").as_array().cloned().unwrap_or_default();
    let mut own: Vec<El> = mine.iter().enumerate().map(|(i, v)| {
        let (v2, x) = (v.clone(), theme::preset(st(v, "theme")));
        let on = ["theme", "primaryColor", "secondaryColor"].iter().all(|k| st(a, k) == st(v, k)) && a["themeTint"].as_f64().unwrap_or(100.0) == v["themeTint"].as_f64().unwrap_or(100.0);
        swatch(t, &format!("my-{i}"), &format!("Mine {}", i + 1), x, theme::hex(st(v, "primaryColor")).unwrap_or(t.accent), theme::hex(st(v, "secondaryColor")).unwrap_or(t.accent2), on, move |s| { s.wear(st(&v2, "theme"), st(&v2, "primaryColor"), st(&v2, "secondaryColor")); s.lk("themeTint", v2["themeTint"].clone()); })
            .child(el().pin(Some(5.0), Some(5.0), None, None).child(ghost_btn(t, &format!("my-x-{i}"), "x", "Forget this theme", 20.0, Color::WHITE.alpha(0.8), move |s, _| { let mut l = s.pref("myThemes").as_array().cloned().unwrap_or_default(); if i < l.len() { l.remove(i); } s.set_pref("myThemes", json!(l)); })))
    }).collect();
    let has = !st(a, "wallpaperAssetPath").is_empty();
    let vid = files::VIDEO_EXTS.contains(&files::ext_of(Path::new(st(a, "wallpaperAssetPath"))).as_str());
    let thumb = el().w(124.0).h(70.0).radius(13.0).clip_rounded(13.0).fill(t.item_hi);
    let live = s.wall.as_ref().filter(|_| md == s.mode() && has);
    let thumb = match (live.and_then(|w| w.player.as_ref()), (has && !vid).then(|| s.pic(st(a, "wallpaperAssetPath"), 2200.0)).flatten()) { (Some(p), _) => thumb.video(p, SurfaceFit::Fill), (_, Some(p)) => thumb.pixels_fit(&p, SurfaceFit::Fill), _ => thumb.child(row().w_full().h_full().center().child(icon(if vid { "video" } else { "image" }, 22.0, t.faint))) };
    let mut btns = row().gap(8.0).child(btn(t, "wall-pick", "upload", if has { "Replace" } else { "Choose" }, false, |s, tx| s.pick_file(tx, "Choose a picture or a video", "Pictures and videos", &["png", "jpg", "jpeg", "heic", "webp", "gif", "tiff", "bmp", "mp4", "mov", "m4v", "webm"], |s, p, tx| s.set_wallpaper(p, tx))));
    if has { btns = btns.child(btn(t, "wall-rm", "x", "Remove", false, |s, _| { let md = s.set_mode_tab.clone(); s.set_look(&md, "wallpaperAssetPath", json!("")); s.set_look(&md, "wallpaperImageName", json!("")); if md == s.mode() { s.wall = None; } files::remove_wallpapers(&s.store.assets_dir(), &md); s.sync_wall(); })); }
    let wall = row().key("wall-drop").w_full().padding(12.0).gap(15.0).radius(18.0).center_y().fill(if s.drop_hover { t.accent.alpha(0.16) } else { t.item }).border(1.0, if s.drop_hover { t.accent } else { t.line }).child(thumb).child(col().grow(1.0).min_w(0.0).gap(8.0).child(line(if has { st(a, "wallpaperImageName") } else { "Drop a picture or video here" }, t.f(13.0, 600.0), t.text)).child(btns))
        .on_drop_files(|s: &mut S, p: &[PathBuf], tx: &mut Tx| { s.drop_hover = false; if let Some(p) = p.first() { s.set_wallpaper(p.clone(), tx) } }).on_drop_hover(|s: &mut S, on: bool, _: &mut Tx| s.drop_hover = on);
    let mut wp = sec(t, "").child(wall).children(has.then(|| field_slider(t, "wblur", "Blur", format!("{:.0} px", num("wallpaperBlur", 0.0)), num("wallpaperBlur", 0.0), 0.0, 60.0, 1.0, |s, v, _, _| s.lk("wallpaperBlur", json!(v)))));
    if vid {
        let ws = s.pref("wallSound");
        let on = ws["on"] == json!(true);
        wp = wp.child(toggle_row(t, "ws", "Wallpaper sound", on, move |s, _| { s.set_in("wallSound", "on", json!(!on)); s.wall_state(); }));
        if on { let (v, z) = (ws["volume"].as_f64().unwrap_or(0.5), ws["viz"] == json!(true)); wp = wp.child(field_slider(t, "wsv", "Volume", format!("{:.0}%", v * 100.0), v, 0.0, 1.0, 0.01, |s, v, _, _| { s.set_in("wallSound", "volume", json!(v)); s.wall_state(); })).child(toggle_row(t, "wsz", "Visualiser follows it", z, move |s, _| { s.set_in("wallSound", "viz", json!(!z)); s.feed_viz(); })); }
    }
    let on = g["on"].as_bool().unwrap_or(true);
    let edge = g["edge"] == json!(true);
    let mb = a["motionBlurEnabled"] == json!(true);
    let mut gl = sec(t, "Glass").child(lab(t, "Material", seg(t, "mat", &opts(&[("solid", "Solid"), ("glass", "Glass")]), if on { "glass" } else { "solid" }, |s, v, _| s.set_in("glass", "on", json!(v == "glass")))));
    if on { gl = gl.child(lab(t, "Tint", seg(t, "tint", &opts(&[("smoke", "Smoke"), ("frost", "Frost"), ("accent", "Accent")]), g["tint"].as_str().unwrap_or("smoke"), |s, v, _| s.set_in("glass", "tint", json!(v))))); }
    let pct = |v: f64| format!("{:.0}%", v * 100.0);
    gl = gl.child(field_slider(t, "wtr", "Transparency", pct(num("widgetTransparency", 0.12)), num("widgetTransparency", 0.12), 0.0, 0.98, 0.01, |s, v, _, _| s.lk("widgetTransparency", json!(v)))).child(field_slider(t, "wbl", "Background blur", format!("{:.0} px", num("widgetBlur", 22.0)), num("widgetBlur", 22.0), 0.0, 60.0, 1.0, |s, v, _, _| s.lk("widgetBlur", json!(v))))
        .child(toggle_row(t, "edge", "Accent edge light", edge, move |s, _| s.set_in("glass", "edge", json!(!edge))));
    let co = num("corners", 100.0);
    let shape = sec(t, "Shape").child(field_slider(t, "rnd", "Corner roundness", format!("{co:.0}%"), co, 0.0, 150.0, 5.0, |s, v, _, _| s.lk("corners", json!(v))));
    let (bp, bs) = (s.pref_on("blurPages", true), s.pref_on("blurScroll", true));
    let mut mo = sec(t, "").child(toggle_row(t, "mb", "Motion blur", mb, move |s, _| s.lk("motionBlurEnabled", json!(!mb))));
    if mb { mo = mo.child(field_slider(t, "mbv", "Amount", format!("{:.0}%", num("motionBlur", 50.0)), num("motionBlur", 50.0), 0.0, 100.0, 1.0, |s, v, _, _| s.lk("motionBlur", json!(v))))
        .child(toggle_row(t, "mbp", "When changing pages", bp, move |s, _| s.set_pref("blurPages", json!(!bp)))).child(toggle_row(t, "mbs", "When scrolling", bs, move |s, _| s.set_pref("blurScroll", json!(!bs)))); }
    let (sc, tb, wa, wb, fs) = (s.pref_num("scale", 100.0), s.pref_num("topbar", 100.0), s.pref_num("winAlpha", 100.0), s.pref_on("winBlur", true), s.set("fontScale").as_f64().unwrap_or(1.0));
    let size = sec(t, "").child(lab(t, &if phone() { "Interface size".into() } else { crate::keys::written("Interface size  ⌘+  ⌘−  ⌘0") }, stepper(t, "gui", format!("{sc:.0}%"), |s, by| s.zoom(by)))).child(field_slider(t, "fs", "Text size", pct(fs), fs, 0.8, 1.35, 0.05, |s, v, _, _| { s.store.data["settings"]["fontScale"] = json!((v * 100.0).round() / 100.0); s.save(); }))
        .children((!phone()).then(|| field_slider(t, "tb", "Top bar size", format!("{tb:.0}%"), tb, 80.0, 130.0, 5.0, |s, v, _, _| s.set_pref("topbar", json!(v))))).children((!phone()).then(|| field_slider(t, "wa", "Window opacity", format!("{wa:.0}%"), wa, 0.0, 100.0, 1.0, |s, v, _, tx| { s.set_pref("winAlpha", json!(v)); s.window_glass(tx); })))
        .children((wa < 99.5).then(|| toggle_row(t, "wb", "Blur the desktop behind", wb, move |s, tx| { s.set_pref("winBlur", json!(!wb)); s.window_glass(tx); })));
    let tint = num("themeTint", 100.0);
    let tab = s.look_tab;
    let page = match tab {
        "wall" => col().child(wp),
        "panels" => col().gap(17.0).child(gl).child(rule(t)).child(shape),
        "motion" => col().child(mo),
        "size" => col().child(size),
        _ => {
            let n = own.len();
            let save = (n < 10).then(|| btn(t, "my-add", "plus", "Save these colours", false, |s, tx| { let a = s.look(&s.set_mode_tab).clone(); let mut l = s.pref("myThemes").as_array().cloned().unwrap_or_default(); l.push(json!({"theme": st(&a, "theme"), "primaryColor": st(&a, "primaryColor"), "secondaryColor": st(&a, "secondaryColor"), "themeTint": a["themeTint"].as_f64().unwrap_or(100.0)})); s.set_pref("myThemes", json!(l)); s.toast("Saved to your themes", tx); }));
            let yours = sec(t, "Yours").children((n > 0).then(|| rows_of(&mut own, if phone() { 4 } else { 5 }))).child(row().children(save));
            col().gap(17.0).child(sec(t, "Dark").child(grid(false))).child(sec(t, "Light").child(grid(true))).child(rule(t))
                .child(sec(t, "Adjust").child(pick("primaryColor", "Main colour", "#42d392")).child(pick("secondaryColor", "Second colour", "#5bc0eb")).child(field_slider(t, "tht", "Theme strength", format!("{tint:.0}%"), tint, 0.0, 200.0, 5.0, |s, v, _, _| s.lk("themeTint", json!(v)))))
                .child(rule(t)).child(yours).child(rule(t))
                .child(row().w_full().gap(9.0).center_y().child(row().gap(9.0).child(btn(t, "pin", "download", "Import", false, |s, tx| s.preset_in(tx))).child(btn(t, "pout", "upload", "Export", false, |s, tx| s.preset_out(tx)))))
        }
    };
    col().w_full().gap(17.0).child(row().w_full().justify_center().child(seg(t, "prof", &opts(&[("normal", "Normal"), ("lockin", "Lock-in")]), &md, |s, v, _| { s.set_mode_tab = v.into(); s.picking = ""; })))
        .child(row().w_full().justify_center().child(seg(t, "lt", &opts(&LOOK_TABS), tab, |s, v, _| { s.look_tab = LOOK_TABS.iter().find(|x| x.0 == v).map_or("theme", |x| x.0); s.picking = ""; }))).child(page.key(format!("lp-{tab}")).w_full())
}
const LOOK_TABS: [(&str, &str); 5] = [("theme", "Theme"), ("wall", "Wallpaper"), ("panels", "Panels"), ("motion", "Motion"), ("size", "Size")];
fn rows_of(all: &mut Vec<El>, n: usize) -> El {
    let mut it = all.drain(..).peekable();
    let mut c = col().w_full().gap(10.0);
    while it.peek().is_some() { let mut r = row().w_full().gap(10.0); for _ in 0..n { r = r.child(it.next().unwrap_or_else(el).grow(1.0).flex_basis(0.0).min_w(0.0)); } c = c.child(r); }
    c
}
/// A small picture of a theme: its backdrop, a panel, a line of text and the two accents.
fn swatch(t: &T, key: &str, name: &str, x: &theme::Theme, a: Color, b: Color, on: bool, f: impl Fn(&mut S) + 'static) -> El {
    let (bg, bg2, ink) = (Color::srgb(x.bg), Color::srgb(x.bg2), Color::srgb(x.text));
    let face = el().w_full().h(58.0).radius(13.0).linear_gradient(2.4, [(0.0, bg.mix(a, 0.10)), (1.0, bg)]).border(if on { 2.0 } else { 1.0 }, if on { t.accent } else { t.line })
        .child(col().pin(Some(11.0), None, Some(0.0), Some(11.0)).w_frac(0.62).radius(8.0).fill(bg2.mix(ink, 0.05)).padding(9.0).gap(6.0).child(el().w_frac(0.8).max_w(34.0).h(4.0).radius(2.0).fill(ink.alpha(0.9))).child(el().w_frac(0.5).max_w(22.0).h(4.0).radius(2.0).fill(ink.alpha(0.4))))
        .child(col().pin(None, Some(11.0), Some(10.0), None).gap(4.0).child(el().size(13.0, 13.0).radius(6.5).fill(a)).child(el().size(13.0, 13.0).radius(6.5).fill(b)));
    press(col().key(key.to_string()).gap(6.0).items_center().child(face).child(line(name, t.f(11.5, 600.0), if on { t.text } else { t.muted })), name, move |s, _| f(s)).checked(on)
}
impl S {
    pub fn zoom(&mut self, by: i64) { let v = if by == 0 { 100.0 } else { (self.pref_num("scale", 100.0) + by as f64 * 5.0).clamp(60.0, 160.0) }; self.set_pref("scale", json!(v)); }
    fn viz_set(&mut self, k: &str, v: Value) { self.set_in("viz", k, v); self.feed_viz(); }
    pub fn viz_ps(&mut self, k: &str, v: Value) { let o = self.viz(); let id = st(&o, "style").to_string(); let mut p = o["ps"].clone(); if !p[&id].is_object() { p[&id] = json!({}); } p[&id][k] = v; self.viz_set("ps", p); }
}
/// What decides when the bars jump. Classic is the visualiser as it always was; an engine takes its place.
fn engine(o: &Value, t: &T) -> El {
    let cur = beats::ENGINES.iter().find(|e| e.0 == st(o, "engine")).unwrap_or(&beats::ENGINES[0]);
    let mut c = sec(t, "Beat engine").child(row().w_full().flex_wrap().gap(8.0).children(beats::ENGINES.iter().map(|e| { let id = e.0; chip(t, &format!("ve-{id}"), e.1, id == cur.0, move |s, _| s.viz_set("engine", json!(id))) })));
    if cur.0 != "off" {
        for (k, n, lo, hi, step, u) in viz::ENGINE { if k == "sens" && cur.0 == "pulse" { continue; } let v = o[k].as_f64().unwrap_or(lo); c = c.child(field_slider(t, &format!("vb-{k}"), n, format!("{v:.0}{u}"), v, lo, hi, step, move |s, v, _, _| s.viz_set(k, json!(v)))); }
    }
    c
}
/// Gradients to start from. Names and colours from uiGradients (MIT) and a few neon pairs.
const BLENDS: [(&str, &str, &str); 30] = [
    ("Vice City", "#3494e6", "#ec6ead"), ("Neon Life", "#b3ffab", "#12fff7"), ("Timber", "#fc00ff", "#00dbde"), ("Cosmic Fusion", "#ff00cc", "#333399"),
    ("Ibiza Sunset", "#ee0979", "#ff6a00"), ("Bloody Mary", "#ff512f", "#dd2476"), ("Miaka", "#fc354c", "#0abfbc"), ("Azure Pop", "#ef32d9", "#89fffd"),
    ("Sweet Morning", "#ff5f6d", "#ffc371"), ("Back to Earth", "#00c9ff", "#92fe9d"), ("Electric Violet", "#4776e6", "#8e54e9"), ("Kyoto", "#c21500", "#ffc500"),
    ("Shore", "#70e1f5", "#ffd194"), ("Rose Water", "#e55d87", "#5fc3e4"), ("Endless River", "#43cea2", "#185a9d"), ("Ali", "#ff4b1f", "#1fddff"),
    ("Sherbert", "#f79d00", "#64f38c"), ("Mojito", "#1d976c", "#93f9b9"), ("Purple Love", "#cc2b5e", "#753a88"), ("Tonight", "#4568dc", "#b06ab3"),
    ("Night Drive", "#ff2a6d", "#05d9e8"), ("Synthwave", "#ff007c", "#ff9f1c"), ("Ultraviolet", "#8a2be2", "#00ffff"), ("Laser", "#3a0ca3", "#f72585"),
    ("Ember", "#ff3d00", "#ffd54a"), ("Ice", "#e0f7ff", "#4fa8ff"), ("Gold", "#ffb300", "#fff1b8"), ("Silver", "#8e9eab", "#f5f7fa"), ("Lagoon", "#5433ff", "#20bdff"), ("Candy", "#d3959b", "#bfe6ba"),
];
/// The custom gradient: its two ends, the picker for the one in hand, and gradients to start from.
fn blend(s: &S, t: &T, o: &Value) -> El {
    let two = |k: &str, d: Color| Some(st(o, k)).filter(|x| !x.is_empty()).map(str::to_lowercase).unwrap_or_else(|| Hsv::from_color(d).hex());
    let ends = [two("c0", t.accent), two("c1", t.accent2)];
    let k = if s.picking == "c1" { 1 } else { 0 };
    let col_of = |h: &str| theme::hex(h).unwrap_or(t.accent);
    let bar = |a: &str, b: &str| el().linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, col_of(a)), (1.0, col_of(b))]);
    let stop = |i: usize| {
        let on = i == k;
        press(row().key(format!("bl-{i}")).size(34.0, 34.0).radius(17.0).center().fill(col_of(&ends[i])).border(if on { 3.0 } else { 1.5 }, if on { Color::WHITE } else { Color::WHITE.alpha(0.55) }).shadow(3.0, 10.0, Color::BLACK.alpha(0.35)).hover_scale(1.08), if i == 0 { "First colour" } else { "Second colour" }, move |s, _| s.hold_end(i)).checked(on)
    };
    let strip = row().w_full().h(54.0).px(10.0).radius(27.0).justify_between().center_y().linear_gradient(std::f32::consts::FRAC_PI_2, [(0.12, col_of(&ends[0])), (0.88, col_of(&ends[1]))]).border(1.0, t.line).child(stop(0)).child(stop(1));
    let kit = Kit::from_palette(rune_kit::PaletteSeed { bg: t.bg2, fg: t.text, accent: t.accent });
    let now = s.hsv.filter(|h| h.hex().eq_ignore_ascii_case(&ends[k])).unwrap_or_else(|| hsv(&ends[k]));
    let mut from: Vec<Hsv> = s.song_tones().map(|x| x.to_vec()).unwrap_or_default();
    from.extend(["#ff2a6d", "#ff6a00", "#ffc371", "#64f38c", "#12fff7", "#3494e6", "#8e54e9", "#f5f5f7"].map(hsv));
    let picker = row().w_full().justify_center().child(ColorPicker::new(now).size(590.0, 150.0).swatches(from).hex_field(&s.hex, |s: &mut S| &mut s.hex)
        .on_change(move |s: &mut S, h, _| { s.hsv = Some(h); s.viz_set(["c0", "c1"][k], json!(h.hex())); }).build(&kit));
    let tools = row().w_full().gap(8.0).flex_wrap()
        .children(s.song_tones().map(|x| btn(t, "bl-song", "music", "From this song", false, move |s, _| s.wear_blend(&x[0].hex(), &x[1].hex()))))
        .child({ let e = ends.clone(); btn(t, "bl-swap", "shuffle", "Swap", false, move |s, _| s.wear_blend(&e[1], &e[0])) })
        .child({ let e = ends.clone(); btn(t, "bl-save", "plus", "Save", false, move |s, tx| { let mut l = s.pref("vizMine").as_array().cloned().unwrap_or_default(); let v = json!([e[0], e[1]]); if !l.contains(&v) { l.insert(0, v); l.truncate(12); s.set_pref("vizMine", json!(l)); } s.toast("Saved to your gradients", tx); }) });
    let tile = |key: String, name: &str, a: &str, b: &str| {
        let on = ends[0].eq_ignore_ascii_case(a) && ends[1].eq_ignore_ascii_case(b);
        let (a2, b2) = (a.to_string(), b.to_string());
        press(col().key(key).gap(6.0).items_center().child(bar(a, b).w_full().h(38.0).radius(12.0).border(if on { 2.5 } else { 1.0 }, if on { t.text } else { t.line })).child(line(name, t.f(11.0, 600.0), if on { t.text } else { t.muted })), name, move |s, _| s.wear_blend(&a2, &b2)).checked(on)
    };
    let mine: Vec<Value> = s.pref("vizMine").as_array().cloned().unwrap_or_default();
    let mut own: Vec<El> = mine.iter().enumerate().map(|(i, v)| tile(format!("bm-{i}"), &format!("Mine {}", i + 1), v[0].as_str().unwrap_or("#fff"), v[1].as_str().unwrap_or("#fff"))
        .child(el().pin(Some(3.0), Some(3.0), None, None).child(ghost_btn(t, &format!("bm-x-{i}"), "x", "Forget this gradient", 18.0, Color::WHITE.alpha(0.85), move |s, _| { let mut l = s.pref("vizMine").as_array().cloned().unwrap_or_default(); if i < l.len() { l.remove(i); } s.set_pref("vizMine", json!(l)); })))).collect();
    let mut all: Vec<El> = BLENDS.iter().enumerate().map(|(i, (n, a, b))| tile(format!("bp-{i}"), n, a, b)).collect();
    col().w_full().gap(15.0).child(strip).child(picker).child(tools).children((!own.is_empty()).then(|| sec(t, "Yours").child(rows_of(&mut own, 6)))).child(sec(t, "Gradients").child(rows_of(&mut all, 6)))
}
impl S {
    /// Takes one end of the custom gradient in hand.
    fn hold_end(&mut self, i: usize) {
        self.picking = ["c0", "c1"][i];
        let t = self.theme(true);
        let h = Some(st(&self.viz(), self.picking).to_string()).filter(|x| !x.is_empty()).map_or_else(|| Hsv::from_color([t.accent, t.accent2][i]), |x| hsv(&x));
        self.hsv = Some(h);
        self.hex = TextEdit::new(h.hex());
    }
    fn wear_blend(&mut self, a: &str, b: &str) { self.set_in("viz", "c0", json!(a)); self.viz_set("c1", json!(b)); let i = (self.picking == "c1") as usize; self.hold_end(i); }
}
fn player(s: &S, t: &T) -> El {
    let o = s.viz();
    let on = o["on"] != json!(false);
    let id = st(&o, "style").to_string();
    let sty = viz::style(&id);
    let show = |v: f64, u: &str| if u == "×" { format!("{v:.1}×") } else if v.fract() != 0.0 { format!("{v:.2}{u}") } else { format!("{v:.0}{u}") };
    let mut c = col().w_full().gap(17.0).child(toggle_row(t, "viz-on", "Visualiser", on, move |s, _| s.viz_set("on", json!(!on))));
    if on {
        c = c.child(sec(t, "Preset").child(row().w_full().flex_wrap().gap(8.0).children(viz::STYLES.iter().map(|x| chip(t, &format!("vs-{}", x.id), x.name, x.id == id, move |s, _| s.viz_set("style", json!(x.id))))))).child(engine(&o, t)).child(sec(t, "Effect").child(row().w_full().flex_wrap().gap(8.0).children(viz::EFFECTS.iter().filter(|x| !matches!(x.0, "peaks" | "trails") || sty.peaks).map(|(k, n)| { let k = *k; chip(t, &format!("vx-{k}"), n, st(&o, "fx") == k, move |s, _| s.viz_set("fx", json!(k))) }))))
            .child(lab(t, "Where it draws", seg(t, "vlay", &opts(&[("back", "Behind panels"), ("front", "In front")]), st(&o, "layer"), |s, v, _| s.viz_set("layer", json!(v)))))
            .child(lab(t, "Colour", seg(t, "vcol", &opts(&[("song", "Song"), ("sound", "Sound"), ("accent", "Theme"), ("wall", "Wallpaper"), ("glass", "Glass"), ("white", "White"), ("custom", "Custom")]), Some(st(&o, "color")).filter(|x| !x.is_empty()).unwrap_or("accent"), |s, v, _| { s.viz_set("color", json!(v)); if v == "custom" { s.hold_end(0) } })));
        c = match st(&o, "color") {
            "custom" => c.child(blend(s, t, &o)),
            "song" => { let [a, b] = s.song_tones().map_or([t.accent, t.accent2], |x| x.map(|h| theme::hex(&h.hex()).unwrap_or(t.accent)));
                c.child(row().w_full().h(54.0).px(10.0).gap(13.0).radius(18.0).center_y().fill(t.item).border(1.0, t.line).child(art(t, s.song().and_then(|x| s.pic(st(x, "thumbAssetPath"), 120.0)), 36.0, 10.0, "music", t.accent))
                    .child(line(if s.song_tones().is_some() { "Taken from the cover" } else { "No cover, so theme colours" }, t.f(12.5, 550.0), t.muted).grow(1.0)).child(el().key(format!("tones-{a:?}")).w(150.0).h(26.0).radius(13.0).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, a), (1.0, b)]).transition(rune::Transition::opacity()))) }
            "sound" => c.child(row().w_full().h(54.0).px(14.0).gap(13.0).radius(18.0).center_y().fill(t.item).border(1.0, t.line).child(tx("Bass", t.f(12.5, 550.0), t.muted)).child(el().grow(1.0).h(26.0).radius(13.0).linear_gradient(std::f32::consts::FRAC_PI_2, [0.0, 0.2, 0.4, 0.6, 0.8, 1.0].map(|x: f32| (x, theme::hex(&Hsv { h: (350.0 + x * 290.0) % 360.0, s: 0.74, v: 1.0 }.hex()).unwrap_or(t.accent))))).child(tx("Treble", t.f(12.5, 550.0), t.muted))),
            "wall" => c.child(field_slider(t, "vmix", "Colour spread", format!("{:.0}%", o["mix"].as_f64().unwrap_or(100.0)), o["mix"].as_f64().unwrap_or(100.0), 0.0, 100.0, 1.0, |s, v, _, _| s.viz_set("mix", json!(v))))
                .child(field_slider(t, "vthr", "Ignore darker than", format!("{:.0}%", o["thr"].as_f64().unwrap_or(35.0)), o["thr"].as_f64().unwrap_or(35.0), 0.0, 95.0, 1.0, |s, v, _, _| s.viz_set("thr", json!(v)))),
            "glass" => c.child(field_slider(t, "vrefr", "Refraction", format!("{:.0}%", o["refr"].as_f64().unwrap_or(50.0)), o["refr"].as_f64().unwrap_or(50.0), 0.0, 100.0, 1.0, |s, v, _, _| s.viz_set("refr", json!(v)))),
            _ => c,
        };
        let mut own = sec(t, sty.name);
        for &(k, n, lo, hi, step, u) in sty.ctl {
            if matches!(k, "x" | "y" | "s") { continue; }
            let v = o["ps"][&id][k].as_f64().unwrap_or(sty.def.iter().find(|d| d.0 == k).map_or(lo, |d| d.1));
            own = own.child(field_slider(t, &format!("vp-{k}"), n, show(v, u), v, lo, hi, step, move |s, v, _, _| s.viz_ps(k, json!(v))));
        }
        if id == "wave" { let f = o["ps"][&id]["mirror"].as_f64().unwrap_or(0.0) > 0.5; own = own.child(toggle_row(t, "vm", "Mirror", f, move |s, _| s.viz_ps("mirror", json!(!f as u8)))); }
        if id == "trap" { let f = o["ps"][&id]["accent"].as_f64().unwrap_or(0.0) > 0.5; own = own.child(toggle_row(t, "va", "Use theme colours", f, move |s, _| s.viz_ps("accent", json!(!f as u8)))); }
        if sty.ring {
            let img = st(&o["ps"][&id], "img").to_string();
            let i2 = id.clone();
            let mut r = row().gap(8.0).child(btn(t, "ring-pic-b", "image", if img.is_empty() { "Centre picture" } else { "Change picture" }, false, move |s, tx| s.pick_picture(tx, format!("assets/ring-{i2}.png"), |s, rel, _| s.viz_ps("img", json!(rel)))));
            if !img.is_empty() { r = r.child(btn(t, "ring-rm", "x", "Remove", false, |s, _| s.viz_ps("img", json!("")))); }
            if let Some(p) = s.pic(&img, 700.0) {
                let (a, b) = (id.clone(), id.clone());
                let z = o["ps"][&id]["iz"].as_f64().unwrap_or(100.0);
                own = own.child(row().w_full().gap(18.0).center_y().child(super::round_pic(&p, &o["ps"][&id], 60.0).key("crop").border(2.0, Color::WHITE.alpha(0.85)).cursor(rune::Cursor::Grab).on_drag(move |s: &mut S, d, _| {
                    let o = s.viz(); let get = |k: &str| o["ps"][&a][k].as_f64().unwrap_or(0.0);
                    if d.phase == rune::Phase::Down { s.crop0 = [get("ix"), get("iy")]; return; }
                    let room = 60.0 * (o["ps"][&a]["iz"].as_f64().unwrap_or(100.0) / 100.0 - 1.0);
                    if room > 0.5 { let c = s.crop0; s.viz_ps("ix", json!((c[0] + d.dx as f64 / room * 100.0).clamp(-100.0, 100.0))); s.viz_ps("iy", json!((c[1] + d.dy as f64 / room * 100.0).clamp(-100.0, 100.0))); }
                })).child(col().grow(1.0).min_w(0.0).gap(8.0).child(field_slider(t, &format!("crop-z-{b}"), "Picture zoom", format!("{z:.0}%"), z, 100.0, 400.0, 1.0, |s, v, _, _| s.viz_ps("iz", json!(v))))));
            }
            own = own.child(r.child(btn(t, "ring-place", "target", "Place on screen", false, |s, _| s.place_ring())));
        }
        c = c.child(own);
        let beating = !matches!(st(&o, "engine"), "" | "off");
        let mut all = sec(t, "Feel");
        for (k, n, lo, hi, step, u) in viz::SHARED { if viz::uses(&id, k) && !(viz::classic(k) && beating) { let v = o[k].as_f64().unwrap_or(lo); all = all.child(field_slider(t, &format!("vg-{k}"), n, show(v, u), v, lo, hi, step, move |s, v, _, _| s.viz_set(k, json!(v)))); } }
        c = c.child(all.child(row().child(btn(t, "viz-reset", "restore", "Reset visualiser", false, |s, _| { let keep = s.viz()["style"].clone(); s.set_pref("viz", json!({"style": keep})); s.feed_viz(); }))));
    }
    if phone() { return c; }
    c.child(rule(t)).child(sec(t, "Shortcuts").child(shortcut_list(t, crate::keys::ALL[0].1)))
}
fn shortcut_list(t: &T, k: &[(&str, &str)]) -> El {
    col().w_full().gap(7.0).children(k.iter().map(|(a, b)| row().w_full().gap(12.0).center_y().child(row().w(if crate::os::MAC { 112.0 } else { 168.0 }).gap(4.0).child(row().h(25.0).px(9.0).radius(8.0).center().fill(t.item_hi).border(1.0, t.line).child(tx(crate::keys::written(a), t.f(12.0, 650.0), t.text)))).child(tx(*b, t.f(12.5, 500.0), t.muted).wrap().shrink())))
}
/// Every shortcut, in two columns.
pub fn shortcuts(t: &T, two: bool) -> El {
    let g = |i: usize| { let (n, k) = crate::keys::ALL[i]; col().w_full().gap(11.0).child(cap(t, n)).child(shortcut_list(t, k)) };
    if !two { return col().w_full().gap(20.0).children((0..5).map(g)); }
    row().w_full().gap(26.0).items_start().child(col().grow(1.0).flex_basis(0.0).min_w(0.0).gap(22.0).child(g(0)).child(g(2))).child(col().grow(1.0).flex_basis(0.0).min_w(0.0).gap(22.0).child(g(1)).child(g(3)).child(g(4)))
}
/// Sound file, volume, and a play button: the alert and the bell share it.
fn sound(t: &T, v: &Value, none: &'static str, pick: impl Fn(&mut S, &mut Tx) + 'static, clear: impl Fn(&mut S, &mut Tx) + 'static, vol: impl Fn(&mut S, f64) + 'static, test: impl Fn(&mut S, &mut Tx) + 'static) -> El {
    let (n, x) = (st(v, "fileName"), v["volume"].as_f64().unwrap_or(0.82));
    let has = !st(v, "assetPath").is_empty();
    let mut r = row().w_full().padding(12.0).gap(11.0).radius(16.0).center_y().fill(t.item).border(1.0, t.line).child(ghost_btn(t, "snd-test", "play", "Hear it", 36.0, t.ink, test)).child(line(if has { n } else { none }, t.f(13.0, 600.0), t.text).grow(1.0)).child(btn(t, "snd-pick", "", "Choose", false, pick));
    if has { r = r.child(ghost_btn(t, "snd-x", "x", "Use the system sound", 32.0, t.muted, clear)); }
    col().w_full().gap(13.0).child(r).child(field_slider(t, "snd-v", "Volume", format!("{:.0}%", x * 100.0), x, 0.0, 1.0, 0.01, move |s, v, _, _| vol(s, v)))
}
fn alert(s: &S, t: &T) -> El {
    col().w_full().gap(13.0).child(tx("Message", t.f(12.0, 600.0), t.muted)).child(input(t, "al-m", field(s, "msg"), "Stay locked in.", |s| s.fields.get_mut("msg"))).child(tx("Stop button", t.f(12.0, 600.0), t.muted)).child(input(t, "al-s", field(s, "stop"), "Stop sound", |s| s.fields.get_mut("stop")))
        .child(tx("Sound", t.f(12.0, 600.0), t.muted)).child(sound(t, s.set("alertSound"), "Sosumi", |s, tx| s.keep_file(tx, "Choose an alert sound", &super::tools::AUDIO_EXTS, "alert/sound", |s, rel, n| { s.store.data["settings"]["alertSound"]["assetPath"] = json!(rel); s.store.data["settings"]["alertSound"]["fileName"] = json!(n); }),
            |s, _| { for k in ["assetPath", "fileName"] { s.store.data["settings"]["alertSound"][k] = json!(""); } s.save(); }, |s, v| { s.store.data["settings"]["alertSound"]["volume"] = json!(v); s.save(); }, |s, _| s.cue(&s.set("alertSound").clone(), "Sosumi")))
}
fn bell(s: &S, t: &T) -> El {
    sound(t, &s.d()["lockIn"]["bell"], "Glass", |s, tx| s.keep_file(tx, "Choose a bell", &super::tools::AUDIO_EXTS, "timer-bell/bell", |s, rel, n| { s.store.data["lockIn"]["bell"]["assetPath"] = json!(rel); s.store.data["lockIn"]["bell"]["fileName"] = json!(n); }),
        |s, _| { for k in ["assetPath", "fileName"] { s.store.data["lockIn"]["bell"][k] = json!(""); } s.save(); }, |s, v| { s.store.data["lockIn"]["bell"]["volume"] = json!(v); s.save(); }, |s, _| s.cue(&s.d()["lockIn"]["bell"].clone(), "Glass"))
}
fn block(s: &S, t: &T) -> El {
    let b = s.block_cfg();
    let (dim, v, lp, has) = (b["dim"].as_f64().unwrap_or(0.55), b["vol"].as_f64().unwrap_or(0.8), b["loop"] == json!(true), !st(&b, "img").is_empty());
    let snd = !st(&b, "sound").is_empty();
    let pre = el().w_full().h(190.0).radius(18.0).clip_rounded(18.0).child(crate::shell::block_face(s.pic(st(&b, "img"), 1600.0), st(&b, "title"), &crate::shell::block_text(st(&b, "text"), "YouTube"), dim as f32, 0.3, false, [560.0, 190.0]).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)));
    let mut c = col().w_full().gap(13.0).child(pre)
        .child(tx("Headline", t.f(12.0, 600.0), t.muted)).child(input(t, "bl-t", field(s, "bt"), "LOCK IN.", |s| s.fields.get_mut("bt"))).child(tx("Message ({app} becomes the app's name)", t.f(12.0, 600.0), t.muted)).child(input(t, "bl-x", field(s, "bx"), "You marked {app} unproductive.", |s| s.fields.get_mut("bx")))
        .child(row().gap(8.0).child(btn(t, "bl-img", "image", if has { "Change picture" } else { "Add picture" }, false, |s, tx| s.pick_file(tx, "Choose a picture", "Pictures", files::IMAGE_EXTS, |s, src, _| { let rel = "assets/block/bg.png"; let Some(dst) = s.store.resolve(rel) else { return }; job(move || { let _ = dst.parent().map(std::fs::create_dir_all); files::wallpaper_image(&src, &dst) }, move |s, r, tx| match r { Ok(()) => { s.restamp(rel); s.set_in("block", "img", json!(rel)); } Err(e) => s.oops(e, tx) }); }))).children(has.then(|| btn(t, "bl-imx", "x", "Remove", false, |s, _| s.set_in("block", "img", json!(""))))));
    if has { c = c.child(field_slider(t, "bl-d", "Darken", format!("{:.0}%", dim * 100.0), dim, 0.0, 0.9, 0.01, |s, v, _, _| s.set_in("block", "dim", json!(v)))); }
    c = c.child(row().w_full().gap(10.0).center_y().child(icon("volume", 16.0, t.ink)).child(line(if snd { st(&b, "soundName") } else { "Uses the alert sound" }, t.f(13.0, 550.0), t.text).grow(1.0)).child(btn(t, "bl-s", "", "Choose sound", false, |s, tx| s.keep_file(tx, "Choose a sound or song", &super::tools::AUDIO_EXTS, "block/sound", |s, rel, n| { s.set_in("block", "sound", json!(rel)); s.set_in("block", "soundName", json!(n)); }))).children(snd.then(|| ghost_btn(t, "bl-sx", "x", "Use the alert sound", 32.0, t.muted, |s, _| s.set_in("block", "sound", json!(""))))));
    if snd { c = c.child(field_slider(t, "bl-v", "Volume", format!("{:.0}%", v * 100.0), v, 0.0, 1.0, 0.01, |s, v, _, _| s.set_in("block", "vol", json!(v)))).child(toggle_row(t, "bl-l", "Repeat", lp, move |s, _| s.set_in("block", "loop", json!(!lp)))); }
    c.child(row().w_full().justify_end().child(btn(t, "bl-p", "eye", "Preview on screen", true, |s, _| { s.sync_fields(); s.show_block("YouTube"); })))
}
fn tracker(s: &S, t: &T) -> El {
    let on = s.pref_on("tracking", true);
    let n = s.set("trackingIntervalSeconds").as_i64().unwrap_or(20);
    let li = s.login_item;
    let c = col().w_full().gap(16.0).child(toggle_row(t, "tr-on", "Track apps", on, move |s, _| s.set_pref("tracking", json!(!on))));
    let mut c = if phone() { c } else { c.child(lab(t, "Look every", stepper(t, "tr-n", format!("{n} s"), move |s, by| { s.store.data["settings"]["trackingIntervalSeconds"] = json!((n + by * 5).clamp(5, 300)); s.save(); })))
        .child(toggle_row(t, "tr-l", "Open at login", li, move |s, tx| match rune::login_item::set_enabled_with(!li, &crate::shell::login()) { Ok(x) => { s.login_item = x.is_enabled(); s.store.data["settings"]["launchAtLogin"] = json!(s.login_item); s.save(); if !li && !s.login_item { s.toast("Allow Lockin in System Settings › Login Items", tx); let _ = rune::login_item::open_settings(); } } Err(e) => s.oops(format!("{e}"), tx) })) };
    if !s.trusted { c = c.child(row().w_full().padding(12.0).gap(11.0).radius(14.0).center_y().fill(Color::srgb(crate::theme::WARN).alpha(0.12)).child(tx(if phone() { "Needs “Usage access” to see your apps' time" } else { "Needs access to read window titles" }, t.f(12.5, 500.0), t.text).wrap().grow(1.0).flex_basis(0.0)).child(btn(t, "tr-a", "", "Allow", true, |s, _| crate::shell::ask_access(s)))); }
    c
}
fn data(s: &S, t: &T) -> El {
    let n = s.set("autoSaveIntervalSeconds").as_i64().unwrap_or(15);
    let b = s.set("autoBackup");
    let (on, keep, inc) = (b["enabled"] == json!(true), b["keep"].as_i64().unwrap_or(7), b["includeAssets"] == json!(true));
    let path = |p: &Path| p.to_string_lossy().replace(&*crate::os::home().to_string_lossy(), "~");
    let place = |key: &str, p: PathBuf, change: El| { if phone() { return el(); } let q = p.clone(); row().w_full().padding(12.0).gap(10.0).radius(16.0).center_y().fill(t.item).border(1.0, t.line).child(icon("folder", 17.0, t.ink)).child(line(path(&p), t.m(12.0), t.text).grow(1.0)).child(ghost_btn(t, &format!("{key}-o"), "eye", crate::os::SHOW_FILE, 32.0, t.muted, move |_, tx| { let _ = tx.open_path(q.clone()); })).child(change) };
    let mut auto = sec(t, "Daily backup").child(toggle_row(t, "ab", "Back up every day", on, move |s, _| { s.store.data["settings"]["autoBackup"]["enabled"] = json!(!on); s.save(); s.daily_backup(); }));
    if on {
        auto = auto.child(place("bk", s.backup_dir(), btn(t, "bk-c", "", "Change", false, |_, tx| tx.open_folder(FileDialogOptions { title: "Choose the backup folder".into(), ..Default::default() }, |s: &mut S, r, _| if let Ok(Some(d)) = r { s.store.data["settings"]["autoBackup"]["folder"] = json!(d); s.save(); job(move || backup::list(&d), |s, l, _| s.backups = l); }))))
            .child(lab(t, "Keep", stepper(t, "bk-k", format!("{keep}"), move |s, by| { s.store.data["settings"]["autoBackup"]["keep"] = json!((keep + by).clamp(1, 60)); s.save(); }))).child(toggle_row(t, "bk-a", "Include songs, videos and pictures", inc, move |s, _| { s.store.data["settings"]["autoBackup"]["includeAssets"] = json!(!inc); s.save(); }));
        let e = st(b, "lastError");
        if !e.is_empty() { auto = auto.child(tx(e, t.f(12.0, 500.0), Color::srgb(BAD)).wrap()); }
        auto = auto.children(s.backups.iter().take(8).map(|x| { let p = PathBuf::from(st(x, "path")); row().w_full().h(38.0).px(12.0).gap(10.0).radius(12.0).center_y().fill(t.item).child(icon("database", 14.0, Color::srgb(OK))).child(tx(st(x, "date"), t.m(12.0), t.text).grow(1.0)).child(tx(format!("{:.1} MB", x["bytes"].as_f64().unwrap_or(0.0) / 1e6), t.m(11.0), t.muted)).child(chip(t, &format!("bkr-{}", st(x, "date")), "Restore", false, move |s, _| s.restore(p.clone()))) }))
            .child(row().child(btn(t, "bk-n", "upload", "Back up now", false, |s, _| s.run_backup(Some("Backup saved")))));
    }
    let last = store::parse_date(s.set("lastSavedAt")).map(|d| d.with_timezone(&chrono::Local).format("%-I:%M:%S %p").to_string()).unwrap_or_default();
    col().w_full().gap(16.0).child(sec(t, if phone() { "Saving" } else { "Data folder" }).child(place("dt", s.store.storage_dir.clone(), btn(t, "dt-c", "", "Move", false, |s, tx| s.move_data(tx)))).child(lab(t, "Autosave every", stepper(t, "as", format!("{n} s"), move |s, by| { s.store.data["settings"]["autoSaveIntervalSeconds"] = json!((n + by * 5).clamp(5, 300)); s.save(); })))
        .child(row().w_full().justify_between().center_y().child(tx(format!("Last saved {last}"), t.f(12.5, 500.0), t.muted)).child(btn(t, "sv", "check", "Save now", false, |s, tx| if s.flush_wait() { s.toast("Saved", tx) } else { s.oops("Couldn't write to the data folder.", tx) }))))
        .child(rule(t)).child(sec(t, "Backup by hand").child(row().w_full().flex_wrap().gap(8.0).child(btn(t, "bh", "upload", "Save a backup", false, |s, _| { let a = [420.0, 320.0]; s.open_menu(a[0], a[1], "Backup", vec![item("database", "Everything, with songs and pictures", |s, tx| s.backup_now(true, tx)), item("list", "Data only", |s, tx| s.backup_now(false, tx))]) })).child(btn(t, "rs", "restore", "Restore a backup", false, |s, tx| s.pick_file(tx, "Choose a backup", "Zip", &["zip"], |s, p, _| s.restore(p)))))).child(rule(t)).child(auto)
}

pub fn about(s: &S, t: &T, w: f32) -> El {
    let _ = (NEUTRAL, documents());
    let fact = |ic: &str, a: &str, b: String| glass(row(), t, t.panel, 18.0).grow(1.0).flex_basis(0.0).min_w(164.0).padding(16.0).gap(12.0).center_y().child(icon(ic, 18.0, t.ink)).child(col().grow(1.0).min_w(0.0).child(tx(a, t.f(11.5, 550.0), t.muted)).child(line(b, t.f(13.5, 650.0), t.text)));
    let hero = card(t).matched("c-6a").w_full().padding(40.0).gap(14.0).items_center().child(row().size(92.0, 92.0).radius(28.0).continuous_corners().center().gradient(t.accent.mix(Color::WHITE, 0.16), t.accent).shadow(16.0, 44.0, t.accent.alpha(0.45)).child(icon_w("target", 46.0, 1.8, t.on_accent)))
        .child(tx("Lockin", t.d(38.0, 650.0), t.text)).child(tx(format!("Version {}", env!("CARGO_PKG_VERSION")), t.m(12.0), t.faint));
    let facts = still(row()).w_full().flex_wrap().gap(12.0).child(rise(fact("database", "Your data", crate::os::HERE.into()), 1, t)).child(rise(fact("tasks", "Tasks", m::arr(s.d(), "tasks").len().to_string()), 2, t)).child(rise(fact("clock", "Tracked", m::dur(s.hist.segs.iter().map(|x| (x.b - x.a) as f64 / 1000.0).sum())), 3, t));
    let words = |k: &str, ic: &'static str, h: &str, p: &str| card(t).key(k.to_string()).grow(1.0).flex_basis(0.0).min_w(260.0).padding(24.0).gap(10.0).child(row().gap(10.0).center_y().child(icon(ic, 17.0, t.ink)).child(tx(h, t.d(17.0, 600.0), t.text))).child(tx(p, t.f(13.5, 500.0).lh(21.0), t.muted).wrap().w_full());
    let me = card(t).w_full().padding(28.0).gap(10.0).child(tx("Built by Nimish Naman", t.d(24.0, 650.0), t.text)).child(tx("I'm an 18-year-old creator from India, and I built lockin' because I want focus, discipline, and deep work to feel practical, visual, and possible in real life.", t.f(14.5, 500.0).lh(23.0), t.muted).wrap().w_full());
    let two = still(row()).w_full().flex_wrap().gap(16.0)
        .child(rise(words("ab-me", "user", "About Me", "I spend my time learning through video editing, motion design, coding, and development. I like building things that feel clean, useful, and real, and I want my work to keep getting better across every field I care about."), 5, t))
        .child(rise(words("ab-why", "target", "Why I Made lockin'", "This is the first app I'm launching open-source. I made lockin' for people who want to do meaningful work but drift or struggle to stay consistent. I want this app to help you see where your time goes, get back on track faster, and build stronger focus without feeling heavy."), 6, t));
    let link = |k: &str, ic: &str, l: &str, u: &'static str| btn(t, k, ic, l, false, move |_, tx| { let _ = tx.open_url(u); });
    let online = words("ab-on", "star", "Find lockin' Online", "You can follow the project, check updates, and open the public pages for lockin' right from here.").child(row().gap(10.0).child(link("ab-gh", "code", "GitHub", "https://github.com/nimishnmn/Lockin")).child(link("ab-web", "globe", "Website", "https://nimishnmn.github.io/lockinweb/")));
    let words = still(col()).w_full().gap(16.0).child(rise(me, 4, t)).child(two).child(row().w_full().child(rise(online, 7, t)));
    scroller("about-scroll").h_full().child(still(col()).w_full().max_w(820.0).self_center().px(gutter()).pt(gutter() + 6.0).pb(below()).gap(16.0).child(rise(hero, 0, t)).child(facts).child(words).children((!phone()).then(|| rise(card(t).w_full().padding(24.0).gap(14.0).child(tx("Shortcuts", t.d(17.0, 600.0), t.text)).child(shortcuts(t, w > 700.0)), 8, t))))
}
