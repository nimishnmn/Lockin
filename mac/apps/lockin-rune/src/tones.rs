//! Colours taken from a song's cover: the strongest one, and the strongest that isn't like it.

use rune::Color;
use rune_kit::Hsv;

pub fn from_cover(w: u32, h: u32, px: &[u8]) -> Option<[Hsv; 2]> {
    const N: usize = 36;
    let mut bin = [[0.0f32; 4]; N]; // weight, hue offset, s, v
    let (mut grey, mut all) = (0.0f32, 0.0f32);
    let step = ((w * h) as usize / 12000).max(1);
    for p in px.chunks_exact(4).step_by(step) {
        if p[3] < 128 { continue; }
        let c = Hsv::from_color(Color::srgb(u32::from_be_bytes([0, p[0], p[1], p[2]])));
        all += 1.0;
        grey += c.v;
        // vivid and bright counts; near-black and near-white say nothing about a cover's colour
        let k = c.s.powf(1.4) * c.v.powf(1.2);
        if c.s < 0.16 || c.v < 0.14 { continue; }
        let b = &mut bin[((c.h / 360.0 * N as f32) as usize).min(N - 1)];
        for (a, x) in b.iter_mut().zip([k, k * (c.h % (360.0 / N as f32)), k * c.s, k * c.v]) { *a += x; }
    }
    if all < 1.0 { return None; }
    let near = |i: usize| bin[(i + N - 1) % N][0] * 0.5 + bin[i][0] + bin[(i + 1) % N][0] * 0.5;
    let best = |ok: &dyn Fn(usize) -> bool| (0..N).filter(|i| ok(*i)).max_by(|a, b| near(*a).total_cmp(&near(*b)));
    let lit = |i: usize| { let b = bin[i]; let w = b[0].max(1e-6); Hsv { h: i as f32 * 360.0 / N as f32 + b[1] / w, s: (b[2] / w * 1.1).clamp(0.45, 0.92), v: (b[3] / w * 1.25).clamp(0.82, 1.0) } };
    let a = best(&|_| true)?;
    // a black and white cover
    if near(a) < all * 0.006 { let v = (grey / all).clamp(0.55, 0.8); return Some([Hsv { h: 0.0, s: 0.0, v }, Hsv { h: 0.0, s: 0.0, v: 1.0 }]); }
    let far = |i: usize| { let d = (i as i32 - a as i32).rem_euclid(N as i32); d.min(N as i32 - d) >= 4 };
    let first = lit(a);
    let second = best(&far).filter(|i| near(*i) > near(a) * 0.07).map(lit).unwrap_or(Hsv { h: (first.h + 34.0) % 360.0, s: first.s * 0.72, v: 1.0 });
    Some([first, second])
}
#[cfg(test)]
mod tests {
    use super::*;
    fn cover(f: impl Fn(u32) -> [u8; 3]) -> Vec<u8> { (0..100 * 100).flat_map(|i| { let c = f(i); [c[0], c[1], c[2], 255] }).collect() }
    #[test]
    fn picks_the_cover_s_colours() {
        let near = |a: f32, b: f32| { let d = (a - b).rem_euclid(360.0); d.min(360.0 - d) < 14.0 };
        // mostly black, a red subject and a little blue
        let [a, b] = from_cover(100, 100, &cover(|i| if i % 10 < 6 { [4, 4, 6] } else if i % 10 < 9 { [220, 30, 30] } else { [40, 90, 230] })).unwrap();
        assert!(near(a.h, 0.0), "{a:?}"); assert!(near(b.h, 224.0), "{b:?}");
        // one colour only: a neighbour of it
        let [a, b] = from_cover(100, 100, &cover(|_| [30, 160, 90])).unwrap();
        assert!(near(a.h, 148.0)); assert!(!near(b.h, a.h));
        // black and white stays so
        let [a, b] = from_cover(100, 100, &cover(|i| [(i % 255) as u8; 3])).unwrap();
        assert_eq!((a.s, b.s), (0.0, 0.0));
    }
}
