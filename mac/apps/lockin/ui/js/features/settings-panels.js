/* lockin' Settings as panels.
 *
 * The Settings page shows every section as a compact panel (icon, title, a
 * short summary and its current values). Clicking a panel opens that section
 * as a smaller window in the centre of the app, over a dimmed backdrop.
 * Esc, the close button or a click on the backdrop closes it.
 *
 * The React sections are never moved or re-created: the open section is
 * lifted out of the grid with position: fixed (a placeholder keeps the grid
 * still), so every control keeps working exactly as before.
 * Devtools: lockinSettings.open('appearance') / lockinSettings.close().
 */
(function () {
  "use strict";
  const root = document.documentElement;

  // short description per section (keyed by its class), plus a function that
  // reads its live values for the panel's second line
  const txt = (sec, sel) => { const e = sec.querySelector(sel); return e ? e.textContent.trim() : ""; };
  const label = (sec, re) => { const l = [...sec.querySelectorAll(".field-label")].find((x) => re.test(x.textContent)); return l ? l.textContent.trim() : ""; };
  const toggleOn = (sec, i) => { const t = sec.querySelectorAll(":scope > .switch-row .toggle")[i]; return t ? t.classList.contains("on") : null; };
  const INFO = {
    "offline-section": { d: "Storage folder, autosave and manual save", v: (s) => [label(s, /^Save every/), txt(s, ".save-status strong")] },
    "tracker-section": { d: "App tracking and how often it samples", v: (s) => [toggleOn(s, 0) === null ? "" : toggleOn(s, 0) ? "Tracking on" : "Tracking off", label(s, /^Sample every/)] },
    "audio-player-section": { d: "Keyboard shortcuts and the audio visualizer", v: (s) => { const t = [...s.querySelectorAll(".switch-row")].find((r) => /visuali/i.test(r.textContent)); const on = t && t.querySelector(".toggle.on"); return [`${s.querySelectorAll(".shortcut-row").length} shortcuts`, on ? "Visualizer on" : "Visualizer off"]; } },
    "lockin-mode-section": { d: "What happens when you switch to Lock-in mode", v: () => ["Blocks marked apps", "Samples every 2.5s"] },
    "alert-section": { d: "Notification text, stop button and alert sound", v: (s) => [toggleOn(s, 0) === null ? "" : toggleOn(s, 0) ? "Alerts on" : "Alerts off", label(s, /^Alert volume/)] },
    "bell-section": { d: "The sound when a timer finishes", v: (s) => [label(s, /^Bell volume/)] },
    "appearance-section": { d: "Theme, colours, font size and wallpaper", v: (s) => [document.documentElement.classList.contains("lk-glass") ? "Glass UI" : "Solid UI", txt(s, ".appearance-mode-picker button.active").replace(/^[A-Z](?=[A-Z])/, ""), txt(s, ".theme-options button.active") && `${txt(s, ".theme-options button.active")} theme`] },
    "backup-section": { d: "Daily backups, export or restore all your data", v: (s) => [txt(s, ".lk-ab-status") && `Daily: ${txt(s, ".lk-ab-status")}`] },
  };
  const keyOf = (sec) => Object.keys(INFO).find((k) => sec.classList.contains(k));

  let openSec = null, ghost = null, backdrop = null, lifted = [], lastFocus = null, closing = null;

  function summarize(sec) {
    const sum = sec.querySelector(":scope > .lk-set-sum");
    if (!sum) return;
    const info = INFO[keyOf(sec)];
    let vals = [];
    try { vals = info ? info.v(sec).filter(Boolean) : []; } catch (_) { vals = []; }
    const d = info ? info.d : (sec.querySelector(".settings-description") || {}).textContent || "";
    const html = `<p>${esc(d)}</p>` + (vals.length ? `<div class="lk-set-vals">${vals.map((v) => `<span>${esc(v)}</span>`).join("")}</div>` : "");
    if (sum.innerHTML !== html) sum.innerHTML = html;
  }
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

  function enhance() {
    const grid = document.querySelector(".workspace-view .settings-grid");
    if (!grid) { if (openSec && !openSec.isConnected) close(true); return; }
    grid.classList.add("lk-set-grid");
    for (const sec of grid.querySelectorAll(":scope > .settings-section:not(.lk-set-ghost)")) {
      if (!sec.dataset.lkTile) {
        sec.dataset.lkTile = keyOf(sec) || "other";
        sec.classList.add("lk-set-tile");
        sec.tabIndex = 0;
        sec.setAttribute("role", "button");
        const head = sec.querySelector(":scope > .panel-header");
        if (head) {
          const sum = document.createElement("div");
          sum.className = "lk-set-sum";
          head.after(sum);
          const go = document.createElement("span");
          go.className = "lk-set-go";
          go.setAttribute("aria-hidden", "true");
          go.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M7 17 17 7M8 7h9v9"/></svg>';
          head.appendChild(go);
          const x = document.createElement("button");
          x.type = "button";
          x.className = "lk-set-close";
          x.title = "Close (Esc)";
          x.innerHTML = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6 6 18M6 6l12 12"/></svg>';
          x.addEventListener("click", (e) => { e.stopPropagation(); close(); });
          head.appendChild(x);
        }
        sec.addEventListener("click", onTileClick);
        sec.addEventListener("keydown", (e) => {
          if (sec !== openSec && (e.key === "Enter" || e.key === " ") && e.target === sec) { e.preventDefault(); open(sec); }
        });
      }
      if (sec !== openSec) summarize(sec);
    }
    if (openSec && !openSec.isConnected) close(true);
    if (!openSec && !closing) for (const g of grid.querySelectorAll(".lk-set-ghost")) g.remove();
  }

  function onTileClick(e) {
    const sec = e.currentTarget;
    if (sec === openSec || root.classList.contains("lk-editing-layout")) return;
    open(sec);
  }

  function open(sec) {
    if (typeof sec === "string") sec = document.querySelector(`.lk-set-tile[data-lk-tile="${sec}"]:not(.lk-set-ghost), .lk-set-tile.${sec}-section:not(.lk-set-ghost)`);
    if (!sec || sec === openSec) return;
    if (openSec) close(true);
    if (closing) closing(); // a close still animating: finish it now, so it can't undo this open
    for (const g of document.querySelectorAll(".lk-set-ghost")) g.remove(); // never leave a hole in the grid
    lastFocus = document.activeElement;
    const r = sec.getBoundingClientRect();
    // placeholder keeps the grid exactly as it was
    // a look-alike copy of the closed tile (header + summary only), so the
    // tile stays visible in the grid while its window is open
    ghost = document.createElement("div");
    ghost.className = sec.className.replace(/\blk-set-(open|in|out)\b/g, "") + " lk-set-ghost";
    for (const ch of sec.children) if (ch.matches(".panel-header, .lk-set-sum")) ghost.appendChild(ch.cloneNode(true));
    for (const el of ghost.querySelectorAll("[id]")) el.removeAttribute("id");
    ghost.setAttribute("aria-hidden", "true");
    ghost.inert = true;
    ghost.style.cssText = getGhostStyle(sec, r);
    ghost.addEventListener("click", () => open(sec)); // clicked again while it closes
    sec.after(ghost);
    // ancestors with transforms / stacking contexts would trap position: fixed
    lifted = [];
    // finished entrance animations (fill: both) still count as transforms and
    // would trap the fixed window inside the grid. Their end look is the plain
    // look, so switch them off for good on this element (lk-set-still);
    // React gives the page fresh elements next time anyway.
    for (let e = sec; e && e !== document.body; e = e.parentElement) e.classList.add("lk-set-still");
    for (let e = sec.parentElement; e && e !== document.body; e = e.parentElement) {
      const c = getComputedStyle(e);
      if (c.transform !== "none" || c.filter !== "none" || c.contain !== "none" || c.willChange !== "auto" || c.zIndex !== "auto") {
        e.classList.add("lk-set-lift");
        lifted.push(e);
      }
    }
    if (!backdrop) {
      backdrop = document.createElement("div");
      backdrop.className = "lk-set-backdrop";
      backdrop.addEventListener("click", () => close());
    }
    (document.querySelector(".app-shell") || document.body).appendChild(backdrop);
    // fly from the panel's spot to the centre
    const vw = window.innerWidth, vh = window.innerHeight;
    sec.style.setProperty("--lk-from-x", `${Math.round(r.left + r.width / 2 - vw / 2)}px`);
    sec.style.setProperty("--lk-from-y", `${Math.round(r.top + r.height / 2 - vh / 2)}px`);
    sec.style.setProperty("--lk-from-s", `${Math.min(1, r.width / Math.min(680, vw - 64)).toFixed(3)}`);
    openSec = sec;
    sec.classList.add("lk-set-open");
    sec.setAttribute("role", "dialog");
    sec.setAttribute("aria-modal", "true");
    sec.scrollTop = 0;
    root.classList.add("lk-set-modal");
    requestAnimationFrame(() => {
      backdrop.classList.add("on");
      sec.classList.add("lk-set-in");
      if (window.lockinTextRise) try { window.lockinTextRise(sec); } catch (_) {}
      sec.focus({ preventScroll: true });
    });
  }

  function getGhostStyle(sec, r) {
    const c = getComputedStyle(sec);
    return `height:${r.height}px;grid-column:${c.gridColumn};grid-row:${c.gridRow};order:${c.order};`;
  }

  function close(instant) {
    const sec = openSec;
    if (!sec) return;
    openSec = null;
    const myGhost = ghost, myLifted = lifted;
    ghost = null; lifted = [];
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      if (closing === finish) closing = null;
      sec.classList.remove("lk-set-open", "lk-set-in", "lk-set-out");
      sec.setAttribute("role", "button");
      sec.removeAttribute("aria-modal");
      sec.scrollTop = 0;
      if (myGhost) myGhost.remove();
      for (const e of myLifted) e.classList.remove("lk-set-lift");
      if (!openSec) {
        if (backdrop) backdrop.remove();
        root.classList.remove("lk-set-modal");
      }
      if (sec.isConnected) { summarize(sec); if (lastFocus && lastFocus.focus) lastFocus.focus({ preventScroll: true }); }
    };
    if (backdrop) backdrop.classList.remove("on");
    const reduced = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (instant || reduced || !sec.isConnected) return finish();
    sec.classList.remove("lk-set-in");
    sec.classList.add("lk-set-out");
    closing = finish;
    sec.addEventListener("transitionend", (e) => { if (e.target === sec && e.propertyName === "opacity") finish(); });
    setTimeout(finish, 320);
  }

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && openSec) { e.preventDefault(); e.stopPropagation(); close(); }
  }, true);
  // keep values fresh while the panel is open (they change as you edit)
  document.addEventListener("input", () => { if (openSec) requestAnimationFrame(() => openSec && summarize(openSec)); }, true);

  let queued = false;
  const queue = () => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; enhance(); }); } };
  LK.dom.onChange(queue);
  queue();

  window.lockinSettings = { open, close, refresh: queue };
})();
