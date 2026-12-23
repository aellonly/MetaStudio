export type NavRoute =
  | "dashboard"
  | "library"
  | "metadata"
  | "rename"
  | "converter"
  | "thumbnails"
  | "settings";

export type MediaKind = "image" | "video" | "audio";

export interface ToolInfo {
  name: string;
  available: boolean;
  resolvedPath: string | null;
  version: string | null;
  error: string | null;
}

export interface ToolsStatus {
  ffmpeg: ToolInfo;
  ffprobe: ToolInfo;
  exiftool: ToolInfo;
}

export interface AppSettings {
  ffmpegPath: string;
  ffprobePath: string;
  exiftoolPath: string;
  maxConcurrency: number;
  thumbnailSize: number;
  defaultOutputDir: string;
}

export interface AppEnvironmentInfo {
  appDataDir: string;
  dbPath: string;
  thumbnailCacheDir: string;
  cacheSizeBytes: number;
  cacheFileCount: number;
}

export interface DashboardStats {
  totalFiles: number;
  imageCount: number;
  videoCount: number;
  audioCount: number;
  totalSizeBytes: number;
  folderCount: number;
  renameBatchesCount: number;
  tools: ToolsStatus;
}

export interface ImportedFolder {
  id: number;
  path: string;
  addedAt: string;
  lastScannedAt: string | null;
}

export interface MediaItem {
  id: number;
  path: string;
  folderPath: string;
  filename: string;
  stem: string;
  extension: string;
  mediaKind: MediaKind;
  sizeBytes: number;
  modifiedAt: number;
  createdAt: number;
  indexedAt: number;
}

export type SortField = "name" | "size" | "type" | "modified";
export type SortDir = "asc" | "desc";

export interface MediaQuery {
  search: string;
  mediaKind: MediaKind | null;
  folderPath: string | null;
  sortBy: SortField;
  sortDir: SortDir;
}

export interface ScanResult {
  folderPath: string;
  scannedFiles: number;
  indexedMedia: number;
  removedStale: number;
}

export interface ScanProgressEvent {
  folderPath: string;
  visitedEntries: number;
  foundMedia: number;
  finished: boolean;
}

export interface MetadataTag {
  group: string;
  key: string;
  value: string;
}

export interface EditableMetadata {
  title: string;
  artist: string;
  album: string;
  description: string;
  copyright: string;
  keywords: string;
  rating: string;
  dateTaken: string;
  cameraMake: string;
  cameraModel: string;
}

export interface MetadataCapabilities {
  canEdit: boolean;
  editorBackend: string;
  supportedFields: string[];
  notes: string;
}

export interface MediaMetadata {
  path: string;
  filename: string;
  extension: string;
  mediaKind: MediaKind;
  sizeBytes: number;
  modifiedAt: number;
  mimeType: string | null;
  formatName: string | null;
  width: number | null;
  height: number | null;
  durationSecs: number | null;
  fps: number | null;
  bitrateBps: number | null;
  videoCodec: string | null;
  audioCodec: string | null;
  sampleRate: number | null;
  channels: number | null;
  pixelFormat: string | null;
  cameraMake: string | null;
  cameraModel: string | null;
  lensModel: string | null;
  iso: string | null;
  aperture: string | null;
  shutterSpeed: string | null;
  focalLength: string | null;
  dateTaken: string | null;
  editableFields: EditableMetadata;
  capabilities: MetadataCapabilities;
  rawTags: MetadataTag[];
  warnings: string[];
  fromCache: boolean;
}

export interface MetadataPatch {
  title?: string;
  artist?: string;
  album?: string;
  description?: string;
  copyright?: string;
  keywords?: string;
  rating?: string;
  dateTaken?: string;
  cameraMake?: string;
  cameraModel?: string;
}

export interface MetadataEditOutcome {
  path: string;
  success: boolean;
  modified: boolean;
  error: string | null;
  metadata: MediaMetadata | null;
}

export interface BulkMetadataEditResult {
  total: number;
  succeeded: number;
  failed: number;
  outcomes: MetadataEditOutcome[];
}

export interface RenameRule {
  prefix: string;
  suffix: string;
  numberingEnabled: boolean;
  numberingPosition: "prefix" | "suffix";
  numberingStart: number;
  numberingStep: number;
  numberingPadding: number;
  numberingSeparator: string;
  replaceFind: string;
  replaceWith: string;
  replaceRegex: boolean;
  replaceCaseSensitive: boolean;
  removeText: string;
  caseMode: "none" | "lower" | "upper" | "title" | "snake" | "kebab";
  dateMode: "none" | "prefix" | "suffix" | "replace";
  dateSource: "modified" | "exif_or_modified";
  dateFormat: "%Y-%m-%d" | "%Y%m%d" | "%Y-%m-%d_%H-%M-%S";
  preserveExtension: boolean;
}

export interface RenamePreviewItem {
  oldPath: string;
  oldName: string;
  newPath: string;
  newName: string;
  status: "ready" | "unchanged" | "collision" | "invalid";
  message: string | null;
}

export interface RenamePreviewResult {
  items: RenamePreviewItem[];
  readyCount: number;
  unchangedCount: number;
  collisionCount: number;
  invalidCount: number;
  canExecute: boolean;
}

export interface RenameExecutionResult {
  batchId: string;
  renamedCount: number;
  items: RenamePreviewItem[];
}

export interface RenameBatchSummary {
  id: string;
  description: string;
  createdAt: number;
  itemCount: number;
  undone: boolean;
  sampleItems: string[];
}

export interface ConvertOptions {
  outputFormat: string;
  quality: "high" | "medium" | "low";
  videoResolution: "original" | "2160p" | "1080p" | "720p" | "480p";
  audioBitrate: "320k" | "256k" | "192k" | "128k" | "96k";
  outputDir: string;
}

export interface ConvertProgressEvent {
  jobId: string;
  inputPath: string;
  outputPath: string | null;
  status: "queued" | "running" | "completed" | "failed" | "cancelled";
  percent: number;
  error: string | null;
}

export interface ConvertItemResult {
  inputPath: string;
  outputPath: string | null;
  status: "completed" | "failed" | "cancelled";
  error: string | null;
}

export interface ConvertBatchResult {
  jobId: string;
  total: number;
  completed: number;
  failed: number;
  cancelled: number;
  items: ConvertItemResult[];
}

export interface ThumbnailGenerateOptions {
  width: number;
  height: number;
  keepAspectRatio: boolean;
  videoTimestamp: string;
  outputFormat: "jpg" | "png" | "webp";
  outputDir: string;
}

export interface ThumbnailItemResult {
  inputPath: string;
  outputPath: string | null;
  width: number | null;
  height: number | null;
  fromCache: boolean;
  status: "completed" | "failed";
  error: string | null;
}

export interface ThumbnailBatchResult {
  total: number;
  completed: number;
  failed: number;
  items: ThumbnailItemResult[];
}

