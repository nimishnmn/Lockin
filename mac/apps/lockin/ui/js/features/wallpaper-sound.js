/* Settings › Appearance, under the wallpaper drop zone:
 *   Wallpaper sound  [toggle]   volume slider
 *   Visualiser reacts to wallpaper  [toggle]
 * The sound itself is handled by native-audio.js (window.__lkWallSound), which
 * plays the live wallpaper's audio natively like the music. Stored per device
 * in localStorage ("lockin-wallpaper-sound").
 */
(() => {
  const WS = () => window.__lkWallSound;
  const box = document.createElement("div");
  box.className = "lk-ws";
  box.innerHTML = `
    <div class="switch-row">
      <div class="lk-ws-title"><span>Wallpaper sound</span><small class="lk-ws-note">Plays a live wallpaper's audio</small></div>
      <button type="button" class="toggle lk-ws-on" aria-label="Wallpaper sound"><i></i></button>
    </div>
    <label class="lk-ws-vol"><span>Volume</span><input type="range" min="0" max="100" step="1" class="lk-ws-range" aria-label="Wallpaper volume"><output></output></label>
    <div class="switch-row">
      <div class="lk-ws-title"><span>Visualiser reacts to wallpaper</span><small>The bars also move to the wallpaper's sound</small></div>
      <button type="button" class="toggle lk-ws-viz" aria-label="Visualiser reacts to wallpaper sound"><i></i></button>
    </div>`;
  const $ = (s) => box.querySelector(s);
  // The Settings tile around it must not react to clicks or drags here.
  box.addEventListener("click", (e) => e.stopPropagation());
  box.addEventListener("pointerdown", (e) => e.stopPropagation());

  function render() {
    const w = WS() && WS().get();
    if (!w) return;
    $(".lk-ws-on").classList.toggle("on", w.on);
    $(".lk-ws-viz").classList.toggle("on", w.viz);
    box.classList.toggle("is-off", !w.on);
    const v = Math.round(w.volume * 100);
    if (document.activeElement !== $(".lk-ws-range")) $(".lk-ws-range").value = String(v);
    $(".lk-ws-vol output").textContent = v + "%";
    const video = document.querySelector(".app-wallpaper-video");
    $(".lk-ws-note").textContent = video ? "Plays the live wallpaper's audio" : "Only video wallpapers have sound";
  }
  $(".lk-ws-on").onclick = () => { const w = WS().get(); WS().set({ on: !w.on }); render(); };
  $(".lk-ws-viz").onclick = () => { const w = WS().get(); WS().set({ viz: !w.viz }); render(); };
  $(".lk-ws-range").addEventListener("input", (e) => { WS().set({ volume: Number(e.target.value) / 100 }); render(); });

  let queued = false;
  function mount() {
    queued = false;
    if (!WS()) return;
    const zone = [...document.querySelectorAll(".appearance-section .wallpaper-dropzone, .wallpaper-dropzone")].find((z) => z.offsetParent !== null);
    if (!zone) return;
    if (box.previousElementSibling !== zone) { zone.after(box); render(); }
  }
  LK.dom.onChange(() => { if (!queued) { queued = true; requestAnimationFrame(mount); } });
  window.lockinWallSound = { render };
})();
