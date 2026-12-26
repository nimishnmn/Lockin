/* Interface style: Solid (Studio) or Glass.
 *
 * Settings › Appearance gets an "Interface style" block:
 *   Solid | Glass                       the panel look
 *   Tint:  Smoke | Frost | Accent       (only shown for Glass)
 *   Edge light                          accent rim on the panels (Glass only)
 * The look itself is css/theme-glass.css, switched by classes on <html>:
 *   lk-glass, lk-glass-<tint>, lk-glass-edge.
 * Transparency and blur reuse Settings › Wallpaper › Widget transparency / Widget blur.
 * Stored per device in localStorage "lockin-glass". Classes are set before the
 * first paint (this script runs before the React bundle), so there is no flash.
 * Devtools: lockinGlass.set({ on: true, tint: "frost", edge: false }).
 */
(() => {
  const KEY = "lockin-glass";
  const TINTS = [
    { id: "smoke", label: "Smoke", hint: "Dark glass" },
    { id: "frost", label: "Frost", hint: "Light glass, dark text" },
    { id: "accent", label: "Accent", hint: "Tinted by the theme colour" },
  ];
  const S = Object.assign({ on: false, tint: "smoke", edge: false, lens: false, rail: 100 }, (() => { try { return JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch (e) { return {}; } })());
  const root = document.documentElement;

  function apply() {
    if (!TINTS.some((t) => t.id === S.tint)) S.tint = "smoke";
    root.classList.toggle("lk-glass", !!S.on);
    for (const t of TINTS) root.classList.toggle("lk-glass-" + t.id, !!S.on && S.tint === t.id);
    root.classList.toggle("lk-glass-edge", !!S.on && !!S.edge);
    root.classList.toggle("lk-glass-lens", !!S.on && !!S.lens);
    // Top bar size: the bar and everything in it scale together (zoom), so all
    // offsets and the centre line scale with it. 100 % = the 64 px bar.
    const z = Math.max(80, Math.min(120, Number(S.rail) || 100)) / 100;
    root.style.setProperty("--lk-rail-z", String(z));
    root.style.setProperty("--st-rail-h", Math.round(64 * z) + "px");
    render();
  }
  function set(u) {
    Object.assign(S, u || {});
    try { localStorage.setItem(KEY, JSON.stringify(S)); } catch (e) {}
    apply();
  }

  /* ---- Settings › Appearance block ---- */
  const box = document.createElement("div");
  box.className = "lk-ws lk-glass-set";
  box.innerHTML = `
    <div class="lk-ws-title"><span>Interface style</span><small>Solid panels, or see-through frosted glass over your wallpaper</small></div>
    <div class="segmented-control lk-glass-style" role="tablist" aria-label="Interface style">
      <button type="button" data-on="0">Solid</button><button type="button" data-on="1">Glass</button>
    </div>
    <div class="lk-glass-rail">
      <div class="lk-ws-title"><span>Top bar size</span><b class="lk-glass-railv"></b></div>
      <input type="range" class="lk-glass-railin" min="80" max="120" step="5" aria-label="Top bar size">
    </div>
    <div class="lk-glass-more">
      <div class="segmented-control lk-glass-tint" role="tablist" aria-label="Glass tint">
        ${TINTS.map((t) => `<button type="button" data-tint="${t.id}" title="${t.hint}">${t.label}</button>`).join("")}
      </div>
      <div class="switch-row">
        <div class="lk-ws-title"><span>Edge light</span><small>A soft rim in your theme colour</small></div>
        <button type="button" class="toggle lk-glass-edgebtn" aria-label="Edge light"><i></i></button>
      </div>
      <div class="switch-row">
        <div class="lk-ws-title"><span>Lens edge</span><small>Chromatic fringe and refracted rim on the glass edges</small></div>
        <button type="button" class="toggle lk-glass-lensbtn" aria-label="Lens edge"><i></i></button>
      </div>
      <small class="lk-glass-note">Transparency and blur follow Widget transparency and Widget blur under the wallpaper.</small>
    </div>`;
  const $ = (s) => box.querySelector(s);
  box.addEventListener("click", (e) => e.stopPropagation());
  box.addEventListener("pointerdown", (e) => e.stopPropagation());
  box.querySelectorAll(".lk-glass-style button").forEach((b) => (b.onclick = () => set({ on: b.dataset.on === "1" })));
  box.querySelectorAll(".lk-glass-tint button").forEach((b) => (b.onclick = () => set({ tint: b.dataset.tint })));
  $(".lk-glass-edgebtn").onclick = () => set({ edge: !S.edge });
  $(".lk-glass-lensbtn").onclick = () => set({ lens: !S.lens });
  $(".lk-glass-railin").addEventListener("input", (e) => set({ rail: Number(e.target.value) }));

  function render() {
    box.querySelectorAll(".lk-glass-style button").forEach((b) => b.classList.toggle("active", (b.dataset.on === "1") === !!S.on));
    box.querySelectorAll(".lk-glass-tint button").forEach((b) => b.classList.toggle("active", b.dataset.tint === S.tint));
    $(".lk-glass-edgebtn").classList.toggle("on", !!S.edge);
    $(".lk-glass-lensbtn").classList.toggle("on", !!S.lens);
    $(".lk-glass-more").hidden = !S.on; // no dead controls while Solid
    const ri = $(".lk-glass-railin");
    if (document.activeElement !== ri) ri.value = String(S.rail || 100);
    $(".lk-glass-railv").textContent = (S.rail || 100) + "%";
  }

  let queued = false;
  function mount() {
    queued = false;
    const sec = [...document.querySelectorAll(".appearance-section")].find((s) => s.offsetParent !== null || s.closest(".lk-set-open"));
    if (!sec) return;
    const themes = sec.querySelector(".theme-options");
    if (box.parentNode !== sec) {
      if (themes && themes.nextSibling) sec.insertBefore(box, themes.nextSibling); else sec.appendChild(box);
      render();
    }
  }
  if (window.LK && LK.dom) LK.dom.onChange(() => { if (!queued) { queued = true; requestAnimationFrame(mount); } });

  window.lockinGlass = { get: () => Object.assign({}, S), set };
  apply();
})();

/* Theme colours at the root (2026-12-10). The bundle sets --accent / --secondary-accent
   only as inline style on .app-shell, so every variable declared higher up (html:
   glass tints, menus and pop-ups portalled to <body>) fell back to the default green.
   Mirror the picked colours onto <html> whenever the shell's style changes. */
(() => {
  const root = document.documentElement;
  const KEYS = ["--accent", "--secondary-accent"];
  let shell = null, mo = null;
  const sync = () => {
    if (!shell) return;
    for (const k of KEYS) {
      const v = shell.style.getPropertyValue(k).trim();
      if (v && root.style.getPropertyValue(k).trim() !== v) root.style.setProperty(k, v);
    }
  };
  const attach = () => {
    const s = document.querySelector(".app-shell");
    if (!s || s === shell) return;
    shell = s;
    if (mo) mo.disconnect();
    mo = new MutationObserver(sync);
    mo.observe(s, { attributes: true, attributeFilter: ["style"] });
    sync();
  };
  if (window.LK && LK.dom) LK.dom.onChange(attach);
  else document.addEventListener("DOMContentLoaded", () => setInterval(attach, 1000));
  attach();
})();
