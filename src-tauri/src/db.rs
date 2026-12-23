use crate::models::{
    AppSettings, ImportedFolder, MediaItem, MediaKind, MediaMetadata, MediaQuery,
    RenameBatchSummary,
};
use chrono::Utc;
use rusqlite::{params, params_from_iter, types::Value, Connection, OptionalExtension};
use std::path::Path;

pub fn init_database(db_path: &Path) -> Result<Connection, String> {
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create database directory: {e}"))?;
    }

    let conn = Connection::open(db_path)
        .map_err(|e| format!("Failed to open SQLite database at {}: {e}", db_path.display()))?;

    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        PRAGMA foreign_keys = ON;
        PRAGMA synchronous = NORMAL;

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS imported_folders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT NOT NULL UNIQUE,
            added_at TEXT NOT NULL,
            last_scanned_at TEXT
        );

        CREATE TABLE IF NOT EXISTS media_files (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT NOT NULL UNIQUE,
            folder_path TEXT NOT NULL,
            filename TEXT NOT NULL,
            stem TEXT NOT NULL,
            extension TEXT NOT NULL,
            media_kind TEXT NOT NULL,
            size_bytes INTEGER NOT NULL,
            modified_at INTEGER NOT NULL,
            created_at INTEGER NOT NULL,
            indexed_at INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_media_kind ON media_files(media_kind);
        CREATE INDEX IF NOT EXISTS idx_media_filename ON media_files(filename);
        CREATE INDEX IF NOT EXISTS idx_media_modified ON media_files(modified_at);
        CREATE INDEX IF NOT EXISTS idx_media_folder ON media_files(folder_path);

        CREATE TABLE IF NOT EXISTS metadata_cache (
            media_path TEXT PRIMARY KEY,
            file_mtime INTEGER NOT NULL,
            file_size INTEGER NOT NULL,
            summary_json TEXT NOT NULL,
            raw_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS thumbnail_cache (
            cache_key TEXT PRIMARY KEY,
            media_path TEXT NOT NULL,
            thumb_path TEXT NOT NULL,
            file_mtime INTEGER NOT NULL,
            width INTEGER NOT NULL,
            height INTEGER NOT NULL,
            created_at INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS rename_batches (
            id TEXT PRIMARY KEY,
            description TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            item_count INTEGER NOT NULL,
            undone INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS rename_items (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            batch_id TEXT NOT NULL,
            old_path TEXT NOT NULL,
            new_path TEXT NOT NULL,
            FOREIGN KEY(batch_id) REFERENCES rename_batches(id) ON DELETE CASCADE
        );

        CREATE INDEX IF NOT EXISTS idx_rename_items_batch ON rename_items(batch_id);
        ",
    )
    .map_err(|e| format!("Failed to initialize SQLite schema: {e}"))?;

    Ok(conn)
}

pub fn load_settings(conn: &Connection) -> Result<AppSettings, String> {
    let mut settings = AppSettings::default();
    let mut stmt = conn
        .prepare("SELECT key, value FROM settings")
        .map_err(|e| format!("Failed to prepare settings query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            let k: String = row.get(0)?;
            let v: String = row.get(1)?;
            Ok((k, v))
        })
        .map_err(|e| format!("Failed to read settings: {e}"))?;

    for row in rows {
        let (k, v) = row.map_err(|e| format!("Failed to decode setting row: {e}"))?;
        match k.as_str() {
            "ffmpeg_path" => settings.ffmpeg_path = v,
            "ffprobe_path" => settings.ffprobe_path = v,
            "exiftool_path" => settings.exiftool_path = v,
            "max_concurrency" => {
                if let Ok(n) = v.parse::<usize>() {
                    settings.max_concurrency = n.clamp(1, 8);
                }
            }
            "thumbnail_size" => {
                if let Ok(n) = v.parse::<u32>() {
                    settings.thumbnail_size = n.clamp(128, 640);
                }
            }
            "default_output_dir" => settings.default_output_dir = v,
            _ => {}
        }
    }

    Ok(settings)
}

pub fn save_settings(conn: &Connection, settings: &AppSettings) -> Result<(), String> {
    let entries = [
        ("ffmpeg_path", settings.ffmpeg_path.trim().to_string()),
        ("ffprobe_path", settings.ffprobe_path.trim().to_string()),
        ("exiftool_path", settings.exiftool_path.trim().to_string()),
        ("max_concurrency", settings.max_concurrency.clamp(1, 8).to_string()),
        ("thumbnail_size", settings.thumbnail_size.clamp(128, 640).to_string()),
        ("default_output_dir", settings.default_output_dir.trim().to_string()),
    ];

    for (key, value) in entries {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| format!("Failed to save setting '{key}': {e}"))?;
    }

    Ok(())
}

pub fn list_imported_folders(conn: &Connection) -> Result<Vec<ImportedFolder>, String> {
    let mut stmt = conn
        .prepare("SELECT id, path, added_at, last_scanned_at FROM imported_folders ORDER BY id DESC")
        .map_err(|e| format!("Failed to query folders: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ImportedFolder {
                id: row.get(0)?,
                path: row.get(1)?,
                added_at: row.get(2)?,
                last_scanned_at: row.get(3)?,
            })
        })
        .map_err(|e| format!("Failed to map folders: {e}"))?;

    let mut result = Vec::new();
    for r in rows {
        result.push(r.map_err(|e| format!("Folder row error: {e}"))?);
    }
    Ok(result)
}

pub fn get_dashboard_counts(conn: &Connection) -> Result<(usize, usize, usize, usize, u64, usize, usize), String> {
    let mut total_files: usize = 0;
    let mut image_count: usize = 0;
    let mut video_count: usize = 0;
    let mut audio_count: usize = 0;
    let mut total_size: u64 = 0;

    let mut stmt = conn
        .prepare("SELECT media_kind, COUNT(*), COALESCE(SUM(size_bytes), 0) FROM media_files GROUP BY media_kind")
        .map_err(|e| format!("Failed to aggregate media counts: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            let kind: String = row.get(0)?;
            let count: i64 = row.get(1)?;
            let bytes: i64 = row.get(2)?;
            Ok((kind, count.max(0) as usize, bytes.max(0) as u64))
        })
        .map_err(|e| format!("Failed to read media counts: {e}"))?;

    for row in rows {
        let (kind, count, bytes) = row.map_err(|e| format!("Count row error: {e}"))?;
        total_files += count;
        total_size += bytes;
        match kind.as_str() {
            "image" => image_count = count,
            "video" => video_count = count,
            "audio" => audio_count = count,
            _ => {}
        }
    }

    let folder_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM imported_folders", [], |r| r.get(0))
        .optional()
        .map_err(|e| format!("Failed to count folders: {e}"))?
        .unwrap_or(0);

    let rename_batches: i64 = conn
        .query_row("SELECT COUNT(*) FROM rename_batches WHERE undone = 0", [], |r| r.get(0))
        .optional()
        .map_err(|e| format!("Failed to count rename batches: {e}"))?
        .unwrap_or(0);

    Ok((
        total_files,
        image_count,
        video_count,
        audio_count,
        total_size,
        folder_count.max(0) as usize,
        rename_batches.max(0) as usize,
    ))
}

pub fn query_media_items(conn: &Connection, query: &MediaQuery) -> Result<Vec<MediaItem>, String> {
    let mut sql = String::from(
        "SELECT id, path, folder_path, filename, stem, extension, media_kind,
                size_bytes, modified_at, created_at, indexed_at
         FROM media_files WHERE 1=1",
    );
    let mut values: Vec<Value> = Vec::new();

    if let Some(kind) = query.media_kind {
        sql.push_str(" AND media_kind = ?");
        values.push(Value::Text(kind.as_str().to_string()));
    }

    if let Some(folder) = query.folder_path.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        sql.push_str(" AND folder_path = ?");
        values.push(Value::Text(folder.to_string()));
    }

    let trimmed_search = query.search.trim();
    if !trimmed_search.is_empty() {
        let pattern = format!("%{}%", trimmed_search.replace('%', "\\%").replace('_', "\\_"));
        sql.push_str(" AND (filename LIKE ? ESCAPE '\\' OR path LIKE ? ESCAPE '\\')");
        values.push(Value::Text(pattern.clone()));
        values.push(Value::Text(pattern));
    }

    let dir = if query.sort_dir.eq_ignore_ascii_case("desc") {
        "DESC"
    } else {
        "ASC"
    };

    let order_clause = match query.sort_by.as_str() {
        "size" => format!(" ORDER BY size_bytes {dir}, filename COLLATE NOCASE ASC"),
        "type" => format!(" ORDER BY media_kind {dir}, extension {dir}, filename COLLATE NOCASE ASC"),
        "modified" => format!(" ORDER BY modified_at {dir}, filename COLLATE NOCASE ASC"),
        _ => format!(" ORDER BY filename COLLATE NOCASE {dir}"),
    };
    sql.push_str(&order_clause);

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("Failed to prepare media query: {e}"))?;

    let rows = stmt
        .query_map(params_from_iter(values.iter()), |row| {
            let kind_str: String = row.get(6)?;
            let kind = MediaKind::from_str(&kind_str).unwrap_or(MediaKind::Image);
            let size: i64 = row.get(7)?;
            Ok(MediaItem {
                id: row.get(0)?,
                path: row.get(1)?,
                folder_path: row.get(2)?,
                filename: row.get(3)?,
                stem: row.get(4)?,
                extension: row.get(5)?,
                media_kind: kind,
                size_bytes: size.max(0) as u64,
                modified_at: row.get(8)?,
                created_at: row.get(9)?,
                indexed_at: row.get(10)?,
            })
        })
        .map_err(|e| format!("Failed to execute media query: {e}"))?;

    let mut items = Vec::new();
    for r in rows {
        items.push(r.map_err(|e| format!("Failed to map media item: {e}"))?);
    }
    Ok(items)
}

pub fn remove_folder_from_index(conn: &Connection, folder_path: &str) -> Result<usize, String> {
    let deleted_media = conn
        .execute("DELETE FROM media_files WHERE folder_path = ?1", params![folder_path])
        .map_err(|e| format!("Failed to remove folder media entries: {e}"))?;
    conn.execute("DELETE FROM imported_folders WHERE path = ?1", params![folder_path])
        .map_err(|e| format!("Failed to remove imported folder entry: {e}"))?;
    Ok(deleted_media)
}

pub fn load_cached_metadata(
    conn: &Connection,
    media_path: &str,
    file_mtime: i64,
    file_size: u64,
) -> Option<MediaMetadata> {
    let json: Option<String> = conn
        .query_row(
            "SELECT summary_json FROM metadata_cache
             WHERE media_path = ?1 AND file_mtime = ?2 AND file_size = ?3",
            params![media_path, file_mtime, file_size as i64],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();

    json.and_then(|raw| serde_json::from_str::<MediaMetadata>(&raw).ok())
        .map(|mut m| {
            m.from_cache = true;
            m
        })
}

pub fn save_cached_metadata(conn: &Connection, meta: &MediaMetadata) -> Result<(), String> {
    let mut to_store = meta.clone();
    to_store.from_cache = false;
    let summary_json = serde_json::to_string(&to_store)
        .map_err(|e| format!("Failed to serialize metadata cache: {e}"))?;
    let raw_json = serde_json::to_string(&meta.raw_tags)
        .map_err(|e| format!("Failed to serialize raw tags cache: {e}"))?;
    let now = Utc::now().timestamp();

    conn.execute(
        "INSERT INTO metadata_cache (media_path, file_mtime, file_size, summary_json, raw_json, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(media_path) DO UPDATE SET
            file_mtime = excluded.file_mtime,
            file_size = excluded.file_size,
            summary_json = excluded.summary_json,
            raw_json = excluded.raw_json,
            updated_at = excluded.updated_at",
        params![
            meta.path,
            meta.modified_at,
            meta.size_bytes as i64,
            summary_json,
            raw_json,
            now
        ],
    )
    .map_err(|e| format!("Failed to save metadata cache: {e}"))?;

    conn.execute(
        "UPDATE media_files SET size_bytes = ?1, modified_at = ?2, indexed_at = ?3 WHERE path = ?4",
        params![meta.size_bytes as i64, meta.modified_at, now, meta.path],
    )
    .map_err(|e| format!("Failed to refresh media_files stats: {e}"))?;

    Ok(())
}

pub fn invalidate_metadata_cache(conn: &Connection, media_path: &str) -> Result<(), String> {
    conn.execute("DELETE FROM metadata_cache WHERE media_path = ?1", params![media_path])
        .map_err(|e| format!("Failed to invalidate metadata cache: {e}"))?;
    Ok(())
}

pub fn record_rename_batch(
    conn: &mut Connection,
    batch_id: &str,
    description: &str,
    pairs: &[(String, String)],
) -> Result<(), String> {
    let now = Utc::now().timestamp();
    let tx = conn
        .transaction()
        .map_err(|e| format!("Failed to begin rename batch transaction: {e}"))?;

    tx.execute(
        "INSERT INTO rename_batches (id, description, created_at, item_count, undone)
         VALUES (?1, ?2, ?3, ?4, 0)",
        params![batch_id, description, now, pairs.len() as i64],
    )
    .map_err(|e| format!("Failed to insert rename batch: {e}"))?;

    {
        let mut item_stmt = tx
            .prepare("INSERT INTO rename_items (batch_id, old_path, new_path) VALUES (?1, ?2, ?3)")
            .map_err(|e| format!("Failed to prepare rename item insert: {e}"))?;
        let mut media_stmt = tx
            .prepare(
                "UPDATE media_files
                 SET path = ?1, filename = ?2, stem = ?3, extension = ?4, indexed_at = ?5
                 WHERE path = ?6",
            )
            .map_err(|e| format!("Failed to prepare media path sync: {e}"))?;
        let mut meta_stmt = tx
            .prepare("UPDATE metadata_cache SET media_path = ?1 WHERE media_path = ?2")
            .map_err(|e| format!("Failed to prepare metadata path sync: {e}"))?;
        let mut thumb_stmt = tx
            .prepare("DELETE FROM thumbnail_cache WHERE media_path = ?1")
            .map_err(|e| format!("Failed to prepare thumbnail cache cleanup: {e}"))?;

        for (old_p, new_p) in pairs {
            item_stmt
                .execute(params![batch_id, old_p, new_p])
                .map_err(|e| format!("Failed to record rename item: {e}"))?;

            let p = Path::new(new_p);
            let filename = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let ext = p
                .extension()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();

            let _ = media_stmt.execute(params![new_p, filename, stem, ext, now, old_p]);
            let _ = meta_stmt.execute(params![new_p, old_p]);
            let _ = thumb_stmt.execute(params![old_p]);
        }
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit rename batch: {e}"))?;
    Ok(())
}

pub fn list_rename_batches(conn: &Connection) -> Result<Vec<RenameBatchSummary>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, description, created_at, item_count, undone
             FROM rename_batches
             ORDER BY created_at DESC
             LIMIT 50",
        )
        .map_err(|e| format!("Failed to query rename batches: {e}"))?;

    let rows = stmt
        .query_map([], |r| {
            let undone_int: i64 = r.get(4)?;
            Ok(RenameBatchSummary {
                id: r.get(0)?,
                description: r.get(1)?,
                created_at: r.get(2)?,
                item_count: r.get::<_, i64>(3)?.max(0) as usize,
                undone: undone_int != 0,
                sample_items: Vec::new(),
            })
        })
        .map_err(|e| format!("Failed to map rename batches: {e}"))?;

    let mut batches = Vec::new();
    for r in rows {
        let mut batch = r.map_err(|e| format!("Rename batch row error: {e}"))?;
        let mut sample_stmt = conn
            .prepare("SELECT old_path, new_path FROM rename_items WHERE batch_id = ?1 LIMIT 3")
            .map_err(|e| format!("Failed to query sample rename items: {e}"))?;
        let samples = sample_stmt
            .query_map(params![batch.id], |sr| {
                let old_p: String = sr.get(0)?;
                let new_p: String = sr.get(1)?;
                let old_n = Path::new(&old_p)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or(old_p);
                let new_n = Path::new(&new_p)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or(new_p);
                Ok(format!("{old_n} -> {new_n}"))
            })
            .map_err(|e| format!("Failed to map sample items: {e}"))?;
        batch.sample_items = samples.filter_map(Result::ok).collect();
        batches.push(batch);
    }

    Ok(batches)
}

pub fn load_rename_batch_items(
    conn: &Connection,
    batch_id: &str,
) -> Result<(bool, Vec<(String, String)>), String> {
    let undone: Option<i64> = conn
        .query_row(
            "SELECT undone FROM rename_batches WHERE id = ?1",
            params![batch_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("Failed to lookup rename batch: {e}"))?;

    let undone_flag = match undone {
        Some(v) => v != 0,
        None => return Err(format!("Rename batch '{batch_id}' not found.")),
    };

    let mut stmt = conn
        .prepare("SELECT old_path, new_path FROM rename_items WHERE batch_id = ?1 ORDER BY id ASC")
        .map_err(|e| format!("Failed to query rename items: {e}"))?;

    let rows = stmt
        .query_map(params![batch_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|e| format!("Failed to map rename items: {e}"))?;

    let mut pairs = Vec::new();
    for r in rows {
        pairs.push(r.map_err(|e| format!("Rename item row error: {e}"))?);
    }
    Ok((undone_flag, pairs))
}

pub fn mark_rename_batch_undone(
    conn: &mut Connection,
    batch_id: &str,
    reverted_pairs: &[(String, String)],
) -> Result<(), String> {
    let now = Utc::now().timestamp();
    let tx = conn
        .transaction()
        .map_err(|e| format!("Failed to begin undo transaction: {e}"))?;

    tx.execute(
        "UPDATE rename_batches SET undone = 1 WHERE id = ?1",
        params![batch_id],
    )
    .map_err(|e| format!("Failed to mark batch undone: {e}"))?;

    {
        let mut media_stmt = tx
            .prepare(
                "UPDATE media_files
                 SET path = ?1, filename = ?2, stem = ?3, extension = ?4, indexed_at = ?5
                 WHERE path = ?6",
            )
            .map_err(|e| format!("Failed to prepare undo media sync: {e}"))?;
        let mut meta_stmt = tx
            .prepare("UPDATE metadata_cache SET media_path = ?1 WHERE media_path = ?2")
            .map_err(|e| format!("Failed to prepare undo metadata sync: {e}"))?;

        for (current_new_p, restored_old_p) in reverted_pairs {
            let p = Path::new(restored_old_p);
            let filename = p
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let ext = p
                .extension()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();

            let _ = media_stmt.execute(params![
                restored_old_p,
                filename,
                stem,
                ext,
                now,
                current_new_p
            ]);
            let _ = meta_stmt.execute(params![restored_old_p, current_new_p]);
        }
    }

    tx.commit()
        .map_err(|e| format!("Failed to commit undo transaction: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initializes_and_roundtrips_settings() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("metastudio.db");
        let conn = init_database(&db_path).unwrap();

        let custom = AppSettings {
            ffmpeg_path: r"C:\tools\ffmpeg.exe".to_string(),
            ffprobe_path: r"C:\tools\ffprobe.exe".to_string(),
            exiftool_path: r"C:\tools\exiftool.exe".to_string(),
            max_concurrency: 5,
            thumbnail_size: 256,
            default_output_dir: r"D:\Exports".to_string(),
        };
        save_settings(&conn, &custom).unwrap();
        let loaded = load_settings(&conn).unwrap();
        assert_eq!(loaded.ffmpeg_path, custom.ffmpeg_path);
        assert_eq!(loaded.max_concurrency, 5);
        assert_eq!(loaded.thumbnail_size, 256);
        assert_eq!(loaded.default_output_dir, custom.default_output_dir);
    }
}
