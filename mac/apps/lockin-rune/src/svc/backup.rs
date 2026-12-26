//! Automatic daily backups: one zip per day in a folder the user picks,
//! keeping only the newest N. Files are named `Lockin Backup YYYY-MM-DD.zip`
//! and pruning only ever touches files that match that exact pattern.

use super::files;
use chrono::Local;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const PREFIX: &str = "Lockin 2 Backup ";
const EXT: &str = ".zip";

/// `~/Documents/Lockin 2 Backups`
pub fn default_dir(documents: &Path) -> PathBuf {
    documents.join("Lockin 2 Backups")
}

/// `Lockin Backup 2026-12-08.zip` → `2026-12-08`.
fn backup_date(name: &str) -> Option<&str> {
    let date = name.strip_prefix(PREFIX)?.strip_suffix(EXT)?;
    let ok = date.len() == 10
        && date.char_indices().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
    ok.then_some(date)
}

/// Today's backup of `data` (+ the assets folder for a full backup), then prune.
pub fn write_daily(dir: &Path, keep: usize, data: &Value, assets: Option<&Path>) -> Result<Value, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let name = format!("{PREFIX}{}{EXT}", Local::now().format("%Y-%m-%d"));
    let out = dir.join(&name);
    // Write next to the target and rename, so a crash never leaves a broken zip.
    let tmp = dir.join(format!(".{name}.partial"));
    let kind = if assets.is_some() { "full" } else { "data" };
    if let Err(e) = files::write_backup(&tmp, kind, data, assets) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
    let removed = prune(dir, keep);
    Ok(json!({"path": out.to_string_lossy(), "name": name, "removed": removed, "kind": kind}))
}

/// Deletes the oldest daily backups beyond `keep`. Returns the names removed.
pub fn prune(dir: &Path, keep: usize) -> Vec<String> {
    let mut all = list_names(dir);
    all.sort_by(|a, b| b.cmp(a)); // dates sort as text: newest first
    let mut removed = Vec::new();
    for name in all.into_iter().skip(keep.max(1)) {
        if fs::remove_file(dir.join(&name)).is_ok() {
            removed.push(name);
        }
    }
    removed
}

fn list_names(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| backup_date(n).is_some())
                .collect()
        })
        .unwrap_or_default()
}

/// Daily backups in `dir`, newest first: `[{name, date, path, bytes}]`.
pub fn list(dir: &Path) -> Vec<Value> {
    let mut names = list_names(dir);
    names.sort_by(|a, b| b.cmp(a));
    names
        .into_iter()
        .map(|n| {
            let p = dir.join(&n);
            let bytes = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            json!({"date": backup_date(&n).unwrap_or(""), "name": n, "path": p.to_string_lossy(), "bytes": bytes})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_matching_names_count() {
        assert_eq!(backup_date("Lockin 2 Backup 2026-12-08.zip"), Some("2026-12-08"));
        assert_eq!(backup_date("Lockin 2 Backup 2026-12-8.zip"), None);
        assert_eq!(backup_date("Lockin 2 Backup notes.zip"), None);
        assert_eq!(backup_date("lockin-full-backup-2026.zip"), None);
    }

    #[test]
    fn keeps_newest_and_leaves_other_files() {
        let dir = std::env::temp_dir().join(format!("lockin-backup-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for d in 1..=9 {
            fs::write(dir.join(format!("Lockin 2 Backup 2026-11-0{d}.zip")), b"x").unwrap();
        }
        fs::write(dir.join("my notes.zip"), b"keep me").unwrap();
        let r = write_daily(&dir, 7, &json!({"hello": 1}), None).unwrap();
        let left = list(&dir);
        assert_eq!(left.len(), 7);
        assert_eq!(left[0]["name"], r["name"]); // today's is newest
        assert_eq!(r["removed"].as_array().unwrap().len(), 3);
        assert!(dir.join("my notes.zip").exists());
        assert!(!dir.join("Lockin 2 Backup 2026-11-01.zip").exists());
        // The zip holds the document.
        let f = fs::File::open(r["path"].as_str().unwrap()).unwrap();
        let mut z = zip::ZipArchive::new(f).unwrap();
        assert!(z.by_name(crate::store::DATA_FILE).is_ok());
        fs::remove_dir_all(&dir).unwrap();
    }
}
