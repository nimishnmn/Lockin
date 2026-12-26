# Lockin 5

Lockin rebuilt as a native Mac app on [Rune](https://github.com/anomalyco/rune), drawn on the GPU. No web view.

```
src/state.rs     everything the app knows and does
src/ui/          pages, settings, menus, windows
src/viz.rs       the visualiser: 16 presets
src/beats.rs     beat engines: Hits, Drums, Pulse, Voice
src/theme.rs     28 themes
src/svc/         sound, tracking, backups, YouTube import
```

Build: `./bundle.sh` → `dist/Lockin.app`. Tests: `cargo test`.
Rune is fetched from GitHub at a pinned commit. `LOCKIN2_HOME=<folder>` runs the app on a test copy of its data.

Data lives in `~/Documents/Lockin 2 data` (the app's trial name). On first launch it copies an older
Lockin's data from `~/Documents/lockin data`, which it only reads.
