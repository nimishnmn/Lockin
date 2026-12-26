//! Shared, dependency-light building blocks for the Lockin apps.
//!
//! * [`active`] — which app (and window title) is in front right now.
//!   Uses `NSWorkspace` + the Accessibility API directly, so a sample costs
//!   microseconds and never spawns a process (the Electron build ran an
//!   `osascript` child process for every sample, up to twice a second).

pub mod active;

pub use active::{accessibility_trusted, frontmost, ActiveApp};
