/* Native audio output.
 *
 * WKWebView plays <audio> in Apple's WebKit helper process, so screen-share
 * apps don't see it as Lockin's sound, and it stays on whatever output device
 * was default when it started. Here every <audio> element (music, bell, alert)
 * is mirrored to Rust (`lk_audio`, src-tauri/src/services/audio.rs), which
 * plays the same file in Lockin's own process on the macOS default output and
 * follows it when it changes.
 *
 * The <audio> elements keep running: they drive the player's time, events and
 * the visualiser. Their own output goes through a Web Audio gain set to 0
 * (window.__lkAudioTap, also used by the visualiser), so nothing plays twice.
 * Files Rust can't take (web URLs, unreadable files) stay on the webview's
 * output exactly as before.
 *
 * The live wallpaper <video> (.app-wallpaper-video) is mirrored the same way
 * when "Wallpaper sound" is on (Settings › Appearance, wallpaper-sound.js), at
 * its own volume. The visualiser listens to one Web Audio bus: the music
 * always, plus the wallpaper when "Visualiser reacts to wallpaper" is on.
 *
 * Debug: window.__lkNativeAudio.state() lists the elements.
 */
(() => {
  const T = window.__TAURI__;
  if (!T || !T.core || !T.core.invoke) return;
  const call = (op, id, extra) =>
    T.core.invoke("lk_audio", Object.assign({ op, id }, extra || {})).catch(() => false);

  const isLocal = (url) => /^(asset:\/\/localhost\/|https?:\/\/asset\.localhost(:\d+)?\/)/.test(url || "");

  /* ---- wallpaper sound settings (UI: wallpaper-sound.js) ---- */
  const WKEY = "lockin-wallpaper-sound";
  const W = Object.assign({ on: true, volume: 0.5, viz: false }, (() => { try { return JSON.parse(localStorage.getItem(WKEY) || "{}") || {}; } catch (e) { return {}; } })());
  // the music engine (music-engine.js) is a <video> too, but it is music, not the wallpaper
  const isWall = (el) => el.tagName === "VIDEO" && !el.classList.contains("lk-engine");

  /* ---- Web Audio tap: element → (gain 0 when native) → speakers ---- */
  let ctx = null;
  let bus = null; // what the visualiser hears
  const taps = new WeakMap();
  function getCtx() {
    if (!ctx) {
      try { ctx = new (window.AudioContext || window.webkitAudioContext)(); } catch (e) { return null; }
    }
    return ctx;
  }
  function tap(el) {
    // Never the music engine: WebKit's Web Audio route plays the old sound for ~2 s
    // after every seek (measured 2026-12-09), so music plays straight from its element.
    if (el.classList.contains("lk-engine")) return null;
    let t = taps.get(el);
    if (t) return t;
    const c = getCtx();
    if (!c) return null;
    try {
      const source = c.createMediaElementSource(el);
      const out = c.createGain();
      source.connect(out);
      out.connect(c.destination);
      t = { ctx: c, source, out, onBus: false };
      taps.set(el, t);
      applyGain(el);
      route(el);
      return t;
    } catch (e) {
      return null;
    }
  }
  function getBus() {
    const c = getCtx();
    if (c && !bus) bus = c.createGain();
    return bus;
  }
  // Music elements always feed the visualiser bus; the wallpaper only when asked.
  function route(el) {
    const t = taps.get(el);
    if (!t || !getBus()) return;
    const want = isWall(el) ? W.viz : t.music === true;
    if (want === t.onBus) return;
    try { want ? t.source.connect(bus) : t.source.disconnect(bus); t.onBus = want; } catch (e) {}
  }
  // The visualiser (bundle kB) asks with the music element and listens to the bus.
  window.__lkAudioTap = (el) => {
    const t = tap(el);
    if (!t || !getBus()) return null;
    t.music = true;
    route(el);
    return { ctx: t.ctx, source: bus };
  };
  // The wallpaper's sound for the visualiser (only when "Visualiser reacts to wallpaper" is on).
  window.__lkVizBus = () => { const b = getBus(); return b ? { ctx, source: b } : null; };
  // Keeps the visualiser drawing while music is paused but the wallpaper sounds.
  window.__lkVizAlive = () => W.viz && !!wallEl && wallEl.isConnected && !wallEl.paused && !wallEl.dataset.lkCovered;

  /* ---- per-element mirror ---- */
  const S = new Map(); // el → { id, src, native, q }
  let seq = 0;

  function applyGain(el) {
    const t = taps.get(el);
    const st = S.get(el);
    if (!t || el.classList.contains("lk-engine")) return; // the engine sets its own gain (music-engine.js)
    if (isWall(el)) t.out.gain.value = st && !st.native && W.on ? W.volume : 0;
    else t.out.gain.value = st && st.native ? 0 : 1;
  }
  // Commands for one element go out in order, after its load has answered.
  function queue(st, fn) {
    st.q = st.q.then(fn, fn);
    return st.q;
  }
  const vol = (el) => (isWall(el) ? (W.on ? W.volume : 0) : el.muted ? 0 : el.volume);

  function onSource(el) {
    const st = S.get(el);
    // Wallpaper sound off: nothing goes to Rust (no decoding while silent).
    const src = isWall(el) && !W.on ? "" : el.currentSrc || el.src || "";
    if (src === st.src) return;
    st.src = src;
    if (!src) {
      st.native = false;
      applyGain(el);
      queue(st, () => call("unload", st.id));
      return;
    }
    if (!isLocal(src)) {
      st.native = false;
      applyGain(el);
      queue(st, () => call("unload", st.id));
      return;
    }
    // Silence the webview at once (tap if needed), then ask Rust to take it.
    st.native = !!tap(el);
    applyGain(el);
    if (!st.native) return;
    queue(st, async () => {
      if (st.src !== src) return;
      const ok = await call("load", st.id, { url: src });
      if (st.src !== src) return;
      st.native = ok === true;
      applyGain(el);
      // Rust refused it: the webview plays it, so its audio graph must run.
      if (!st.native && !el.paused && ctx && ctx.state === "suspended") ctx.resume().catch(() => {});
      if (st.native) {
        await call("volume", st.id, { volume: vol(el) });
        if (!el.paused) await call("play", st.id, { pos: npos(el) });
      }
    });
  }

  function send(el, op, extra) {
    const st = S.get(el);
    if (!st) return;
    queue(st, () => (st.native ? call(op, st.id, extra) : null));
  }

  /* ---- the live wallpaper video ---- */
  let wallEl = null;
  // React renders it muted (autoplay). It must be unmuted for its sound to
  // reach Web Audio (native mirror / visualiser); output is still our gain.
  function wallMute(el) {
    const needSignal = (W.on || W.viz) && taps.has(el); // never unmute outside our gain
    if (needSignal) el.dataset.lkSound = "1"; else delete el.dataset.lkSound;
    if (!el.dataset.lkCovered && needSignal && el.muted) {
      el.muted = false;
      // WebKit may pause a video unmuted without a click: retry, else wait for one.
      if (el.paused && el.dataset.lkWasPlaying === "1") el.play().catch(() => { el.muted = true; armGesture(); });
    } else if (!needSignal && !el.muted) el.muted = true;
  }
  let gestureArmed = false;
  function armGesture() {
    if (gestureArmed) return;
    gestureArmed = true;
    const go = () => {
      gestureArmed = false;
      if (ctx && ctx.state === "suspended") ctx.resume().catch(() => {});
      if (wallEl) { wallMute(wallEl); if (wallEl.paused && !wallEl.dataset.lkCovered) wallEl.play().catch(() => {}); }
    };
    window.addEventListener("pointerdown", go, { once: true, capture: true });
    window.addEventListener("keydown", go, { once: true, capture: true });
  }
  function attachWall(el) {
    if (wallEl && wallEl !== el) dropWall(wallEl);
    wallEl = el;
    el.dataset.lkWasPlaying = el.autoplay ? "1" : "0";
    attach(el);
    if (W.on || W.viz) {
      tap(el);
      wallMute(el);
      route(el);
    }
    // Already playing (autoplay started before we saw it): no "play" event will come.
    if (!el.paused) {
      const t = taps.get(el);
      if (t && t.ctx.state === "suspended") t.ctx.resume().catch(armGesture);
      startSync();
    }
  }
  function dropWall(el) {
    const st = S.get(el);
    if (st) { S.delete(el); call("unload", st.id); }
    if (wallEl === el) wallEl = null;
  }
  // React swaps the element when the wallpaper changes: stop its sound at once.
  if (window.LK && LK.dom) LK.dom.onChange(() => { if (wallEl && !wallEl.isConnected) dropWall(wallEl); });

  function applyWall() {
    try { localStorage.setItem(WKEY, JSON.stringify(W)); } catch (e) {}
    const el = wallEl;
    if (!el || !el.isConnected) return;
    if (W.on || W.viz) tap(el);
    wallMute(el);
    route(el);
    onSource(el);
    applyGain(el);
    send(el, "volume", { volume: vol(el) });
    if (W.on && !el.paused) { const t = taps.get(el); if (t && t.ctx.state === "suspended") t.ctx.resume().catch(() => {}); startSync(); }
  }
  window.__lkWallSound = {
    get: () => Object.assign({}, W),
    set(u) { Object.assign(W, u || {}); W.volume = Math.max(0, Math.min(1, Number(W.volume) || 0)); applyWall(); },
    element: () => wallEl,
  };

  function attach(el) {
    if (S.has(el)) return;
    const st = { id: "a" + ++seq, src: "", native: false, q: Promise.resolve() };
    S.set(el, st);
    el.addEventListener("loadstart", () => onSource(el));
    el.addEventListener("emptied", () => onSource(el));
    el.addEventListener("loadedmetadata", () => onSource(el));
    el.addEventListener("play", () => {
      if (isWall(el)) el.dataset.lkWasPlaying = "1";
      onSource(el);
      // The tap's graph must run for the visualiser (and for files the
      // webview still plays itself); it is suspended again when all stop.
      const t = taps.get(el);
      if (t && t.ctx.state === "suspended") t.ctx.resume().catch(() => {});
      send(el, "play", { pos: npos(el) });
      startSync();
    });
    el.addEventListener("pause", () => send(el, "pause", { pos: npos(el) }));
    el.addEventListener("ended", () => send(el, "pause", { pos: npos(el) }));
    el.addEventListener("seeked", () => {
      const st = S.get(el);
      // Our own follow-the-native-clock seek: not a user seek, don't echo it.
      if (st && st.followTo != null && Math.abs(el.currentTime - st.followTo) < 0.08) { st.followTo = null; return; }
      if (st) st.followTo = null;
      seek(el);
    });
    if (!isWall(el)) el.addEventListener("volumechange", () => send(el, "volume", { volume: vol(el) }));
    onSource(el);
  }

  /* ---- one clock: the native sound ----
   * What you hear (Rust) is the master. The page's element is muted and only
   * drives time, the visualiser and the song video, so it FOLLOWS the native
   * position (a silent seek of the muted element) instead of the other way
   * round. Rust only ever seeks on a real user seek or a resume, so the
   * audible track never jumps back and repeats.
   *   user seek → page "seeked" → seek(el) → Rust seek (coalesced)
   *   every 1 s while playing → follow(el): page follows the native position minus the
 *   Visual delay (viz-boost.js): > 0.25 s off → silent seek; 12–250 ms → playbackRate
 *   0.92–1.08 until it is within 12 ms (was: seek only past 0.15 s, 2026-12-09)
   */
  function seek(el) {
    const st = S.get(el);
    if (!st || !st.native) return;
    st.seekWanted = true;
    if (st.seeking) return;
    st.seeking = true;
    queue(st, async () => {
      while (st.seekWanted) {
        st.seekWanted = false;
        if (st.native) await call("seek", st.id, { pos: npos(el) });
      }
      st.seeking = false;
    });
    clearTimeout(st.refollow);
    st.refollow = setTimeout(() => follow(el), 700); // the page may stall while it re-buffers
  }
  async function follow(el) {
    const st = S.get(el);
    if (!st || !st.native || el.paused || el.seeking || st.seeking || st.followTo != null) return;
    const t0 = performance.now();
    const pos = await T.core.invoke("lk_audio_pos", { id: st.id }).catch(() => null);
    const rtt = (performance.now() - t0) / 1000;
    if (typeof pos !== "number" || el.paused || el.seeking || st.seeking) return;
    const d = el.duration;
    if (isFinite(d) && pos > d) return; // a looping wallpaper: Rust is mid-wrap
    // Where the page should be: the native position now (half the round trip later),
    // held back by the Visual delay so the bars and video land on what the speakers play.
    const delay = (window.lockinVizDelay ? window.lockinVizDelay() : 0) / 1000;
    const target = Math.max(0, pos + rtt / 2 - delay);
    const off = target - el.currentTime;
    if (Math.abs(off) > 0.25) { // far off: jump (silent seek of the muted copy)
      el.playbackRate = 1;
      st.followTo = target;
      try { el.currentTime = target; } catch (e) { st.followTo = null; }
      setTimeout(() => { if (st.followTo === target) st.followTo = null; }, 1500); // never swallow a later user seek
    } else if (Math.abs(off) > 0.012) {
      // close: glide in by running the silent copy up to 8% fast or slow (no seek, no stutter)
      el.playbackRate = 1 + Math.max(-0.08, Math.min(0.08, off * 1.2));
    } else if (el.playbackRate !== 1) el.playbackRate = 1;
  }

  // The sound runs Visual-delay ahead of the page's silent copy (see follow), so every
  // position handed to Rust is the page time plus that delay.
  function npos(el) {
    const p = el.currentTime + (window.lockinVizDelay ? window.lockinVizDelay() : 0) / 1000;
    return isFinite(el.duration) ? Math.min(p, Math.max(0, el.duration - 0.05)) : p;
  }

  let syncTimer = 0;
  function startSync() {
    if (syncTimer) return;
    syncTimer = setInterval(() => {
      let any = false;
      for (const [el, st] of S) {
        if (!el.isConnected) { S.delete(el); call("unload", st.id); continue; }
        if (el.paused || el.ended || (isWall(el) && !W.on && !W.viz)) continue;
        any = true;
        if (st.native) follow(el);
      }
      if (!any) {
        clearInterval(syncTimer);
        syncTimer = 0;
        // Nothing plays: let the webview's audio graph sleep (battery).
        if (ctx && ctx.state === "running") ctx.suspend().catch(() => {});
      }
    }, 1000);
  }

  const scan = (root) => {
    if (root.tagName === "AUDIO") attach(root);
    else if (root.tagName === "VIDEO" && root.classList.contains("app-wallpaper-video")) attachWall(root);
    else if (root.querySelectorAll) {
      root.querySelectorAll("audio").forEach(attach);
      root.querySelectorAll("video.app-wallpaper-video").forEach(attachWall);
    }
  };
  if (window.LK && LK.dom) LK.dom.onAdded(scan);
  const boot = () => scan(document.body || document.documentElement);
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();

  window.__lkNativeAudio = {
    resync: () => { for (const [el, st] of S) if (st.native && !el.paused) follow(el); }, // after a Visual delay change
    tap: (el) => taps.get(el), // devtools
    state: () => [...S].map(([el, st]) => ({ id: st.id, kind: isWall(el) ? "wallpaper" : "audio", muted: el.muted, native: st.native, src: st.src.slice(-48), paused: el.paused, t: el.currentTime, gain: taps.get(el) ? taps.get(el).out.gain.value : null })),
  };
})();
