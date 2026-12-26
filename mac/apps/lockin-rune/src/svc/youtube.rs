//! "Paste a YouTube link" import: runs the user's own yt-dlp to pull the audio
//! of one video into `assets/audio/<id>.m4a` (plus its cover, and optionally
//! the video for the song's wallpaper), streaming progress to the UI.
//!
//! A Finder-launched app gets a bare PATH, so yt-dlp, ffmpeg and the JS
//! runtime (deno/node, needed for YouTube's n-challenge) are looked up in the
//! usual Homebrew / MacPorts / pip folders as well.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// job id → child pid, so a download can be cancelled.
static JOBS: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);

const EXTRA_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

fn search_path() -> String {
    let mut dirs: Vec<String> = EXTRA_DIRS.iter().map(|s| s.to_string()).collect();
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/bin").to_string_lossy().into());
        dirs.push(home.join(".deno/bin").to_string_lossy().into());
        // pip --user installs (any Python version).
        if let Ok(rd) = std::fs::read_dir(home.join("Library/Python")) {
            for e in rd.flatten() {
                dirs.push(e.path().join("bin").to_string_lossy().into());
            }
        }
    }
    if let Ok(p) = std::env::var("PATH") {
        dirs.extend(p.split(':').map(String::from));
    }
    dirs.push("/usr/bin".into());
    dirs.push("/bin".into());
    dirs.dedup();
    dirs.join(":")
}

fn find(bin: &str, path: &str) -> Option<PathBuf> {
    path.split(':').map(|d| Path::new(d).join(bin)).find(|p| p.is_file())
}

/// Is yt-dlp installed? Returns its version (or an error saying how to install it).
pub fn status() -> Value {
    let path = search_path();
    let Some(bin) = find("yt-dlp", &path) else {
        return json!({"ok": false, "error": "yt-dlp is not installed. In Terminal run: brew install yt-dlp ffmpeg"});
    };
    let ver = Command::new(&bin).arg("--version").env("PATH", &path).output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    json!({"ok": true, "version": ver, "ffmpeg": find("ffmpeg", &path).is_some()})
}

fn version_of(bin: &Path, path: &str) -> String {
    Command::new(bin).arg("--version").env("PATH", path).output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// How yt-dlp was installed, so we update it the same way.
enum Install { Brew(PathBuf), Pipx(PathBuf), Pip(PathBuf), Standalone }

fn install_kind(bin: &Path, path: &str) -> Install {
    let real = std::fs::canonicalize(bin).unwrap_or_else(|_| bin.to_path_buf());
    let rs = real.to_string_lossy().to_string();
    if rs.contains("/Cellar/") {
        let prefix = rs.split("/Cellar/").next().unwrap_or("/opt/homebrew");
        let brew = Path::new(prefix).join("bin/brew");
        if brew.is_file() { return Install::Brew(brew); }
        if let Some(b) = find("brew", path) { return Install::Brew(b); }
    }
    if rs.contains("/pipx/") {
        if let Some(p) = find("pipx", path) { return Install::Pipx(p); }
    }
    // A Python entry script: its shebang names the interpreter.
    let mut head = [0u8; 256];
    let n = std::fs::File::open(&real).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
    let head = String::from_utf8_lossy(&head[..n]).to_string();
    if let Some(line) = head.strip_prefix("#!").and_then(|h| h.lines().next()) {
        let py = line.split_whitespace().next().unwrap_or("");
        if py.contains("python") { return Install::Pip(PathBuf::from(py)); }
    }
    Install::Standalone
}

/// Installed version, newest release on GitHub, and how it would be updated.
pub fn check_update() -> Value {
    let path = search_path();
    let Some(bin) = find("yt-dlp", &path) else {
        return json!({"ok": false, "error": "yt-dlp is not installed. In Terminal run: brew install yt-dlp ffmpeg"});
    };
    let version = version_of(&bin, &path);
    let latest = Command::new("/usr/bin/curl")
        .args(["-fsSL", "-m", "8", "-H", "Accept: application/vnd.github+json", "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest"])
        .output().ok().filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
        .and_then(|v| v.get("tag_name").and_then(|t| t.as_str()).map(String::from))
        .unwrap_or_default();
    let method = match install_kind(&bin, &path) {
        Install::Brew(_) => "homebrew", Install::Pipx(_) => "pipx", Install::Pip(_) => "pip", Install::Standalone => "self",
    };
    // Versions are dates (2026.12.06[.1]); compare them part by part.
    let key = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let outdated = !latest.is_empty() && key(&latest) > key(&version);
    json!({"ok": true, "version": version, "latest": latest, "outdated": outdated, "method": method})
}

/// Updates yt-dlp the way it was installed. `emit` gets each output line.
pub fn update(emit: impl Fn(Value)) -> Result<Value, String> {
    let path = search_path();
    let bin = find("yt-dlp", &path).ok_or("yt-dlp is not installed. In Terminal run: brew install yt-dlp ffmpeg")?;
    let before = version_of(&bin, &path);
    let mut cmd = match install_kind(&bin, &path) {
        Install::Brew(brew) => {
            let mut c = Command::new(brew);
            c.args(["upgrade", "yt-dlp"]).env("HOMEBREW_NO_INSTALLED_DEPENDENTS_CHECK", "1").env("HOMEBREW_NO_ENV_HINTS", "1");
            c
        }
        Install::Pipx(pipx) => { let mut c = Command::new(pipx); c.args(["upgrade", "yt-dlp"]); c }
        Install::Pip(py) => { let mut c = Command::new(py); c.args(["-m", "pip", "install", "-U", "yt-dlp"]); c }
        Install::Standalone => { let mut c = Command::new(&bin); c.arg("-U"); c }
    };
    let mut child = cmd.env("PATH", &path).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
        .map_err(|e| format!("Could not start the update: {e}"))?;
    let mut stderr = child.stderr.take().unwrap();
    let err_thread = std::thread::spawn(move || { let mut s = String::new(); let _ = stderr.read_to_string(&mut s); s });
    for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
        let l = line.trim();
        if !l.is_empty() { emit(json!({"line": l.chars().take(120).collect::<String>()})); }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let err = err_thread.join().unwrap_or_default();
    let after = version_of(&bin, &path);
    if !status.success() && after == before {
        let msg = err.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("The update failed.").trim().trim_start_matches("Error:").trim();
        return Err(msg.to_string());
    }
    Ok(json!({"before": before, "version": after, "changed": after != before}))
}

/// Jobs the user cancelled (checked between the audio and video parts).
static CANCELLED: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);

pub fn cancel(job: &str) {
    CANCELLED.lock().unwrap().get_or_insert_with(Default::default).insert(job.to_string());
    let pid = JOBS.lock().unwrap().as_mut().and_then(|m| m.remove(job));
    if let Some(pid) = pid {
        let _ = Command::new("/bin/kill").arg(pid.to_string()).status();
    }
}

fn is_cancelled(job: &str) -> bool {
    CANCELLED.lock().unwrap().as_ref().map(|s| s.contains(job)).unwrap_or(false)
}

/// What to fetch for one link.
pub struct Want {
    pub audio: bool,
    pub video: bool,
}

/// Turns yt-dlp's lines into one bar for the whole job: this pass fills `from` to `to`, and it
/// never runs backwards. A step whose size isn't known has no percent of its own.
///
/// A video that comes in pieces reports a made-up size at first, so there the pieces are counted.
struct Meter { from: f64, to: f64, at: f64, piece: f64, base: f64 }
impl Meter {
    fn new(from: f64, to: f64) -> Meter { Meter { from, to, at: from, piece: 0.0, base: 0.0 } }
    fn read(&mut self, line: &str) -> Option<Value> {
        if let Some(p) = line.strip_prefix("LKP ") {
            let f: Vec<&str> = p.split('|').map(str::trim).collect();
            let n = |i: usize| f.get(i).and_then(|x| x.parse::<f64>().ok()).filter(|x| *x > 0.0);
            let whole = f.first() == Some(&"finished");
            let (got, mut total) = (n(1), n(2).or(n(3)));
            if let (Some(g), Some(all), None) = (got, n(6).filter(|x| *x > 1.0), n(2)) {
                let i = n(5).unwrap_or(0.0).min(all);
                if i != self.piece { (self.piece, self.base) = (i, g); }
                // the size of the whole, going by the pieces already in
                total = (i > 0.0).then(|| (self.base / i * all).max(g));
                let part = if i > 0.0 { ((g - self.base) / (self.base / i)).clamp(0.0, 0.95) } else { 0.0 };
                if !whole { self.at = self.at.max(self.from + (self.to - self.from) * ((i + part) / all).min(1.0)); }
            } else if let (Some(g), Some(t), false) = (got, total, whole) { self.at = self.at.max(self.from + (self.to - self.from) * (g / t).clamp(0.0, 1.0)); }
            if whole { self.at = self.to; }
            return Some(json!({"stage": "download", "percent": self.at, "got": got, "total": total, "speed": n(4), "whole": whole}));
        }
        let q = line.strip_prefix("LKQ ")?;
        let (status, step) = q.split_once('|')?;
        (status.trim() == "started").then(|| json!({"stage": "process", "step": step.trim(), "percent": self.at}))
    }
}

/// Runs one yt-dlp pass, streaming `{part, stage, percent, got, total, speed}` and
/// returning the `LKJ` metadata line it printed.
fn run_pass(emit: &impl Fn(Value), job: &str, part: &str, bin: &Path, path: &str, args: &[std::ffi::OsString], url: &str, span: (f64, f64)) -> Result<Value, String> {
    if is_cancelled(job) {
        return Err("Cancelled.".into());
    }
    let mut child = Command::new(bin)
        .args(["--no-playlist", "--playlist-items", "1", "--no-warnings", "--newline", "--progress", "--no-mtime"])
        .args(args)
        .args(["--progress-template", "download:LKP %(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.fragment_index)s|%(progress.fragment_count)s"])
        .args(["--progress-template", "postprocess:LKQ %(progress.status)s|%(progress.postprocessor)s"])
        .args(["--print", "after_move:LKJ %(.{id,title,duration,filepath,uploader,channel,thumbnail,width,height,vcodec})j"])
        .arg("--").arg(url)
        .env("PATH", path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start yt-dlp: {e}"))?;
    JOBS.lock().unwrap().get_or_insert_with(HashMap::new).insert(job.to_string(), child.id());

    // the file's progress comes on one stream, the processing steps on the other
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let (stdout, stderr, tx2) = (child.stdout.take().unwrap(), child.stderr.take().unwrap(), tx.clone());
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        for l in BufReader::new(stderr).lines().map_while(Result::ok) { if l.starts_with("LKQ ") { let _ = tx2.send(l); } else { s.push_str(&l); s.push('\n'); } }
        s
    });
    std::thread::spawn(move || for l in BufReader::new(stdout).lines().map_while(Result::ok) { let _ = tx.send(l); });
    let mut meta: Option<Value> = None;
    let mut meter = Meter::new(span.0, span.1);
    let mut sent = std::time::Instant::now() - std::time::Duration::from_secs(1);
    emit(json!({"part": part, "stage": "ready", "percent": span.0}));
    for line in rx {
        if let Some(mut v) = meter.read(&line) {
            // ten times a second is plenty, but a change of step is always told
            if v["stage"] == "download" && v["whole"] != json!(true) && sent.elapsed().as_millis() < 100 { continue; }
            sent = std::time::Instant::now();
            v["part"] = json!(part);
            emit(v);
        } else if let Some(j) = line.strip_prefix("LKJ ") {
            meta = serde_json::from_str(j).ok();
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    JOBS.lock().unwrap().as_mut().map(|m| m.remove(job));
    let err = err_thread.join().unwrap_or_default();
    if is_cancelled(job) {
        return Err("Cancelled.".into());
    }
    if !status.success() || meta.is_none() {
        let msg = err.lines().filter(|l| l.contains("ERROR")).last().unwrap_or(err.lines().last().unwrap_or("")).trim().to_string();
        let msg = msg.trim_start_matches("ERROR:").trim();
        return Err(if msg.is_empty() { "yt-dlp could not download this link.".into() } else { msg.to_string() });
    }
    Ok(meta.unwrap())
}

fn file_from(meta: &Value, fallback: PathBuf) -> PathBuf {
    meta.get("filepath").and_then(|v| v.as_str()).map(PathBuf::from).filter(|p| p.is_file()).unwrap_or(fallback)
}
fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// Downloads `url` into the assets folder:
/// * audio → `audio/<id>.m4a` (+ the cover as `thumbs/<id>.jpg`),
/// * video → `videos/<id>.mp4|webm`: the highest resolution up to 1440p at the
///   highest bitrate (AV1 / VP9 / H.264, hardware decoded on Apple silicon).
///   No sound: it plays as the wallpaper in step with the song.
///
/// Emits `lk-ytdl` `{job, part, stage, percent}`. If only the video fails the
/// song is still kept and `videoError` says why.
pub fn download(emit: impl Fn(Value), job: &str, url: &str, assets: &Path, id: &str, want: Want) -> Result<Value, String> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Paste a full YouTube link (https://…).".into());
    }
    let path = search_path();
    let bin = find("yt-dlp", &path).ok_or("yt-dlp is not installed. In Terminal run: brew install yt-dlp ffmpeg")?;
    let ffmpeg = find("ffmpeg", &path).ok_or("ffmpeg is not installed (yt-dlp needs it). In Terminal run: brew install ffmpeg")?;
    let ff_dir: std::ffi::OsString = ffmpeg.parent().unwrap_or(Path::new("/")).into();
    let (audio_dir, video_dir, thumb_dir) = (assets.join("audio"), assets.join("videos"), assets.join("thumbs"));
    for d in [&audio_dir, &video_dir, &thumb_dir] {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let os = |s: &str| std::ffi::OsString::from(s);
    let wipe = || {
        cleanup(&audio_dir, id);
        cleanup(&video_dir, id);
        cleanup(&thumb_dir, id);
    };
    let mut out = json!({});

    if want.audio {
        let mut tpl = os("thumbnail:");
        tpl.push(thumb_dir.join(format!("{id}.%(ext)s")));
        let args = vec![
            os("-f"), os("bestaudio[ext=m4a]/bestaudio/best"), os("-x"), os("--audio-format"), os("m4a"), os("--audio-quality"), os("0"),
            os("--write-thumbnail"), os("--convert-thumbnails"), os("jpg"),
            os("--ffmpeg-location"), ff_dir.clone(),
            os("-o"), audio_dir.join(format!("{id}.%(ext)s")).into(),
            os("-o"), tpl,
        ];
        let meta = run_pass(&emit, job, "audio", &bin, &path, &args, url, if want.video { (0.0, 20.0) } else { (0.0, 96.0) }).inspect_err(|_| wipe())?;
        let file = file_from(&meta, audio_dir.join(format!("{id}.m4a")));
        let thumb = thumb_dir.join(format!("{id}.jpg"));
        out = json!({
            "fileName": name_of(&file),
            "thumbFile": if thumb.is_file() { json!(name_of(&thumb)) } else { Value::Null },
            "title": meta.get("title").cloned().unwrap_or(Value::Null),
            "uploader": meta.get("channel").filter(|v| !v.is_null()).or(meta.get("uploader")).cloned().unwrap_or(Value::Null),
            "duration": meta.get("duration").cloned().unwrap_or(Value::Null),
            "videoId": meta.get("id").cloned().unwrap_or(Value::Null),
            "thumbnail": meta.get("thumbnail").cloned().unwrap_or(Value::Null),
        });
    }

    if want.video {
        let args = vec![
            // Highest resolution up to 1440p (2K), SDR (HDR looks washed out as a
            // wallpaper), then fps, then bitrate. Any
            // codec: AV1 / VP9 / H.264 are all hardware decoded on Apple silicon.
            os("-f"), os("bv*[height<=1440]/b[height<=1440]/bv*/b"),
            os("-S"), os("res:1440,hdr:sdr,fps,vbr,tbr"),
            os("--ffmpeg-location"), ff_dir,
            os("-o"), video_dir.join(format!("{id}.%(ext)s")).into(),
        ];
        match run_pass(&emit, job, "video", &bin, &path, &args, url, if want.audio { (20.0, 98.0) } else { (0.0, 98.0) }) {
            Ok(meta) => {
                let file = file_from(&meta, video_dir.join(format!("{id}.mp4")));
                out["videoFile"] = json!(name_of(&file));
                out["videoHeight"] = meta.get("height").cloned().unwrap_or(Value::Null);
                out["videoCodec"] = meta.get("vcodec").cloned().unwrap_or(Value::Null);
                if !want.audio {
                    out["title"] = meta.get("title").cloned().unwrap_or(Value::Null);
                }
            }
            Err(e) => {
                cleanup(&video_dir, id);
                if e == "Cancelled." || !want.audio {
                    wipe();
                    return Err(e);
                }
                out["videoError"] = json!(e);
            }
        }
    }
    if let Some(s) = CANCELLED.lock().unwrap().as_mut() {
        s.remove(job);
    }
    Ok(out)
}

/// Puts a song's sound into its video, so one file plays both (one clock for the
/// player, the seek bar and the visualiser). `video` is a file in `videos/`,
/// `audio` a file in `audio/`; returns the new file name in `videos/`
/// (`<video stem>-av.mp4`, or `.webm` with Opus when the picture is WebM).
/// The result is cut to the song's length. Picture and AAC sound are copied, not
/// re-encoded, so it takes a second or two.
pub fn merge_av(assets: &Path, video: &str, audio: &str) -> Result<String, String> {
    let ok = |n: &str| !n.is_empty() && !n.contains('/') && !n.contains('\\') && !n.contains("..");
    if !ok(video) || !ok(audio) {
        return Err("Invalid file name.".into());
    }
    let path = search_path();
    let ffmpeg = find("ffmpeg", &path).ok_or("ffmpeg is not installed. In Terminal run: brew install ffmpeg")?;
    let v = assets.join("videos").join(video);
    let a = assets.join("audio").join(audio);
    if !v.is_file() || !a.is_file() {
        return Err("The song's audio or video file is missing.".into());
    }
    let vext = v.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let aext = a.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let webm = vext == "webm";
    let stem = v.file_stem().and_then(|s| s.to_str()).unwrap_or("video").trim_end_matches("-av").to_string();
    let name = format!("{stem}-av.{}", if webm { "webm" } else { "mp4" });
    let out = assets.join("videos").join(&name);
    let tmp = assets.join("videos").join(format!(".{name}.part.{}", if webm { "webm" } else { "mp4" }));
    // song length (ffprobe), so a longer video does not add silence
    let dur = find("ffprobe", &path).and_then(|fp| {
        Command::new(fp).args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(&a)
            .env("PATH", &path).output().ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok())
    });
    let mut cmd = Command::new(&ffmpeg);
    cmd.env("PATH", &path).args(["-y", "-v", "error", "-i"]).arg(&v).arg("-i").arg(&a)
        .args(["-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy"]);
    if webm {
        cmd.args(["-c:a", "libopus", "-b:a", "192k"]);
    } else if matches!(aext.as_str(), "m4a" | "aac" | "mp4") {
        cmd.args(["-c:a", "copy"]);
    } else {
        cmd.args(["-c:a", "aac", "-b:a", "256k"]);
    }
    if let Some(d) = dur {
        cmd.arg("-t").arg(format!("{d:.3}"));
    }
    if !webm {
        cmd.args(["-movflags", "+faststart"]);
    }
    let res = cmd.arg(&tmp).output().map_err(|e| e.to_string())?;
    if !res.status.success() {
        let _ = std::fs::remove_file(&tmp);
        let err = String::from_utf8_lossy(&res.stderr);
        return Err(format!("Could not put the sound into the video: {}", err.lines().last().unwrap_or("ffmpeg failed")));
    }
    std::fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Removes partial files of a failed/cancelled job (`<id>.*`).
fn cleanup(dir: &Path, id: &str) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with(&format!("{id}.")) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Network test: cargo test ytdl -- --ignored --nocapture
    #[test]
    #[ignore]
    fn downloads_short_video() {
        let dir = std::env::temp_dir().join("lockin-ytdl-test");
        let _ = std::fs::remove_dir_all(&dir);
        let n = std::sync::atomic::AtomicUsize::new(0);
        let r = download(|v| { n.fetch_add(1, std::sync::atomic::Ordering::Relaxed); println!("{v}"); }, "t1",
            "https://youtu.be/jNQXAC9IVRw", &dir, "track_test", Want { audio: true, video: true }).unwrap();
        println!("{r}");
        assert_eq!(r["fileName"], "track_test.m4a");
        assert!(dir.join("videos/track_test.mp4").is_file(), "video missing");
        assert!(dir.join("thumbs/track_test.jpg").is_file(), "thumb missing");
        assert!(dir.join("audio/track_test.m4a").metadata().unwrap().len() > 100_000);
        assert!(n.into_inner() > 0);
        let e = download(|_| {}, "t2", "https://www.youtube.com/watch?v=xxxxxxxxxxx", &dir, "bad", Want { audio: true, video: false }).unwrap_err();
        println!("error: {e}");
        assert!(std::fs::read_dir(dir.join("audio")).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().starts_with("bad.")));
    }

    #[test]
    #[ignore]
    fn cancel_cleans_up() {
        let dir = std::env::temp_dir().join("lockin-ytdl-cancel");
        let _ = std::fs::remove_dir_all(&dir);
        let d2 = dir.clone();
        let h = std::thread::spawn(move || download(|_| {}, "c1", "https://www.youtube.com/watch?v=dQw4w9WgXcQ", &d2, "cx", Want { audio: true, video: true }));
        std::thread::sleep(std::time::Duration::from_millis(2500));
        cancel("c1");
        let r = h.join().unwrap();
        println!("{r:?}");
        assert_eq!(r.unwrap_err(), "Cancelled.");
        let left: Vec<_> = std::fs::read_dir(&dir).map(|rd| rd.flatten().map(|f| f.file_name()).collect()).unwrap_or_default();
        println!("left: {left:?}");
    }

    #[test]
    #[ignore]
    fn check_reports_versions() {
        let v = check_update();
        println!("{v}");
        assert_eq!(v["ok"], true);
        assert_eq!(v["method"], "homebrew");
        assert!(!v["latest"].as_str().unwrap().is_empty());
    }
}

#[cfg(test)]
mod meter {
    use super::*;
    #[test]
    fn one_bar_that_never_runs_backwards() {
        let mut m = Meter::new(0.0, 20.0);
        let pct = |v: &Value| v["percent"].as_f64().unwrap();
        let v = m.read("LKP downloading|50|200|NA|1000.5").unwrap();
        assert_eq!((pct(&v), v["speed"].as_f64()), (5.0, Some(1000.5)));
        // an estimate that grows doesn't pull the bar back
        assert_eq!(pct(&m.read("LKP downloading|60|NA|600.0|NA").unwrap()), 5.0);
        // no size at all: the bar waits
        let v = m.read("LKP downloading|1024|NA|NA|NA").unwrap();
        assert_eq!(pct(&v), 5.0); assert!(v["total"].is_null());
        // the end of the song's file is a fifth of the whole job, not all of it
        assert_eq!(pct(&m.read("LKP finished|200|200|NA|NA").unwrap()), 20.0);
        let v = m.read("LKQ started|ExtractAudio").unwrap();
        assert_eq!((v["stage"].as_str(), pct(&v)), (Some("process"), 20.0));
        assert!(m.read("LKQ finished|ExtractAudio").is_none());
        assert!(m.read("[download] something else").is_none());
        // in pieces: the first piece's own size isn't the video's
        let mut m = Meter::new(20.0, 98.0);
        let v = m.read("LKP downloading|1024|NA|1024|NA|0|4").unwrap(); assert_eq!(pct(&v), 20.0); assert!(v["total"].is_null());
        let v = m.read("LKP downloading|1000|NA|4000|NA|1|4").unwrap(); assert_eq!((pct(&v), v["total"].as_f64()), (39.5, Some(4000.0)));
        assert_eq!(pct(&m.read("LKP downloading|1500|NA|4000|NA|1|4").unwrap()), 49.25);
        assert_eq!(pct(&m.read("LKP finished|4000|4000|NA|NA|NA|NA").unwrap()), 98.0);
    }
}
