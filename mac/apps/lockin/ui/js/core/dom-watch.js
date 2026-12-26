/* One shared DOM watcher for every UI add-on.
 *
 * The add-ons (wallpaper video, text motion, panels, settings, YouTube box…)
 * all need to react when React mounts new nodes. Instead of each file
 * running its own page-wide MutationObserver, they subscribe here:
 *
 *   LK.dom.onAdded(el => …)   called once per added element (before paint)
 *   LK.dom.onChange(recs => …) called once per mutation batch
 *
 * Both return an unsubscribe function. Callbacks run inside the observer
 * callback (a microtask), so work that must land before the next paint can.
 */
(() => {
  const addedSubs = new Set();
  const changeSubs = new Set();
  const safe = (fn, arg) => { try { fn(arg); } catch (e) { console.error("[lk.dom]", e); } };

  const observer = new MutationObserver((records) => {
    if (addedSubs.size) {
      for (const r of records) {
        for (const n of r.addedNodes) {
          if (n.nodeType === 1) for (const fn of addedSubs) safe(fn, n);
        }
      }
    }
    for (const fn of changeSubs) safe(fn, records);
  });
  observer.observe(document.documentElement, { childList: true, subtree: true });

  const LK = (window.LK = window.LK || {});
  LK.dom = {
    onAdded(fn) { addedSubs.add(fn); return () => addedSubs.delete(fn); },
    onChange(fn) { changeSubs.add(fn); return () => changeSubs.delete(fn); },
  };
})();
