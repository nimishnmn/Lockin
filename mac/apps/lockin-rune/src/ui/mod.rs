//! The window: wallpaper, visualiser, top bar, the page, the music bar, and what floats above.

pub mod kit; pub mod menus; pub mod sheets;
mod bars; mod calendar; mod corner; mod locks; mod pulse; mod settings; mod tasks; mod tools;
use crate::{state::S, viz};
use kit::*;
use std::sync::LazyLock;
use rune::{BlendMode, ElementShader, ShaderSpec, ShaderUniforms, BackdropBlur, Color, Curve, Easing, El, LiveShape, Shape, Spring, SurfaceFit, Transition, Cx, canvas, col, el, row};

pub fn view(s: &S, cx: &mut Cx<S>) -> El {
    let k = s.pref_num("scale", 100.0) as f32 / 100.0;
    // (Rune gives the window in the points of the zoom it was last drawn at)
    let last = s.zoomed.get();
    let (w, h) = { let (w, h) = cx.window_size(); (w * last, h * last) };
    // the smallest phones show the same layout, a touch smaller
    let k = if phone() { k * (w.min(h) / 400.0).clamp(0.7, 1.0) } else { k };
    cx.zoom(k);
    s.zoomed.set(k);
    let (w, h) = (w / k, h / k);
    viz::resize(w, h);
    let t = s.theme(cx.system_dark());
    let t = if s.corners() && (s.wall.is_some() || s.song_video_on()) { t.on_film() } else { t };
    let narrow = w < 1080.0;
    if phone() {
        let [top, r, low, l] = if s.headless { [40.0, 0.0, 22.0, 0.0] } else { cx.safe_area().map(|x| x / k) };
        let keys = cx.keyboard_inset() / k;
        // the bars step aside while the keyboard is up
        let bars = if keys > 0.0 { 0.0 } else { low + TABS + if s.bar_shown() { if s.pref_on("barMin", false) || s.corners() { 78.0 } else { 104.0 } } else { 0.0 } };
        set_edge(Edge { top, low, keys, side: l.max(r), bars });
    }
    cx.foreground(t.text);
    let mut root = el().w_full().h_full().child(backdrop(s, &t, w, h));
    let front = s.viz()["layer"] == "front";
    let bars = || visualiser(s);
    if !front || s.focus_view { root = root.child(bars()).children(ring_picture(s)); }
    if !s.focus_view {
        // The new page's cards glide in from the side its tab sits on; the old page leaves the other way.
        let d = if s.dir == 0 { 1.0 } else { s.dir as f32 };
        set_motion(d, t.motion, s.pref_on("blurPages", true), s.pref_on("blurScroll", true));
        let zen = s.corners();
        let page = if zen { corner::view(s, &t, w, h, narrow) } else { match s.page { 0 => pulse::view(s, &t, w), 1 => tools::view(s, &t, w), 2 => tasks::view(s, &t, w), 3 => calendar::view(s, &t, w, h), 4 => locks::view(s, &t, w), 5 => settings::view(s, &t, w), _ => settings::about(s, &t, w) } };
        // Switching view, the old one just goes; shared panels fly to their corners.
        let off = if s.dir == 0 { 0.0 } else { -90.0 * d };
        let stage = el().key("stage"); let stage = if zen { stage.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)) } else { stage.w_full().grow(1.0).min_h(0.0).mb(if s.modal.is_none() { edge().keys } else { 0.0 }) };
        let stage = stage.child_exit(if zen { Transition::opacity() } else { Transition::offset(off, 0.0).fade_last(0.02) }).child_exit_motion(Curve::tween(0.09, Easing::EASE_IN)).child(
            // (never blurred as a whole: glass inside a blurred group has nothing behind it to frost)
            page.key(if zen { "page-c".to_string() } else { format!("page-{}", s.page) }).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .transition(Transition::asymmetric(Transition::offset(0.0, 0.0), Transition::offset(off, 0.0).fade_last(0.02))).transition_motion(Curve::tween(0.001, Easing::LINEAR), Curve::tween(0.09, Easing::EASE_IN)));
        root = root.child(col().key("chrome").pin(Some(edge().side), Some(0.0), Some(edge().side), Some(0.0)).child(bars::top(s, &t, w, narrow)).child(stage)
            .transition(Transition::opacity().combined(Transition::scale(1.02))));
        if edge().keys == 0.0 { root = root.children(phone().then(|| bars::tabs(s, &t))).children(bars::music(s, &t, w, narrow)); }
    }
    if front && !s.focus_view { root = root.child(bars()).children(ring_picture(s)); }
    root = root.children(sheets::view(s, &t, w, h)).children(menus::view(s, &t, w, h)).child(toasts(s, &t));
    root = root.children(place_editor(s, &t, w, h));
    if s.focus_view { root = root.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).window_drag().on_press(|s: &mut S| if phone() { s.focus_view = false; })); }
    if s.demo_guide { root = root.child(crate::shell::demo_guide(s)); }
    if s.demo_block { root = root.child(crate::shell::demo_block(w, h)); }
    root
}
fn live() -> &'static LiveShape { &viz::LIVE }

/// The bars, in theme colours, or filled from the film behind them: "wall" takes its bright colours
/// (levels, then a blur), "glass" bends it like a lens and lights the top-left rims.
fn visualiser(s: &S) -> El {
    let full = |e: El| e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let bars = full(canvas(Shape::new()).live_shape(live()));
    let o = s.viz();
    let mode = o["color"].as_str().unwrap_or("");
    let on = s.demo_viz || ((s.play.playing || s.prefs["wallSound"]["viz"] == true) && o["on"] != false);
    if !matches!(mode, "wall" | "glass") || !on || s.saver() { return bars.key("viz"); }
    let look = s.look(s.mode());
    let film = full(el());
    let film = match (&s.wall, &s.play.video) {
        (_, Some(v)) if s.film_shown() => film.video(v, SurfaceFit::Fill),
        (Some(w), _) => match &w.player { Some(p) => film.video(p, SurfaceFit::Fill), None => match s.pic(look["wallpaperAssetPath"].as_str().unwrap_or(""), 2200.0) { Some(p) => film.pixels_fit(&p, SurfaceFit::Fill), None => film.fill(Color::WHITE.alpha(0.7)) } },
        _ => film.fill(Color::WHITE.alpha(0.7)),
    };
    let num = |k: &str, d: f64| o[k].as_f64().unwrap_or(d) as f32 / 100.0;
    let glass = mode == "glass";
    let film = if glass { film.shader(ElementShader::new(&*LENS).uniforms(ShaderUniforms::new().f32(num("refr", 50.0)))) } else { film.shader(ElementShader::new(&*LEVELS).uniforms(ShaderUniforms::new().f32(num("thr", 35.0)).f32(num("mix", 100.0)))) };
    let cut = full(el().fill(Color::BLACK.alpha(0.001))).child(bars).blend_mode(BlendMode::DstIn);
    let g = full(el()).key(format!("viz-{mode}")).child(film).child(cut);
    if glass { g.shader(ElementShader::new(&*RIM)) } else { g.layer_opacity(0.999) }
}
static LEVELS: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(r#"
fn lit(uv: vec2<f32>, thr: f32) -> vec4<f32> {
    let c = rune_sample_srgb(uv).rgb;
    let top = max(max(c.r, c.g), c.b);
    let l = 0.5 * dot(c, vec3<f32>(0.2126, 0.7152, 0.0722)) + 0.5 * top;
    let k = smoothstep(0.0, 1.0, clamp((l - thr) / max(0.04, 1.0 - thr), 0.0, 1.0));
    return vec4<f32>(c / max(top, 0.004) * k, k);
}
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let thr = rune_param(0u); let mixv = rune_param(1u);
    var avg = vec4<f32>(0.0);
    for (var y = 0; y < 5; y++) { for (var x = 0; x < 8; x++) { avg += lit(vec2<f32>((f32(x) + 0.5) / 8.0, 0.5 + (f32(y) + 0.5) / 10.0), thr); } }
    var a = vec3<f32>(1.0);
    if (avg.a > 0.4) { a = avg.rgb / avg.a; }
    var sum = vec4<f32>(0.0); var w = 0.0;
    for (var i = 0; i < 24; i++) {
        let r = sqrt((f32(i) + 0.5) / 24.0); let g = f32(i) * 2.39996;
        let k = 1.0 - 0.6 * r;
        sum += lit(in.uv + vec2<f32>(cos(g), sin(g) * 1.6) * r * 0.045, thr) * k; w += k;
    }
    // where the film is dark there is no colour to take: lean on the average instead
    let sure = smoothstep(0.0, 0.22, sum.a / w);
    let here = mix(a, sum.rgb / max(sum.a, 0.001), sure);
    return rune_from_srgb(vec4<f32>(mix(a, here, mixv), 1.0));
}"#));
static LENS: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let r = rune_param(0u);
    let x = in.uv.x * 240.0;
    let wave = (sin(x / 13.0 + u_rune.time * 1.1) + sin(x / 5.3) * 0.35) * 10.0 * r / 240.0;
    var uv = vec2<f32>(0.5 + (in.uv.x - 0.5) / (1.0 + 0.25 * r) + wave, 0.75 + (in.uv.y - 0.75) / (1.0 + 0.25 * r) - 0.012 * r);
    uv = clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999));
    let c = rune_sample_srgb(uv).rgb;
    return rune_from_srgb(vec4<f32>(mix(c, vec3<f32>(1.0), 0.18), 1.0));
}"#));
static RIM: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let c = rune_sample(in.uv);
    let d = 1.5 / u_rune.size;
    let e = clamp(c.a - rune_sample(in.uv - vec2<f32>(d.x, d.y * 1.6)).a, 0.0, 1.0) * 0.85;
    return vec4<f32>(c.rgb * (1.0 - e) + vec3<f32>(e), c.a);
}"#));

/// Wallpaper (picture, film or the song's film), then a veil that keeps text readable.
fn backdrop(s: &S, t: &crate::theme::T, w: f32, h: f32) -> El {
    let look = s.look(s.mode());
    let blur = look["wallpaperBlur"].as_f64().unwrap_or(0.0) as f32;
    let alpha = s.pref_num("winAlpha", 100.0) as f32 / 100.0;
    let song = s.song_video_on();
    let full = |e: El| e.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let fade = |e: El| e.transition(Transition::opacity()).transition_motion(Curve::tween(0.7, Easing::EASE_IN_OUT), Curve::tween(0.6, Easing::EASE_IN_OUT));
    let mut b = full(el().key("backdrop")).fill(t.bg).opacity(alpha).opacity_motion(SOFT);
    // two slow colour pools, so a bare window still has depth
    if s.wall.is_none() { b = b.child(el().absolute(w * -0.15, h * -0.35).size(w * 0.8, w * 0.8).radial_gradient([0.5, 0.5], w * 0.4, [(0.0, t.accent.alpha(0.20)), (1.0, t.accent.alpha(0.0))]))
        .child(el().absolute(w * 0.5, h * 0.35).size(w * 0.75, w * 0.75).radial_gradient([0.5, 0.5], w * 0.375, [(0.0, t.accent2.alpha(0.13)), (1.0, t.accent2.alpha(0.0))])); }
    if let Some(wl) = &s.wall {
        let e = full(el().key(format!("wall-{}", wl.path.display())));
        let e = match &wl.player { Some(p) => e.video(p, SurfaceFit::Fill), None => match s.pic(look["wallpaperAssetPath"].as_str().unwrap_or(""), 2200.0) { Some(p) => e.pixels_fit(&p, SurfaceFit::Fill), None => e } };
        b = b.child(fade(if blur > 0.5 { e.blur(blur) } else { e }));
    }
    // A film is on the page from the start, all but invisible, so it can load; it fades in once it moves.
    let gone = |e: El| e.transition(Transition::asymmetric(Transition::none(), Transition::opacity())).transition_motion(Curve::tween(0.001, Easing::LINEAR), Curve::tween(0.6, Easing::EASE_IN_OUT));
    if song {
        if let Some((n, v)) = &s.old_film { b = b.child(gone(full(el().key(format!("song-{n}"))).video(v, SurfaceFit::Fill))); }
        if let Some(v) = &s.play.video { b = b.child(gone(full(el().key(format!("song-{}", s.play.n))).video(v, SurfaceFit::Fill).opacity(if s.play.film_on { 1.0 } else { 0.012 }).opacity_motion(Curve::tween(0.7, Easing::EASE_IN_OUT)))); }
    }
    // the corner view leaves the film clear and only shades the corners its panels sit in
    if s.corners() && !s.focus_view {
        let r = w.min(h * 1.6) * 0.46; let shade = |x: f32, y: f32| el().absolute(x - r, y - r).size(r * 2.0, r * 2.0).radial_gradient([0.5, 0.5], r, [(0.0, t.bg.alpha(0.62)), (0.55, t.bg.alpha(0.26)), (1.0, t.bg.alpha(0.0))]);
        b = b.child(full(el().key("shade")).child(shade(0.0, 0.0)).child(shade(w, 0.0)).child(shade(0.0, h)).child(shade(w, h)).transition(Transition::opacity()));
    }
    if (s.wall.is_some() || song) && !s.focus_view && !s.corners() { b = b.child(full(el().key("veil")).gradient(t.bg.alpha(if t.dark { 0.42 } else { 0.78 }), t.bg.alpha(if t.dark { 0.20 } else { 0.42 })).transition(Transition::opacity())); }
    b
}
/// A picture in a circle, at the zoom and place chosen in Settings.
pub fn round_pic(p: &rune::Pixels, ps: &serde_json::Value, r: f32) -> El {
    let n = |k: &str, d: f64| ps[k].as_f64().unwrap_or(d) as f32 / 100.0;
    let z = n("iz", 100.0).max(1.0);
    let room = r * (z - 1.0);
    el().size(r * 2.0, r * 2.0).radius(r).clip_rounded(r).child(el().absolute(-room + n("ix", 0.0) * room, -room + n("iy", 0.0) * room).size(r * 2.0 * z, r * 2.0 * z).pixels_fit(p, SurfaceFit::Fill))
}
/// The picture inside a ring visualiser.
fn ring_picture(s: &S) -> Option<El> {
    let o = s.viz();
    let id = o["style"].as_str()?;
    if !viz::style(id).ring || o["on"] == false || !s.play.playing { return None; }
    let p = s.pic(o["ps"][id]["img"].as_str()?, 700.0)?;
    let [x, y, r] = viz::RING.get();
    (r > 2.0).then(|| round_pic(&p, &o["ps"][id], r).key("ring-pic").absolute(x - r, y - r).border(2.0, Color::WHITE.alpha(0.85)))
}
fn toasts(s: &S, t: &crate::theme::T) -> El {
    col().key("toasts").pin(Some(0.0), None, Some(0.0), Some(if phone() { edge().bars.max(edge().keys) + 14.0 } else if s.bar_shown() { 118.0 } else { 28.0 })).items_center().gap(8.0).motion(SNAP).children(s.toasts.iter().map(|m| {
        let c = if m.bad { Color::srgb(crate::theme::BAD) } else { t.ink };
        row().key(format!("toast-{}", m.id)).role("status").px(16.0).py(11.0).gap(9.0).max_w(if phone() { 340.0 } else { 560.0 }).radius(20.0).center_y().fill(t.pop).backdrop_blur(BackdropBlur::new(30.0).saturate(1.4)).border_gradient(1.0, t.rim, t.rim_low).shadow(10.0, 34.0, Color::BLACK.alpha(0.4))
            .child(icon(if m.bad { "alert" } else { "done" }, 16.0, c)).child(tx(m.text.clone(), t.f(13.0, 600.0), t.text).wrap().shrink())
            .transition(pop(Transition::offset(0.0, 24.0).combined(Transition::scale(0.9)))).transition_motion(Spring::new(0.42, 0.28), Curve::tween(0.18, Easing::EASE_IN))
    }))
}

// ───────── putting the ring where you want it ─────────
pub use pulse::rule_menu;
impl S {
    pub fn place_ring(&mut self) { let o = self.viz(); let id = o["style"].as_str().unwrap_or("trap").to_string(); let (x, y, z) = ring_xyz(&o, &id); self.placing = Some([x, y, z]); self.modal = None; self.focus_view = false; }
    pub fn ring_to(&mut self, x: f64, y: f64, z: f64) {
        let o = self.viz(); let id = o["style"].as_str().unwrap_or("trap").to_string();
        let mut p = o["ps"].clone(); if !p[&id].is_object() { p[&id] = serde_json::json!({}); }
        for (k, v, lo, hi) in [("x", x, 0.0, 100.0), ("y", y, 0.0, 100.0), ("s", z, 8.0, 140.0)] { p[&id][k] = serde_json::json!(v.clamp(lo, hi)); }
        self.set_in("viz", "ps", p); self.feed_viz();
    }
    /// Keep the new place, or go back to where it was.
    pub fn placed(&mut self, keep: bool) { if let Some([x, y, z]) = self.placing.take() { if !keep { self.ring_to(x, y, z); } self.open_settings(1); } }
}
fn ring_xyz(o: &serde_json::Value, id: &str) -> (f64, f64, f64) { let g = |k: &str, d: f64| o["ps"][id][k].as_f64().unwrap_or(d); (g("x", 50.0), g("y", 50.0), g("s", if id == "trap" { 46.0 } else { 60.0 })) }
fn place_editor(s: &S, t: &crate::theme::T, w: f32, h: f32) -> Option<El> {
    s.placing?;
    let o = s.viz(); let id = o["style"].as_str()?;
    let (x, y, z) = ring_xyz(&o, id);
    let side = w.min(h); let px = z as f32 / 100.0 * side; let (cx, cy) = (x as f32 / 100.0 * w, y as f32 / 100.0 * h);
    let bar = floating(t, 20.0).padding(16.0).gap(12.0).w(420.0_f32.min(w - 24.0)).hit().child(field_slider(t, "pl-s", "Size", format!("{z:.0}%"), z, 8.0, 140.0, 1.0, move |s, v, _, _| s.ring_to(x, y, v)))
        .child(row().w_full().justify_between().center_y().child(btn(t, "pl-c", "target", "Centre", false, move |s, _| s.ring_to(50.0, 50.0, z))).child(row().gap(8.0).child(btn(t, "pl-n", "", "Cancel", false, |s, _| s.placed(false))).child(btn(t, "pl-y", "check", "Done", true, |s, _| s.placed(true)))));
    Some(el().key("placer").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(Color::BLACK.alpha(0.35)).transition(Transition::opacity())
        .child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).key("placer-pad").hit().cursor(rune::Cursor::Move).on_drag(move |s: &mut S, d, _| {
            // snaps to the middle when close
            let snap = |v: f32| if (v - 50.0).abs() < 1.2 { 50.0 } else { v as f64 };
            s.ring_to(snap(d.x / d.w * 100.0), snap(d.y / d.h * 100.0), z)
        }))
        .child(el().absolute(cx - px / 2.0, cy - px / 2.0).size(px, px).radius(px / 2.0).border(2.0, t.accent))
        .child(el().absolute(cx - 5.0, cy - 5.0).size(10.0, 10.0).radius(5.0).fill(t.accent)).child(row().pin(Some(0.0), None, Some(0.0), Some(34.0 + edge().low)).justify_center().child(bar)))
}
