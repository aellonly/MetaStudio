pub mod converter;
pub mod db;
pub mod metadata;
pub mod models;
pub mod paths;
pub mod rename;
pub mod scanner;
pub mod thumbnails;
pub mod tools;

use models::{
    AppEnvironmentInfo, AppSettings, BulkMetadataEditResult, ConvertBatchResult, ConvertOptions,
    DashboardStats, ImportedFolder, MediaItem, MediaMetadata, MediaQuery, MetadataEditOutcome,
    MetadataPatch, RenameBatchSummary, RenameExecutionResult, RenamePreviewResult, RenameRule,
    ScanResult, ThumbnailBatchResult, ThumbnailGenerateOptions, ToolsStatus,
};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, State};
use tokio::sync::Semaphore;

pub struct AppState {
    pub db: Mutex<Connection>,
    pub db_path: PathBuf,
    pub app_data_dir: PathBuf,
    pub thumbnail_cache_dir: PathBuf,
    pub thumb_semaphore: Arc<Semaphore>,
    pub conversion_jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

fn dir_stats(dir: &Path) -> (u64, usize) {
    let mut total_bytes = 0u64;
    let mut count = 0usize;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total_bytes += meta.len();
                    count += 1;
                }
            }
        }
    }
    (total_bytes, count)
}

#[tauri::command]
fn get_app_environment(state: State<'_, AppState>) -> Result<AppEnvironmentInfo, String> {
    let (cache_size_bytes, cache_file_count) = dir_stats(&state.thumbnail_cache_dir);
    Ok(AppEnvironmentInfo {
        app_data_dir: paths::clean_path_string(&state.app_data_dir),
        db_path: paths::clean_path_string(&state.db_path),
        thumbnail_cache_dir: paths::clean_path_string(&state.thumbnail_cache_dir),
        cache_size_bytes,
        cache_file_count,
    })
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    db::load_settings(&conn)
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<AppSettings, String> {
    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    db::save_settings(&conn, &settings)?;
    db::load_settings(&conn)
}

#[tauri::command]
fn check_tools(state: State<'_, AppState>) -> Result<ToolsStatus, String> {
    let settings = {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        db::load_settings(&conn)?
    };
    Ok(tools::check_all_tools(&settings))
}

#[tauri::command]
fn get_dashboard_stats(state: State<'_, AppState>) -> Result<DashboardStats, String> {
    let (counts, settings) = {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        let counts = db::get_dashboard_counts(&conn)?;
        let settings = db::load_settings(&conn)?;
        (counts, settings)
    };
    let tools_status = tools::check_all_tools(&settings);
    Ok(DashboardStats {
        total_files: counts.0,
        image_count: counts.1,
        video_count: counts.2,
        audio_count: counts.3,
        total_size_bytes: counts.4,
        folder_count: counts.5,
        rename_batches_count: counts.6,
        tools: tools_status,
    })
}

#[tauri::command]
fn clear_thumbnail_cache(state: State<'_, AppState>) -> Result<usize, String> {
    let mut removed = 0usize;
    if state.thumbnail_cache_dir.exists() {
        for entry in std::fs::read_dir(&state.thumbnail_cache_dir)
            .map_err(|e| format!("Failed to read cache directory: {e}"))?
            .flatten()
        {
            if entry.path().is_file() && std::fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    conn.execute("DELETE FROM thumbnail_cache", [])
        .map_err(|e| format!("Failed to clear thumbnail cache records: {e}"))?;
    Ok(removed)
}

#[tauri::command]
async fn scan_folder(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    folder_path: String,
) -> Result<ScanResult, String> {
    let validated = scanner::validate_scan_folder(&folder_path)?;
    let clean_folder = paths::clean_path_string(&validated);

    let app_clone = app.clone();
    let (visited, entries) = tokio::task::spawn_blocking(move || {
        scanner::scan_directory_entries(&validated, |evt| {
            let _ = app_clone.emit("library:scan-progress", evt);
        })
    })
    .await
    .map_err(|e| format!("Folder scan task panicked: {e}"))??;

    let mut conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    scanner::persist_scan_results(&mut conn, &clean_folder, visited, &entries)
}

#[tauri::command]
fn list_imported_folders(state: State<'_, AppState>) -> Result<Vec<ImportedFolder>, String> {
    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    db::list_imported_folders(&conn)
}

#[tauri::command]
fn remove_imported_folder(
    state: State<'_, AppState>,
    folder_path: String,
) -> Result<usize, String> {
    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    db::remove_folder_from_index(&conn, &folder_path)
}

#[tauri::command]
fn query_media_files(
    state: State<'_, AppState>,
    query: MediaQuery,
) -> Result<Vec<MediaItem>, String> {
    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    db::query_media_items(&conn, &query)
}

#[tauri::command]
async fn get_library_thumbnail(
    state: State<'_, AppState>,
    media_path: String,
) -> Result<String, String> {
    let (src_path, clean_path, mtime, size_bytes) = thumbnails::prepare_thumbnail_inputs(&media_path)?;

    let (thumb_size, ffmpeg_configured, cached) = {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        let settings = db::load_settings(&conn)?;
        let cache_key = thumbnails::compute_cache_key(
            &clean_path,
            mtime,
            size_bytes,
            settings.thumbnail_size,
        );
        let cached = thumbnails::lookup_cached_thumbnail(&conn, &cache_key);
        (settings.thumbnail_size, settings.ffmpeg_path, cached.map(|p| (cache_key, p)))
    };

    if let Some((_, existing_thumb)) = cached {
        return Ok(existing_thumb);
    }

    let cache_key = thumbnails::compute_cache_key(&clean_path, mtime, size_bytes, thumb_size);
    let dest_path = state.thumbnail_cache_dir.join(format!("{cache_key}.jpg"));
    let dest_str = paths::clean_path_string(&dest_path);

    let _permit = state
        .thumb_semaphore
        .acquire()
        .await
        .map_err(|_| "Thumbnail semaphore closed".to_string())?;

    // Double-check cache after acquiring semaphore
    {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        if let Some(existing) = thumbnails::lookup_cached_thumbnail(&conn, &cache_key) {
            return Ok(existing);
        }
    }

    let dest_clone = dest_path.clone();
    let (w, h) = tokio::task::spawn_blocking(move || {
        thumbnails::generate_library_thumbnail_file(
            &src_path,
            &dest_clone,
            thumb_size,
            &ffmpeg_configured,
        )
    })
    .await
    .map_err(|e| format!("Thumbnail generation task failed: {e}"))??;

    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    thumbnails::store_cached_thumbnail(&conn, &cache_key, &clean_path, &dest_str, mtime, w, h)?;

    Ok(dest_str)
}

#[tauri::command]
async fn inspect_media_metadata(
    state: State<'_, AppState>,
    media_path: String,
    force_refresh: Option<bool>,
) -> Result<MediaMetadata, String> {
    let force = force_refresh.unwrap_or(false);
    let (validated, clean_path, mtime, size_bytes) =
        thumbnails::prepare_thumbnail_inputs(&media_path)?;

    let settings = {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        if !force {
            if let Some(cached) = db::load_cached_metadata(&conn, &clean_path, mtime, size_bytes) {
                return Ok(cached);
            }
        }
        db::load_settings(&conn)?
    };

    let path_str = paths::clean_path_string(&validated);
    let fresh = tokio::task::spawn_blocking(move || {
        metadata::inspect_fresh_metadata(&path_str, &settings)
    })
    .await
    .map_err(|e| format!("Metadata inspection task failed: {e}"))??;

    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    db::save_cached_metadata(&conn, &fresh)?;
    Ok(fresh)
}

#[tauri::command]
async fn update_media_metadata(
    state: State<'_, AppState>,
    media_path: String,
    patch: MetadataPatch,
) -> Result<MetadataEditOutcome, String> {
    let settings = {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        db::load_settings(&conn)?
    };

    let outcome = tokio::task::spawn_blocking(move || {
        metadata::update_single_file_metadata(&media_path, &patch, &settings)
    })
    .await
    .map_err(|e| format!("Metadata update task failed: {e}"))?;

    if let Some(ref updated) = outcome.metadata {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        let _ = db::save_cached_metadata(&conn, updated);
    }

    Ok(outcome)
}

#[tauri::command]
async fn bulk_update_metadata(
    state: State<'_, AppState>,
    media_paths: Vec<String>,
    patch: MetadataPatch,
) -> Result<BulkMetadataEditResult, String> {
    let settings = {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        db::load_settings(&conn)?
    };

    let result = tokio::task::spawn_blocking(move || {
        metadata::bulk_update_files_metadata(&media_paths, &patch, &settings)
    })
    .await
    .map_err(|e| format!("Bulk metadata update task failed: {e}"))?;

    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    for outcome in &result.outcomes {
        if let Some(ref updated) = outcome.metadata {
            let _ = db::save_cached_metadata(&conn, updated);
        }
    }

    Ok(result)
}

#[tauri::command]
fn preview_bulk_rename(
    state: State<'_, AppState>,
    media_paths: Vec<String>,
    rule: RenameRule,
) -> Result<RenamePreviewResult, String> {
    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    rename::preview_bulk_rename(&conn, &media_paths, &rule)
}

#[tauri::command]
fn execute_bulk_rename(
    state: State<'_, AppState>,
    media_paths: Vec<String>,
    rule: RenameRule,
) -> Result<RenameExecutionResult, String> {
    let mut conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    rename::execute_bulk_rename(&mut conn, &media_paths, &rule)
}

#[tauri::command]
fn list_rename_history(state: State<'_, AppState>) -> Result<Vec<RenameBatchSummary>, String> {
    let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    rename::get_rename_history(&conn)
}

#[tauri::command]
fn undo_rename_batch(state: State<'_, AppState>, batch_id: String) -> Result<usize, String> {
    let mut conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
    rename::undo_rename_batch(&mut conn, &batch_id)
}

#[tauri::command]
async fn start_conversion(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    job_id: String,
    input_paths: Vec<String>,
    options: ConvertOptions,
) -> Result<ConvertBatchResult, String> {
    let settings = {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        db::load_settings(&conn)?
    };

    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut jobs = state
            .conversion_jobs
            .lock()
            .map_err(|_| "Conversion job lock poisoned".to_string())?;
        jobs.insert(job_id.clone(), cancel_flag.clone());
    }

    let app_clone = app.clone();
    let res = converter::run_conversion_batch(
        job_id.clone(),
        input_paths,
        options,
        settings,
        cancel_flag,
        move |evt| {
            let _ = app_clone.emit("converter:progress", evt);
        },
    )
    .await;

    if let Ok(mut jobs) = state.conversion_jobs.lock() {
        jobs.remove(&job_id);
    }

    res
}

#[tauri::command]
fn cancel_conversion(state: State<'_, AppState>, job_id: String) -> Result<bool, String> {
    let jobs = state
        .conversion_jobs
        .lock()
        .map_err(|_| "Conversion job lock poisoned".to_string())?;
    if let Some(flag) = jobs.get(&job_id) {
        flag.store(true, Ordering::Relaxed);
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
async fn generate_thumbnails_batch(
    state: State<'_, AppState>,
    input_paths: Vec<String>,
    options: ThumbnailGenerateOptions,
) -> Result<ThumbnailBatchResult, String> {
    let settings = {
        let conn = state.db.lock().map_err(|_| "Database lock poisoned".to_string())?;
        db::load_settings(&conn)?
    };
    let db_path = state.db_path.clone();
    let cache_dir = state.thumbnail_cache_dir.clone();

    tokio::task::spawn_blocking(move || {
        let conn = db::init_database(&db_path)?;
        thumbnails::generate_batch_thumbnails_sync(
            &input_paths,
            &options,
            &settings,
            &cache_dir,
            &conn,
        )
    })
    .await
    .map_err(|e| format!("Thumbnail batch task failed: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Unable to locate Windows AppData directory: {e}"))?;
            std::fs::create_dir_all(&app_data_dir)?;

            let thumbnail_cache_dir = app_data_dir.join("thumbnails");
            std::fs::create_dir_all(&thumbnail_cache_dir)?;

            let db_path = app_data_dir.join("metastudio.db");
            let conn = db::init_database(&db_path)?;

            app.manage(AppState {
                db: Mutex::new(conn),
                db_path,
                app_data_dir,
                thumbnail_cache_dir,
                thumb_semaphore: Arc::new(Semaphore::new(3)),
                conversion_jobs: Mutex::new(HashMap::new()),
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_environment,
            get_settings,
            save_settings,
            check_tools,
            get_dashboard_stats,
            clear_thumbnail_cache,
            scan_folder,
            list_imported_folders,
            remove_imported_folder,
            query_media_files,
            get_library_thumbnail,
            inspect_media_metadata,
            update_media_metadata,
            bulk_update_metadata,
            preview_bulk_rename,
            execute_bulk_rename,
            list_rename_history,
            undo_rename_batch,
            start_conversion,
            cancel_conversion,
            generate_thumbnails_batch,
        ])
        .run(tauri::generate_context!())
        .expect("error while running MetaStudio");
}
