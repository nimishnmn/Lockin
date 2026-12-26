//! Beat engines. The whole song is listened to once, ahead of time, so a hit is judged against what
//! comes before and after it, and the bars know how loud each part of the sound usually is.
//!
//! Hits are sudden rises across many pitches at once (spectral flux with a small pitch tolerance, after
//! Böck and Widmer's SuperFlux, so vibrato and slides don't count). Levels are what is left when those
//! short clicks are taken out, each bar measured against its own last and next two seconds.

use crate::viz::{Fft, NB, RATE};

pub const ENGINES: [(&str, &str, &str); 5] = [
    ("off", "Classic", "The way it has always reacted"),
    ("hits", "Hits", "Every bar jumps when something really hits: drums, drops, impacts"),
    ("drums", "Drums", "Kick on the left, snare in the middle, hats on the right"),
    ("pulse", "Pulse", "Finds the tempo and pumps on every beat"),
    ("voice", "Voice", "Follows the singing first, with softer hits"),
];
const HOP: usize = 256;
pub const FPS: f64 = RATE / HOP as f64;
const WIN: usize = 1024;

#[derive(Clone, Debug)]
pub struct Hit { pub t: f32, pub s: f32, shape: [u8; NB] }
/// What was found in one song.
pub struct Map { pub path: String, levels: Vec<[u8; NB]>, voice: Vec<u8>, pub hits: Vec<Hit>, pub drums: [Vec<Hit>; 3], pub beats: Vec<Hit>, pub bpm: f32 }
/// One moment of it: each bar's height (0 to 2), the current hit (0 to 1), and which hit that is.
pub struct Now { pub v: [f64; NB], pub hit: f64, pub n: u64 }

fn med(v: &mut [f32]) -> f32 { if v.is_empty() { return 0.0; } let m = v.len() / 2; *v.select_nth_unstable_by(m, f32::total_cmp).1 }
fn pct(v: &mut [f32], p: f32) -> f32 { if v.is_empty() { return 0.0; } let i = ((v.len() - 1) as f32 * p) as usize; *v.select_nth_unstable_by(i, f32::total_cmp).1 }

/// Peaks that stand clear of their surroundings, with how clear (1 = as strong as the song's big ones nearby).
fn peaks(o: &[f32], shape: impl Fn(usize) -> [u8; NB], gap: f32) -> Vec<Hit> {
    let n = o.len();
    if n < 16 { return vec![]; }
    // What counts as big here: the top of the last and next six seconds, never far below the song's own top.
    let block = FPS as usize;
    let tops: Vec<f32> = o.chunks(block).map(|c| c.iter().cloned().fold(0.0, f32::max)).collect();
    let whole = pct(&mut tops.clone(), 0.8);
    let big: Vec<f32> = (0..tops.len()).map(|i| pct(&mut tops[i.saturating_sub(6)..(i + 7).min(tops.len())].to_vec(), 0.75).max(whole * 0.3)).collect();
    let mut out: Vec<Hit> = Vec::new();
    for i in 0..n {
        let v = o[i];
        if v <= 0.0 || v < o[i.saturating_sub(4)..(i + 5).min(n)].iter().cloned().fold(0.0, f32::max) { continue; }
        let mut near = o[i.saturating_sub(50)..(i + 51).min(n)].to_vec();
        let floor = med(&mut near);
        let s = (v - floor * 1.6) / (big[i / block] - floor * 0.6).max(1e-4);
        if s < 0.08 { continue; }
        let t = i as f32 / FPS as f32;
        match out.last_mut() {
            Some(l) if t - l.t < gap => if s > l.s { *l = Hit { t, s: s.min(1.2), shape: shape(i) } },
            _ => out.push(Hit { t, s: s.min(1.2), shape: shape(i) }),
        }
    }
    out
}

/// The beat grid: the tempo around each moment, then the run of beats that best fits both it and the hits.
fn grid(o: &[f32]) -> (Vec<usize>, f32) {
    let n = o.len();
    let (lo, hi) = ((FPS * 60.0 / 190.0) as usize, (FPS * 60.0 / 62.0) as usize);
    if n < hi * 6 { return (vec![], 0.0); }
    let m = o.iter().sum::<f32>() / n as f32;
    let sd = (o.iter().map(|x| (x - m).powi(2)).sum::<f32>() / n as f32).sqrt().max(1e-6);
    let z: Vec<f32> = o.iter().map(|x| ((x - m) / sd).clamp(-1.0, 6.0)).collect();
    let (span, hop) = ((FPS * 12.0) as usize, (FPS * 3.0) as usize);
    let mut per = Vec::new();
    let mut at = 0;
    while at < n {
        let (a, b) = (at.saturating_sub(span / 2), (at + span / 2).min(n));
        let mut ac = vec![0.0f32; hi * 2 + 2];
        for (lag, x) in ac.iter_mut().enumerate().skip(lo) { if a + lag < b { *x = (a..b - lag).step_by(2).map(|i| z[i] * z[i + lag]).sum::<f32>() / ((b - lag - a) / 2).max(1) as f32; } }
        // A true beat also lines up two beats on. People tap near 120.
        per.push((lo..=hi).map(|l| { let bpm = 60.0 * FPS as f32 / l as f32; let w = (-0.5 * ((bpm / 122.0).log2() / 0.7).powi(2)).exp(); (l, (ac[l] + 0.5 * ac[2 * l].max(ac[2 * l + 1])) * w) }).max_by(|x, y| x.1.total_cmp(&y.1)).unwrap().0 as f32);
        at += hop;
    }
    let smooth: Vec<f32> = (0..per.len()).map(|i| med(&mut per[i.saturating_sub(3)..(i + 4).min(per.len())].to_vec())).collect();
    let p = |i: usize| { let x = i as f32 / hop as f32; let a = (x as usize).min(smooth.len() - 1); smooth[a] };
    let (mut best, mut from) = (vec![0.0f32; n], vec![usize::MAX; n]);
    for i in 0..n {
        let q = p(i);
        let (a, b) = ((i as f32 - q * 1.8).max(0.0) as usize, (i as f32 - q * 0.55).max(0.0) as usize);
        let mut top = (0.0f32, usize::MAX);
        for j in a..b { let e = ((i - j) as f32 / q).ln(); let s = best[j] - 90.0 * e * e; if s > top.0 { top = (s, j); } }
        best[i] = z[i] + top.0;
        from[i] = top.1;
    }
    let tail = n - (p(n - 1) as usize * 2).min(n);
    let mut i = (tail..n).max_by(|a, b| best[*a].total_cmp(&best[*b])).unwrap_or(n - 1);
    let mut out = vec![i];
    while from[i] != usize::MAX { i = from[i]; out.push(i); }
    out.reverse();
    (out, 60.0 * FPS as f32 / med(&mut smooth.clone()))
}

pub fn listen(path: &str, d: &[i16], stop: impl Fn() -> bool) -> Option<Map> {
    let n = d.len() / HOP;
    if n < 8 { return None; }
    let mut fft = Fft::new();
    let hz = RATE / (2 * fft.half()) as f64;
    let win: Vec<f32> = (0..WIN).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / WIN as f64).cos()) as f32).collect();
    // Narrow bands for spotting hits, twelve to the octave.
    let mut fine: Vec<(usize, usize)> = Vec::new();
    let mut f = 32.0f64;
    while f < 15000.0 { let (a, b) = ((f / hz).round().max(1.0) as usize, (f * 2f64.powf(1.0 / 12.0) / hz).round() as usize); if fine.last().is_none_or(|l| a >= l.1) { fine.push((a, b.max(a + 1))); f = (b.max(a + 1)) as f64 * hz; } else { f *= 1.03; } }
    let nf = fine.len();
    let zone = |lo: f64, hi: f64| -> Vec<usize> { (0..nf).filter(|&k| { let c = (fine[k].0 + fine[k].1) as f64 / 2.0 * hz; c >= lo && c < hi }).collect() };
    let (kick, body, crack, hats) = (zone(30.0, 125.0), zone(150.0, 420.0), zone(1500.0, 6500.0), zone(6800.0, 15000.0));
    let bars: Vec<(usize, usize)> = (0..NB).map(|k| { let e = |k: usize| 30.0 * (16000.0f64 / 30.0).powf(k as f64 / NB as f64) / hz; let a = (e(k).round() as usize).clamp(1, fft.half() - 2); (a, (e(k + 1).round() as usize).clamp(a + 1, fft.half() - 1)) }).collect();
    let mut db = vec![[0.0f32; NB]; n];
    let mut talk = vec![0.0f32; n];
    let (mut all, mut ok, mut os, mut oh) = (vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n], vec![0.0f32; n]);
    let mut shapes = vec![[0u8; NB]; n];
    let mut past: Vec<Vec<f32>> = vec![vec![0.0; nf]; 3];
    let near: Vec<usize> = bars.iter().map(|b| { let c = (b.0 + b.1) / 2; (0..nf).min_by_key(|&k| ((fine[k].0 + fine[k].1) / 2).abs_diff(c)).unwrap_or(0) }).collect();
    let mut pows = [vec![0.0f32; fft.half()], vec![0.0f32; fft.half()]];
    for i in 0..n {
        if i % 2048 == 0 && stop() { return None; }
        // Two moments share one transform.
        if i % 2 == 0 { fft.pair(d, (i * HOP) as i64 - WIN as i64 / 2, ((i + 1) * HOP) as i64 - WIN as i64 / 2, &win, &mut pows); }
        let pw = &pows[i % 2];
        for (k, &(a, b)) in bars.iter().enumerate() { db[i][k] = 10.0 * (pw[a..b].iter().sum::<f32>() / (b - a) as f32 + 1e-12).log10(); }
        let v: Vec<f32> = fine.iter().map(|&(a, b)| (1.0 + 2500.0 * (pw[a..b].iter().sum::<f32>() / (b - a) as f32).sqrt()).ln()).collect();
        let mut rise = vec![0.0f32; nf];
        if i >= 3 { let old = &past[(i - 2) % 3]; for k in 0..nf { rise[k] = (v[k] - old[k.saturating_sub(1)..(k + 2).min(nf)].iter().cloned().fold(0.0, f32::max)).max(0.0); } }
        let part = |z: &[usize]| if z.is_empty() { 0.0 } else { z.iter().map(|&k| rise[k]).sum::<f32>() / z.len() as f32 };
        // A hit lifts many pitches at once; a sung note only its own few.
        let wide = rise.iter().filter(|r| **r > 0.22).count() as f32 / nf as f32;
        let (lo, hi) = (part(&kick), part(&crack));
        all[i] = (rise.iter().sum::<f32>() / nf as f32) * (0.25 + 1.5 * wide) + 0.45 * lo * (0.3 + wide);
        ok[i] = lo;
        os[i] = (part(&body) * hi).sqrt() + 0.5 * hi * wide;
        oh[i] = part(&hats);
        let top = rise.iter().cloned().fold(0.3, f32::max);
        for k in 0..NB { shapes[i][k] = (rise[near[k]] / top * 255.0) as u8; }
        past[i % 3] = v;
    }
    // Sound without the clicks: the middle of each short stretch.
    let mut calm = vec![[0.0f32; NB]; n];
    for k in 0..NB { let mut w = [0.0f32; 9]; for i in 0..n { for (j, x) in w.iter_mut().enumerate() { *x = db[(i + j).saturating_sub(4).min(n - 1)][k]; } calm[i][k] = med(&mut w); } }
    let vocal: Vec<usize> = (0..NB).filter(|&k| { let c = 30.0 * (16000.0f64 / 30.0).powf((k as f64 + 0.5) / NB as f64); (260.0..4200.0).contains(&c) }).collect();
    for i in 0..n { talk[i] = 10.0 * (vocal.iter().map(|&k| 10f32.powf(calm[i][k] / 10.0)).sum::<f32>() / vocal.len() as f32 + 1e-12).log10(); }
    if stop() { return None; }
    // Each bar against its own surroundings: quiet for it is down, loud for it is up.
    let fit = |src: &dyn Fn(usize) -> f32, range: f32| -> Vec<f32> {
        let step = 32usize;
        let top = pct(&mut (0..n).step_by(8).map(src).collect::<Vec<_>>(), 0.97);
        let (mut los, mut his) = (Vec::new(), Vec::new());
        let mut c = 0;
        while c < n + step { let (a, b) = (c.saturating_sub(250).min(n - 1), (c + 250).min(n)); let mut w: Vec<f32> = (a..b).step_by(4).map(src).collect(); los.push(pct(&mut w, 0.12)); his.push(pct(&mut w, 0.96)); c += step; }
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let (j, u) = (i / step, (i % step) as f32 / step as f32);
            let (l, h) = (los[j] * (1.0 - u) + los[(j + 1).min(los.len() - 1)] * u, his[j] * (1.0 - u) + his[(j + 1).min(his.len() - 1)] * u);
            // A quiet passage stays quieter than a loud one, and silence is nothing at all.
            let h = h.max(top - 22.0).max(-84.0);
            // A sound that hardly changes rests around the middle instead of pinning its bar to the top.
            let pad = (range - (h - l)).max(0.0);
            let (l, h) = ((l - pad * 0.6).max(h - 34.0), h + pad * 0.4);
            out.push(((src(i) - l) / (h - l)).clamp(0.0, 1.15));
        }
        out
    };
    let say = fit(&|i| talk[i], 9.0);
    let mut levels = vec![[0u8; NB]; n];
    for k in 0..NB {
        let x = fit(&|i| calm[i][k], 11.0);
        let mut held = 0.0f32;
        for i in 0..n { held = x[i].max(held * 0.90); levels[i][k] = (held.min(1.0).powf(1.5) * 255.0) as u8; }
        if k % 8 == 0 && stop() { return None; }
    }
    let mut held = 0.0f32;
    let voice = say.iter().map(|x| { held = x.max(held * 0.90); (held.min(1.0).powf(1.4) * 255.0) as u8 }).collect();
    let shape = |i: usize| { let mut s = shapes[i]; for j in 1..=2 { if let Some(x) = shapes.get(i + j) { for k in 0..NB { s[k] = s[k].max(x[k]); } } } s };
    let hits = peaks(&all, shape, 0.10);
    let drums = [peaks(&ok, shape, 0.12), peaks(&os, shape, 0.12), peaks(&oh, shape, 0.07)];
    let (g, bpm) = grid(&all);
    let roof = pct(&mut all.clone(), 0.98).max(1e-4);
    let beats = g.into_iter().map(|i| { let near = all[i.saturating_sub(5)..(i + 6).min(n)].iter().cloned().fold(0.0, f32::max) / roof; Hit { t: i as f32 / FPS as f32, s: (0.25 + 0.75 * near).min(1.0), shape: shape(i) } }).collect();
    Some(Map { path: path.into(), levels, voice, hits, drums, beats, bpm })
}

/// How much of a hit is left `dt` seconds after it. It starts a touch early: eyes are quicker than the screen.
fn ring(dt: f64) -> f64 { let dt = dt + 0.012; if dt < 0.0 { 0.0 } else if dt < 0.012 { dt / 0.012 } else { (-(dt - 0.012) / 0.15).exp() } }
/// The strongest hit still sounding at `t`: how much of it is left, and its place in the list.
fn sounding(l: &[Hit], t: f64, least: f32) -> Option<(f64, usize)> {
    let end = l.partition_point(|h| (h.t as f64) < t + 0.012);
    l[..end].iter().enumerate().rev().take_while(|(_, h)| t - (h.t as f64) < 0.9).filter(|(_, h)| h.s >= least).map(|(i, h)| (ring(t - h.t as f64) * (0.35 + 0.65 * h.s.min(1.0) as f64), i)).max_by(|a, b| a.0.total_cmp(&b.0))
}
impl Map {
    /// `power` and `voice` are 1 as designed; `keen` is 0 (only the biggest hits) to 1 (nearly all).
    pub fn at(&self, engine: &str, t: f64, power: f64, keen: f64, voice: f64) -> Now {
        let mut out = Now { v: [0.0; NB], hit: 0.0, n: 0 };
        let x = t * FPS;
        if x < 0.0 || x as usize + 1 >= self.levels.len() { return out; }
        let (i, u) = (x as usize, x.fract());
        let mix = |a: u8, b: u8| (a as f64 * (1.0 - u) + b as f64 * u) / 255.0;
        let say = mix(self.voice[i], self.voice[i + 1]);
        let least = (0.85 - 0.75 * keen.clamp(0.0, 1.0)) as f32;
        let sung = engine == "voice";
        for k in 0..NB {
            let l = mix(self.levels[i][k], self.levels[i + 1][k]);
            // From the middle to the right the bars belong to the voice: they rise and fall with its syllables.
            let right = ((k as f64 - 15.0) / 9.0).clamp(0.0, 1.0);
            let sing = l * (0.35 + 0.85 * say) * (0.9 + 0.35 * right);
            out.v[k] = if sung { (l * 0.35 * (1.0 - right) + sing * right) * 1.25 * voice } else { l * 0.55 * (1.0 - right) + sing * right * 0.95 * voice };
        }
        let mut add = |h: Option<(f64, usize)>, l: &[Hit], gain: f64, place: &dyn Fn(f64) -> f64| -> f64 {
            let Some((e, j)) = h else { return 0.0 };
            for k in 0..NB { let own = l[j].shape[k] as f64 / 255.0; out.v[k] += e * gain * power * (0.45 + 0.55 * own) * place(k as f64 / (NB as f64 - 1.0)); }
            e
        };
        let (e, n) = match engine {
            "drums" => {
                let bump = |c: f64, w: f64| move |x: f64| (-((x - c) / w).powi(2)).exp();
                let (a, b, c) = (sounding(&self.drums[0], t, least), sounding(&self.drums[1], t, least), sounding(&self.drums[2], t, least));
                let e = add(a, &self.drums[0], 1.25, &bump(0.06, 0.26)).max(add(b, &self.drums[1], 1.1, &bump(0.46, 0.20)) * 0.8);
                add(c, &self.drums[2], 0.75, &bump(0.92, 0.20));
                (e, a.map_or(0, |x| x.1 as u64 + 1))
            }
            "pulse" => { let h = sounding(&self.beats, t, 0.0); (add(h, &self.beats, 1.0, &|x| 1.0 - 0.35 * x), h.map_or(0, |x| x.1 as u64 + 1)) }
            _ => { let h = sounding(&self.hits, t, least); (add(h, &self.hits, if sung { 0.4 } else { 1.1 }, &|x| 1.0 - 0.25 * x), h.map_or(0, |x| x.1 as u64 + 1)) }
        };
        (out.hit, out.n) = ((e * power.min(1.5)).min(1.0), n);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn song(secs: f64, f: impl Fn(f64) -> f64) -> Vec<i16> { (0..(secs * RATE) as usize).map(|i| (f(i as f64 / RATE).clamp(-1.0, 1.0) * 32000.0) as i16).collect() }
    fn noise(t: f64) -> f64 { let x = (t * RATE).round() * 12.9898; (x.sin() * 43758.5453).fract() }
    /// Drum hits at known times over a steady chord: found on time, and nothing found in between.
    #[test]
    fn finds_the_hits_and_only_the_hits() {
        let at: Vec<f64> = (0..24).map(|i| 1.0 + i as f64 * 0.5).collect();
        let a2 = at.clone();
        let d = song(14.0, move |t| {
            let bed = 0.08 * ((t * 440.0 * 6.283).sin() + (t * 660.0 * 6.283 + 0.6 * (t * 5.0 * 6.283).sin()).sin());
            let hit: f64 = a2.iter().map(|h| t - h).filter(|x| (0.0..0.3).contains(x)).map(|x| (-x * 28.0).exp() * (0.45 * noise(t) + 0.45 * (x * 70.0 * 6.283).sin())).sum();
            bed + hit
        });
        let m = listen("x", &d, || false).unwrap();
        for h in &at { assert!(m.hits.iter().any(|x| (x.t as f64 - h).abs() < 0.03 && x.s > 0.5), "missed the hit at {h}"); }
        let extra = m.hits.iter().filter(|x| x.t > 0.3 && x.s > 0.4 && !at.iter().any(|h| (x.t as f64 - h).abs() < 0.05)).count();
        assert_eq!(extra, 0, "{:?}", m.hits.iter().map(|x| (x.t, x.s)).collect::<Vec<_>>());
        assert!((m.bpm - 120.0).abs() < 3.0, "{}", m.bpm);
        for e in ["hits", "drums", "pulse", "voice"] {
            let (on, off) = (m.at(e, 5.02, 1.0, 0.5, 1.0), m.at(e, 5.45, 1.0, 0.5, 1.0));
            assert!(on.hit > 0.5 && off.hit < 0.15, "{e}: {} then {}", on.hit, off.hit);
            assert!(on.v.iter().sum::<f64>() > off.v.iter().sum::<f64>() * 1.15, "{e} jumps");
        }
    }
    /// Syllables come and go: the right-hand bars must rise and fall with them.
    #[test]
    fn the_right_side_follows_a_voice() {
        let d = song(12.0, |t| { let syl = (t * 2.5).fract(); let e = if syl < 0.55 { (syl / 0.55 * 3.1416).sin() } else { 0.0 }; e * (1..26).map(|k| (t * 210.0 * k as f64 * 6.283).sin() / (k as f64).sqrt()).sum::<f64>() * 0.12 });
        let m = listen("x", &d, || false).unwrap();
        for e in ["hits", "voice"] {
            let v: Vec<f64> = (0..400).map(|i| { let n = m.at(e, 4.0 + i as f64 / 60.0, 0.0, 0.5, 1.0); n.v[26..36].iter().sum::<f64>() / 10.0 }).collect();
            let (lo, hi) = (v.iter().cloned().fold(9.0, f64::min), v.iter().cloned().fold(0.0, f64::max));
            assert!(hi > 0.6 && lo < 0.25 * hi, "{e}: {lo} to {hi}");
        }
    }
    #[test]
    fn silence_and_scraps_are_fine() {
        assert!(listen("x", &[0; 100], || false).is_none());
        let m = listen("x", &vec![0; 64000], || false).unwrap();
        assert!(m.hits.is_empty() && m.at("hits", 1.0, 1.0, 0.5, 1.0).v.iter().all(|v| *v < 0.3), "{:?}", m.at("hits", 1.0, 1.0, 0.5, 1.0).v);
        m.at("pulse", 99.0, 1.0, 0.5, 1.0);
    }
    /// Numbers for real songs: `SONGS=folder cargo test --release real_songs -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_songs() {
        let dir = std::env::var("SONGS").unwrap();
        let out = std::env::var("OUT").unwrap();
        for f in std::fs::read_dir(dir).unwrap().flatten() {
            let p = f.path();
            let Some(d) = crate::viz::decode(&p.to_string_lossy()) else { println!("cannot read {p:?}"); continue };
            let t0 = std::time::Instant::now();
            let m = listen("x", &d, || false).unwrap();
            let took = t0.elapsed().as_secs_f64();
            let secs = d.len() as f64 / RATE;
            let name = p.file_stem().unwrap().to_string_lossy()[6..12].to_string();
            let mut csv = String::new();
            for i in 0..(secs * 60.0) as usize { let t = i as f64 / 60.0; for e in ["hits", "voice"] { let n = m.at(e, t, 1.0, 0.5, 1.0); csv += &format!("{:.3},{},", n.hit, n.v.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(",")); } csv.push('\n'); }
            std::fs::write(format!("{out}/{name}.csv"), csv).unwrap();
            std::fs::write(format!("{out}/{name}.hits"), m.hits.iter().map(|h| format!("{:.3} {:.2}\n", h.t, h.s)).collect::<String>()).unwrap();
            std::fs::write(format!("{out}/{name}.beats"), m.beats.iter().map(|h| format!("{:.3} {:.2}\n", h.t, h.s)).collect::<String>()).unwrap();
            let raw: Vec<u8> = d.iter().flat_map(|x| x.to_le_bytes()).collect();
            std::fs::write(format!("{out}/{name}.raw"), raw).unwrap();
            let strong = m.hits.iter().filter(|h| h.s >= 0.475).count();
            println!("{name} {secs:6.0}s heard in {took:4.1}s  {:5.1} bpm  hits/s {:.2} (shown {:.2})  kick {:.2} snare {:.2} hat {:.2}", m.bpm, m.hits.len() as f64 / secs, strong as f64 / secs, m.drums[0].len() as f64 / secs, m.drums[1].len() as f64 / secs, m.drums[2].len() as f64 / secs);
        }
    }
}
