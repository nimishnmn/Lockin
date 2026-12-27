//! Native music output.
//!
//! WKWebView plays `<audio>` inside Apple's `com.apple.WebKit.GPU` helper, not
//! in Lockin's own process. Two problems follow from that:
//! * screen-share apps that capture "Lockin's audio" hear nothing, because the
//!   sound belongs to the WebKit helper;
//! * the helper opens an output device once and keeps it, so switching the
//!   macOS output (AirPods, speakers, an aggregate device) leaves the music on
//!   the old one.
//!
//! So the webview keeps its `<audio>` elements for timing, events and the
//! visualiser, silences their output, and mirrors play / pause / seek / volume
//! here (`ui/js/features/native-audio.js`). This engine plays the same file in
//! Lockin's own process on the *current default* output device, and reopens
//! the output whenever macOS's default output changes.
//!
//! One thread owns the output stream (cpal streams are not `Send`); commands
//! arrive over a channel. While anything plays, the thread wakes every 1 s
//! to compare the default device; when nothing plays it blocks, and after
//! 10 s of silence it closes the output so the device can sleep.

use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink};
use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Cmd {
    Load { id: String, path: PathBuf },
    Play { id: String, pos: f64 },
    Pause { id: String, pos: f64 },
    Seek { id: String, pos: f64 },
    Volume { id: String, volume: f32 },
    /// The webview's current time while playing: reseek if we drifted.
    Sync { id: String, pos: f64 },
    Unload { id: String },
    /// Stop and drop every voice (the window went to the menu bar).
    StopAll,
    /// Reopen the output as if the default device had changed.
    #[allow(dead_code)]
    Reopen,
    /// The native play position of one voice (None: not loaded / no sink).
    Pos { id: String, reply: Sender<Option<f64>> },
    /// Test hook: reply with (device name, [(id, playing, native pos)]).
    #[allow(dead_code)]
    Probe(Sender<(String, Vec<(String, bool, f64)>)>),
}

static TX: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();

/// Queue a command for the audio thread (started on first use).
pub fn send(cmd: Cmd) {
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel::<Cmd>();
        std::thread::Builder::new()
            .name("lk-audio".into())
            .spawn(move || Engine::default().run(rx))
            .expect("audio thread");
        Mutex::new(tx)
    });
    let _ = tx.lock().unwrap().send(cmd);
}

/// How far the native position may drift from the webview before a reseek.
const DRIFT: f64 = 0.12;
/// On play after a pause, only reseek when the page is this far apart (the
/// page follows our clock, so small gaps are its own lag, not ours).
const RESUME_DRIFT: f64 = 0.35;
const POLL: Duration = Duration::from_millis(1000); // default-device check while playing
const IDLE_CLOSE: Duration = Duration::from_secs(10);

struct Out {
    stream: OutputStream,
    device: String,
}

struct Voice {
    path: PathBuf,
    sink: Option<Sink>,
    playing: bool,
    volume: f32,
    /// Last position the webview told us (used when the sink is rebuilt).
    pos: f64,
}

#[derive(Default)]
struct Engine {
    out: Option<Out>,
    voices: HashMap<String, Voice>,
    idle_since: Option<Instant>,
    /// Last default-device check: at most one per POLL, however many commands arrive.
    checked: Option<Instant>,
}

fn default_device_name() -> Option<String> {
    rodio::cpal::default_host().default_output_device().and_then(|d| d.name().ok())
}

/// The output stopped working by itself.
static BROKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn open_out() -> Option<Out> {
    let dev = rodio::cpal::default_host().default_output_device()?;
    let device = dev.name().unwrap_or_default();
    BROKE.store(false, std::sync::atomic::Ordering::Relaxed);
    let made = OutputStreamBuilder::from_device(dev).and_then(|b| {
        // a phone wakes up less often this way, and music needs no quick reaction
        let b = if crate::os::PHONE { b.with_buffer_size(rodio::cpal::BufferSize::Fixed(4096)) } else { b };
        // unplugged, or handed to other headphones: the next check opens the new one
        b.with_error_callback(|e| { eprintln!("[lk-audio] {e}"); BROKE.store(true, std::sync::atomic::Ordering::Relaxed); }).open_stream_or_fallback()
    });
    match made {
        Ok(mut stream) => {
            stream.log_on_drop(false);
            Some(Out { stream, device })
        }
        Err(e) => {
            eprintln!("[lk-audio] cannot open {device}: {e}");
            None
        }
    }
}

impl Engine {
    fn run(mut self, rx: std::sync::mpsc::Receiver<Cmd>) {
        loop {
            let busy = self.voices.values().any(|v| v.playing) || self.out.is_some();
            let msg = if busy {
                match rx.recv_timeout(POLL) {
                    Ok(m) => Some(m),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match rx.recv() {
                    Ok(m) => Some(m),
                    Err(_) => return,
                }
            };
            if let Some(m) = msg {
                self.handle(m);
            }
            self.tick();
        }
    }

    fn any_playing(&self) -> bool {
        self.voices.values().any(|v| v.playing)
    }

    /// Follow the default device while playing; close the output when idle.
    fn tick(&mut self) {
        if self.any_playing() {
            self.idle_since = None;
            if self.checked.is_some_and(|t| t.elapsed() < POLL) {
                return;
            }
            self.checked = Some(Instant::now());
            let now = default_device_name();
            let changed = match (&self.out, &now) {
                (Some(o), Some(n)) => &o.device != n,
                (None, Some(_)) => true,
                _ => false,
            };
            if changed || BROKE.load(std::sync::atomic::Ordering::Relaxed) {
                self.reopen();
            }
        } else if self.out.is_some() {
            let since = *self.idle_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= IDLE_CLOSE {
                self.close_out();
            }
        }
    }

    /// Drop every sink (remembering positions) and the stream itself.
    fn close_out(&mut self) {
        for v in self.voices.values_mut() {
            if let Some(s) = v.sink.take() {
                if v.playing {
                    v.pos = s.get_pos().as_secs_f64();
                }
                s.stop();
            }
        }
        self.out = None;
        self.idle_since = None;
    }

    /// The default output changed: rebuild on the new device at the same spot.
    fn reopen(&mut self) {
        self.close_out();
        self.out = open_out();
        if let Some(o) = &self.out {
            eprintln!("[lk-audio] output -> {}", o.device);
        }
        let ids: Vec<String> = self.voices.iter().filter(|(_, v)| v.playing).map(|(k, _)| k.clone()).collect();
        for id in ids {
            self.build(&id);
        }
    }

    fn ensure_out(&mut self) -> bool {
        if self.out.is_none() {
            self.out = open_out();
        }
        self.out.is_some()
    }

    /// Make (or remake) a voice's sink at its remembered position.
    fn build(&mut self, id: &str) {
        if !self.ensure_out() {
            return;
        }
        let Some(out) = self.out.as_ref() else { return };
        let Some(v) = self.voices.get_mut(id) else { return };
        if let Some(s) = v.sink.take() {
            s.stop();
        }
        let file = match File::open(&v.path) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("[lk-audio] open {}: {e}", v.path.display());
                return;
            }
        };
        let dec = match Decoder::try_from(file) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[lk-audio] decode {}: {e}", v.path.display());
                return;
            }
        };
        let sink = Sink::connect_new(out.stream.mixer());
        sink.pause();
        sink.set_volume(v.volume);
        sink.append(dec);
        if v.pos > 0.05 {
            let _ = sink.try_seek(Duration::from_secs_f64(v.pos));
        }
        if v.playing {
            sink.play();
        }
        v.sink = Some(sink);
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Load { id, path } => {
                let same = self.voices.get(&id).map(|v| v.path == path).unwrap_or(false);
                if same {
                    return;
                }
                let volume = self.voices.get(&id).map(|v| v.volume).unwrap_or(1.0);
                if let Some(old) = self.voices.remove(&id) {
                    if let Some(s) = old.sink {
                        s.stop();
                    }
                }
                self.voices.insert(id, Voice { path, sink: None, playing: false, volume, pos: 0.0 });
            }
            Cmd::Play { id, pos } => {
                let Some(v) = self.voices.get_mut(&id) else { return };
                v.pos = pos.max(0.0);
                v.playing = true;
                // A sink that ran out (track ended) or none yet: build fresh.
                let rebuild = v.sink.as_ref().map(|s| s.empty()).unwrap_or(true);
                if rebuild {
                    self.build(&id);
                } else if let Some(s) = &v.sink {
                    let at = s.get_pos().as_secs_f64();
                    if (at - v.pos).abs() > RESUME_DRIFT {
                        let _ = s.try_seek(Duration::from_secs_f64(v.pos));
                    }
                    s.play();
                }
                // The output may have been closed while idle, or be on an old device.
                if self.out.is_none() || BROKE.load(std::sync::atomic::Ordering::Relaxed) || default_device_name().as_deref() != self.out.as_ref().map(|o| o.device.as_str()) {
                    self.reopen();
                }
            }
            Cmd::Pause { id, pos } => {
                if let Some(v) = self.voices.get_mut(&id) {
                    v.playing = false;
                    v.pos = pos.max(0.0);
                    if let Some(s) = &v.sink {
                        s.pause();
                    }
                }
            }
            Cmd::Pos { id, reply } => {
                let p = self.voices.get(&id).and_then(|v| v.sink.as_ref()).filter(|s| !s.empty()).map(|s| s.get_pos().as_secs_f64());
                let _ = reply.send(p);
            }
            Cmd::Seek { id, pos } | Cmd::Sync { id, pos } => {
                if let Some(v) = self.voices.get_mut(&id) {
                    v.pos = pos.max(0.0);
                    if let Some(s) = &v.sink {
                        if s.empty() {
                            if v.playing {
                                self.build(&id);
                            }
                        } else if (s.get_pos().as_secs_f64() - v.pos).abs() > DRIFT {
                            let _ = s.try_seek(Duration::from_secs_f64(v.pos));
                        }
                    }
                }
            }
            Cmd::Volume { id, volume } => {
                if let Some(v) = self.voices.get_mut(&id) {
                    v.volume = volume.clamp(0.0, 1.0);
                    if let Some(s) = &v.sink {
                        s.set_volume(v.volume);
                    }
                }
            }
            Cmd::Unload { id } => {
                if let Some(v) = self.voices.remove(&id) {
                    if let Some(s) = v.sink {
                        s.stop();
                    }
                }
            }
            Cmd::StopAll => {
                for (_, v) in self.voices.drain() {
                    if let Some(s) = v.sink {
                        s.stop();
                    }
                }
            }
            Cmd::Reopen => self.reopen(),
            Cmd::Probe(reply) => {
                let dev = self.out.as_ref().map(|o| o.device.clone()).unwrap_or_default();
                let list = self
                    .voices
                    .iter()
                    .map(|(k, v)| (k.clone(), v.playing, v.sink.as_ref().map(|s| s.get_pos().as_secs_f64()).unwrap_or(-1.0)))
                    .collect();
                let _ = reply.send((dev, list));
            }
        }
    }
}

/// rodio's decoder hits `unreachable!` (and with `panic = "abort"` that kills
/// the app) on files symphonia can't open. Run the same probe first, which
/// only returns errors; refuse the file (the webview keeps playing it) if it
/// fails.
/// Ask the engine thread for a voice's play position.
pub fn position(id: String) -> Option<f64> {
    let (tx, rx) = std::sync::mpsc::channel();
    send(Cmd::Pos { id, reply: tx });
    rx.recv_timeout(Duration::from_millis(250)).ok().flatten()
}

pub fn can_decode(path: &std::path::Path) -> bool {
    use symphonia::core::{formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    let Ok(file) = File::open(path) else { return false };
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let opts = FormatOptions { enable_gapless: true, ..Default::default() };
    match symphonia::default::get_probe().format(&hint, mss, &opts, &MetadataOptions::default()) {
        // Same choice rodio makes: the first track with a known codec (in a
        // video file that is its sound track); it must have a decoder too.
        Ok(p) => {
            p.format.default_track().is_some()
                && p.format.tracks().iter().find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL).is_some_and(|t| {
                    symphonia::default::get_codecs().make(&t.codec_params, &Default::default()).is_ok()
                })
        }
        Err(_) => false,
    }
}

/// `asset://localhost/<percent-encoded absolute path>?v=…` (or the
/// `http://asset.localhost/…` form) → the file path. None for other URLs.
pub fn asset_url_to_path(url: &str) -> Option<PathBuf> {
    let rest = url
        .strip_prefix("asset://localhost/")
        .or_else(|| url.strip_prefix("http://asset.localhost/"))
        .or_else(|| url.strip_prefix("https://asset.localhost/"))?;
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let s = String::from_utf8(out).ok()?;
    let s = if s.starts_with('/') { s } else { format!("/{s}") };
    Some(PathBuf::from(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A video file's sound track plays natively; a silent video is refused.
    /// LK_VIDEO_FILE=/path/to/clip.mp4 cargo test video_sound -- --ignored --nocapture
    #[test]
    #[ignore]
    fn video_sound_track() {
        let p = PathBuf::from(std::env::var("LK_VIDEO_FILE").expect("set LK_VIDEO_FILE"));
        assert!(can_decode(&p), "can_decode refused the video");
        let d = Decoder::try_from(File::open(&p).unwrap()).unwrap();
        use rodio::Source;
        println!("channels {} rate {} total {:?}", d.channels(), d.sample_rate(), d.total_duration());
        if let Ok(silent) = std::env::var("LK_SILENT_FILE") {
            assert!(!can_decode(std::path::Path::new(&silent)), "silent video should be refused");
        }
    }

    #[test]
    fn decodes_asset_urls() {
        assert_eq!(
            asset_url_to_path("asset://localhost/%2FUsers%2Fme%2FLockin%20Data%2Fassets%2Faudio%2Ft1.m4a?v=3"),
            Some(PathBuf::from("/Users/me/Lockin Data/assets/audio/t1.m4a"))
        );
        assert_eq!(
            asset_url_to_path("http://asset.localhost/%2Fa%2Fb.mp3"),
            Some(PathBuf::from("/a/b.mp3"))
        );
        assert_eq!(asset_url_to_path("https://example.com/a.mp3"), None);
        assert_eq!(asset_url_to_path("asset://localhost/%2Fa%2"), None);
    }

    /// Plays a real file on the default output for a few seconds.
    /// `LK_AUDIO_FILE=/path/song.m4a cargo test --lib audio -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn plays_on_default_output() {
        let path = PathBuf::from(std::env::var("LK_AUDIO_FILE").expect("LK_AUDIO_FILE"));
        send(Cmd::Load { id: "t".into(), path });
        send(Cmd::Volume { id: "t".into(), volume: 0.25 });
        send(Cmd::Play { id: "t".into(), pos: 30.0 });
        std::thread::sleep(Duration::from_secs(3));
        let (tx, rx) = channel();
        send(Cmd::Probe(tx));
        let (dev, voices) = rx.recv().unwrap();
        println!("device={dev} voices={voices:?}");
        assert!(!dev.is_empty());
        let (_, playing, pos) = &voices[0];
        assert!(*playing);
        assert!((*pos - 33.0).abs() < 0.6, "pos {pos}");
        send(Cmd::Seek { id: "t".into(), pos: 60.0 });
        std::thread::sleep(Duration::from_millis(1500));
        let (tx, rx) = channel();
        send(Cmd::Probe(tx));
        let (_, voices) = rx.recv().unwrap();
        println!("after seek {voices:?}");
        assert!((voices[0].2 - 61.5).abs() < 0.6);
        // Device switch: the output is rebuilt and the song carries on.
        send(Cmd::Reopen);
        std::thread::sleep(Duration::from_millis(1000));
        let (tx, rx) = channel();
        send(Cmd::Probe(tx));
        let (_, voices) = rx.recv().unwrap();
        println!("after reopen {voices:?}");
        assert!(voices[0].1 && (voices[0].2 - 62.5).abs() < 0.6);
        send(Cmd::Pause { id: "t".into(), pos: 62.5 });
    }
}
