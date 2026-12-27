//! A bell and a warning, made from a few sine waves, so no sound files are needed.
const RATE: u32 = 44_100;

/// (start, pitch, loudness, how fast it dies away) for every partial.
fn parts(name: &str) -> (f32, Vec<(f32, f32, f32, f32)>) {
    let bell = |t: f32, f: f32, v: f32| [(1.0, 1.0, 3.2), (2.0, 0.42, 4.6), (2.76, 0.30, 6.5), (5.4, 0.12, 11.0)].map(|(k, l, d)| (t, f * k, v * l, d));
    if name == "Sosumi" { (0.75, [bell(0.0, 523.0, 0.5), bell(0.14, 415.0, 0.6)].concat().into_iter().map(|(t, f, v, d)| (t, f, v, d * 2.2)).collect()) }
    else { (1.9, [bell(0.0, 1046.5, 0.45), bell(0.11, 1568.0, 0.4)].concat()) }
}
pub fn wav(name: &str) -> Vec<u8> {
    let (len, parts) = parts(name);
    let n = (len * RATE as f32) as u32;
    let mut out = Vec::with_capacity(44 + n as usize * 2);
    out.extend(b"RIFF"); out.extend((36 + n * 2).to_le_bytes()); out.extend(b"WAVEfmt "); out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); out.extend(1u16.to_le_bytes()); out.extend(RATE.to_le_bytes()); out.extend((RATE * 2).to_le_bytes()); out.extend(2u16.to_le_bytes()); out.extend(16u16.to_le_bytes());
    out.extend(b"data"); out.extend((n * 2).to_le_bytes());
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let v: f32 = parts.iter().filter(|p| t >= p.0).map(|&(at, f, v, d)| { let u = t - at; (std::f32::consts::TAU * f * u).sin() * v * (-d * u).exp() * (u * 400.0).min(1.0) }).sum();
        // the last moment goes quiet, so it never ends in a click
        let v = v * 0.55 * ((len - t) * 20.0).min(1.0);
        out.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}
