//! What each system does its own way. Mac, Windows and Android each fill in the same few functions,
//! so the rest of the app is the same everywhere.

#[cfg(target_os = "macos")] #[path = "mac.rs"] mod imp;
#[cfg(windows)] #[path = "windows.rs"] mod imp;
#[cfg(target_os = "android")] #[path = "android.rs"] mod imp;
#[cfg(not(target_os = "macos"))] mod media;
#[cfg(not(target_os = "macos"))] mod tones;
pub use imp::*;

pub const MAC: bool = cfg!(target_os = "macos");
pub const WINDOWS: bool = cfg!(windows);
pub const PHONE: bool = cfg!(target_os = "android");
/// Whether to lay the app out for a phone. `LOCKIN2_PHONE` shows it that way on a computer, for pictures and tests.
pub fn phone() -> bool { static P: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); PHONE || *P.get_or_init(|| std::env::var_os("LOCKIN2_PHONE").is_some()) }
/// The name of the main shortcut key, and how the system's own things are called.
pub const CMD: &str = if MAC { "⌘" } else { "Ctrl " };
pub const HERE: &str = if MAC { "On this Mac" } else if WINDOWS { "On this PC" } else { "On this phone" };
pub const SHOW_FILE: &str = if MAC { "Show in Finder" } else { "Show in File Explorer" };

/// A program that works in the background, without a window of its own.
pub fn quiet(bin: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)] let mut c = std::process::Command::new(bin);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    c
}
pub fn home() -> std::path::PathBuf { std::path::PathBuf::from(std::env::var_os(if WINDOWS { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|| std::env::temp_dir().into())) }

// what only a phone has
#[cfg(not(target_os = "android"))] mod none {
    pub fn ask_notices() {}
    pub fn alarm(_: i64) {}
    pub fn media(_: &str, _: &str, _: &str, _: bool, _: f64, _: f64) {}
    pub fn media_off() {}
    pub fn fetching(_: bool) {}
    pub fn usage(_: i64) -> Option<(i64, Vec<(i64, i64, String)>)> { None }
}
#[cfg(not(target_os = "android"))] pub use none::*;
