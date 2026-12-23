use crate::models::MediaKind;
use std::path::{Component, Path, PathBuf};

const IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tiff", "tif", "heic", "heif", "avif", "ico",
    "cr2", "cr3", "nef", "arw", "dng", "orf", "rw2",
];

const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "mkv", "avi", "webm", "wmv", "flv", "m4v", "mpg", "mpeg", "ts", "mts", "m2ts",
    "3gp",
];

const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "wav", "flac", "aac", "m4a", "ogg", "opus", "wma", "aiff", "aif", "alac",
];

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const INVALID_FILENAME_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

pub fn classify_extension(ext: &str) -> Option<MediaKind> {
    let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if IMAGE_EXTENSIONS.contains(&lower.as_str()) {
        Some(MediaKind::Image)
    } else if VIDEO_EXTENSIONS.contains(&lower.as_str()) {
        Some(MediaKind::Video)
    } else if AUDIO_EXTENSIONS.contains(&lower.as_str()) {
        Some(MediaKind::Audio)
    } else {
        None
    }
}

pub fn classify_path(path: &Path) -> Option<MediaKind> {
    path.extension()
        .and_then(|e| e.to_str())
        .and_then(classify_extension)
}

/// Normalize a path into a clean string without the Windows `\\?\` verbatim prefix when possible.
pub fn clean_path_string(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{}", stripped);
        }
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return stripped.to_string();
        }
    }
    s
}

/// Validate that a file path exists, is a regular file, and contains no parent traversal.
pub fn validate_existing_file(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("File path cannot be empty.".to_string());
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!("Path traversal ('..') is not allowed: {trimmed}"));
        }
    }
    if !path.exists() {
        return Err(format!("File does not exist: {trimmed}"));
    }
    if !path.is_file() {
        return Err(format!("Path is not a file: {trimmed}"));
    }
    Ok(path)
}

/// Validate that a directory path exists and contains no parent traversal.
pub fn validate_existing_dir(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("Directory path cannot be empty.".to_string());
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!("Path traversal ('..') is not allowed: {trimmed}"));
        }
    }
    if !path.exists() {
        return Err(format!("Directory does not exist: {trimmed}"));
    }
    if !path.is_dir() {
        return Err(format!("Path is not a directory: {trimmed}"));
    }
    Ok(path)
}

/// Validate a filename (not a path) for Windows compatibility.
pub fn validate_filename(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Filename cannot be empty.".to_string());
    }
    if name == "." || name == ".." {
        return Err("Filename cannot be '.' or '..'.".to_string());
    }
    if name.ends_with(' ') || name.ends_with('.') {
        return Err("Filename cannot end with a space or period on Windows.".to_string());
    }
    if name.chars().any(|c| c.is_control() || INVALID_FILENAME_CHARS.contains(&c)) {
        return Err("Filename contains invalid Windows characters (< > : \" / \\ | ? * or control chars).".to_string());
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    if WINDOWS_RESERVED_NAMES.contains(&stem.as_str()) {
        return Err(format!("'{stem}' is a reserved Windows device name."));
    }
    Ok(())
}

/// Resolve a non-colliding output file path inside `output_dir` with `stem` and `ext`.
/// Never overwrites an existing file or the source file.
pub fn resolve_non_colliding_output(
    output_dir: &Path,
    stem: &str,
    ext: &str,
    source_path: Option<&Path>,
) -> PathBuf {
    let safe_stem: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || INVALID_FILENAME_CHARS.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect::<String>()
        .trim_end_matches(['.', ' '])
        .to_string();
    let base_stem = if safe_stem.is_empty() {
        "output".to_string()
    } else {
        safe_stem
    };
    let clean_ext = ext.trim().trim_start_matches('.');

    let candidate_for = |suffix: &str| -> PathBuf {
        let filename = if clean_ext.is_empty() {
            format!("{base_stem}{suffix}")
        } else {
            format!("{base_stem}{suffix}.{clean_ext}")
        };
        output_dir.join(filename)
    };

    let mut attempt = 0usize;
    loop {
        let suffix = if attempt == 0 {
            String::new()
        } else {
            format!("_{attempt}")
        };
        let candidate = candidate_for(&suffix);
        let same_as_source = source_path
            .map(|src| paths_equal_case_aware(&candidate, src))
            .unwrap_or(false);

        if !candidate.exists() && !same_as_source {
            return candidate;
        }
        attempt += 1;
    }
}

pub fn paths_equal_case_aware(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        clean_path_string(a).eq_ignore_ascii_case(&clean_path_string(b))
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_media_extensions() {
        assert_eq!(classify_extension("JPG"), Some(MediaKind::Image));
        assert_eq!(classify_extension(".cr3"), Some(MediaKind::Image));
        assert_eq!(classify_extension("mp4"), Some(MediaKind::Video));
        assert_eq!(classify_extension("FLAC"), Some(MediaKind::Audio));
        assert_eq!(classify_extension("txt"), None);
    }

    #[test]
    fn validates_windows_filenames() {
        assert!(validate_filename("photo_01.jpg").is_ok());
        assert!(validate_filename("résumé-日本語.png").is_ok());
        assert!(validate_filename("").is_err());
        assert!(validate_filename("bad:name.jpg").is_err());
        assert!(validate_filename("CON.jpg").is_err());
        assert!(validate_filename("trailing.").is_err());
    }

    #[test]
    fn avoids_output_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("clip.mp4");
        std::fs::write(&first, b"test").unwrap();

        let next = resolve_non_colliding_output(dir.path(), "clip", "mp4", Some(&first));
        assert_eq!(next.file_name().unwrap().to_string_lossy(), "clip_1.mp4");
    }
}
