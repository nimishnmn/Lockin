//! Colours and motion helpers (same palette as the lockin' web UI).

use gpui::{px, Animation, AnimationExt, Hsla, IntoElement, Styled};
use std::time::Duration;

/// `0xRRGGBB` + alpha to `Hsla`, usable in `const`.
pub const fn hexa(c: u32, a: f32) -> Hsla {
    let r = ((c >> 16) & 0xff) as f32 / 255.0;
    let g = ((c >> 8) & 0xff) as f32 / 255.0;
    let b = (c & 0xff) as f32 / 255.0;
    let max = if r > g { if r > b { r } else { b } } else if g > b { g } else { b };
    let min = if r < g { if r < b { r } else { b } } else if g < b { g } else { b };
    let l = (max + min) / 2.0;
    if max == min {
        return Hsla { h: 0.0, s: 0.0, l, a };
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    Hsla { h: h / 6.0, s, l, a }
}

pub const fn hex(c: u32) -> Hsla {
    hexa(c, 1.0)
}

pub const BG: Hsla = hex(0x0a1118);
pub const SIDEBAR: Hsla = hexa(0x0c141c, 0.92);
pub const SURFACE: Hsla = hexa(0x111a23, 0.86);
pub const SURFACE_2: Hsla = hexa(0x1a2632, 0.9);
pub const FIELD: Hsla = hexa(0x0d151d, 0.9);
pub const LINE: Hsla = hexa(0xffffff, 0.08);
pub const TEXT: Hsla = hex(0xe8eef2);
pub const MUTED: Hsla = hex(0x8796a5);
pub const ACCENT: Hsla = hex(0x42d392);
pub const SECONDARY: Hsla = hex(0x5bc0eb);
pub const DANGER: Hsla = hex(0xff7a6b);
pub const WARN: Hsla = hex(0xf7b267);

pub fn accent_a(a: f32) -> Hsla {
    ACCENT.opacity(a)
}

/// `#rrggbb` from the document, or the accent.
pub fn parse_hex(s: &str) -> Hsla {
    let t = s.trim().trim_start_matches('#');
    if t.len() == 6 {
        if let Ok(v) = u32::from_str_radix(t, 16) {
            return hex(v);
        }
    }
    ACCENT
}

fn ease_out_quart(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

/// Entrance: fade + 10 px rise, staggered by `index` (40 ms each, capped).
/// The element must be `relative()`. Re-plays whenever `id` changes.
pub fn enter<E>(el: E, id: impl Into<gpui::ElementId>, index: usize) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    let delay = index.min(10) as f32 * 0.04;
    let base = 0.34;
    let total = base + delay;
    el.with_animation(id, Animation::new(Duration::from_secs_f32(total)), move |el, t| {
        let local = ((t * total - delay) / base).clamp(0.0, 1.0);
        let e = ease_out_quart(local);
        el.opacity(e).top(px((1.0 - e) * 10.0))
    })
}

/// Entrance from the left (menus, rows).
pub fn slide_in<E>(el: E, id: impl Into<gpui::ElementId>, index: usize) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    let delay = index.min(10) as f32 * 0.03;
    let base = 0.3;
    let total = base + delay;
    el.with_animation(id, Animation::new(Duration::from_secs_f32(total)), move |el, t| {
        let local = ((t * total - delay) / base).clamp(0.0, 1.0);
        let e = ease_out_quart(local);
        el.opacity(e).left(px((1.0 - e) * -8.0))
    })
}

/// Grow a bar from 0 to `frac` of its track width.
pub fn grow<E>(el: E, id: impl Into<gpui::ElementId>, frac: f32, index: usize) -> impl IntoElement
where
    E: IntoElement + Styled + 'static,
{
    let delay = index.min(10) as f32 * 0.05;
    let base = 0.7;
    let total = base + delay;
    el.with_animation(id, Animation::new(Duration::from_secs_f32(total)), move |el, t| {
        let local = ((t * total - delay) / base).clamp(0.0, 1.0);
        el.w(gpui::relative(frac.max(0.004) * ease_out_quart(local)))
    })
}
