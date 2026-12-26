// No macOS / WebKit context menu ("Reload", "Inspect Element"…) anywhere in Lockin.
// Runs on window in the bubble phase, i.e. after every app menu (React, bridge, song menus)
// has handled the right-click, so they still open; it only stops the OS menu.
// Text fields keep the native Cut / Copy / Paste menu.
(() => {
  window.addEventListener("contextmenu", (e) => {
    const t = e.target;
    if (t && t.closest && t.closest("input, textarea, [contenteditable=''], [contenteditable='true']")) return;
    e.preventDefault();
  });
})();
