/* Tools › Timer panel: presets inside the clock panel, and a layout that fits any panel size.
 *
 * - The preset buttons (React's .lockin-preset-panel) are shown inside the Timer panel as a
 *   copy (.lk-timer-presets). Every click on the copy clicks the same button in React's own
 *   (hidden) preset panel, so adding, removing and picking presets work exactly as before.
 *   The copy is rebuilt whenever React changes its presets. React's nodes are never moved.
 * - dynamic-panels.js treats the preset panel as "merged" (not a panel of its own).
 * - css/timer-panel.css sizes the clock from the panel's own size (container query units):
 *   tall panel = title, clock, buttons, presets in a column; wide panel = buttons and presets
 *   on the left, clock on the right. The panel never scrolls.
 */
(() => {
  let src = null, copy = null, mo = null, ro = null, watched = null;
  // the panel's own layout switches on its shape (a CSS container can't restyle itself)
  function shape(el) {
    const r = el.getBoundingClientRect();
    const v = r.width >= r.height * 1.33 ? "wide" : "tall";
    if (el.dataset.lkShape !== v) el.dataset.lkShape = v;
    el.toggleAttribute("data-lk-short", r.height < 260);
  }
  function sync() {
    if (!src || !copy) return;
    const html = src.innerHTML;
    if (copy._html === html) return;
    copy._html = html;
    copy.innerHTML = html;
  }
  function mount() {
    const focus = document.querySelector(".lockin-layout > .lockin-focus-panel");
    const grid = document.querySelector(".lockin-layout > .lockin-preset-panel .lockin-preset-grid");
    if (!focus || !grid) return;
    if (watched !== focus) {
      if (ro) ro.disconnect();
      ro = new ResizeObserver(() => shape(focus));
      ro.observe(focus); watched = focus; shape(focus);
    }
    if (src === grid && copy && copy.isConnected && copy.parentNode === focus) return sync();
    if (mo) mo.disconnect();
    src = grid;
    if (copy && copy.isConnected) copy.remove();
    copy = document.createElement("div");
    copy.className = "lockin-preset-grid lk-timer-presets";
    focus.appendChild(copy);
    focus.closest(".lockin-layout").setAttribute("data-lk-presets-in", "");
    copy.addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (!b) return;
      const i = [...copy.querySelectorAll("button")].indexOf(b);
      const real = src.querySelectorAll("button")[i];
      if (real) real.click();
    });
    copy._html = null;
    sync();
    mo = new MutationObserver(sync); // only the small preset grid, not the page
    mo.observe(grid, { subtree: true, childList: true, attributes: true, characterData: true });
  }
  let q = false;
  const queue = () => { if (!q) { q = true; requestAnimationFrame(() => { q = false; mount(); }); } };
  LK.dom.onAdded((n) => { if (n.matches(".workspace-view, .data-panel, .lockin-preset-grid, .lockin-layout") || n.querySelector(".lockin-focus-panel")) queue(); });
  queue();
})();
