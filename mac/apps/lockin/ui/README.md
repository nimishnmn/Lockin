# Lockin UI

The webview runs the original lockin' React app (prebuilt, in `assets/`) with
a bridge to Rust and a set of feature layers on top. Rust lives in
`../src-tauri/src` (`commands/`, `app/`, `services/`).

```
ui/
├── index.html                load order: core → features → React bundle → CSS
├── assets/                   the React app (minified bundle + its CSS)
├── fonts/                    Space Grotesk, Plus Jakarta Sans, JetBrains Mono
├── js/
│   ├── core/dom-watch.js     ONE MutationObserver shared by every layer (LK.dom)
│   ├── bridge.js             window.lockin API ⇄ Rust commands, state, window behaviour
│   └── features/
│       ├── visualizer.js     extra visualiser styles + Beat / Trap reactions
│       ├── calendar.js       Month / Week calendar maths
│       ├── menus.js          themed menus for every <select>
│       ├── no-native-menu.js blocks the OS right-click menu (Reload…) everywhere except text fields
│       ├── timer-panel.js    Tools › Timer: presets inside the clock panel, layout by panel shape (css/timer-panel.css)
│       ├── dynamic-panels.js grid edit mode (PAGES registry: one entry per page), power modes, proximity
│       ├── settings-panels.js Settings as panels in a centred window
│       ├── native-audio.js   music, bell, alert + wallpaper sound played natively (Rust)
│       ├── youtube-import.js paste a YouTube link → Audio / Audio + video popup (yt-dlp), yt-dlp updates
│       ├── song-media.js     song covers, song right-click menu, song video as the wallpaper
│       ├── wallpaper-sound.js Settings › Appearance: wallpaper sound, volume, visualiser source
│       ├── trap-controls.js  ring presets (Trap, Radial): centre picture + cropper, Place on screen; Trap sliders
│       ├── viz-color.js      visualiser colour modes Glass and Wallpaper (end-of-frame recolour hook)
│       ├── gui-scale.js      GUI scale: native page zoom = fit-to-window × your scale (Appearance, ⌘ + / − / 0)
│       ├── glass-ui.js       Interface style Solid / Glass (+ tint, edge light) → css/theme-glass.css
│       └── auto-backup.js    daily backup scheduler + Settings block
└── css/                      one stylesheet per layer (theme-studio.css = the skin)
```

## Rules for new code

- **No page-wide observers.** Subscribe with `LK.dom.onAdded(el => …)` or
  `LK.dom.onChange(records => …)` from `js/core/dom-watch.js`.
- **Nothing runs while idle.** No `setInterval` / endless `requestAnimationFrame`
  / infinite CSS animation unless something visible is changing; tick on the
  real change (e.g. whole seconds for a countdown, not every frame).
- **Background bookkeeping uses `commitQuiet`** (bridge): saved at the autosave
  pace, no tray rebuild. User edits use `commit` (saved within ~1 s).
- **Patches to the React bundle** are exact string replacements made with a
  script that asserts each match is unique; keep a copy in `../ui-backups/`
  before patching.
- Talk to Rust only through `window.lockin` (bridge) or `invoke("lk_…")` in the bridge.
