//! Native music output (see `services/audio.rs`): the webview mirrors its
//! `<audio>` elements here so the sound plays in Lockin's own process on the
//! system's default output device.

use crate::services::audio::{self as engine, Cmd};
use crate::state::AppState;
use tauri::State;

/// `op`: load | play | pause | seek | sync | volume | unload.
/// `load` returns false when the URL is not a local file inside the storage
/// folder; the webview then keeps playing that element itself.
#[tauri::command]
pub fn lk_audio(state: State<'_, AppState>, op: String, id: String, url: Option<String>, pos: Option<f64>, volume: Option<f64>) -> bool {
    if id.is_empty() || id.len() > 64 {
        return false;
    }
    let pos = pos.filter(|p| p.is_finite()).unwrap_or(0.0);
    match op.as_str() {
        "load" => {
            let Some(path) = url.as_deref().and_then(engine::asset_url_to_path) else { return false };
            let root = state.store.lock().unwrap().assets_dir();
            let (Ok(path), Ok(root)) = (path.canonicalize(), root.canonicalize()) else { return false };
            if !path.starts_with(&root) || !path.is_file() || !engine::can_decode(&path) {
                return false;
            }
            engine::send(Cmd::Load { id, path });
        }
        "play" => engine::send(Cmd::Play { id, pos }),
        "pause" => engine::send(Cmd::Pause { id, pos }),
        "seek" => engine::send(Cmd::Seek { id, pos }),
        "sync" => engine::send(Cmd::Sync { id, pos }),
        "volume" => engine::send(Cmd::Volume { id, volume: volume.unwrap_or(1.0) as f32 }),
        "unload" => engine::send(Cmd::Unload { id }),
        _ => return false,
    }
    true
}

/// The native position of an element's sound, so the page can follow it.
#[tauri::command]
pub fn lk_audio_pos(id: String) -> Option<f64> {
    if id.is_empty() || id.len() > 64 {
        return None;
    }
    engine::position(id)
}
