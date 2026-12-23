use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Image,
    Video,
    Audio,
}

impl MediaKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            MediaKind::Image => "image",
            MediaKind::Video => "video",
            MediaKind::Audio => "audio",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "image" => Some(MediaKind::Image),
            "video" => Some(MediaKind::Video),
            "audio" => Some(MediaKind::Audio),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolInfo {
    pub name: String,
    pub available: bool,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolsStatus {
    pub ffmpeg: ToolInfo,
    pub ffprobe: ToolInfo,
    pub exiftool: ToolInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub ffmpeg_path: String,
    pub ffprobe_path: String,
    pub exiftool_path: String,
    pub max_concurrency: usize,
    pub thumbnail_size: u32,
    pub default_output_dir: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ffmpeg_path: String::new(),
            ffprobe_path: String::new(),
            exiftool_path: String::new(),
            max_concurrency: 3,
            thumbnail_size: 320,
            default_output_dir: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEnvironmentInfo {
    pub app_data_dir: String,
    pub db_path: String,
    pub thumbnail_cache_dir: String,
    pub cache_size_bytes: u64,
    pub cache_file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardStats {
    pub total_files: usize,
    pub image_count: usize,
    pub video_count: usize,
    pub audio_count: usize,
    pub total_size_bytes: u64,
    pub folder_count: usize,
    pub rename_batches_count: usize,
    pub tools: ToolsStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedFolder {
    pub id: i64,
    pub path: String,
    pub added_at: String,
    pub last_scanned_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    pub id: i64,
    pub path: String,
    pub folder_path: String,
    pub filename: String,
    pub stem: String,
    pub extension: String,
    pub media_kind: MediaKind,
    pub size_bytes: u64,
    pub modified_at: i64,
    pub created_at: i64,
    pub indexed_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaQuery {
    pub search: String,
    pub media_kind: Option<MediaKind>,
    pub folder_path: Option<String>,
    pub sort_by: String,
    pub sort_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub folder_path: String,
    pub scanned_files: usize,
    pub indexed_media: usize,
    pub removed_stale: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressEvent {
    pub folder_path: String,
    pub visited_entries: usize,
    pub found_media: usize,
    pub finished: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataTag {
    pub group: String,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditableMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub description: String,
    pub copyright: String,
    pub keywords: String,
    pub rating: String,
    pub date_taken: String,
    pub camera_make: String,
    pub camera_model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataCapabilities {
    pub can_edit: bool,
    pub editor_backend: String,
    pub supported_fields: Vec<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaMetadata {
    pub path: String,
    pub filename: String,
    pub extension: String,
    pub media_kind: MediaKind,
    pub size_bytes: u64,
    pub modified_at: i64,
    pub mime_type: Option<String>,
    pub format_name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_secs: Option<f64>,
    pub fps: Option<f64>,
    pub bitrate_bps: Option<u64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u32>,
    pub pixel_format: Option<String>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub iso: Option<String>,
    pub aperture: Option<String>,
    pub shutter_speed: Option<String>,
    pub focal_length: Option<String>,
    pub date_taken: Option<String>,
    pub editable_fields: EditableMetadata,
    pub capabilities: MetadataCapabilities,
    pub raw_tags: Vec<MetadataTag>,
    pub warnings: Vec<String>,
    pub from_cache: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataPatch {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub description: Option<String>,
    pub copyright: Option<String>,
    pub keywords: Option<String>,
    pub rating: Option<String>,
    pub date_taken: Option<String>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataEditOutcome {
    pub path: String,
    pub success: bool,
    pub modified: bool,
    pub error: Option<String>,
    pub metadata: Option<MediaMetadata>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkMetadataEditResult {
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub outcomes: Vec<MetadataEditOutcome>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameRule {
    pub prefix: String,
    pub suffix: String,
    pub numbering_enabled: bool,
    pub numbering_position: String, // "prefix" | "suffix"
    pub numbering_start: usize,
    pub numbering_step: usize,
    pub numbering_padding: usize,
    pub numbering_separator: String,
    pub replace_find: String,
    pub replace_with: String,
    pub replace_regex: bool,
    pub replace_case_sensitive: bool,
    pub remove_text: String,
    pub case_mode: String, // "none" | "lower" | "upper" | "title" | "snake" | "kebab"
    pub date_mode: String, // "none" | "prefix" | "suffix" | "replace"
    pub date_source: String, // "modified" | "exif_or_modified"
    pub date_format: String, // "%Y-%m-%d" | "%Y%m%d" | "%Y-%m-%d_%H-%M-%S"
    pub preserve_extension: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewItem {
    pub old_path: String,
    pub old_name: String,
    pub new_path: String,
    pub new_name: String,
    pub status: String, // "ready" | "unchanged" | "collision" | "invalid"
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewResult {
    pub items: Vec<RenamePreviewItem>,
    pub ready_count: usize,
    pub unchanged_count: usize,
    pub collision_count: usize,
    pub invalid_count: usize,
    pub can_execute: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameExecutionResult {
    pub batch_id: String,
    pub renamed_count: usize,
    pub items: Vec<RenamePreviewItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameBatchSummary {
    pub id: String,
    pub description: String,
    pub created_at: i64,
    pub item_count: usize,
    pub undone: bool,
    pub sample_items: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertOptions {
    pub output_format: String, // jpg, png, webp, avif, tiff, bmp, mp4, mkv, webm, mov, mp3, m4a, flac, wav, ogg, opus
    pub quality: String,       // high | medium | low
    pub video_resolution: String, // original | 2160p | 1080p | 720p | 480p
    pub audio_bitrate: String, // 320k | 256k | 192k | 128k | 96k
    pub output_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertProgressEvent {
    pub job_id: String,
    pub input_path: String,
    pub output_path: Option<String>,
    pub status: String, // queued | running | completed | failed | cancelled
    pub percent: f64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertItemResult {
    pub input_path: String,
    pub output_path: Option<String>,
    pub status: String, // completed | failed | cancelled
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertBatchResult {
    pub job_id: String,
    pub total: usize,
    pub completed: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub items: Vec<ConvertItemResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailGenerateOptions {
    pub width: u32,
    pub height: u32,
    pub keep_aspect_ratio: bool,
    pub video_timestamp: String,
    pub output_format: String, // jpg | png | webp
    pub output_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailItemResult {
    pub input_path: String,
    pub output_path: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub from_cache: bool,
    pub status: String, // completed | failed
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailBatchResult {
    pub total: usize,
    pub completed: usize,
    pub failed: usize,
    pub items: Vec<ThumbnailItemResult>,
}

