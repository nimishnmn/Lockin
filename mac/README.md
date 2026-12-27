# Lockin (Rust)

A focus app for macOS, Windows and Android: goals, tasks, calendar, app tracking with Lock-in mode
(blocks distracting apps), timers, a music player with visualisers, live
wallpapers, daily backups. Version 5 is a native app drawn on the GPU; version 4
was a Tauri 2 shell around the original lockin' React interface.

```
apps/lockin-rune/     Lockin 5, the current app: Mac, Windows, Android (see its README)
apps/lockin/          Lockin 4, the Tauri app
  src-tauri/src/      Rust: commands/ · app/ · services/ · state.rs
  ui/                 webview: React bundle + bridge + feature layers (see ui/README.md)
apps/lockin-gpui/     experimental native GPUI rebuild (paused)
crates/lockin-core/   frontmost app + window title (macOS)
crates/lockin-data/   document store, usage history
```

## Build

```bash
# Lockin 5
cd apps/lockin-rune && ./bundle.sh      # → dist/Lockin.app

# Lockin 4
cd apps/lockin/src-tauri
npx tauri build --bundles app
# → target/release/bundle/macos/Lockin.app
```

Optional: `yt-dlp` and `ffmpeg` (Homebrew) for "paste a YouTube link".

Tests: `cargo test --workspace --exclude lockin-gpui` (network tests: add `-- --ignored`).
