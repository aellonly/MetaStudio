use crate::models::{
    AppSettings, ConvertBatchResult, ConvertItemResult, ConvertOptions, ConvertProgressEvent,
    MediaKind,
};
use crate::paths::{
    clean_path_string, classify_path, paths_equal_case_aware, resolve_non_colliding_output,
    validate_existing_file,
};
use crate::tools::{configure_std_command, configure_tokio_command, resolve_tool_path};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::Semaphore;

fn is_image_target(fmt: &str) -> bool {
    matches!(fmt, "jpg" | "jpeg" | "png" | "webp" | "avif" | "bmp" | "tiff" | "gif")
}

fn is_video_target(fmt: &str) -> bool {
    matches!(fmt, "mp4" | "mkv" | "webm" | "mov")
}

fn is_audio_target(fmt: &str) -> bool {
    matches!(fmt, "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "opus")
}

fn validate_output_dir(raw_dir: &str) -> Result<PathBuf, String> {
    let trimmed = raw_dir.trim();
    if trimmed.is_empty() {
        return Err("Output folder cannot be empty.".to_string());
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!("Path traversal ('..') is not allowed in output folder: {trimmed}"));
        }
    }
    std::fs::create_dir_all(&path)
        .map_err(|e| format!("Failed to prepare output directory '{trimmed}': {e}"))?;
    if !path.is_dir() {
        return Err(format!("Output path is not a directory: {trimmed}"));
    }
    Ok(path)
}

fn probe_duration_secs(input: &Path, ffprobe_configured: &str) -> Option<f64> {
    let ffprobe = resolve_tool_path("ffprobe", ffprobe_configured)?;
    let mut cmd = std::process::Command::new(ffprobe);
    configure_std_command(&mut cmd);
    cmd.args([
        "-v",
        "quiet",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ])
    .arg(input);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    s.parse::<f64>().ok().filter(|d| *d > 0.0)
}

fn build_ffmpeg_args(
    input: &Path,
    source_kind: MediaKind,
    target_fmt: &str,
    tmp_output: &Path,
    options: &ConvertOptions,
) -> Result<Vec<String>, String> {
    if source_kind == MediaKind::Image && !is_image_target(target_fmt) {
        return Err(format!(
            "Cannot convert an image file to '.{target_fmt}' format."
        ));
    }
    if source_kind == MediaKind::Audio && !is_audio_target(target_fmt) {
        return Err(format!(
            "Cannot convert an audio file to '.{target_fmt}' format."
        ));
    }
    if source_kind == MediaKind::Video && is_image_target(target_fmt) {
        return Err(
            "To extract image frames from video, please use Thumbnail Generator.".to_string(),
        );
    }

    let q = options.quality.as_str();
    let bitrate = match options.audio_bitrate.as_str() {
        "320k" | "256k" | "192k" | "128k" | "96k" => options.audio_bitrate.as_str(),
        _ => "192k",
    };

    let mut args: Vec<String> = vec![
        "-y".to_string(),
        "-i".to_string(),
        clean_path_string(input),
    ];

    if is_image_target(target_fmt) {
        args.push("-frames:v".to_string());
        args.push("1".to_string());
        match target_fmt {
            "jpg" | "jpeg" => {
                let qv = match q {
                    "high" => "2",
                    "low" => "8",
                    _ => "4",
                };
                args.extend(["-q:v".into(), qv.into()]);
            }
            "webp" => {
                let qual = match q {
                    "high" => "92",
                    "low" => "65",
                    _ => "82",
                };
                args.extend(["-c:v".into(), "libwebp".into(), "-quality".into(), qual.into()]);
            }
            "png" => {
                args.extend(["-compression_level".into(), "6".into()]);
            }
            "avif" => {
                let crf = match q {
                    "high" => "22",
                    "low" => "40",
                    _ => "30",
                };
                args.extend([
                    "-c:v".into(),
                    "libaom-av1".into(),
                    "-crf".into(),
                    crf.into(),
                    "-still-picture".into(),
                    "1".into(),
                ]);
            }
            _ => {}
        }
    } else if is_video_target(target_fmt) {
        args.extend(["-progress".into(), "pipe:1".into(), "-nostats".into()]);

        let max_h = match options.video_resolution.as_str() {
            "2160p" => Some(2160),
            "1080p" => Some(1080),
            "720p" => Some(720),
            "480p" => Some(480),
            _ => None,
        };
        if let Some(h) = max_h {
            // Preserve aspect ratio, never upscale beyond source height, ensure even width/height
            args.extend([
                "-vf".into(),
                format!("scale=-2:'min({h},trunc(ih/2)*2)'"),
            ]);
        }

        match target_fmt {
            "mp4" | "mov" | "mkv" => {
                let crf = match q {
                    "high" => "18",
                    "low" => "28",
                    _ => "23",
                };
                args.extend([
                    "-c:v".into(),
                    "libx264".into(),
                    "-pix_fmt".into(),
                    "yuv420p".into(),
                    "-crf".into(),
                    crf.into(),
                    "-preset".into(),
                    "medium".into(),
                    "-c:a".into(),
                    "aac".into(),
                    "-b:a".into(),
                    bitrate.into(),
                ]);
                if target_fmt == "mp4" || target_fmt == "mov" {
                    args.extend(["-movflags".into(), "+faststart".into()]);
                }
            }
            "webm" => {
                let crf = match q {
                    "high" => "24",
                    "low" => "38",
                    _ => "31",
                };
                args.extend([
                    "-c:v".into(),
                    "libvpx-vp9".into(),
                    "-crf".into(),
                    crf.into(),
                    "-b:v".into(),
                    "0".into(),
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    bitrate.into(),
                ]);
            }
            _ => {}
        }
    } else if is_audio_target(target_fmt) {
        args.extend([
            "-progress".into(),
            "pipe:1".into(),
            "-nostats".into(),
            "-vn".into(),
        ]);
        match target_fmt {
            "mp3" => {
                args.extend(["-c:a".into(), "libmp3lame".into(), "-b:a".into(), bitrate.into()]);
            }
            "m4a" | "aac" => {
                args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), bitrate.into()]);
            }
            "flac" => {
                args.extend(["-c:a".into(), "flac".into()]);
            }
            "wav" => {
                args.extend(["-c:a".into(), "pcm_s16le".into()]);
            }
            "ogg" => {
                args.extend(["-c:a".into(), "libvorbis".into(), "-b:a".into(), bitrate.into()]);
            }
            "opus" => {
                args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), bitrate.into()]);
            }
            _ => {}
        }
    } else {
        return Err(format!("Unsupported target format: '{target_fmt}'"));
    }

    args.push(clean_path_string(tmp_output));
    Ok(args)
}

fn reserve_unique_output(
    out_dir: &Path,
    stem: &str,
    target_ext: &str,
    source_path: &Path,
    reserved: &Mutex<HashSet<String>>,
) -> Result<PathBuf, String> {
    let mut guard = reserved
        .lock()
        .map_err(|_| "Output path reservation lock poisoned".to_string())?;
    let mut attempt = 0usize;
    loop {
        let candidate_stem = if attempt == 0 {
            stem.to_string()
        } else {
            format!("{stem}_{attempt}")
        };
        let candidate = resolve_non_colliding_output(
            out_dir,
            &candidate_stem,
            target_ext,
            Some(source_path),
        );
        let clean_key = {
            let s = clean_path_string(&candidate);
            #[cfg(windows)]
            {
                s.to_ascii_lowercase()
            }
            #[cfg(not(windows))]
            {
                s
            }
        };
        if !guard.contains(&clean_key) && !paths_equal_case_aware(&candidate, source_path) {
            guard.insert(clean_key);
            return Ok(candidate);
        }
        attempt += 1;
    }
}

async fn convert_single_file<F>(
    job_id: &str,
    raw_input: &str,
    out_dir: &Path,
    options: &ConvertOptions,
    settings: &AppSettings,
    reserved_outputs: &Mutex<HashSet<String>>,
    cancel_flag: &AtomicBool,
    emit_progress: &F,
) -> ConvertItemResult
where
    F: Fn(ConvertProgressEvent) + Send + Sync,
{
    if cancel_flag.load(Ordering::Relaxed) {
        return ConvertItemResult {
            input_path: raw_input.to_string(),
            output_path: None,
            status: "cancelled".to_string(),
            error: Some("Cancelled before start".to_string()),
        };
    }

    let input_path = match validate_existing_file(raw_input) {
        Ok(p) => p,
        Err(err) => {
            emit_progress(ConvertProgressEvent {
                job_id: job_id.to_string(),
                input_path: raw_input.to_string(),
                output_path: None,
                status: "failed".to_string(),
                percent: 0.0,
                error: Some(err.clone()),
            });
            return ConvertItemResult {
                input_path: raw_input.to_string(),
                output_path: None,
                status: "failed".to_string(),
                error: Some(err),
            };
        }
    };

    let clean_input = clean_path_string(&input_path);
    let Some(source_kind) = classify_path(&input_path) else {
        let err = "Unsupported input media file type.".to_string();
        return ConvertItemResult {
            input_path: clean_input,
            output_path: None,
            status: "failed".to_string(),
            error: Some(err),
        };
    };

    let target_fmt = options.output_format.trim().trim_start_matches('.').to_ascii_lowercase();
    let stem = input_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "converted".to_string());

    let final_output = match reserve_unique_output(
        out_dir,
        &stem,
        &target_fmt,
        &input_path,
        reserved_outputs,
    ) {
        Ok(p) => p,
        Err(err) => {
            return ConvertItemResult {
                input_path: clean_input,
                output_path: None,
                status: "failed".to_string(),
                error: Some(err),
            };
        }
    };
    let final_output_str = clean_path_string(&final_output);

    let uid = uuid::Uuid::new_v4().simple().to_string();
    let tmp_output = out_dir.join(format!(".metastudio_conv_{uid}.{target_fmt}"));

    let args = match build_ffmpeg_args(&input_path, source_kind, &target_fmt, &tmp_output, options) {
        Ok(a) => a,
        Err(err) => {
            emit_progress(ConvertProgressEvent {
                job_id: job_id.to_string(),
                input_path: clean_input.clone(),
                output_path: Some(final_output_str),
                status: "failed".to_string(),
                percent: 0.0,
                error: Some(err.clone()),
            });
            return ConvertItemResult {
                input_path: clean_input,
                output_path: None,
                status: "failed".to_string(),
                error: Some(err),
            };
        }
    };

    let Some(ffmpeg_bin) = resolve_tool_path("ffmpeg", &settings.ffmpeg_path) else {
        let err = "FFmpeg executable not found.".to_string();
        return ConvertItemResult {
            input_path: clean_input,
            output_path: None,
            status: "failed".to_string(),
            error: Some(err),
        };
    };

    let total_duration = if source_kind != MediaKind::Image {
        probe_duration_secs(&input_path, &settings.ffprobe_path)
    } else {
        None
    };

    emit_progress(ConvertProgressEvent {
        job_id: job_id.to_string(),
        input_path: clean_input.clone(),
        output_path: Some(final_output_str.clone()),
        status: "running".to_string(),
        percent: 2.0,
        error: None,
    });

    let mut cmd = Command::new(ffmpeg_bin);
    configure_tokio_command(&mut cmd);
    cmd.args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => {
            let msg = format!("Failed to spawn FFmpeg: {err}");
            return ConvertItemResult {
                input_path: clean_input,
                output_path: None,
                status: "failed".to_string(),
                error: Some(msg),
            };
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let stderr_task = tokio::spawn(async move {
        let mut buf = String::new();
        if let Some(err_stream) = stderr {
            let mut reader = BufReader::new(err_stream).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                if !buf.is_empty() {
                    buf.push('\n');
                }
                buf.push_str(&line);
                if buf.len() > 2000 {
                    let drain_len = buf.len() - 1500;
                    buf.drain(..drain_len);
                }
            }
        }
        buf
    });

    let mut cancelled_mid = false;
    if let Some(out_stream) = stdout {
        let mut lines = BufReader::new(out_stream).lines();
        let mut last_emit = std::time::Instant::now();
        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                cancelled_mid = true;
                let _ = child.kill().await;
                break;
            }
            tokio::select! {
                line_res = lines.next_line() => {
                    match line_res {
                        Ok(Some(line)) => {
                            if let Some(us_str) = line.strip_prefix("out_time_us=") {
                                if let (Ok(us), Some(dur)) = (us_str.trim().parse::<f64>(), total_duration) {
                                    let pct = ((us / 1_000_000.0) / dur * 100.0).clamp(2.0, 99.0);
                                    if last_emit.elapsed().as_millis() >= 150 {
                                        last_emit = std::time::Instant::now();
                                        emit_progress(ConvertProgressEvent {
                                            job_id: job_id.to_string(),
                                            input_path: clean_input.clone(),
                                            output_path: Some(final_output_str.clone()),
                                            status: "running".to_string(),
                                            percent: (pct * 10.0).round() / 10.0,
                                            error: None,
                                        });
                                    }
                                }
                            }
                        }
                        _ => break,
                    }
                }
                _ = tokio::time::sleep(std::time::Duration::from_millis(120)) => {
                    if cancel_flag.load(Ordering::Relaxed) {
                        cancelled_mid = true;
                        let _ = child.kill().await;
                        break;
                    }
                }
            }
        }
    }

    let status = child.wait().await;
    let stderr_tail = stderr_task.await.unwrap_or_default();

    if cancelled_mid || cancel_flag.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&tmp_output);
        emit_progress(ConvertProgressEvent {
            job_id: job_id.to_string(),
            input_path: clean_input.clone(),
            output_path: None,
            status: "cancelled".to_string(),
            percent: 0.0,
            error: Some("Cancelled".to_string()),
        });
        return ConvertItemResult {
            input_path: clean_input,
            output_path: None,
            status: "cancelled".to_string(),
            error: Some("Cancelled".to_string()),
        };
    }

    match status {
        Ok(exit) if exit.success() && tmp_output.is_file() => {
            let final_safe = if final_output.exists() {
                resolve_non_colliding_output(out_dir, &stem, &target_fmt, Some(&input_path))
            } else {
                final_output
            };
            if let Err(err) = std::fs::rename(&tmp_output, &final_safe) {
                let _ = std::fs::remove_file(&tmp_output);
                let msg = format!("Converted file could not be finalized: {err}");
                emit_progress(ConvertProgressEvent {
                    job_id: job_id.to_string(),
                    input_path: clean_input.clone(),
                    output_path: None,
                    status: "failed".to_string(),
                    percent: 0.0,
                    error: Some(msg.clone()),
                });
                return ConvertItemResult {
                    input_path: clean_input,
                    output_path: None,
                    status: "failed".to_string(),
                    error: Some(msg),
                };
            }

            let resolved_str = clean_path_string(&final_safe);
            emit_progress(ConvertProgressEvent {
                job_id: job_id.to_string(),
                input_path: clean_input.clone(),
                output_path: Some(resolved_str.clone()),
                status: "completed".to_string(),
                percent: 100.0,
                error: None,
            });
            ConvertItemResult {
                input_path: clean_input,
                output_path: Some(resolved_str),
                status: "completed".to_string(),
                error: None,
            }
        }
        Ok(exit) => {
            let _ = std::fs::remove_file(&tmp_output);
            let msg = if stderr_tail.trim().is_empty() {
                format!("FFmpeg exited with status {exit}")
            } else {
                stderr_tail.lines().last().unwrap_or("FFmpeg error").trim().to_string()
            };
            emit_progress(ConvertProgressEvent {
                job_id: job_id.to_string(),
                input_path: clean_input.clone(),
                output_path: None,
                status: "failed".to_string(),
                percent: 0.0,
                error: Some(msg.clone()),
            });
            ConvertItemResult {
                input_path: clean_input,
                output_path: None,
                status: "failed".to_string(),
                error: Some(msg),
            }
        }
        Err(err) => {
            let _ = std::fs::remove_file(&tmp_output);
            let msg = format!("Failed to wait on FFmpeg process: {err}");
            ConvertItemResult {
                input_path: clean_input,
                output_path: None,
                status: "failed".to_string(),
                error: Some(msg),
            }
        }
    }
}

pub async fn run_conversion_batch<F>(
    job_id: String,
    input_paths: Vec<String>,
    options: ConvertOptions,
    settings: AppSettings,
    cancel_flag: Arc<AtomicBool>,
    emit_progress: F,
) -> Result<ConvertBatchResult, String>
where
    F: Fn(ConvertProgressEvent) + Send + Sync + 'static,
{
    if input_paths.is_empty() {
        return Err("No input files selected for conversion.".to_string());
    }
    if resolve_tool_path("ffmpeg", &settings.ffmpeg_path).is_none() {
        return Err("FFmpeg executable not found. Configure it in Settings.".to_string());
    }

    let out_dir = validate_output_dir(&options.output_dir)?;
    let semaphore = Arc::new(Semaphore::new(settings.max_concurrency.clamp(1, 8)));
    let reserved = Arc::new(Mutex::new(HashSet::new()));
    let emitter = Arc::new(emit_progress);

    for p in &input_paths {
        emitter(ConvertProgressEvent {
            job_id: job_id.clone(),
            input_path: p.clone(),
            output_path: None,
            status: "queued".to_string(),
            percent: 0.0,
            error: None,
        });
    }

    let mut handles = Vec::with_capacity(input_paths.len());
    for raw in input_paths {
        let sem = semaphore.clone();
        let jid = job_id.clone();
        let odir = out_dir.clone();
        let opts = options.clone();
        let st = settings.clone();
        let resv = reserved.clone();
        let cflag = cancel_flag.clone();
        let em = emitter.clone();

        handles.push(tokio::spawn(async move {
            let _permit = sem.acquire().await;
            convert_single_file(&jid, &raw, &odir, &opts, &st, &resv, &cflag, &*em).await
        }));
    }

    let mut items = Vec::with_capacity(handles.len());
    for h in handles {
        match h.await {
            Ok(item) => items.push(item),
            Err(err) => items.push(ConvertItemResult {
                input_path: String::new(),
                output_path: None,
                status: "failed".to_string(),
                error: Some(format!("Worker panicked: {err}")),
            }),
        }
    }

    let completed = items.iter().filter(|i| i.status == "completed").count();
    let failed = items.iter().filter(|i| i.status == "failed").count();
    let cancelled = items.iter().filter(|i| i.status == "cancelled").count();

    Ok(ConvertBatchResult {
        job_id,
        total: items.len(),
        completed,
        failed,
        cancelled,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn converts_image_and_audio_safely_without_overwrite() {
        let settings = AppSettings::default();
        if resolve_tool_path("ffmpeg", &settings.ffmpeg_path).is_none() {
            return;
        }

        let in_dir = tempfile::tempdir().unwrap();
        let out_dir = tempfile::tempdir().unwrap();

        let png = in_dir.path().join("graphic.png");
        let img = image::RgbImage::from_fn(400, 300, |_, _| image::Rgb([100, 180, 90]));
        img.save(&png).unwrap();

        let opts = ConvertOptions {
            output_format: "webp".to_string(),
            quality: "medium".to_string(),
            video_resolution: "original".to_string(),
            audio_bitrate: "192k".to_string(),
            output_dir: out_dir.path().to_string_lossy().to_string(),
        };

        let flag = Arc::new(AtomicBool::new(false));
        let res1 = run_conversion_batch(
            "job1".to_string(),
            vec![png.to_string_lossy().to_string()],
            opts.clone(),
            settings.clone(),
            flag.clone(),
            |_| {},
        )
        .await
        .unwrap();

        assert_eq!(res1.completed, 1);
        let out1 = PathBuf::from(res1.items[0].output_path.as_ref().unwrap());
        assert!(out1.is_file());
        assert_eq!(out1.file_name().unwrap().to_string_lossy(), "graphic.webp");

        // Second run to same folder must avoid collision (graphic_1.webp)
        let res2 = run_conversion_batch(
            "job2".to_string(),
            vec![png.to_string_lossy().to_string()],
            opts,
            settings.clone(),
            flag,
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(res2.completed, 1);
        let out2 = PathBuf::from(res2.items[0].output_path.as_ref().unwrap());
        assert_eq!(out2.file_name().unwrap().to_string_lossy(), "graphic_1.webp");
        assert!(png.is_file());
    }

    #[tokio::test]
    async fn cancels_conversion_and_reports_incompatible_format() {
        let settings = AppSettings::default();
        let Some(ffmpeg) = resolve_tool_path("ffmpeg", &settings.ffmpeg_path) else {
            return;
        };

        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("tone.wav");
        let mut cmd = std::process::Command::new(ffmpeg);
        configure_std_command(&mut cmd);
        cmd.args(["-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
            .arg(&wav);
        assert!(cmd.output().unwrap().status.success());

        // Incompatible: audio -> png
        let bad_opts = ConvertOptions {
            output_format: "png".to_string(),
            quality: "medium".to_string(),
            video_resolution: "original".to_string(),
            audio_bitrate: "192k".to_string(),
            output_dir: dir.path().to_string_lossy().to_string(),
        };
        let res_bad = run_conversion_batch(
            "job_bad".to_string(),
            vec![wav.to_string_lossy().to_string()],
            bad_opts,
            settings.clone(),
            Arc::new(AtomicBool::new(false)),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(res_bad.failed, 1);

        // Pre-cancelled job
        let mp3_opts = ConvertOptions {
            output_format: "mp3".to_string(),
            quality: "medium".to_string(),
            video_resolution: "original".to_string(),
            audio_bitrate: "192k".to_string(),
            output_dir: dir.path().to_string_lossy().to_string(),
        };
        let cancel_flag = Arc::new(AtomicBool::new(true));
        let res_cancel = run_conversion_batch(
            "job_cancel".to_string(),
            vec![wav.to_string_lossy().to_string()],
            mp3_opts,
            settings,
            cancel_flag,
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(res_cancel.cancelled, 1);
    }
}
