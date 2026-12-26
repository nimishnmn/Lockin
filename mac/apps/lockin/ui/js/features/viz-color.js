/* Visualiser colour modes, next to the app's own Themed / Custom.
 *
 * Both modes work from the BACKDROP: the exact pixels of the live wallpaper
 * (or the song's video) that sit behind the visualiser canvas on screen. The
 * wallpaper is drawn with object-fit / background-size "cover", so the canvas's
 * screen rectangle maps straight to a rectangle of the video frame (backdrop()).
 * It is re-grabbed every 2nd drawn frame, so colours follow the video with
 * about 30 ms delay.
 *
 *   Wallpaper  like After Effects Levels → Fast Blur on the patch behind the
 *              bars: pixels darker than Threshold go black, brighter ones keep
 *              their colour at full strength, then it is blurred and the bars
 *              take those colours in place (a bar over orange grass is orange).
 *              "Colour spread" slider: 0 % = the patch's one average bright
 *              colour, 100 % = every bar coloured by what is right behind it.
 *   Glass      the patch behind the bars, refracted: magnified and displaced
 *              in waves (Refraction slider), lightened, with bright top-left
 *              edges and a thin light rim (CSS drop-shadow, .lk-viz-glass).
 *
 * Hook: the app's visualiser calls window.__lkVizColor(ctx, W, H) at the end of
 * every frame (bundle patch) and this recolours what was drawn ("source-in"),
 * so it works for every preset. Ring presets (Trap, Radial) call it before
 * drawing their centre picture so the picture keeps its own colours.
 * With no wallpaper, Wallpaper falls back to white and Glass to frosted white.
 * Stored in localStorage "lockin-viz-color" { mode: app|glass|wall, mix, thr, refr }.
 */
(() => {
  const KEY = "lockin-viz-color";
  const C = Object.assign({ mode: "app", mix: 1, thr: 0.35, refr: 0.5 }, (() => { try { return JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch (e) { return {}; } })());
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const mk = (w, h) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return c; };

  /* ---------- the backdrop behind an element ---------- */
  let bgImg = new Image();
  /** The visible wallpaper source and its natural size. */
  function source() {
    const sv = document.querySelector("video.lk-song-video.is-on");
    if (sv && sv.readyState >= 2 && sv.videoWidth) return { el: sv, w: sv.videoWidth, h: sv.videoHeight };
    const still = document.querySelector(".app-wallpaper-still");
    if (still && (still.naturalWidth || still.width)) return { el: still, w: still.naturalWidth || still.width, h: still.naturalHeight || still.height };
    const v = document.querySelector("video.app-wallpaper-video");
    if (v && v.readyState >= 2 && v.videoWidth) return { el: v, w: v.videoWidth, h: v.videoHeight };
    const img = document.querySelector(".app-wallpaper-canvaswrap.is-img-fallback .app-wallpaper-imgvideo");
    if (img && img.complete && img.naturalWidth) return { el: img, w: img.naturalWidth, h: img.naturalHeight };
    const bg = document.querySelector("div.app-wallpaper");
    const m = bg && /url\("?(.*?)"?\)/.exec(bg.style.backgroundImage || "");
    if (m) {
      if (bgImg.src !== new URL(m[1], location.href).href) { bgImg = new Image(); bgImg.crossOrigin = "anonymous"; bgImg.src = m[1]; }
      if (bgImg.complete && bgImg.naturalWidth) return { el: bgImg, w: bgImg.naturalWidth, h: bgImg.naturalHeight, rectEl: bg };
    }
    return null;
  }
  let warned = false;
  /** Draw the wallpaper pixels behind `rect` (CSS px) into canvas `out`. */
  function backdrop(rect, out) {
    const s = source();
    if (!s) return false;
    const er = (s.rectEl || s.el).getBoundingClientRect();
    if (!er.width || !er.height) return false;
    const k = Math.max(er.width / s.w, er.height / s.h); // cover
    const ox = er.left + (er.width - s.w * k) / 2, oy = er.top + (er.height - s.h * k) / 2;
    const sx = (rect.left - ox) / k, sy = (rect.top - oy) / k, sw = rect.width / k, sh = rect.height / k;
    const x = out.getContext("2d");
    try {
      x.clearRect(0, 0, out.width, out.height);
      // clip the source rect to the frame (an out-of-range source rect can draw nothing in WebKit)
      const cx0 = Math.max(0, sx), cy0 = Math.max(0, sy), cx1 = Math.min(s.w, sx + sw), cy1 = Math.min(s.h, sy + sh);
      if (cx1 <= cx0 || cy1 <= cy0) return false;
      const fx = out.width / sw, fy = out.height / sh;
      x.drawImage(s.el, cx0, cy0, cx1 - cx0, cy1 - cy0, (cx0 - sx) * fx, (cy0 - sy) * fy, (cx1 - cx0) * fx, (cy1 - cy0) * fy);
      return true;
    } catch (e) {
      if (!warned) { warned = true; console.warn("[lk-viz-color] cannot read the wallpaper's pixels", e); }
      return false;
    }
  }
  const rectOf = (cv) => (cv.classList.contains("lk-trap-free") ? { left: 0, top: 0, width: innerWidth, height: innerHeight } : cv.getBoundingClientRect());

  /* ---------- Wallpaper: levels → blur → colours ---------- */
  // two-pass box blur on RGBA bytes (radius r), in place
  function boxBlur(d, w, h, r) {
    const t = new Float32Array(d.length);
    for (let pass = 0; pass < 2; pass++) {
      for (let y = 0; y < h; y++) for (let c = 0; c < 3; c++) { // horizontal: d → t
        const row = y * w;
        let acc = 0;
        for (let i = -r; i <= r; i++) acc += d[(row + clamp(i, 0, w - 1)) * 4 + c];
        for (let x = 0; x < w; x++) {
          t[(row + x) * 4 + c] = acc / (2 * r + 1);
          acc += d[(row + clamp(x + r + 1, 0, w - 1)) * 4 + c] - d[(row + clamp(x - r, 0, w - 1)) * 4 + c];
        }
      }
      for (let x = 0; x < w; x++) for (let c = 0; c < 3; c++) { // vertical: t → d
        let acc = 0;
        for (let i = -r; i <= r; i++) acc += t[(clamp(i, 0, h - 1) * w + x) * 4 + c];
        for (let y = 0; y < h; y++) {
          d[(y * w + x) * 4 + c] = acc / (2 * r + 1);
          acc += t[(clamp(y + r + 1, 0, h - 1) * w + x) * 4 + c] - t[(clamp(y - r, 0, h - 1) * w + x) * 4 + c];
        }
      }
    }
  }
  function wallMap(st, rect) {
    const w = 96, h = clamp(Math.round((96 * rect.height) / Math.max(1, rect.width)), 8, 96);
    if (!st.grab || st.grab.width !== w || st.grab.height !== h) { st.grab = mk(w, h); st.grab.getContext("2d", { willReadFrequently: true }); st.map = mk(w, h); }
    if (!backdrop(rect, st.grab)) return false;
    const gx = st.grab.getContext("2d");
    const img = gx.getImageData(0, 0, w, h), d = img.data;
    const thr = C.thr, span = Math.max(0.04, 1 - thr);
    let ar = 0, ag = 0, ab = 0, aw = 0;
    for (let i = 0; i < d.length; i += 4) {
      const r = d[i], g = d[i + 1], b = d[i + 2];
      // brightness: half luminance, half strongest channel, so a saturated blue is not "dark"
      const lum = (0.5 * (0.2126 * r + 0.7152 * g + 0.0722 * b) + 0.5 * Math.max(r, g, b)) / 255;
      let k = clamp((lum - thr) / span, 0, 1);
      k = k * k * (3 - 2 * k); // soft knee
      const f = (255 / Math.max(r, g, b, 1)) * k; // keep the hue, full strength
      d[i] = r * f; d[i + 1] = g * f; d[i + 2] = b * f; d[i + 3] = 255;
      ar += d[i] * k; ag += d[i + 1] * k; ab += d[i + 2] * k; aw += k;
    }
    boxBlur(d, w, h, 3);
    st.map.getContext("2d").putImageData(img, 0, 0);
    st.avg = aw > 0.5 ? [ar / aw, ag / aw, ab / aw].map(Math.round) : [255, 255, 255];
    return true;
  }

  /* ---------- Glass: refracted backdrop + edges ---------- */
  function glassTex(st, rect, now) {
    const w = 240, h = clamp(Math.round((240 * rect.height) / Math.max(1, rect.width)), 16, 240);
    if (!st.bd || st.bd.width !== w || st.bd.height !== h) { st.bd = mk(w, h); st.tex = mk(w, h); }
    const ok = backdrop(rect, st.bd);
    const tx = st.tex.getContext("2d");
    tx.clearRect(0, 0, w, h);
    if (ok) {
      // magnify 1.0–1.25× toward the middle and shift each 4 px strip in a slow wave
      const R = C.refr, zoom = 1 + 0.25 * R, amp = 10 * R, step = 4;
      const sh = h / zoom, sy = (h - sh) / 2 - 3 * R; // the lens lifts the image a little
      for (let x = 0; x < w; x += step) {
        const wave = Math.sin(x / 13 + now / 900) * amp + Math.sin(x / 5.3) * amp * 0.35;
        const sx = w / 2 + (x - w / 2) / zoom + wave;
        tx.drawImage(st.bd, clamp(sx, 0, w - step / zoom), clamp(sy, 0, h - sh), step / zoom, sh, x, 0, step, h);
      }
      tx.fillStyle = "rgba(255,255,255,0.16)"; // frosting
      tx.fillRect(0, 0, w, h);
    } else {
      const g = tx.createLinearGradient(0, 0, 0, h);
      g.addColorStop(0, "rgba(255,255,255,0.62)");
      g.addColorStop(1, "rgba(255,255,255,0.2)");
      tx.fillStyle = g; tx.fillRect(0, 0, w, h);
    }
  }
  function glassEdges(st, ctx, W, H) {
    // edge band = the shape minus itself shifted down-right: bright top and left rims
    if (!st.edge || st.edge.width !== W || st.edge.height !== H) st.edge = mk(W, H);
    const e = st.edge.getContext("2d"), s = Math.max(1.5, Math.min(W, H) / 220);
    e.globalCompositeOperation = "copy";
    e.drawImage(ctx.canvas, 0, 0);
    e.globalCompositeOperation = "destination-out";
    e.drawImage(ctx.canvas, s, s * 1.6);
    e.globalCompositeOperation = "source-in";
    e.fillStyle = "#fff";
    e.fillRect(0, 0, W, H);
    e.globalCompositeOperation = "source-over";
    return st.edge;
  }

  /* ---------- the end-of-frame hook ---------- */
  const ST = new WeakMap();
  let glassOn = null;
  function markGlass() {
    const on = C.mode === "glass";
    if (on === glassOn) return;
    glassOn = on;
    document.querySelectorAll(".audio-viz-canvas").forEach((c) => c.classList.toggle("lk-viz-glass", on));
  }
  window.__lkVizColor = function (ctx, W, H) {
    if (C.mode === "app") { if (glassOn) markGlass(); return false; }
    markGlass();
    const cv = ctx.canvas;
    if (C.mode === "glass" && !cv.classList.contains("lk-viz-glass")) cv.classList.add("lk-viz-glass");
    let st = ST.get(cv);
    if (!st) ST.set(cv, (st = { n: 0 }));
    const fresh = st.n++ % 2 === 0; // re-grab the backdrop every 2nd frame
    const rect = rectOf(cv);
    ctx.save();
    if (C.mode === "wall") {
      if (fresh || !st.map) st.has = wallMap(st, rect);
      ctx.globalCompositeOperation = "source-in";
      const a = st.has ? st.avg : [255, 255, 255];
      ctx.fillStyle = `rgb(${a[0]},${a[1]},${a[2]})`;
      ctx.fillRect(0, 0, W, H);
      if (st.has && C.mix > 0) {
        ctx.globalCompositeOperation = "source-atop";
        ctx.globalAlpha = C.mix;
        ctx.imageSmoothingEnabled = true;
        ctx.drawImage(st.map, 0, 0, W, H);
      }
    } else {
      if (fresh || !st.tex) glassTex(st, rect, performance.now());
      const edge = glassEdges(st, ctx, W, H);
      ctx.globalCompositeOperation = "source-in";
      ctx.imageSmoothingEnabled = true;
      ctx.drawImage(st.tex, 0, 0, W, H);
      ctx.globalCompositeOperation = "source-over";
      ctx.globalAlpha = 0.85;
      ctx.drawImage(edge, 0, 0);
    }
    ctx.restore();
    return true;
  };

  function set(u) {
    Object.assign(C, u || {});
    C.mix = clamp(Number(C.mix) || 0, 0, 1);
    C.thr = clamp(Number(C.thr) || 0, 0, 0.95);
    C.refr = clamp(Number(C.refr) || 0, 0, 1);
    try { localStorage.setItem(KEY, JSON.stringify(C)); } catch (e) {}
    markGlass();
    render();
  }

  /* ---------- Settings: two more buttons in the Color Mode row ---------- */
  const btn = (mode, label, hint) => {
    const b = document.createElement("button");
    b.type = "button"; b.className = "viz-option-btn lk-cm-btn"; b.dataset.cm = mode; b.textContent = label; b.title = hint;
    b.addEventListener("click", (e) => { e.stopPropagation(); set({ mode: C.mode === mode ? "app" : mode }); });
    return b;
  };
  const bGlass = btn("glass", "Glass", "See-through glass bars that bend the wallpaper behind them");
  const bWall = btn("wall", "Wallpaper", "Bars take the bright colours of the wallpaper or song video right behind them");
  const extra = document.createElement("div");
  extra.className = "lk-cm-extra";
  const slider = (cls, label, hint) => `<div class="${cls}"><label class="field-label">${label} — <b></b></label>
    <input type="range" min="0" max="100" step="1" aria-label="${label}"><small class="lk-trap-hint">${hint}</small></div>`;
  extra.innerHTML =
    slider("s-thr", "Threshold", "Higher = only the brightest parts of the picture colour the bars; darker parts go black") +
    slider("s-mix", "Colour spread", "0% one colour from the picture · 100% each bar takes the colour right behind it") +
    slider("s-refr", "Refraction", "How much the glass bends and magnifies what is behind it");
  extra.addEventListener("click", (e) => e.stopPropagation());
  extra.addEventListener("pointerdown", (e) => e.stopPropagation());
  const SL = { "s-thr": "thr", "s-mix": "mix", "s-refr": "refr" };
  for (const [cls, key] of Object.entries(SL)) {
    extra.querySelector(`.${cls} input`).addEventListener("input", (e) => set({ [key]: Number(e.target.value) / 100 }));
  }

  let row = null;
  function render() {
    if (!row) return;
    bGlass.classList.toggle("active", C.mode === "glass");
    bWall.classList.toggle("active", C.mode === "wall");
    extra.hidden = C.mode === "app";
    extra.querySelector(".s-thr").hidden = C.mode !== "wall";
    extra.querySelector(".s-mix").hidden = C.mode !== "wall";
    extra.querySelector(".s-refr").hidden = C.mode !== "glass";
    for (const [cls, key] of Object.entries(SL)) {
      const inp = extra.querySelector(`.${cls} input`);
      if (document.activeElement !== inp) inp.value = String(Math.round(C[key] * 100));
      extra.querySelector(`.${cls} b`).textContent = Math.round(C[key] * 100) + "%";
    }
  }
  let queued = false;
  function mount() {
    queued = false;
    const r = [...document.querySelectorAll(".lk-viz-colormode")].find((x) => x.offsetParent !== null);
    if (!r) return;
    if (row !== r || bGlass.parentNode !== r) {
      row = r;
      r.append(bGlass, bWall);
      // the app's own buttons (Themed / Custom) switch back to its colours
      r.addEventListener("click", (e) => { const b = e.target.closest(".viz-option-btn:not(.lk-cm-btn)"); if (b && C.mode !== "app") set({ mode: "app" }); });
    }
    if (extra.previousElementSibling !== r) r.after(extra);
    render();
  }
  if (window.LK && LK.dom) LK.dom.onChange(() => { if (!queued) { queued = true; requestAnimationFrame(mount); } });
  window.lockinVizColor = { get: () => Object.assign({}, C), set };
})();
