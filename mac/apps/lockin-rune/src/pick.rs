//! Choosing files. A computer gives a place on the disk; a phone gives the file's contents,
//! which are first copied into the app's own temporary folder, so everything after works the same.
use crate::state::{S, job};
use rune::{FileDialogOptions, Tx};
use std::path::{Path, PathBuf};

#[cfg(target_os = "android")]
fn keep(h: &rune::FileHandle, i: usize) -> Result<PathBuf, String> {
    let dir = crate::os::cache().join("picked").join(format!("{i}"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = h.name().replace(['/', '\0'], "-");
    let p = dir.join(if name.is_empty() { "file".into() } else { name });
    let mut to = std::fs::File::create(&p).map_err(|e| e.to_string())?;
    std::io::copy(&mut h.reader().map_err(|e| e.to_string())?, &mut to).map_err(|e| format!("That file could not be read: {e}"))?;
    Ok(p)
}
#[cfg(target_os = "android")]
pub fn many(tx: &mut Tx, o: FileDialogOptions, f: impl FnOnce(&mut S, Vec<PathBuf>, &mut Tx) + Send + 'static) {
    tx.pick_files(o, move |_: &mut S, r, _| if let Ok(Some(v)) = r { if v.is_empty() { return; }
        job(move || { let _ = std::fs::remove_dir_all(crate::os::cache().join("picked")); v.iter().enumerate().map(|(i, h)| keep(h, i)).collect::<Result<Vec<_>, _>>() }, move |s, r, tx| match r { Ok(v) => f(s, v, tx), Err(e) => s.oops(e, tx) }) });
}
#[cfg(target_os = "android")]
pub fn one(tx: &mut Tx, o: FileDialogOptions, f: impl FnOnce(&mut S, PathBuf, &mut Tx) + Send + 'static) {
    tx.pick_file(o, move |_: &mut S, r, _| if let Ok(Some(h)) = r {
        job(move || { let _ = std::fs::remove_dir_all(crate::os::cache().join("picked")); keep(&h, 0) }, move |s, r, tx| match r { Ok(p) => f(s, p, tx), Err(e) => s.oops(e, tx) }) });
}
/// `write` makes the file at the path it is given, away from the UI thread; `done` hears how it went.
#[cfg(target_os = "android")]
pub fn save(tx: &mut Tx, o: FileDialogOptions, write: impl FnOnce(&Path) -> Result<(), String> + Send + 'static, done: impl FnOnce(&mut S, Result<(), String>, &mut Tx) + Send + 'static) {
    tx.pick_save_file(o, move |_: &mut S, r, _| if let Ok(Some(h)) = r {
        job(move || {
            let tmp = crate::os::cache().join("saving.zip");
            write(&tmp)?;
            let r = std::fs::File::open(&tmp).and_then(|mut a| { let mut b = h.writer()?; std::io::copy(&mut a, &mut b)?; std::io::Write::flush(&mut b) }).map_err(|e| e.to_string());
            let _ = std::fs::remove_file(&tmp);
            r
        }, done) });
}

#[cfg(not(target_os = "android"))]
pub fn many(tx: &mut Tx, o: FileDialogOptions, f: impl FnOnce(&mut S, Vec<PathBuf>, &mut Tx) + Send + 'static) { tx.open_files(o, |s: &mut S, r, tx| if let Ok(Some(v)) = r { if !v.is_empty() { f(s, v, tx) } }); }
#[cfg(not(target_os = "android"))]
pub fn one(tx: &mut Tx, o: FileDialogOptions, f: impl FnOnce(&mut S, PathBuf, &mut Tx) + Send + 'static) { tx.open_file(o, |s: &mut S, r, tx| if let Ok(Some(p)) = r { f(s, p, tx) }); }
#[cfg(not(target_os = "android"))]
pub fn save(tx: &mut Tx, o: FileDialogOptions, write: impl FnOnce(&Path) -> Result<(), String> + Send + 'static, done: impl FnOnce(&mut S, Result<(), String>, &mut Tx) + Send + 'static) {
    tx.save_file(o, |_: &mut S, r, _| if let Ok(Some(out)) = r { job(move || write(&crate::svc::files::ensure_zip(&out.to_string_lossy())), done) });
}
