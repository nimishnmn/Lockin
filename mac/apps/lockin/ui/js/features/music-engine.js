/* Lockin music engine: one media element plays every song (2026-12-09 rebuild).
 *
 * Before: the song played as <audio> in the webview, mirrored to a native player
 * in Rust (what you heard), with the song video as a third, muted element kept in
 * step. Three clocks: seeking or arrow keys could stall the video, and the
 * visualiser followed a silent copy, not the sound.
 *
 * Now there is ONE element, a <video class="lk-engine">, and it is the clock:
 *  - The bundle's music <audio ref={audioRef}> is swapped for it (bundle patch:
 *    the ref callback stores window.__lkEngine.adopt(node)). Every play, pause,
 *    seek, volume and arrow key in the player acts on this element directly.
 *  - A song with a video plays its video file, which has the song's sound merged
 *    in (bridge playUrl + mergeTrackAV → Rust lk_merge_av). The engine then shows
 *    itself as the wallpaper. A song without a video plays its audio file and
 *    the engine stays hidden.
 *  - The sound comes straight out of this element (no Web Audio: its tap lags
 *    ~2 s behind every seek). The visualiser (viz-cava.js) decodes the song's
 *    audio file and reads it at this element's currentTime, so bars, picture
 *    and sound share one clock.
 * Older songs with a separate video are merged once in the background.
 */
(() => {
  const eng = document.createElement("video");
  eng.className = "app-wallpaper lk-song-video lk-engine";
  eng.playsInline = true;
  eng.preload = "auto";
  eng.crossOrigin = "anonymous"; // served by the local media server (CORS): canvas sampling stays allowed
  eng.disablePictureInPicture = true;
  eng.setAttribute("aria-hidden", "true");
  eng.setAttribute("playsinline", "");

  // ── place it in the shell, under the panels, like the wallpaper ──
  function place() {
    const shell = document.querySelector(".app-shell");
    if (!shell) return;
    if (eng.parentNode !== shell) {
      const backdrop = shell.querySelector(":scope > .app-backdrop");
      backdrop ? shell.insertBefore(eng, backdrop) : shell.prepend(eng);
    }
    if (eng.classList.contains("is-on") && !shell.classList.contains("lk-song-wall")) cover(true);
  }

  // ── show as the wallpaper while the current song has a picture ──
  function cover(on) {
    const shell = document.querySelector(".app-shell");
    if (shell) shell.classList.toggle("lk-song-wall", on);
    for (const v of document.querySelectorAll(".app-wallpaper-video")) {
      if (on) { if (!v.dataset.lkCovered) { v.dataset.lkCovered = "1"; v.pause(); } }
      else if (v.dataset.lkCovered) {
        delete v.dataset.lkCovered;
        if (!window.__lkHidden && window.__lkPower !== "saver") v.play().catch(() => {});
      }
    }
  }
  const videoOff = () => localStorage.getItem("lockin-song-video") === "off";
  function showIfVideo() {
    const pic = !videoOff() && eng.videoWidth > 0 && eng.readyState >= 2;
    eng.classList.toggle("is-on", pic);
    cover(pic);
  }
  eng.addEventListener("loadeddata", showIfVideo);
  eng.addEventListener("resize", showIfVideo);
  eng.addEventListener("emptied", () => { eng.classList.remove("is-on"); cover(false); });
  eng.addEventListener("loadstart", () => { // a song without a picture: hide at once
    const t = window.LK && LK.track ? LK.track(eng.dataset.trackId) : null;
    if (!t || !t.videoHasAudio) { eng.classList.remove("is-on"); cover(false); }
  });
  // ── sound: straight from this element (2026-12-09, second pass) ──
  // It used to go through a Web Audio tap so the visualiser could listen. WebKit's
  // tap keeps playing the old sound for ~2 s after every seek (measured in a real
  // WKWebView), so the element now plays on its own: volume, mute and seeks are
  // the browser's own and instant. The visualiser decodes the song's audio file
  // and reads it at this element's currentTime instead (viz-cava.js).
  eng.volume = 1; eng.muted = false;
  // ── loudness curve (2026-12-10) ──
  // Ears hear loudness logarithmically, so a linear slider puts all the useful range
  // in its first few percent (Nimish listened at 4 %). The slider value stays as it
  // is (reads back unchanged); what the speakers get is slider³, the usual audio
  // taper: 34 % on the slider = the old 4 %, 100 % = full.
  {
    const desc = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "volume");
    let slider = 1;
    Object.defineProperty(eng, "volume", {
      configurable: true,
      get() { return slider; },
      set(v) { slider = Math.max(0, Math.min(1, Number(v) || 0)); desc.set.call(eng, slider * slider * slider); },
    });
    eng.volume = 1;
  }

  // ── end of a song (2026-12-10) ──
  // Loop modes (Settings in the Playlists card): Off = stop after this song, Playlist = next
  // song and wrap round, Repeat = this song again, Shuffle = a random other song.
  // The bundle handles them on "ended" by setting the next track and isPlaying. When the next
  // track is the SAME song (Repeat, or a playlist of one) nothing in its state changes, so it
  // never restarted: restart it here. The song's last video frame is never left on screen:
  // the picture hides on "ended" (live wallpaper back) and shows again when playback starts.
  eng.addEventListener("ended", () => {
    eng.classList.remove("is-on"); cover(false);
    const st = window.__lkAudioState && window.__lkAudioState();
    const id = st && st.activeTrackId, src = eng.currentSrc, rev0 = window.__lkAudioRev || 0;
    let tries = 0;
    const check = () => {
      // wait until the bundle has written its decision (next track / stop)
      if ((window.__lkAudioRev || 0) === rev0) { if (++tries < 20) setTimeout(check, 50); return; }
      const a = window.__lkAudioState && window.__lkAudioState();
      if (a && a.isPlaying && a.activeTrackId === id && eng.currentSrc === src && (eng.ended || eng.paused)) {
        eng.currentTime = 0;
        eng.play().catch(() => {});
      }
    };
    setTimeout(check, 30);
  });
  eng.addEventListener("playing", () => { if (eng.readyState >= 2 && eng.videoWidth > 0) showIfVideo(); });

  window.__lkEngine = {
    el: eng,
    // bundle: <audio ref={n => audioRef.current = __lkEngine.adopt(n)}>
    adopt(node) { place(); return eng; },
    state: () => ({ vol: eng.volume, mute: eng.muted, src: (eng.currentSrc || "").slice(-60), t: +eng.currentTime.toFixed(2), d: eng.duration, paused: eng.paused, video: eng.videoWidth + "x" + eng.videoHeight, track: eng.dataset.trackId }),
  };

  if (window.LK && LK.dom) LK.dom.onChange(() => { if (eng.parentNode !== document.querySelector(".app-shell")) place(); });
  // ── × on the music bar (2026-12-10): stop the song, hide the bar, fade the song's
  // video out to the live wallpaper. The bar returns when a song is played again.
  const PC = "lockin-player-closed";
  const rootEl = document.documentElement;
  if (localStorage.getItem(PC) === "1") rootEl.classList.add("lk-player-closed");
  async function closeMusic() {
    rootEl.classList.add("lk-player-closed"); // bar slides away (song-media.css)
    localStorage.setItem(PC, "1");
    eng.classList.remove("is-on"); // .6 s opacity fade over the wallpaper
    cover(false);                  // live wallpaper underneath plays again
    try { eng.pause(); } catch (_) {}
    const api = window.lockin;
    if (api && api.updateAudio) await api.updateAudio({ isPlaying: false });
  }
  // playing anything again brings the bar back
  eng.addEventListener("play", () => {
    if (!rootEl.classList.contains("lk-player-closed")) return;
    rootEl.classList.remove("lk-player-closed");
    localStorage.removeItem(PC);
  });
  window.__lkCloseMusic = closeMusic;

  // Battery Saver: the song switches to its sound-only file (same position, same
  // play state), so no video is decoded; leaving Saver switches back to the video.
  // Battery saver usually means macOS Low Power Mode, where WebKit refuses play()
  // unless it is called inside the click. So play() is called right here, in the
  // same click as the battery button, and the file opens at the old position
  // (#t= media fragment) instead of seeking after it loads (2026-12-11).
  function resyncSource() {
    const st = window.__lkAudioState && window.__lkAudioState();
    const t = st && st.tracks && st.tracks.find((x) => x.id === st.activeTrackId);
    if (!t || !window.__lkPlayUrl || !eng.currentSrc) return;
    const want = window.__lkPlayUrl(t);
    const base = (u) => (u || "").split("#")[0];
    if (!want || base(want) === base(eng.currentSrc) || base(want) === base(eng.getAttribute("src"))) return;
    const at = eng.currentTime, playing = !eng.paused;
    eng.classList.remove("is-on"); cover(false);
    eng.src = want + (at > 0.05 ? "#t=" + at.toFixed(2) : "");
    if (playing) {
      const p = eng.play();
      if (p && p.catch) p.catch(() => {});
    }
    eng.addEventListener("loadedmetadata", () => {
      if (Math.abs(eng.currentTime - at) > 0.4) { try { eng.currentTime = at; } catch (_) {} }
      if (playing && eng.paused) eng.play().catch(() => {});
    }, { once: true });
  }
  window.addEventListener("lockin-power", resyncSource);

  // ── Song video on / off (2026-12-10) ──
  // Off: songs play their sound-only file, the live wallpaper stays and the
  // visualiser runs over it. A film button on the music bar switches it.
  function setSongVideo(on) {
    if (on) localStorage.removeItem("lockin-song-video"); else localStorage.setItem("lockin-song-video", "off");
    document.documentElement.classList.toggle("lk-song-video-off", !on);
    if (!on) { eng.classList.remove("is-on"); cover(false); }
    resyncSource();
    paintVideoBtns();
  }
  window.lockinSongVideo = setSongVideo;
  document.documentElement.classList.toggle("lk-song-video-off", videoOff());
  const FILM = (on) => `<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="6" width="14" height="12" rx="2"/><path d="m16 10 6-3v10l-6-3"/>${on ? "" : '<path d="M2 2l20 20"/>'}</svg>`;
  function paintVideoBtns() {
    for (const b of document.querySelectorAll(".lk-transport-video")) {
      const on = !videoOff();
      b.innerHTML = FILM(on);
      b.setAttribute("aria-pressed", on ? "true" : "false");
      b.title = on ? "Song video: on (click to keep the live wallpaper)" : "Song video: off (click to show the song's video)";
    }
  }
  const X = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  function addClose() {
    for (const bar of document.querySelectorAll(".global-transport-bar")) {
      if (bar.querySelector(":scope > .lk-transport-close")) continue;
      const b = document.createElement("button");
      b.type = "button"; b.className = "lk-transport-close"; b.innerHTML = X;
      b.setAttribute("aria-label", "Close music player"); b.title = "Close player (stops the music)";
      b.addEventListener("click", (e) => { e.stopPropagation(); closeMusic(); });
      bar.appendChild(b);
      const v = document.createElement("button");
      v.type = "button"; v.className = "lk-transport-video";
      v.setAttribute("aria-label", "Song video on or off");
      v.addEventListener("click", (e) => { e.stopPropagation(); setSongVideo(videoOff()); });
      bar.appendChild(v);
      paintVideoBtns();
    }
  }
  if (window.LK && LK.dom) LK.dom.onChange(addClose);

  // merge older songs' separate videos once, a few seconds after start
  setTimeout(() => { if (window.lockin && window.lockin.mergeAllTrackAV) window.lockin.mergeAllTrackAV(); }, 5000);
})();
