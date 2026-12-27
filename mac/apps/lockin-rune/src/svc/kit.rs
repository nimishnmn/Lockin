//! Finds yt-dlp and what it needs: ffmpeg, and a JavaScript runtime for YouTube.
//! * Mac: the user's own (Homebrew, pip…); an app opened from Finder gets a bare PATH, so the usual folders are looked in too.
//! * Windows: kept in the app's own folder, fetched from their makers the first time a link is downloaded.
//! * Android: inside the app itself, unpacked the first time.

use serde_json::{Value, json};
use std::{ffi::OsString, path::PathBuf, process::Command};

pub struct Kit { yt: Vec<OsString>, pub ffmpeg: PathBuf, pub ffprobe: Option<PathBuf>, env: Vec<(&'static str, OsString)>, more: Vec<OsString> }
impl Kit {
    pub fn run(&self, bin: impl AsRef<std::ffi::OsStr>) -> Command { let mut c = crate::os::quiet(bin); c.envs(self.env.iter().map(|(k, v)| (k, v))); c }
    pub fn yt(&self) -> Command { let mut c = self.run(&self.yt[0]); c.args(&self.yt[1..]).args(&self.more); c }
    pub fn version(&self) -> String { self.yt().arg("--version").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default() }
}
/// YouTube often changes and an old yt-dlp then fails, so the app's own copy is renewed before a download, at most every two weeks.
#[cfg(not(target_os = "macos"))]
fn freshen(k: &Kit, stamp: PathBuf, emit: &impl Fn(Value)) {
    const EVERY: u64 = 14 * 86_400;
    if std::fs::metadata(&stamp).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().map_or(true, |e| e.as_secs() < EVERY)) { return; }
    emit(json!({"part": "tools", "stage": "process", "percent": 0.0}));
    // (when it can't be renewed, the copy that is here still gets its try)
    let ok = k.yt().args(["--socket-timeout", "8", "-U"]).output().is_ok_and(|o| o.status.success());
    if ok { let _ = std::fs::write(&stamp, "ok"); }
}
pub use imp::{fetch, find, prepare, update};

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::{io::Read, path::Path};
    const EXTRA_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"];

    fn search_path() -> String {
        let mut dirs: Vec<String> = EXTRA_DIRS.iter().map(|s| s.to_string()).collect();
        let home = crate::os::home();
        dirs.push(home.join(".local/bin").to_string_lossy().into());
        dirs.push(home.join(".deno/bin").to_string_lossy().into());
        // pip --user installs (any Python version)
        if let Ok(rd) = std::fs::read_dir(home.join("Library/Python")) { dirs.extend(rd.flatten().map(|e| e.path().join("bin").to_string_lossy().into_owned())); }
        if let Ok(p) = std::env::var("PATH") { dirs.extend(p.split(':').map(String::from)); }
        dirs.push("/usr/bin".into());
        dirs.push("/bin".into());
        dirs.dedup();
        dirs.join(":")
    }
    fn look(bin: &str, path: &str) -> Option<PathBuf> { path.split(':').map(|d| Path::new(d).join(bin)).find(|p| p.is_file()) }

    pub fn find() -> Result<Kit, String> {
        let path = search_path();
        let yt = look("yt-dlp", &path).ok_or("yt-dlp is not installed. In Terminal run: brew install yt-dlp ffmpeg")?;
        let ffmpeg = look("ffmpeg", &path).ok_or("ffmpeg is not installed (yt-dlp needs it). In Terminal run: brew install ffmpeg")?;
        Ok(Kit { yt: vec![yt.into()], ffmpeg, ffprobe: look("ffprobe", &path), env: vec![("PATH", path.into())], more: vec![] })
    }
    pub fn prepare(_: &impl Fn(Value), _: &impl Fn() -> bool) -> Result<Kit, String> { find() }
    pub fn fetch(url: &str) -> Option<Vec<u8>> { Command::new("/usr/bin/curl").args(["-fsSL", "-m", "8", url]).output().ok().filter(|o| o.status.success()).map(|o| o.stdout) }

    /// The update that fits how yt-dlp was installed.
    pub fn update(k: &Kit) -> Command {
        let path = search_path();
        let bin = PathBuf::from(&k.yt[0]);
        let real = std::fs::canonicalize(&bin).unwrap_or(bin);
        let rs = real.to_string_lossy().to_string();
        if rs.contains("/Cellar/") {
            let brew = Path::new(rs.split("/Cellar/").next().unwrap_or("/opt/homebrew")).join("bin/brew");
            if let Some(b) = Some(brew).filter(|b| b.is_file()).or_else(|| look("brew", &path)) {
                let mut c = k.run(b);
                c.args(["upgrade", "yt-dlp"]).env("HOMEBREW_NO_INSTALLED_DEPENDENTS_CHECK", "1").env("HOMEBREW_NO_ENV_HINTS", "1");
                return c;
            }
        }
        if rs.contains("/pipx/") && let Some(p) = look("pipx", &path) { let mut c = k.run(p); c.args(["upgrade", "yt-dlp"]); return c; }
        // a Python script: its first line names the interpreter
        let mut head = [0u8; 256];
        let n = std::fs::File::open(&real).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
        if let Some(py) = String::from_utf8_lossy(&head[..n]).strip_prefix("#!").and_then(|h| h.lines().next()).and_then(|l| l.split_whitespace().next()).filter(|p| p.contains("python")) {
            let mut c = k.run(py); c.args(["-m", "pip", "install", "-U", "yt-dlp"]); return c;
        }
        let mut c = k.yt(); c.arg("-U"); c
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::{io::Read, path::Path, time::Duration};
    /// (what it is, where from, its rough size, the file inside, or none for a plain program)
    const PARTS: [(&str, &str, f64, &str); 3] = [
        ("yt-dlp.exe", "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe", 24e6, ""),
        ("deno.exe", "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip", 45e6, "deno.exe"),
        ("ffmpeg.exe", "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl-shared.zip", 95e6, "bin/"),
    ];
    fn dir() -> PathBuf { crate::os::cache().join("bin") }
    fn curl() -> Command { crate::os::quiet(Path::new(&std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32\\curl.exe")) }

    pub fn find() -> Result<Kit, String> {
        let d = dir();
        if PARTS.iter().any(|p| !d.join(p.0).is_file()) { return Err("The downloader isn't here yet. It's fetched with your first download.".into()); }
        let mut path = d.clone().into_os_string();
        if let Some(p) = std::env::var_os("PATH") { path.push(";"); path.push(p); }
        // (Python writes in the PC's own code page unless told otherwise)
        Ok(Kit { yt: vec![d.join("yt-dlp.exe").into()], ffmpeg: d.join("ffmpeg.exe"), ffprobe: Some(d.join("ffprobe.exe")), env: vec![("PATH", path), ("PYTHONIOENCODING", "utf-8".into()), ("PYTHONUTF8", "1".into())], more: vec![] })
    }
    pub fn fetch(url: &str) -> Option<Vec<u8>> { curl().args(["-fsSL", "-m", "8", url]).output().ok().filter(|o| o.status.success()).map(|o| o.stdout) }
    /// Gets whatever is missing, saying how far along it is.
    pub fn prepare(emit: &impl Fn(Value), stop: &impl Fn() -> bool) -> Result<Kit, String> {
        if let Ok(k) = find() { freshen(&k, dir().join("fresh"), emit); return Ok(k); }
        let d = dir();
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let need: Vec<_> = PARTS.iter().filter(|p| !d.join(p.0).is_file()).collect();
        let all: f64 = need.iter().map(|p| p.2).sum();
        let mut before = 0.0;
        for (name, url, size, inside) in need {
            let part = d.join(format!("{name}.part"));
            let _ = std::fs::remove_file(&part);
            let mut c = curl().args(["-fsSL", "--retry", "3", "--connect-timeout", "20", "-o"]).arg(&part).arg(url).spawn().map_err(|e| format!("Could not start the download: {e}"))?;
            let ok = loop {
                if stop() { let _ = c.kill(); let _ = c.wait(); let _ = std::fs::remove_file(&part); return Err("Cancelled.".into()); }
                if let Some(s) = c.try_wait().map_err(|e| e.to_string())? { break s.success(); }
                let got = before + std::fs::metadata(&part).map_or(0.0, |m| m.len() as f64).min(*size);
                emit(json!({"part": "tools", "stage": "download", "percent": got / all * 100.0, "got": got, "total": all}));
                std::thread::sleep(Duration::from_millis(150));
            };
            if !ok { let _ = std::fs::remove_file(&part); return Err("The downloader couldn't be fetched. Check your internet and try again.".into()); }
            before += size;
            emit(json!({"part": "tools", "stage": "process", "percent": before / all * 100.0}));
            let r = if inside.is_empty() { std::fs::rename(&part, d.join(name)).map_err(|e| e.to_string()) } else { unpack(&part, inside, &d, name) };
            let _ = std::fs::remove_file(&part);
            r?;
        }
        let _ = std::fs::write(d.join("fresh"), "ok");
        find()
    }
    /// Takes the programs out of a zip. The one looked for goes last, so half an unpacking never counts as done.
    fn unpack(zip: &Path, inside: &str, d: &Path, last: &str) -> Result<(), String> {
        let mut a = zip::ZipArchive::new(std::fs::File::open(zip).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let mut files: Vec<(usize, String)> = (0..a.len()).filter_map(|i| { let n = a.by_index(i).ok()?.name().replace('\\', "/"); let f = n.rsplit('/').next()?.to_string(); (n.contains(inside) && (f.ends_with(".exe") || f.ends_with(".dll")) && f != "ffplay.exe").then_some((i, f)) }).collect();
        files.sort_by_key(|(_, f)| f == last);
        for (i, f) in files {
            let mut b = Vec::new();
            a.by_index(i).map_err(|e| e.to_string())?.read_to_end(&mut b).map_err(|e| e.to_string())?;
            std::fs::write(d.join(f), b).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn update(k: &Kit) -> Command { let mut c = k.yt(); c.arg("-U"); c }
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;
    use std::{fs, os::unix::fs::symlink, sync::Mutex};
    /// Changes when the parts inside the app do.
    const PACK: &str = "0.18.1";
    fn root() -> PathBuf { crate::os::roots().0.join("tools") }

    pub fn find() -> Result<Kit, String> {
        // unpacking takes a few seconds, once
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (r, libs) = (root(), crate::os::lib_dir().ok_or("The downloader isn't ready yet.")?);
        let oops = |e: std::io::Error| format!("The downloader couldn't be unpacked: {e}");
        if fs::read_to_string(r.join("pack")).ok().as_deref() != Some(PACK) {
            let _ = fs::remove_dir_all(&r);
            for (zip, to) in [("libpython.zip.so", "python"), ("libffmpeg.zip.so", "ffmpeg")] {
                fs::create_dir_all(r.join(to)).map_err(oops)?;
                zip::ZipArchive::new(fs::File::open(libs.join(zip)).map_err(oops)?).and_then(|mut z| z.extract(r.join(to))).map_err(|e| format!("The downloader couldn't be unpacked: {e}"))?;
            }
            fs::write(r.join("yt-dlp"), include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/android/parts/ytdlp"))).map_err(oops)?;
            fs::write(r.join("pack"), PACK).map_err(oops)?;
        }
        // the app's folder moves with every update, so these links are made anew
        let bin = r.join("bin");
        let _ = fs::remove_dir_all(&bin);
        fs::create_dir_all(&bin).map_err(oops)?;
        for (n, so) in [("python3", "libpython.so"), ("ffmpeg", "libffmpeg.so"), ("ffprobe", "libffprobe.so"), ("qjs", "libqjs.so")] { symlink(libs.join(so), bin.join(n)).map_err(oops)?; }
        let py = r.join("python/usr");
        let mut lib = py.join("lib").into_os_string();
        lib.push(":"); lib.push(r.join("ffmpeg/usr/lib"));
        let mut path = bin.clone().into_os_string();
        path.push(":/system/bin");
        let env = vec![("LD_LIBRARY_PATH", lib), ("PATH", path), ("PYTHONHOME", py.clone().into()), ("SSL_CERT_FILE", py.join("etc/tls/cert.pem").into()), ("HOME", r.clone().into()), ("TMPDIR", std::env::temp_dir().into()), ("XDG_CACHE_HOME", r.join("cache").into())];
        let mut js = OsString::from("quickjs:");
        js.push(bin.join("qjs"));
        Ok(Kit { yt: vec![bin.join("python3").into(), r.join("yt-dlp").into()], ffmpeg: bin.join("ffmpeg"), ffprobe: Some(bin.join("ffprobe")), env, more: vec!["--js-runtimes".into(), js] })
    }
    pub fn prepare(emit: &impl Fn(Value), _: &impl Fn() -> bool) -> Result<Kit, String> {
        if !root().join("pack").exists() { emit(json!({"part": "tools", "stage": "process", "percent": 0.0})); }
        let k = find()?;
        freshen(&k, root().join("fresh"), emit);
        Ok(k)
    }
    pub fn fetch(url: &str) -> Option<Vec<u8>> {
        let k = find().ok()?;
        k.run(&k.yt[0]).args(["-c", "import sys,urllib.request;sys.stdout.buffer.write(urllib.request.urlopen(urllib.request.Request(sys.argv[1],headers={'User-Agent':'Mozilla/5.0'}),timeout=8).read())", url]).output().ok().filter(|o| o.status.success()).map(|o| o.stdout)
    }
    pub fn update(k: &Kit) -> Command { let mut c = k.yt(); c.arg("-U"); c }
}
