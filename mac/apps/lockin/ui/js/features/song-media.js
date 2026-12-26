/* Lockin: song covers, song videos and the song right-click menu.
 *
 * 1. Covers. Each song row (`.lockin-track-row[data-track-id]`, tagged in the
 *    bundle) shows its cover in the badge. YouTube songs added before covers
 *    were saved get theirs fetched once (bridge fetchTrackCover).
 * 2. Right-click a song: Rename, Change / Remove cover, Add / Replace /
 *    Remove video, Download video (YouTube songs). Same look as the goal menu.
 * 3. Song video wallpaper (FALLBACK since 2026-12-09: songs whose video has the
 *    sound merged in are shown by music-engine.js). While a song that has a video is the current song,
 *    its video plays as the wallpaper (muted, kept in step with the music:
 *    play / pause / seek, drift > 0.3 s corrected on timeupdate). The default
 *    wallpaper from Settings sits paused underneath and comes back when a song
 *    without a video plays. Its own sound pauses with it.
 *
 * Track data comes from LK.track(id) (bridge). Nothing runs per frame.
 */
(() => {
  const lk = () => window.lockin;
  const T = (id) => (id && window.LK && LK.track ? LK.track(id) : null);
  const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };

  // ───────────────────────── 1. covers on rows ─────────────────────────
  const tried = new Set(JSON.parse(localStorage.getItem("lockin-cover-tried") || "[]"));
  let fetching = false;
  const toFetch = [];
  function paintRows() {
    for (const row of document.querySelectorAll(".lockin-track-row[data-track-id]")) {
      const t = T(row.dataset.trackId);
      if (!t) continue;
      const badge = row.querySelector(".lockin-track-badge");
      const url = t.thumbUrl || "";
      if (badge && badge.dataset.lkThumb !== url) {
        badge.dataset.lkThumb = url;
        if (url) badge.style.setProperty("--lk-thumb", `url("${url}")`);
        else badge.style.removeProperty("--lk-thumb");
        badge.classList.toggle("has-thumb", !!url);
      }
      row.classList.toggle("has-video", !!t.videoUrl);
      if (!url && t.videoId && !tried.has(t.id) && !toFetch.includes(t.id)) toFetch.push(t.id);
    }
    if (toFetch.length) fetchCovers();
  }
  async function fetchCovers() {
    if (fetching || !lk() || !lk().fetchTrackCover) return;
    fetching = true;
    while (toFetch.length) {
      const id = toFetch.shift();
      tried.add(id);
      try { localStorage.setItem("lockin-cover-tried", JSON.stringify([...tried].slice(-500))); } catch (e) {}
      await lk().fetchTrackCover(id);
    }
    fetching = false;
  }

  // ───────────────────────── 2. right-click menu ─────────────────────────
  const ICON = {
    play: '<path d="M7 5v14l11-7z"/>',
    rename: '<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/>',
    cover: '<rect width="18" height="18" x="3" y="3" rx="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.1-3.1a2 2 0 0 0-2.8 0L6 21"/>',
    video: '<path d="m16 13 5.2 3.1a.5.5 0 0 0 .8-.4V8.3a.5.5 0 0 0-.8-.4L16 11"/><rect width="14" height="12" x="2" y="6" rx="2"/>',
    download: '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/><path d="M12 15V3"/>',
    remove: '<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>',
  };
  const icon = (k) => `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICON[k]}</svg>`;
  let menu = null;
  function closeMenu() {
    if (!menu) return;
    menu.remove();
    menu = null;
    document.removeEventListener("pointerdown", outside, true);
    document.removeEventListener("keydown", onEsc, true);
  }
  const outside = (e) => { if (menu && !menu.contains(e.target)) closeMenu(); };
  const onEsc = (e) => { if (e.key === "Escape") { e.stopPropagation(); closeMenu(); } };
  window.addEventListener("scroll", closeMenu, true);

  function openMenu(row, x, y) {
    closeMenu();
    const t = T(row.dataset.trackId);
    if (!t) return;
    const yt = !!t.videoId;
    const items = [
      { k: "rename", i: "rename", t: "Rename" },
      { k: "cover", i: "cover", t: t.thumbUrl ? "Change cover" : "Add cover" },
      t.thumbUrl && { k: "uncover", i: "remove", t: "Remove cover" },
      { sep: true },
      { k: "video", i: "video", t: t.videoUrl ? "Replace video" : "Add video" },
      !t.videoUrl && yt && { k: "ytvideo", i: "download", t: "Download video from YouTube" },
      t.videoUrl && { k: "unvideo", i: "remove", t: "Remove video", danger: true },
    ].filter(Boolean);
    const m = el("div", "context-menu project-context-menu lk-day-menu lk-song-menu");
    m.innerHTML = `<div class="lk-day-menu-title"></div>` + items.map((i) => i.sep ? '<div class="lk-song-menu-sep"></div>' :
      `<button type="button" data-k="${i.k}"${i.danger ? ' class="danger"' : ""}>${icon(i.i)}<span></span></button>`).join("");
    m.querySelector(".lk-day-menu-title").textContent = t.name;
    const labels = items.filter((i) => !i.sep);
    m.querySelectorAll("button span").forEach((s, n) => { s.textContent = labels[n].t; });
    (document.querySelector(".app-shell") || document.body).appendChild(m);
    const r = m.getBoundingClientRect();
    m.style.left = Math.round(Math.min(x, window.innerWidth - r.width - 8)) + "px";
    m.style.top = Math.round(Math.min(y, window.innerHeight - r.height - 8)) + "px";
    m.addEventListener("click", async (e) => {
      const b = e.target.closest("button[data-k]");
      if (!b) return;
      const k = b.dataset.k;
      closeMenu();
      const api = lk();
      let res = null;
      if (k === "rename") return rename(row, t);
      if (k === "cover") res = await api.setTrackThumbnail(t.id);
      if (k === "uncover") res = await api.clearTrackThumbnail(t.id);
      if (k === "video") res = await api.setTrackVideo(t.id);
      if (k === "unvideo") res = await api.clearTrackVideo(t.id);
      if (k === "ytvideo" && window.__lkYtdl) window.__lkYtdl.enqueue(`https://www.youtube.com/watch?v=${t.videoId}`, { video: true, label: t.name });
      if (res && !res.ok) toast(res.error || "That did not work");
      requestAnimationFrame(() => { paintRows(); refreshWall(); });
    });
    menu = m;
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", onEsc, true);
  }
  document.addEventListener("contextmenu", (e) => {
    const row = e.target.closest && e.target.closest(".lockin-track-row[data-track-id]");
    if (!row) return;
    e.preventDefault();
    e.stopPropagation();
    openMenu(row, e.clientX, e.clientY);
  });

  // Inline rename: a field laid over the song's name (WKWebView has no prompt()).
  function rename(row, t) {
    const name = row.querySelector(".lockin-track-meta strong span:last-child") || row.querySelector(".lockin-track-meta");
    const r = (name || row).getBoundingClientRect();
    const rr = row.getBoundingClientRect();
    const input = el("input", "lk-song-rename");
    input.value = t.name;
    input.spellcheck = false;
    input.style.left = Math.round(r.left - 6) + "px";
    input.style.top = Math.round(rr.top + (rr.height - 30) / 2) + "px";
    input.style.width = Math.round(Math.max(160, rr.right - r.left - 44)) + "px";
    document.body.appendChild(input);
    input.focus();
    input.select();
    let done = false;
    const finish = async (save) => {
      if (done) return;
      done = true;
      const v = input.value.trim();
      input.remove();
      if (save && v && v !== t.name) await lk().updateAudioTrack(t.id, { name: v });
    };
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") { e.preventDefault(); finish(true); }
      if (e.key === "Escape") { e.preventDefault(); finish(false); }
    });
    input.addEventListener("pointerdown", (e) => e.stopPropagation());
    input.addEventListener("blur", () => finish(true));
  }

  let toastEl = null;
  function toast(text) {
    if (!toastEl) { toastEl = el("div", "lk-song-toast"); document.body.appendChild(toastEl); }
    toastEl.textContent = text;
    toastEl.classList.add("is-on");
    clearTimeout(toast._t);
    toast._t = setTimeout(() => toastEl.classList.remove("is-on"), 3200);
  }

  // ───────────────────────── 3. song video wallpaper ─────────────────────────
  let audio = null;      // the music <audio> (bundle sets data-track-id on it)
  let vid = null;        // our <video class="app-wallpaper lk-song-video">
  let vidTrack = "";     // track whose video is loaded
  let played = "";       // last song actually played this session
  const DRIFT = 0.3;

  const defaults = () => document.querySelectorAll(".app-wallpaper-video");
  function cover(on) {
    // the music engine is showing the song video: leave the wallpaper covered
    if (!on && window.__lkEngine && window.__lkEngine.el.classList.contains("is-on")) return;
    const shell = document.querySelector(".app-shell");
    if (shell) shell.classList.toggle("lk-song-wall", on);
    for (const v of defaults()) {
      if (on) {
        if (!v.dataset.lkCovered) { v.dataset.lkCovered = "1"; v.pause(); }
      } else if (v.dataset.lkCovered) {
        delete v.dataset.lkCovered;
        if (!window.__lkHidden && window.__lkPower !== "saver") v.play().catch(() => {});
      }
    }
  }
  function target() {
    if (!audio || !vid || !vid.duration || !isFinite(vid.duration)) return audio ? audio.currentTime : 0;
    // A video shorter than the song loops; longer ones just follow.
    return audio.currentTime % vid.duration;
  }
  function align(force) {
    if (!vid || !audio || vid.readyState < 1) return;
    const want = target();
    if (force || Math.abs(vid.currentTime - want) > DRIFT) { try { vid.currentTime = want; } catch (e) {} }
  }
  function runVid() {
    if (!vid) return;
    const go = audio && !audio.paused && !window.__lkHidden && window.__lkPower !== "saver";
    if (go) { delete vid.dataset.lkHeld; align(false); vid.play().catch(() => {}); }
    else { vid.dataset.lkHeld = "1"; if (!vid.paused) vid.pause(); }
  }
  function show(t) {
    const shell = document.querySelector(".app-shell");
    if (!shell) return;
    if (!vid) {
      vid = el("video", "app-wallpaper lk-song-video");
      vid.muted = true;
      vid.defaultMuted = true;
      vid.playsInline = true;
      vid.preload = "auto";
      vid.disablePictureInPicture = true;
      vid.setAttribute("aria-hidden", "true");
      vid.addEventListener("loadedmetadata", () => { align(true); runVid(); });
      vid.addEventListener("ended", () => { if (audio && !audio.paused) { align(true); vid.play().catch(() => {}); } });
      vid.addEventListener("playing", () => { vid.classList.add("is-on"); cover(true); });
    }
    const backdrop = shell.querySelector(":scope > .app-backdrop");
    if (vid.parentNode !== shell) backdrop ? shell.insertBefore(vid, backdrop) : shell.prepend(vid);
    if (vidTrack !== t.id || vid.dataset.src !== t.videoUrl) {
      vidTrack = t.id;
      vid.dataset.src = t.videoUrl;
      vid.crossOrigin = "anonymous";
      vid.src = t.videoUrl;
      vid.load();
    }
    // Paused / saver / Low Power Mode: still show its frame over the default.
    if (vid.readyState >= 2) { vid.classList.add("is-on"); cover(true); }
    else vid.addEventListener("loadeddata", () => { if (vid && vidTrack === t.id) { vid.classList.add("is-on"); cover(true); } }, { once: true });
    runVid();
  }
  function hide() {
    if (!vid) return;
    const v = vid;
    vid = null;
    vidTrack = "";
    cover(false);
    v.classList.remove("is-on");
    v.pause();
    setTimeout(() => { v.removeAttribute("src"); v.load(); v.remove(); }, 650);
  }
  function refreshWall() {
    if (!audio) return;
    const id = audio.dataset.trackId;
    const t = T(id);
    if (!t || !t.videoUrl || !(audio.currentSrc || audio.src)) return hide();
    // Merged video (sound inside): the music engine itself is the wallpaper (music-engine.js).
    // This muted copy is only the fallback while a song's video is not merged yet.
    if (t.videoHasAudio) return hide();
    // Only once the song is played (opening the app doesn't swap the wallpaper);
    // a next song with a video takes over when it starts.
    if (!audio.paused || id === played) show(t);
  }
  function hookAudio(a) {
    if (audio === a || !a.dataset) return;
    audio = a;
    a.addEventListener("loadstart", () => setTimeout(refreshWall, 0));
    a.addEventListener("emptied", () => setTimeout(refreshWall, 0));
    a.addEventListener("play", () => { played = a.dataset.trackId; refreshWall(); runVid(); });
    a.addEventListener("pause", runVid);
    a.addEventListener("ended", runVid);
    a.addEventListener("seeked", () => align(true));
    a.addEventListener("timeupdate", () => { if (vid && !vid.paused) align(false); });
    refreshWall();
  }
  function findAudio() {
    const a = window.__lkEngine ? window.__lkEngine.el : document.querySelector("audio[data-track-id]");
    if (a) hookAudio(a);
  }
  window.addEventListener("lockin-power", runVid);

  // ───────────────────────── wiring ─────────────────────────
  let queued = false;
  function tick() {
    queued = false;
    paintRows();
    if (!audio || !audio.isConnected) { audio = null; findAudio(); }
    // React re-renders the shell's className: keep our flag on it.
    if (vid && vid.classList.contains("is-on")) {
      const shell = document.querySelector(".app-shell");
      if (shell && !shell.classList.contains("lk-song-wall")) cover(true);
      if (shell && vid.parentNode !== shell) show(T(vidTrack) || { id: vidTrack, videoUrl: vid.dataset.src });
    }
  }
  const later = () => { if (!queued) { queued = true; requestAnimationFrame(tick); } };
  LK.dom.onChange(later);
  function hookState() {
    if (!lk() || !lk().onStateUpdated) return setTimeout(hookState, 200);
    lk().onStateUpdated(() => { later(); setTimeout(refreshWall, 0); });
  }
  hookState();
  later();
  window.__lkSongMedia = { refreshWall, paintRows, state: () => ({ track: audio && audio.dataset.trackId, video: vidTrack, showing: !!(vid && vid.classList.contains("is-on")), vt: vid && vid.currentTime, at: audio && audio.currentTime }) };
})();
