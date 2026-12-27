//! macOS.
use std::{path::{Path, PathBuf}, process::Command};

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" { fn VTRegisterSupplementalVideoDecoderIfAvailable(codec: u32); }

/// Before the first window. False: don't open.
pub fn start() -> bool {
    // VP9 and AV1 decoders are opt-in on macOS; song videos use both.
    unsafe { VTRegisterSupplementalVideoDecoderIfAvailable(0x7670_3039); VTRegisterSupplementalVideoDecoderIfAvailable(0x6176_3031); }
    // "Lockin 2" was this app's trial name and it saves to the same place: never run beside it.
    if std::env::args().len() == 1 && std::env::var_os("LOCKIN2_HOME").is_none() && Command::new("/usr/bin/pgrep").args(["-f", "Lockin 2.app/Contents/MacOS/lockin2$"]).output().is_ok_and(|o| !o.stdout.is_empty()) {
        let _ = Command::new("/usr/bin/osascript").args(["-e", r#"display dialog "Lockin 2 is still open. Quit it from its menu bar icon, then open Lockin again." with title "Lockin" buttons {"OK"} default button 1"#]).spawn();
        return false;
    }
    true
}
/// (settings, documents)
pub fn roots() -> (PathBuf, PathBuf) { let h = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into())); (h.join("Library/Application Support"), h.join("Documents")) }
/// APFS clones the files, so this is instant and takes no extra room until something changes.
pub fn copy_tree(from: &Path, to: &Path) -> bool { Command::new("/bin/cp").args(["-c", "-R"]).arg(from).arg(to).status().is_ok_and(|s| s.success()) }
/// The app in front: its name and its window's title.
pub fn front() -> Option<(String, String)> { lockin_core::frontmost().map(|a| (a.name, a.title)) }
pub fn trusted() -> bool { lockin_core::accessibility_trusted(false) }
/// (on battery, charge %, Low Power Mode) from `pmset`.
pub fn power() -> (bool, u32, bool) {
    let run = |a: &[&str]| Command::new("/usr/bin/pmset").args(a).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let b = run(&["-g", "batt"]);
    let pct = b.split('%').next().and_then(|s| s.rsplit(|c: char| !c.is_ascii_digit()).next()).and_then(|d| d.parse().ok()).unwrap_or(100);
    let low = run(&["-g"]).lines().any(|l| { let l = l.trim(); (l.starts_with("lowpowermode") || l.starts_with("powermode")) && l.ends_with('1') });
    (b.contains("'Battery Power'"), pct, low)
}
pub fn tell(title: String, body: String) { let _ = Command::new("/usr/bin/osascript").args(["-e", "on run argv", "-e", "display notification (item 2 of argv) with title (item 1 of argv)", "-e", "end run"]).args([title, body]).output(); }
/// A sound that comes with the system: "Glass" rings, "Sosumi" warns.
pub fn cue(name: &str) -> PathBuf { PathBuf::from(format!("/System/Library/Sounds/{name}.aiff")) }
/// Mono 32 kHz samples of a file the app's own decoders can't read (films, Opus).
pub fn samples(path: &str, read: impl Fn(&str) -> Option<Vec<i16>>) -> Option<Vec<i16>> {
    let out = std::env::temp_dir().join(format!("lockin2-viz-{}.wav", std::process::id()));
    let ok = Command::new("/usr/bin/afconvert").arg(path).args(["-d", "LEI16@32000", "-c", "1", "-f", "WAVE"]).arg(&out).output().is_ok_and(|o| o.status.success());
    let v = if ok { read(&out.to_string_lossy()) } else { None };
    let _ = std::fs::remove_file(&out);
    v
}
pub fn length(p: &Path) -> f64 {
    let o = Command::new("/usr/bin/afinfo").arg("-b").arg("-r").arg(p).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    o.split_whitespace().collect::<Vec<_>>().windows(2).find(|w| w[1].starts_with("sec")).and_then(|w| w[0].parse().ok()).unwrap_or(0.0)
}
pub fn end_process(pid: u32) { let _ = Command::new("/bin/kill").arg(pid.to_string()).status(); }

fn sips_size(src: &Path) -> Result<(u32, u32), String> {
    let out = Command::new("/usr/bin/sips").args(["-g", "pixelWidth", "-g", "pixelHeight"]).arg(src).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let grab = |key: &str| text.lines().find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().parse::<u32>().ok())).flatten();
    match (grab("pixelWidth:"), grab("pixelHeight:")) { (Some(w), Some(h)) if w > 0 && h > 0 => Ok((w, h)), _ => Err("That image could not be opened. Choose a PNG, JPG, or JPEG file.".into()) }
}
fn sips(args: &[String], src: &Path, dst: &Path) -> Result<(), String> {
    let out = Command::new("/usr/bin/sips").args(args).arg(src).arg("--out").arg(dst).output().map_err(|e| e.to_string())?;
    if !out.status.success() || !dst.exists() { return Err("That image could not be converted.".into()); }
    Ok(())
}
/// Centre square PNG, 512 × 512, or the source's own edge if smaller.
pub fn square_image(src: &Path, dst: &Path) -> Result<(), String> {
    let (w, h) = sips_size(src)?;
    let edge = w.min(h).to_string();
    let tmp = dst.with_extension("crop.png");
    sips(&["-s".into(), "format".into(), "png".into(), "-c".into(), edge.clone(), edge], src, &tmp)?;
    let side = w.min(h).min(512).to_string();
    let r = sips(&["-z".into(), side.clone(), side], &tmp, dst);
    let _ = std::fs::remove_file(&tmp);
    r
}
/// PNG no larger than 2560 × 1600.
pub fn wallpaper_image(src: &Path, dst: &Path) -> Result<(), String> {
    let (w, h) = sips_size(src)?;
    let k = (2560.0 / w as f64).min(1600.0 / h as f64).min(1.0);
    let mut args: Vec<String> = vec!["-s".into(), "format".into(), "png".into()];
    if k < 1.0 { args.extend(["-z".into(), ((h as f64 * k).round().max(1.0) as u32).to_string(), ((w as f64 * k).round().max(1.0) as u32).to_string()]); }
    sips(&args, src, dst)
}
