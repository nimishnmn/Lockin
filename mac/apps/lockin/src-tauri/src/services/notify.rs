//! System notifications that can never crash the app.
//!
//! tauri-plugin-notification shows each notice from a tokio worker through
//! the deprecated NSUserNotificationCenter with no exception guard; when macOS
//! throws there, Rust aborts with "panic in a function that cannot unwind"
//! (Lockin's crashes on 2026-12-09). Here the notice is shown by a separate
//! `osascript` process instead: if it fails, only that process fails.
//! Title and body are passed as arguments, never pasted into the script.

use std::process::{Command, Stdio};

pub fn show(title: &str, body: &str) {
    let (title, body) = (title.to_string(), body.to_string());
    std::thread::spawn(move || {
        let _ = Command::new("/usr/bin/osascript")
            .args(["-e", "on run argv", "-e", "display notification (item 2 of argv) with title (item 1 of argv)", "-e", "end run"])
            .arg(title)
            .arg(body)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}
