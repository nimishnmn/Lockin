//! Asset files, image preparation and zip backups / theme presets.
//!
//! Images are cropped and resized with macOS's built-in `sips`, so the app
//! carries no image codecs of its own.

use base64::Engine;
use serde_json::{json, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const VIDEO_EXTS: &[&str] = &["mp4", "mov", "m4v", "webm"];
pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "heic", "webp", "gif", "tiff", "bmp"];

pub fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn ensure_parent(p: &Path) -> Result<(), String> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn write_data_url(dst: &Path, data_url: &str) -> Result<(), String> {
    let b64 = data_url
        .split_once(";base64,")
        .map(|(_, b)| b)
        .ok_or("That image could not be decoded for saving.")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| e.to_string())?;
    ensure_parent(dst)?;
    fs::write(dst, bytes).map_err(|e| e.to_string())
}

pub fn copy_file(src: &Path, dst: &Path) -> Result<(), String> {
    ensure_parent(dst)?;
    fs::copy(src, dst).map_err(|e| format!("Could not copy {}: {e}", src.display()))?;
    // Files from the Downloads folder etc. may carry odd modes; keep them plain.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(dst, fs::Permissions::from_mode(0o644));
    }
    Ok(())
}

fn sips_size(src: &Path) -> Result<(u32, u32), String> {
    let out = Command::new("/usr/bin/sips")
        .args(["-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(src)
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let grab = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().parse::<u32>().ok()))
            .flatten()
    };
    match (grab("pixelWidth:"), grab("pixelHeight:")) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Ok((w, h)),
        _ => Err("That image could not be opened. Choose a PNG, JPG, or JPEG file.".into()),
    }
}

fn sips(args: &[String], src: &Path, dst: &Path) -> Result<(), String> {
    ensure_parent(dst)?;
    let out = Command::new("/usr/bin/sips")
        .args(args)
        .arg(src)
        .arg("--out")
        .arg(dst)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() || !dst.exists() {
        return Err("That image could not be converted.".into());
    }
    Ok(())
}

/// `centerCropSquareImage`: centre square PNG, 512 × 512 (or the source's
/// own edge if smaller, never upscaled): sharp in the 44 pt top-bar goal
/// slot on Retina screens.
pub fn square_image(src: &Path, dst: &Path) -> Result<(), String> {
    let (w, h) = sips_size(src)?;
    let edge = w.min(h).to_string();
    let tmp = dst.with_extension("crop.png");
    sips(&["-s".into(), "format".into(), "png".into(), "-c".into(), edge.clone(), edge], src, &tmp)?;
    let side = w.min(h).min(512).to_string();
    let r = sips(&["-z".into(), side.clone(), side], &tmp, dst);
    let _ = fs::remove_file(&tmp);
    r
}

/// `prepareWallpaperImage`: PNG no larger than 2560 × 1600.
pub fn wallpaper_image(src: &Path, dst: &Path) -> Result<(), String> {
    let (w, h) = sips_size(src)?;
    let scale = (2560.0 / w as f64).min(1600.0 / h as f64).min(1.0);
    let mut args: Vec<String> = vec!["-s".into(), "format".into(), "png".into()];
    if scale < 1.0 {
        let (nw, nh) = (((w as f64) * scale).round().max(1.0), ((h as f64) * scale).round().max(1.0));
        args.extend(["-z".into(), (nh as u32).to_string(), (nw as u32).to_string()]);
    }
    sips(&args, src, dst)
}

pub fn remove_wallpapers(assets: &Path, mode: &str) {
    if let Ok(entries) = fs::read_dir(assets) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with(&format!("wallpaper-{mode}.")) {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

// ───────────────────────── zip ─────────────────────────

fn zip_options() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
}

fn add_dir(zw: &mut zip::ZipWriter<fs::File>, dir: &Path, prefix: &str) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(dir) else { return Ok(()) };
    for e in entries.flatten() {
        let path = e.path();
        let name = format!("{prefix}/{}", e.file_name().to_string_lossy());
        if path.is_dir() {
            add_dir(zw, &path, &name)?;
        } else if path.is_file() {
            zw.start_file(name, zip_options()).map_err(|e| e.to_string())?;
            let mut f = fs::File::open(&path).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, zw).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

pub fn ensure_zip(p: &str) -> PathBuf {
    if p.to_lowercase().ends_with(".zip") { PathBuf::from(p) } else { PathBuf::from(format!("{p}.zip")) }
}

/// Full or data-only backup in the Electron layout.
pub fn write_backup(out: &Path, kind: &str, data_json: &Value, assets: Option<&Path>) -> Result<(), String> {
    let file = fs::File::create(out).map_err(|e| e.to_string())?;
    let mut zw = zip::ZipWriter::new(file);
    let manifest = json!({"app": "lockin", "version": 1, "type": kind, "createdAt": crate::store::now_iso()});
    zw.start_file("manifest.json", zip_options()).map_err(|e| e.to_string())?;
    zw.write_all(serde_json::to_string_pretty(&manifest).unwrap().as_bytes()).map_err(|e| e.to_string())?;
    zw.start_file(crate::store::DATA_FILE, zip_options()).map_err(|e| e.to_string())?;
    zw.write_all(serde_json::to_string_pretty(data_json).unwrap().as_bytes()).map_err(|e| e.to_string())?;
    if let Some(a) = assets {
        add_dir(&mut zw, a, crate::store::ASSETS_DIR)?;
    }
    zw.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn safe_rel(name: &str) -> Option<String> {
    let n = name.replace('\\', "/");
    if n.starts_with('/') || n.split('/').any(|p| p == "..") {
        return None;
    }
    Some(n)
}

/// Locate `file_name` (shallowest match) in an archive; returns (root prefix, contents).
fn find_in_zip(archive: &mut zip::ZipArchive<fs::File>, file_name: &str) -> Option<(String, String)> {
    let mut best: Option<(usize, String)> = None;
    for i in 0..archive.len() {
        let Ok(f) = archive.by_index(i) else { continue };
        let Some(name) = safe_rel(f.name()) else { continue };
        if name == file_name || name.ends_with(&format!("/{file_name}")) {
            let depth = name.matches('/').count();
            if best.as_ref().map_or(true, |(d, _)| depth < *d) {
                best = Some((depth, name));
            }
        }
    }
    let (_, name) = best?;
    let mut s = String::new();
    archive.by_name(&name).ok()?.read_to_string(&mut s).ok()?;
    let root = name.strip_suffix(file_name).unwrap_or("").to_string();
    Some((root, s))
}

/// Extract `<root>assets/**` into `assets_dir`.
fn extract_assets(archive: &mut zip::ZipArchive<fs::File>, root: &str, assets_dir: &Path) -> Result<(), String> {
    let prefix = format!("{root}{}/", crate::store::ASSETS_DIR);
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = safe_rel(f.name()) else { continue };
        let Some(rel) = name.strip_prefix(&prefix) else { continue };
        if rel.is_empty() || f.is_dir() {
            continue;
        }
        let dst = assets_dir.join(rel);
        ensure_parent(&dst)?;
        let mut out = fs::File::create(&dst).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn read_backup(zip_path: &Path, assets_dir: &Path) -> Result<Value, String> {
    let file = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let (root, text) = find_in_zip(&mut archive, crate::store::DATA_FILE).ok_or("That zip does not contain lockin-data.json.")?;
    let data: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if !(data["goals"].is_array() && data["tasks"].is_array() && data["usageSegments"].is_array()) {
        return Err("The backup is missing required lockin' records.".into());
    }
    extract_assets(&mut archive, &root, assets_dir)?;
    Ok(data)
}

pub fn write_preset(out: &Path, mode: &str, payload: &Value, wallpaper: Option<&Path>) -> Result<(), String> {
    let file = fs::File::create(out).map_err(|e| e.to_string())?;
    let mut zw = zip::ZipWriter::new(file);
    let manifest = json!({"app": "lockin", "version": 1, "type": "appearance-preset", "createdAt": crate::store::now_iso(), "appearanceMode": mode});
    zw.start_file("manifest.json", zip_options()).map_err(|e| e.to_string())?;
    zw.write_all(serde_json::to_string_pretty(&manifest).unwrap().as_bytes()).map_err(|e| e.to_string())?;
    zw.start_file("lockin-theme.json", zip_options()).map_err(|e| e.to_string())?;
    zw.write_all(serde_json::to_string_pretty(payload).unwrap().as_bytes()).map_err(|e| e.to_string())?;
    if let Some(w) = wallpaper.filter(|w| w.is_file()) {
        let ext = ext_of(w);
        zw.start_file(format!("assets/wallpaper.{}", if ext.is_empty() { "png".into() } else { ext }), zip_options())
            .map_err(|e| e.to_string())?;
        let mut f = fs::File::open(w).map_err(|e| e.to_string())?;
        std::io::copy(&mut f, &mut zw).map_err(|e| e.to_string())?;
    }
    zw.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Returns (payload, wallpaper relative path, wallpaper file name).
pub fn read_preset(zip_path: &Path, assets_dir: &Path, mode: &str) -> Result<(Value, String, String), String> {
    let file = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let (root, text) = find_in_zip(&mut archive, "lockin-theme.json").ok_or("That zip does not contain a lockin-theme.json preset file.")?;
    let payload: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut wallpaper = (String::new(), String::new());
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = safe_rel(f.name()) else { continue };
        let Some(rel) = name.strip_prefix(&format!("{root}assets/")) else { continue };
        let ext = ext_of(Path::new(rel));
        if rel.starts_with("wallpaper.") && !rel.contains('/') && (IMAGE_EXTS.contains(&ext.as_str()) || VIDEO_EXTS.contains(&ext.as_str())) {
            remove_wallpapers(assets_dir, mode);
            let out_rel = format!("assets/wallpaper-{mode}.{ext}");
            let dst = assets_dir.join(format!("wallpaper-{mode}.{ext}"));
            ensure_parent(&dst)?;
            let mut out = fs::File::create(&dst).map_err(|e| e.to_string())?;
            std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
            wallpaper = (out_rel, rel.to_string());
            break;
        }
    }
    Ok((payload, wallpaper.0, wallpaper.1))
}

/// Copy every referenced asset to a new storage folder.
pub fn migrate_assets(old_dir: &Path, new_dir: &Path, rels: &[String]) {
    for rel in rels {
        let (src, dst) = (old_dir.join(rel), new_dir.join(rel));
        if src.is_file() && !dst.exists() {
            let _ = copy_file(&src, &dst);
        }
    }
}

pub fn referenced_assets(data: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |v: &Value| {
        if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
            out.push(s.replace('\\', "/"));
        }
    };
    for m in ["normal", "lockin"] {
        push(&data["settings"]["appearanceModes"][m]["wallpaperAssetPath"]);
    }
    for g in data["goals"].as_array().into_iter().flatten() {
        push(&g["imageAssetPath"]);
    }
    for p in data["lockIn"]["audio"]["playlists"].as_array().into_iter().flatten() {
        push(&p["imageAssetPath"]);
    }
    for t in data["lockIn"]["audio"]["tracks"].as_array().into_iter().flatten() {
        push(&t["assetPath"]);
        push(&t["thumbAssetPath"]); // song cover
        push(&t["videoAssetPath"]); // song video (wallpaper while it plays)
    }
    push(&data["lockIn"]["bell"]["assetPath"]);
    push(&data["settings"]["alertSound"]["assetPath"]);
    out
}
