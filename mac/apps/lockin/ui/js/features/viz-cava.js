/* Lockin audio visualiser (2026-12-09 rebuild): visualiser lab card #3, the one
 * Nimish picked (lockin-rs/viz-lab, "Cava / Monstercat (boosted)").
 * It replaces the old visualiser (bundle loop switched off by window.__lkVizOff,
 * its Settings controls hidden), the Beat / Trap / Boost reactions, the ring
 * presets and the wallpaper / glass colour modes.
 *
 * Signal: the song's audio file, decoded once per track (mono 32 kHz), read at
 * the music engine's currentTime every frame (60 fps, 30 in Battery Saver) with
 * a 2048-point FFT matching an AnalyserNode. No Web Audio tap on the music: in
 * WebKit it lags ~2 s behind every seek and can be suspended, which froze the
 * bars. Nothing runs while the music is paused / muted and the bars are down.
 *
 * Per frame, on 48 log-spaced bands, 30 Hz – 16 kHz (mean linear magnitude):
 *  1. sqrt(magnitude) × tilt (1 + 2.5·k/48, lifts the highs) × auto-gain × 2.2.
 *     Auto-gain: −1.5 % a frame while any band is over 100 %, +0.2 % otherwise,
 *     so plain bars live under 100 %. It freezes while silent or muted.
 *  2. Smoothing: 60 % last frame, 40 % new.
 *  3. Monstercat spread: each band ≥ its neighbours ÷ 1.5^distance (±6 bands).
 *  4. Bass boost (Settings › Bass boost, default 2×): the 3rd bar from the left gets
 *     the full B×; it eases off to the left on a bell curve (first bar ≈ 1 + 0.46(B − 1))
 *     and to the right on a cubic curve to 1× at the middle bar. Settings › Boost (0–200 %) scales every bar when drawn.
 *  5. Gravity: rises at once, falls with acceleration (0.02 / step², max 0.14).
 *     Steps 2–5 run at a fixed 60 per second (blended in between on 120 Hz screens).
 *  6. Values run 0 … 2 (headroom): Height sets where 100 % sits; boosted bars
 *     climb up to 2 × Height (never past the window).
 *  7. Muted, volume 0, paused or silent → the bars fall flat.
 * The bands are then drawn as however many bars Settings asks for (resampled),
 * rounded, with an accent → light accent gradient, sharp on Retina.
 * Presets (2026-12-11): Bars, Mirror, Wave, LED, Ribbons, Radial, Trap; see STY below.
 * Visual delay reads the song that many ms earlier (for Bluetooth); the sound is not touched.
 */
(function () {
  "use strict";
  const NB = 48, HEAD = 2, KEY = "lockin-viz2";
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const DEF = { on: true, height: 30, bars: 48, opacity: 85, layer: "back", delay: 0, boost: 100, bass: 2, smooth: 60, punch: 100, steady: 70, fx: "none", style: "bars", ps: {} };
  let O = Object.assign({}, DEF, (() => { try { return JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch (e) { return {}; } })());
  window.__lkVizOff = true; // the old bundle visualiser loop never draws again

  /* ───────── the signal: the song itself, read at the player's clock ─────────
   * The song's audio file is decoded once (mono, 32 kHz, kept as 16-bit) when the
   * track loads. Each frame takes the 2048 samples that end at the engine's
   * currentTime (minus Visual delay) and runs the same FFT an AnalyserNode would
   * (Blackman window, |X|/N). No Web Audio graph: nothing to fall asleep, nothing
   * that lags a seek, and the bars are exactly where the player is. */
  const RATE = 32000, N = 2048;
  const P = { url: "", data: null, rate: RATE, state: "none", err: "" };
  let pcmJob = 0;
  function engine() { return window.__lkEngine && window.__lkEngine.el; }
  function wantPCM() {
    const e = engine();
    const id = e && e.dataset.trackId;
    const url = id && window.__lkTrackAudioUrl ? window.__lkTrackAudioUrl(id) : "";
    if (url === P.url) return;
    P.url = url; P.data = null; P.err = "";
    if (!url) { P.state = "none"; return; }
    P.state = "loading";
    const job = ++pcmJob;
    fetch(url)
      .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error("HTTP " + r.status))))
      .then((buf) => new (window.OfflineAudioContext || window.webkitOfflineAudioContext)(1, 1, RATE).decodeAudioData(buf))
      .then((ab) => {
        if (job !== pcmJob) return;
        const n = ab.length, ch = ab.numberOfChannels, out = new Int16Array(n);
        const c0 = ab.getChannelData(0), c1 = ch > 1 ? ab.getChannelData(1) : null;
        for (let i = 0; i < n; i++) { const v = c1 ? (c0[i] + c1[i]) * 0.5 : c0[i]; out[i] = v >= 1 ? 32767 : v <= -1 ? -32767 : v * 32767; }
        P.data = out; P.rate = ab.sampleRate; P.state = "ready";
        wake();
      })
      .catch((err) => { if (job === pcmJob) { P.state = "failed"; P.err = String(err && err.message || err); } });
  }
  // radix-2 FFT, tables built once
  const WIN = new Float32Array(N), RE = new Float32Array(N), IM = new Float32Array(N), REV = new Uint16Array(N);
  const COS = new Float32Array(N / 2), SIN = new Float32Array(N / 2);
  for (let i = 0; i < N; i++) {
    const x = i / N; WIN[i] = 0.42 - 0.5 * Math.cos(2 * Math.PI * x) + 0.08 * Math.cos(4 * Math.PI * x); // Blackman, like AnalyserNode
    let r = 0; for (let b = 1, j = i; b < N; b <<= 1, j >>= 1) r = (r << 1) | (j & 1); REV[i] = r;
  }
  for (let i = 0; i < N / 2; i++) { COS[i] = Math.cos(-2 * Math.PI * i / N); SIN[i] = Math.sin(-2 * Math.PI * i / N); }
  const SPEC = new Float32Array(N / 2);
  // magnitude spectrum (|X|/N) of the window ending at time t (seconds); false if there is no sound there
  function spectrumAt(t) {
    const d = P.data; if (!d) return false;
    const end = Math.floor(t * P.rate), start = end - N;
    if (end <= 0 || start >= d.length) return false;
    for (let i = 0; i < N; i++) { const k = start + i; RE[REV[i]] = k >= 0 && k < d.length ? (d[k] / 32767) * WIN[i] : 0; IM[i] = 0; }
    for (let size = 2; size <= N; size <<= 1) {
      const half = size >> 1, step = N / size;
      for (let i = 0; i < N; i += size) for (let j = 0, k = 0; j < half; j++, k += step) {
        const a = i + j, b = a + half, tr = RE[b] * COS[k] - IM[b] * SIN[k], ti = RE[b] * SIN[k] + IM[b] * COS[k];
        RE[b] = RE[a] - tr; IM[b] = IM[a] - ti; RE[a] += tr; IM[a] += ti;
      }
    }
    for (let k = 0; k < N / 2; k++) SPEC[k] = Math.hypot(RE[k], IM[k]) / N;
    return true;
  }
  // band edges for a given bin width
  let edgesFor = 0;
  function edges(hz, bins) {
    if (A.edges && edgesFor === hz) return A.edges;
    edgesFor = hz;
    const top = Math.min(bins - 1, Math.round(16000 / hz));
    A.edges = new Int32Array(NB + 1);
    for (let k = 0; k <= NB; k++) A.edges[k] = clamp(Math.round((30 * Math.pow(16000 / 30, k / NB)) / hz), 1, top);
    for (let k = 1; k <= NB; k++) if (A.edges[k] <= A.edges[k - 1]) A.edges[k] = A.edges[k - 1] + 1;
    return A.edges;
  }
  // The wallpaper's own sound (Settings › Wallpaper sound › Visualiser reacts), when the music is paused
  let wallAn = null, wallBuf = null;
  function wallSpectrum() {
    const bus = window.__lkVizBus && window.__lkVizBus();
    if (!bus) return false;
    if (!wallAn || wallAn.context !== bus.ctx) {
      try { wallAn = bus.ctx.createAnalyser(); wallAn.fftSize = N; wallAn.smoothingTimeConstant = 0; bus.source.connect(wallAn); wallBuf = new Float32Array(N / 2); } catch (e) { wallAn = null; return false; }
    }
    wallAn.getFloatFrequencyData(wallBuf);
    for (let k = 0; k < N / 2; k++) SPEC[k] = Math.pow(10, Math.max(-140, wallBuf[k]) / 20);
    return bus.ctx.sampleRate / N;
  }

  /* ───────── analysis (lab #3, unchanged) ───────── */
  // Bass boost curve (Settings › Bass boost, default 2×). The full boost sits on the 3rd bar
  // from the left; from there it eases off both ways: to the left on a bell curve (the
  // first bar keeps ~46 % of the extra), to the right on a cubic curve to none at the middle.
  const BOOST = new Float32Array(NB);
  let boostFor = "";
  function bassCurve() {
    const B = clamp(Number(O.bass) || 2, 1, 6), n = clamp(Math.round(O.bars), 16, 256), key = B + "/" + n;
    if (key === boostFor) return B;
    boostFor = key;
    const pk = Math.max(0, (2.5 / n) * NB - 0.5), mid = (NB - 1) / 2, sig = Math.max(0.5, 0.8 * pk); // band under bar 3
    for (let k = 0; k < NB; k++) {
      let w;
      if (k <= pk) w = Math.exp(-((pk - k) ** 2) / (2 * sig * sig));
      else if (k < mid) w = Math.pow(1 - (k - pk) / (mid - pk), 3);
      else w = 0;
      BOOST[k] = 1 + (B - 1) * w;
    }
    return B;
  }
  // the tallest a bar can be, in units of the 100 % line (bass boost, then overall Boost)
  const topV = () => Math.max(HEAD, clamp(Number(O.bass) || 2, 1, 6));
  const overall = () => clamp(Number(O.boost), 0, 400) / 100;
  const A = { edges: null, mem: new Float32Array(NB), disp: new Float32Array(NB), vel: new Float32Array(NB), gain: 1, raw: new Float32Array(NB), mag: new Float32Array(NB),
    fast: new Float32Array(NB), slow: new Float32Array(NB), env: new Float32Array(NB) };
  const wallOn = () => !!(window.__lkVizAlive && window.__lkVizAlive());
  // the user made it silent: paused, muted or volume 0 (and no wallpaper sound to follow)
  function silentByUser() {
    const e = engine();
    const music = e && !e.paused && !e.muted && e.volume > 0;
    return !music && !wallOn();
  }
  // fill A.mag from the right source; false = nothing to hear
  function readSignal() {
    const e = engine();
    let hz = 0;
    if (e && !e.paused && !e.muted && e.volume > 0) {
      wantPCM();
      if (spectrumAt(e.currentTime - (O.delay || 0) / 1000)) hz = P.rate / N;
    } else if (wallOn()) hz = wallSpectrum();
    if (!hz) return false;
    A.hz = hz;
    const ed = edges(hz, N / 2);
    let energy = 0;
    for (let k = 0; k < NB; k++) {
      const a = ed[k], b = Math.max(a, ed[k + 1] - 1);
      let m = 0; for (let j = a; j <= b; j++) m += SPEC[j];
      A.mag[k] = m / (b - a + 1); energy += A.mag[k];
    }
    return energy / NB >= 1e-5;
  }
  // one analysis frame → A.disp (0 … 2 per band)
  // Smoothness (Settings, 0–100, default 60; 0 = lab #3 exactly). It calms the small up-and-down
  // wobble of a bar that sits at one height without dulling real hits:
  //  - a little more smoothing on the raw level (0.6 → up to 0.85 of the last step),
  //  - changes smaller than a dead band (up to 0.08 of the 100 % line) only drift slowly,
  //  - bigger rises still jump most of the way at once, bigger falls still use gravity.
  // Punch + Steady level (Settings). Boost alone lifts everything, so a bass that is always loud
  // just sits higher and the hit looks smaller. Instead each band keeps
  //  - slow: its recent average (~0.4 s), the "steady" part of the level,
  //  - fast: a lightly smoothed level, and how fast it is rising right now.
  // A hit = how far fast is above slow + how fast it climbs; it starts an envelope that kicks the
  // bar up (Punch, 0–300 %) and dies away in ~0.1 s. Steady level (20–100 %) shrinks only the slow
  // part, so a constant bass sits lower while its hits still reach full height.
  function analyse() {
    const punch = clamp(Number(O.punch) || 0, 0, 300) / 100, steady = clamp(O.steady == null ? 100 : Number(O.steady), 20, 100) / 100;
    const sm = clamp(Number(O.smooth) || 0, 0, 100) / 100, memA = 0.6 + 0.25 * sm, dead = 0.08 * sm, riseK = 1 - 0.45 * sm;
    const userSilent = silentByUser();
    const silent = userSilent || !readSignal();
    let over = false;
    for (let k = 0; k < NB; k++) {
      const v = silent ? 0 : Math.sqrt(A.mag[k]) * (1 + (k / NB) * 2.5) * A.gain * 2.2;
      A.mem[k] = A.mem[k] * memA + v * (1 - memA);
      if (A.mem[k] > 1) over = true;
      const fPrev = A.fast[k];
      A.fast[k] = A.fast[k] * 0.5 + v * 0.5;
      A.slow[k] = A.slow[k] * 0.96 + v * 0.04;
      const speed = A.fast[k] - fPrev;
      A.env[k] *= 0.8;
      // only a real hit counts: clearly above its own average AND climbing fast (small wiggles ignored)
      const above = A.fast[k] - A.slow[k] * 1.2 - 0.04;
      if (speed > 0.015 && above > 0) A.env[k] = Math.max(A.env[k], above + 2 * speed);
      const base = Math.min(A.mem[k], A.slow[k]);
      A.raw[k] = base * steady + (A.mem[k] - base) + A.env[k] * punch;
    }
    if (!silent) A.gain = clamp(A.gain * (over ? 0.985 : 1.002), 0.05, 20);
    let any = false;
    const cap = Math.max(HEAD, bassCurve());
    for (let k = 0; k < NB; k++) {
      let v = A.raw[k];
      for (let j = Math.max(0, k - 6); j <= Math.min(NB - 1, k + 6); j++) v = Math.max(v, A.raw[j] / Math.pow(1.5, Math.abs(j - k)));
      v = clamp(v * BOOST[k], 0, cap);
      const dv = v - A.disp[k];
      if (Math.abs(dv) < dead) { A.disp[k] += dv * 0.12; A.vel[k] = 0; } // wobble: drift, don't jump
      else if (dv > 0) { A.disp[k] += dv * riseK; A.vel[k] = 0; }
      else { A.vel[k] = Math.min(0.14, A.vel[k] + 0.02); A.disp[k] = Math.max(v, A.disp[k] - A.vel[k]); }
      if (A.disp[k] > 0.002) any = true;
    }
    if (O.style === "trap") trapStep(silent);
    return { silent, userSilent, any: any || (O.style === "trap" && TP.live) };
  }

  /* ───────── drawing ───────── */
  const cv = document.createElement("canvas");
  cv.className = "lk-viz2";
  cv.setAttribute("aria-hidden", "true");
  const ctx = cv.getContext("2d");
  let W = 0, H = 0, dpr = 1, colors = null, colorsAt = 0;
  function rgbOf(css) {
    const p = document.createElement("i"); p.style.color = css; p.style.display = "none"; document.body.appendChild(p);
    const m = getComputedStyle(p).color.match(/[\d.]+/g) || [47, 214, 160]; p.remove();
    return m.slice(0, 3).map(Number);
  }
  function accent() {
    const now = performance.now();
    if (colors && now - colorsAt < 2000) return colors; // the accent can change in Settings
    colorsAt = now;
    const st = getComputedStyle(document.querySelector(".app-shell") || document.documentElement);
    const a = rgbOf(st.getPropertyValue("--accent").trim() || "#2fd6a0");
    const top = a.map((c) => Math.round(c + (255 - c) * 0.62));
    colors = [`rgb(${a.join(",")})`, `rgb(${top.join(",")})`];
    return colors;
  }
  function place() {
    if (!O.on) { if (cv.parentNode) cv.remove(); return; }
    const shell = document.querySelector(".app-shell");
    if (O.layer === "back" && shell) {
      // above the wallpaper and the song video, under the panels
      const backdrop = shell.querySelector(":scope > .app-backdrop");
      if (cv.parentNode !== shell || cv.nextSibling !== backdrop) backdrop ? shell.insertBefore(cv, backdrop) : shell.prepend(cv);
    } else if (cv.parentNode !== document.body) document.body.appendChild(cv);
    cv.classList.toggle("is-front", O.layer !== "back");
    const full = !!(STY[O.style] || {}).full;
    cv.classList.toggle("lk-trap-free", full);
    if (full) { cv.style.height = ""; cv.style.opacity = String(clamp(O.opacity, 10, 100) / 100); size(); return; }
    const hPct = clamp(O.height, 5, 100) * topV() * Math.max(1, overall()); // room above the 100 % line for the boosts
    cv.style.height = Math.min(100, hPct) + "vh";
    cv.style.opacity = String(clamp(O.opacity, 10, 100) / 100);
    size();
  }
  function size() {
    const r = cv.getBoundingClientRect();
    dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(1, Math.round(r.width * dpr)), h = Math.max(1, Math.round(r.height * dpr));
    if (cv.width !== w) cv.width = w;
    if (cv.height !== h) cv.height = h;
    W = w; H = h;
  }
  addEventListener("resize", () => { if (cv.parentNode) size(); });

  /* ───────── presets (2026-12-11) ─────────
   * Every preset reads the same analysis (A.disp: 48 bands, 0 … 2) and has its
   * own settings in O.ps[preset] (defaults in STY[preset].def, controls in .ctl /
   * .seg). `shared` lists which of the common sliders apply to it; the rest are
   * hidden in Settings. Effects (glow, neon, trails, split, peaks) go through
   * paint(), so every preset gets them.
   *   bars    the original lab #3 bars
   *   mirror  bars growing up and down from a centre line anywhere on screen
   *   wave    one smooth curve, filled underneath (or mirrored, bass in the middle)
   *   led     Winamp-style stacked blocks
   *   ribbon  Siri-style ribbons, one per frequency range
   *   radial  bars around a circle with a picture in the middle, placed anywhere
   *   trap    Trap Nation bass ring around a picture, placed anywhere (its own
   *           analysis: 20–130 Hz linear, gated, bass zoom; see trapStep)
   * Ring presets (radial, trap) are placed and get their picture through
   * trap-controls.js (window.__lkRing(id)). Adding a preset: add it to STY and
   * give it a draw function in DRAW. */
  const ALL = ["layer", "fx", "height", "boost", "bass", "bars", "punch", "steady", "smooth", "opacity", "delay"];
  const not = (...k) => ALL.filter((x) => !k.includes(x));
  const PLACE = { free: false, x: 50, y: 50, s: 46, img: "", lastSrc: "", crop: null };
  const STY = {
    bars: { name: "Bars", peaks: true, shared: ALL, def: { width: 62, round: 4 },
      ctl: [["width", "Bar width", 20, 95, 1, "%"], ["round", "Corner roundness", 0, 12, 1, " px"]] },
    mirror: { name: "Mirror", full: true, peaks: true, shared: ALL, def: { width: 62, center: 50, reflect: 60, round: 4 },
      ctl: [["center", "Centre line", 10, 90, 1, "%"], ["reflect", "Lower half", 0, 100, 5, "%"], ["width", "Bar width", 20, 95, 1, "%"], ["round", "Corner roundness", 0, 12, 1, " px"]] },
    wave: { name: "Wave", shared: ALL, def: { line: 3, fill: 45, mirror: 0 },
      seg: [["mirror", "Shape", [["0", "Bass on the left"], ["1", "Bass in the middle"]]]],
      ctl: [["line", "Line width", 1, 10, 0.5, " px"], ["fill", "Fill", 0, 100, 5, "%"]] },
    led: { name: "LED", peaks: true, shared: ALL, def: { width: 72, seg: 7, gap: 3 },
      ctl: [["seg", "Block size", 3, 20, 1, " px"], ["gap", "Block gap", 1, 8, 1, " px"], ["width", "Bar width", 30, 95, 1, "%"]] },
    ribbon: { name: "Ribbons", shared: not("bars"), def: { layers: 3, thick: 3, flow: 50 },
      ctl: [["layers", "Ribbons", 1, 6, 1, ""], ["thick", "Thickness", 1, 8, 0.5, " px"], ["flow", "Flow speed", 0, 100, 5, "%"]] },
    radial: { name: "Radial", full: true, ring: true, shared: not("height"), def: Object.assign({}, PLACE, { s: 60, inner: 34, len: 100, thick: 55, spin: 0 }),
      ctl: [["inner", "Centre size", 15, 60, 1, "%"], ["len", "Bar length", 20, 200, 5, "%"], ["thick", "Bar thickness", 15, 100, 5, "%"], ["spin", "Spin", 0, 100, 5, "%"]] },
    trap: { name: "Trap", full: true, ring: true, shared: ["layer", "fx", "boost", "opacity", "delay"],
      def: Object.assign({}, PLACE, { mix: 0.35, thr: 58, zoom: 30, reach: 105, col: "white" }),
      seg: [["col", "Ring colour", [["white", "White"], ["accent", "Accent"]]]],
      ctl: [["zoom", "Bass zoom", 0, 60, 1, "%"], ["reach", "Reach", 40, 200, 5, "%"]] },
  };
  const PS = (id) => Object.assign({}, (STY[id || O.style] || STY.bars).def, O.ps && O.ps[id || O.style]);

  const bars = new Float32Array(256);
  const peaks = new Float32Array(256), peakV = new Float32Array(256);
  /** Fill / stroke a shape with the chosen effect. path(dx) builds the path. */
  function paint(path, g, c1, opt) {
    const fx = O.fx || "none";
    if (fx === "split") {
      ctx.save(); ctx.globalCompositeOperation = "lighter"; ctx.globalAlpha = .55;
      for (const [col, d] of [["#ff2a55", -2.5], ["#2a8cff", 2.5]]) {
        path(d * dpr);
        if (opt.fill) { ctx.fillStyle = col; ctx.fill(); }
        if (opt.line) { ctx.strokeStyle = col; ctx.lineWidth = opt.line; ctx.lineCap = ctx.lineJoin = "round"; ctx.stroke(); }
      }
      ctx.restore();
    }
    ctx.save();
    if (fx === "glow") { ctx.shadowColor = c1; ctx.shadowBlur = 22 * dpr; }
    path(0);
    if (opt.fill) { ctx.globalAlpha = (fx === "neon" ? .28 : 1) * (opt.fillA == null ? 1 : opt.fillA); ctx.fillStyle = opt.fillStyle || g; ctx.fill(); ctx.globalAlpha = 1; }
    if (opt.line) { ctx.strokeStyle = opt.lineStyle || g; ctx.lineWidth = opt.line; ctx.lineCap = ctx.lineJoin = "round"; ctx.stroke(); }
    ctx.restore();
    if (fx === "neon") { ctx.save(); ctx.shadowColor = c1; ctx.shadowBlur = 14 * dpr; ctx.strokeStyle = c1; ctx.lineWidth = 1.6 * dpr; path(0); ctx.stroke(); ctx.restore(); }
  }
  /** Winamp caps on bar tops (Effect › Peaks): x(i) left edge, top(i) bar top y. */
  function drawPeaks(n, x, bw, hOf, base, up, c1) {
    ctx.save(); ctx.fillStyle = c1;
    for (let i = 0; i < n; i++) {
      const h = hOf(i);
      if (h >= peaks[i]) { peaks[i] = h; peakV[i] = 0; } else { peakV[i] += 0.35 * dpr; peaks[i] = Math.max(h, peaks[i] - peakV[i]); } // hang, then fall with gravity
      ctx.fillRect(x(i), up ? base - peaks[i] - 6 * dpr : base + peaks[i] + 3 * dpr, bw, 3 * dpr);
    }
    ctx.restore();
  }
  function resample(src, n) {
    for (let i = 0; i < n; i++) { // 48 bands → n values
      const x = (i + 0.5) / n * NB - 0.5, a = clamp(Math.floor(x), 0, NB - 1), b = clamp(a + 1, 0, NB - 1), t = clamp(x - a, 0, 1);
      bars[i] = src[a] * (1 - t) + src[b] * t;
    }
  }
  const nBars = () => clamp(Math.round(O.bars), 16, 256);
  // height of 100 %: Height % of the window × the overall Boost; boosted bars climb above it
  const fullH = () => (clamp(O.height, 5, 100) / 100) * innerHeight * dpr * overall();
  function vGrad(y0, y1, c0, c1) { const g = ctx.createLinearGradient(0, y0, 0, y1); g.addColorStop(0, c0); g.addColorStop(1, c1); return g; }

  const DRAW = {
    bars(src, ps, c0, c1) {
      const n = nBars(), full = fullH(); resample(src, n);
      const gap = W / n, bw = gap * clamp(ps.width, 20, 95) / 100, r = Math.min(bw / 2, ps.round * dpr);
      const hOf = (i) => Math.min(H, Math.max(2 * dpr, bars[i] * full)), x = (i) => i * gap + (gap - bw) / 2;
      paint((dx) => { ctx.beginPath(); for (let i = 0; i < n; i++) ctx.roundRect(x(i) + dx, H - hOf(i), bw, hOf(i), [r, r, 0, 0]); },
        vGrad(H, Math.max(0, H - Math.max(1, full) * topV()), c0, c1), c1, { fill: 1 });
      if (O.fx === "peaks") drawPeaks(n, x, bw, hOf, H, true, c1);
    },
    mirror(src, ps, c0, c1) {
      const n = nBars(), full = fullH() * 0.6; resample(src, n);
      const cy = H * clamp(ps.center, 10, 90) / 100, k = clamp(ps.reflect, 0, 100) / 100;
      const gap = W / n, bw = gap * clamp(ps.width, 20, 95) / 100, r = Math.min(bw / 2, ps.round * dpr);
      const hOf = (i) => Math.min(cy, Math.max(1.5 * dpr, bars[i] * full)), x = (i) => i * gap + (gap - bw) / 2;
      const top = Math.max(1, full * topV()), g = ctx.createLinearGradient(0, cy - top, 0, cy + top * Math.max(k, .01));
      const t = top / (top + top * Math.max(k, .01));
      g.addColorStop(0, c1); g.addColorStop(t, c0); g.addColorStop(1, c1);
      paint((dx) => { ctx.beginPath(); for (let i = 0; i < n; i++) { const h = hOf(i), d = Math.max(1.5 * dpr, h * k); ctx.roundRect(x(i) + dx, cy - h, bw, h + d, r); } }, g, c1, { fill: 1 });
      if (O.fx === "peaks") drawPeaks(n, x, bw, hOf, cy, true, c1);
    },
    wave(src, ps, c0, c1) {
      const n = Math.max(16, Math.min(128, nBars())), full = fullH(); resample(src, n);
      const v = new Float32Array(n);
      if (+ps.mirror) for (let i = 0; i < n; i++) { const d = Math.abs(i - (n - 1) / 2) / ((n - 1) / 2); v[i] = bars[Math.min(n - 1, Math.round(d * (n - 1)))]; }
      else v.set(bars.subarray(0, n));
      const lw = ps.line * dpr, pts = [];
      for (let i = 0; i < n; i++) pts.push([i / (n - 1) * W, H - lw - Math.min(H - lw * 2, v[i] * full)]);
      const curve = (dx, close) => {
        ctx.beginPath();
        if (close) { ctx.moveTo(dx, H); ctx.lineTo(pts[0][0] + dx, pts[0][1]); } else ctx.moveTo(pts[0][0] + dx, pts[0][1]);
        for (let i = 1; i < n - 1; i++) { const p = pts[i], q = pts[i + 1]; ctx.quadraticCurveTo(p[0] + dx, p[1], (p[0] + q[0]) / 2 + dx, (p[1] + q[1]) / 2); }
        ctx.lineTo(pts[n - 1][0] + dx, pts[n - 1][1]);
        if (close) { ctx.lineTo(W + dx, H); ctx.closePath(); }
      };
      const g = vGrad(H, Math.max(0, H - Math.max(1, full) * topV()), c0, c1);
      if (ps.fill > 0) paint((dx) => curve(dx, true), g, c1, { fill: 1, fillA: ps.fill / 100 });
      paint((dx) => curve(dx, false), g, c1, { line: lw, lineStyle: c1 });
    },
    led(src, ps, c0, c1) {
      const n = nBars(), full = fullH(); resample(src, n);
      const gap = W / n, bw = gap * clamp(ps.width, 30, 95) / 100, sh = ps.seg * dpr, sg = ps.gap * dpr, step = sh + sg;
      const hOf = (i) => Math.min(H, bars[i] * full), x = (i) => i * gap + (gap - bw) / 2;
      paint((dx) => {
        ctx.beginPath();
        for (let i = 0; i < n; i++) { const k = Math.max(1, Math.floor(hOf(i) / step)); for (let j = 0; j < k; j++) ctx.rect(x(i) + dx, H - (j + 1) * step + sg, bw, sh); }
      }, vGrad(H, Math.max(0, H - Math.max(1, full) * topV()), c0, c1), c1, { fill: 1 });
      if (O.fx === "peaks") drawPeaks(n, x, bw, (i) => Math.max(step, Math.floor(hOf(i) / step) * step), H, true, c1);
    },
    ribbon(src, ps, c0, c1, now) {
      const L = clamp(Math.round(ps.layers), 1, 6), full = fullH(), cy = H * 0.55, lw = ps.thick * dpr;
      RB.t += (ps.flow / 100) * 0.05;
      const [r0, g0, b0] = c0.match(/[\d.]+/g).map(Number), [r1, g1, b1] = c1.match(/[\d.]+/g).map(Number);
      ctx.save(); ctx.globalCompositeOperation = "lighter";
      for (let l = 0; l < L; l++) {
        let lev = 0; const a = Math.floor(l * NB / L), b = Math.floor((l + 1) * NB / L);
        for (let k = a; k < b; k++) lev = Math.max(lev, src[k]);
        const amp = Math.min(cy - lw, lev * full * 0.55), f = 1.3 + l * 0.55, ph = RB.t * (0.7 + 0.35 * l) + l * 1.7, u = L > 1 ? l / (L - 1) : 0;
        const col = `rgba(${Math.round(r0 + (r1 - r0) * u)},${Math.round(g0 + (g1 - g0) * u)},${Math.round(b0 + (b1 - b0) * u)},${0.9 - l * 0.08})`;
        const steps = 96;
        const path = (dx) => {
          ctx.beginPath();
          for (let i = 0; i <= steps; i++) {
            const x = i / steps, env = Math.pow(Math.sin(Math.PI * x), 2);
            const y = cy + Math.sin(x * Math.PI * 2 * f + ph) * amp * env;
            i ? ctx.lineTo(x * W + dx, y) : ctx.moveTo(x * W + dx, y);
          }
        };
        paint(path, col, col, { line: lw, lineStyle: col });
      }
      ctx.restore();
    },
    radial(src, ps, c0, c1) {
      const P = ringAt("radial", ps), n = Math.max(24, Math.min(240, nBars())), half = n >> 1;
      resample(src, half);
      const bass = (src[0] + src[1] + src[2] + src[3]) / 4 * overall();
      RB.rb = RB.rb + (bass - RB.rb) * 0.3;
      RB.spin += (ps.spin / 100) * 0.012;
      const R = P.box / 2, r0 = R * ps.inner / 100 * (1 + Math.min(1, RB.rb) * 0.15);
      const maxLen = (R - r0) * ps.len / 100 * 0.62;
      const lw = Math.max(1.2 * dpr, (2 * Math.PI * r0 / n) * ps.thick / 100);
      const g = ctx.createRadialGradient(P.cx, P.cy, r0, P.cx, P.cy, r0 + maxLen * topV());
      g.addColorStop(0, c0); g.addColorStop(1, c1);
      paint((dx) => {
        ctx.beginPath();
        for (let i = 0; i < n; i++) {
          const b = i < half ? i : n - 1 - i; // mirrored, bass at the top
          const ang = -Math.PI / 2 + (i / n) * Math.PI * 2 + RB.spin;
          const len = 2 * dpr + Math.min(R - r0, bars[b] * overall() * maxLen);
          const c = Math.cos(ang), s = Math.sin(ang), rr = r0 + lw;
          ctx.moveTo(P.cx + c * rr + dx, P.cy + s * rr); ctx.lineTo(P.cx + c * (rr + len) + dx, P.cy + s * (rr + len));
        }
      }, g, c1, { line: lw });
      ringCentre("radial", P, r0, c0, c1);
    },
    trap(src, ps, c0, c1) {
      const P = ringAt("trap", ps), N2 = TP.N, v = TP.v;
      // the shape at full swing fills the box: r · zoom · (1 + reach)
      const reach = ps.reach / 100 * overall(), zmax = 1 + ps.zoom / 100;
      const r = P.box / 2 / (zmax * (1 + reach)), rr0 = r * (1 + (ps.zoom / 100) * TP.z), ext = rr0 * reach;
      const pts = [];
      for (let i = 0; i < N2; i++) { const a = (i / (N2 - 1)) * Math.PI, q = rr0 + v[i] * ext; pts.push([Math.sin(a) * q, -Math.cos(a) * q]); }
      for (let i = N2 - 2; i > 0; i--) { const a = (i / (N2 - 1)) * Math.PI, q = rr0 + v[i] * ext; pts.push([-Math.sin(a) * q, -Math.cos(a) * q]); }
      const m = pts.length, mid = (p, q) => [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
      const path = (dx) => {
        ctx.beginPath();
        const s0 = mid(pts[m - 1], pts[0]);
        ctx.moveTo(P.cx + s0[0] + dx, P.cy + s0[1]);
        for (let i = 0; i < m; i++) { const p = pts[i], q = mid(p, pts[(i + 1) % m]); ctx.quadraticCurveTo(P.cx + p[0] + dx, P.cy + p[1], P.cx + q[0] + dx, P.cy + q[1]); }
        ctx.closePath();
      };
      const fill = ps.col === "accent" ? c1 : "rgba(255,255,255,0.92)";
      paint(path, fill, ps.col === "accent" ? c1 : "#ffffff", { fill: 1 });
      ringCentre("trap", P, rr0, c0, c1);
    },
  };
  const RB = { t: 0, rb: 0, spin: 0 };

  /* ── ring presets: where they sit, their picture, the API trap-controls.js uses ── */
  function ringAt(id, ps) {
    const side = Math.min(innerWidth, innerHeight), d = STY[id].def;
    const x = ps.free ? ps.x : d.x, y = ps.free ? ps.y : d.y, s = ps.free ? ps.s : d.s;
    return { cx: x / 100 * innerWidth * dpr, cy: y / 100 * innerHeight * dpr, box: s / 100 * side * dpr };
  }
  const IMGS = new Map();
  function centreImage(ps) {
    if (!ps.img || !window.LK || !LK.assetUrl) return null;
    const url = LK.assetUrl(ps.img);
    if (!url) return null;
    let im = IMGS.get(url);
    if (!im) { im = new Image(); im.decoding = "async"; im.src = url; IMGS.set(url, im); }
    return im.complete && im.naturalWidth ? im : null;
  }
  function ringCentre(id, P, r, c0, c1) {
    const im = centreImage(PS(id));
    ctx.save();
    ctx.beginPath(); ctx.arc(P.cx, P.cy, r, 0, Math.PI * 2);
    if (im) {
      ctx.save(); ctx.clip();
      const k = Math.max((2 * r) / im.naturalWidth, (2 * r) / im.naturalHeight);
      ctx.drawImage(im, P.cx - im.naturalWidth * k / 2, P.cy - im.naturalHeight * k / 2, im.naturalWidth * k, im.naturalHeight * k);
      ctx.restore();
      ctx.lineWidth = Math.max(1.5 * dpr, r * 0.03); ctx.strokeStyle = "rgba(255,255,255,0.85)"; ctx.stroke();
    } else {
      const g = ctx.createLinearGradient(P.cx - r, P.cy - r, P.cx + r, P.cy + r);
      g.addColorStop(0, c0); g.addColorStop(1, "rgba(0,0,0,0.55)");
      ctx.fillStyle = g; ctx.fill();
      ctx.lineWidth = Math.max(1.5 * dpr, r * 0.035); ctx.strokeStyle = c1; ctx.stroke();
    }
    ctx.restore();
  }
  const ringApi = {};
  window.__lkRing = (id) => {
    if (!STY[id] || !STY[id].ring) return null;
    return (ringApi[id] ||= {
      id,
      get: () => PS(id),
      set(u) {
        const S = Object.assign(PS(id), u || {});
        S.mix = clamp(Number(S.mix) || 0, 0, 1); S.thr = clamp(Number(S.thr) || 0, 0, 100);
        S.x = clamp(Number(S.x), 0, 100); S.y = clamp(Number(S.y), 0, 100); S.s = clamp(Number(S.s) || STY[id].def.s, 8, 140);
        O.ps = Object.assign({}, O.ps, { [id]: S });
        try { localStorage.setItem(KEY, JSON.stringify(O)); } catch (e) {}
        wake();
      },
      reset() { this.set({ free: false, x: STY[id].def.x, y: STY[id].def.y, s: STY[id].def.s }); },
      defaults: STY[id].def,
      drawIdle() { if (O.style === id && !raf) { colors = null; draw(new Float32Array(NB)); } },
    });
  };

  /* ── Trap analysis (measured from a Trap Nation reference, 2026-12-07) ──
   * 72 points per half, top (12 o'clock) to bottom, on LINEAR bands 20–130 Hz,
   * gated against the loudest recent bass (Threshold sets the gate), smoothed
   * along the ring, squared; the disc zooms with the bass level. Follow all
   * sound blends in the whole spectrum (lows at the top, highs at the bottom). */
  const TP = { N: 72, v: new Float32Array(72), raw: new Float32Array(72), ref: undefined, bref: undefined, z: 0, live: false };
  function trapStep(silent) {
    const ps = PS("trap"), N2 = TP.N, hz = A.hz || (P.rate / N);
    const thr = clamp(ps.thr, 0, 100), drop = 30 - 0.26 * thr, range = 16;
    const h = new Float32Array(N2);
    let bassDb = -140;
    if (!silent) {
      const pw = (j) => { const m = SPEC[clamp(j, 1, N / 2 - 1)]; return m * m; };
      let peak = -140;
      for (let i = 0; i < N2; i++) {
        const f = (20 + 110 * i / (N2 - 1)) / hz, j = Math.floor(f), u = f - j;
        TP.raw[i] = 10 * Math.log10(pw(j) * (1 - u) + pw(j + 1) * u + 1e-14);
        peak = Math.max(peak, TP.raw[i]);
      }
      let p = 0, c = 0; for (let j = Math.max(1, Math.floor(30 / hz)); j <= Math.ceil(120 / hz); j++) { p += pw(j); c++; }
      bassDb = 10 * Math.log10(p / Math.max(1, c) + 1e-14);
      TP.ref = TP.ref === undefined ? peak : peak > TP.ref ? TP.ref + (peak - TP.ref) * 0.5 : TP.ref - 0.08;
      TP.bref = TP.bref === undefined ? bassDb : bassDb > TP.bref ? TP.bref + (bassDb - TP.bref) * 0.5 : TP.bref - 0.08;
      const gate = TP.ref - drop;
      for (let i = 0; i < N2; i++) h[i] = clamp((TP.raw[i] - gate) / range, 0, 1) * Math.min(1, (i / (N2 - 1)) / 0.12);
    }
    let cur = h;
    for (let pass = 0; pass < 2; pass++) { const nx = new Float32Array(N2); for (let i = 0; i < N2; i++) nx[i] = (cur[Math.max(0, i - 1)] + 2 * cur[i] + cur[Math.min(N2 - 1, i + 1)]) / 4; cur = nx; }
    const mix = clamp(ps.mix, 0, 1);
    let any = false;
    for (let i = 0; i < N2; i++) {
      let t = cur[i] * cur[i];
      if (mix > 0) { const x = i / (N2 - 1) * (NB - 1), a = Math.floor(x), b = Math.min(NB - 1, a + 1), u = x - a; t = (1 - mix) * t + mix * clamp((A.disp[a] * (1 - u) + A.disp[b] * u) / 2, 0, 1) * 0.85 * Math.min(1, (i / (N2 - 1)) / 0.12); }
      TP.v[i] += (t - TP.v[i]) * (t > TP.v[i] ? 0.9 : 0.35);
      if (TP.v[i] > 0.003) any = true;
    }
    const z = silent || TP.bref === undefined ? 0 : clamp((bassDb - (TP.bref - 21)) / 21, 0, 1);
    TP.z += (z - TP.z) * (z > TP.z ? 0.85 : 0.5);
    TP.live = any || TP.z > 0.01;
  }

  function draw(src) {
    if (O.fx === "trails") {
      ctx.save(); ctx.globalCompositeOperation = "destination-out"; ctx.fillStyle = "rgba(0,0,0,.28)"; ctx.fillRect(0, 0, W, H); ctx.restore();
    } else ctx.clearRect(0, 0, W, H);
    const [c0, c1] = accent();
    (DRAW[O.style] || DRAW.bars)(src, PS(), c0, c1);
  }

  /* ───────── loop ─────────
   * Runs every frame while music (or the wallpaper's sound) is audible. It only
   * stops when the user made it silent (paused, muted, volume 0) and the bars
   * have fallen; a quiet passage, a seek or a slow decode never stops it. A 1 s
   * watchdog restarts it if it is ever stopped while music plays. */
  // The bars step at a fixed 60 per second, like the lab, whatever the screen's refresh
  // rate: on a 120 Hz (ProMotion) screen a per-frame step made smoothing and gravity run
  // twice as fast (twitchy). Frames between two steps draw a blend of the two.
  const STEP = 1000 / 60, prevD = new Float32Array(NB), showD = new Float32Array(NB);
  let raf = 0, last = 0, lastT = 0, acc = 0, idle = false, res = { userSilent: false, any: true };
  function frame(now) {
    raf = 0;
    if (!O.on || document.hidden) return;
    schedule();
    if (window.__lkPower === "saver") { ctx.clearRect(0, 0, W, H); cancelAnimationFrame(raf); raf = 0; return; } // Battery Saver: no visualiser at all
    last = now;
    acc += lastT ? Math.min(250, now - lastT) : STEP;
    lastT = now;
    while (acc >= STEP) { prevD.set(A.disp); res = analyse(); acc -= STEP; }
    const f = acc / STEP;
    for (let k = 0; k < NB; k++) showD[k] = prevD[k] + (A.disp[k] - prevD[k]) * f;
    draw(showD);
    if (res.userSilent && !res.any) { idle = true; lastT = 0; acc = 0; cancelAnimationFrame(raf); raf = 0; ctx.clearRect(0, 0, W, H); }
  }
  function schedule() { if (!raf && O.on && !document.hidden && window.__lkPower !== "saver") raf = requestAnimationFrame(frame); }
  function wake() { if (!raf) lastT = 0; idle = false; schedule(); }
  const hook = () => {
    const e = engine();
    if (!e || e.__lkVizHooked) return;
    e.__lkVizHooked = true;
    for (const ev of ["play", "playing", "seeked", "volumechange", "loadeddata"]) e.addEventListener(ev, wake);
    e.addEventListener("loadstart", wantPCM); // start decoding the new song at once
  };
  document.addEventListener("visibilitychange", wake);
  window.addEventListener("lockin-power", () => { if (window.__lkPower === "saver") ctx.clearRect(0, 0, W, H); wake(); });
  setInterval(() => { if (!raf && !silentByUser()) wake(); }, 1000); // watchdog
  /* ───────── settings (Settings › Audio Player › Audio Visualizer) ───────── */
  function savePS(p) {
    O.ps = Object.assign({}, O.ps, { [O.style]: Object.assign({}, O.ps && O.ps[O.style], p) });
    save({});
  }
  function save(p) {
    if (p.fx === "peaks" || (p.style && O.fx === "peaks")) { const st = STY[p.style || O.style]; if (st && !st.peaks) p.fx = "none"; }
    const restyle = p.style && p.style !== O.style;
    Object.assign(O, p);
    if (restyle) { ctx.clearRect(0, 0, W, H); peaks.fill(0); }
    try { localStorage.setItem(KEY, JSON.stringify(O)); } catch (e) {}
    place(); render(); wake();
  }
  const ui = document.createElement("div");
  ui.className = "lk-viz2-ui";
  const seg = (key, opts) => `<div class="viz-option-row lk-viz2-seg" data-k="${key}">${opts.map(([v, l]) => `<button type="button" class="viz-option-btn" data-v="${v}">${l}</button>`).join("")}</div>`;
  const slide = (key, label, min, max, step, unit, hint) => `<div class="lk-viz2-slide" data-k="${key}"><label class="field-label">${label} — <b></b></label>
    <input type="range" min="${min}" max="${max}" step="${step}" data-unit="${unit}" aria-label="${label}">${hint ? `<small class="lk-trap-hint">${hint}</small>` : ""}</div>`;
  const sharedRow = (k, html) => `<div class="lk-viz2-sh" data-sh="${k}">${html}</div>`;
  ui.innerHTML =
    `<label class="field-label">Visualizer</label>` + seg("on", [["1", "On"], ["0", "Off"]]) +
    `<div class="lk-viz2-body"><label class="field-label">Preset</label>` +
    `<div class="viz-option-row lk-viz2-seg lk-viz2-styles" data-k="style">${Object.entries(STY).map(([id, st]) => `<button type="button" class="viz-option-btn" data-v="${id}">${st.name}</button>`).join("")}</div>` +
    `<div class="lk-viz2-own"></div>` +
    sharedRow("layer", `<label class="field-label">Layer</label>` + seg("layer", [["back", "Behind panels"], ["front", "In front"]])) +
    sharedRow("fx", `<label class="field-label">Effect</label>` + seg("fx", [["none", "None"], ["glow", "Glow"], ["neon", "Neon"], ["trails", "Trails"], ["split", "Split"], ["peaks", "Peaks"]])) +
    sharedRow("height", slide("height", "Height", 5, 100, 1, "%")) +
    sharedRow("boost", slide("boost", "Boost", 0, 400, 5, "%")) +
    sharedRow("bass", slide("bass", "Bass boost", 1, 6, 0.1, "×")) +
    sharedRow("bars", slide("bars", "Bars", 16, 256, 4, "")) +
    sharedRow("punch", slide("punch", "Punch", 0, 300, 5, "%")) +
    sharedRow("steady", slide("steady", "Steady level", 20, 100, 5, "%")) +
    sharedRow("smooth", slide("smooth", "Smoothness", 0, 100, 5, "%")) +
    sharedRow("opacity", slide("opacity", "Opacity", 10, 100, 1, "%")) +
    sharedRow("delay", slide("delay", "Visual delay", 0, 400, 5, " ms")) + `</div>`;
  // the chosen preset's own settings (sliders / switches saved in O.ps[preset])
  let ownFor = "";
  function buildOwn() {
    const own = ui.querySelector(".lk-viz2-own"), st = STY[O.style] || STY.bars;
    if (ownFor === O.style && own.childElementCount) return;
    ownFor = O.style;
    own.innerHTML = `<label class="field-label lk-viz2-ownhead">${st.name} settings</label>` +
      (st.seg || []).map(([k, label, opts]) => `<label class="field-label">${label}</label>` + seg(k, opts).replace('lk-viz2-seg"', 'lk-viz2-seg" data-ps="1"')).join("") +
      (st.ctl || []).map(([k, label, mn, mx, step, unit]) => slide(k, label, mn, mx, step, unit).replace('class="lk-viz2-slide"', 'class="lk-viz2-slide" data-ps="1"')).join("") +
      (st.ring ? `<div class="lk-viz2-ringslot"></div>` : "");
    if (window.lockinRing && window.lockinRing.sync) window.lockinRing.sync();
  }
  ui.addEventListener("click", (e) => {
    e.stopPropagation();
    const b = e.target.closest(".lk-viz2-seg button");
    if (!b) return;
    const k = b.parentNode.dataset.k;
    if (b.parentNode.dataset.ps) return savePS({ [k]: isNaN(+b.dataset.v) ? b.dataset.v : Number(b.dataset.v) });
    save({ [k]: k === "on" ? b.dataset.v === "1" : b.dataset.v });
  });
  ui.addEventListener("pointerdown", (e) => e.stopPropagation());
  ui.addEventListener("input", (e) => {
    const box = e.target.closest(".lk-viz2-slide");
    if (box) (box.dataset.ps ? savePS : save)({ [box.dataset.k]: Number(e.target.value) });
  });
  function render() {
    if (!STY[O.style]) O.style = "bars";
    buildOwn();
    const ps = PS(), use = STY[O.style].shared;
    for (const row of ui.querySelectorAll(".lk-viz2-sh")) row.hidden = !use.includes(row.dataset.sh);
    const pk = ui.querySelector('.lk-viz2-seg[data-k="fx"] button[data-v="peaks"]');
    if (pk) pk.hidden = !STY[O.style].peaks;
    for (const row of ui.querySelectorAll(".lk-viz2-seg")) {
      const k = row.dataset.k, cur = k === "on" ? (O.on ? "1" : "0") : row.dataset.ps ? String(ps[k]) : String(O[k]);
      for (const b of row.children) b.classList.toggle("active", b.dataset.v === cur);
    }
    for (const box of ui.querySelectorAll(".lk-viz2-slide")) {
      const k = box.dataset.k, inp = box.querySelector("input"), val = box.dataset.ps ? ps[k] : O[k];
      if (document.activeElement !== inp) inp.value = String(val);
      box.querySelector("b").textContent = val + inp.dataset.unit;
    }
    // Off: only the On / Off switch stays
    ui.querySelector(".lk-viz2-body").hidden = !O.on;
  }
  let queued = false;
  function mount() {
    queued = false;
    hook();
    if (O.on && !cv.parentNode) place();
    else if (O.on && O.layer === "back" && cv.parentNode !== document.querySelector(".app-shell")) place();
    // the old controls: hide everything in the subsection but its title, add ours
    for (const sub of document.querySelectorAll(".settings-subsection")) {
      const head = sub.firstElementChild;
      if (!head || !/^Audio Visualizer/i.test(head.textContent.trim())) continue;
      sub.classList.add("lk-viz2-sub");
      if (ui.parentNode !== sub) { sub.appendChild(ui); render(); }
    }
  }
  if (window.LK && LK.dom) LK.dom.onChange(() => { if (!queued) { queued = true; requestAnimationFrame(mount); } });
  window.lockinViz = { presets: () => Object.keys(STY), get: () => Object.assign({}, O), set: save, state: () => ({ gain: +A.gain.toFixed(3), bars: Array.from(A.disp, (v) => +v.toFixed(2)), idle, running: !!raf, pcm: P.state, pcmErr: P.err, pcmSec: P.data ? +(P.data.length / P.rate).toFixed(1) : 0 }) };
  mount();
  wake();
})();
