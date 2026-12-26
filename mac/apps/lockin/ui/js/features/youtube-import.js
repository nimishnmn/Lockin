/* Lockin: "paste a YouTube link" box under Songs (Tools page).
 * Paste one or more links (or press Enter / Add) → a small popup asks
 * "Audio" or "Audio + video" → each link is downloaded in turn with yt-dlp
 * (Rust side, lk_youtube_audio) and added to the open playlist. With video,
 * the clip (best H.264 up to 4K) is saved with the song and becomes the
 * wallpaper while that song plays (song-media.js).
 * The box is one persistent node re-inserted whenever React re-renders. */
(() => {
  const YT = /https?:\/\/(?:www\.|m\.|music\.)?(?:youtube\.com|youtu\.be)\/\S+/gi;
  const queue = [];
  const jobs = new Map(); // job → {row, bar, pct, label, url}
  let running = false;
  let ytOk = null;

  const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };

  const box = el("div", "lk-ytdl");
  const row = el("div", "lk-ytdl-row");
  row.innerHTML = '<svg class="lk-ytdl-ico" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><rect x="2" y="5" width="20" height="14" rx="4" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M10 9.2v5.6l4.8-2.8z" fill="currentColor"/></svg>';
  const input = el("input", "lk-ytdl-input");
  input.type = "text";
  input.spellcheck = false;
  input.placeholder = "Paste a YouTube link to add a song";
  input.setAttribute("aria-label", "YouTube link");
  const add = el("button", "lk-ytdl-add", "Add");
  add.type = "button";
  row.append(input, add);
  const note = el("div", "lk-ytdl-note");
  const list = el("div", "lk-ytdl-jobs");
  const foot = el("div", "lk-ytdl-foot");
  const footText = el("span", "lk-ytdl-foot-text", "");
  const footBtn = el("button", "lk-ytdl-foot-btn", "Check");
  footBtn.type = "button";
  foot.append(footText, footBtn);
  // Audio / Audio + video chooser, opened under the field.
  const pick = el("div", "lk-ytdl-pick");
  pick.hidden = true;
  pick.innerHTML = `
    <div class="lk-ytdl-pick-title"></div>
    <button type="button" class="lk-ytdl-opt" data-video="0">
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>
      <span><b>Audio</b><small>Just the song</small></span>
    </button>
    <button type="button" class="lk-ytdl-opt" data-video="1">
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m16 13 5.2 3.1a.5.5 0 0 0 .8-.4V8.3a.5.5 0 0 0-.8-.4L16 11"/><rect width="14" height="12" x="2" y="6" rx="2"/></svg>
      <span><b>Audio + video</b><small>Video plays as the wallpaper with this song</small></span>
    </button>`;
  box.append(row, pick, note, list, foot);
  // Keep the app's grab-to-scroll / drag handlers away from the field.
  box.addEventListener("pointerdown", (e) => e.stopPropagation());

  function links(text) {
    const found = String(text || "").match(YT) || [];
    if (found.length) return [...new Set(found.map((u) => u.replace(/[)\],.]+$/, "")))];
    const t = String(text || "").trim();
    return /^https?:\/\//i.test(t) ? [t] : [];
  }

  function setNote(text, kind = "") {
    note.textContent = text || "";
    note.className = "lk-ytdl-note" + (kind ? " is-" + kind : "");
  }

  function makeRow(job, url, opts = {}) {
    const r = el("div", "lk-ytdl-job is-queued" + (opts.video ? " has-video" : ""));
    const label = el("span", "lk-ytdl-label", url.replace(/^https?:\/\/(www\.)?/, ""));
    const pct = el("span", "lk-ytdl-pct", "queued");
    const x = el("button", "lk-ytdl-x", "✕");
    x.type = "button";
    x.title = "Cancel";
    x.onclick = () => cancel(job);
    const track = el("div", "lk-ytdl-bar");
    const bar = el("i");
    track.append(bar);
    r.append(label, pct, x, track);
    list.append(r);
    jobs.set(job, { row: r, bar, pct, label, url, video: !!opts.video });
  }

  function finish(job, kind, text, ms) {
    const j = jobs.get(job);
    if (!j) return;
    j.row.className = "lk-ytdl-job is-" + kind;
    j.pct.textContent = "";
    j.label.textContent = text;
    j.bar.style.width = kind === "ok" ? "100%" : j.bar.style.width;
    setTimeout(() => { j.row.classList.add("is-leaving"); setTimeout(() => { j.row.remove(); jobs.delete(job); }, 260); }, ms);
  }

  async function cancel(job) {
    const qi = queue.findIndex((q) => q.job === job);
    if (qi >= 0) { queue.splice(qi, 1); finish(job, "error", "Cancelled", 900); return; }
    if (window.lockin && window.lockin.cancelYouTubeAudio) await window.lockin.cancelYouTubeAudio(job);
  }

  async function checkTool() {
    if (ytOk !== null || !window.lockin || !window.lockin.youtubeStatus) return ytOk;
    const r = await window.lockin.youtubeStatus();
    const s = r && r.yt;
    ytOk = !!(s && s.ok);
    if (!ytOk) setNote((s && s.error) || "yt-dlp is not installed. In Terminal run: brew install yt-dlp ffmpeg", "error");
    else if (s && s.ffmpeg === false) { ytOk = false; setNote("ffmpeg is missing. In Terminal run: brew install ffmpeg", "error"); }
    return ytOk;
  }

  // Links waiting for the Audio / Audio + video choice.
  let pending = null;
  const PICK_KEY = "lockin-ytdl-video";
  function submit(text) {
    const urls = links(text);
    if (!urls.length) { setNote("That doesn't look like a link. Paste a YouTube URL.", "error"); return; }
    setNote("");
    pending = urls;
    pick.querySelector(".lk-ytdl-pick-title").textContent = urls.length > 1 ? `Download ${urls.length} links as` : "Download as";
    const last = localStorage.getItem(PICK_KEY) === "1" ? "1" : "0";
    pick.querySelectorAll(".lk-ytdl-opt").forEach((b) => b.classList.toggle("is-default", b.dataset.video === last));
    pick.hidden = false;
    pick.classList.remove("is-in"); void pick.offsetWidth; pick.classList.add("is-in");
    pick.querySelector(`.lk-ytdl-opt[data-video="${last}"]`).focus({ preventScroll: true });
    document.addEventListener("pointerdown", pickOutside, true);
  }
  function closePick() {
    pending = null;
    pick.hidden = true;
    document.removeEventListener("pointerdown", pickOutside, true);
  }
  const pickOutside = (e) => { if (!box.contains(e.target)) closePick(); };
  function choose(video) {
    const urls = pending;
    closePick();
    if (!urls) return;
    try { localStorage.setItem(PICK_KEY, video ? "1" : "0"); } catch (e) {}
    input.value = "";
    for (const url of urls) enqueue(url, { video });
  }
  pick.addEventListener("click", (e) => { const b = e.target.closest(".lk-ytdl-opt"); if (b) choose(b.dataset.video === "1"); });
  pick.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Escape") { e.preventDefault(); closePick(); input.focus(); }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); const o = [...pick.querySelectorAll(".lk-ytdl-opt")]; (o[o.indexOf(document.activeElement) === 0 ? 1 : 0]).focus(); }
  });
  // Also used by the song right-click menu ("Download video from YouTube").
  function enqueue(url, opts = {}) {
    const job = "yt_" + Math.random().toString(36).slice(2, 10);
    const o = { video: !!opts.video };
    queue.push({ job, url, playlistId: "", opts: o }); // bridge uses the playlist that is open
    makeRow(job, opts.label ? opts.label : url, o);
    pump();
  }

  async function pump() {
    if (running) return;
    running = true;
    while (queue.length) {
      const { job, url, playlistId, opts } = queue.shift();
      const j = jobs.get(job);
      if (!(await checkTool())) { finish(job, "error", "yt-dlp is not available", 4000); continue; }
      if (j) { j.row.className = "lk-ytdl-job is-busy"; j.pct.textContent = "0%"; }
      const r = await window.lockin.importYouTubeAudio(url, playlistId, job, opts || {});
      if (r && r.ok) {
        const t = r.track || {};
        const name = t.name || "song";
        if (r.videoError) finish(job, "error", `Added ${name} · video failed: ${r.videoError}`, 7000);
        else if (r.duplicate) finish(job, "ok", (r.videoAdded ? "Video added · " : "Already in library · ") + name, 2600);
        else finish(job, "ok", (r.video ? `Added with ${r.videoHeight ? r.videoHeight + "p " : ""}video · ` : "Added · ") + name, 2600);
        if (window.__lkSongMedia) setTimeout(() => window.__lkSongMedia.refreshWall(), 50);
      } else {
        finish(job, "error", (r && r.error) || "Download failed", 6000);
        if (info && info.outdated) setNote(`yt-dlp is out of date (${info.version}). Press Update below, then try again.`, "error");
      }
    }
    running = false;
  }

  add.onclick = () => submit(input.value);
  input.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter") { e.preventDefault(); submit(input.value); }
    if (e.key === "Escape") { input.value = ""; setNote(""); input.blur(); }
  });
  // Pasting a YouTube link into an empty box starts it straight away.
  input.addEventListener("paste", (e) => {
    const text = (e.clipboardData && e.clipboardData.getData("text")) || "";
    if (input.value.trim() === "" && (text.match(YT) || []).length) { e.preventDefault(); submit(text); }
  });
  input.addEventListener("focus", () => { checkTool(); });

  // ── yt-dlp version: checked once a day, updated in place (brew / pip / -U) ──
  const CHECK_KEY = "lockin-ytdlp-check";
  const DAY = 24 * 3600 * 1000;
  let info = null;
  let updating = false;
  function renderFoot(msg) {
    footBtn.disabled = updating;
    foot.classList.toggle("is-outdated", !!(info && info.outdated) && !updating);
    if (updating) { footText.textContent = msg || "Updating yt-dlp…"; footBtn.textContent = "Updating…"; return; }
    if (msg) { footText.textContent = msg; }
    else if (!info) footText.textContent = "yt-dlp";
    else if (!info.ok) footText.textContent = info.error || "yt-dlp not found";
    else if (info.outdated) footText.textContent = `yt-dlp ${info.version} · ${info.latest} is out`;
    else footText.textContent = `yt-dlp ${info.version}` + (info.latest ? " · up to date" : "");
    footBtn.textContent = info && info.ok && info.outdated ? "Update" : "Check";
    footBtn.hidden = !!(info && info.ok === false);
  }
  async function checkVersion(force) {
    if (!window.lockin || !window.lockin.ytdlpCheck) return;
    if (!force) {
      try {
        const c = JSON.parse(localStorage.getItem(CHECK_KEY) || "null");
        if (c && Date.now() - c.at < DAY && c.info) { info = c.info; renderFoot(); return; }
      } catch {}
    }
    footText.textContent = "Checking yt-dlp…";
    const r = await window.lockin.ytdlpCheck();
    info = r && r.ok ? r.info : { ok: false, error: (r && r.error) || "Could not check yt-dlp" };
    if (info && info.ok) try { localStorage.setItem(CHECK_KEY, JSON.stringify({ at: Date.now(), info })); } catch {}
    renderFoot();
  }
  async function runUpdate() {
    if (updating || !window.lockin.ytdlpUpdate) return;
    updating = true;
    renderFoot();
    const r = await window.lockin.ytdlpUpdate();
    updating = false;
    try { localStorage.removeItem(CHECK_KEY); } catch {}
    if (r && r.ok) {
      const res = r.result || {};
      await checkVersion(true);
      if (res.changed) renderFoot(`Updated yt-dlp ${res.before} → ${res.version}`);
      else if (info && info.outdated && info.method === "homebrew") renderFoot(`Homebrew doesn't have ${info.latest} yet; try again in a day or two`);
      else renderFoot(`yt-dlp ${res.version || ""} is the newest`);
    } else {
      renderFoot();
      setNote("Update failed: " + ((r && r.error) || "unknown error"), "error");
    }
  }
  footBtn.onclick = () => (info && info.ok && info.outdated ? runUpdate() : checkVersion(true));
  function hookUpdateLines() {
    if (!window.lockin || !window.lockin.onYtdlpUpdateLine) return setTimeout(hookUpdateLines, 200);
    window.lockin.onYtdlpUpdateLine((p) => { if (updating && p && p.line) renderFoot(p.line.replace(/^==>\s*/, "")); });
  }
  hookUpdateLines();
  let checkedOnce = false;

  // Progress events from Rust.
  function hookProgress() {
    if (!window.lockin || !window.lockin.onYoutubeDownloadProgress) return setTimeout(hookProgress, 200);
    window.lockin.onYoutubeDownloadProgress((p) => {
      const j = p && jobs.get(p.job);
      if (!j) return;
      // With video the bar covers both parts: audio 0–25 %, video 25–100 %.
      const part = p.part || "audio";
      const span = !j.video ? [0, 100] : part === "audio" ? [0, 25] : [25, 100];
      const v = Math.max(0, Math.min(100, Number(p.percent) || 0));
      j.bar.style.width = (span[0] + (span[1] - span[0]) * (p.stage === "convert" ? 1 : v / 100)) + "%";
      const tag = j.video ? (part === "video" ? "video " : "audio ") : "";
      j.pct.textContent = p.stage === "convert" ? tag + "saving" : tag + Math.round(v) + "%";
    });
  }
  hookProgress();

  // Keep the box mounted right under the Songs header.
  let scheduled = false;
  function mount() {
    scheduled = false;
    const col = document.querySelector(".lockin-songs-column");
    if (!col) return;
    const head = col.querySelector(":scope > .lockin-subheader");
    if (!head) return;
    if (box.parentNode !== col || box.previousElementSibling !== head) head.after(box);
    if (!checkedOnce) { checkedOnce = true; checkVersion(false); }
  }
  LK.dom.onChange(() => { if (!scheduled) { scheduled = true; requestAnimationFrame(mount); } });
  window.__lkYtdl = { submit, choose, enqueue, queue, jobs, checkVersion, runUpdate };
})();
