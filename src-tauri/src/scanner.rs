use crate::models::{MediaItem, MediaKind, ScanProgressEvent, ScanResult};
use crate::paths::{clean_path_string, classify_path, validate_existing_dir};
use chrono::Utc;
use std::collections::HashSet;
use std::path::Path;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct ScannedMediaEntry {
    pub path: String,
    pub folder_path: String,
    pub filename: String,
    pub stem: String,
    pub extension: String,
    pub media_kind: MediaKind,
    pub size_bytes: u64,
    pub modified_at: i64,
    pub created_at: i64,
}

fn system_time_to_unix(time: std::io::Result<std::time::SystemTime>) -> i64 {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn scan_directory_entries<F>(
    folder_path: &Path,
    mut on_progress: F,
) -> Result<(usize, Vec<ScannedMediaEntry>), String>
where
    F: FnMut(ScanProgressEvent),
{
    let root_clean = clean_path_string(folder_path);
    let mut visited = 0usize;
    let mut entries = Vec::new();
    let mut seen_paths = HashSet::new();

    for entry in WalkDir::new(folder_path).follow_links(false).into_iter().flatten() {
        visited += 1;
        if entry.file_type().is_file() {
            let p = entry.path();
            if let Some(kind) = classify_path(p) {
                let clean = clean_path_string(p);
                if !seen_paths.insert(clean.clone()) {
                    continue;
                }
                let filename = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let stem = p
                    .file_stem()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                let extension = p
                    .extension()
                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                    .unwrap_or_default();

                if let Ok(meta) = entry.metadata() {
                    let modified_at = system_time_to_unix(meta.modified());
                    let created_at = system_time_to_unix(meta.created());
                    entries.push(ScannedMediaEntry {
                        path: clean,
                        folder_path: root_clean.clone(),
                        filename,
                        stem,
                        extension,
                        media_kind: kind,
                        size_bytes: meta.len(),
                        modified_at,
                        created_at,
                    });
                }
            }
        }

        if visited % 100 == 0 {
            on_progress(ScanProgressEvent {
                folder_path: root_clean.clone(),
                visited_entries: visited,
                found_media: entries.len(),
                finished: false,
            });
        }
    }

    on_progress(ScanProgressEvent {
        folder_path: root_clean,
        visited_entries: visited,
        found_media: entries.len(),
        finished: true,
    });

    Ok((visited, entries))
}

pub fn persist_scan_results(
    conn: &mut rusqlite::Connection,
    folder_str: &str,
    visited_entries: usize,
    entries: &[ScannedMediaEntry],
) -> Result<ScanResult, String> {
    let now_iso = Utc::now().to_rfc3339();
    let now_unix = Utc::now().timestamp();

    let tx = conn
        .transaction()
        .map_err(|e| format!("Failed to start scan transaction: {e}"))?;

    tx.execute(
        "INSERT INTO imported_folders (path, added_at, last_scanned_at)
         VALUES (?1, ?2, ?2)
         ON CONFLICT(path) DO UPDATE SET last_scanned_at = excluded.last_scanned_at",
        rusqlite::params![folder_str, now_iso],
    )
    .map_err(|e| format!("Failed to register imported folder: {e}"))?;

    let existing_paths: Vec<String> = {
        let mut stmt = tx
            .prepare("SELECT path FROM media_files WHERE folder_path = ?1")
            .map_err(|e| format!("Failed to query existing folder items: {e}"))?;
        let rows = stmt
            .query_map(rusqlite::params![folder_str], |r| r.get::<_, String>(0))
            .map_err(|e| format!("Failed to read existing folder items: {e}"))?;
        rows.filter_map(Result::ok).collect()
    };

    let current_set: HashSet<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    let mut removed_stale = 0usize;
    {
        let mut del_stmt = tx
            .prepare("DELETE FROM media_files WHERE path = ?1")
            .map_err(|e| format!("Failed to prepare stale cleanup: {e}"))?;
        for old_path in existing_paths {
            if !current_set.contains(old_path.as_str()) {
                del_stmt
                    .execute(rusqlite::params![old_path])
                    .map_err(|e| format!("Failed to remove stale media entry: {e}"))?;
                removed_stale += 1;
            }
        }
    }

    {
        let mut upsert_stmt = tx
            .prepare(
                "INSERT INTO media_files (
                    path, folder_path, filename, stem, extension, media_kind,
                    size_bytes, modified_at, created_at, indexed_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                ON CONFLICT(path) DO UPDATE SET
                    folder_path = excluded.folder_path,
                    filename = excluded.filename,
                    stem = excluded.stem,
                    extension = excluded.extension,
                    media_kind = excluded.media_kind,
                    size_bytes = excluded.size_bytes,
                    modified_at = excluded.modified_at,
                    created_at = excluded.created_at,
                    indexed_at = excluded.indexed_at",
            )
            .map_err(|e| format!("Failed to prepare media upsert: {e}"))?;

        for item in entries {
            upsert_stmt
                .execute(rusqlite::params![
                    item.path,
                    item.folder_path,
                    item.filename,
                    item.stem,
                    item.extension,
                    item.media_kind.as_str(),
                    item.size_bytes as i64,
                    item.modified_at,
                    item.created_at,
                    now_unix,
                ])
                .map_err(|e| format!("Failed to upsert media entry '{}': {e}", item.path))?;
        }
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit scan transaction: {e}"))?;

    Ok(ScanResult {
        folder_path: folder_str.to_string(),
        scanned_files: visited_entries,
        indexed_media: entries.len(),
        removed_stale,
    })
}

pub fn validate_scan_folder(raw_folder: &str) -> Result<std::path::PathBuf, String> {
    validate_existing_dir(raw_folder)
}

pub fn media_item_from_path(path: &Path, folder_path: &str) -> Option<MediaItem> {
    let kind = classify_path(path)?;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    Some(MediaItem {
        id: 0,
        path: clean_path_string(path),
        folder_path: folder_path.to_string(),
        filename: path.file_name()?.to_string_lossy().to_string(),
        stem: path.file_stem()?.to_string_lossy().to_string(),
        extension: path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default(),
        media_kind: kind,
        size_bytes: meta.len(),
        modified_at: system_time_to_unix(meta.modified()),
        created_at: system_time_to_unix(meta.created()),
        indexed_at: Utc::now().timestamp(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{init_database, query_media_items, remove_folder_from_index};
    use crate::models::MediaQuery;

    #[test]
    fn scans_recursively_with_unicode_and_does_not_move_files() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("nested_日本語");
        std::fs::create_dir_all(&sub).unwrap();

        let img = sub.join("café_photo.jpg");
        let vid = dir.path().join("clip.mp4");
        let aud = sub.join("track.mp3");
        let txt = dir.path().join("notes.txt");
        std::fs::write(&img, b"fakejpg").unwrap();
        std::fs::write(&vid, b"fakevid123").unwrap();
        std::fs::write(&aud, b"fakeaud").unwrap();
        std::fs::write(&txt, b"ignored").unwrap();

        let db_dir = tempfile::tempdir().unwrap();
        let mut conn = init_database(&db_dir.path().join("test.db")).unwrap();

        let folder_str = clean_path_string(dir.path());
        let (visited, entries) = scan_directory_entries(dir.path(), |_| {}).unwrap();
        assert!(visited >= 4);
        assert_eq!(entries.len(), 3);

        let res = persist_scan_results(&mut conn, &folder_str, visited, &entries).unwrap();
        assert_eq!(res.indexed_media, 3);

        let items = query_media_items(
            &conn,
            &MediaQuery {
                search: "café".to_string(),
                media_kind: None,
                folder_path: None,
                sort_by: "name".to_string(),
                sort_dir: "asc".to_string(),
            },
        )
        .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].filename, "café_photo.jpg");

        // Removing folder from index must preserve files on disk.
        remove_folder_from_index(&conn, &folder_str).unwrap();
        assert!(img.exists());
        assert!(vid.exists());
        assert!(aud.exists());
    }
}
