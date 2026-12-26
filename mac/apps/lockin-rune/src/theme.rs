//! Colours, type and glass for the current mode, worked out from the saved appearance.

use rune::{Color, Family, TextStyle};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct T {
    pub dark: bool, pub accent: Color, pub accent2: Color, pub on_accent: Color, pub ink: Color,
    pub text: Color, pub muted: Color, pub faint: Color, pub bg: Color, pub bg2: Color,
    /// Card, floating panel (menus, sheets) and the two item fills inside them.
    pub panel: Color, pub pop: Color, pub item: Color, pub item_hi: Color,
    pub line: Color, pub rim: Color, pub rim_low: Color, pub glow: Color, pub blur: f32, /// Motion blur strength, 0 to 1.
    pub motion: f32, pub fs: f32, pub calm: bool, /// Corner roundness, 1 as designed.
    pub round: f32,
}
pub const OK: u32 = 0x4ade80;
pub const WARN: u32 = 0xfbbf24;
pub const BAD: u32 = 0xf87171;
pub const NEUTRAL: u32 = 0x9aa0ac;
pub const PALETTE: [u32; 8] = [0x60a5fa, 0xf472b6, 0x4ade80, 0xfbbf24, 0xa78bfa, 0x22d3ee, 0xfb923c, 0xf87171];
/// A ready-made look: the backdrop, the panels on it, two text colours, and the accents it starts with.
pub struct Theme { pub id: &'static str, pub name: &'static str, pub light: bool, pub bg: u32, pub bg2: u32, pub text: u32, pub muted: u32, pub a: &'static str, pub b: &'static str }
const fn th(id: &'static str, name: &'static str, light: bool, c: [u32; 4], a: &'static str, b: &'static str) -> Theme { Theme { id, name, light, bg: c[0], bg2: c[1], text: c[2], muted: c[3], a, b } }
pub const THEMES: [Theme; 28] = [
    th("system", "System", false, [0x0a0b0e, 0x15161b, 0xf5f5f7, 0xa3a7b1], "#42d392", "#5bc0eb"),
    th("dark", "Dark", false, [0x0a0b0e, 0x15161b, 0xf5f5f7, 0xa3a7b1], "#42d392", "#5bc0eb"),
    th("ocean", "Ocean", false, [0x06161a, 0x0d2328, 0xeffcfb, 0x9fc3c8], "#22d3ee", "#60a5fa"),
    th("forest", "Forest", false, [0x0a140d, 0x132117, 0xf4fbef, 0xa9bfa3], "#4ade80", "#a3e635"),
    th("sunset", "Sunset", false, [0x171011, 0x241a1b, 0xfff7f0, 0xd0aca0], "#fb923c", "#f472b6"),
    th("violet", "Violet", false, [0x11101b, 0x1b1930, 0xf8f3ff, 0xb9afd5], "#a78bfa", "#f472b6"),
    th("midnight", "Midnight", false, [0x060a18, 0x0e1530, 0xf1f4ff, 0x9fabd0], "#6d8bff", "#38bdf8"),
    th("crimson", "Crimson", false, [0x14060a, 0x240c13, 0xfff1f2, 0xd3a0a9], "#ff3b5c", "#ff8a5b"),
    th("sakura", "Sakura", false, [0x170d14, 0x271622, 0xfff2f8, 0xd8aec5], "#ff8fc0", "#c4a1ff"),
    th("ember", "Ember", false, [0x130b06, 0x23150c, 0xfff5ea, 0xd2b094], "#ff7a1a", "#ffc247"),
    th("gold", "Gold", false, [0x100e07, 0x1f1b0f, 0xfffaea, 0xc9bd96], "#f5c451", "#e88d3c"),
    th("mint", "Mint", false, [0x061311, 0x0e221e, 0xeffdf8, 0x9dc7bb], "#2ee6a8", "#7dd3fc"),
    th("neon", "Neon", false, [0x09060f, 0x160e24, 0xfaf5ff, 0xb3a3cf], "#ff2bd6", "#00e5ff"),
    th("cyber", "Cyber", false, [0x0a0a05, 0x18180c, 0xfcfce8, 0xb9b98d], "#f7f01b", "#00e5ff"),
    th("matrix", "Matrix", false, [0x030a05, 0x08170c, 0xe6ffe9, 0x86b890], "#26ff5c", "#9dff57"),
    th("nordic", "Nordic", false, [0x1b212c, 0x272f3d, 0xeceff4, 0xaab6cb], "#88c0d0", "#b48ead"),
    th("dracula", "Vampire", false, [0x191a24, 0x282a3a, 0xf8f8f2, 0xaab0d4], "#bd93f9", "#ff79c6"),
    th("tokyo", "Tokyo", false, [0x13141f, 0x1e2032, 0xd9e0fb, 0x959fc8], "#7aa2f7", "#bb9af7"),
    th("coffee", "Coffee", false, [0x140f0b, 0x231a14, 0xf8efe4, 0xc2ab95], "#d9a066", "#e07a5f"),
    th("slate", "Slate", false, [0x10151b, 0x1b232c, 0xeef3f8, 0x9fb0c1], "#94b8d8", "#64d2c0"),
    th("mono", "Mono", false, [0x080808, 0x151515, 0xfafafa, 0x9d9d9d], "#f2f2f2", "#8a8a8a"),
    th("black", "Pure black", false, [0x000000, 0x0b0b0c, 0xffffff, 0x9a9aa2], "#42d392", "#5bc0eb"),
    th("light", "Light", true, [0xeef1ee, 0xffffff, 0x16212a, 0x5c6b7a], "#42d392", "#5bc0eb"),
    th("sky", "Sky", true, [0xe4eef9, 0xfbfdff, 0x122238, 0x566b87], "#2f7cf6", "#22b8cf"),
    th("sand", "Sand", true, [0xf1e9dc, 0xfffcf6, 0x2b2118, 0x7a6a57], "#c9712b", "#8b9a46"),
    th("blossom", "Blossom", true, [0xfbe9ef, 0xfffafc, 0x331a26, 0x86616f], "#e8457c", "#9b6bdf"),
    th("matcha", "Matcha", true, [0xe8efdf, 0xfcfef8, 0x1b2815, 0x5f7053], "#5c9a3c", "#c79a2e"),
    th("custom", "Neutral", false, [0x0a0b0e, 0x15161b, 0xf5f5f7, 0xa3a7b1], "", ""),
];
/// The theme with this id; anything unknown (an old or newer file) gets the neutral one.
pub fn preset(id: &str) -> &'static Theme { THEMES.iter().find(|x| x.id == id).unwrap_or(&THEMES[THEMES.len() - 1]) }

pub fn hex(s: &str) -> Option<Color> { u32::from_str_radix(s.trim().trim_start_matches('#'), 16).ok().filter(|_| s.trim().trim_start_matches('#').len() == 6).map(Color::srgb) }
pub fn lum(h: &str) -> f32 {
    let n = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap_or(0);
    (0.2126 * (n >> 16 & 255) as f32 + 0.7152 * (n >> 8 & 255) as f32 + 0.0722 * (n & 255) as f32) / 255.0
}
/// `a`: this mode's saved appearance. `glass`: tint and rim settings. `saver`: no live blur.
pub fn build(a: &Value, glass: &Value, fs: f64, system_dark: bool, saver: bool) -> T {
    let g = |k: &str, d: f64| a[k].as_f64().unwrap_or(d) as f32;
    let name = a["theme"].as_str().unwrap_or("system");
    let p = if name == "system" && !system_dark { preset("light") } else { preset(name) };
    let (light, text, muted) = (p.light, p.text, p.muted);
    let hx = a["primaryColor"].as_str().unwrap_or("#42d392");
    let accent = hex(hx).unwrap_or(Color::srgb(0x42d392));
    let accent2 = a["secondaryColor"].as_str().and_then(hex).unwrap_or(Color::srgb(0x5bc0eb));
    // Theme strength: down to plain grey at 0, up to the accent washing over it at 2.
    let k = (g("themeTint", 100.0) / 100.0).clamp(0.0, 2.0);
    let wash = |c: u32, plain: u32| if k <= 1.0 { Color::srgb(plain).mix(Color::srgb(c), k) } else { Color::srgb(c).mix(accent, (k - 1.0) * if light { 0.22 } else { 0.16 }) };
    let (bg, bg2) = if light { (wash(p.bg, 0xf0f0f0), wash(p.bg2, 0xffffff)) } else { (wash(p.bg, 0x0b0b0c), wash(p.bg2, 0x161617)) };
    let on = glass["on"].as_bool().unwrap_or(true);
    let tint = glass["tint"].as_str().unwrap_or("smoke");
    let frost = on && tint == "frost";
    let dark = !(light || frost);
    let (text, muted) = if frost && !light { (0x14171c, 0x4b5360) } else { (text, muted) };
    let base = if frost { Color::srgb(0xf4f4f2) } else if tint == "accent" && on { bg2.mix(accent, 0.22) } else { bg2 };
    // Frost is a light glass with dark words: what lies under them has to be light as well.
    let (bg, bg2) = if frost && !light { (Color::srgb(0xe6e8eb), Color::srgb(0xf4f4f2)) } else { (bg, bg2) };
    let see = g("widgetTransparency", 0.12).clamp(0.0, 0.98);
    let alpha = ((1.0 - see) * if on { if frost { 1.25 } else { 1.12 } } else { 1.5 }).clamp(if frost && !light { 0.42 } else { 0.03 }, 1.0);
    let ov = if dark { Color::WHITE } else { Color::BLACK };
    T {
        dark, accent, accent2, on_accent: if lum(hx) > 0.6 { Color::srgb(0x0b0b0d) } else { Color::WHITE },
        ink: if dark { accent.mix(Color::WHITE, 0.12) } else { accent.mix(Color::srgb(0x0b0d10), 0.35) },
        text: Color::srgb(text), muted: Color::srgb(muted), faint: Color::srgb(muted).alpha(0.55), bg, bg2,
        panel: base.alpha(alpha), pop: base.alpha(if dark { 0.86 } else { 0.92 }), item: ov.alpha(0.055), item_hi: ov.alpha(0.11),
        line: ov.alpha(0.085), rim: if glass["edge"].as_bool() == Some(true) { accent.alpha(0.6) } else { Color::WHITE.alpha(if dark { 0.17 } else { 0.7 }) },
        rim_low: ov.alpha(0.05), glow: accent.alpha(if tint == "accent" { 0.2 } else { 0.10 }),
        motion: if saver || a["motionBlurEnabled"] != true { 0.0 } else { g("motionBlur", 50.0) / 100.0 },
        blur: if saver { 0.0 } else { g("widgetBlur", 22.0) }, fs: fs as f32, calm: saver, round: (g("corners", 100.0) / 100.0).clamp(0.0, 1.5),
    }
}
impl T {
    /// Body text. `w` is the font weight.
    pub fn f(&self, size: f32, w: f32) -> TextStyle { TextStyle::new(size * self.fs, w).lh(size * self.fs * 1.36) }
    /// Display numbers and headings.
    pub fn d(&self, size: f32, w: f32) -> TextStyle { TextStyle::new(size * self.fs, w).lh(size * self.fs * 1.08).family(Family::Named("Space Grotesk")) }
    pub fn m(&self, size: f32) -> TextStyle { TextStyle::new(size * self.fs, 500.0).lh(size * self.fs * 1.3).family(Family::Mono) }
}
impl T {
    /// The corner view lies straight on the film, so it always wears light words on dark glass.
    pub fn on_film(mut self) -> T {
        if self.dark { return self; }
        let w = Color::WHITE;
        (self.dark, self.text, self.muted) = (true, w, Color::srgb(0xb7bec8));
        self.faint = self.muted.alpha(0.55);
        (self.bg, self.bg2) = (Color::srgb(0x0b0b0c), Color::srgb(0x161617));
        (self.panel, self.pop) = (self.bg2.alpha(self.panel.a), self.bg2.alpha(0.86));
        (self.item, self.item_hi, self.line, self.rim_low) = (w.alpha(0.055), w.alpha(0.11), w.alpha(0.085), w.alpha(0.05));
        self.rim = w.alpha(0.17);
        self.ink = self.accent.mix(w, 0.3);
        self
    }
}
