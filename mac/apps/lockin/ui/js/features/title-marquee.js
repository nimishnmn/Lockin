/*
 * Song title in the music bar: never runs under the controls.
 * The title is clipped to its column. When it is too long, its right edge fades out;
 * it holds still for 3 s, slides left at a reading pace to show the end, holds 2 s,
 * fades back to the start and repeats. Works on scrollLeft, so React's text node is
 * never touched. Idle cost: one timer per cycle, rAF only while sliding.
 * Also used for the minimised pill. CSS: css/title-marquee.css.
 */
(() => {
  const SEL = ".global-transport-bar .lockin-transport-copy strong";
  const HOLD_START = 3000, HOLD_END = 2000, SPEED = 38; // px per second
  const state = new WeakMap();

  const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

  function stop(el) {
    const s = state.get(el);
    if (!s) return;
    clearTimeout(s.timer); cancelAnimationFrame(s.raf);
    state.delete(el);
  }

  function run(el) {
    stop(el);
    el.scrollLeft = 0;
    const over = el.scrollWidth - el.clientWidth;
    el.classList.toggle("lk-mq-over", over > 2);
    el.classList.remove("lk-mq-mid", "lk-mq-end");
    if (over <= 2 || reduced()) return;
    const s = { title: el.textContent, w: el.clientWidth, timer: 0, raf: 0 };
    state.set(el, s);
    const slide = () => {
      const dist = el.scrollWidth - el.clientWidth;
      const dur = (dist / SPEED) * 1000;
      const t0 = performance.now();
      el.classList.add("lk-mq-mid");
      const step = (now) => {
        if (!el.isConnected || state.get(el) !== s) return;
        const k = Math.min(1, (now - t0) / dur);
        const e = k < 0.5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2; // ease in-out
        el.scrollLeft = dist * e;
        if (k < 1) s.raf = requestAnimationFrame(step);
        else {
          el.classList.add("lk-mq-end");
          s.timer = setTimeout(back, HOLD_END);
        }
      };
      s.raf = requestAnimationFrame(step);
    };
    const back = () => {
      if (!el.isConnected || state.get(el) !== s) return;
      el.classList.add("lk-mq-fade");
      s.timer = setTimeout(() => {
        el.scrollLeft = 0;
        el.classList.remove("lk-mq-mid", "lk-mq-end", "lk-mq-fade");
        s.timer = setTimeout(slide, HOLD_START);
      }, 260);
    };
    s.timer = setTimeout(slide, HOLD_START);
  }

  let pending = 0;
  function scan() {
    pending = 0;
    for (const el of document.querySelectorAll(SEL)) {
      const s = state.get(el);
      if (!s || s.title !== el.textContent) run(el);
    }
  }
  const later = () => { if (!pending) pending = setTimeout(scan, 120); };

  LK.dom.onChange((recs) => {
    for (const r of recs) {
      const t = r.target.nodeType === 1 ? r.target : r.target.parentElement;
      if (t && t.closest && t.closest(".global-transport-bar")) return later();
    }
  });
  // text changes arrive as characterData, which the shared watcher does not observe
  setInterval(() => {
    for (const el of document.querySelectorAll(SEL)) {
      const s = state.get(el);
      if (s && s.title !== el.textContent) return later();
      if (!s && el.scrollWidth - el.clientWidth > 2 && !el.classList.contains("lk-mq-over")) return later();
    }
  }, 1000);
  // some features dispatch synthetic resize events: restart only when the column really changed
  window.addEventListener("resize", () => {
    for (const el of document.querySelectorAll(SEL)) { const s = state.get(el); if (s && s.w !== el.clientWidth) stop(el); }
    later();
  });
  later();
  window.lockinMarquee = { rescan: () => { for (const el of document.querySelectorAll(SEL)) stop(el); scan(); } };
})();
