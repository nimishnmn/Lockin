/* ───────── Boost reaction (Settings › Audio Visualizer › Reaction › Boost) ─────────
 * Picked by Nimish from the visualiser lab (lockin-rs/viz-lab, card #3, 2026-12-09).
 * It is the Cava / Monstercat way of drawing a spectrum, plus a bass boost:
 *  1. Own unsmoothed 2048-point analyser, 48 log-spaced bands 30 Hz – 16 kHz
 *     (mean linear magnitude per band), then spread onto however many bins the
 *     bars preset reads (the bars average them left → right).
 *  2. Per band: sqrt(magnitude) × a tilt that lifts the highs (music falls about
 *     −3 dB/octave) × auto-gain. Auto-gain turns down fast when any band passes
 *     100% and creeps up slowly otherwise, so the UNboosted bars live under 100%.
 *  3. Integral smoothing (60/40 with the last frame), then Monstercat spread:
 *     each bar is at least its neighbours ÷ 1.5^distance (±6 bands).
 *  4. Bass boost: band x (0 … 1 left → right) × (1 + (1 − x/0.5)³) for x < 0.5,
 *     so the first bar moves 2×, tapering on a cubic curve to 1× at the middle.
 *  5. Gravity: bars rise at once and fall with acceleration.
 *  6. Headroom: values run 0 … 2. They are written as value ÷ 2, and the app
 *     draws the bars up to 2 × Max Height (capped at the window) while this
 *     reaction is on (window.__lkVizHead = 2), so 100% bars stay where they were
 *     and boosted bass can climb above them.
 *  7. Muted, paused or silent: no auto-gain growth and the bars fall flat.
 */
(function () {
  "use strict";
  const NB = 48, HEAD = 2;
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const S = { an: null, buf: null, edges: null, mem: new Float32Array(NB), disp: new Float32Array(NB), vel: new Float32Array(NB), gain: 1, out: new Float32Array(NB) };
  const BOOST = Float32Array.from({ length: NB }, (_, k) => { const x = k / (NB - 1); return x < 0.5 ? 1 + Math.pow(1 - x / 0.5, 3) : 1; });

  function analyser(main) {
    if (S.an && S.an.context === main.context) return S.an;
    try {
      const a = main.context.createAnalyser();
      a.fftSize = 2048; a.smoothingTimeConstant = 0; a.minDecibels = -100; a.maxDecibels = -10;
      main.connect(a);
      S.an = a; S.buf = new Float32Array(a.frequencyBinCount);
      const hz = a.context.sampleRate / a.fftSize, top = Math.min(a.frequencyBinCount - 1, Math.round(16000 / hz));
      S.edges = new Int32Array(NB + 1);
      for (let k = 0; k <= NB; k++) S.edges[k] = clamp(Math.round((30 * Math.pow(16000 / 30, k / NB)) / hz), 1, top);
      for (let k = 1; k <= NB; k++) if (S.edges[k] <= S.edges[k - 1]) S.edges[k] = S.edges[k - 1] + 1;
    } catch (e) { S.an = null; }
    return S.an;
  }

  // Is the music silent on purpose? (muted, volume 0, paused) — unless the visualiser follows the wallpaper's sound.
  function silentByUser() {
    if (window.__lkVizAlive && window.__lkVizAlive()) return false;
    const a = document.querySelector("audio[data-track-id]");
    return !a || a.paused || a.muted || a.volume === 0;
  }

  window.lockinBoostState = S; // devtools
  window.__lkBoostReact = function (c, main) {
    const an = analyser(main);
    if (!an) return;
    an.getFloatFrequencyData(S.buf);
    let energy = 0;
    const mag = new Float32Array(NB);
    for (let k = 0; k < NB; k++) {
      const a = S.edges[k], b = Math.max(a, S.edges[k + 1] - 1);
      let m = 0; for (let j = a; j <= b; j++) m += Math.pow(10, Math.max(-140, S.buf[j]) / 20);
      mag[k] = m / (b - a + 1); energy += mag[k];
    }
    const silent = silentByUser() || energy / NB < 1e-5;
    const raw = new Float32Array(NB); let over = false;
    for (let k = 0; k < NB; k++) {
      const tilt = 1 + (k / NB) * 2.5;
      const v = silent ? 0 : Math.sqrt(mag[k]) * tilt * S.gain * 2.2;
      S.mem[k] = S.mem[k] * 0.6 + v * 0.4;
      raw[k] = S.mem[k]; if (raw[k] > 1) over = true;
    }
    if (!silent) S.gain = clamp(S.gain * (over ? 0.985 : 1.002), 0.05, 20);
    for (let k = 0; k < NB; k++) { // Monstercat spread, ±6 bands
      let v = raw[k];
      for (let j = Math.max(0, k - 6); j <= Math.min(NB - 1, k + 6); j++) v = Math.max(v, raw[j] / Math.pow(1.5, Math.abs(j - k)));
      v = clamp(v * BOOST[k], 0, HEAD);
      if (v >= S.disp[k]) { S.disp[k] = v; S.vel[k] = 0; }
      else { S.vel[k] = Math.min(0.14, S.vel[k] + 0.02); S.disp[k] = Math.max(v, S.disp[k] - S.vel[k]); }
      S.out[k] = S.disp[k];
    }
    // spread the 48 bands over the app's bins (linear interpolation), as value ÷ HEAD
    const n = c.length;
    for (let i = 0; i < n; i++) {
      const x = (i + 0.5) / n * NB - 0.5, a = clamp(Math.floor(x), 0, NB - 1), b = clamp(a + 1, 0, NB - 1), t = clamp(x - a, 0, 1);
      c[i] = Math.round(clamp((S.out[a] * (1 - t) + S.out[b] * t) / HEAD, 0, 1) * 255);
    }
  };
  window.__lkBoostHead = HEAD;
})();

/* ───────── Visual delay (Settings › Audio Visualizer, under Reaction) ─────────
 * Speakers and above all Bluetooth play the sound later than the app makes it.
 * The visualiser (and the song video) follow a silent copy of the song; this
 * holds that copy back by the chosen delay so the bars land on what you hear.
 * native-audio.js reads window.lockinVizDelay() when it keeps the copy in step.
 */
(function () {
  "use strict";
  const KEY = "lockin-viz-delay";
  let ms = Number(localStorage.getItem(KEY) || 0) || 0;
  window.lockinVizDelay = () => ms;
  const box = document.createElement("div");
  box.className = "lk-viz-delay";
  box.innerHTML = `<label class="field-label">Visual delay — <b></b></label>
    <input type="range" min="0" max="400" step="5" aria-label="Visual delay">
    <small class="lk-trap-hint">Raise it until the bars hit with the sound you hear (Bluetooth usually needs 150–300 ms)</small>`;
  const inp = box.querySelector("input"), val = box.querySelector("b");
  const show = () => { val.textContent = ms + " ms"; if (document.activeElement !== inp) inp.value = String(ms); };
  inp.addEventListener("input", () => { ms = Number(inp.value) || 0; try { localStorage.setItem(KEY, String(ms)); } catch (e) {} show(); if (window.__lkNativeAudio && window.__lkNativeAudio.resync) window.__lkNativeAudio.resync(); });
  box.addEventListener("click", (e) => e.stopPropagation());
  box.addEventListener("pointerdown", (e) => e.stopPropagation());
  let queued = false;
  function mount() {
    queued = false;
    const lab = [...document.querySelectorAll("label.field-label")].find((l) => l.offsetParent !== null && /^Reaction\b/.test(l.textContent.trim()));
    if (!lab) return;
    let row = lab.nextElementSibling;
    if (!row) return;
    if (box.previousElementSibling !== row) row.after(box);
    show();
  }
  if (window.LK && LK.dom) LK.dom.onChange(() => { if (!queued) { queued = true; requestAnimationFrame(mount); } });
})();
