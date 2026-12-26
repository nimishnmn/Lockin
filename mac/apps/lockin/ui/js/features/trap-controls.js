/* Ring presets (Trap, Radial): Settings › Audio Player › Audio Visualizer,
 * shown inside the chosen preset's own settings (viz-cava.js, 2026-12-11). Each keeps its own settings
 * (viz-cava.js, window.__lkRing(id)). To add another ring preset, give it
 * ring: true in STY in viz-cava.js and add it to RING_PRESETS below.
 *   Centre picture     drop or choose a picture; a cropper lets you zoom and
 *                      pan it inside a circle; the circle replaces the centre
 *                      disc (saved as assets/ring-<preset>.png). Both presets.
 * Trap only:
 *   Follow all sound   0–100 %  (0 = bass hits only, 100 = vocals, synths, hats too)
 *   Threshold          0–100    (higher = only louder sounds move the ring)
 *   Place on screen    hides every panel; drag the ring anywhere, drag a
 *                      corner to resize (like Photoshop), Enter / Done to keep.
 * The ring's place is saved as % of the window (centre x / y, size of the
 * shorter side), so it scales with the window. With Trap chosen, the
 * preset's Max Height / Horizontal Position / Horizontal Scale are hidden
 * (the ring is placed and sized directly instead). Values live in visualizer.js (window.__lkTrap).
 */
(() => {
  const RING_PRESETS = { trap: 1, radial: 1 };
  let cur = "trap"; // the ring preset whose controls are showing
  const T = () => window.__lkRing && window.__lkRing(cur);
  const box = document.createElement("div");
  box.className = "lk-trap-ctl";
  box.innerHTML = `
    <div class="lk-ring-pic">
      <div class="lk-ring-drop" role="button" tabindex="0" aria-label="Drop or choose a centre picture">
        <span class="lk-ring-thumb"></span>
        <span class="lk-ring-copy"><strong>Centre picture</strong><small>Drop a picture here or click to choose</small></span>
      </div>
      <button type="button" class="viz-option-btn b-recrop" hidden>Adjust crop</button>
      <button type="button" class="viz-option-btn b-clearpic" hidden>Remove</button>
    </div>
    <div class="lk-trap-only">
    <label class="field-label">Follow all sound — <b class="v-mix"></b></label>
    <input type="range" min="0" max="100" step="1" class="r-mix" aria-label="How much the ring follows all sound">
    <small class="lk-trap-hint">0% moves only on bass hits · 100% also follows vocals, synths and hats</small>
    <label class="field-label">Threshold — <b class="v-thr"></b></label>
    <input type="range" min="0" max="100" step="1" class="r-thr" aria-label="Trap threshold">
    <small class="lk-trap-hint">Higher = only louder sounds move the ring</small>
    </div>
    <div class="lk-trap-place">
      <button type="button" class="viz-option-btn b-place">Place on screen</button>
      <button type="button" class="viz-option-btn b-reset">Back to default</button>
      <small class="v-where"></small>
    </div>`;
  const $ = (s) => box.querySelector(s);
  box.addEventListener("click", (e) => e.stopPropagation());
  box.addEventListener("pointerdown", (e) => e.stopPropagation());

  function render() {
    const t = T() && T().get();
    if (!t) return;
    box.dataset.ring = cur;
    $(".lk-trap-only").hidden = cur !== "trap";
    renderPic(t);
    const mix = Math.round((t.mix || 0) * 100), thr = Math.round(t.thr || 0);
    if (document.activeElement !== $(".r-mix")) $(".r-mix").value = String(mix);
    if (document.activeElement !== $(".r-thr")) $(".r-thr").value = String(thr);
    $(".v-mix").textContent = mix + "%";
    $(".v-thr").textContent = String(thr);
    $(".b-reset").hidden = !t.free;
    $(".v-where").textContent = t.free ? `Placed · ${Math.round(t.x)}% across · ${Math.round(t.y)}% down · ${Math.round(t.s)}% size` : "Centred on screen";
  }
  $(".r-mix").addEventListener("input", (e) => { T().set({ mix: Number(e.target.value) / 100 }); render(); });
  $(".r-thr").addEventListener("input", (e) => { T().set({ thr: Number(e.target.value) }); render(); });
  $(".b-place").onclick = () => openEditor();
  $(".b-reset").onclick = () => { T().reset(); render(); sync(); };

  /* ---- show the block inside the chosen ring preset's settings (viz-cava.js) ---- */
  let queued = false;
  function sync() {
    queued = false;
    const st = window.lockinViz && window.lockinViz.get().style;
    const slot = document.querySelector(".lk-viz2-ui .lk-viz2-ringslot");
    if (!slot || !RING_PRESETS[st] || !window.__lkRing(st)) { if (box.isConnected && !(slot && slot.contains(box))) box.remove(); return; }
    if (st !== cur) cur = st;
    if (box.parentNode !== slot) slot.appendChild(box);
    render();
  }
  LK.dom.onChange(() => { if (!queued) { queued = true; requestAnimationFrame(sync); } });

  /* ---- placement editor ---- */
  let ed = null;
  function openEditor() {
    if (ed) return;
    const start = T().get();
    // Start from where it is now (first time: the centre of the window).
    let st = { x: start.x, y: start.y, s: start.s };
    T().set({ free: true, x: st.x, y: st.y, s: st.s });
    const root = document.documentElement;
    root.classList.add("lk-trap-editing");
    const el = document.createElement("div");
    el.className = "lk-trap-edit";
    el.innerHTML = `
      <div class="lk-te-guide gx"></div><div class="lk-te-guide gy"></div>
      <div class="lk-te-box"><i data-h="nw"></i><i data-h="ne"></i><i data-h="sw"></i><i data-h="se"></i></div>
      <div class="lk-te-bar">
        <span class="lk-te-read"></span>
        <button type="button" data-a="center">Centre</button>
        <button type="button" data-a="cancel">Cancel</button>
        <button type="button" data-a="done" class="primary">Done</button>
      </div>
      <div class="lk-te-help">Drag to move · drag a corner to resize (Alt: from the centre) · scroll to resize · arrows nudge · Enter done · Esc cancel</div>`;
    document.body.appendChild(el);
    const bx = el.querySelector(".lk-te-box");
    const side = () => Math.min(innerWidth, innerHeight);
    function apply(save) {
      st.x = Math.max(0, Math.min(100, st.x));
      st.y = Math.max(0, Math.min(100, st.y));
      st.s = Math.max(8, Math.min(140, st.s));
      const px = (st.s / 100) * side(), cx = (st.x / 100) * innerWidth, cy = (st.y / 100) * innerHeight;
      bx.style.cssText = `width:${px}px;height:${px}px;left:${cx - px / 2}px;top:${cy - px / 2}px`;
      el.querySelector(".lk-te-read").textContent = `${st.x.toFixed(1)}% across · ${st.y.toFixed(1)}% down · ${st.s.toFixed(1)}% size`;
      el.querySelector(".gx").classList.toggle("on", Math.abs(st.x - 50) < 0.05);
      el.querySelector(".gy").classList.toggle("on", Math.abs(st.y - 50) < 0.05);
      if (save !== false) T().set({ x: st.x, y: st.y, s: st.s });
      T().drawIdle();
    }
    // Keep the ring visible when no music plays (live frames take over when it does).
    const idle = setInterval(() => T().drawIdle(), 250);
    const onResize = () => apply(false);
    addEventListener("resize", onResize);

    let drag = null;
    el.addEventListener("pointerdown", (e) => {
      if (e.target.closest(".lk-te-bar")) return;
      e.preventDefault();
      const h = e.target.dataset && e.target.dataset.h;
      const inBox = e.target.closest(".lk-te-box");
      if (!h && !inBox) { // click outside the box: jump the centre there
        st.x = (e.clientX / innerWidth) * 100; st.y = (e.clientY / innerHeight) * 100; apply();
      }
      drag = { h, x0: e.clientX, y0: e.clientY, s0: { ...st } };
      el.setPointerCapture(e.pointerId);
    });
    el.addEventListener("pointermove", (e) => {
      if (!drag) return;
      const dx = e.clientX - drag.x0, dy = e.clientY - drag.y0, s0 = drag.s0;
      if (!drag.h) { // move, snapping to the window centre lines
        st.x = s0.x + (dx / innerWidth) * 100; st.y = s0.y + (dy / innerHeight) * 100;
        if (Math.abs(st.x - 50) < 0.8) st.x = 50;
        if (Math.abs(st.y - 50) < 0.8) st.y = 50;
      } else {
        // corner drag: square box, the opposite corner stays put (Alt: from the centre)
        const sx = drag.h.includes("e") ? 1 : -1, sy = drag.h.includes("s") ? 1 : -1;
        const d = (Math.abs(dx) > Math.abs(dy) ? dx * sx : dy * sy); // px the corner moved outward
        const px0 = (s0.s / 100) * side();
        if (e.altKey) {
          st.s = ((px0 + 2 * d) / side()) * 100; st.x = s0.x; st.y = s0.y;
        } else {
          const px = Math.max((8 / 100) * side(), px0 + d), grow = px - px0;
          st.s = (px / side()) * 100;
          st.x = s0.x + ((sx * grow) / 2 / innerWidth) * 100;
          st.y = s0.y + ((sy * grow) / 2 / innerHeight) * 100;
        }
      }
      apply();
    });
    const end = () => { drag = null; };
    el.addEventListener("pointerup", end);
    el.addEventListener("pointercancel", end);
    el.addEventListener("wheel", (e) => { e.preventDefault(); st.s *= Math.exp(-e.deltaY * 0.0015); apply(); }, { passive: false });
    function onKey(e) {
      const k = e.key;
      const step = e.shiftKey ? 2 : 0.25;
      if (k === "Escape") close(false);
      else if (k === "Enter") close(true);
      else if (k === "ArrowLeft") { st.x -= step; apply(); }
      else if (k === "ArrowRight") { st.x += step; apply(); }
      else if (k === "ArrowUp") { st.y -= step; apply(); }
      else if (k === "ArrowDown") { st.y += step; apply(); }
      else if (k === "+" || k === "=") { st.s += 1; apply(); }
      else if (k === "-") { st.s -= 1; apply(); }
      else return;
      e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation();
    }
    addEventListener("keydown", onKey, true);
    el.querySelector(".lk-te-bar").addEventListener("click", (e) => {
      const a = e.target.dataset.a;
      if (a === "center") { st.x = 50; st.y = 50; apply(); }
      else if (a === "cancel") close(false);
      else if (a === "done") close(true);
    });
    function close(keep) {
      clearInterval(idle);
      removeEventListener("resize", onResize);
      removeEventListener("keydown", onKey, true);
      el.remove();
      root.classList.remove("lk-trap-editing");
      if (!keep) T().set({ free: start.free, x: start.x, y: start.y, s: start.s });
      ed = null;
      render(); sync();
    }
    ed = { close };
    apply();
  }
  /* ---- centre picture: drop / choose → cropper → assets/ring-<preset>.png ---- */
  const thumbUrl = (t) => (t.img && LK.assetUrl ? LK.assetUrl(t.img) : "");
  function renderPic(t) {
    const url = thumbUrl(t);
    $(".lk-ring-thumb").style.backgroundImage = url ? `url("${url}")` : "";
    $(".lk-ring-drop").classList.toggle("has-pic", !!url);
    $(".lk-ring-copy small").textContent = url ? "Drop or click to use another picture" : "Drop a picture here or click to choose";
    $(".b-recrop").hidden = !t.lastSrc;
    $(".b-clearpic").hidden = !url;
  }
  async function choosePic() {
    const src = await LK.pickImage("Choose a centre picture");
    if (src) openCropper(src);
  }
  $(".lk-ring-drop").addEventListener("click", choosePic);
  $(".lk-ring-drop").addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); choosePic(); } });
  $(".b-recrop").onclick = () => { const t = T().get(); if (t.lastSrc) openCropper(t.lastSrc, t.crop); };
  $(".b-clearpic").onclick = async () => { const t = T().get(); const old = t.img; T().set({ img: "", lastSrc: "", crop: null }); if (old) LK.removeAsset(old); render(); };
  // a picture dropped on the zone (Tauri gives real file paths)
  const PIC = /\.(png|jpe?g|webp|gif|bmp)$/i;
  if (LK.onFileDrop) LK.onFileDrop((paths, pos) => {
    const zone = $(".lk-ring-drop");
    if (!box.isConnected || !pos) return false;
    const r = zone.getBoundingClientRect();
    if (pos.x < r.left || pos.x > r.right || pos.y < r.top || pos.y > r.bottom) return false;
    const f = paths.find((p) => PIC.test(p));
    if (!f) return false;
    openCropper(f);
    return true;
  });

  let crop = null;
  async function openCropper(src, prev) {
    if (crop) return;
    let url;
    try { url = await LK.readImage(src); } catch (e) { toast(String(e && e.message || e)); return; }
    const im = new Image();
    im.src = url;
    try { await im.decode(); } catch (e) { toast("That picture could not be opened"); return; }
    const W = im.naturalWidth, H = im.naturalHeight;
    const el = document.createElement("div");
    el.className = "lk-crop";
    el.innerHTML = `
      <div class="lk-crop-card" role="dialog" aria-label="Crop the centre picture">
        <div class="lk-crop-head"><strong>Centre picture</strong><small>Drag to move · scroll or slide to zoom</small></div>
        <div class="lk-crop-stage"><canvas></canvas><div class="lk-crop-ring"></div></div>
        <label class="lk-crop-zoom"><span>Zoom</span><input type="range" min="0" max="100" step="0.1"></label>
        <div class="lk-crop-foot">
          <button type="button" data-a="fit">Fit</button>
          <span></span>
          <button type="button" data-a="cancel">Cancel</button>
          <button type="button" data-a="ok" class="primary">Use picture</button>
        </div>
      </div>`;
    document.body.appendChild(el);
    const stage = el.querySelector(".lk-crop-stage"), cv = el.querySelector("canvas"), ctx = cv.getContext("2d");
    const range = el.querySelector("input");
    const S = 320, R = S * 0.42; // stage size, circle radius (CSS px)
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    cv.width = cv.height = Math.round(S * dpr);
    // view: zoom z = picture px → stage px; (px, py) = picture point at the circle's centre
    const zMin = (2 * R) / Math.min(W, H), zMax = zMin * 8;
    let v = prev && prev.z ? { z: prev.z, px: prev.px, py: prev.py } : { z: zMin, px: W / 2, py: H / 2 };
    const zToR = (z) => (Math.log(z / zMin) / Math.log(zMax / zMin)) * 100;
    function clampV() {
      v.z = Math.max(zMin, Math.min(zMax, v.z));
      const half = R / v.z; // circle stays covered by the picture
      v.px = Math.max(half, Math.min(W - half, v.px));
      v.py = Math.max(half, Math.min(H - half, v.py));
    }
    function draw() {
      clampV();
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, S, S);
      ctx.drawImage(im, S / 2 - v.px * v.z, S / 2 - v.py * v.z, W * v.z, H * v.z);
      // dim outside the circle
      ctx.fillStyle = "rgba(0,0,0,0.62)";
      ctx.beginPath(); ctx.rect(0, 0, S, S); ctx.arc(S / 2, S / 2, R, 0, Math.PI * 2, true); ctx.fill();
      if (document.activeElement !== range) range.value = String(zToR(v.z));
    }
    range.addEventListener("input", () => { v.z = zMin * Math.pow(zMax / zMin, Number(range.value) / 100); draw(); });
    let drag = null;
    stage.addEventListener("pointerdown", (e) => { e.preventDefault(); drag = { x: e.clientX, y: e.clientY, px: v.px, py: v.py }; stage.setPointerCapture(e.pointerId); });
    stage.addEventListener("pointermove", (e) => { if (!drag) return; v.px = drag.px - (e.clientX - drag.x) / v.z; v.py = drag.py - (e.clientY - drag.y) / v.z; draw(); });
    const up = () => { drag = null; };
    stage.addEventListener("pointerup", up); stage.addEventListener("pointercancel", up);
    stage.addEventListener("wheel", (e) => {
      e.preventDefault();
      // zoom about the pointer
      const r = stage.getBoundingClientRect(), mx = e.clientX - r.left - S / 2, my = e.clientY - r.top - S / 2;
      const ix = v.px + mx / v.z, iy = v.py + my / v.z;
      v.z *= Math.exp(-e.deltaY * 0.002);
      clampV();
      v.px = ix - mx / v.z; v.py = iy - my / v.z;
      draw();
    }, { passive: false });
    async function save() {
      const OUT = 512, oc = document.createElement("canvas");
      oc.width = oc.height = OUT;
      const o = oc.getContext("2d"), k = OUT / (2 * R);
      o.beginPath(); o.arc(OUT / 2, OUT / 2, OUT / 2, 0, Math.PI * 2); o.clip();
      o.drawImage(im, OUT / 2 - v.px * v.z * k, OUT / 2 - v.py * v.z * k, W * v.z * k, H * v.z * k);
      const rel = `assets/ring-${cur}.png`;
      try {
        await LK.saveDataUrl(rel, oc.toDataURL("image/png"));
        T().set({ img: rel, lastSrc: src, crop: { z: v.z, px: v.px, py: v.py } });
      } catch (e) { toast("Could not save the picture: " + (e && e.message || e)); }
    }
    function close() { removeEventListener("keydown", onKey, true); el.remove(); crop = null; render(); }
    function onKey(e) {
      if (e.key === "Escape") close();
      else if (e.key === "Enter") save().then(close);
      else return;
      e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation();
    }
    addEventListener("keydown", onKey, true);
    el.addEventListener("pointerdown", (e) => { if (e.target === el) close(); });
    el.querySelector(".lk-crop-foot").addEventListener("click", (e) => {
      const a = e.target.dataset.a;
      if (a === "fit") { v = { z: zMin, px: W / 2, py: H / 2 }; draw(); }
      else if (a === "cancel") close();
      else if (a === "ok") save().then(close);
    });
    crop = { close };
    draw();
  }
  function toast(msg) { const s = $(".lk-ring-copy small"); s.textContent = msg; setTimeout(() => render(), 3200); }

  window.lockinTrap = window.lockinRing = { render, sync, place: openEditor, close: (keep) => ed && ed.close(keep), crop: openCropper, current: () => cur };
})();
