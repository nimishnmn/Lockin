/* lockin' dynamic layout, proximity and power modes.
 *
 * HOW THE LAYOUT SYSTEM WORKS (keep to this when changing pages or panels)
 *   - Each editable page is listed in PAGES (below) with the element that holds
 *     its panels. That element becomes a 12-column grid of square blocks
 *     ([data-lk-grid]); each direct child is a panel ([data-lk-cell]) placed by
 *     --lk-gx/gy/gw/gh. Children matching `fixed` stay full-width bars on top.
 *   - Saved layouts: localStorage "lockin-layout" = { <page>: { cols, items:
 *     { "<panel classes>#<n>": {x, y, w, h} } } }. A panel the saved layout
 *     doesn't know is added at the bottom; a missing one is ignored.
 *   - css/dynamic-panels.css must win over the page's own CSS: its selectors
 *     repeat attributes for specificity. Page CSS must not use more than two
 *     classes on grid / gap / align-items / grid-column / grid-row.
 *   - New page: give its panel container a stable class, add it to PAGES, and
 *     check edit mode there (move, resize, Reset, Done, reload).
 *
 * 1. Grid edit mode. Hold a page's button in the top menu for 1 second: that
 *    page goes into edit mode. The page turns into a grid of square blocks;
 *    drag a panel to move it and drag its right / bottom edge or corner to
 *    resize it. Everything snaps to whole blocks (e.g. 4 × 3) and other
 *    panels move out of the way. Done (or Esc) saves the layout per page in
 *    localStorage "lockin-layout"; Reset returns the page to its built-in
 *    layout. Panels then size their content with container queries
 *    (css/dynamic-panels.css): small cards drop their labels and put the value
 *    beside the icon, large ones grow their type.
 * 2. Proximity: task rows and calendar days near the pointer grow a little,
 *    like the macOS Dock.
 * 3. Power modes in the top bar: Full (everything), Balanced (no blur on text
 *    or scrolling) and Saver (no glass, still wallpaper, no text motion or
 *    proximity, visualiser at 15 fps). Stored in localStorage "lockin-power".
 *
 * Nothing here runs per frame while the app is idle: listeners do work only
 * while you drag, hold or move the pointer over a list.
 */
(function () {
  "use strict";
  const root = document.documentElement;
  const GAP = 12;
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  const spring = () => getComputedStyle(root).getPropertyValue("--lk-spring-glide").trim() || "cubic-bezier(.2,.9,.25,1)";
  const reduced = () => window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  // ───────────────────────── power modes ─────────────────────────
  const POWER = [
    { id: "full", label: "Full", hint: "Every animation, glass and effect" },
    { id: "balanced", label: "Balanced", hint: "Glass stays; no blur on text or scrolling" },
    { id: "saver", label: "Saver", hint: "Solid panels, still wallpaper, minimal motion" },
  ];
  let power = localStorage.getItem("lockin-power");
  if (!POWER.some((p) => p.id === power)) power = "full";
  function setPower(id) {
    power = id;
    localStorage.setItem("lockin-power", id);
    if (id !== "saver") localStorage.setItem("lockin-power-prev", id);
    window.__lkPower = id;
    for (const p of POWER) root.classList.toggle("lk-power-" + p.id, p.id === id);
    window.__lkVizMs = id === "saver" ? 66.7 : 33.333333333333336;
    paintPowerBtn();
    syncWallpaperPower();
    window.dispatchEvent(new CustomEvent("lockin-power", { detail: id }));
  }
  function syncWallpaperPower() {
    for (const v of document.querySelectorAll("video.app-wallpaper-video")) {
      const wrap = v.nextElementSibling && v.nextElementSibling.classList.contains("app-wallpaper-canvaswrap") ? v.nextElementSibling : null;
      let still = wrap && wrap.querySelector(".app-wallpaper-still");
      const img = wrap && wrap.querySelector(".app-wallpaper-imgvideo");
      if (power === "saver") {
        if (!v.paused) v.pause();
        // the <img> fallback decodes the whole video in software: stop it completely
        if (img && img.getAttribute("src")) { img.dataset.lkSrc = img.getAttribute("src"); img.removeAttribute("src"); }
        if (wrap && !still && !(v.readyState >= 2 && v.videoWidth)) {
          v.addEventListener("loadeddata", syncWallpaperPower, { once: true });
          if (v.preload === "none") v.preload = "auto";
        }
        // the still is the video's FIRST frame: seek to 0, capture once it is there
        if (wrap && !still && v.readyState >= 2 && v.videoWidth && v.currentTime > 0.05) {
          v.addEventListener("seeked", syncWallpaperPower, { once: true });
          try { v.currentTime = 0; } catch (e) {}
          return;
        }
        if (wrap && !still && v.readyState >= 2 && v.videoWidth) {
          still = document.createElement("canvas");
          still.className = "app-wallpaper-still";
          still.width = v.videoWidth; still.height = v.videoHeight;
          try { still.getContext("2d").drawImage(v, 0, 0); wrap.appendChild(still); } catch (e) { still = null; }
        }
      } else {
        if (still) still.remove();
        if (img && !img.getAttribute("src") && img.dataset.lkSrc) img.src = img.dataset.lkSrc;
        if (v.paused && document.visibilityState !== "hidden") {
          if (v._lkStart) v._lkStart(); else { const p = v.play(); if (p && p.catch) p.catch(() => {}); }
        }
      }
    }
  }
  window.lockinPower = setPower;
  window.__lkWallSync = syncWallpaperPower;
  // Battery button: one click turns Battery Saver on, the next click turns it off
  // (back to the mode used before). Right-click still offers Full / Balanced / Saver.
  function toggleSaver() {
    const prev = localStorage.getItem("lockin-power-prev");
    setPower(power === "saver" ? (prev === "balanced" ? "balanced" : "full") : "saver");
  }
  window.lockinBatterySaver = (on) => setPower(on ? "saver" : (localStorage.getItem("lockin-power-prev") || "full"));
  const ICON = {
    full: '<path d="M9.94 14.06 4 20M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9z"/>',
    balanced: '<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>',
    saver: '<path d="M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10Z"/><path d="M2 21c0-3 1.85-5.36 5.08-6C9.5 14.52 12 13 13 12"/>',
  };
  const BATTERY = (on) => `<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="7" width="17" height="10" rx="2.5"/><path d="M22 11v2"/>${on
    ? '<path class="lk-bat-bolt" d="m11.6 9.2-2.2 3h3.2l-2.2 3" stroke-width="1.8"/>'
    : '<rect class="lk-bat-fill" x="5" y="10" width="11" height="4" rx="1" fill="currentColor" stroke="none"/>'}</svg>`;
  const svg = (id, size) => `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICON[id]}</svg>`;
  let powerBtn = null, powerMenu = null;
  function placePowerBtn() {
    const gs = document.querySelector(".goal-switcher");
    if (!powerBtn || !gs) return;
    powerBtn.style.left = (gs.offsetLeft + gs.offsetWidth + 8) + "px";
  }
  function closePowerMenu() {
    if (!powerMenu) return;
    const m = powerMenu; powerMenu = null;
    m.classList.add("out");
    setTimeout(() => m.remove(), 160);
    document.removeEventListener("pointerdown", outsidePower, true);
    document.removeEventListener("keydown", escPower, true);
  }
  const outsidePower = (e) => { if (powerMenu && !powerMenu.contains(e.target) && !powerBtn.contains(e.target)) closePowerMenu(); };
  const escPower = (e) => { if (e.key === "Escape") { e.stopPropagation(); closePowerMenu(); } };
  function openPowerMenu() {
    if (powerMenu) return closePowerMenu();
    const r = powerBtn.getBoundingClientRect();
    const m = document.createElement("div");
    m.className = "context-menu project-context-menu lk-power-menu";
    m.style.left = Math.round(r.left) + "px";
    m.style.top = Math.round(r.bottom + 8) + "px";
    m.innerHTML = `<div class="lk-power-title">Power mode</div>` + POWER.map((p) =>
      `<button type="button" data-power="${p.id}" class="${p.id === power ? "active" : ""}">${svg(p.id, 15)}<span><b>${p.label}</b><small>${p.hint}</small></span></button>`).join("");
    m.addEventListener("click", (e) => {
      const b = e.target.closest("button[data-power]");
      if (!b) return;
      setPower(b.dataset.power);
      closePowerMenu();
    });
    (document.querySelector(".app-shell") || document.body).appendChild(m);
    powerMenu = m;
    document.addEventListener("pointerdown", outsidePower, true);
    document.addEventListener("keydown", escPower, true);
  }
  function mountPowerControl() {
    const gs = document.querySelector(".goal-switcher");
    if (!gs || !gs.parentNode) return;
    if (powerBtn && powerBtn.isConnected) return placePowerBtn();
    powerBtn = document.createElement("button");
    powerBtn.type = "button";
    powerBtn.className = "lk-power lk-battery";
    powerBtn.addEventListener("click", (e) => { e.stopPropagation(); closePowerMenu(); toggleSaver(); });
    powerBtn.addEventListener("contextmenu", (e) => { e.preventDefault(); e.stopPropagation(); openPowerMenu(); });
    gs.after(powerBtn);
    paintPowerBtn();
    new ResizeObserver(placePowerBtn).observe(gs);
    placePowerBtn();
  }
  function paintPowerBtn() {
    if (!powerBtn) return;
    const on = power === "saver";
    powerBtn.dataset.power = power;
    powerBtn.setAttribute("aria-pressed", on ? "true" : "false");
    powerBtn.setAttribute("aria-label", "Battery saver");
    powerBtn.title = on ? "Battery saver: On (click to turn off)" : "Battery saver: Off (click to turn on) · right-click for modes";
    powerBtn.innerHTML = BATTERY(on);
  }
  setPower(power);

  // ───────────────────────── layout store ─────────────────────────
  const LS = "lockin-layout";
  const readAll = () => { try { return JSON.parse(localStorage.getItem(LS) || "{}") || {}; } catch (e) { return {}; } };
  const writeAll = (all) => localStorage.setItem(LS, JSON.stringify(all));
  const vis = (el) => el.offsetWidth > 0 && el.offsetHeight > 0;

  function activePage() {
    const v = document.querySelector(".workspace-view");
    const m = v && v.className.match(/workspace-view-([a-z0-9-]+)/);
    if (!m) return null;
    const wc = v.querySelector(".workspace-container") || v;
    for (const c of wc.children) if (vis(c)) return { key: m[1], page: c };
    return null;
  }
  /* Page registry: which element holds a page's panels. Every page that can
   * be edited should be listed here; the guess below is only a fallback for a
   * page added later. Key = the page's "workspace-view-<key>" class.
   *   layout: the grid that holds the panels (its direct children are the panels)
   *   fixed:  children that stay full-width bars, not movable panels (optional)
   *   merged: children folded into another panel by a feature (hidden, not panels; optional).
   *           A saved place for one is given to the panel directly above it.
   * Adding a page: give its panel container a stable class and add it here.
   * Panels are keyed by class + index, so renaming a panel's class resets
   * that panel's saved place (nothing else).
   */
  const PAGES = {
    pulse: { layout: ".pulse-grid" },
    lockin: { layout: ".lockin-layout", merged: ".lockin-preset-panel" }, // Tools (presets live in the Timer panel: timer-panel.js)
    tasks: { layout: ".task-layout", fixed: ".task-toolbar, .task-segment-row" },
    calendar: { layout: ".calendar-layout" },
    settings: { layout: ".settings-grid" },
  };
  let pageCfg = null;
  function findLayout(page, key) {
    pageCfg = PAGES[key] || null;
    if (pageCfg) {
      const box = page.matches(pageCfg.layout) ? page : page.querySelector(pageCfg.layout);
      if (box && vis(box)) { box.setAttribute("data-lk-layout", ""); box._lkFixed = pageCfg.fixed || ""; box._lkMerged = pageCfg.merged || ""; return box; }
    }
    const marked = page.querySelector("[data-lk-layout]");
    if (marked) return marked;
    let n = page;
    for (let d = 0; d < 8 && n; d++) {
      const kids = [...n.children].filter(vis);
      if (kids.length >= 2) {
        const H = n.getBoundingClientRect().height;
        const g = kids.find((k) => getComputedStyle(k).display === "grid" && [...k.children].filter(vis).length >= 3 && k.getBoundingClientRect().height > H * 0.7);
        const box = g || n;
        box.setAttribute("data-lk-layout", "");
        return box;
      }
      n = kids[0];
    }
    return null;
  }
  const sig = (el) => [...el.classList].filter((c) => !c.startsWith("lk-")).sort().join(".") || el.tagName.toLowerCase();
  const fixedOf = (box) => (box._lkFixed ? [...box.children].filter((el) => el.matches(box._lkFixed)) : []);
  function panelsOf(box) {
    const seen = {};
    const out = [];
    for (const el of box.children) {
      if (box._lkFixed && el.matches(box._lkFixed)) continue; // a full-width bar, not a panel
      if (box._lkMerged && el.matches(box._lkMerged)) continue; // folded into another panel
      const s = sig(el);
      seen[s] = (seen[s] || 0) + 1;
      out.push({ el, key: s + "#" + (seen[s] - 1) });
    }
    return out;
  }
  function cellSize(box, cols) {
    const w = box.clientWidth - (parseFloat(getComputedStyle(box).paddingLeft) || 0) - (parseFloat(getComputedStyle(box).paddingRight) || 0);
    return Math.max(24, (w - (cols - 1) * GAP) / cols);
  }

  // place a layout on the page
  const roByBox = new WeakMap();
  // a saved layout from before a panel was merged: give its blocks to the panel right above it
  function foldMerged(box, lay) {
    if (!box._lkMerged || !lay || !lay.items) return false;
    let changed = false;
    for (const el of box.children) {
      if (!el.matches(box._lkMerged)) continue;
      const key = sig(el) + "#0", m = lay.items[key];
      if (!m) continue;
      const above = Object.values(lay.items).find((it) => it !== m && it.x === m.x && it.w === m.w && it.y + it.h === m.y);
      if (above) above.h += m.h;
      delete lay.items[key];
      changed = true;
    }
    return changed;
  }
  // One-time fix (2026-12-10): stat cards were 2 blocks tall (~215 px for one
  // number). Make them 1 block and pull the panels below up into the space.
  function compactMetrics(lay) {
    if (localStorage.getItem("lockin-layout-metric2") === "1") return false;
    let changed = false;
    for (const [k, it] of Object.entries(lay.items)) if (/(^|\.)metric-card#/.test(k) && it.h > 1) { it.h = 1; changed = true; }
    if (changed) {
      const keys = Object.keys(lay.items).sort((a, b) => lay.items[a].y - lay.items[b].y || lay.items[a].x - lay.items[b].x);
      const placed = [];
      for (const k of keys) {
        const it = lay.items[k];
        while (it.y > 0 && !placed.some((p) => hit(p, { ...it, y: it.y - 1 }))) it.y--;
        placed.push(it);
      }
    }
    localStorage.setItem("lockin-layout-metric2", "1");
    return changed;
  }
  function applyLayout(box, lay, editing) {
    const ap0 = activePage();
    if (ap0 && ap0.key === "pulse" && compactMetrics(lay)) { const all = readAll(); all.pulse = lay; writeAll(all); }
    if (foldMerged(box, lay)) { const ap = activePage(); if (ap) { const all = readAll(); all[ap.key] = lay; writeAll(all); } }
    box.setAttribute("data-lk-grid", "");
    box.style.setProperty("--lk-cols", String(lay.cols));
    const setRow = () => {
      const cell = cellSize(box, lay.cols);
      box.style.setProperty("--lk-row", cell.toFixed(2) + "px");
      box.style.setProperty("--lk-grid-bg", gridSvg(cell));
    };
    setRow();
    // Fixed bars (toolbars) take their own auto-height rows on top; panels start below them.
    const fixed = fixedOf(box);
    box._lkY0 = fixed.length;
    box.style.gridTemplateRows = fixed.length ? `repeat(${fixed.length}, auto)` : "";
    fixed.forEach((el, i) => { el.style.gridRow = String(i + 1); el.style.gridColumn = "1 / -1"; });
    if (!roByBox.has(box)) {
      const ro = new ResizeObserver(() => setRow());
      ro.observe(box);
      roByBox.set(box, ro);
    }
    for (const { el, key } of panelsOf(box)) {
      const it = lay.items[key];
      if (!it) { el.removeAttribute("data-lk-cell"); continue; }
      placeEl(el, it, box._lkY0 || 0);
    }
    box.toggleAttribute("data-lk-editing", !!editing);
  }
  function placeEl(el, it, y0) {
    el.setAttribute("data-lk-cell", "");
    el.style.setProperty("--lk-gx", String(it.x + 1));
    el.style.setProperty("--lk-gy", String(it.y + 1 + (y0 || 0)));
    el.style.setProperty("--lk-gw", String(it.w));
    el.style.setProperty("--lk-gh", String(it.h));
    el.setAttribute("data-lk-size", it.w + " × " + it.h);
  }
  function clearLayout(box) {
    box.removeAttribute("data-lk-grid");
    box.removeAttribute("data-lk-editing");
    for (const p of ["--lk-cols", "--lk-row", "--lk-grid-bg"]) box.style.removeProperty(p);
    box.style.gridTemplateRows = "";
    for (const el of fixedOf(box)) { el.style.gridRow = ""; el.style.gridColumn = ""; }
    for (const el of box.children) {
      el.removeAttribute("data-lk-cell");
      el.removeAttribute("data-lk-size");
      for (const p of ["--lk-gx", "--lk-gy", "--lk-gw", "--lk-gh"]) el.style.removeProperty(p);
    }
    const ro = roByBox.get(box);
    if (ro) { ro.disconnect(); roByBox.delete(box); }
  }
  function gridSvg(cell) {
    const u = cell + GAP;
    const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='${u.toFixed(2)}' height='${u.toFixed(2)}'><rect x='.5' y='.5' width='${(cell - 1).toFixed(2)}' height='${(cell - 1).toFixed(2)}' rx='7' fill='rgba(255,255,255,0.035)' stroke='rgba(255,255,255,0.09)'/></svg>`;
    return `url("data:image/svg+xml,${encodeURIComponent(svg)}")`;
  }

  // read the page as it is drawn now and turn it into blocks
  function measure(box, cols) {
    const cr = box.getBoundingClientRect();
    const padL = parseFloat(getComputedStyle(box).paddingLeft) || 0, padT = parseFloat(getComputedStyle(box).paddingTop) || 0;
    const cell = cellSize(box, cols), unit = cell + GAP;
    const items = {};
    // rows count from the first panel's top (below any fixed bars)
    const tops = panelsOf(box).filter((p) => vis(p.el)).map((p) => p.el.getBoundingClientRect().top);
    const top0 = tops.length ? Math.min(...tops) : cr.top + padT;
    for (const { el, key } of panelsOf(box)) {
      if (!vis(el)) continue;
      const r = el.getBoundingClientRect();
      const x = clamp(Math.round((r.left - cr.left - padL) / unit), 0, cols - 1);
      const w = clamp(Math.round((r.width + GAP) / unit), 1, cols - x);
      const y = Math.max(0, Math.round((r.top - top0) / unit));
      const h = Math.max(1, Math.round((r.height + GAP) / unit));
      items[key] = { x, y, w, h };
    }
    settle(items, null);
    return { cols, items };
  }
  const hit = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
  // push panels down until nothing overlaps; the fixed one (being dragged) stays put
  function settle(items, fixedKey) {
    const keys = Object.keys(items).sort((a, b) => (a === fixedKey ? -1 : b === fixedKey ? 1 : items[a].y - items[b].y || items[a].x - items[b].x));
    const placed = [];
    for (const k of keys) {
      const it = items[k];
      if (k !== fixedKey) {
        let guard = 0;
        while (placed.some((p) => hit(p, it)) && guard++ < 500) it.y++;
      }
      placed.push(it);
    }
  }
  function rescale(lay, cols) {
    const f = cols / lay.cols;
    for (const it of Object.values(lay.items)) {
      it.x = clamp(Math.round(it.x * f), 0, cols - 1);
      it.w = clamp(Math.round(it.w * f), 1, cols - it.x);
    }
    lay.cols = cols;
    settle(lay.items, null);
  }

  // move panels smoothly to their new blocks (translate only: text never stretches)
  function flip(els, mutate) {
    if (reduced() || power === "saver") return mutate();
    const first = new Map(els.map((e) => [e, e.getBoundingClientRect()]));
    mutate();
    const ease = spring();
    for (const e of els) {
      const a = first.get(e), b = e.getBoundingClientRect();
      const dx = a.left - b.left, dy = a.top - b.top;
      if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) continue;
      e.animate([{ translate: `${dx}px ${dy}px` }, { translate: "0px 0px" }], { duration: 420, easing: ease });
    }
  }

  // ───────────────────────── edit mode ─────────────────────────
  let edit = null; // { key, box, lay, bar }
  const COLS = [8, 12, 16, 24];
  function enterEdit() {
    const ap = activePage();
    if (!ap) return;
    const box = findLayout(ap.page, ap.key);
    if (!box) return;
    if (edit) exitEdit(true);
    const all = readAll();
    let lay = all[ap.key];
    if (!lay || !lay.items) lay = measure(box, 12);
    // add any panel the saved layout doesn't know yet
    const known = new Set(Object.keys(lay.items));
    const fresh = panelsOf(box).filter((p) => vis(p.el) && !known.has(p.key));
    if (fresh.length) {
      const m = measure(box, lay.cols);
      let maxY = Math.max(0, ...Object.values(lay.items).map((i) => i.y + i.h));
      for (const p of fresh) { const it = m.items[p.key] || { x: 0, y: 0, w: lay.cols, h: 2 }; lay.items[p.key] = { ...it, y: maxY }; maxY += it.h; }
    }
    applyLayout(box, lay, true);
    root.classList.add("lk-editing-layout");
    edit = { key: ap.key, box, lay, bar: makeBar(ap.key, lay) };
    box.addEventListener("pointerdown", onDown);
    box.addEventListener("pointermove", onHover);
    window.addEventListener("keydown", onKey, true);
    // the app shell grab-scrolls the page on any press; edit mode turns that off
    // across the whole workspace, so a press beside a panel can't move the page either
    edit.ws = box.closest(".workspace") || box.parentElement;
    if (edit.ws) edit.ws.addEventListener("pointerdown", noGrabScroll);
  }
  function noGrabScroll(e) {
    if (!edit || e.button !== 0 || e.target.closest("button, input, textarea, select, a")) return;
    e.stopPropagation();
  }
  function exitEdit(saveIt) {
    if (scrollLock) scrollLock();
    if (!edit) return;
    const { key, box, lay, bar } = edit;
    box.removeEventListener("pointerdown", onDown);
    box.removeEventListener("pointermove", onHover);
    window.removeEventListener("keydown", onKey, true);
    if (edit.ws) edit.ws.removeEventListener("pointerdown", noGrabScroll);
    box.removeAttribute("data-lk-editing");
    for (const el of box.children) el.removeAttribute("data-lk-hit");
    bar.classList.add("out");
    setTimeout(() => bar.remove(), 220);
    root.classList.remove("lk-editing-layout");
    if (saveIt) { const all = readAll(); all[key] = lay; writeAll(all); }
    edit = null;
  }
  function resetEdit() {
    if (!edit) return;
    const { key, box } = edit;
    const all = readAll(); delete all[key]; writeAll(all);
    const els = [...box.children];
    flip(els, () => clearLayout(box));
    exitEdit(false);
  }
  const onKey = (e) => { if (e.key === "Escape" || e.key === "Enter") { e.preventDefault(); e.stopPropagation(); exitEdit(true); } };

  function makeBar(key, lay) {
    const bar = document.createElement("div");
    bar.className = "lk-edit-bar";
    const name = key === "lockin" ? "Tools" : key.charAt(0).toUpperCase() + key.slice(1);
    bar.innerHTML = `<span class="lk-edit-dot"></span><b>Editing ${name}</b><span class="lk-edit-hint">Drag to move · drag an edge to resize</span><span class="lk-edit-sep"></span>
      <button type="button" data-a="cols-" title="Bigger blocks">−</button><span class="lk-edit-cols">${lay.cols} columns</span><button type="button" data-a="cols+" title="Smaller blocks">+</button>
      <span class="lk-edit-sep"></span><button type="button" data-a="reset">Reset</button><button type="button" data-a="done" class="primary">Done</button>`;
    bar.addEventListener("click", (e) => {
      const a = e.target.closest("button") && e.target.closest("button").dataset.a;
      if (!a || !edit) return;
      if (a === "done") exitEdit(true);
      else if (a === "reset") resetEdit();
      else {
        const i = COLS.indexOf(edit.lay.cols);
        const next = COLS[clamp((i < 0 ? 1 : i) + (a === "cols+" ? 1 : -1), 0, COLS.length - 1)];
        if (next === edit.lay.cols) return;
        flip([...edit.box.children], () => { rescale(edit.lay, next); applyLayout(edit.box, edit.lay, true); });
        bar.querySelector(".lk-edit-cols").textContent = next + " columns";
      }
    });
    document.body.appendChild(bar);
    return bar;
  }

  const EDGE = 14;
  function zone(el, x, y) {
    const r = el.getBoundingClientRect();
    const e = r.right - x < EDGE, s = r.bottom - y < EDGE;
    return e && s ? "se" : e ? "e" : s ? "s" : "move";
  }
  function onHover(e) {
    if (!edit || drag) return;
    const el = e.target.closest("[data-lk-cell]");
    if (!el || el.parentNode !== edit.box) return;
    const z = zone(el, e.clientX, e.clientY);
    if (el.getAttribute("data-lk-hit") !== z) el.setAttribute("data-lk-hit", z);
  }
  let drag = null;
  // While a panel is dragged or resized nothing may scroll: not the page, not the
  // workspace, not the panel's own content (browser auto-scroll, scroll anchoring
  // as panels reflow, wheel/trackpad). Every scroller is pinned to where it was.
  let scrollLock = null;
  function lockScroll(el) {
    const pinned = new Map();
    const pin = (n) => { if (n && !pinned.has(n)) pinned.set(n, [n.scrollLeft, n.scrollTop]); };
    for (let n = el; n; n = n.parentElement) pin(n);
    pin(document.scrollingElement || document.documentElement);
    if (edit) for (const c of edit.box.children) pin(c);
    document.querySelectorAll(".workspace-view, .workspace, main, .app-shell").forEach(pin);
    const onScroll = (ev) => {
      const t = ev.target === document ? (document.scrollingElement || document.documentElement) : ev.target;
      if (!pinned.has(t)) pin(t); // first scroll of an unknown scroller: pin it where it is now
      const [x, y] = pinned.get(t);
      if (t.scrollLeft !== x) t.scrollLeft = x;
      if (t.scrollTop !== y) t.scrollTop = y;
    };
    const stop = (ev) => ev.preventDefault();
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("wheel", stop, { capture: true, passive: false });
    document.addEventListener("dragstart", stop, true);
    document.addEventListener("selectstart", stop, true);
    root.classList.add("lk-panel-dragging");
    scrollLock = () => {
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("wheel", stop, { capture: true });
      document.removeEventListener("dragstart", stop, true);
      document.removeEventListener("selectstart", stop, true);
      root.classList.remove("lk-panel-dragging");
      scrollLock = null;
    };
  }
  function onDown(e) {
    if (!edit || e.button !== 0) return;
    e.stopPropagation(); // in edit mode the grid never grab-scrolls the page (wheel still scrolls)
    const el = e.target.closest("[data-lk-cell]");
    if (!el || el.parentNode !== edit.box) return;
    const key = panelsOf(edit.box).find((p) => p.el === el).key;
    const it = edit.lay.items[key];
    if (!it) return;
    e.preventDefault();
    // the app shell's own grab-to-scroll (with momentum) must not see this press
    e.stopPropagation();
    for (const n of document.querySelectorAll(".workspace, .workspace-view")) if (n._momentumRafId) { cancelAnimationFrame(n._momentumRafId); n._momentumRafId = null; }
    el.setPointerCapture(e.pointerId);
    if (scrollLock) scrollLock();
    lockScroll(el);
    const unit = cellSize(edit.box, edit.lay.cols) + GAP;
    drag = { el, key, mode: zone(el, e.clientX, e.clientY), sx: e.clientX, sy: e.clientY, start: { ...it }, unit, last: "", base: JSON.parse(JSON.stringify(edit.lay.items)) };
    el.setAttribute("data-lk-dragging", drag.mode);
    edit.box.setAttribute("data-lk-active", "");
    const move = (ev) => step(ev);
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
      el.removeAttribute("data-lk-dragging");
      if (edit) edit.box.removeAttribute("data-lk-active");
      el.style.removeProperty("translate");
      if (scrollLock) scrollLock();
      drag = null;
      if (edit) { const all = readAll(); all[edit.key] = edit.lay; writeAll(all); }
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  }
  function step(ev) {
    if (!drag || !edit) return;
    const { el, key, mode, sx, sy, start, unit } = drag;
    const cols = edit.lay.cols;
    const dx = ev.clientX - sx, dy = ev.clientY - sy;
    const du = Math.round(dx / unit), dv = Math.round(dy / unit);
    const it = { ...start };
    if (mode === "move") {
      it.x = clamp(start.x + du, 0, cols - start.w);
      it.y = Math.max(0, start.y + dv);
    } else {
      if (mode !== "s") it.w = clamp(start.w + du, 1, cols - start.x);
      if (mode !== "e") it.h = clamp(start.h + dv, 1, 40);
    }
    // while moving, the panel follows the pointer between blocks
    if (mode === "move") el.style.translate = `${dx - (it.x - start.x) * unit}px ${dy - (it.y - start.y) * unit}px`;
    const sigNow = `${it.x},${it.y},${it.w},${it.h}`;
    if (sigNow === drag.last) return;
    drag.last = sigNow;
    // start from where everything was when the drag began, then push the others away
    const items = JSON.parse(JSON.stringify(drag.base));
    items[key] = it;
    settle(items, key);
    edit.lay.items = items;
    const others = [...edit.box.children].filter((c) => c !== el);
    flip(others, () => {
      for (const p of panelsOf(edit.box)) if (items[p.key] && p.el.hasAttribute("data-lk-cell")) placeEl(p.el, items[p.key], edit.box._lkY0 || 0);
    });
    if (mode === "move") el.style.translate = `${dx - (it.x - start.x) * unit}px ${dy - (it.y - start.y) * unit}px`;
  }

  // ───────────────────────── hold a page button for 1 s ─────────────────────────
  let suppressClick = false;
  document.addEventListener("pointerdown", (e) => {
    const b = e.target.closest && e.target.closest(".nav-stack button");
    if (!b || e.button !== 0) return;
    b.classList.add("lk-holding");
    const sx = e.clientX, sy = e.clientY;
    const t = setTimeout(() => {
      off();
      if (!b.classList.contains("active")) b.click();
      suppressClick = true;
      setTimeout(() => { suppressClick = false; }, 1500);
      requestAnimationFrame(() => requestAnimationFrame(enterEdit));
    }, 1000);
    const cancel = (ev) => { if (ev && ev.type === "pointermove" && Math.hypot(ev.clientX - sx, ev.clientY - sy) < 8) return; clearTimeout(t); off(); };
    const off = () => {
      b.classList.remove("lk-holding");
      window.removeEventListener("pointerup", cancel, true);
      window.removeEventListener("pointercancel", cancel, true);
      window.removeEventListener("pointermove", cancel, true);
    };
    window.addEventListener("pointerup", cancel, true);
    window.addEventListener("pointercancel", cancel, true);
    window.addEventListener("pointermove", cancel, true);
  }, true);
  document.addEventListener("click", (e) => {
    if (suppressClick && e.target.closest && e.target.closest(".nav-stack button")) { e.preventDefault(); e.stopPropagation(); suppressClick = false; }
  }, true);

  // ───────────────────────── keep saved layouts on screen ─────────────────────────
  // React re-creates the page on every switch and may add panels later.
  let applyQueued = false;
  function applySaved() {
    applyQueued = false;
    const ap = activePage();
    if (!ap) return;
    const lay = readAll()[ap.key];
    if (edit && edit.box.isConnected && edit.key === ap.key) return;
    if (edit && (!edit.box.isConnected || edit.key !== ap.key)) exitEdit(true);
    if (!lay || !lay.items) return;
    const box = findLayout(ap.page, ap.key);
    if (box) applyLayout(box, lay, false);
  }
  const queueApply = () => { if (!applyQueued) { applyQueued = true; requestAnimationFrame(applySaved); } };
  LK.dom.onAdded((n) => {
    if (n.matches(".workspace-view, .data-panel, .metric-card, .settings-section, section, aside") || n.querySelector(".workspace-view")) { queueApply(); return; }
    if (n.matches(".goal-switcher") || n.querySelector(".goal-switcher")) mountPowerControl();
  });
  const boot = () => { mountPowerControl(); queueApply(); if (!document.querySelector(".lk-power")) setTimeout(boot, 300); };
  boot();
  window.addEventListener("lockin-power", queueApply);
  window.lockinLayout = { edit: enterEdit, done: () => exitEdit(true), reset: () => { if (!edit) enterEdit(); resetEdit(); }, read: readAll };

  // ───────────────────────── proximity (Dock-style) ─────────────────────────
  const PROX = [
    { list: ".calendar-grid", item: ".calendar-day", max: 0.12, radius: 120 },
    { list: ".task-list", item: ".task-card, .task-swipe", max: 0.03, radius: 110 },
    { list: ".mini-task-stack", item: ":scope > *", max: 0.04, radius: 90 },
  ];
  let prox = null; // { cfg, list, items: [{el, cx, cy}], x, y, raf }
  function proxEnter(cfg, list) {
    const items = [...list.querySelectorAll(cfg.item)].filter(vis).map((el) => {
      el.style.removeProperty("scale");
      const r = el.getBoundingClientRect();
      return { el, cx: r.left + r.width / 2, cy: r.top + r.height / 2 };
    });
    list.classList.add("lk-prox");
    prox = { cfg, list, items, x: 0, y: 0, raf: 0 };
  }
  function proxLeave() {
    if (!prox) return;
    cancelAnimationFrame(prox.raf);
    for (const it of prox.items) { it.el.style.removeProperty("scale"); it.el.style.removeProperty("z-index"); }
    prox.list.classList.remove("lk-prox");
    prox = null;
  }
  function proxDraw() {
    prox.raf = 0;
    const { cfg, items, x, y } = prox;
    const r2 = cfg.radius * cfg.radius;
    for (const it of items) {
      const d2 = (it.cx - x) * (it.cx - x) + (it.cy - y) * (it.cy - y);
      const k = d2 >= r2 * 4 ? 0 : Math.exp(-d2 / (r2 * 0.6));
      const s = 1 + cfg.max * k;
      if (k < 0.01) { if (it.on) { it.el.style.removeProperty("scale"); it.el.style.removeProperty("z-index"); it.on = false; } continue; }
      it.el.style.scale = s.toFixed(4);
      it.el.style.zIndex = k > 0.5 ? "2" : "1";
      it.on = true;
    }
  }
  document.addEventListener("pointermove", (e) => {
    if (power === "saver" || reduced() || edit || e.pointerType === "touch") { if (prox) proxLeave(); return; }
    const t = e.target;
    if (prox && !prox.list.contains(t)) proxLeave();
    if (!prox) {
      for (const cfg of PROX) {
        const list = t.closest && t.closest(cfg.list);
        if (list) { proxEnter(cfg, list); break; }
      }
      if (!prox) return;
    }
    prox.x = e.clientX; prox.y = e.clientY;
    if (!prox.raf) prox.raf = requestAnimationFrame(proxDraw);
  }, { passive: true });
  window.addEventListener("scroll", proxLeave, true);
  window.addEventListener("resize", proxLeave);
  document.addEventListener("pointerleave", proxLeave);
})();
