use crate::models::{
    AppSettings, BulkMetadataEditResult, EditableMetadata, MediaKind, MediaMetadata,
    MetadataCapabilities, MetadataEditOutcome, MetadataPatch, MetadataTag,
};
use crate::paths::{clean_path_string, classify_path, validate_existing_file};
use crate::tools::{configure_std_command, resolve_tool_path};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::UNIX_EPOCH;
use tempfile::NamedTempFile;

pub fn capabilities_for_extension(
    ext: &str,
    has_exiftool: bool,
    has_ffmpeg: bool,
) -> MetadataCapabilities {
    let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let vec_of = |items: &[&str]| items.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();

    match lower.as_str() {
        "jpg" | "jpeg" | "tiff" | "tif" | "dng" => MetadataCapabilities {
            can_edit: has_exiftool,
            editor_backend: if has_exiftool { "exiftool" } else { "none" }.to_string(),
            supported_fields: vec_of(&[
                "title",
                "artist",
                "description",
                "copyright",
                "keywords",
                "rating",
                "dateTaken",
                "cameraMake",
                "cameraModel",
            ]),
            notes: if has_exiftool {
                "Writes EXIF, IPTC, and XMP tags via ExifTool.".to_string()
            } else {
                "ExifTool is required to edit EXIF/XMP metadata for this format.".to_string()
            },
        },
        "png" | "webp" | "heic" | "heif" | "avif" | "gif" => MetadataCapabilities {
            can_edit: has_exiftool,
            editor_backend: if has_exiftool { "exiftool" } else { "none" }.to_string(),
            supported_fields: vec_of(&[
                "title",
                "artist",
                "description",
                "copyright",
                "keywords",
                "rating",
                "dateTaken",
            ]),
            notes: if has_exiftool {
                "Writes XMP/text metadata chunks via ExifTool.".to_string()
            } else {
                "ExifTool is required to edit metadata for this format.".to_string()
            },
        },
        "mp4" | "m4v" | "mov" | "m4a" | "3gp" => MetadataCapabilities {
            can_edit: has_exiftool,
            editor_backend: if has_exiftool { "exiftool" } else { "none" }.to_string(),
            supported_fields: vec_of(&[
                "title",
                "artist",
                "album",
                "description",
                "copyright",
                "keywords",
                "dateTaken",
            ]),
            notes: if has_exiftool {
                "Writes QuickTime and XMP metadata atoms via ExifTool without re-encoding."
                    .to_string()
            } else {
                "ExifTool is required to edit QuickTime/MP4 metadata atoms.".to_string()
            },
        },
        "mp3" | "flac" | "ogg" | "opus" => MetadataCapabilities {
            can_edit: has_ffmpeg,
            editor_backend: if has_ffmpeg { "ffmpeg" } else { "none" }.to_string(),
            supported_fields: vec_of(&[
                "title",
                "artist",
                "album",
                "description",
                "copyright",
                "keywords",
                "dateTaken",
            ]),
            notes: if has_ffmpeg {
                "Writes ID3/Vorbis tags via FFmpeg stream-copy remux (no audio re-encoding)."
                    .to_string()
            } else {
                "FFmpeg is required to edit audio container tags.".to_string()
            },
        },
        "wav" | "aiff" => MetadataCapabilities {
            can_edit: has_ffmpeg,
            editor_backend: if has_ffmpeg { "ffmpeg" } else { "none" }.to_string(),
            supported_fields: vec_of(&[
                "title",
                "artist",
                "album",
                "description",
                "copyright",
                "dateTaken",
            ]),
            notes: if has_ffmpeg {
                "Writes RIFF/AIFF container metadata via FFmpeg stream copy.".to_string()
            } else {
                "FFmpeg is required to edit audio container metadata.".to_string()
            },
        },
        "mkv" | "webm" | "avi" | "wmv" => MetadataCapabilities {
            can_edit: has_ffmpeg,
            editor_backend: if has_ffmpeg { "ffmpeg" } else { "none" }.to_string(),
            supported_fields: vec_of(&["title", "artist", "description", "copyright", "dateTaken"]),
            notes: if has_ffmpeg {
                "Writes container metadata via FFmpeg stream copy (no video re-encoding)."
                    .to_string()
            } else {
                "FFmpeg is required to edit metadata for this video container.".to_string()
            },
        },
        _ => MetadataCapabilities {
            can_edit: false,
            editor_backend: "none".to_string(),
            supported_fields: Vec::new(),
            notes: format!(
                "Format '.{lower}' is inspect-only; metadata editing is disabled to protect file integrity."
            ),
        },
    }
}

fn file_stats(path: &Path) -> Result<(u64, i64), String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("Failed to read file metadata: {e}"))?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok((meta.len(), mtime))
}

fn run_ffprobe(path: &Path, ffprobe_configured: &str) -> Result<Value, String> {
    let ffprobe = resolve_tool_path("ffprobe", ffprobe_configured)
        .ok_or_else(|| "FFprobe executable was not found.".to_string())?;

    let mut cmd = Command::new(ffprobe);
    configure_std_command(&mut cmd);
    cmd.args([
        "-v",
        "quiet",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
    ])
    .arg(path);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute FFprobe: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("FFprobe exited with status {}", output.status)
        } else {
            stderr
        });
    }

    serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse FFprobe JSON output: {e}"))
}

fn run_exiftool_json(path: &Path, exiftool_configured: &str) -> Result<Value, String> {
    let exiftool = resolve_tool_path("exiftool", exiftool_configured)
        .ok_or_else(|| "ExifTool executable was not found.".to_string())?;

    let clean = clean_path_string(path);
    let mut arg_file = NamedTempFile::new()
        .map_err(|e| format!("Failed to create ExifTool argument file: {e}"))?;
    let content = format!("-charset\nfilename=utf8\n-charset\nutf8\n-j\n-G0\n-s\n{clean}\n");
    arg_file
        .write_all(content.as_bytes())
        .map_err(|e| format!("Failed to write ExifTool argument file: {e}"))?;

    let mut cmd = Command::new(exiftool);
    configure_std_command(&mut cmd);
    cmd.arg("-@").arg(arg_file.path());

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute ExifTool: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("ExifTool exited with status {}", output.status)
        } else {
            stderr
        });
    }

    let arr: Vec<Value> = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("Failed to parse ExifTool JSON output: {e}"))?;
    arr.into_iter()
        .next()
        .ok_or_else(|| "ExifTool returned empty JSON array".to_string())
}

fn parse_fps_fraction(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "0/0" {
        return None;
    }
    if let Some((num_s, den_s)) = trimmed.split_once('/') {
        let num: f64 = num_s.parse().ok()?;
        let den: f64 = den_s.parse().ok()?;
        if den > 0.0 && num > 0.0 {
            return Some((num / den * 100.0).round() / 100.0);
        }
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| *v > 0.0)
}

fn json_val_to_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .map(json_val_to_string)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(map) => serde_json::to_string(map).unwrap_or_default(),
    }
}

fn first_non_empty(map: &HashMap<String, String>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(v) = map.get(&key.to_ascii_lowercase()) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub fn inspect_fresh_metadata(
    raw_path: &str,
    settings: &AppSettings,
) -> Result<MediaMetadata, String> {
    let path = validate_existing_file(raw_path)?;
    let clean = clean_path_string(&path);
    let media_kind = classify_path(&path)
        .ok_or_else(|| format!("Unsupported media extension for '{}'", clean))?;
    let filename = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let (size_bytes, modified_at) = file_stats(&path)?;

    let has_exiftool = resolve_tool_path("exiftool", &settings.exiftool_path).is_some();
    let has_ffmpeg = resolve_tool_path("ffmpeg", &settings.ffmpeg_path).is_some();
    let has_ffprobe = resolve_tool_path("ffprobe", &settings.ffprobe_path).is_some();

    let mut warnings = Vec::new();
    let mut raw_tags: Vec<MetadataTag> = Vec::new();
    let mut flat_lookup: HashMap<String, String> = HashMap::new();

    let mut width: Option<u32> = None;
    let mut height: Option<u32> = None;
    let mut duration_secs: Option<f64> = None;
    let mut fps: Option<f64> = None;
    let mut bitrate_bps: Option<u64> = None;
    let mut video_codec: Option<String> = None;
    let mut audio_codec: Option<String> = None;
    let mut sample_rate: Option<u32> = None;
    let mut channels: Option<u32> = None;
    let mut pixel_format: Option<String> = None;
    let mut format_name: Option<String> = None;

    if has_ffprobe {
        match run_ffprobe(&path, &settings.ffprobe_path) {
            Ok(probe) => {
                if let Some(format) = probe.get("format") {
                    format_name = format
                        .get("format_long_name")
                        .or_else(|| format.get("format_name"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());

                    if let Some(d) = format
                        .get("duration")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<f64>().ok())
                    {
                        duration_secs = Some((d * 100.0).round() / 100.0);
                    }
                    if let Some(b) = format
                        .get("bit_rate")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<u64>().ok())
                    {
                        bitrate_bps = Some(b);
                    }
                    if let Some(tags) = format.get("tags").and_then(|v| v.as_object()) {
                        for (k, v) in tags {
                            let val_s = json_val_to_string(v);
                            if !val_s.is_empty() {
                                raw_tags.push(MetadataTag {
                                    group: "Container".to_string(),
                                    key: k.clone(),
                                    value: val_s.clone(),
                                });
                                flat_lookup.insert(
                                    format!("container:{}", k.to_ascii_lowercase()),
                                    val_s,
                                );
                            }
                        }
                    }
                }

                if let Some(streams) = probe.get("streams").and_then(|v| v.as_array()) {
                    for stream in streams {
                        let codec_type = stream
                            .get("codec_type")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        let codec_name = stream
                            .get("codec_name")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string());

                        if codec_type == "video" && video_codec.is_none() {
                            video_codec = codec_name;
                            width = stream
                                .get("width")
                                .and_then(|v| v.as_u64())
                                .map(|n| n as u32);
                            height = stream
                                .get("height")
                                .and_then(|v| v.as_u64())
                                .map(|n| n as u32);
                            pixel_format = stream
                                .get("pix_fmt")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            if media_kind == MediaKind::Video {
                                fps = stream
                                    .get("avg_frame_rate")
                                    .and_then(|v| v.as_str())
                                    .and_then(parse_fps_fraction)
                                    .or_else(|| {
                                        stream
                                            .get("r_frame_rate")
                                            .and_then(|v| v.as_str())
                                            .and_then(parse_fps_fraction)
                                    });
                            }
                            if duration_secs.is_none() {
                                duration_secs = stream
                                    .get("duration")
                                    .and_then(|v| v.as_str())
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|d| (d * 100.0).round() / 100.0);
                            }
                        } else if codec_type == "audio" && audio_codec.is_none() {
                            audio_codec = codec_name;
                            sample_rate = stream
                                .get("sample_rate")
                                .and_then(|v| v.as_str())
                                .and_then(|s| s.parse::<u32>().ok());
                            channels = stream
                                .get("channels")
                                .and_then(|v| v.as_u64())
                                .map(|n| n as u32);
                            if bitrate_bps.is_none() {
                                bitrate_bps = stream
                                    .get("bit_rate")
                                    .and_then(|v| v.as_str())
                                    .and_then(|s| s.parse::<u64>().ok());
                            }
                            if duration_secs.is_none() {
                                duration_secs = stream
                                    .get("duration")
                                    .and_then(|v| v.as_str())
                                    .and_then(|s| s.parse::<f64>().ok())
                                    .map(|d| (d * 100.0).round() / 100.0);
                            }
                        }

                        if let Some(tags) = stream.get("tags").and_then(|v| v.as_object()) {
                            for (k, v) in tags {
                                let val_s = json_val_to_string(v);
                                if !val_s.is_empty() {
                                    flat_lookup
                                        .entry(format!("stream:{}", k.to_ascii_lowercase()))
                                        .or_insert(val_s);
                                }
                            }
                        }
                    }
                }
            }
            Err(err) => {
                if media_kind != MediaKind::Image {
                    warnings.push(format!("FFprobe warning: {err}"));
                }
            }
        }
    } else if media_kind != MediaKind::Image {
        warnings.push("FFprobe is not configured; stream metadata may be incomplete.".to_string());
    }

    if media_kind == MediaKind::Image && (width.is_none() || height.is_none()) {
        if let Ok((w, h)) = image::image_dimensions(&path) {
            width = Some(w);
            height = Some(h);
        }
    }

    let mut mime_type: Option<String> = None;

    if has_exiftool {
        match run_exiftool_json(&path, &settings.exiftool_path) {
            Ok(Value::Object(obj)) => {
                for (full_key, val) in obj {
                    if full_key == "SourceFile" || full_key == "ExifTool:ExifToolVersion" {
                        continue;
                    }
                    let val_s = json_val_to_string(&val);
                    if val_s.is_empty() {
                        continue;
                    }
                    let (group, key) = match full_key.split_once(':') {
                        Some((g, k)) => (g.to_string(), k.to_string()),
                        None => ("General".to_string(), full_key.clone()),
                    };
                    if full_key == "File:MIMEType" {
                        mime_type = Some(val_s.clone());
                    }
                    flat_lookup.insert(full_key.to_ascii_lowercase(), val_s.clone());
                    flat_lookup
                        .entry(key.to_ascii_lowercase())
                        .or_insert(val_s.clone());
                    raw_tags.push(MetadataTag {
                        group,
                        key,
                        value: val_s,
                    });
                }
            }
            Ok(_) => warnings.push("ExifTool returned unexpected JSON format.".to_string()),
            Err(err) => warnings.push(format!("ExifTool warning: {err}")),
        }
    } else {
        warnings.push("ExifTool is not configured; EXIF/XMP inspection is limited.".to_string());
    }

    if width.is_none() {
        width = first_non_empty(&flat_lookup, &["file:imagewidth", "exif:imagewidth", "imagewidth"])
            .and_then(|s| s.parse::<u32>().ok());
    }
    if height.is_none() {
        height = first_non_empty(
            &flat_lookup,
            &["file:imageheight", "exif:imageheight", "imageheight"],
        )
        .and_then(|s| s.parse::<u32>().ok());
    }

    let camera_make = first_non_empty(&flat_lookup, &["exif:make", "make"]);
    let camera_model = first_non_empty(&flat_lookup, &["exif:model", "model"]);
    let lens_model = first_non_empty(&flat_lookup, &["exif:lensmodel", "xmp:lens", "lensmodel"]);
    let iso = first_non_empty(&flat_lookup, &["exif:iso", "iso"]);
    let aperture = first_non_empty(&flat_lookup, &["exif:fnumber", "composite:aperture", "fnumber"]);
    let shutter_speed = first_non_empty(
        &flat_lookup,
        &["exif:exposuretime", "composite:shutterspeed", "exposuretime"],
    );
    let focal_length = first_non_empty(&flat_lookup, &["exif:focallength", "focallength"]);
    let date_taken = first_non_empty(
        &flat_lookup,
        &[
            "exif:datetimeoriginal",
            "exif:createdate",
            "xmp:createdate",
            "quicktime:createdate",
            "container:date",
            "container:creation_time",
            "datetimeoriginal",
        ],
    );

    let editable_fields = EditableMetadata {
        title: first_non_empty(
            &flat_lookup,
            &[
                "xmp:title",
                "quicktime:title",
                "id3:title",
                "iptc:objectname",
                "container:title",
                "title",
            ],
        )
        .unwrap_or_default(),
        artist: first_non_empty(
            &flat_lookup,
            &[
                "exif:artist",
                "xmp:creator",
                "quicktime:artist",
                "id3:artist",
                "container:artist",
                "artist",
            ],
        )
        .unwrap_or_default(),
        album: first_non_empty(
            &flat_lookup,
            &[
                "quicktime:album",
                "id3:album",
                "xmp:album",
                "container:album",
                "album",
            ],
        )
        .unwrap_or_default(),
        description: first_non_empty(
            &flat_lookup,
            &[
                "exif:imagedescription",
                "xmp:description",
                "iptc:caption-abstract",
                "quicktime:comment",
                "quicktime:description",
                "container:comment",
                "container:description",
                "imagedescription",
                "description",
            ],
        )
        .unwrap_or_default(),
        copyright: first_non_empty(
            &flat_lookup,
            &[
                "exif:copyright",
                "xmp:rights",
                "iptc:copyrightnotice",
                "quicktime:copyright",
                "container:copyright",
                "copyright",
            ],
        )
        .unwrap_or_default(),
        keywords: first_non_empty(
            &flat_lookup,
            &[
                "iptc:keywords",
                "xmp:subject",
                "quicktime:genre",
                "id3:genre",
                "container:genre",
                "keywords",
            ],
        )
        .unwrap_or_default(),
        rating: first_non_empty(&flat_lookup, &["xmp:rating", "rating"]).unwrap_or_default(),
        date_taken: date_taken.clone().unwrap_or_default(),
        camera_make: camera_make.clone().unwrap_or_default(),
        camera_model: camera_model.clone().unwrap_or_default(),
    };

    raw_tags.sort_by(|a, b| a.group.cmp(&b.group).then_with(|| a.key.cmp(&b.key)));

    let capabilities = capabilities_for_extension(&extension, has_exiftool, has_ffmpeg);

    Ok(MediaMetadata {
        path: clean,
        filename,
        extension,
        media_kind,
        size_bytes,
        modified_at,
        mime_type,
        format_name,
        width,
        height,
        duration_secs,
        fps,
        bitrate_bps,
        video_codec,
        audio_codec,
        sample_rate,
        channels,
        pixel_format,
        camera_make,
        camera_model,
        lens_model,
        iso,
        aperture,
        shutter_speed,
        focal_length,
        date_taken,
        editable_fields,
        capabilities,
        raw_tags,
        warnings,
        from_cache: false,
    })
}

fn sanitize_single_line(val: &str) -> String {
    val.replace(['\r', '\n'], " ").trim().to_string()
}

fn patch_pairs(patch: &MetadataPatch, supported: &[String]) -> Vec<(&'static str, String)> {
    let mut pairs = Vec::new();
    let check = |field: &str| supported.iter().any(|s| s == field);

    if let Some(v) = &patch.title {
        if check("title") {
            pairs.push(("title", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.artist {
        if check("artist") {
            pairs.push(("artist", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.album {
        if check("album") {
            pairs.push(("album", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.description {
        if check("description") {
            pairs.push(("description", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.copyright {
        if check("copyright") {
            pairs.push(("copyright", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.keywords {
        if check("keywords") {
            pairs.push(("keywords", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.rating {
        if check("rating") {
            pairs.push(("rating", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.date_taken {
        if check("dateTaken") {
            pairs.push(("dateTaken", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.camera_make {
        if check("cameraMake") {
            pairs.push(("cameraMake", sanitize_single_line(v)));
        }
    }
    if let Some(v) = &patch.camera_model {
        if check("cameraModel") {
            pairs.push(("cameraModel", sanitize_single_line(v)));
        }
    }
    pairs
}

fn apply_exiftool_patch(
    path: &Path,
    ext: &str,
    pairs: &[(&'static str, String)],
    exiftool_configured: &str,
) -> Result<(), String> {
    let exiftool = resolve_tool_path("exiftool", exiftool_configured)
        .ok_or_else(|| "ExifTool executable not found.".to_string())?;

    let mut lines = vec![
        "-charset".to_string(),
        "filename=utf8".to_string(),
        "-charset".to_string(),
        "utf8".to_string(),
        "-overwrite_original".to_string(),
    ];

    let is_video_or_audio = matches!(ext, "mp4" | "m4v" | "mov" | "m4a" | "3gp");
    let supports_exif_ifd = matches!(ext, "jpg" | "jpeg" | "tiff" | "tif" | "dng");

    for (field, value) in pairs {
        match *field {
            "title" => {
                lines.push(format!("-XMP-dc:Title={value}"));
                if is_video_or_audio {
                    lines.push(format!("-QuickTime:Title={value}"));
                } else if supports_exif_ifd {
                    lines.push(format!("-IPTC:ObjectName={value}"));
                }
            }
            "artist" => {
                lines.push(format!("-XMP-dc:Creator={value}"));
                if is_video_or_audio {
                    lines.push(format!("-QuickTime:Artist={value}"));
                } else if supports_exif_ifd {
                    lines.push(format!("-EXIF:Artist={value}"));
                }
            }
            "album" => {
                if is_video_or_audio {
                    lines.push(format!("-QuickTime:Album={value}"));
                }
            }
            "description" => {
                lines.push(format!("-XMP-dc:Description={value}"));
                if is_video_or_audio {
                    lines.push(format!("-QuickTime:Comment={value}"));
                } else if supports_exif_ifd {
                    lines.push(format!("-EXIF:ImageDescription={value}"));
                }
            }
            "copyright" => {
                lines.push(format!("-XMP-dc:Rights={value}"));
                if is_video_or_audio {
                    lines.push(format!("-QuickTime:Copyright={value}"));
                } else if supports_exif_ifd {
                    lines.push(format!("-EXIF:Copyright={value}"));
                }
            }
            "keywords" => {
                if is_video_or_audio {
                    lines.push(format!("-QuickTime:Genre={value}"));
                } else {
                    lines.push("-sep".to_string());
                    lines.push(",".to_string());
                    lines.push(format!("-XMP-dc:Subject={value}"));
                    if supports_exif_ifd {
                        lines.push(format!("-IPTC:Keywords={value}"));
                    }
                }
            }
            "rating" => {
                lines.push(format!("-XMP-xmp:Rating={value}"));
            }
            "dateTaken" => {
                lines.push(format!("-XMP-xmp:CreateDate={value}"));
                if is_video_or_audio {
                    lines.push(format!("-QuickTime:CreateDate={value}"));
                } else if supports_exif_ifd {
                    lines.push(format!("-EXIF:DateTimeOriginal={value}"));
                    lines.push(format!("-EXIF:CreateDate={value}"));
                }
            }
            "cameraMake" => {
                if supports_exif_ifd {
                    lines.push(format!("-IFD0:Make={value}"));
                }
            }
            "cameraModel" => {
                if supports_exif_ifd {
                    lines.push(format!("-IFD0:Model={value}"));
                }
            }
            _ => {}
        }
    }

    lines.push(clean_path_string(path));

    let mut arg_file = NamedTempFile::new()
        .map_err(|e| format!("Failed to create ExifTool write argument file: {e}"))?;
    let payload = format!("{}\n", lines.join("\n"));
    arg_file
        .write_all(payload.as_bytes())
        .map_err(|e| format!("Failed to write ExifTool argument file: {e}"))?;

    let mut cmd = Command::new(exiftool);
    configure_std_command(&mut cmd);
    cmd.arg("-@").arg(arg_file.path());

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute ExifTool: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() {
        return Err(if stderr.is_empty() {
            format!("ExifTool exited with error: {stdout}")
        } else {
            stderr
        });
    }

    // Explicitly ensure ExifTool reported modifying the file (never report success on 0 files updated).
    let updated_ok = stdout.contains("1 image files updated") || stdout.contains("1 files updated");
    if !updated_ok {
        return Err(if stderr.is_empty() {
            format!(
                "Original file was not modified on disk (ExifTool output: {}).",
                stdout.trim()
            )
        } else {
            format!("Original file was not modified: {stderr}")
        });
    }

    Ok(())
}

fn apply_ffmpeg_patch(
    path: &Path,
    ext: &str,
    pairs: &[(&'static str, String)],
    ffmpeg_configured: &str,
) -> Result<(), String> {
    let ffmpeg = resolve_tool_path("ffmpeg", ffmpeg_configured)
        .ok_or_else(|| "FFmpeg executable not found.".to_string())?;
    let parent = path
        .parent()
        .ok_or_else(|| "Cannot determine parent directory for target file".to_string())?;
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let tmp_path = parent.join(format!(".metastudio_meta_{uid}.{ext}"));
    let backup_path = parent.join(format!(".metastudio_bak_{uid}.{ext}"));

    let mut cmd = Command::new(ffmpeg);
    configure_std_command(&mut cmd);
    cmd.arg("-y")
        .arg("-i")
        .arg(path)
        .arg("-map")
        .arg("0")
        .arg("-c")
        .arg("copy");

    for (field, value) in pairs {
        let meta_key = match *field {
            "title" => "title",
            "artist" => "artist",
            "album" => "album",
            "description" => "comment",
            "copyright" => "copyright",
            "keywords" => "genre",
            "dateTaken" => "date",
            _ => continue,
        };
        cmd.arg("-metadata").arg(format!("{meta_key}={value}"));
    }
    cmd.arg(&tmp_path);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to execute FFmpeg: {e}"))?;

    if !output.status.success() || !tmp_path.is_file() {
        let _ = std::fs::remove_file(&tmp_path);
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "FFmpeg metadata write failed.".to_string()
        } else {
            stderr
        });
    }

    let tmp_len = std::fs::metadata(&tmp_path).map(|m| m.len()).unwrap_or(0);
    if tmp_len == 0 {
        let _ = std::fs::remove_file(&tmp_path);
        return Err("FFmpeg produced an empty output file; original preserved.".to_string());
    }

    // Safe backup-and-swap so original is never lost on error
    if let Err(err) = std::fs::rename(path, &backup_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Failed to stage original file for update: {err}"));
    }

    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::rename(&backup_path, path);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("Failed to replace original file: {err}"));
    }

    let _ = std::fs::remove_file(&backup_path);
    Ok(())
}

fn verify_updated_fields(
    refreshed: &MediaMetadata,
    pairs: &[(&'static str, String)],
) -> Result<(), String> {
    for (field, expected) in pairs {
        let actual = match *field {
            "title" => &refreshed.editable_fields.title,
            "artist" => &refreshed.editable_fields.artist,
            "album" => &refreshed.editable_fields.album,
            "description" => &refreshed.editable_fields.description,
            "copyright" => &refreshed.editable_fields.copyright,
            "keywords" => &refreshed.editable_fields.keywords,
            "rating" => &refreshed.editable_fields.rating,
            "dateTaken" => &refreshed.editable_fields.date_taken,
            "cameraMake" => &refreshed.editable_fields.camera_make,
            "cameraModel" => &refreshed.editable_fields.camera_model,
            _ => continue,
        };
        let norm_expected = expected.trim();
        let norm_actual = actual.trim();
        if norm_expected.is_empty() {
            if !norm_actual.is_empty() {
                return Err(format!(
                    "Field '{field}' was not cleared on disk (still '{norm_actual}')."
                ));
            }
        } else if *field == "keywords" {
            // ExifTool may normalize ", " spacing between keywords
            let exp_tokens: Vec<&str> = norm_expected
                .split(',')
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            let act_lower = norm_actual.to_ascii_lowercase();
            for tok in exp_tokens {
                if !act_lower.contains(&tok.to_ascii_lowercase()) {
                    return Err(format!(
                        "Keyword '{tok}' was not persisted to disk (read '{norm_actual}')."
                    ));
                }
            }
        } else if norm_actual != norm_expected {
            return Err(format!(
                "Field '{field}' verification mismatch on disk (expected '{norm_expected}', read '{norm_actual}')."
            ));
        }
    }
    Ok(())
}

pub fn update_single_file_metadata(
    raw_path: &str,
    patch: &MetadataPatch,
    settings: &AppSettings,
) -> MetadataEditOutcome {
    let path = match validate_existing_file(raw_path) {
        Ok(p) => p,
        Err(err) => {
            return MetadataEditOutcome {
                path: raw_path.to_string(),
                success: false,
                modified: false,
                error: Some(err),
                metadata: None,
            };
        }
    };
    let clean = clean_path_string(&path);
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let has_exiftool = resolve_tool_path("exiftool", &settings.exiftool_path).is_some();
    let has_ffmpeg = resolve_tool_path("ffmpeg", &settings.ffmpeg_path).is_some();
    let caps = capabilities_for_extension(&ext, has_exiftool, has_ffmpeg);

    if !caps.can_edit {
        return MetadataEditOutcome {
            path: clean,
            success: false,
            modified: false,
            error: Some(caps.notes),
            metadata: None,
        };
    }

    let pairs = patch_pairs(patch, &caps.supported_fields);
    if pairs.is_empty() {
        return MetadataEditOutcome {
            path: clean,
            success: false,
            modified: false,
            error: Some(
                "No editable metadata fields supported by this format were changed.".to_string(),
            ),
            metadata: None,
        };
    }

    let write_res = match caps.editor_backend.as_str() {
        "exiftool" => apply_exiftool_patch(&path, &ext, &pairs, &settings.exiftool_path),
        "ffmpeg" => apply_ffmpeg_patch(&path, &ext, &pairs, &settings.ffmpeg_path),
        _ => Err("No metadata writer backend available for this file.".to_string()),
    };

    if let Err(err) = write_res {
        return MetadataEditOutcome {
            path: clean,
            success: false,
            modified: false,
            error: Some(err),
            metadata: None,
        };
    }

    match inspect_fresh_metadata(&clean, settings) {
        Ok(refreshed) => {
            if let Err(verr) = verify_updated_fields(&refreshed, &pairs) {
                return MetadataEditOutcome {
                    path: clean,
                    success: false,
                    modified: false,
                    error: Some(verr),
                    metadata: Some(refreshed),
                };
            }
            MetadataEditOutcome {
                path: clean,
                success: true,
                modified: true,
                error: None,
                metadata: Some(refreshed),
            }
        }
        Err(err) => MetadataEditOutcome {
            path: clean,
            success: false,
            modified: false,
            error: Some(format!("Metadata written, but post-edit verification failed: {err}")),
            metadata: None,
        },
    }
}

pub fn bulk_update_files_metadata(
    paths: &[String],
    patch: &MetadataPatch,
    settings: &AppSettings,
) -> BulkMetadataEditResult {
    let mut outcomes = Vec::with_capacity(paths.len());
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for p in paths {
        let outcome = update_single_file_metadata(p, patch, settings);
        if outcome.success && outcome.modified {
            succeeded += 1;
        } else {
            failed += 1;
        }
        outcomes.push(outcome);
    }

    BulkMetadataEditResult {
        total: paths.len(),
        succeeded,
        failed,
        outcomes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspects_and_edits_image_exif_and_rejects_noop() {
        let settings = AppSettings::default();
        if resolve_tool_path("exiftool", &settings.exiftool_path).is_none() {
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let img_path = dir.path().join("café_日本.jpg");
        let img = image::RgbImage::from_fn(320, 200, |_, _| image::Rgb([60, 120, 200]));
        img.save(&img_path).unwrap();

        let p_str = img_path.to_string_lossy().to_string();
        let initial = inspect_fresh_metadata(&p_str, &settings).unwrap();
        assert_eq!(initial.width, Some(320));
        assert_eq!(initial.height, Some(200));
        assert!(initial.capabilities.can_edit);

        let patch = MetadataPatch {
            title: Some("Studio Shot Café".to_string()),
            artist: Some("Jane Doe".to_string()),
            camera_make: Some("Fujifilm".to_string()),
            camera_model: Some("X-T5".to_string()),
            keywords: Some("nature, portrait".to_string()),
            ..Default::default()
        };
        let out = update_single_file_metadata(&p_str, &patch, &settings);
        assert!(out.success, "Expected success, got error: {:?}", out.error);
        assert!(out.modified);
        let refreshed = out.metadata.unwrap();
        assert_eq!(refreshed.editable_fields.title, "Studio Shot Café");
        assert_eq!(refreshed.editable_fields.artist, "Jane Doe");
        assert_eq!(refreshed.camera_make.as_deref(), Some("Fujifilm"));
        assert_eq!(refreshed.camera_model.as_deref(), Some("X-T5"));

        // Unsupported format (.bmp) must never report successful edit
        let bmp_path = dir.path().join("unsupported.bmp");
        img.save(&bmp_path).unwrap();
        let before_bmp = std::fs::read(&bmp_path).unwrap();
        let bmp_res = update_single_file_metadata(&bmp_path.to_string_lossy(), &patch, &settings);
        assert!(!bmp_res.success);
        assert!(!bmp_res.modified);
        assert_eq!(std::fs::read(&bmp_path).unwrap(), before_bmp);

        // Read-only file must fail safely without claiming modification
        let mut perms = std::fs::metadata(&img_path).unwrap().permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(&img_path, perms).unwrap();
        let ro_patch = MetadataPatch {
            title: Some("Should Fail".to_string()),
            ..Default::default()
        };
        let ro_res = update_single_file_metadata(&p_str, &ro_patch, &settings);
        assert!(!ro_res.success);
        assert!(!ro_res.modified);

        // Restore write permission so tempdir cleans up cleanly
        let mut perms = std::fs::metadata(&img_path).unwrap().permissions();
        perms.set_readonly(false);
        std::fs::set_permissions(&img_path, perms).unwrap();
    }

    #[test]
    fn inspects_and_edits_mp3_tags_via_ffmpeg() {
        let settings = AppSettings::default();
        let Some(ffmpeg) = resolve_tool_path("ffmpeg", &settings.ffmpeg_path) else {
            return;
        };
        if resolve_tool_path("ffprobe", &settings.ffprobe_path).is_none() {
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let mp3_path = dir.path().join("track.mp3");
        let mut cmd = Command::new(ffmpeg);
        configure_std_command(&mut cmd);
        cmd.args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=1",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
        ])
        .arg(&mp3_path);
        assert!(cmd.output().unwrap().status.success());

        let p_str = mp3_path.to_string_lossy().to_string();
        let patch = MetadataPatch {
            title: Some("Midnight Signal".to_string()),
            artist: Some("MetaStudio Band".to_string()),
            album: Some("Test LP".to_string()),
            ..Default::default()
        };
        let out = update_single_file_metadata(&p_str, &patch, &settings);
        assert!(out.success, "MP3 edit failed: {:?}", out.error);
        let refreshed = out.metadata.unwrap();
        assert_eq!(refreshed.editable_fields.title, "Midnight Signal");
        assert_eq!(refreshed.editable_fields.artist, "MetaStudio Band");
        assert_eq!(refreshed.editable_fields.album, "Test LP");
        assert_eq!(refreshed.audio_codec.as_deref(), Some("mp3"));
    }
}
