//! The music visualiser. Its own thread reads the playing song 60 times a second, turns it into
//! bars, and writes the finished drawing into a Rune live shape: the window repaints that one
//! node and never rebuilds a view for it. The analysis is Lockin's, number for number.

use rune::{Color, ShapeGradient as Gradient, LineCap, LiveShape, Path, Shape};
use serde_json::{Value, json};
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Presets: id, label, own controls (key, label, min, max, step, unit), their defaults.
pub struct Style { pub id: &'static str, pub name: &'static str, pub peaks: bool, pub ring: bool, pub ctl: &'static [(&'static str, &'static str, f64, f64, f64, &'static str)], pub def: &'static [(&'static str, f64)] }
pub const STYLES: [Style; 16] = [
    Style { id: "bars", name: "Bars", peaks: true, ring: false, ctl: &[("width", "Bar width", 20., 95., 1., "%"), ("round", "Corner roundness", 0., 12., 1., " px")], def: &[("width", 62.), ("round", 4.)] },
    Style { id: "mirror", name: "Mirror", peaks: true, ring: false, ctl: &[("center", "Centre line", 10., 90., 1., "%"), ("reflect", "Lower half", 0., 100., 5., "%"), ("width", "Bar width", 20., 95., 1., "%"), ("round", "Corner roundness", 0., 12., 1., " px")], def: &[("width", 62.), ("center", 50.), ("reflect", 60.), ("round", 4.)] },
    Style { id: "wave", name: "Wave", peaks: false, ring: false, ctl: &[("line", "Line width", 1., 10., 0.5, " px"), ("fill", "Fill", 0., 100., 5., "%")], def: &[("line", 3.), ("fill", 45.), ("mirror", 0.)] },
    Style { id: "led", name: "LED", peaks: true, ring: false, ctl: &[("seg", "Block size", 3., 20., 1., " px"), ("gap", "Block gap", 1., 8., 1., " px"), ("width", "Bar width", 30., 95., 1., "%")], def: &[("width", 72.), ("seg", 7.), ("gap", 3.)] },
    Style { id: "ribbon", name: "Ribbons", peaks: false, ring: false, ctl: &[("layers", "Ribbons", 1., 6., 1., ""), ("thick", "Thickness", 1., 8., 0.5, " px"), ("flow", "Flow speed", 0., 100., 5., "%")], def: &[("layers", 3.), ("thick", 3.), ("flow", 50.)] },
    Style { id: "radial", name: "Radial", peaks: false, ring: true, ctl: &[("inner", "Centre size", 15., 60., 1., "%"), ("len", "Bar length", 20., 200., 5., "%"), ("thick", "Bar thickness", 15., 100., 5., "%"), ("spin", "Spin", 0., 100., 5., "%"), ("x", "Left / right", 0., 100., 1., "%"), ("y", "Up / down", 0., 100., 1., "%"), ("s", "Size", 8., 140., 1., "%")], def: &[("x", 50.), ("y", 50.), ("s", 60.), ("inner", 34.), ("len", 100.), ("thick", 55.), ("spin", 0.)] },
    Style { id: "trap", name: "Trap", peaks: false, ring: true, ctl: &[("zoom", "Bass zoom", 0., 60., 1., "%"), ("reach", "Reach", 40., 200., 5., "%"), ("thr", "Threshold", 0., 100., 1., "%"), ("mix", "Follow all sound", 0., 1., 0.05, ""), ("x", "Left / right", 0., 100., 1., "%"), ("y", "Up / down", 0., 100., 1., "%"), ("s", "Size", 8., 140., 1., "%")], def: &[("x", 50.), ("y", 50.), ("s", 46.), ("mix", 0.35), ("thr", 58.), ("zoom", 30.), ("reach", 105.), ("accent", 0.)] },
    Style { id: "twin", name: "Twin", peaks: false, ring: false, ctl: &[("top", "Top half", 10., 100., 5., "%"), ("width", "Bar width", 20., 95., 1., "%"), ("round", "Corner roundness", 0., 12., 1., " px")], def: &[("top", 70.), ("width", 62.), ("round", 4.)] },
    Style { id: "pills", name: "Capsules", peaks: false, ring: false, ctl: &[("center", "Up / down", 10., 90., 1., "%"), ("width", "Thickness", 15., 90., 1., "%"), ("spread", "Spread", 30., 100., 5., "%")], def: &[("center", 62.), ("width", 46.), ("spread", 70.)] },
    Style { id: "dots", name: "Dots", peaks: false, ring: false, ctl: &[("size", "Dot size", 20., 95., 1., "%"), ("rest", "Resting dots", 0., 40., 2., "%")], def: &[("size", 58.), ("rest", 10.)] },
    Style { id: "scope", name: "Scope", peaks: false, ring: false, ctl: &[("line", "Line width", 1., 10., 0.5, " px"), ("center", "Up / down", 10., 90., 1., "%"), ("echo", "Echoes", 0., 6., 1., "")], def: &[("line", 3.), ("center", 60.), ("echo", 3.)] },
    Style { id: "terrain", name: "Terrain", peaks: false, ring: false, ctl: &[("rows", "Lines", 6., 24., 1., ""), ("line", "Line width", 1., 5., 0.5, " px"), ("deep", "Depth", 10., 60., 2., "%")], def: &[("rows", 14.), ("line", 2.), ("deep", 34.)] },
    Style { id: "edges", name: "Edge light", peaks: false, ring: false, ctl: &[("deep", "Depth", 4., 40., 1., "%"), ("base", "Resting light", 0., 60., 5., "%")], def: &[("deep", 16.), ("base", 10.)] },
    Style { id: "sparks", name: "Sparks", peaks: false, ring: false, ctl: &[("count", "Sparks", 10., 120., 5., ""), ("fly", "Throw", 20., 200., 5., "%"), ("width", "Bar width", 20., 95., 1., "%")], def: &[("count", 50.), ("fly", 100.), ("width", 62.)] },
    Style { id: "halo", name: "Halo", peaks: false, ring: true, ctl: &[("inner", "Centre size", 15., 80., 1., "%"), ("wob", "Wobble", 20., 200., 5., "%"), ("line", "Line width", 1., 10., 0.5, " px"), ("rings", "Lines", 1., 5., 1., ""), ("x", "Left / right", 0., 100., 1., "%"), ("y", "Up / down", 0., 100., 1., "%"), ("s", "Size", 8., 140., 1., "%")], def: &[("x", 50.), ("y", 50.), ("s", 60.), ("inner", 52.), ("wob", 100.), ("line", 3.), ("rings", 3.)] },
    Style { id: "shock", name: "Shockwave", peaks: false, ring: true, ctl: &[("inner", "Centre size", 10., 70., 1., "%"), ("far", "Reach", 50., 300., 10., "%"), ("line", "Ring width", 1., 14., 0.5, " px"), ("zoom", "Hit zoom", 0., 60., 1., "%"), ("x", "Left / right", 0., 100., 1., "%"), ("y", "Up / down", 0., 100., 1., "%"), ("s", "Size", 8., 140., 1., "%")], def: &[("x", 50.), ("y", 50.), ("s", 60.), ("inner", 34.), ("far", 150.), ("line", 5.), ("zoom", 22.)] },
];
/// Shared controls: key, label, min, max, step, unit.
pub const SHARED: [(&str, &str, f64, f64, f64, &str); 9] = [("height", "Height", 5., 100., 1., "%"), ("boost", "Boost", 0., 400., 5., "%"), ("bass", "Bass boost", 1., 6., 0.1, "×"), ("bars", "Bars", 16., 256., 4., ""), ("punch", "Punch", 0., 300., 5., "%"), ("steady", "Steady level", 20., 100., 5., "%"), ("smooth", "Smoothness", 0., 100., 5., "%"), ("opacity", "Opacity", 10., 100., 1., "%"), ("delay", "Visual delay", 0., 400., 5., " ms")];
pub const EFFECTS: [(&str, &str); 6] = [("none", "None"), ("glow", "Glow"), ("neon", "Neon"), ("trails", "Trails"), ("split", "Split"), ("peaks", "Peaks")];
pub fn style(id: &str) -> &'static Style { STYLES.iter().find(|s| s.id == id).unwrap_or(&STYLES[0]) }
/// The beat engines' own sliders, shown in place of the classic beat controls while one is on.
pub const ENGINE: [(&str, &str, f64, f64, f64, &str); 3] = [("hitp", "Hit power", 0., 250., 5., "%"), ("sens", "Sensitivity", 0., 100., 5., "%"), ("vox", "Voice reaction", 0., 200., 5., "%")];
/// Classic beat controls a beat engine replaces.
pub fn classic(key: &str) -> bool { matches!(key, "punch" | "steady") }
/// Which shared sliders a preset uses.
pub fn uses(id: &str, key: &str) -> bool { match id { "ribbon" => key != "bars", "radial" => key != "height", "trap" => matches!(key, "boost" | "opacity" | "delay"), "halo" | "shock" => !matches!(key, "height" | "bars"), "scope" | "terrain" | "edges" => key != "bars", _ => true } }
pub fn defaults() -> Value { json!({"on": true, "height": 30, "bars": 48, "opacity": 85, "layer": "back", "delay": 0, "boost": 100, "bass": 2, "smooth": 60, "punch": 100, "steady": 70, "fx": "none", "style": "bars", "engine": "off", "hitp": 100, "sens": 60, "vox": 100, "ps": {}}) }

/// Settings for one moment: the saved options plus what is playing.
#[derive(Clone, Debug)]
pub struct Cfg {
    pub active: bool, style: String, fx: String, height: f64, bars: f64, opacity: f64, delay: f64, boost: f64, bass: f64, smooth: f64, punch: f64, steady: f64, engine: String, hitp: f64, sens: f64, vox: f64,
    ps: Value, c0: Color, c1: Color, audio: Option<String>, voice: Option<String>, playing: bool, audible: bool, ring_img: bool, tone: bool,
}
fn num(v: &Value, k: &str, d: f64) -> f64 { v[k].as_f64().unwrap_or(d) }
impl Cfg {
    pub fn new(o: &Value, c0: Color, c1: Color, audio: Option<String>, voice: Option<String>, playing: bool, audible: bool, active: bool) -> Cfg {
        let st = |k: &str, d: &str| o[k].as_str().unwrap_or(d).to_string();
        let id = st("style", "bars");
        Cfg { active: active && o["on"] != json!(false), fx: st("fx", "none"), height: num(o, "height", 30.), bars: num(o, "bars", 48.), opacity: num(o, "opacity", 85.), delay: num(o, "delay", 0.),
            boost: num(o, "boost", 100.), bass: num(o, "bass", 2.), smooth: num(o, "smooth", 60.), punch: num(o, "punch", 100.), steady: num(o, "steady", 70.), engine: Some(st("engine", "off")).filter(|e| crate::beats::ENGINES.iter().any(|x| x.0 == e)).unwrap_or("off".into()), hitp: num(o, "hitp", 100.), sens: num(o, "sens", 60.), vox: num(o, "vox", 100.),
            ring_img: o["ps"][&id]["img"].as_str().is_some_and(|s| !s.is_empty()), ps: o["ps"][&id].clone(), tone: o["color"] == "sound", style: id, c0, c1, audio, voice, playing, audible }
    }
    /// A preset's own setting, or its default.
    fn p(&self, k: &str, d: f64) -> f64 { num(&self.ps, k, style(&self.style).def.iter().find(|x| x.0 == k).map_or(d, |x| x.1)) }
    fn beat(&self) -> bool { self.engine != "off" }
    fn ring(&self) -> bool { style(&self.style).ring }
    fn n_bars(&self) -> usize { self.bars.round().clamp(16.0, 256.0) as usize }
    fn overall(&self) -> f64 { self.boost.clamp(0.0, 400.0) / 100.0 }
    fn top_v(&self) -> f64 { HEAD.max(self.bass.clamp(1.0, 6.0)) }
}

// ───────────────────────── the song's samples ─────────────────────────
pub(crate) const RATE: f64 = 32000.0;
const N: usize = 2048;
pub(crate) const NB: usize = 48;
const HEAD: f64 = 2.0;

struct Pcm {
    path: String,
    data: Vec<i16>,
}

/// Decode a file to mono 32 kHz (linear resampling), like the page's OfflineAudioContext.
/// Where the wallpaper film is, for the visualiser when it follows the film's own sound.
static WALL: Mutex<Option<(f64, f64, Instant)>> = Mutex::new(None);
pub fn wall_clock(at: f64, dur: f64) { *WALL.lock().unwrap() = Some((at, dur, Instant::now())); }
fn wall_now() -> Option<f64> { WALL.lock().unwrap().filter(|x| x.2.elapsed() < Duration::from_secs(3)).map(|(p, d, at)| { let x = p + at.elapsed().as_secs_f64(); if d > 1.0 { x % d } else { x } }) }

/// The song as quiet mono samples. What rodio can't read (films, Opus) goes through macOS first.
pub(crate) fn decode(path: &str) -> Option<Vec<i16>> {
    if let Some(v) = decode_file(path) { return Some(v); }
    let out = std::env::temp_dir().join(format!("lockin2-viz-{}.wav", std::process::id()));
    let ok = std::process::Command::new("/usr/bin/afconvert").arg(path).args(["-d", "LEI16@32000", "-c", "1", "-f", "WAVE"]).arg(&out).output().is_ok_and(|o| o.status.success());
    let v = if ok { decode_file(&out.to_string_lossy()) } else { None };
    let _ = std::fs::remove_file(&out);
    v
}
fn decode_file(path: &str) -> Option<Vec<i16>> {
    use rodio::Source;
    let f = std::fs::File::open(path).ok()?;
    let dec = rodio::Decoder::try_from(f).ok()?;
    let ch = dec.channels().max(1) as usize;
    let sr = dec.sample_rate() as f64;
    let mut mono: Vec<f32> = Vec::new();
    let mut acc = 0.0f32;
    let mut i = 0usize;
    for s in dec {
        acc += s;
        i += 1;
        if i == ch {
            mono.push(acc / ch as f32);
            acc = 0.0;
            i = 0;
        }
    }
    if mono.is_empty() {
        return None;
    }
    let step = sr / RATE;
    let n = (mono.len() as f64 / step).floor() as usize;
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let x = k as f64 * step;
        let a = x.floor() as usize;
        let t = (x - a as f64) as f32;
        let v = mono[a] * (1.0 - t) + mono.get(a + 1).copied().unwrap_or(mono[a]) * t;
        out.push((v.clamp(-1.0, 1.0) * 32767.0) as i16);
    }
    Some(out)
}

// ───────────────────────── analysis (viz-cava.js, ported) ─────────────────────────
pub(crate) struct Fft {
    win: Vec<f32>,
    rev: Vec<usize>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    spec: Vec<f32>,
}
impl Fft {
    pub fn new() -> Fft {
        let mut win = vec![0.0; N];
        let mut rev = vec![0; N];
        let pi = std::f64::consts::PI;
        for i in 0..N {
            let x = i as f64 / N as f64;
            win[i] = (0.42 - 0.5 * (2.0 * pi * x).cos() + 0.08 * (4.0 * pi * x).cos()) as f32;
            let (mut r, mut j, mut b) = (0usize, i, 1usize);
            while b < N {
                r = (r << 1) | (j & 1);
                j >>= 1;
                b <<= 1;
            }
            rev[i] = r;
        }
        let cos = (0..N / 2).map(|i| (-2.0 * pi * i as f64 / N as f64).cos() as f32).collect();
        let sin = (0..N / 2).map(|i| (-2.0 * pi * i as f64 / N as f64).sin() as f32).collect();
        Fft { win, rev, cos, sin, re: vec![0.0; N], im: vec![0.0; N], spec: vec![0.0; N / 2] }
    }
    /// |X|/N of the 2048 samples ending at `t` seconds; false if there is no sound there.
    fn at(&mut self, d: &[i16], t: f64) -> bool {
        let end = (t * RATE).floor() as i64;
        let start = end - N as i64;
        if end <= 0 || start >= d.len() as i64 {
            return false;
        }
        for i in 0..N {
            let k = start + i as i64;
            let v = if k >= 0 && (k as usize) < d.len() { d[k as usize] as f32 / 32767.0 } else { 0.0 };
            self.re[self.rev[i]] = v * self.win[i];
            self.im[i] = 0.0;
        }
        self.run();
        for k in 0..N / 2 {
            self.spec[k] = self.re[k].hypot(self.im[k]) / N as f32;
        }
        true
    }
    pub fn half(&self) -> usize { N / 2 }
    /// The power at each pitch for two stretches of the song at once (one rides in the imaginary part).
    pub fn pair(&mut self, d: &[i16], a: i64, b: i64, win: &[f32], out: &mut [Vec<f32>; 2]) {
        let get = |k: i64| if k >= 0 { d.get(k as usize).map_or(0.0, |v| *v as f32 / 32767.0) } else { 0.0 };
        for i in 0..N {
            let w = win.get(i).copied().unwrap_or(0.0);
            let r = self.rev[i];
            (self.re[r], self.im[r]) = if w == 0.0 { (0.0, 0.0) } else { (get(a + i as i64) * w, get(b + i as i64) * w) };
        }
        self.run();
        let s = 1.0 / (win.len() as f32 * win.len() as f32);
        for k in 1..N / 2 {
            let (r, i, r2, i2) = (self.re[k], self.im[k], self.re[N - k], self.im[N - k]);
            out[0][k] = ((r + r2).powi(2) + (i - i2).powi(2)) * 0.25 * s;
            out[1][k] = ((r - r2).powi(2) + (i + i2).powi(2)) * 0.25 * s;
        }
    }
    fn run(&mut self) {
        let mut size = 2;
        while size <= N {
            let half = size >> 1;
            let step = N / size;
            let mut i = 0;
            while i < N {
                let mut k = 0;
                for j in 0..half {
                    let a = i + j;
                    let b = a + half;
                    let tr = self.re[b] * self.cos[k] - self.im[b] * self.sin[k];
                    let ti = self.re[b] * self.sin[k] + self.im[b] * self.cos[k];
                    self.re[b] = self.re[a] - tr;
                    self.im[b] = self.im[a] - ti;
                    self.re[a] += tr;
                    self.im[a] += ti;
                    k += step;
                }
                i += size;
            }
            size <<= 1;
        }
    }
}

struct Ana {
    fft: Fft,
    edges: Vec<usize>,
    mem: [f64; NB],
    disp: [f64; NB],
    vel: [f64; NB],
    raw: [f64; NB],
    mag: [f64; NB],
    fast: [f64; NB],
    slow: [f64; NB],
    env: [f64; NB],
    gain: f64,
    boost: [f64; NB],
    boost_for: (f64, usize),
    // Trap
    tv: [f64; 72],
    traw: [f64; 72],
    tref: Option<f64>,
    bref: Option<f64>,
    tz: f64,
    tlive: bool,
    /// How hard the current hit still rings, and a count that goes up with each new one.
    hit: f64,
    hits: u64,
    last: u64,
    quiet: u32,
    /// The sound wave itself, for the presets that draw it.
    wave: [f64; 200],
}
impl Ana {
    fn new() -> Ana {
        let hz = RATE / N as f64;
        let top = ((16000.0 / hz).round() as usize).min(N / 2 - 1);
        let mut edges = vec![0usize; NB + 1]; // like the page: neighbouring low bands may share a bin
        for k in 0..=NB {
            edges[k] = ((30.0 * (16000.0f64 / 30.0).powf(k as f64 / NB as f64) / hz).round() as usize).clamp(1, top);
        }
        Ana {
            fft: Fft::new(),
            edges,
            mem: [0.0; NB],
            disp: [0.0; NB],
            vel: [0.0; NB],
            raw: [0.0; NB],
            mag: [0.0; NB],
            fast: [0.0; NB],
            slow: [0.0; NB],
            env: [0.0; NB],
            gain: 1.0,
            boost: [1.0; NB],
            boost_for: (0.0, 0),
            tv: [0.0; 72],
            traw: [0.0; 72],
            tref: None,
            bref: None,
            tz: 0.0,
            tlive: false,
            hit: 0.0,
            hits: 0,
            last: 0,
            quiet: 0,
            wave: [0.0; 200],
        }
    }
    fn bass_curve(&mut self, c: &Cfg) -> f64 {
        let b = c.bass.clamp(1.0, 6.0);
        let n = c.n_bars();
        if self.boost_for == (b, n) {
            return b;
        }
        self.boost_for = (b, n);
        let pk = ((2.5 / n as f64) * NB as f64 - 0.5).max(0.0);
        let mid = (NB as f64 - 1.0) / 2.0;
        let sig = (0.8 * pk).max(0.5);
        for k in 0..NB {
            let kf = k as f64;
            let w = if kf <= pk {
                (-((pk - kf).powi(2)) / (2.0 * sig * sig)).exp()
            } else if kf < mid {
                (1.0 - (kf - pk) / (mid - pk)).powi(3)
            } else {
                0.0
            };
            self.boost[k] = 1.0 + (b - 1.0) * w;
        }
        b
    }
    /// fill mag from the song at `t`; false = nothing to hear
    fn read(&mut self, pcm: Option<&Pcm>, t: Option<f64>) -> bool {
        let (Some(p), Some(t)) = (pcm, t) else { return false };
        if !self.fft.at(&p.data, t) {
            return false;
        }
        let mut energy = 0.0;
        for k in 0..NB {
            let a = self.edges[k];
            let b = a.max(self.edges[k + 1] - 1);
            let mut m = 0.0f64;
            for j in a..=b {
                m += self.fft.spec[j] as f64;
            }
            self.mag[k] = m / (b - a + 1) as f64;
            energy += self.mag[k];
        }
        energy / NB as f64 >= 1e-5
    }
    /// The wave around `t`, held still by starting where it crosses upwards.
    fn scope(&mut self, pcm: Option<&Pcm>, t: Option<f64>, silent: bool) {
        let mut w = [0.0f64; 200];
        if let (Some(p), Some(t), false) = (pcm, t, silent) {
            let at = (t * RATE) as i64 - 800;
            let get = |k: i64| if k >= 0 { p.data.get(k as usize).map_or(0.0, |v| *v as f64 / 32767.0) } else { 0.0 };
            let z = (0..640).find(|&k| get(at + k) <= 0.0 && get(at + k + 1) > 0.0).unwrap_or(0);
            for (i, x) in w.iter_mut().enumerate() { let k = at + z + i as i64 * 5; *x = (get(k) + get(k + 1) + get(k + 2) + get(k + 3)) / 4.0; }
            let top = w.iter().fold(0.12f64, |a, x| a.max(x.abs()));
            let loud = (self.disp.iter().sum::<f64>() / NB as f64 * 1.6 + self.hit * 0.5).min(1.4);
            for x in w.iter_mut() { *x = *x / top * loud; }
        }
        for i in 0..200 { self.wave[i] += (w[i] - self.wave[i]) * 0.6; }
    }
    /// A step driven by a beat engine: the heights come ready from the map, this only softens the fall.
    fn follow(&mut self, c: &Cfg, map: &crate::beats::Map, t: Option<f64>) -> (bool, bool) {
        let user_silent = !(c.playing && c.audible);
        let now = t.filter(|_| !user_silent).map(|t| map.at(&c.engine, t, c.hitp.clamp(0.0, 250.0) / 100.0, c.sens / 100.0, c.vox.clamp(0.0, 200.0) / 100.0));
        let sm = c.smooth.clamp(0.0, 100.0) / 100.0;
        self.bass_curve(c);
        let cap = c.top_v();
        let mut any = false;
        for k in 0..NB {
            let v = now.as_ref().map_or(0.0, |n| n.v[k] * (1.0 + (self.boost[k] - 1.0) * 0.35)).min(cap);
            let d = v - self.disp[k];
            self.disp[k] += d * if d > 0.0 { 1.0 - 0.35 * sm } else { 0.6 - 0.42 * sm };
            if self.disp[k] > 0.002 { any = true; } else { self.disp[k] = 0.0; }
        }
        let (hit, n) = now.map_or((0.0, 0), |n| (n.hit, n.n));
        if n != self.last { if n != 0 { self.hits += 1; } self.last = n; }
        self.hit = hit;
        if c.style == "trap" {
            for i in 0..72 {
                let x = i as f64 / 71.0 * (NB as f64 - 1.0) * 0.8;
                let (a, u) = (x as usize, x.fract());
                let v = ((self.disp[a] * (1.0 - u) + self.disp[(a + 1).min(NB - 1)] * u) * 0.55).clamp(0.0, 1.0).powf(1.4) * f64::min(1.0, (i as f64 / 71.0) / 0.12);
                self.tv[i] += (v - self.tv[i]) * if v > self.tv[i] { 0.9 } else { 0.35 };
            }
            self.tz = self.hit;
            self.tlive = any;
        }
        (user_silent, any)
    }
    /// The classic analysis has no list of hits, so the presets that need them watch the bass jump.
    fn feel(&mut self) {
        let e = (self.env[..10].iter().sum::<f64>() / 10.0 * 2.2).min(1.0);
        self.quiet += 1;
        if e > 0.30 && e > self.hit + 0.10 && self.quiet > 9 { self.hits += 1; self.quiet = 0; }
        self.hit = if e > self.hit { e } else { self.hit * 0.86 };
    }
    /// one 60 Hz step → disp (0 … 2 per band). Returns (user_silent, any).
    fn step(&mut self, c: &Cfg, pcm: Option<&Pcm>, t: Option<f64>) -> (bool, bool) {
        let punch = c.punch.clamp(0.0, 300.0) / 100.0;
        let steady = c.steady.clamp(20.0, 100.0) / 100.0;
        let sm = c.smooth.clamp(0.0, 100.0) / 100.0;
        let (mem_a, dead, rise_k) = (0.6 + 0.25 * sm, 0.08 * sm, 1.0 - 0.45 * sm);
        let user_silent = !(c.playing && c.audible);
        let silent = user_silent || !self.read(pcm, t);
        let mut over = false;
        for k in 0..NB {
            let v = if silent { 0.0 } else { self.mag[k].sqrt() * (1.0 + (k as f64 / NB as f64) * 2.5) * self.gain * 2.2 };
            self.mem[k] = self.mem[k] * mem_a + v * (1.0 - mem_a);
            if self.mem[k] > 1.0 {
                over = true;
            }
            let f_prev = self.fast[k];
            self.fast[k] = self.fast[k] * 0.5 + v * 0.5;
            self.slow[k] = self.slow[k] * 0.96 + v * 0.04;
            let speed = self.fast[k] - f_prev;
            self.env[k] *= 0.8;
            let above = self.fast[k] - self.slow[k] * 1.2 - 0.04;
            if speed > 0.015 && above > 0.0 {
                self.env[k] = self.env[k].max(above + 2.0 * speed);
            }
            let base = self.mem[k].min(self.slow[k]);
            self.raw[k] = base * steady + (self.mem[k] - base) + self.env[k] * punch;
        }
        if !silent {
            self.gain = (self.gain * if over { 0.985 } else { 1.002 }).clamp(0.05, 20.0);
        }
        let mut any = false;
        let cap = HEAD.max(self.bass_curve(c));
        for k in 0..NB {
            let mut v = self.raw[k];
            for j in k.saturating_sub(6)..=(k + 6).min(NB - 1) {
                v = v.max(self.raw[j] / 1.5f64.powi((j as i32 - k as i32).abs()));
            }
            v = (v * self.boost[k]).clamp(0.0, cap);
            let dv = v - self.disp[k];
            if dv.abs() < dead {
                self.disp[k] += dv * 0.12;
                self.vel[k] = 0.0;
            } else if dv > 0.0 {
                self.disp[k] += dv * rise_k;
                self.vel[k] = 0.0;
            } else {
                self.vel[k] = (self.vel[k] + 0.02).min(0.14);
                self.disp[k] = v.max(self.disp[k] - self.vel[k]);
            }
            if self.disp[k] > 0.002 {
                any = true;
            }
        }
        if c.style == "trap" {
            self.trap(c, silent);
        }
        (user_silent, any || (c.style == "trap" && self.tlive))
    }
    fn trap(&mut self, c: &Cfg, silent: bool) {
        const N2: usize = 72;
        let hz = RATE / N as f64;
        let thr = c.p("thr", 58.0).clamp(0.0, 100.0);
        let (drop, range) = (30.0 - 0.26 * thr, 16.0);
        let mut h = [0.0f64; N2];
        let mut bass_db = -140.0;
        if !silent {
            let spec = &self.fft.spec;
            let pw = |j: i64| {
                let m = spec[j.clamp(1, N as i64 / 2 - 1) as usize] as f64;
                m * m
            };
            let mut peak = -140.0f64;
            for i in 0..N2 {
                let f = (20.0 + 110.0 * i as f64 / (N2 as f64 - 1.0)) / hz;
                let j = f.floor() as i64;
                let u = f - j as f64;
                self.traw[i] = 10.0 * (pw(j) * (1.0 - u) + pw(j + 1) * u + 1e-14).log10();
                peak = peak.max(self.traw[i]);
            }
            let (mut p, mut cnt) = (0.0, 0.0);
            let mut j = ((30.0 / hz).floor() as i64).max(1);
            while j <= (120.0 / hz).ceil() as i64 {
                p += pw(j);
                cnt += 1.0;
                j += 1;
            }
            bass_db = 10.0 * (p / f64::max(1.0, cnt) + 1e-14).log10();
            self.tref = Some(match self.tref {
                None => peak,
                Some(r) if peak > r => r + (peak - r) * 0.5,
                Some(r) => r - 0.08,
            });
            self.bref = Some(match self.bref {
                None => bass_db,
                Some(r) if bass_db > r => r + (bass_db - r) * 0.5,
                Some(r) => r - 0.08,
            });
            let gate = self.tref.unwrap() - drop;
            for i in 0..N2 {
                h[i] = ((self.traw[i] - gate) / range).clamp(0.0, 1.0) * f64::min(1.0, (i as f64 / (N2 as f64 - 1.0)) / 0.12);
            }
        }
        let mut cur = h;
        for _ in 0..2 {
            let mut nx = [0.0; N2];
            for i in 0..N2 {
                nx[i] = (cur[i.saturating_sub(1)] + 2.0 * cur[i] + cur[(i + 1).min(N2 - 1)]) / 4.0;
            }
            cur = nx;
        }
        let mix = c.p("mix", 0.35).clamp(0.0, 1.0);
        let mut any = false;
        for i in 0..N2 {
            let mut t = cur[i] * cur[i];
            if mix > 0.0 {
                let x = i as f64 / (N2 as f64 - 1.0) * (NB as f64 - 1.0);
                let a = x.floor() as usize;
                let b = (a + 1).min(NB - 1);
                let u = x - a as f64;
                t = (1.0 - mix) * t + mix * ((self.disp[a] * (1.0 - u) + self.disp[b] * u) / 2.0).clamp(0.0, 1.0) * 0.85 * f64::min(1.0, (i as f64 / (N2 as f64 - 1.0)) / 0.12);
            }
            self.tv[i] += (t - self.tv[i]) * if t > self.tv[i] { 0.9 } else { 0.35 };
            if self.tv[i] > 0.003 {
                any = true;
            }
        }
        let z = match (silent, self.bref) {
            (false, Some(r)) => ((bass_db - (r - 21.0)) / 21.0).clamp(0.0, 1.0),
            _ => 0.0,
        };
        self.tz += (z - self.tz) * if z > self.tz { 0.85 } else { 0.5 };
        self.tlive = any || self.tz > 0.01;
    }
}

// ───────────────────────── the thread ─────────────────────────
struct Shared { cfg: Option<Cfg>, dirty: bool, pcm: Option<Arc<Pcm>>, map: Option<Arc<crate::beats::Map>>, mapping: Option<String>, decoding: Option<String>, size: (f32, f32) }
static SH: OnceLock<(Mutex<Shared>, Condvar)> = OnceLock::new();
/// What the window shows: the drawing, and the ring's centre disc `[x, y, radius]` for a picture.
pub static LIVE: LazyLock<LiveShape> = LazyLock::new(|| LiveShape::new(Shape::new()));
fn sh() -> &'static (Mutex<Shared>, Condvar) {
    SH.get_or_init(|| {
        std::thread::Builder::new().name("viz".into()).spawn(run).expect("viz thread");
        (Mutex::new(Shared { cfg: None, dirty: false, pcm: None, map: None, mapping: None, decoding: None, size: (1440.0, 920.0) }), Condvar::new())
    })
}
pub fn resize(w: f32, h: f32) {
    let (m, cv) = sh();
    let mut g = m.lock().unwrap();
    if g.size != (w, h) { g.size = (w, h); g.dirty = true; cv.notify_all(); }
}
pub fn update(cfg: Cfg) {
    let (m, cv) = sh();
    let mut g = m.lock().unwrap();
    if !cfg.active && g.pcm.is_some() { g.pcm = None; }
    // Listening ahead takes a few seconds, so what was heard is kept while the same song is up.
    if cfg.audio.is_some() && g.map.as_ref().is_some_and(|x| cfg.audio.as_deref() != Some(x.path.as_str())) { g.map = None; }
    if let Some(p) = cfg.audio.clone().filter(|_| cfg.active && cfg.playing) {
        if g.pcm.as_ref().is_none_or(|x| x.path != p) && g.decoding.as_deref() != Some(p.as_str()) {
            g.decoding = Some(p.clone());
            std::thread::Builder::new().name("viz-decode".into()).spawn(move || {
                let data = decode(&p);
                let (m, cv) = sh();
                let mut g = m.lock().unwrap();
                if g.decoding.as_deref() == Some(p.as_str()) {
                    g.decoding = None;
                    if let Some(data) = data { g.pcm = Some(Arc::new(Pcm { path: p, data })); }
                    hear(&mut g);
                    g.dirty = true;
                    cv.notify_all();
                }
            }).ok();
        }
    }
    g.cfg = Some(cfg);
    hear(&mut g);
    g.dirty = true;
    cv.notify_all();
}
/// Start listening to the song for its hits, if an engine wants them and nobody has yet.
fn hear(g: &mut Shared) {
    let (Some(c), Some(pcm)) = (&g.cfg, &g.pcm) else { return };
    if !c.beat() || c.audio.as_deref() != Some(pcm.path.as_str()) || g.map.as_ref().is_some_and(|m| m.path == pcm.path) || g.mapping.as_deref() == Some(pcm.path.as_str()) { return; }
    let pcm = pcm.clone();
    g.mapping = Some(pcm.path.clone());
    std::thread::Builder::new().name("viz-listen".into()).spawn(move || {
        let gone = || sh().0.lock().unwrap().mapping.as_deref() != Some(pcm.path.as_str());
        let map = crate::beats::listen(&pcm.path, &pcm.data, gone);
        let (m, cv) = sh();
        let mut g = m.lock().unwrap();
        if g.mapping.as_deref() == Some(pcm.path.as_str()) { g.mapping = None; if let Some(x) = map { g.map = Some(Arc::new(x)); } g.dirty = true; cv.notify_all(); }
    }).ok();
}
/// For the live self-test: whether a map drove the last moments, new hits, frames, the slowest one.
static PROBE: Mutex<(bool, u64, u32, f64)> = Mutex::new((false, 0, 0, 0.0));
pub fn probe() -> String { let p = std::mem::replace(&mut *PROBE.lock().unwrap(), (false, 0, 0, 0.0)); format!("map {} hit count {} frames {} slowest {:.2} ms", p.0, p.1, p.2, p.3) }
fn run() {
    let mut ana = Ana::new();
    let mut pen = Pen::default();
    let step = Duration::from_micros(16_667);
    let mut next = Instant::now();
    let mut idle = true;
    let mut npos: Option<(String, f64, Instant)> = None;
    loop {
        let (m, cv) = sh();
        let (cfg, pcm, map, woke, size) = {
            let mut g = m.lock().unwrap();
            if idle { while !g.dirty { g = cv.wait(g).unwrap(); } next = Instant::now(); }
            let woke = std::mem::take(&mut g.dirty);
            (g.cfg.clone(), g.pcm.clone(), g.map.clone(), woke, g.size)
        };
        let Some(cfg) = cfg else { idle = true; continue };
        if !cfg.active {
            LIVE.set(Shape::new());
            ana.disp = [0.0; NB]; ana.tv = [0.0; 72]; pen = Pen::default(); idle = true;
            continue;
        }
        let began = Instant::now();
        let t = if cfg.playing && cfg.audible { cfg.voice.clone().and_then(|v| {
            let fresh = matches!(&npos, Some((id, _, at)) if *id == v && at.elapsed() < Duration::from_millis(200));
            if !fresh || woke { npos = crate::svc::audio::position(v.clone()).map(|p| (v, p, Instant::now())); }
            npos.as_ref().map(|(_, p, at)| p + at.elapsed().as_secs_f64() - cfg.delay / 1000.0)
        }).or_else(|| if cfg.voice.is_none() { wall_now() } else { None }) } else { None };
        let pcm = pcm.filter(|p| cfg.audio.as_deref() == Some(p.path.as_str()));
        let map = map.filter(|m| cfg.beat() && cfg.audio.as_deref() == Some(m.path.as_str()));
        let (user_silent, any) = match &map { Some(m) => ana.follow(&cfg, m, t), None => { let r = ana.step(&cfg, pcm.as_deref(), t); ana.feel(); r } };
        if cfg.style == "scope" { ana.scope(pcm.as_deref(), t, user_silent); }
        LIVE.set(pen.draw(&cfg, &ana, size, user_silent && !any && !cfg.ring()));
        if crate::selftest::on() { let mut p = PROBE.lock().unwrap(); *p = (map.is_some(), ana.hits, p.2 + 1, p.3.max(began.elapsed().as_secs_f64() * 1000.0)); }
        idle = user_silent && !any;
        if idle { continue; }
        next += step;
        let now = Instant::now();
        if next > now { std::thread::sleep(next - now); } else { next = now; }
    }
}

// ───────────────────────── drawing ─────────────────────────
#[derive(Default)]
struct Pen { style: String, peaks: Vec<f64>, fall: Vec<f64>, t: f64, rb: f64, spin: f64, trail: Vec<Vec<f64>>, waves: Vec<[f64; 2]>, bits: Vec<[f64; 6]>, seen: u64, seed: u32, tone: f64, lo: f64, hi: f64 }
fn resample(src: &[f64; NB], n: usize) -> Vec<f64> {
    (0..n).map(|i| {
        let x = (i as f64 + 0.5) / n as f64 * NB as f64 - 0.5;
        let a = (x.floor().max(0.0) as usize).min(NB - 1);
        let t = (x - a as f64).clamp(0.0, 1.0);
        src[a] * (1.0 - t) + src[(a + 1).min(NB - 1)] * t
    }).collect()
}
fn pt(x: f64, y: f64) -> [f32; 2] { [x as f32, y as f32] }
/// Where a ring preset sits: centre and box side, in points.
pub fn ring_at(o: &Value, id: &str, w: f32, h: f32) -> (f32, f32, f32) {
    let g = |k: &str| num(&o["ps"][id], k, style(id).def.iter().find(|x| x.0 == k).map_or(50.0, |x| x.1)) as f32;
    (g("x") / 100.0 * w, g("y") / 100.0 * h, g("s") / 100.0 * w.min(h))
}
impl Pen {
    /// Colours that follow the music: deep and bassy is red, bright and airy is violet, with the
    /// rest of the rainbow between. The range is the song's own, so quiet and loud mixes both move.
    fn sound(&mut self, a: &Ana) -> (Color, Color) {
        let (sum, low): (f64, f64) = a.disp.iter().enumerate().fold((0.0, 0.0), |(s, l), (i, v)| (s + v, l + v * i as f64));
        if self.hi == 0.0 { (self.lo, self.hi, self.tone) = (0.24, 0.42, 0.3); }
        if sum > 0.05 {
            let x = low / sum / NB as f64;
            self.lo += (x - self.lo) * if x < self.lo { 0.10 } else { 0.0015 };
            self.hi += (x - self.hi) * if x > self.hi { 0.10 } else { 0.0015 };
            let want = ((x - self.lo) / (self.hi - self.lo).max(0.06)).clamp(0.0, 1.0);
            self.tone += (want - self.tone) * 0.07;
        }
        let c = |h: f64| crate::theme::hex(&rune_kit::Hsv { h: h.rem_euclid(360.0) as f32, s: 0.74, v: 1.0 }.hex()).unwrap_or(Color::WHITE);
        let h = 350.0 + self.tone * 290.0;
        (c(h), c(h + 55.0))
    }
    /// One frame. `clear` leaves the canvas empty (the music stopped and the bars are down).
    fn draw(&mut self, c: &Cfg, a: &Ana, (w, h): (f32, f32), clear: bool) -> Shape {
        if clear { return Shape::new(); }
        if self.style != c.style { *self = Pen { style: c.style.clone(), seen: a.hits, seed: 7, ..Pen::default() }; }
        let glow = matches!(c.fx.as_str(), "glow" | "neon");
        let quiet = a.disp.iter().all(|v| *v < 0.003);
        let (w, h) = (w as f64, h as f64);
        let k = (c.opacity / 100.0).clamp(0.0, 1.0) as f32;
        let (c0, c1) = if c.tone { let (a, b) = self.sound(a); (a.alpha(k), b.alpha(k)) } else { (c.c0.alpha(k), c.c1.alpha(k)) };
        let full = c.height.clamp(5.0, 100.0) / 100.0 * h * c.overall();
        let mut s = Shape::with_capacity(320);
        // Split: a red and a blue copy sit either side of the drawing, like a split lens.
        let passes: Vec<(f64, Option<Color>)> = if c.fx == "split" { vec![(-5.0, Some(Color::srgb(0xff2d55).alpha(0.55 * k))), (5.0, Some(Color::srgb(0x22d3ee).alpha(0.55 * k))), (0.0, None)] } else { vec![(0.0, None)] };
        match c.style.as_str() {
            "wave" => {
                let n = c.n_bars().clamp(16, 128);
                let v = resample(&a.disp, n);
                let mid = (n as f64 - 1.0) / 2.0;
                let v: Vec<f64> = if c.p("mirror", 0.0) > 0.0 { (0..n).map(|i| v[(((i as f64 - mid).abs() / mid) * (n as f64 - 1.0)).round() as usize]).collect() } else { v };
                let lw = c.p("line", 3.0);
                for (dx, tint) in passes {
                    let p: Vec<[f64; 2]> = v.iter().enumerate().map(|(i, v)| [i as f64 / (n as f64 - 1.0) * w + dx, h - lw - (v * full).min(h - lw * 2.0)]).collect();
                    let mut line = Path::new().move_to(pt(p[0][0], p[0][1]));
                    let mut area = Path::new().move_to(pt(dx, h)).line_to(pt(p[0][0], p[0][1]));
                    for i in 1..n - 1 {
                        let (q, m) = (pt(p[i][0], p[i][1]), pt((p[i][0] + p[i + 1][0]) / 2.0, (p[i][1] + p[i + 1][1]) / 2.0));
                        line = line.quad_to(q, m); area = area.quad_to(q, m);
                    }
                    let e = pt(p[n - 1][0], p[n - 1][1]);
                    line = line.line_to(e);
                    area = area.line_to(e).line_to(pt(w + dx, h)).line_to(pt(dx, h));
                    let f = c.p("fill", 45.0) as f32 / 100.0;
                    if f > 0.0 && tint.is_none() { s = s.fill_path_gradient(&area, Gradient::linear(pt(0.0, h), pt(0.0, (h - full.max(1.0) * c.top_v()).max(0.0)), [(0.0, c0.alpha(f)), (1.0, c1.alpha(f))])); }
                    let col = tint.unwrap_or(c1);
                    if matches!(c.fx.as_str(), "glow" | "neon") { for (m, o) in [(5.0, 0.10), (2.8, 0.18)] { s = s.stroke_path(&line, (lw * m) as f32, LineCap::Round, col.alpha(o)); } }
                    s = s.stroke_path(&line, lw as f32, LineCap::Round, col);
                }
            }
            "ribbon" => {
                let n = c.p("layers", 3.0).round().clamp(1.0, 6.0) as usize;
                let (cy, lw) = (h * 0.55, c.p("thick", 3.0));
                self.t += c.p("flow", 50.0) / 100.0 * 0.05;
                for l in 0..n {
                    let lev = a.disp[l * NB / n..(l + 1) * NB / n].iter().cloned().fold(0.0, f64::max);
                    let amp = (lev * full * 0.55).min(cy - lw);
                    let (f, ph) = (1.3 + l as f64 * 0.55, self.t * (0.7 + 0.35 * l as f64) + l as f64 * 1.7);
                    let col = c0.mix(c1, if n > 1 { l as f32 / (n - 1) as f32 } else { 0.0 }).alpha(0.9 - l as f32 * 0.08);
                    for (dx, tint) in &passes {
                        let p: Vec<[f32; 2]> = (0..=96).map(|i| { let x = i as f64 / 96.0; pt(x * w + dx, cy + (x * std::f64::consts::TAU * f + ph).sin() * amp * (std::f64::consts::PI * x).sin().powi(2)) }).collect();
                        let col = tint.unwrap_or(col);
                        if matches!(c.fx.as_str(), "glow" | "neon") { s = s.stroke(p.clone(), (lw * 4.0) as f32, col.alpha(0.16)); }
                        s = s.stroke(p, lw as f32, col);
                    }
                }
            }
            "radial" => {
                let (cx, cy, bx) = (c.p("x", 50.) / 100. * w, c.p("y", 50.) / 100. * h, c.p("s", 60.) / 100. * w.min(h));
                let n = c.n_bars().clamp(24, 240);
                let half = n / 2;
                let v = resample(&a.disp, half);
                let bass = a.disp[..4].iter().sum::<f64>() / 4.0 * c.overall();
                self.rb += (bass - self.rb) * 0.3;
                self.spin += c.p("spin", 0.0) / 100.0 * 0.012;
                let r = bx / 2.0;
                let r0 = r * c.p("inner", 34.0) / 100.0 * (1.0 + self.rb.min(1.0) * 0.15);
                let max = (r - r0) * c.p("len", 100.0) / 100.0 * 0.62;
                let lw = (std::f64::consts::TAU * r0 / n as f64 * c.p("thick", 55.0) / 100.0).max(1.2);
                for (dx, tint) in &passes {
                    for i in 0..n {
                        let b = if i < half { i } else { n - 1 - i }.min(half - 1);
                        let ang = -std::f64::consts::FRAC_PI_2 + i as f64 / n as f64 * std::f64::consts::TAU + self.spin;
                        let len = 2.0 + (v[b] * c.overall() * max).min(r - r0);
                        let (q, co, si) = (r0 + lw, ang.cos(), ang.sin());
                        let col = tint.unwrap_or(c0.mix(c1, (len / (max * c.top_v()).max(1.0)).min(1.0) as f32));
                        let (p0, p1) = (pt(cx + co * q + dx, cy + si * q), pt(cx + co * (q + len) + dx, cy + si * (q + len)));
                        if matches!(c.fx.as_str(), "glow" | "neon") { s = s.line(p0, p1, (lw * 2.6) as f32, LineCap::Round, col.alpha(0.18)); }
                        s = s.line(p0, p1, lw as f32, LineCap::Round, col);
                    }
                }
                s = disc(s, c, cx, cy, r0, c0, c1);
            }
            "trap" => {
                let (cx, cy, bx) = (c.p("x", 50.) / 100. * w, c.p("y", 50.) / 100. * h, c.p("s", 46.) / 100. * w.min(h));
                let reach = c.p("reach", 105.0) / 100.0 * c.overall();
                let zoom = c.p("zoom", 30.0) / 100.0;
                let r0 = bx / 2.0 / ((1.0 + zoom) * (1.0 + reach)) * (1.0 + zoom * a.tz);
                let ring = |i: usize, side: f64| { let g = i as f64 / 71.0 * std::f64::consts::PI; let q = r0 + a.tv[i] * r0 * reach; [side * g.sin() * q, -g.cos() * q] };
                let p: Vec<[f64; 2]> = (0..72).map(|i| ring(i, 1.0)).chain((1..71).rev().map(|i| ring(i, -1.0))).collect();
                let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
                let fill = if c.p("accent", 0.0) > 0.0 { c1 } else { Color::WHITE.alpha(0.92 * k) };
                for (dx, tint) in &passes {
                    let build = |z: f64| {
                        let q = |v: [f64; 2]| pt(cx + v[0] * z + dx, cy + v[1] * z);
                        let mut path = Path::new().move_to(q(mid(p[p.len() - 1], p[0])));
                        for i in 0..p.len() { path = path.quad_to(q(p[i]), q(mid(p[i], p[(i + 1) % p.len()]))); }
                        path
                    };
                    let col = tint.unwrap_or(fill);
                    if matches!(c.fx.as_str(), "glow" | "neon") { for z in [1.10, 1.05] { s = s.fill_path(&build(z), col.alpha(0.14)); } }
                    s = s.fill_path(&build(1.0), col);
                }
                s = disc(s, c, cx, cy, r0, c0, c1);
            }
            "twin" => {
                let n = c.n_bars();
                let v = resample(&a.disp, n);
                let gap = w / n as f64;
                let bw = gap * c.p("width", 62.0).clamp(20.0, 95.0) / 100.0;
                let r = c.p("round", 4.0).min(bw / 2.0) as f32;
                let up = c.p("top", 70.0) / 100.0;
                let lim = h * 0.47;
                for (dx, tint) in &passes {
                    for (side, scale) in [(0, 1.0), (1, up)] {
                        let far = (full * scale * c.top_v()).clamp(1.0, h);
                        let g = |k: f32| { let (p, q) = (tint.unwrap_or(c0).alpha(k), tint.unwrap_or(c1).alpha(k)); if side == 0 { Gradient::linear(pt(0.0, h), pt(0.0, h - far), [(0.0, p), (1.0, q)]) } else { Gradient::linear(pt(0.0, 0.0), pt(0.0, far), [(0.0, p), (1.0, q)]) } };
                        for i in 0..n {
                            let ht = (v[i] * full * scale).clamp(2.0, lim) as f32;
                            let x = (i as f64 * gap + (gap - bw) / 2.0 + dx) as f32;
                            let y = if side == 0 { h as f32 - ht } else { 0.0 };
                            if glow && tint.is_none() { s = s.rounded_rect_gradient([x - 4.0, if side == 0 { y - 4.0 } else { 0.0 }, bw as f32 + 8.0, ht + 4.0], r + 4.0, g(0.18)); }
                            s = s.rounded_rect_corners_gradient([x, y, bw as f32, ht], if side == 0 { [r, r, 0.0, 0.0] } else { [0.0, 0.0, r, r] }, g(1.0));
                        }
                    }
                }
            }
            "pills" => {
                // Low sounds in the middle, high ones out at the ends, growing both ways like a voice memo.
                let n = c.n_bars().clamp(9, 96) | 1;
                let half = n / 2;
                let v = resample(&a.disp, half + 1);
                let (wide, cy) = (w * c.p("spread", 70.0) / 100.0, h * c.p("center", 62.0) / 100.0);
                let gap = wide / n as f64;
                let bw = (gap * c.p("width", 46.0) / 100.0).max(2.0);
                for (dx, tint) in &passes {
                    for i in 0..n {
                        let d = i.abs_diff(half);
                        let edge = 1.0 - 0.35 * (d as f64 / half as f64).powi(2);
                        let ht = bw + (v[d] * full * 0.85 * edge).min(cy.min(h - cy) * 1.9);
                        let col = tint.unwrap_or(c0.mix(c1, (v[d] / c.top_v() * 1.4).min(1.0) as f32));
                        let x = (w - wide) / 2.0 + i as f64 * gap + (gap - bw) / 2.0 + dx;
                        if glow && tint.is_none() { s = s.rounded_rect([(x - 5.0) as f32, (cy - ht / 2.0 - 5.0) as f32, (bw + 10.0) as f32, (ht + 10.0) as f32], (bw / 2.0 + 5.0) as f32, col.alpha(0.16)); }
                        s = s.rounded_rect([x as f32, (cy - ht / 2.0) as f32, bw as f32, ht as f32], (bw / 2.0) as f32, col);
                    }
                }
            }
            "dots" => {
                let n = c.n_bars().clamp(16, 96);
                let v = resample(&a.disp, n);
                let gap = w / n as f64;
                let rows = ((full * c.top_v() * 0.8 / gap).ceil().clamp(3.0, 40.0) as usize).min((h / gap) as usize).max(1);
                let (d, rest) = (gap * c.p("size", 58.0) / 100.0, c.p("rest", 10.0) as f32 / 100.0);
                for (dx, tint) in &passes {
                    for i in 0..n {
                        let up = v[i] * full / gap;
                        for j in 0..rows {
                            let on = (up - j as f64).clamp(0.0, 1.0);
                            if on <= 0.0 && (rest <= 0.0 || tint.is_some()) { continue; }
                            let z = d * (0.45 + 0.55 * on);
                            let col = tint.unwrap_or(c0.mix(c1, j as f32 / rows as f32)).alpha(rest + (1.0 - rest) * on as f32);
                            let (x, y) = ((i as f64 + 0.5) * gap + dx, h - (j as f64 + 0.5) * gap);
                            if glow && on > 0.5 && tint.is_none() { s = s.rounded_rect([(x - z) as f32, (y - z) as f32, (z * 2.0) as f32, (z * 2.0) as f32], z as f32, col.alpha(0.12)); }
                            s = s.rounded_rect([(x - z / 2.0) as f32, (y - z / 2.0) as f32, z as f32, z as f32], (z / 2.0) as f32, col);
                        }
                    }
                }
            }
            "scope" => {
                let (lw, cy) = (c.p("line", 3.0), h * c.p("center", 60.0) / 100.0);
                let keep = c.p("echo", 3.0).round().clamp(0.0, 6.0) as usize;
                self.t += 1.0;
                if self.t as u64 % 3 == 0 { self.trail.insert(0, a.wave.to_vec()); }
                self.trail.truncate(keep + 1);
                let wave = |v: &[f64], dx: f64, size: f64| {
                    let p = |i: usize| { let x = i as f64 / (v.len() - 1) as f64; [x * w + dx, cy - (v[i] * full * 0.55 * size * (std::f64::consts::PI * x).sin().sqrt()).clamp(-cy, h - cy)] };
                    let mut q = Path::new().move_to(pt(p(0)[0], p(0)[1]));
                    for i in 1..v.len() - 1 { let (m, e) = (p(i), p(i + 1)); q = q.quad_to(pt(m[0], m[1]), pt((m[0] + e[0]) / 2.0, (m[1] + e[1]) / 2.0)); }
                    let e = p(v.len() - 1);
                    q.line_to(pt(e[0], e[1]))
                };
                for (j, old) in self.trail.iter().enumerate().skip(1).rev() { s = s.stroke_path(&wave(old, 0.0, 1.0 + j as f64 * 0.12), (lw * 0.7) as f32, LineCap::Round, c0.mix(c1, j as f32 / 6.0).alpha(0.42 * 0.62f32.powi(j as i32 - 1))); }
                for (dx, tint) in &passes {
                    let (path, col) = (wave(&a.wave, *dx, 1.0), tint.unwrap_or(c1));
                    if glow { for (m, o) in [(5.0, 0.10), (2.8, 0.18)] { s = s.stroke_path(&path, (lw * m) as f32, LineCap::Round, col.alpha(o)); } }
                    s = s.stroke_path(&path, (lw * (1.0 + a.hit * 0.6)) as f32, LineCap::Round, col);
                }
            }
            "terrain" => {
                // A line for each moment, drifting back into the distance.
                let rows = c.p("rows", 14.0).round().clamp(6.0, 24.0) as usize;
                let (lw, deep) = (c.p("line", 2.0), h * c.p("deep", 34.0) / 100.0);
                self.t += 0.2;
                if self.t >= 1.0 || self.trail.is_empty() { self.t = 0.0; self.trail.insert(0, resample(&a.disp, 40)); self.trail.truncate(rows + 1); }
                if let Some(v) = self.trail.first_mut() { *v = resample(&a.disp, 40); }
                for (j, v) in self.trail.iter().enumerate().rev() {
                    let z = if j == 0 { 0.0 } else { (j as f64 - 1.0 + self.t) / rows as f64 };
                    if z >= 1.0 { continue; }
                    let (near, y0) = (1.0 - 0.55 * z, h - 10.0 - deep * (1.0 - (1.0 - z).powf(1.7)));
                    // Bass in the middle, fading out to both ends.
                    let p = |i: usize| { let u = i as f64 / 78.0; let k = (i as i64 - 39).unsigned_abs() as usize; let e = 1.0 - (k as f64 / 39.0).powi(4); pt(w / 2.0 + (u - 0.5) * w * 1.06 * near, y0 - (v[k] * full * 0.6 * near * e).min(y0 - 4.0)) };
                    let mut q = Path::new().move_to(p(0));
                    for i in 1..78 { let (m, e) = (p(i), p(i + 1)); q = q.quad_to(m, [(m[0] + e[0]) / 2.0, (m[1] + e[1]) / 2.0]); }
                    q = q.line_to(p(78));
                    let col = c0.mix(c1, (1.0 - z) as f32).alpha(((1.0 - z).powf(1.3) as f32).max(0.04));
                    for (dx, tint) in &passes {
                        if tint.is_some() && j > 0 { continue; }
                        let _ = dx;
                        if glow && j < 4 { s = s.stroke_path(&q, (lw * 4.0) as f32, LineCap::Round, col.alpha(0.12)); }
                        s = s.stroke_path(&q, (lw * near) as f32, LineCap::Round, tint.unwrap_or(col));
                    }
                }
            }
            "edges" => {
                // Light leaning in from all four sides.
                let (deep, base) = (w.min(h) * c.p("deep", 16.0) / 100.0 * c.overall(), c.p("base", 10.0) / 100.0);
                let v = resample(&a.disp, 24);
                let push = 1.0 + a.hit * 0.45;
                let lim = w.min(h) * 0.45;
                for (side, len) in [(0, w), (1, w), (2, h), (3, h)] {
                    let at = |along: f64, d: f64| match side { 0 => pt(along, h - d), 1 => pt(along, d), 2 => pt(d, along), _ => pt(w - d, along) };
                    let tall = |i: usize| { let u = i as f64 / 46.0; let k = ((u - 0.5).abs() * 2.0 * 23.0).round() as usize; ((base + v[if side < 2 { k } else { 23 - k }] * 0.9) * deep * push).min(lim) };
                    for (m, o) in (0..8).map(|j| (1.15 - j as f64 * 0.135, 0.10 + j as f64 * 0.012)) {
                        let mut q = Path::new().move_to(at(0.0, 0.0)).line_to(at(0.0, tall(0) * m));
                        for i in 1..46 { let p = |i: usize| at(i as f64 / 46.0 * len, tall(i) * m); let (x, y) = (p(i), p(i + 1)); q = q.quad_to(x, [(x[0] + y[0]) / 2.0, (x[1] + y[1]) / 2.0]); }
                        q = q.line_to(at(len, tall(46) * m)).line_to(at(len, 0.0));
                        let top = (0..47).map(tall).fold(1.0, f64::max) * m;
                        let more = if glow { 1.35 } else { 1.0 };
                        s = s.fill_path_gradient(&q, Gradient::linear(at(0.0, 0.0), at(0.0, top), [(0.0, c1.alpha((o * more * (0.75 + 0.45 * a.hit)).min(1.0) as f32)), (1.0, c0.alpha(0.0))]));
                    }
                }
            }
            "halo" => {
                let (cx, cy, bx) = (c.p("x", 50.) / 100. * w, c.p("y", 50.) / 100. * h, c.p("s", 60.) / 100. * w.min(h));
                let n = 96usize;
                let v = resample(&a.disp, n / 2);
                let (lw, rings) = (c.p("line", 3.0), c.p("rings", 3.0).round().clamp(1.0, 5.0) as usize);
                self.spin += 0.0025 + a.hit * 0.01;
                self.rb += (a.hit - self.rb) * if a.hit > self.rb { 0.7 } else { 0.2 };
                let r0 = bx / 2.0 * c.p("inner", 52.0) / 100.0 * (1.0 + self.rb * 0.12);
                let room = bx / 2.0 - r0;
                for j in (0..rings).rev() {
                    let (q0, turn) = (r0 + lw + j as f64 * room * 0.07, self.spin * if j % 2 == 0 { 1.0 } else { -1.0 } + j as f64 * 0.5);
                    let p: Vec<[f64; 2]> = (0..n).map(|i| {
                        let near = |d: i64| { let k = (i as i64 + d).rem_euclid(n as i64) as usize; v[if k < n / 2 { k } else { n - 1 - k }] };
                        let e = (near(-1) + 2.0 * near(0) + near(1)) / 4.0;
                        let ang = i as f64 / n as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2 + turn;
                        let q = q0 + (e * c.overall() * c.p("wob", 100.0) / 100.0 * room * 0.6 * (1.0 + j as f64 * 0.18)).min(room * 1.6);
                        [cx + ang.cos() * q, cy + ang.sin() * q]
                    }).collect();
                    for (dx, tint) in &passes {
                        if tint.is_some() && j > 0 { continue; }
                        let mid = |a: [f64; 2], b: [f64; 2]| pt((a[0] + b[0]) / 2.0 + dx, (a[1] + b[1]) / 2.0);
                        let mut q = Path::new().move_to(mid(p[n - 1], p[0]));
                        for i in 0..n { q = q.quad_to(pt(p[i][0] + dx, p[i][1]), mid(p[i], p[(i + 1) % n])); }
                        let col = tint.unwrap_or(c1.mix(c0, j as f32 / rings as f32)).alpha(1.0 - j as f32 * 0.22);
                        if glow { for (m, o) in [(6.0, 0.08), (3.0, 0.16)] { s = s.stroke_path(&q, (lw * m) as f32, LineCap::Round, col.alpha(o)); } }
                        s = s.stroke_path(&q, lw as f32, LineCap::Round, col);
                    }
                }
                s = disc(s, c, cx, cy, r0, c0, c1);
            }
            "shock" => {
                let (cx, cy, bx) = (c.p("x", 50.) / 100. * w, c.p("y", 50.) / 100. * h, c.p("s", 60.) / 100. * w.min(h));
                if a.hits != self.seen && !quiet { self.waves.push([0.0, a.hit.max(0.35)]); if self.waves.len() > 8 { self.waves.remove(0); } }
                if quiet { self.waves.clear(); }
                self.rb += (a.hit - self.rb) * if a.hit > self.rb { 0.8 } else { 0.25 };
                let r0 = bx / 2.0 * c.p("inner", 34.0) / 100.0 * (1.0 + self.rb * c.p("zoom", 22.0) / 100.0);
                let (far, lw) = (bx / 2.0 * c.p("far", 150.0) / 100.0 * c.overall(), c.p("line", 5.0));
                for x in self.waves.iter_mut() { x[0] += 1.0 / 60.0; }
                self.waves.retain(|x| x[0] < 1.1);
                for x in &self.waves {
                    let r = r0 + far * (1.0 - (-x[0] * 3.2).exp()) * (0.6 + 0.4 * x[1]);
                    let left = (1.0 - x[0] / 1.1).max(0.0);
                    for (dx, tint) in &passes {
                        let p = Path::arc(pt(cx + dx, cy), r as f32, 0.0, std::f32::consts::TAU);
                        let col = tint.unwrap_or(c1.mix(c0, (x[0] / 1.1) as f32)).alpha((left.powf(1.4) * (0.4 + 0.6 * x[1])) as f32);
                        if glow { s = s.stroke_path(&p, (lw * 4.0 * left) as f32, LineCap::Round, col.alpha(0.16)); }
                        s = s.stroke_path(&p, (lw * (0.3 + 0.7 * left)) as f32, LineCap::Round, col);
                    }
                }
                // Short ticks close to the centre keep the melody visible between hits.
                let v = resample(&a.disp, 45);
                for i in 0..90 {
                    let e = v[if i < 45 { i } else { 89 - i }];
                    let ang = i as f64 / 90.0 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
                    let (q, len) = (r0 + lw + 5.0, 2.0 + e * c.overall() * r0 * 0.42);
                    s = s.line(pt(cx + ang.cos() * q, cy + ang.sin() * q), pt(cx + ang.cos() * (q + len), cy + ang.sin() * (q + len)), (r0 * 0.026).max(1.5) as f32, LineCap::Round, c1.alpha(0.85));
                }
                s = disc(s, c, cx, cy, r0, c0, c1);
            }
            id => {
                let n = c.n_bars();
                let v = resample(&a.disp, n);
                let gap = w / n as f64;
                let bw = gap * c.p("width", 62.0).clamp(20.0, 95.0) / 100.0;
                let x = |i: usize| i as f64 * gap + (gap - bw) / 2.0;
                let mirror = id == "mirror";
                let full = if mirror { full * 0.6 } else { full };
                let base = if mirror { h * c.p("center", 50.0) / 100.0 } else { h };
                let r = c.p("round", 4.0).min(bw / 2.0) as f32;
                let hh: Vec<f64> = v.iter().map(|v| (v * full).max(if mirror { 1.5 } else { 2.0 }).min(base)).collect();
                let top = (base - full.max(1.0) * c.top_v()).max(if mirror { f64::MIN } else { 0.0 });
                let grad = |k: f32| Gradient::linear(pt(0.0, base), pt(0.0, top), [(0.0, c0.alpha(k)), (1.0, c1.alpha(k))]);
                let g = grad(1.0);
                if c.fx == "trails" {
                    self.trail.insert(0, hh.clone());
                    self.trail.truncate(9);
                    for (j, old) in self.trail.iter().enumerate().skip(1).step_by(2).filter(|(_, o)| o.len() == n) {
                        let g = grad(0.34 * 0.72f32.powi(j as i32));
                        for i in 0..n { if old[i] > hh[i] + 1.0 { s = s.rounded_rect_gradient([x(i) as f32, (base - old[i]) as f32, bw as f32, (old[i] - hh[i]) as f32], r, g.clone()); } }
                    }
                } else { self.trail.clear(); }
                if id == "led" {
                    let (sh, sg) = (c.p("seg", 7.0), c.p("gap", 3.0));
                    let st = sh + sg;
                    for i in 0..n {
                        for j in 0..((hh[i] / st).floor().max(1.0) as usize) {
                            let y = h - (j as f64 + 1.0) * st + sg;
                            let u = ((h - y) / (full.max(1.0) * c.top_v())).min(1.0) as f32;
                            s = s.rect([x(i) as f32, y as f32, bw as f32, sh as f32], c0.mix(c1, u));
                        }
                    }
                } else {
                    let refl = if mirror { c.p("reflect", 60.0) / 100.0 } else { 0.0 };
                    for (dx, tint) in &passes {
                        for i in 0..n {
                            let (bx, by, ht) = ((x(i) + dx) as f32, (base - hh[i]) as f32, hh[i] as f32);
                            let g = tint.map_or_else(|| g.clone(), |t| Gradient::vertical(t, t));
                            if matches!(c.fx.as_str(), "glow" | "neon") { s = s.rounded_rect_gradient([bx - 4.0, by - 4.0, bw as f32 + 8.0, ht + 4.0], r + 4.0, grad(0.18)); }
                            let g = if c.fx == "neon" && tint.is_none() { grad(0.35) } else { g };
                            s = if mirror { s.rounded_rect_gradient([bx, by, bw as f32, ht + (hh[i] * refl).max(1.5) as f32], r, g) } else { s.rounded_rect_corners_gradient([bx, by, bw as f32, ht], [r, r, 0.0, 0.0], g) };
                            if c.fx == "neon" && tint.is_none() { s = s.rounded_rect([bx, by, bw as f32, 2.0], 1.0, c1); }
                        }
                    }
                }
                if id == "sparks" {
                    let mut dice = || { self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223); (self.seed >> 8) as f64 / 16777216.0 };
                    if a.hits != self.seen && !quiet {
                        let fly = c.p("fly", 100.0) / 100.0;
                        for _ in 0..(c.p("count", 50.0) * (0.4 + 0.6 * a.hit)) as usize {
                            // Taller bars throw more.
                            let (p, q) = ((dice() * n as f64) as usize % n, (dice() * n as f64) as usize % n);
                            let i = if hh[p] > hh[q] { p } else { q };
                            let up = (0.35 + 0.65 * dice()) * (0.5 + 0.5 * a.hit) * fly * (h / 900.0);
                            self.bits.push([x(i) + bw / 2.0, h - hh[i], (dice() - 0.5) * 5.0 * fly, -15.0 * up, 1.0, 1.6 + dice() * 3.2]);
                        }
                        let over = self.bits.len().saturating_sub(420);
                        self.bits.drain(..over);
                    }
                    if quiet { self.bits.clear(); }
                    for b in self.bits.iter_mut() { b[0] += b[2]; b[1] += b[3]; b[3] += 0.34; b[2] *= 0.985; b[4] -= 0.014; }
                    self.bits.retain(|b| b[4] > 0.0 && b[1] < h + 10.0);
                    for b in &self.bits {
                        let col = c1.mix(c0, 1.0 - b[4] as f32).alpha((b[4] * 1.6).min(1.0) as f32);
                        if glow { s = s.rounded_rect([(b[0] - b[5] * 2.0) as f32, (b[1] - b[5] * 2.0) as f32, (b[5] * 4.0) as f32, (b[5] * 4.0) as f32], (b[5] * 2.0) as f32, col.alpha(0.14)); }
                        // Drawn as a short streak along the way it flies.
                        s = s.line(pt(b[0], b[1]), pt(b[0] - b[2] * 1.4, b[1] - b[3] * 1.4), b[5] as f32, LineCap::Round, col);
                    }
                }
                if c.fx == "peaks" {
                    if self.peaks.len() != n { self.peaks = vec![0.0; n]; self.fall = vec![0.0; n]; }
                    for i in 0..n {
                        if hh[i] >= self.peaks[i] { self.peaks[i] = hh[i]; self.fall[i] = 0.0; } else { self.fall[i] += 0.35; self.peaks[i] = hh[i].max(self.peaks[i] - self.fall[i]); }
                        s = s.rect([x(i) as f32, (base - self.peaks[i] - 6.0) as f32, bw as f32, 3.0], c1);
                    }
                }
            }
        }
        self.seen = a.hits;
        s
    }
}
/// The ring's centre: a tinted disc, or just the rim when a picture sits there.
fn disc(s: Shape, c: &Cfg, cx: f64, cy: f64, r: f64, c0: Color, c1: Color) -> Shape {
    RING.set([cx as f32, cy as f32, r as f32]);
    let p = Path::arc(pt(cx, cy), r as f32, 0.0, std::f32::consts::TAU);
    if c.ring_img { return s; }
    s.fill_path_gradient(&p, Gradient::linear(pt(cx - r, cy - r), pt(cx + r, cy + r), [(0.0, c0), (1.0, Color::BLACK.alpha(0.55))])).stroke_path(&p, (r * 0.035).max(1.5) as f32, LineCap::Round, c1)
}
/// The ring's current centre and radius, read by the picture that sits in it.
pub struct Ring(Mutex<[f32; 3]>);
impl Ring { fn set(&self, v: [f32; 3]) { *self.0.lock().unwrap() = v; } #[allow(dead_code)] pub fn get(&self) -> [f32; 3] { *self.0.lock().unwrap() } }
pub static RING: Ring = Ring(Mutex::new([0.0; 3]));

#[cfg(test)]
mod tests {
    use super::*;
    /// An engine drives the bars from its map, leaves Classic alone, and every preset draws with it.
    #[test]
    fn engines_drive_the_bars() {
        let data: Vec<i16> = (0..(RATE as usize * 8)).map(|i| { let t = i as f64 / RATE; let x = t.fract(); ((-x * 25.0).exp() * ((x * 60.0 * 6.283).sin() + (i as f64 * 12.9898).sin() * 0.8) * 16000.0) as i16 }).collect();
        let pcm = Pcm { path: "x".into(), data };
        let map = crate::beats::listen("x", &pcm.data, || false).unwrap();
        for (e, _, _) in crate::beats::ENGINES { for st in &STYLES {
            let mut o = defaults(); o["style"] = json!(st.id); o["engine"] = json!(e);
            let c = Cfg::new(&o, Color::WHITE, Color::WHITE, Some("x".into()), None, true, true, true);
            assert_eq!(c.beat(), e != "off");
            if !c.beat() { continue; }
            let (mut a, mut p, mut top, mut low) = (Ana::new(), Pen::default(), 0.0f64, 9.0f64);
            for i in 0..180 { let t = 3.0 + i as f64 / 60.0; a.follow(&c, &map, Some(t)); a.scope(Some(&pcm), Some(t), false); assert!(!p.draw(&c, &a, (1440.0, 920.0), false).is_empty()); let s = a.disp.iter().sum::<f64>(); if t.fract() < 0.1 { top = top.max(s); } if t.fract() > 0.8 { low = low.min(s); } }
            assert!(top > low * 2.0 && a.hits >= 3, "{e} {}: {low} to {top}, {} hits", st.id, a.hits);
            for _ in 0..200 { a.follow(&c, &map, None); }
            assert!(a.disp.iter().all(|v| *v < 0.003), "the bars come down when the music stops");
        } }
        assert!(!Cfg::new(&json!({"engine": "gone"}), Color::WHITE, Color::WHITE, None, None, true, true, true).beat());
    }
    /// Every preset with every effect draws something for a loud frame, and nothing blows up.
    #[test]
    fn every_preset_draws() {
        let mut a = Ana::new();
        let pcm = Pcm { path: "x".into(), data: (0..RATE as usize).map(|i| ((i as f64 * 60.0 * std::f64::consts::TAU / RATE).sin() * 20000.0) as i16).collect() };
        for st in &STYLES { for (fx, _) in EFFECTS {
            let mut o = defaults();
            o["style"] = json!(st.id); o["fx"] = json!(fx);
            let c = Cfg::new(&o, Color::srgb(0xff2600), Color::srgb(0xff6b6b), Some("x".into()), None, true, true, true);
            for i in 0..12 { a.step(&c, Some(&pcm), Some(0.3 + i as f64 / 60.0)); }
            assert!(a.disp[1] > 0.2, "a 60 Hz tone lifts the bass bars");
            let mut p = Pen::default();
            p.draw(&c, &a, (1440.0, 920.0), false);
            assert!(!p.draw(&c, &a, (1440.0, 920.0), false).is_empty(), "{} {fx}", st.id);
        } }
    }
}

/// One still frame of made-up music, for pictures without a window.
pub fn demo(o: &Value) {
    let (c0, c1) = (Color::srgb(0x3b82f6), Color::srgb(0x67e8f9));
    let cfg = Cfg::new(o, c0, c1, None, None, true, true, true);
    let mut a = Ana::new();
    for i in 0..NB { let x = i as f64 / NB as f64; a.disp[i] = (0.25 + 0.7 * (x * 9.0).sin().abs() * (1.0 - x * 0.6)).min(1.0); }
    for i in 0..200 { let x = i as f64 * 0.12; a.wave[i] = 0.6 * x.sin() + 0.3 * (x * 2.7).sin(); }
    let mut pen = Pen::default();
    for i in 0..60 { if i % 22 == 5 { a.hits += 1; a.hit = 0.9; } else { a.hit *= 0.9; } pen.draw(&cfg, &a, (1440.0, 920.0), false); }
    LIVE.set(pen.draw(&cfg, &a, (1440.0, 920.0), false));
}
