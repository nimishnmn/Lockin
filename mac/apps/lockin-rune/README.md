# Lockin 5

Lockin rebuilt as a native app for Mac, Windows and Android on [Rune](https://github.com/anomalyco/rune), drawn on the GPU. No web view.

```
src/state.rs     everything the app knows and does
src/ui/          pages, settings, menus, windows
src/viz.rs       the visualiser: 16 presets
src/beats.rs     beat engines: Hits, Drums, Pulse, Voice
src/theme.rs     28 themes
src/svc/         sound, tracking, backups, YouTube import
src/os/          what differs between Mac, Windows and Android
android/         the Android wrapper: manifest, icons, Kotlin
```

## Build

- Mac: `./bundle.sh` → `dist/Lockin.app`
- Windows (from a Mac, with mingw-w64): `CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --release --target x86_64-pc-windows-gnu` → `target/x86_64-pc-windows-gnu/release/lockin.exe`
- Android: `./apk.sh` → `dist/Lockin.apk`. Needs the Android SDK and NDK, Java 21 and Kotlin (paths are at the top of the script), and `android/parts/`, which is not in this repository: unzip `android-parts.zip` from the [5.3.0 release](https://github.com/nimishnmn/Lockin/releases/tag/v5.3.0) into `android/`. An update only installs over an older copy when it is signed with the same key.

Tests: `cargo test`.
Rune is fetched from GitHub at a pinned commit. `LOCKIN2_HOME=<folder>` runs the app on a test copy of its data.

Data lives in `~/Documents/Lockin 2 data` (the app's trial name). On first launch it copies an older
Lockin's data from `~/Documents/lockin data`, which it only reads.
