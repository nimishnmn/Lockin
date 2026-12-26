//! The Lockin document shared by every front end (Tauri, GPUI).
//!
//! * [`store`]: `lockin-data.json` / `lockin-config.json`, the same files and
//!   layout the Electron build used.
//! * [`usage`]: usage segments, monthly compaction and app-rule checks.
pub mod store;
pub mod usage;
