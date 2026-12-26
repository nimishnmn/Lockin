/* lockin' — extra music visualiser styles, after well-known music apps.
 *
 * The app's own visualiser (assets/index-*.js) draws Bars, Wave and Ribbons and
 * calls window.__lkViz(preset, ctx, freq, o) for any other preset. It runs at
 * 30 fps; afterwards the app applies mirror, crop, flip, glow and opacity, so
 * those settings work for these styles too.
 *
 * o = { W, H: canvas size · D: max height (px) · O, k: drawn width and left x ·
 *       fill, stroke: themed colour or gradient · c1, c2: [r,g,b] primary and
 *       secondary · a: opacity · grad: gradient switch · thick: line width ·
 *       cv: the canvas (keeps per-style state) · now: frame time in ms }
 */
(function () {
  "use strict";

  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const rgba = (c, a) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;
  const mix = (a, b, t) => [0, 1, 2].map((i) => Math.round(a[i] + (b[i] - a[i]) * t));

  /** Group FFT bins into n log-spaced bands (0..1), like most music apps do. */
  function bands(freq, n) {
    const len = freq.length;
    if (window.__lkVizLinear) {
      // Beat/Trap reactions already laid the spectrum out left→right
      const out = new Float32Array(n);
      for (let i = 0; i < n; i++) {
        const a = Math.floor((i / n) * len), b = Math.max(a + 1, Math.floor(((i + 1) / n) * len));
        let s = 0;
        for (let j = a; j < b; j++) s += freq[j];
        out[i] = s / (b - a) / 255;
      }
      return out;
    }
    const lo = 1;
    const hi = Math.max(lo + n, Math.floor(len * 0.72)); // above ~16 kHz is mostly empty
    const out = new Float32Array(n);
    for (let i = 0; i < n; i++) {
      const a = lo * Math.pow(hi / lo, i / n);
      const b = lo * Math.pow(hi / lo, (i + 1) / n);
      let s = 0;
      let c = 0;
      for (let j = Math.floor(a); j < Math.max(Math.floor(a) + 1, Math.ceil(b)); j++) {
        s += freq[Math.min(len - 1, j)];
        c++;
      }
      // Gentle lift for the treble so the right side isn't always flat.
      out[i] = clamp((s / c / 255) * (1 + (i / n) * 0.45), 0, 1);
    }
    return out;
  }

  /** Fast rise, slow fall: the motion every good meter has. */
  function smooth(st, key, cur, rise, fall) {
    let prev = st[key];
    if (!prev || prev.length !== cur.length) prev = st[key] = new Float32Array(cur.length);
    for (let i = 0; i < cur.length; i++) {
      const k = cur[i] > prev[i] ? rise : fall;
      prev[i] += (cur[i] - prev[i]) * k;
    }
    return prev;
  }

  function state(o, preset) {
    const all = (o.cv._lkViz ||= {});
    const st = (all[preset] ||= { t: o.now });
    st.dt = clamp((o.now - st.t) / 1000, 0, 0.1);
    st.t = o.now;
    return st;
  }

  function roundRect(ctx, x, y, w, h, r) {
    r = Math.min(r, w / 2, h / 2);
    ctx.beginPath();
    ctx.moveTo(x + r, y);
    ctx.arcTo(x + w, y, x + w, y + h, r);
    ctx.arcTo(x + w, y + h, x, y + h, r);
    ctx.arcTo(x, y + h, x, y, r);
    ctx.arcTo(x, y, x + w, y, r);
    ctx.closePath();
  }

  // ── Pills — Apple Music: chunky rounded bars that grow from the centre line.
  function pills(ctx, freq, o) {
    const st = state(o, "pills");
    const n = clamp(Math.round(o.O / 22), 8, 72);
    const v = smooth(st, "v", bands(freq, n), 0.55, 0.16);
    const step = o.O / n;
    const w = Math.max(3, step * 0.56);
    const cy = o.H - o.D / 2;
    ctx.fillStyle = o.grad ? o.fill : rgba(o.c1, o.a);
    for (let i = 0; i < n; i++) {
      const h = Math.max(w, Math.pow(v[i], 1.15) * o.D);
      roundRect(ctx, o.k + i * step + (step - w) / 2, cy - h / 2, w, h, w / 2);
      ctx.fill();
    }
  }

  // ── Cloud — SoundCloud: dense thin bars with a soft reflection underneath.
  function soundcloud(ctx, freq, o) {
    const st = state(o, "soundcloud");
    const n = clamp(Math.floor(o.O / 4), 24, 360);
    const v = smooth(st, "v", bands(freq, n), 0.6, 0.2);
    const step = o.O / n;
    const w = Math.max(1, step - 1);
    const base = o.H - o.D * 0.3;
    const up = o.D * 0.7;
    const down = o.D * 0.28;
    const top = ctx.createLinearGradient(0, base - up, 0, base);
    top.addColorStop(0, rgba(o.grad ? o.c2 : o.c1, o.a));
    top.addColorStop(1, rgba(o.c1, o.a));
    const low = ctx.createLinearGradient(0, base, 0, base + down);
    low.addColorStop(0, rgba(o.c1, o.a * 0.42));
    low.addColorStop(1, rgba(o.c1, 0));
    for (let i = 0; i < n; i++) {
      const x = o.k + i * step;
      const h = v[i] * up;
      if (h < 0.5) continue;
      ctx.fillStyle = top;
      ctx.fillRect(x, base - h - 1, w, h);
      ctx.fillStyle = low;
      ctx.fillRect(x, base + 1, w, v[i] * down);
    }
  }

  // ── Siri — layered colour waves that swell with the music's energy.
  function siri(ctx, freq, o) {
    const st = state(o, "siri");
    const b = bands(freq, 12);
    let e = 0;
    for (let i = 0; i < b.length; i++) e += b[i] * (i < 4 ? 1.4 : 0.8);
    e = clamp(e / b.length, 0, 1);
    st.e = (st.e || 0) + (e - (st.e || 0)) * (e > (st.e || 0) ? 0.35 : 0.08);
    st.phase = (st.phase || 0) + st.dt * (2.2 + st.e * 9);
    const cy = o.H - o.D / 2;
    const amp = (o.D / 2) * (0.08 + st.e * 0.92);
    const white = [255, 255, 255];
    const layers = [
      { c: o.c1, f: 1.5, p: 0, s: 1 },
      { c: o.c2, f: 2.1, p: 1.7, s: 0.8 },
      { c: mix(o.c1, o.c2, 0.5), f: 2.9, p: 3.1, s: 0.62 },
      { c: mix(o.c2, white, 0.35), f: 1.1, p: 4.4, s: 0.5 }
    ];
    const steps = clamp(Math.round(o.O / 6), 40, 260);
    ctx.save();
    ctx.globalCompositeOperation = "lighter";
    for (const L of layers) {
      ctx.beginPath();
      for (let s = 0; s <= steps; s++) {
        const u = s / steps;
        const x = (u - 0.5) * 4; // -2..2
        const att = Math.pow(4 / (4 + Math.pow(x, 4)), 4); // siriwave's envelope
        const y = cy - Math.sin(x * L.f * Math.PI - st.phase - L.p) * amp * L.s * att;
        s === 0 ? ctx.moveTo(o.k + u * o.O, y) : ctx.lineTo(o.k + u * o.O, y);
      }
      for (let s = steps; s >= 0; s--) {
        const u = s / steps;
        const x = (u - 0.5) * 4;
        const att = Math.pow(4 / (4 + Math.pow(x, 4)), 4);
        const y = cy + Math.sin(x * L.f * Math.PI - st.phase - L.p) * amp * L.s * att * 0.35;
        ctx.lineTo(o.k + u * o.O, y);
      }
      ctx.closePath();
      ctx.fillStyle = rgba(L.c, o.a * 0.42);
      ctx.fill();
    }
    ctx.beginPath();
    ctx.moveTo(o.k, cy);
    ctx.lineTo(o.k + o.O, cy);
    ctx.strokeStyle = rgba(white, o.a * 0.35);
    ctx.lineWidth = 1;
    ctx.stroke();
    ctx.restore();
  }

  // ── Monstercat — wide, smooth spectrum bars that move as one shape.
  function monstercat(ctx, freq, o) {
    const st = state(o, "monstercat");
    const n = clamp(Math.round(o.O / 14), 24, 110);
    let cur = bands(freq, n);
    for (let pass = 0; pass < 2; pass++) {
      const nxt = new Float32Array(n);
      for (let i = 0; i < n; i++) nxt[i] = (cur[Math.max(0, i - 1)] + cur[i] * 2 + cur[Math.min(n - 1, i + 1)]) / 4;
      cur = nxt;
    }
    for (let i = 0; i < n; i++) cur[i] = Math.pow(cur[i], 1.6);
    const v = smooth(st, "v", cur, 0.5, 0.22);
    const step = o.O / n;
    const w = Math.max(2, step * 0.74);
    ctx.fillStyle = o.fill;
    for (let i = 0; i < n; i++) {
      const h = Math.max(2, v[i] * o.D);
      ctx.fillRect(o.k + i * step + (step - w) / 2, o.H - h, w, h);
    }
  }

  // ── Classic LED — segmented meters with peak caps that hang, then fall.
  function peaks(ctx, freq, o) {
    const st = state(o, "peaks");
    const n = clamp(Math.round(o.O / 22), 10, 64);
    const v = smooth(st, "v", bands(freq, n), 0.7, 0.24);
    const seg = 7;
    const segs = Math.max(4, Math.floor(o.D / seg));
    const step = o.O / n;
    const w = Math.max(3, step * 0.74);
    if (!st.peak || st.peak.length !== n) {
      st.peak = new Float32Array(n);
      st.hold = new Float32Array(n);
      st.vel = new Float32Array(n);
    }
    for (let i = 0; i < n; i++) {
      const x = o.k + i * step + (step - w) / 2;
      const lit = Math.round(v[i] * segs);
      for (let s = 0; s < segs; s++) {
        const y = o.H - (s + 1) * seg;
        const on = s < lit;
        ctx.fillStyle = rgba(mix(o.c1, o.c2, s / segs), on ? o.a : o.a * 0.07);
        ctx.fillRect(x, y + 1, w, seg - 2);
      }
      if (lit >= st.peak[i]) {
        st.peak[i] = lit;
        st.hold[i] = 0.45;
        st.vel[i] = 0;
      } else if (st.hold[i] > 0) {
        st.hold[i] -= st.dt;
      } else {
        st.vel[i] += st.dt * 60;
        st.peak[i] = Math.max(0, st.peak[i] - st.vel[i] * st.dt);
      }
      if (st.peak[i] >= 1) {
        ctx.fillStyle = rgba([255, 255, 255], o.a * 0.9);
        ctx.fillRect(x, o.H - (st.peak[i] + 1) * seg + 2, w, 3);
      }
    }
  }

  // ── Radial — a circular spectrum that breathes with the bass.



  // ── Trap — Trap Nation style bass ring (measured from a reference, 2026-12-07).
  // A smooth white shape around a centre disc, mirrored left/right. The
  // spectrum runs from the top (a notch at 12 o'clock) down both sides to the
  // bottom on LINEAR bands, 20–130 Hz like AE's Audio Spectrum, so the sub-bass
  // (40–55 Hz) makes the two big lobes at about ±45° and the sides only move on
  // the bass line. Levels are gated against the loudest band's recent peak
  // (15 dB window), so quiet music collapses to a thin ring. The disc and ring
  // zoom with the bass level (1.0×–1.3×, almost no lag).
  // Fit to the reference's 28–33 s: lobe mean 0.49 (ref 0.49), p95 0.90 (0.92),
  // r = 0.91 over time; zoom range 1.0–1.3 (same), r = 0.87.
  // window.__lkTrapCfg = { f0, f1, drop, range, pow, rise, fall, sm, fft } overrides.
  // Uses its own analyser (4096-point FFT, ~10.8 Hz per bin) on the app's.
  const TR = { an: null, buf: null };
  function trapAnalyser() {
    const main = window.__lkVizMain;
    if (!main) return null;
    const fft = (window.__lkTrapCfg && window.__lkTrapCfg.fft) || 4096;
    if (TR.an && TR.an.context === main.context && TR.an.fftSize === fft) return TR.an;
    try {
      const a = main.context.createAnalyser();
      a.fftSize = fft; // 4096: ~10.8 Hz bins, ~46 ms latency (8192 lagged ~3 frames)
      a.smoothingTimeConstant = 0;
      a.minDecibels = -100; a.maxDecibels = -10;
      main.connect(a);
      TR.an = a;
      TR.buf = new Float32Array(a.frequencyBinCount);
    } catch (e) { TR.an = null; }
    return TR.an;
  }
  /** The measured Trap reactivity: N levels 0..1 over 20–130 Hz (linear) plus
   *  the bass zoom. `taper` adds the ring's notch at the first points. */
  function trapCore(st, N, freq, taper, over) {
    const an = trapAnalyser();
    const C = Object.assign({ f0: 20, f1: 130, lin: 1, drop: 15, range: 16, pow: 2, rise: 0.9, fall: 0.65, sm: 2 }, window.__lkTrapCfg || {}, over || {});
    const raw = new Float32Array(N);
    let bassDb = -100;
    if (an) {
      an.getFloatFrequencyData(TR.buf);
      const hz = an.context.sampleRate / an.fftSize, last = TR.buf.length - 1;
      const dbAt = (f0, f1) => { // mean power over [f0, f1] Hz, in dB
        const a = Math.max(1, Math.floor(f0 / hz)), b = Math.min(last, Math.max(a, Math.ceil(f1 / hz)));
        let p = 0;
        for (let j = a; j <= b; j++) p += Math.pow(10, Math.max(-140, TR.buf[j]) / 10);
        return 10 * Math.log10(p / (b - a + 1) + 1e-14);
      };
      // AE's Audio Spectrum spaces bands linearly in Hz; interpolate between bins
      const pw = (j) => Math.pow(10, Math.max(-140, TR.buf[Math.min(last, Math.max(1, j))]) / 10);
      for (let i = 0; i < N; i++) {
        const f = (C.lin ? C.f0 + (C.f1 - C.f0) * (i / (N - 1)) : C.f0 * Math.pow(C.f1 / C.f0, i / (N - 1))) / hz;
        const j = Math.floor(f), u = f - j;
        raw[i] = 10 * Math.log10(pw(j) * (1 - u) + pw(j + 1) * u + 1e-14);
      }
      bassDb = dbAt(30, 120);
    } else {
      // no audio graph yet: approximate from the app's byte spectrum
      for (let i = 0; i < N; i++) raw[i] = -100 + (freq[Math.min(freq.length - 1, 1 + Math.round(i / 12))] / 255) * 80;
      bassDb = raw[4];
    }
    // Level reference follows the loudest bass recently (fast up, ~6 s down),
    // like setting AE's threshold once per song.
    let peak = -140;
    for (let i = 0; i < N; i++) peak = Math.max(peak, raw[i]);
    st.ref = st.ref === undefined ? peak : peak > st.ref ? st.ref + (peak - st.ref) * 0.5 : st.ref - 0.08;
    st.bref = st.bref === undefined ? bassDb : bassDb > st.bref ? st.bref + (bassDb - st.bref) * 0.5 : st.bref - 0.08;
    const range = C.range, thr = st.ref - C.drop;
    const h = new Float32Array(N);
    for (let i = 0; i < N; i++) {
      const t = i / (N - 1);
      h[i] = clamp((raw[i] - thr) / range, 0, 1) * (taper ? Math.min(1, t / 0.12) : 1); // the notch at 12 o'clock
    }
    // smooth along the ring so it reads as one shape, not bars
    let cur = h;
    for (let pass = 0; pass < C.sm; pass++) {
      const nx = new Float32Array(N);
      for (let i = 0; i < N; i++) nx[i] = (cur[Math.max(0, i - 1)] + 2 * cur[i] + cur[Math.min(N - 1, i + 1)]) / 4;
      cur = nx;
    }
    for (let i = 0; i < N; i++) cur[i] = Math.pow(cur[i], C.pow);
    const v = smooth(st, "v", cur, C.rise, C.fall);
    // bass zoom: logo + ring scale with the bass level, nearly instant
    const z = clamp((bassDb - (st.bref - 21)) / 21, 0, 1);
    st.z = (st.z || 0) + (z - (st.z || 0)) * (z > (st.z || 0) ? 0.85 : 0.5);
    const zoom = 1 + 0.3 * st.z;
    return { v, zoom };
  }

  // Trap reaction for every visual: 60% the Trap bass reaction (the same
  // levels as the ring, lifted by the bass zoom) + 40% the normal spectrum, so
  // vocals, synths and hats still move the bars between kicks.
  // Both are laid out left→right: Trap over 20–130 Hz, the spectrum on a log
  // scale 30 Hz–16 kHz (from the same sharp analyser, own rise/fall).
  // window.__lkTrapCfg.mix sets the spectrum share (default 0.4).
  /** The whole spectrum as n levels 0..1, log 30 Hz–16 kHz, from TR.buf
   *  (call trapCore first). Each band against its own recent range, so a
   *  loud kick doesn't hide vocals or hats. `gate`: dB under the overall peak
   *  below which a band is silent. `floor` 0..1 raises the level needed. */
  function fullSpec(S, n, gate, floor) {
    const spec = new Float32Array(n);
    if (!TR.an) return spec;
    const hz = TR.an.context.sampleRate / TR.an.fftSize, last = TR.buf.length - 1;
    const db = new Float32Array(n);
    let peak = -140;
    for (let k = 0; k < n; k++) {
      const fa = 30 * Math.pow(16000 / 30, k / n), fb = 30 * Math.pow(16000 / 30, (k + 1) / n);
      const ja = Math.max(1, Math.floor(fa / hz)), jb = Math.min(last, Math.max(ja, Math.ceil(fb / hz) - 1));
      let p = 0;
      for (let j = ja; j <= jb; j++) p += Math.pow(10, Math.max(-140, TR.buf[j]) / 10);
      db[k] = 10 * Math.log10(p / (jb - ja + 1) + 1e-14) + 3 * Math.log2(Math.sqrt(fa * fb) / 100); // +3 dB/octave tilt
      if (db[k] > peak) peak = db[k];
    }
    S.sref = S.sref === undefined ? peak : peak > S.sref ? S.sref + (peak - S.sref) * 0.5 : S.sref - 0.06;
    if (!S.slo || S.slo.length !== n) { S.slo = new Float32Array(n).fill(-90); S.shi = new Float32Array(n).fill(-40); }
    for (let k = 0; k < n; k++) {
      const d = db[k];
      S.shi[k] = d > S.shi[k] ? S.shi[k] * 0.5 + d * 0.5 : S.shi[k] * 0.996 + d * 0.004;
      S.slo[k] = d < S.slo[k] ? S.slo[k] * 0.5 + d * 0.5 : S.slo[k] * 0.996 + d * 0.004;
      let own = clamp((d - S.slo[k]) / Math.max(14, S.shi[k] - S.slo[k]), 0, 1);
      if (floor) own = clamp((own - floor) / (1 - floor), 0, 1);
      const alive = clamp((d - (S.sref - gate)) / 10, 0, 1);
      spec[k] = Math.pow(own, 1.4) * alive;
    }
    return smooth(S, "sv", spec, 0.8, 0.3);
  }

  const TRS = { t: 0 };
  window.__lkTrapReact = function (c) {
    const N = 72;
    const mix = clamp(((window.__lkTrapCfg && window.__lkTrapCfg.mix) ?? 0.4), 0, 1);
    const n = c.length;
    // the normal spectrum, kept as bytes in case there is no audio graph yet
    const bytes = Uint8Array.from(c);
    const { v, zoom } = trapCore(TRS, N, c, false); // also fills TR.buf (4096-pt FFT, no smoothing)
    let sv;
    if (TR.an) sv = fullSpec(TRS, n, 55, 0);
    else {
      const spec = new Float32Array(n);
      for (let k = 0; k < n; k++) spec[k] = bytes[Math.min(n - 1, Math.round(Math.pow(n, k / n)))] / 255;
      sv = smooth(TRS, "sv", spec, 0.8, 0.3);
    }
    const g = zoom / 1.3; // ring height scales with the zoom; 1.3 = full lift, never clipped
    for (let k = 0; k < n; k++) {
      const x = (k / Math.max(1, n - 1)) * (N - 1), j = Math.floor(x), u = x - j;
      const y = clamp((v[j] * (1 - u) + v[Math.min(N - 1, j + 1)] * u) * g, 0, 1);
      c[k] = Math.round(clamp((1 - mix) * y + mix * sv[k], 0, 1) * 255);
    }
  };


  // ── Ring presets: Trap and Radial (Settings › Audio Player, ring-controls.js)
  // Both can be placed anywhere on screen and can show a picture in the middle.
  // One settings object per preset, saved in localStorage:
  //   free, x, y, s   placed: centre x / y in % of the window, size s in % of the
  //                   window's shorter side (the box = the shape at full swing)
  //   img             asset path of the centre picture ("" = the plain disc)
  //   mix, thr        Trap only: Follow all sound 0..1, Threshold 0..100
  // Adding another ring preset: add it to RINGS, draw it with ringPlace() /
  // ringFinish(), and list it in ring-controls.js (RING_PRESETS).
  const RINGS = {
    trap: { key: "lockin-trap", def: { mix: 0.35, thr: 58, free: false, x: 50, y: 50, s: 46, img: "" } },
    radial: { key: "lockin-ring-radial", def: { free: false, x: 50, y: 50, s: 60, img: "" } },
  };
  const RS = {};
  for (const [id, r] of Object.entries(RINGS)) {
    RS[id] = Object.assign({}, r.def, (() => { try { return JSON.parse(localStorage.getItem(r.key) || "{}") || {}; } catch (e) { return {}; } })());
  }
  const ringApi = {};
  window.__lkRing = (id) => {
    if (!RINGS[id]) return null;
    return (ringApi[id] ||= {
      id,
      get: () => Object.assign({}, RS[id]),
      set(u) {
        const S = Object.assign(RS[id], u || {});
        if ("mix" in S) S.mix = clamp(Number(S.mix) || 0, 0, 1);
        if ("thr" in S) S.thr = clamp(Number(S.thr) || 0, 0, 100);
        S.x = clamp(Number(S.x), 0, 100); S.y = clamp(Number(S.y), 0, 100); S.s = clamp(Number(S.s) || RINGS[id].def.s, 8, 140);
        try { localStorage.setItem(RINGS[id].key, JSON.stringify(S)); } catch (e) {}
        if (!S.free) clearFree();
      },
      reset() { this.set({ free: false, x: RINGS[id].def.x, y: RINGS[id].def.y, s: RINGS[id].def.s }); },
      defaults: RINGS[id].def,
      drawIdle: () => drawIdle(id),
    });
  };
  window.__lkTrap = window.__lkRing("trap"); // older name, still used by devtools

  // Centre pictures, loaded once per URL.
  const IMGS = new Map();
  function centreImage(id) {
    const rel = RS[id] && RS[id].img;
    if (!rel || !window.LK || !LK.assetUrl) return null;
    const url = LK.assetUrl(rel);
    if (!url) return null;
    let im = IMGS.get(url);
    if (!im) { im = new Image(); im.decoding = "async"; im.src = url; IMGS.set(url, im); }
    return im.complete && im.naturalWidth ? im : null;
  }

  // Placed rings draw on their own full-window canvas next to the app's, so
  // window % positions stay exact whatever the visualiser's placement is.
  let free = null, freeTimer = 0, lastCv = null;
  function freeCanvas(appCv) {
    if (!free) { free = document.createElement("canvas"); free.className = "audio-viz-canvas lk-trap-free"; free.setAttribute("aria-hidden", "true"); }
    lastCv = appCv || lastCv;
    const ref = lastCv && lastCv.isConnected ? lastCv : null;
    // fullscreen visualiser: same layer as the app's canvas (below / above panels)
    if (ref && ref.classList.contains("viz-fullscreen")) {
      if (free.previousElementSibling !== ref) ref.after(free);
      free.style.zIndex = ref.style.zIndex || "999";
    } else if (free.parentNode !== document.body) { document.body.appendChild(free); free.style.zIndex = "999"; }
    if (ref) free.style.filter = ref.style.filter || "";
    free.classList.toggle("lk-viz-glass", !!(ref && ref.classList.contains("lk-viz-glass")));
    const dpr = Math.min(2, window.devicePixelRatio || 1), W = Math.round(innerWidth * dpr), H = Math.round(innerHeight * dpr);
    if (free.width !== W || free.height !== H) { free.width = W; free.height = H; }
    return { ctx: free.getContext("2d"), W, H, dpr };
  }
  function clearFree() {
    clearTimeout(freeTimer);
    if (free) { const c = free.getContext("2d"); c.clearRect(0, 0, free.width, free.height); }
  }

  /** Where a ring preset draws this frame: its own spot on the free canvas
   *  (placed) or the middle of the app's visualiser canvas.
   *  Returns { ctx, cx, cy, box, W, H } with box = the shape's full-swing size. */
  function ringPlace(id, ctx, o) {
    const S = RS[id];
    if (S.free) {
      const f = freeCanvas(o && o.cv);
      f.ctx.clearRect(0, 0, f.W, f.H);
      const side = Math.min(innerWidth, innerHeight);
      // the app stops calling when music stops or the preset changes: clear then
      clearTimeout(freeTimer);
      freeTimer = setTimeout(clearFree, 400); // the placement editor keeps redrawing while open
      return { ctx: f.ctx, cx: (S.x / 100) * innerWidth * f.dpr, cy: (S.y / 100) * innerHeight * f.dpr, box: (S.s / 100) * side * f.dpr, W: f.W, H: f.H, free: true };
    }
    // Not placed: centred in the visualiser (Max Height / Horizontal Position /
    // Scale don't apply to ring presets; they are placed with Place on screen).
    return { ctx, cx: o.W / 2, cy: o.H / 2, box: Math.min(o.W, o.H) * 0.906, W: o.W, H: o.H, free: false };
  }
  /** After the shape: colour it (Glass / Wallpaper colour modes), then the
   *  centre disc or picture on top, so the picture keeps its own colours. */
  function ringFinish(id, P, r, o, plainDisc) {
    // recoloured here, so the app's end-of-frame pass must not recolour the picture
    if (window.__lkVizColor && window.__lkVizColor(P.ctx, P.W, P.H)) window.__lkVizSkipPost = true;
    const ctx = P.ctx, im = centreImage(id);
    ctx.save();
    if (im) {
      ctx.beginPath();
      ctx.arc(P.cx, P.cy, r, 0, Math.PI * 2);
      ctx.save();
      ctx.clip();
      const k = Math.max((2 * r) / im.naturalWidth, (2 * r) / im.naturalHeight);
      ctx.drawImage(im, P.cx - (im.naturalWidth * k) / 2, P.cy - (im.naturalHeight * k) / 2, im.naturalWidth * k, im.naturalHeight * k);
      ctx.restore();
      ctx.lineWidth = Math.max(1.5, r * 0.03);
      ctx.strokeStyle = "rgba(255,255,255,0.85)";
      ctx.stroke();
    } else if (plainDisc) plainDisc();
    ctx.restore();
  }

  let lastO = null;
  const lastFrameAt = {};
  /** While placing with no music playing: the ring at rest. */
  function drawIdle(id) {
    if (performance.now() - (lastFrameAt[id] || 0) < 120) return; // live frames are drawing it
    const o = Object.assign({ c1: [255, 255, 255], c2: [66, 211, 146], a: 0.9, W: 0, H: 0, now: performance.now() }, lastO || {}, { cv: lastCv, _idle: true });
    const fake = new Uint8Array(128);
    if (id === "trap") trapDraw(null, fake, o, true);
    else radialDraw(null, fake, o, true);
  }

  function trapDisc(ctx, cx, cy, r, o) {
    return () => {
      // centre disc (the "logo"): accent gradient with a light rim
      const g = ctx.createLinearGradient(cx - r, cy - r, cx + r, cy + r);
      g.addColorStop(0, rgba(mix(o.c2, [0, 0, 0], 0.15), 1));
      g.addColorStop(1, rgba(mix(o.c2, [0, 0, 0], 0.45), 1));
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, Math.PI * 2);
      ctx.fillStyle = g;
      ctx.fill();
      ctx.lineWidth = Math.max(1.5, r * 0.035);
      ctx.strokeStyle = rgba(mix(o.c2, [255, 255, 255], 0.55), 0.95);
      ctx.stroke();
    };
  }

  // How big the Trap shape gets at full swing, relative to the disc radius r:
  // r · zoom 1.3 · (1 + 1.05 ext) → the placement box is that diameter.
  const BOX_PER_R = 2 * 1.3 * 2.05;

  function trap(ctx, freq, o) { trapDraw(ctx, freq, o, false); }
  function trapDraw(ctx, freq, o, idle) {
    const TS = RS.trap;
    const N = 72; // points per half, top (0) to bottom (N-1)
    let vv = new Float32Array(N), zoom = 1;
    if (!idle) {
      const st = state(o, "trap");
      // threshold 0..100 → gate 30 dB … 4 dB under the recent bass peak
      const core = trapCore(st, N, freq, true, { drop: 30 - 0.26 * TS.thr });
      vv = core.v; zoom = core.zoom;
      // blend in the whole spectrum (low at the top, highs at the bottom)
      if (TS.mix > 0 && TR.an) {
        const sv = fullSpec(st.spec || (st.spec = {}), N, 55 - 0.4 * TS.thr, TS.thr / 220);
        const b = new Float32Array(N);
        for (let i = 0; i < N; i++) {
          const t = i / (N - 1);
          b[i] = clamp((1 - TS.mix) * vv[i] + TS.mix * sv[i] * 0.85 * Math.min(1, t / 0.12), 0, 1);
        }
        vv = b;
      }
      lastFrameAt.trap = performance.now();
      lastO = { c1: o.c1, c2: o.c2, a: o.a, grad: o.grad, fill: o.fill };
    }
    if (idle && !TS.free) return;
    const P = ringPlace("trap", ctx, o);
    const r = P.free ? P.box / BOX_PER_R : (P.box / 0.906) * 0.17;
    const rr0 = r * zoom, ext = rr0 * 1.05;
    // closed outline: right half top→bottom, then left half bottom→top
    const pts = [];
    for (let i = 0; i < N; i++) {
      const a = (i / (N - 1)) * Math.PI, rr = rr0 + vv[i] * ext;
      pts.push([P.cx + Math.sin(a) * rr, P.cy - Math.cos(a) * rr]);
    }
    for (let i = N - 2; i > 0; i--) {
      const a = (i / (N - 1)) * Math.PI, rr = rr0 + vv[i] * ext;
      pts.push([P.cx - Math.sin(a) * rr, P.cy - Math.cos(a) * rr]);
    }
    const c = P.ctx;
    c.save();
    c.beginPath();
    const m = pts.length;
    const mid = (p, q) => [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
    const s0 = mid(pts[m - 1], pts[0]);
    c.moveTo(s0[0], s0[1]);
    for (let i = 0; i < m; i++) {
      const p = pts[i], q = mid(p, pts[(i + 1) % m]);
      c.quadraticCurveTo(p[0], p[1], q[0], q[1]);
    }
    c.closePath();
    c.fillStyle = o.grad && o.fill && !P.free ? o.fill : rgba(o.c1 || [255, 255, 255], o.a || 0.9);
    c.fill();
    c.restore();
    ringFinish("trap", P, rr0, o, trapDisc(c, P.cx, P.cy, rr0, Object.assign({ c2: [66, 211, 146] }, o)));
  }

  // ── Radial: circular spectrum around a disc, pulsing on the bass.
  // Full swing ≈ the whole box: r0 up to 0.2 · box, bars up to 0.3 · box.
  function radial(ctx, freq, o) { radialDraw(ctx, freq, o, false); }
  function radialDraw(ctx, freq, o, idle) {
    const S = RS.radial;
    const half = 64;
    let v = new Float32Array(half), bassS = 0;
    if (!idle) {
      const st = state(o, "radial");
      v = smooth(st, "v", bands(freq, half), 0.55, 0.18);
      const bass = (v[0] + v[1] + v[2] + v[3]) / 4;
      st.bass = (st.bass || 0) + (bass - (st.bass || 0)) * 0.3;
      bassS = st.bass;
      lastFrameAt.radial = performance.now();
      lastO = { c1: o.c1, c2: o.c2, a: o.a, grad: o.grad, fill: o.fill };
    }
    if (idle && !S.free) return;
    const P = ringPlace("radial", ctx, o);
    const size = P.free ? P.box : Math.min(o.O || o.W, o.H);
    const r0 = size * 0.17 * (1 + bassS * 0.18);
    const maxLen = P.free ? size * 0.3 : Math.min(o.D || size, size * 0.3);
    const n = half * 2;
    const lw = clamp(((Math.PI * 2 * r0) / n) * 0.55, 1.5, 8 * (P.free ? Math.min(2, window.devicePixelRatio || 1) : 1));
    const c = P.ctx, c1 = o.c1 || [255, 255, 255], c2 = o.c2 || c1, a = o.a || 0.9;
    c.save();
    c.lineCap = "round";
    for (let i = 0; i < n; i++) {
      const b = i < half ? i : n - 1 - i; // mirrored, bass at the top
      const ang = -Math.PI / 2 + (i / n) * Math.PI * 2;
      const len = 2 + Math.pow(v[b], 1.2) * maxLen;
      c.strokeStyle = rgba(o.grad ? mix(c1, c2, b / half) : c1, a);
      c.lineWidth = lw;
      c.beginPath();
      c.moveTo(P.cx + Math.cos(ang) * r0, P.cy + Math.sin(ang) * r0);
      c.lineTo(P.cx + Math.cos(ang) * (r0 + len), P.cy + Math.sin(ang) * (r0 + len));
      c.stroke();
    }
    c.restore();
    const rIn = r0 - lw * 1.5;
    ringFinish("radial", P, rIn, o, () => {
      c.beginPath();
      c.arc(P.cx, P.cy, rIn, 0, Math.PI * 2);
      c.strokeStyle = rgba(c1, a * 0.5);
      c.lineWidth = 1.5;
      c.stroke();
    });
  }

  const STYLES = { pills, soundcloud, siri, monstercat, peaks, radial, trap };
  // Presets taken out of the picker (2026-12-09): Wave, Pills, Siri, Monstercat.
  // A saved choice of one of them falls back to Bars. Their drawing code stays
  // so an old preset file still draws something.
  try {
    const REMOVED = ["wave", "pills", "siri", "monstercat"];
    const vz = JSON.parse(localStorage.getItem("lockin-viz") || "{}") || {};
    if (REMOVED.includes(vz.vizPreset)) { vz.vizPreset = "bars"; localStorage.setItem("lockin-viz", JSON.stringify(vz)); }
  } catch (e) {}

  window.__lkViz = function (preset, ctx, freq, o) {
    const draw = STYLES[preset];
    if (!draw || !o || o.W < 2 || o.H < 2) return false;
    ctx.save();
    try {
      draw(ctx, freq, o);
    } finally {
      ctx.restore();
    }
    return true;
  };
})();

/* ───────── Beat reaction (Settings › Audio Visualizer › Reaction › Beat) ─────────
 * Spectrum mode draws the FFT as it is, so loud music keeps every bar high.
 * Beat mode gives every slice of the spectrum its own beat detector, the way
 * music videos and Wallpaper Engine visualisers move: a kick shoots up the low
 * bars, a snare the middle, hi-hats the top, each on its own hits.
 *  1. A second, unsmoothed analyser (2048-point FFT, ~21 Hz per bin) is split
 *     into one log-spaced band per output bar, 30 Hz – 16 kHz.
 *  2. Per band: onset = rise in level (dB) since the last frame (spectral
 *     flux). It counts as a hit when it clears that band's own adaptive
 *     threshold (running mean + 2.2·std of its flux, checked before updating),
 *     a floor, and a 110 ms refractory gap.
 *  3. A hit sets the band's envelope by its strength and spills onto nearby
 *     bands (Gaussian, ±4 bands), so a section of bars rises together.
 *  4. Between hits each bar rests low on a level normalised to that band's own
 *     recent range, so quiet and loud parts of the spectrum both stay visible.
 *     Bars jump up instantly and fall back with gravity.
 * Ref: spectral-flux onset detection with adaptive threshold (Dixon 2006),
 * per-band onsets as in multi-band beat detectors, refractory peak-picking.
 */
(function () {
  "use strict";
  const S = { sm: null, an: null, buf: null, n: 0, edges: null, prev: null, mean: null, varr: null, last: null, env: null, lo: null, hi: null, disp: null, vel: null, hitAt: null };
  function beatAnalyser(main) {
    if (S.an && S.an.context === main.context) return S.an;
    try {
      const a = main.context.createAnalyser();
      a.fftSize = 2048;
      a.smoothingTimeConstant = 0;
      a.minDecibels = -100; a.maxDecibels = -20;
      main.connect(a); // the app's analyser passes audio through
      S.an = a;
      S.buf = new Float32Array(a.frequencyBinCount);
      S.n = 0;
    } catch (e) { S.an = null; }
    return S.an;
  }
  function setup(n, an) {
    S.n = n;
    const hz = an.context.sampleRate / an.fftSize, last = an.frequencyBinCount - 1;
    S.edges = new Int32Array(n + 1);
    for (let k = 0; k <= n; k++) S.edges[k] = Math.min(last, Math.max(1, Math.round(30 * Math.pow(16000 / 30, k / n) / hz)));
    for (const key of ["prev", "mean", "varr", "env", "disp", "vel"]) S[key] = new Float32Array(n);
    S.sm = new Float32Array(n).fill(-100);
    S.last = new Float64Array(n);
    S.hitAt = new Float32Array(n);
    S.lo = new Float32Array(n).fill(-70);
    S.hi = new Float32Array(n).fill(-30);
  }
  window.lockinBeatState = S; // devtools
  window.__lkVizFrame = function (c, opt, main, cv, now) {
    window.__lkVizMain = main; // for styles that need their own analyser (Trap)
    window.__lkVizLinear = false;
    window.__lkVizHead = 1;
    if (opt && opt.vizReaction === "boost" && window.__lkBoostReact) { // viz-boost.js
      window.__lkBoostReact(c, main);
      window.__lkVizLinear = true;
      // headroom: bars may climb to 2× Max Height; not for the ring presets, which size themselves
      if (opt.vizPreset !== "trap" && opt.vizPreset !== "radial") window.__lkVizHead = window.__lkBoostHead || 2;
      else for (let i = 0; i < c.length; i++) c[i] = Math.min(255, c[i] * 2);
      return;
    }
    if (opt && opt.vizReaction === "trap" && window.__lkTrapReact) {
      window.__lkTrapReact(c);
      window.__lkVizLinear = true;
      return;
    }
    if (!opt || opt.vizReaction !== "beat") return;
    window.__lkVizLinear = true;
    const an = beatAnalyser(main);
    if (!an) return;
    const n = c.length;
    if (S.n !== n) setup(n, an);
    an.getFloatFrequencyData(S.buf);
    const hits = S.hitAt; hits.fill(0);
    const lev = new Float32Array(n);
    for (let k = 0; k < n; k++) {
      // band level in dB (mean power of its FFT bins)
      const a = S.edges[k], b = Math.max(a, S.edges[k + 1] - 1);
      let p = 0;
      for (let j = a; j <= b; j++) p += Math.pow(10, Math.max(-140, S.buf[j]) / 10);
      const raw = 10 * Math.log10(p / (b - a + 1) + 1e-14);
      // follower: rises at once, settles over ~3 frames, so frame-to-frame noise jitter is not a "hit"
      const db = S.sm[k] = raw > S.sm[k] ? raw : S.sm[k] * 0.55 + raw * 0.45;
      lev[k] = db;
      const flux = Math.max(0, db - S.prev[k]);
      S.prev[k] = db;
      const m = S.mean[k], sd = Math.sqrt(S.varr[k]);
      if (flux > m + 2.2 * sd && flux > 4 && db > -85 && now - S.last[k] > 110) {
        S.last[k] = now;
        hits[k] = Math.min(1, 0.4 + (flux - m) / (sd * 4 + 6));
      }
      // update this band's flux statistics after the check
      const d = flux - m;
      S.mean[k] = m + d * 0.05;
      S.varr[k] = (1 - 0.05) * (S.varr[k] + 0.05 * d * d);
      // this band's recent range (fast to widen, slow to narrow)
      S.hi[k] = db > S.hi[k] ? S.hi[k] * 0.6 + db * 0.4 : S.hi[k] * 0.995 + db * 0.005;
      S.lo[k] = db < S.lo[k] ? S.lo[k] * 0.6 + db * 0.4 : S.lo[k] * 0.995 + db * 0.005;
    }
    // spill each hit onto nearby bands so a section rises together
    const R = Math.max(2, Math.round(n / 32));
    for (let k = 0; k < n; k++) {
      let e = S.env[k] * 0.72;
      for (let j = Math.max(0, k - 2 * R); j <= Math.min(n - 1, k + 2 * R); j++) {
        if (!hits[j]) continue;
        const w = Math.exp(-((j - k) * (j - k)) / (2 * R * R));
        e = Math.max(e, hits[j] * w);
      }
      S.env[k] = e;
    }
    for (let k = 0; k < n; k++) {
      const range = Math.max(12, S.hi[k] - S.lo[k]);
      const norm = Math.max(0, Math.min(1, (lev[k] - S.lo[k]) / range));
      const alive = lev[k] > -90 ? 1 : 0;
      const out = alive * Math.min(1, 0.08 + 0.22 * norm + 0.78 * S.env[k]);
      // gravity: instant rise, accelerating fall
      if (out >= S.disp[k]) { S.disp[k] = out; S.vel[k] = 0; }
      else { S.vel[k] = Math.min(0.12, S.vel[k] + 0.02); S.disp[k] = Math.max(out, S.disp[k] - S.vel[k]); }
      c[k] = Math.round(S.disp[k] * 255);
    }
  };
})();
