# Lockin (Rust)

A focus app for macOS: goals, tasks, calendar, app tracking with Lock-in mode
(blocks distracting apps), timers, a music player with visualisers, live
wallpapers, daily backups. Tauri 2 shell in Rust around the original lockin'
React interface.

```
apps/lockin/          the app
  src-tauri/src/      Rust: commands/ · app/ · services/ · state.rs
  ui/                 webview: React bundle + bridge + feature layers (see ui/README.md)
apps/lockin-gpui/     experimental native GPUI rebuild (paused)
crates/lockin-core/   frontmost app + window title (macOS)
crates/lockin-data/   document store, usage history
```

## Build

```bash
cd apps/lockin/src-tauri
npx tauri build --bundles app
# → target/release/bundle/macos/Lockin.app
```

Optional: `yt-dlp` and `ffmpeg` (Homebrew) for "paste a YouTube link".

Tests: `cargo test --workspace --exclude lockin-gpui` (network tests: add `-- --ignored`).
