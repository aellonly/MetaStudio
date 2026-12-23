use crate::models::{
    AppSettings, MediaKind, ThumbnailBatchResult, ThumbnailGenerateOptions, ThumbnailItemResult,
};
use crate::paths::{
    clean_path_string, classify_path, resolve_non_colliding_output, validate_existing_file,
};
use crate::tools::{configure_std_command, resolve_tool_path};
use chrono::Utc;
use image::imageops::FilterType;
use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

pub fn compute_cache_key(path_str: &str, mtime: i64, size_bytes: u64, max_dim: u32) -> String {
    let mut hasher = Sha256::new();
    hasher.update(path_str.as_bytes());
    hasher.update(b"|");
    hasher.update(mtime.to_le_bytes());
    hasher.update(size_bytes.to_le_bytes());
    hasher.update(max_dim.to_le_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn compute_export_cache_key(
    path_str: &str,
    mtime: i64,
    size_bytes: u64,
    opts: &ThumbnailGenerateOptions,
    fmt: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"export|");
    hasher.update(path_str.as_bytes());
    hasher.update(b"|");
    hasher.update(mtime.to_le_bytes());
    hasher.update(size_bytes.to_le_bytes());
    hasher.update(opts.width.to_le_bytes());
    hasher.update(opts.height.to_le_bytes());
    hasher.update([u8::from(opts.keep_aspect_ratio)]);
    hasher.update(opts.video_timestamp.trim().as_bytes());
    hasher.update(b"|");
    hasher.update(fmt.as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn lookup_cached_thumbnail(conn: &Connection, cache_key: &str) -> Option<String> {
    let thumb_path: Option<String> = conn
        .query_row(
            "SELECT thumb_path FROM thumbnail_cache WHERE cache_key = ?1",
            params![cache_key],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();

    if let Some(p) = thumb_path {
        if Path::new(&p).is_file() {
            return Some(p);
        }
    }
    None
}

pub fn store_cached_thumbnail(
    conn: &Connection,
    cache_key: &str,
    media_path: &str,
    thumb_path: &str,
    file_mtime: i64,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let now = Utc::now().timestamp();
    conn.execute(
        "INSERT INTO thumbnail_cache (cache_key, media_path, thumb_path, file_mtime, width, height, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(cache_key) DO UPDATE SET
            thumb_path = excluded.thumb_path,
            file_mtime = excluded.file_mtime,
            width = excluded.width,
            height = excluded.height,
            created_at = excluded.created_at",
        params![
            cache_key,
            media_path,
            thumb_path,
            file_mtime,
            width as i64,
            height as i64,
            now
        ],
    )
    .map_err(|e| format!("Failed to store thumbnail cache row: {e}"))?;
    Ok(())
}

pub fn generate_library_thumbnail_file(
    source_path: &Path,
    dest_path: &Path,
    max_dim: u32,
    ffmpeg_configured: &str,
) -> Result<(u32, u32), String> {
    let kind = classify_path(source_path)
        .ok_or_else(|| "Unsupported media type for thumbnail".to_string())?;

    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create thumbnail cache dir: {e}"))?;
    }

    let tmp_path = dest_path.with_extension("tmp.jpg");

    let result = match kind {
        MediaKind::Audio => Err("Audio files do not use raster thumbnails".to_string()),
        MediaKind::Image => {
            if let Ok(img) = image::open(source_path) {
                let thumb = img.resize(max_dim, max_dim, FilterType::Triangle);
                let w = thumb.width();
                let h = thumb.height();
                thumb
                    .to_rgb8()
                    .save_with_format(&tmp_path, image::ImageFormat::Jpeg)
                    .map_err(|e| format!("Failed to save image thumbnail: {e}"))?;
                Ok((w, h))
            } else {
                generate_ffmpeg_thumb(
                    source_path,
                    &tmp_path,
                    max_dim,
                    max_dim,
                    true,
                    None,
                    "jpg",
                    ffmpeg_configured,
                )
            }
        }
        MediaKind::Video => {
            match generate_ffmpeg_thumb(
                source_path,
                &tmp_path,
                max_dim,
                max_dim,
                true,
                Some("00:00:01"),
                "jpg",
                ffmpeg_configured,
            ) {
                Ok(dims) => Ok(dims),
                Err(_) => generate_ffmpeg_thumb(
                    source_path,
                    &tmp_path,
                    max_dim,
                    max_dim,
                    true,
                    Some("00:00:00"),
                    "jpg",
                    ffmpeg_configured,
                ),
            }
        }
    };

    match result {
        Ok(dims) => {
            if dest_path.exists() {
                let _ = std::fs::remove_file(dest_path);
            }
            std::fs::rename(&tmp_path, dest_path)
                .map_err(|e| format!("Failed to finalize thumbnail file: {e}"))?;
            Ok(dims)
        }
        Err(err) => {
            let _ = std::fs::remove_file(&tmp_path);
            Err(err)
        }
    }
}

fn generate_ffmpeg_thumb(
    source_path: &Path,
    tmp_dest: &Path,
    width: u32,
    height: u32,
    keep_aspect_ratio: bool,
    timestamp: Option<&str>,
    fmt: &str,
    ffmpeg_configured: &str,
) -> Result<(u32, u32), String> {
    let ffmpeg = resolve_tool_path("ffmpeg", ffmpeg_configured)
        .ok_or_else(|| "FFmpeg executable not found".to_string())?;

    let vf = if keep_aspect_ratio {
        format!("scale='min({width},iw)':'min({height},ih)':force_original_aspect_ratio=decrease")
    } else {
        format!("scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}")
    };

    let mut cmd = Command::new(ffmpeg);
    configure_std_command(&mut cmd);
    cmd.arg("-y");
    if let Some(ts) = timestamp {
        if !ts.trim().is_empty() {
            cmd.arg("-ss").arg(ts.trim());
        }
    }
    cmd.arg("-i")
        .arg(source_path)
        .arg("-frames:v")
        .arg("1")
        .arg("-vf")
        .arg(&vf);

    match fmt {
        "png" => {
            cmd.args(["-f", "image2", "-c:v", "png"]);
        }
        "webp" => {
            cmd.args(["-f", "webp", "-c:v", "libwebp", "-quality", "88"]);
        }
        _ => {
            cmd.args(["-f", "image2", "-q:v", "3"]);
        }
    }
    cmd.arg(tmp_dest);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute FFmpeg for thumbnail: {e}"))?;

    if !output.status.success() || !tmp_dest.is_file() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "FFmpeg failed to extract frame".to_string()
        } else {
            stderr
        });
    }

    let dims = image::image_dimensions(tmp_dest).unwrap_or((width, height));
    Ok(dims)
}

pub fn prepare_thumbnail_inputs(raw_path: &str) -> Result<(PathBuf, String, i64, u64), String> {
    let path = validate_existing_file(raw_path)?;
    let clean = clean_path_string(&path);
    let meta = std::fs::metadata(&path).map_err(|e| format!("Failed to read file metadata: {e}"))?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok((path, clean, mtime, meta.len()))
}

fn validate_export_dir(raw_dir: &str) -> Result<PathBuf, String> {
    let trimmed = raw_dir.trim();
    if trimmed.is_empty() {
        return Err("Output folder cannot be empty.".to_string());
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("Path traversal ('..') is not allowed in output folder.".to_string());
        }
    }
    std::fs::create_dir_all(&path)
        .map_err(|e| format!("Failed to create output directory: {e}"))?;
    Ok(path)
}

fn resolve_video_timestamp(
    source_path: &Path,
    raw_ts: &str,
    ffprobe_configured: &str,
) -> Result<String, String> {
    let trimmed = raw_ts.trim();
    if trimmed.is_empty() {
        return Ok("00:00:01".to_string());
    }
    if let Some(pct_str) = trimmed.strip_suffix('%') {
        let pct: f64 = pct_str
            .trim()
            .parse()
            .map_err(|_| format!("Invalid timestamp percentage '{trimmed}'"))?;
        if !(0.0..=100.0).contains(&pct) {
            return Err("Percentage timestamp must be between 0% and 100%.".to_string());
        }
        let ffprobe = resolve_tool_path("ffprobe", ffprobe_configured)
            .ok_or_else(|| "FFprobe is required for percentage video timestamps.".to_string())?;
        let mut cmd = Command::new(ffprobe);
        configure_std_command(&mut cmd);
        cmd.args([
            "-v",
            "quiet",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(source_path);
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to probe duration: {e}"))?;
        let dur: f64 = String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .unwrap_or(0.0);
        if dur <= 0.0 {
            return Ok("0".to_string());
        }
        let secs = ((dur * (pct / 100.0)).min((dur - 0.05).max(0.0))).max(0.0);
        return Ok(format!("{secs:.3}"));
    }

    // Reject shell metacharacters or unsafe tokens; allow digits, ':', '.'
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || c == ':' || c == '.')
    {
        return Err(format!(
            "Invalid timestamp '{trimmed}'. Use seconds (e.g. 2.5), HH:MM:SS, or percentage (e.g. 25%)."
        ));
    }
    Ok(trimmed.to_string())
}

fn generate_custom_thumbnail_file(
    source_path: &Path,
    dest_path: &Path,
    opts: &ThumbnailGenerateOptions,
    fmt: &str,
    settings: &AppSettings,
) -> Result<(u32, u32), String> {
    let kind = classify_path(source_path)
        .ok_or_else(|| "Unsupported media file type.".to_string())?;
    let width = opts.width.clamp(16, 4096);
    let height = opts.height.clamp(16, 4096);

    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create thumbnail directory: {e}"))?;
    }
    let tmp = dest_path.with_extension(format!("tmp.{fmt}"));

    let res = match kind {
        MediaKind::Audio => Err("Audio files do not support image thumbnail generation.".to_string()),
        MediaKind::Image => {
            if let Ok(img) = image::open(source_path) {
                let resized = if opts.keep_aspect_ratio {
                    img.resize(width, height, FilterType::Lanczos3)
                } else {
                    img.resize_to_fill(width, height, FilterType::Lanczos3)
                };
                let rw = resized.width();
                let rh = resized.height();
                match fmt {
                    "png" => resized
                        .save_with_format(&tmp, image::ImageFormat::Png)
                        .map_err(|e| format!("Failed to save PNG thumbnail: {e}"))?,
                    "webp" => resized
                        .save_with_format(&tmp, image::ImageFormat::WebP)
                        .map_err(|e| format!("Failed to save WebP thumbnail: {e}"))?,
                    _ => resized
                        .to_rgb8()
                        .save_with_format(&tmp, image::ImageFormat::Jpeg)
                        .map_err(|e| format!("Failed to save JPG thumbnail: {e}"))?,
                }
                Ok((rw, rh))
            } else {
                generate_ffmpeg_thumb(
                    source_path,
                    &tmp,
                    width,
                    height,
                    opts.keep_aspect_ratio,
                    None,
                    fmt,
                    &settings.ffmpeg_path,
                )
            }
        }
        MediaKind::Video => {
            let ts = resolve_video_timestamp(
                source_path,
                &opts.video_timestamp,
                &settings.ffprobe_path,
            )?;
            generate_ffmpeg_thumb(
                source_path,
                &tmp,
                width,
                height,
                opts.keep_aspect_ratio,
                Some(&ts),
                fmt,
                &settings.ffmpeg_path,
            )
        }
    };

    match res {
        Ok(dims) => {
            if dest_path.exists() {
                let _ = std::fs::remove_file(dest_path);
            }
            std::fs::rename(&tmp, dest_path)
                .map_err(|e| format!("Failed to finalize thumbnail file: {e}"))?;
            Ok(dims)
        }
        Err(err) => {
            let _ = std::fs::remove_file(&tmp);
            Err(err)
        }
    }
}

pub fn generate_batch_thumbnails_sync(
    input_paths: &[String],
    options: &ThumbnailGenerateOptions,
    settings: &AppSettings,
    cache_dir: &Path,
    conn: &Connection,
) -> Result<ThumbnailBatchResult, String> {
    if input_paths.is_empty() {
        return Err("No media files selected for thumbnail generation.".to_string());
    }
    let out_dir = validate_export_dir(&options.output_dir)?;
    let fmt = match options
        .output_format
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "png",
        "webp" => "webp",
        _ => "jpg",
    };

    let reserved = Arc::new(Mutex::new(HashSet::<String>::new()));
    let mut items = Vec::with_capacity(input_paths.len());
    let mut completed = 0usize;
    let mut failed = 0usize;

    for raw in input_paths {
        let (src_path, clean_in, mtime, size_bytes) = match prepare_thumbnail_inputs(raw) {
            Ok(v) => v,
            Err(err) => {
                failed += 1;
                items.push(ThumbnailItemResult {
                    input_path: raw.clone(),
                    output_path: None,
                    width: None,
                    height: None,
                    from_cache: false,
                    status: "failed".to_string(),
                    error: Some(err),
                });
                continue;
            }
        };

        let stem = src_path
            .file_stem()
            .map(|s| format!("{}_thumb", s.to_string_lossy()))
            .unwrap_or_else(|| "thumb".to_string());

        let export_path = {
            let mut guard = reserved.lock().unwrap();
            let mut attempt = 0usize;
            loop {
                let st = if attempt == 0 {
                    stem.clone()
                } else {
                    format!("{stem}_{attempt}")
                };
                let cand = resolve_non_colliding_output(&out_dir, &st, fmt, Some(&src_path));
                let key = clean_path_string(&cand).to_ascii_lowercase();
                if !guard.contains(&key) {
                    guard.insert(key);
                    break cand;
                }
                attempt += 1;
            }
        };

        let cache_key = compute_export_cache_key(&clean_in, mtime, size_bytes, options, fmt);
        if let Some(cached_path) = lookup_cached_thumbnail(conn, &cache_key) {
            if std::fs::copy(&cached_path, &export_path).is_ok() {
                let dims = image::image_dimensions(&export_path).ok();
                completed += 1;
                items.push(ThumbnailItemResult {
                    input_path: clean_in,
                    output_path: Some(clean_path_string(&export_path)),
                    width: dims.map(|d| d.0),
                    height: dims.map(|d| d.1),
                    from_cache: true,
                    status: "completed".to_string(),
                    error: None,
                });
                continue;
            }
        }

        let cache_file = cache_dir.join(format!("{cache_key}.{fmt}"));
        match generate_custom_thumbnail_file(&src_path, &cache_file, options, fmt, settings) {
            Ok((w, h)) => {
                let cache_str = clean_path_string(&cache_file);
                let _ = store_cached_thumbnail(conn, &cache_key, &clean_in, &cache_str, mtime, w, h);
                if let Err(err) = std::fs::copy(&cache_file, &export_path) {
                    failed += 1;
                    items.push(ThumbnailItemResult {
                        input_path: clean_in,
                        output_path: None,
                        width: None,
                        height: None,
                        from_cache: false,
                        status: "failed".to_string(),
                        error: Some(format!("Failed to write export thumbnail: {err}")),
                    });
                } else {
                    completed += 1;
                    items.push(ThumbnailItemResult {
                        input_path: clean_in,
                        output_path: Some(clean_path_string(&export_path)),
                        width: Some(w),
                        height: Some(h),
                        from_cache: false,
                        status: "completed".to_string(),
                        error: None,
                    });
                }
            }
            Err(err) => {
                failed += 1;
                items.push(ThumbnailItemResult {
                    input_path: clean_in,
                    output_path: None,
                    width: None,
                    height: None,
                    from_cache: false,
                    status: "failed".to_string(),
                    error: Some(err),
                });
            }
        }
    }

    Ok(ThumbnailBatchResult {
        total: items.len(),
        completed,
        failed,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_database;

    #[test]
    fn generates_and_caches_image_thumbnail() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("sample_日本.png");
        let img = image::RgbImage::from_fn(800, 600, |x, y| {
            image::Rgb([(x % 255) as u8, (y % 255) as u8, 128])
        });
        img.save(&src).unwrap();

        let cache_dir = dir.path().join("cache");
        let db = init_database(&dir.path().join("db.sqlite")).unwrap();

        let (_, clean, mtime, size) = prepare_thumbnail_inputs(&src.to_string_lossy()).unwrap();
        let key = compute_cache_key(&clean, mtime, size, 320);
        let dest = cache_dir.join(format!("{key}.jpg"));

        let (w, h) = generate_library_thumbnail_file(&src, &dest, 320, "").unwrap();
        assert_eq!(w, 320);
        assert_eq!(h, 240);
        assert!(dest.is_file());

        store_cached_thumbnail(&db, &key, &clean, &dest.to_string_lossy(), mtime, w, h).unwrap();
        let hit = lookup_cached_thumbnail(&db, &key);
        assert_eq!(hit.as_deref(), Some(dest.to_string_lossy().as_ref()));
    }

    #[test]
    fn batch_exports_custom_dimensions_video_frame_and_reuses_cache() {
        let settings = AppSettings::default();
        let Some(ffmpeg) = resolve_tool_path("ffmpeg", &settings.ffmpeg_path) else {
            return;
        };

        let dir = tempfile::tempdir().unwrap();
        let out_dir = dir.path().join("thumbs_out");
        let cache_dir = dir.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let db = init_database(&dir.path().join("db.sqlite")).unwrap();

        let img_path = dir.path().join("photo.png");
        let img = image::RgbImage::from_fn(600, 400, |_, _| image::Rgb([30, 140, 210]));
        img.save(&img_path).unwrap();

        let vid_path = dir.path().join("clip.mp4");
        let mut cmd = Command::new(ffmpeg);
        configure_std_command(&mut cmd);
        cmd.args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=2:size=640x360:rate=24",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&vid_path);
        assert!(cmd.output().unwrap().status.success());

        let opts = ThumbnailGenerateOptions {
            width: 240,
            height: 240,
            keep_aspect_ratio: false,
            video_timestamp: "50%".to_string(),
            output_format: "png".to_string(),
            output_dir: out_dir.to_string_lossy().to_string(),
        };

        let inputs = vec![
            img_path.to_string_lossy().to_string(),
            vid_path.to_string_lossy().to_string(),
        ];

        let res1 = generate_batch_thumbnails_sync(&inputs, &opts, &settings, &cache_dir, &db).unwrap();
        assert_eq!(res1.completed, 2);
        assert!(!res1.items[0].from_cache);
        assert!(!res1.items[1].from_cache);
        assert_eq!(res1.items[0].width, Some(240));
        assert_eq!(res1.items[0].height, Some(240));
        assert!(Path::new(res1.items[0].output_path.as_ref().unwrap()).is_file());
        assert!(Path::new(res1.items[1].output_path.as_ref().unwrap()).is_file());

        // Second run should hit cache and avoid output file collision
        let res2 = generate_batch_thumbnails_sync(&inputs, &opts, &settings, &cache_dir, &db).unwrap();
        assert_eq!(res2.completed, 2);
        assert!(res2.items[0].from_cache);
        assert!(res2.items[1].from_cache);
        assert!(res2.items[0].output_path.as_ref().unwrap().ends_with("photo_thumb_1.png"));
    }
}
