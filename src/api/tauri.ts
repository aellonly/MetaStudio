import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AppEnvironmentInfo,
  AppSettings,
  BulkMetadataEditResult,
  ConvertBatchResult,
  ConvertOptions,
  ConvertProgressEvent,
  DashboardStats,
  ImportedFolder,
  MediaItem,
  MediaMetadata,
  MediaQuery,
  MetadataEditOutcome,
  MetadataPatch,
  RenameBatchSummary,
  RenameExecutionResult,
  RenamePreviewResult,
  RenameRule,
  ScanProgressEvent,
  ScanResult,
  ThumbnailBatchResult,
  ThumbnailGenerateOptions,
  ToolsStatus,
} from "../types";

export const api = {
  getAppEnvironment: () => invoke<AppEnvironmentInfo>("get_app_environment"),
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) =>
    invoke<AppSettings>("save_settings", { settings }),
  checkTools: () => invoke<ToolsStatus>("check_tools"),
  getDashboardStats: () => invoke<DashboardStats>("get_dashboard_stats"),
  clearThumbnailCache: () => invoke<number>("clear_thumbnail_cache"),

  scanFolder: (folderPath: string) =>
    invoke<ScanResult>("scan_folder", { folderPath }),
  listImportedFolders: () =>
    invoke<ImportedFolder[]>("list_imported_folders"),
  removeImportedFolder: (folderPath: string) =>
    invoke<number>("remove_imported_folder", { folderPath }),
  queryMediaFiles: (query: MediaQuery) =>
    invoke<MediaItem[]>("query_media_files", { query }),
  getLibraryThumbnail: (mediaPath: string) =>
    invoke<string>("get_library_thumbnail", { mediaPath }),

  inspectMediaMetadata: (mediaPath: string, forceRefresh = false) =>
    invoke<MediaMetadata>("inspect_media_metadata", { mediaPath, forceRefresh }),
  updateMediaMetadata: (mediaPath: string, patch: MetadataPatch) =>
    invoke<MetadataEditOutcome>("update_media_metadata", { mediaPath, patch }),
  bulkUpdateMetadata: (mediaPaths: string[], patch: MetadataPatch) =>
    invoke<BulkMetadataEditResult>("bulk_update_metadata", { mediaPaths, patch }),

  previewBulkRename: (mediaPaths: string[], rule: RenameRule) =>
    invoke<RenamePreviewResult>("preview_bulk_rename", { mediaPaths, rule }),
  executeBulkRename: (mediaPaths: string[], rule: RenameRule) =>
    invoke<RenameExecutionResult>("execute_bulk_rename", { mediaPaths, rule }),
  listRenameHistory: () => invoke<RenameBatchSummary[]>("list_rename_history"),
  undoRenameBatch: (batchId: string) =>
    invoke<number>("undo_rename_batch", { batchId }),

  startConversion: (jobId: string, inputPaths: string[], options: ConvertOptions) =>
    invoke<ConvertBatchResult>("start_conversion", { jobId, inputPaths, options }),
  cancelConversion: (jobId: string) =>
    invoke<boolean>("cancel_conversion", { jobId }),

  generateThumbnailsBatch: (
    inputPaths: string[],
    options: ThumbnailGenerateOptions
  ) => invoke<ThumbnailBatchResult>("generate_thumbnails_batch", { inputPaths, options }),

  onScanProgress: (cb: (event: ScanProgressEvent) => void): Promise<UnlistenFn> =>
    listen<ScanProgressEvent>("library:scan-progress", (e) => cb(e.payload)),
  onConvertProgress: (cb: (event: ConvertProgressEvent) => void): Promise<UnlistenFn> =>
    listen<ConvertProgressEvent>("converter:progress", (e) => cb(e.payload)),

  assetUrl: (filePath: string): string => convertFileSrc(filePath),

  pickFolder: async (title = "Select Folder"): Promise<string | null> => {
    const selected = await open({
      directory: true,
      multiple: false,
      title,
    });
    return typeof selected === "string" ? selected : null;
  },

  pickExecutable: async (title = "Select Executable"): Promise<string | null> => {
    const selected = await open({
      directory: false,
      multiple: false,
      title,
      filters: [{ name: "Executable", extensions: ["exe"] }],
    });
    return typeof selected === "string" ? selected : null;
  },

  pickMediaFiles: async (title = "Select Media Files"): Promise<string[]> => {
    const selected = await open({
      directory: false,
      multiple: true,
      title,
    });
    if (Array.isArray(selected)) return selected;
    if (typeof selected === "string") return [selected];
    return [];
  },
};
