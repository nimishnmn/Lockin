/* Automatic daily backup.
 *
 * Scheduler: shortly after launch and then every hour, ask the bridge to back
 * up if nothing was saved today (`runAutoBackup({ ifDue: true })`). The zip
 * is written and old ones pruned in Rust (services/backup.rs).
 *
 * UI: a "Daily backup" block at the end of Settings › Physical backup —
 * on/off, how many to keep, folder (change / show), include media, the list
 * of kept backups and "Back up now".
 */
(() => {
  "use strict";
  const FIRST_RUN_MS = 20 * 1000;
  const EVERY_MS = 60 * 60 * 1000;
  const KEEP_CHOICES = [3, 7, 14, 30];

  const lk = () => window.lockin;
  let state = null; // last getAutoBackup() result
  let busy = false;

  // ───────────────────────── scheduler ─────────────────────────
  async function tick() {
    try {
      if (lk() && lk().runAutoBackup) {
        const r = await lk().runAutoBackup({ ifDue: true });
        if (r && r.backup) refresh();
      }
    } catch (e) {
      console.error("[auto-backup]", e);
    }
    setTimeout(tick, EVERY_MS);
  }
  setTimeout(tick, FIRST_RUN_MS);

  // ───────────────────────── helpers ─────────────────────────
  const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };
  const home = (p) => String(p || "").replace(/^\/Users\/[^/]+/, "~");
  const size = (b) => (b >= 1e9 ? (b / 1e9).toFixed(1) + " GB" : b >= 1e6 ? (b / 1e6).toFixed(1) + " MB" : Math.max(1, Math.round(b / 1e3)) + " KB");
  function when(iso) {
    const t = new Date(iso);
    if (!iso || isNaN(t)) return "never";
    const today = new Date();
    const y = new Date(today); y.setDate(today.getDate() - 1);
    const hm = t.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
    if (t.toDateString() === today.toDateString()) return `today ${hm}`;
    if (t.toDateString() === y.toDateString()) return `yesterday ${hm}`;
    return t.toLocaleDateString([], { month: "short", day: "numeric" }) + " " + hm;
  }
  function dayLabel(date) {
    const t = new Date(date + "T12:00:00");
    return isNaN(t) ? date : t.toLocaleDateString([], { weekday: "short", month: "short", day: "numeric" });
  }

  // ───────────────────────── block ─────────────────────────
  const box = el("div", "lk-ab");
  box.innerHTML = `
    <div class="switch-row lk-ab-head">
      <div class="lk-ab-title"><span>Daily backup</span><small class="lk-ab-status"></small></div>
      <button type="button" class="toggle lk-ab-toggle" aria-label="Daily backup"><i></i></button>
    </div>
    <div class="lk-ab-body">
      <div class="lk-ab-row">
        <span class="lk-ab-k">Keep</span>
        <select class="lk-ab-keep">${KEEP_CHOICES.map((n) => `<option value="${n}">Last ${n} days</option>`).join("")}</select>
      </div>
      <div class="lk-ab-row">
        <span class="lk-ab-k">Folder</span>
        <span class="lk-ab-folder" title=""></span>
        <button type="button" class="lk-ab-btn lk-ab-change">Change</button>
        <button type="button" class="lk-ab-btn lk-ab-show">Show</button>
      </div>
      <label class="lk-ab-row lk-ab-check"><input type="checkbox" class="lk-ab-assets"><span>Include music, images and wallpapers (bigger files)</span></label>
      <div class="lk-ab-list"></div>
      <div class="lk-ab-foot">
        <span class="lk-ab-msg"></span>
        <button type="button" class="lk-ab-btn lk-ab-now">Back up now</button>
      </div>
    </div>`;
  const $ = (s) => box.querySelector(s);
  box.addEventListener("click", (e) => e.stopPropagation()); // the Settings tile must not toggle

  function render() {
    if (!state) return;
    const a = state;
    $(".lk-ab-toggle").classList.toggle("on", a.enabled);
    box.classList.toggle("is-off", !a.enabled);
    $(".lk-ab-keep").value = String(KEEP_CHOICES.includes(a.keep) ? a.keep : 7);
    const f = $(".lk-ab-folder");
    f.textContent = home(a.folderResolved) + (a.isDefaultFolder ? "  (default)" : "");
    f.title = a.folderResolved || "";
    $(".lk-ab-assets").checked = a.includeAssets;
    const n = (a.backups || []).length;
    $(".lk-ab-status").textContent = !a.enabled ? "Off" : a.lastError ? "Last backup failed" : `Last ${when(a.lastAt)} · ${n} kept`;
    $(".lk-ab-status").classList.toggle("is-error", Boolean(a.enabled && a.lastError));
    const list = $(".lk-ab-list");
    list.replaceChildren(...(a.backups || []).map((b) => {
      const r = el("button", "lk-ab-item");
      r.type = "button";
      r.title = "Show in Finder";
      r.append(el("span", "lk-ab-day", dayLabel(b.date)), el("span", "lk-ab-size", size(b.bytes)));
      r.onclick = () => lk().revealPath(b.path);
      return r;
    }));
    if (!busy) setMsg(a.lastError ? a.lastError : "", a.lastError ? "error" : "");
  }
  function setMsg(text, kind) {
    const m = $(".lk-ab-msg");
    m.textContent = text || "";
    m.className = "lk-ab-msg" + (kind ? " is-" + kind : "");
  }
  async function refresh() {
    if (!lk() || !lk().getAutoBackup || !box.isConnected) return;
    const r = await lk().getAutoBackup();
    if (r && r.ok) { state = r.autoBackup; render(); }
  }
  async function apply(updates) {
    const r = await lk().updateAutoBackup(updates);
    if (r && r.ok) { state = r.autoBackup; render(); } else setMsg((r && r.error) || "Could not save", "error");
  }

  $(".lk-ab-toggle").onclick = () => state && apply({ enabled: !state.enabled });
  $(".lk-ab-keep").addEventListener("change", (e) => apply({ keep: Number(e.target.value) }));
  $(".lk-ab-assets").addEventListener("change", (e) => apply({ includeAssets: e.target.checked }));
  $(".lk-ab-change").onclick = async () => {
    const r = await lk().chooseAutoBackupFolder();
    if (r && r.ok) { state = r.autoBackup; render(); }
  };
  $(".lk-ab-show").onclick = async () => {
    const r = state && await lk().revealPath(state.folderResolved);
    if (r && !r.ok) setMsg("No backups in that folder yet. Press Back up now.", "");
  };
  $(".lk-ab-now").onclick = async () => {
    if (busy) return;
    busy = true;
    const btn = $(".lk-ab-now");
    btn.disabled = true;
    btn.textContent = "Backing up…";
    setMsg("");
    const r = await lk().runAutoBackup({ ifDue: false });
    busy = false;
    btn.disabled = false;
    btn.textContent = "Back up now";
    await refresh();
    if (r && r.ok) {
      const removed = (r.backup && r.backup.removed) || [];
      setMsg(`Saved ${r.backup.name}` + (removed.length ? ` · removed ${removed.length} old` : ""), "ok");
    } else setMsg((r && r.error) || "Backup failed", "error");
  };

  // Mount at the end of the "Physical backup" section whenever it renders.
  let queued = false;
  function mount() {
    queued = false;
    const sec = document.querySelector(".settings-section.backup-section");
    if (!sec) return;
    if (box.parentNode !== sec || sec.lastElementChild !== box) { sec.appendChild(box); refresh(); }
  }
  LK.dom.onChange(() => { if (!queued) { queued = true; requestAnimationFrame(mount); } });
  window.lockinAutoBackup = { refresh, tick };
})();
