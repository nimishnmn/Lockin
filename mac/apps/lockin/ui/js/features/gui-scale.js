/* GUI scale: how big the whole interface is drawn.
 *
 * zoom = (Fit to window ? auto : 1) × your scale
 *   auto  grows with the window: 1.0 at 1440 × 900 (logical points), about
 *         1.14 maximised on a 1920 × 1080 screen, up to 1.4 on large screens,
 *         down to 0.85 on small windows. Width and height both count, so a
 *         tall narrow window doesn't blow up.
 *   scale your own multiplier, 70–150 % (Settings › Appearance › GUI scale,
 *         or ⌘ + / ⌘ − / ⌘ 0).
 * The zoom is the webview's native page zoom (Rust lk_set_zoom): everything
 * reflows and stays sharp, CSS px just get bigger. Because the zoom changes
 * innerWidth, the window's real size is innerWidth × current zoom.
 * Stored per device in localStorage "lockin-gui-scale".
 */
(() => {
  const KEY = "lockin-gui-scale";
  const T = window.__TAURI__;
  const S = Object.assign({ auto: true, scale: 1 }, (() => { try { return JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch (e) { return {}; } })());
  let zoom = 1; // what is applied now
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));

  function autoFactor() {
    const w = innerWidth * zoom, h = innerHeight * zoom; // the window in points
    return clamp(Math.pow(Math.min(w / 1440, h / 900), 0.7), 0.85, 1.4);
  }
  const target = () => Math.round((S.auto ? autoFactor() : 1) * S.scale * 50) / 50; // 2 % steps: no jitter

  function apply() {
    const z = target();
    if (Math.abs(z - zoom) < 0.005) return render();
    zoom = z;
    document.documentElement.style.setProperty("--lk-gui-zoom", String(z));
    if (T && T.core) T.core.invoke("lk_set_zoom", { zoom: z }).catch(() => {});
    render();
  }
  function set(u) {
    Object.assign(S, u || {});
    S.scale = clamp(Math.round((Number(S.scale) || 1) * 100) / 100, 0.7, 1.5);
    try { localStorage.setItem(KEY, JSON.stringify(S)); } catch (e) {}
    apply();
  }

  let t = 0;
  addEventListener("resize", () => { clearTimeout(t); t = setTimeout(apply, 150); });
  // ⌘ + / ⌘ − / ⌘ 0: your scale in 5 % steps
  addEventListener("keydown", (e) => {
    if (!e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === "=" || e.key === "+") set({ scale: S.scale + 0.05 });
    else if (e.key === "-") set({ scale: S.scale - 0.05 });
    else if (e.key === "0") set({ scale: 1 });
    else return;
    e.preventDefault();
  }, true);

  /* ---- Settings › Appearance block ---- */
  const box = document.createElement("div");
  box.className = "lk-ws lk-gui";
  box.innerHTML = `
    <div class="switch-row">
      <div class="lk-ws-title"><span>Fit to window size</span><small>Bigger window, bigger interface</small></div>
      <button type="button" class="toggle lk-gui-auto" aria-label="Fit GUI scale to window size"><i></i></button>
    </div>
    <label class="lk-ws-vol"><span>GUI scale</span><input type="range" min="70" max="150" step="5" class="lk-gui-range" aria-label="GUI scale"><output></output></label>
    <small class="lk-gui-now"></small>`;
  const $ = (s) => box.querySelector(s);
  box.addEventListener("click", (e) => e.stopPropagation());
  box.addEventListener("pointerdown", (e) => e.stopPropagation());
  $(".lk-gui-auto").onclick = () => set({ auto: !S.auto });
  // apply when the slider is let go (live zoom while dragging would move the slider under the pointer)
  $(".lk-gui-range").addEventListener("input", (e) => { box.querySelector("output").textContent = e.target.value + "%"; });
  $(".lk-gui-range").addEventListener("change", (e) => set({ scale: Number(e.target.value) / 100 }));
  function render() {
    $(".lk-gui-auto").classList.toggle("on", S.auto);
    if (document.activeElement !== $(".lk-gui-range")) $(".lk-gui-range").value = String(Math.round(S.scale * 100));
    box.querySelector("output").textContent = Math.round(S.scale * 100) + "%";
    $(".lk-gui-now").textContent = `Now ${Math.round(zoom * 100)}%` + (S.auto ? ` (window fit ${Math.round(autoFactor() * 100)}% × ${Math.round(S.scale * 100)}%)` : "") + " · ⌘ + / ⌘ − / ⌘ 0";
  }
  let queued = false;
  function mount() {
    queued = false;
    const zone = [...document.querySelectorAll(".wallpaper-dropzone")].find((z) => z.offsetParent !== null);
    const sec = zone && zone.closest(".settings-section, section");
    if (!sec) return;
    if (box.parentNode !== sec) { sec.appendChild(box); render(); }
  }
  if (window.LK && LK.dom) LK.dom.onChange(() => { if (!queued) { queued = true; requestAnimationFrame(mount); } });

  window.lockinGuiScale = { get: () => Object.assign({ zoom }, S), set };
  apply();
})();
