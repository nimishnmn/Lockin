/* lockin' menus: every dropdown uses the goal right-click menu look.
 *
 * Native <select> elements open the plain macOS menu. This script stops that
 * popup and opens the app's own menu instead (same .context-menu look as the
 * goal right-click menu), with a check mark on the current choice. Picking an
 * item sets the select's value and fires input + change, so React and the
 * rest of the app see a normal change. Keyboard: ↑ ↓ to move, Enter or Space
 * to pick, Esc to close, letters jump to the next matching item.
 */
(function () {
  "use strict";
  const CHECK = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>';
  const setValue = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set;
  let open = null; // { sel, menu, close }

  const usable = (sel) => sel instanceof HTMLSelectElement && !sel.multiple && !(sel.size > 1) && !sel.disabled && !sel.closest("[data-lk-native-select]");

  function close(restoreFocus) {
    if (!open) return;
    const { sel, menu } = open;
    open = null;
    menu.classList.add("lk-select-out");
    setTimeout(() => menu.remove(), 140);
    sel.classList.remove("lk-select-open");
    document.removeEventListener("pointerdown", outside, true);
    document.removeEventListener("keydown", onKey, true);
    window.removeEventListener("scroll", onScroll, true);
    window.removeEventListener("resize", onResize);
    if (restoreFocus) try { sel.focus({ preventScroll: true }); } catch (e) {}
  }
  const outside = (e) => { if (open && !open.menu.contains(e.target) && e.target !== open.sel) close(false); };
  const onScroll = (e) => { if (open && !open.menu.contains(e.target)) close(false); };
  const onResize = () => close(false);

  function pick(sel, value) {
    if (sel.value !== value) {
      setValue.call(sel, value);
      sel.dispatchEvent(new Event("input", { bubbles: true }));
      sel.dispatchEvent(new Event("change", { bubbles: true }));
    }
  }

  function items() { return open ? [...open.menu.querySelectorAll("button:not(:disabled)")] : []; }
  function focusItem(b) { if (b) { b.focus({ preventScroll: true }); b.scrollIntoView({ block: "nearest" }); } }

  function onKey(e) {
    if (!open) return;
    const list = items();
    const i = list.indexOf(document.activeElement);
    if (e.key === "Escape" || e.key === "Tab") { e.preventDefault(); e.stopPropagation(); close(true); return; }
    if (e.key === "ArrowDown") { e.preventDefault(); focusItem(list[Math.min(list.length - 1, i + 1)] || list[0]); return; }
    if (e.key === "ArrowUp") { e.preventDefault(); focusItem(list[Math.max(0, i - 1)] || list[list.length - 1]); return; }
    if (e.key === "Home") { e.preventDefault(); focusItem(list[0]); return; }
    if (e.key === "End") { e.preventDefault(); focusItem(list[list.length - 1]); return; }
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault(); e.stopPropagation();
      const b = list[i];
      if (b) b.click();
      return;
    }
    if (e.key.length === 1 && !e.metaKey && !e.ctrlKey && !e.altKey) {
      const k = e.key.toLowerCase();
      const order = list.slice(i + 1).concat(list.slice(0, i + 1));
      focusItem(order.find((b) => b.textContent.trim().toLowerCase().startsWith(k)));
    }
  }

  function openFor(sel) {
    if (open && open.sel === sel) return close(true);
    close(false);
    const menu = document.createElement("div");
    menu.className = "context-menu project-context-menu lk-select-menu";
    menu.setAttribute("role", "listbox");
    let html = "";
    for (const node of sel.children) {
      if (node.tagName === "OPTGROUP") {
        html += `<div class="lk-select-group">${esc(node.label)}</div>`;
        for (const o of node.children) html += row(o, sel);
      } else if (node.tagName === "OPTION" && !node.hidden) html += row(node, sel);
    }
    menu.innerHTML = html;
    (sel.closest(".app-shell") || document.querySelector(".app-shell") || document.body).appendChild(menu);
    // place: under the select, at least as wide, flipped up if there's no room
    const r = sel.getBoundingClientRect();
    menu.style.minWidth = Math.max(148, Math.round(r.width)) + "px";
    const m = menu.getBoundingClientRect();
    const below = window.innerHeight - r.bottom - 10, above = r.top - 10;
    const up = m.height > below && above > below;
    const maxH = Math.max(120, (up ? above : below) - 4);
    menu.style.maxHeight = maxH + "px";
    const h = Math.min(m.height, maxH);
    menu.style.left = Math.round(Math.max(8, Math.min(r.left, window.innerWidth - m.width - 8))) + "px";
    menu.style.top = Math.round(up ? r.top - h - 6 : r.bottom + 6) + "px";
    menu.style.transformOrigin = up ? "bottom left" : "top left";
    menu.addEventListener("click", (e) => {
      const b = e.target.closest("button[data-i]");
      if (!b || b.disabled) return;
      pick(sel, sel.options[Number(b.dataset.i)].value);
      close(true);
    });
    menu.addEventListener("pointermove", (e) => { const b = e.target.closest("button:not(:disabled)"); if (b && document.activeElement !== b) b.focus({ preventScroll: true }); });
    sel.classList.add("lk-select-open");
    open = { sel, menu };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", onKey, true);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", onResize);
    focusItem(menu.querySelector("button.is-active") || items()[0]);
  }
  function esc(s) { return String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c])); }
  function row(o, sel) {
    const on = o.selected;
    return `<button type="button" role="option" data-i="${o.index}" aria-selected="${on}"${o.disabled ? " disabled" : ""}${on ? ' class="is-active"' : ""}>${on ? CHECK : "<span></span>"}<span class="lk-select-label">${esc(o.textContent)}</span></button>`;
  }

  // Native popup opens on mousedown; stop it and open ours.
  document.addEventListener("mousedown", (e) => {
    const sel = e.target.closest && e.target.closest("select");
    if (!usable(sel) || e.button !== 0) return;
    e.preventDefault();
    try { sel.focus({ preventScroll: true }); } catch (err) {}
    openFor(sel);
  }, true);
  document.addEventListener("keydown", (e) => {
    if (open) return;
    const sel = document.activeElement;
    if (!usable(sel)) return;
    if (e.key === " " || e.key === "Enter" || e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      openFor(sel);
    }
  }, true);
  window.lockinCloseSelect = () => close(false);
})();
