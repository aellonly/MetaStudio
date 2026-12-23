# MetaStudio

**MetaStudio** is a fast, local-first Windows desktop application for managing, inspecting, tagging, renaming, converting, and generating thumbnails for **image**, **video**, and **audio** files.

Built with **Tauri 2**, **React + TypeScript**, **Vite**, **Rust**, **SQLite**, **FFmpeg + FFprobe**, and **ExifTool**, MetaStudio keeps heavy filesystem and media orchestration in Rust while keeping the UI responsive, clean, and dark-themed.

---

## Table of Contents

1. [Features Overview](#features-overview)
2. [Tech Stack & Project Structure](#tech-stack--project-structure)
3. [Prerequisites & External Tools (Windows)](#prerequisites--external-tools-windows)
4. [Quick Start (Development & Build)](#quick-start-development--build)
5. [User Guide](#user-guide)
   - [1. Dashboard](#1-dashboard)
   - [2. Media Library](#2-media-library)
   - [3. Metadata Inspector & Editor](#3-metadata-inspector--editor)
   - [4. Bulk Rename & Undo History](#4-bulk-rename--undo-history)
   - [5. Media Converter](#5-media-converter)
   - [6. Thumbnail Generator](#6-thumbnail-generator)
   - [7. Settings & Cache Management](#7-settings--cache-management)
6. [Supported Media Formats](#supported-media-formats)
7. [Storage, Performance & Safety Guarantees](#storage-performance--safety-guarantees)
8. [Automated Testing](#automated-testing)
9. [Troubleshooting](#troubleshooting)
10. [License](#license)

---

## Features Overview

- **Media Library**: Asynchronous recursive folder scanning without moving original files, SQLite indexing, Grid/List views, search, type/folder filters, multi-column sorting, multi-file selection, lazy cached thumbnails, and built-in media preview.
- **Metadata Inspector & Editor**: Inspects EXIF, XMP, IPTC, QuickTime, ID3, and stream metadata via **ExifTool** and **FFprobe**. Supports format-aware single and bulk metadata editing with strict post-edit disk verification and automatic SQLite cache refresh.
- **Bulk Rename**: Rule-based renaming (prefix, suffix, sequential numbering, plain/regex find & replace, remove text, case conversion, date-based naming, extension preservation), live preview, intra-batch & on-disk collision detection, confirmation prompt, NTFS-safe two-phase rename, and SQLite undo history.
- **Media Converter**: Batch image, video, and audio conversion (plus video-to-audio extraction) powered by **FFmpeg**, with presets, quality/resolution/bitrate controls, collision-safe output naming, bounded concurrency, live progress, and task cancellation.
- **Thumbnail Generator**: Batch image resizing and timestamped/percentage video frame extraction with custom dimensions, aspect ratio preservation or exact fill, output format selection, and disk/SQLite cache reuse.

---

## Tech Stack & Project Structure

| Layer | Technology |
| --- | --- |
| Desktop Shell | Tauri 2 (`tauri`, `tauri-plugin-dialog`, `protocol-asset`) |
| Frontend | React 19, TypeScript, Vite 8, Lucide Icons |
| Backend | Rust (Tokio async runtime, `walkdir`, `image`, `regex`, `chrono`, `sha2`) |
| Database | Embedded SQLite (`rusqlite` with `bundled` feature — no server required) |
| Media Engines | `ffmpeg`, `ffprobe`, `exiftool` |
| Installer | Windows NSIS (`MetaStudio_0.1.0_x64-setup.exe`) |

```text
MStudio/
├── index.html
├── package.json
├── tsconfig.json
├── vite.config.ts
├── DEVELOPMENT_STATUS.md
├── src/
│   ├── App.tsx                     # Root navigation shell & cross-page selection state
│   ├── main.tsx                    # React entrypoint
│   ├── styles.css                  # Dark-theme layout & component styles
│   ├── api/tauri.ts                # Typed Tauri IPC & dialog wrappers
│   ├── types/index.ts              # Shared TypeScript interfaces
│   ├── utils/format.ts             # Byte size, date, and duration formatters
│   ├── components/
│   │   ├── ConfirmDialog.tsx       # Reusable confirmation dialog
│   │   ├── LazyThumbnail.tsx       # Viewport-lazy cached thumbnail loader
│   │   ├── MediaPreview.tsx        # Right-side preview & quick-action inspector
│   │   └── Sidebar.tsx             # Primary 7-route navigation sidebar
│   └── pages/
│       ├── DashboardPage.tsx       # Library totals & tool readiness overview
│       ├── LibraryPage.tsx         # Folder import, search, filter, sort, Grid/List views
│       ├── MetadataPage.tsx        # Single & bulk metadata inspector/editor
│       ├── BulkRenamePage.tsx      # Rename rules, live preview, and undo history
│       ├── ConverterPage.tsx       # FFmpeg batch conversion queue & presets
│       ├── ThumbnailPage.tsx       # Custom thumbnail & video frame extractor
│       └── SettingsPage.tsx        # Tool paths, concurrency, cache & AppData info
└── src-tauri/
    ├── Cargo.toml
    ├── build.rs
    ├── tauri.conf.json
    ├── capabilities/default.json
    ├── icons/
    └── src/
        ├── main.rs                 # Windows binary entrypoint
        ├── lib.rs                  # Tauri AppState & command registration
        ├── models.rs               # Serde models matching frontend types
        ├── db.rs                   # SQLite schema & queries
        ├── paths.rs                # Path traversal & Windows filename validation
        ├── tools.rs                # Safe tool discovery & non-shell execution
        ├── scanner.rs              # Async recursive folder scanner
        ├── metadata.rs             # FFprobe + ExifTool inspection & verified editing
        ├── rename.rs               # Bulk rename engine, two-phase swap & undo
        ├── converter.rs            # FFmpeg async conversion & cancellation
        └── thumbnails.rs           # Thumbnail generation & cache management
```

---

## Prerequisites & External Tools (Windows)

### Build & Runtime Prerequisites
- **Windows 10 / 11 (x64)**
- **Microsoft Edge WebView2 Runtime** (Evergreen Runtime)
- **Visual Studio Build Tools** (MSVC C++ toolchain for `x86_64-pc-windows-msvc`)
- **Rust & Cargo** (`stable-x86_64-pc-windows-msvc`)
- **Node.js & npm** (Node 20+ recommended)
- **NSIS** (`makensis.exe`, required only when building the Windows `.exe` installer)

### Required Media CLI Tools
MetaStudio orchestrates external CLI binaries directly (without shell invocation):
- **FFmpeg & FFprobe** (9.x or compatible recent build with `libx264`, `libvpx-vp9`, `libwebp`, `libmp3lame`, `aac`, `flac`, `libopus`, `libvorbis`, `libaom-av1`)
- **ExifTool** (13.x or compatible recent build)

Example installation on Windows using Chocolatey:

```powershell
choco install ffmpeg exiftool webview2-runtime nsis -y
```

### How MetaStudio Discovers Tools
For `ffmpeg`, `ffprobe`, and `exiftool`, [tools.rs](src-tauri/src/tools.rs) resolves executables in this order:
1. Custom executable path configured in **Settings**
2. Application executable directory (`./`, `./bin/`, or `./resources/bin/`)
3. System `PATH`
4. Standard Windows locations (including `C:\ProgramData\chocolatey\bin\`, `C:\ffmpeg\bin\`, `C:\Program Files\ffmpeg\bin\`, `C:\Program Files\ExifTool\`)

---

## Quick Start (Development & Build)

1. **Install frontend dependencies**:
   ```powershell
   npm install
   ```

2. **Run in development mode** (starts Vite dev server on port `1420` + Tauri desktop window):
   ```powershell
   npx tauri dev
   ```

3. **Build production frontend only**:
   ```powershell
   npm run build
   ```

4. **Build release desktop executable and Windows NSIS installer**:
   ```powershell
   npx tauri build
   ```
   Build outputs:
   - Standalone executable: `src-tauri/target/release/metastudio.exe`
   - NSIS Windows installer: `src-tauri/target/release/bundle/nsis/MetaStudio_0.1.0_x64-setup.exe`

---

## User Guide

### 1. Dashboard
The **Dashboard** gives a quick snapshot of:
- Total indexed files, counts by media kind (**Images**, **Videos**, **Audio**), total indexed volume, and imported folder count.
- Live availability, resolved file path, and detected version string for **FFmpeg**, **FFprobe**, and **ExifTool**.
- Quick workflow buttons to jump straight into any tool.

---

### 2. Media Library
Use **Media Library** to browse, filter, preview, and select files without moving or modifying originals.

- **Importing Folders**: Click **Import Folder**, pick any local directory, and MetaStudio recursively scans supported image, video, and audio files asynchronously into SQLite. Click **Rescan** anytime to pick up new files and prune deleted entries from the index.
- **Unlinking Folders**: Select a specific folder in the folder dropdown and click **Unlink** (with confirmation) to remove its entries from MetaStudio's SQLite index. **Original files on disk are never deleted or moved.**
- **Searching, Filtering & Sorting**:
  - Filter by **All**, **Images**, **Videos**, or **Audio**.
  - Filter by imported folder or search by filename/path.
  - Sort ascending or descending by **Name**, **Size**, **Type**, or **Modified Date**.
- **Views & Lazy Loading**: Switch between **Grid View** (with viewport-lazy cached thumbnails via `IntersectionObserver`) and **List View**.
- **Multi-File Selection**:
  - Click a file to select it.
  - `Ctrl + Click` (or item checkboxes) to toggle individual files.
  - `Shift + Click` to select a contiguous range.
  - Use **Select All** / **Clear** in the toolbar.
- **File Preview & Quick Routing**: The right-side preview pane renders images (falling back to cached thumbnails for formats like HEIC/RAW when needed), `<video controls>`, and `<audio controls>`, displays file metadata, and lets you send your active selection directly to **Metadata**, **Rename**, **Convert**, or **Thumbnails**.

---

### 3. Metadata Inspector & Editor
The **Metadata Editor** inspects and edits file metadata safely using **FFprobe** and **ExifTool**.

#### Inspecting Metadata
- Select files in **Media Library** and open **Metadata Editor**, or click **Pick Files** directly inside the page.
- View **Technical & Stream Specs** (format/MIME, dimensions, duration, FPS, bitrate, video codec, pixel format, audio codec, sample rate, channels).
- View **Camera & Capture Info** (camera make/model, lens model, ISO, aperture, shutter speed, focal length, date taken).
- Browse and search **All Detected Tags** grouped by EXIF, XMP, IPTC, QuickTime, ID3, File, Composite, and Container tags.
- Click **Refresh from Disk** to bypass the SQLite metadata cache and re-probe the file directly.

#### Editing Single Files & Bulk Editing
- **Single Inspector**: Edit supported fields (`Title`, `Artist / Author`, `Album`, `Description / Comment`, `Copyright / Rights`, `Keywords / Genre`, `Rating`, `Date Taken / Year`, `Camera Make`, `Camera Model`). Unsupported fields for the file's format are automatically disabled.
- **Bulk Edit Mode** (when 2+ files are queued): Switch to **Bulk Edit (N)**, check **only** the fields you want to overwrite, fill in the values, and click **Apply to All**. Each file's outcome (`Verified` or `Failed` with reason) is reported individually.
- **How Writing Works by Format**:
  - **Images & QuickTime/MP4 (`jpg`, `jpeg`, `tiff`, `tif`, `dng`, `png`, `webp`, `heic`, `heif`, `avif`, `gif`, `mp4`, `m4v`, `mov`, `m4a`, `3gp`)**: Written via **ExifTool** using UTF-8 argument files (`-charset filename=utf8 -charset utf8`), supporting Unicode Windows paths and tags without re-encoding video/image streams.
  - **Audio & Other Video Containers (`mp3`, `flac`, `ogg`, `opus`, `wav`, `aiff`, `mkv`, `webm`, `avi`, `wmv`)**: Written via **FFmpeg** stream copy (`-c copy -map 0`) into a temporary sibling file, verified, and atomically swapped using a backup safeguard.
  - **Read-Only Formats (`bmp`, `ico`, camera RAW files like `cr2`/`cr3`/`nef`/`arw`, etc.)**: Editing is disabled cleanly to protect file integrity.
- **Strict Verification**: MetaStudio checks ExifTool's updated file count and re-reads fresh metadata from disk after writing. If the original file was not actually modified or values fail to persist, MetaStudio reports an error rather than faking success.

---

### 4. Bulk Rename & Undo History
Use **Bulk Rename** to rename batches of files safely.

- **Available Rules** (applied in predictable order):
  1. **Remove Text**: Strip a substring from the name.
  2. **Find & Replace**: Plain text or regular expression (`Regex` toggle) with optional `Case sensitive` matching.
  3. **Change Case**: `Keep Original`, `lowercase`, `UPPERCASE`, `Title Case`, `snake_case`, or `kebab-case`.
  4. **Date-Based Naming**: Prepend, append, or replace the name using **File Modified Date** or **EXIF Date (with Modified fallback)** in `YYYY-MM-DD`, `YYYYMMDD`, or `YYYY-MM-DD_HH-MM-SS` format.
  5. **Prefix & Suffix**: Prepend and/or append custom text.
  6. **Sequential Numbering**: Enable prefix or suffix numbering with configurable `Start`, `Step`, `Digits` (zero-padding, 1–8), and `Separator`.
- **Preserve File Extensions**: Enabled by default so file extensions remain intact.
- **Live Preview & Collision Detection**:
  - Shows every file as **Ready**, **Unchanged**, **Collision**, or **Invalid** (e.g., Windows reserved names like `CON`/`NUL` or illegal characters `< > : " / \ | ? *`).
  - Execution is blocked whenever any collision or invalid filename exists.
- **NTFS-Safe Two-Phase Execution & Confirmation**:
  - Requires explicit confirmation before modifying files on disk.
  - Uses a two-phase temporary staging rename so Windows case-only renames (`PHOTO.JPG` -> `photo.jpg`) and filename swap chains succeed cleanly with full rollback on error.
- **Undo History**: Switch to the **Undo History** tab to inspect previous rename batches and safely restore original filenames (updating SQLite `media_files` and `metadata_cache` paths automatically).

---

### 5. Media Converter
Batch convert media files using **FFmpeg** while preserving originals.

- **Quick Presets**:
  - Images: `WebP Image (Balanced)`, `JPEG (High Quality)`, `PNG (Lossless)`
  - Video: `MP4 H.264 (1080p)`, `MP4 H.264 (720p Compact)`, `WebM VP9 (Web)`
  - Audio: `MP3 Audio (320k)`, `AAC / M4A (192k)`, `FLAC (Lossless Audio)`
- **Custom Settings**:
  - **Output Format**: Images (`webp`, `jpg`, `png`, `avif`, `tiff`, `bmp`), Video (`mp4`, `mkv`, `webm`, `mov`), or Audio (`mp3`, `m4a`, `flac`, `wav`, `ogg`, `opus` — works on both audio sources and video audio extraction).
  - **Quality**: `High Quality`, `Balanced`, or `Compact File Size`.
  - **Video Resolution**: `Original`, `2160p`, `1080p`, `720p`, or `480p` (maintains aspect ratio with even dimensions, never upscales).
  - **Audio Bitrate**: `320k`, `256k`, `192k`, `128k`, or `96k`.
  - **Output Folder**: Defaults to a `MetaStudio_Converted` subfolder or your Settings default output folder. Existing outputs and original files are never overwritten (`_1`, `_2`, ... collision suffixing).
- **Progress & Cancellation**: Displays real-time per-file progress bars (`converter:progress` events). Clicking **Cancel Batch** terminates active FFmpeg child processes and deletes incomplete temporary files.

---

### 6. Thumbnail Generator
Generate resized image thumbnails or extract frames from videos in batches.

- **Dimensions & Aspect Ratio**: Enter custom `Width` and `Height` (`16`–`4096` px) or pick presets (`160×160`, `320×240`, `640×360`, `1280×720`). Toggle **Keep aspect ratio** to fit within bounds (unchecked uses aspect-preserving center fill/crop).
- **Video Frame Timestamp**: Specify seconds (`1.5`), timecode (`00:00:02`), or percentage (`25%`, `50%`, `75%`). Percentage timestamps automatically probe video duration via FFprobe.
- **Output Format & Caching**: Export as `.jpg`, `.png`, or `.webp` into a chosen output folder with automatic collision avoidance (`<name>_thumb.jpg`, `_1`, ...). Matching generation parameters reuse previously cached thumbnails in AppData.

---

### 7. Settings & Cache Management
- **External Binaries**: Configure custom paths for `ffmpeg.exe`, `ffprobe.exe`, and `exiftool.exe`, or leave blank for auto-detection. Click **Re-check Tools** or **Save Settings** to validate versions.
- **Processing & Defaults**:
  - **Max Concurrent Workers** (`1`–`8`, default `3`)
  - **Library Thumbnail Cache Size** (`200 px`, `320 px`, or `480 px`)
  - **Default Export / Output Folder**
- **Windows AppData & Cache**: Inspect the SQLite database path and thumbnail cache size/count, or click **Clear Thumbnail Cache** (with confirmation) to remove cached preview files without touching original media.

---

## Supported Media Formats

- **Images**: `jpg`, `jpeg`, `png`, `webp`, `gif`, `bmp`, `tiff`, `tif`, `heic`, `heif`, `avif`, `ico`, `cr2`, `cr3`, `nef`, `arw`, `dng`, `orf`, `rw2`
- **Videos**: `mp4`, `mov`, `mkv`, `avi`, `webm`, `wmv`, `flv`, `m4v`, `mpg`, `mpeg`, `ts`, `mts`, `m2ts`, `3gp`
- **Audio**: `mp3`, `wav`, `flac`, `aac`, `m4a`, `ogg`, `opus`, `wma`, `aiff`, `aif`, `alac`

---

## Storage, Performance & Safety Guarantees

- **Local SQLite Storage**: Stored under Windows AppData at `%APPDATA%\com.metastudio.desktop\metastudio.db` (`WAL` mode enabled), with cached thumbnails stored in `%APPDATA%\com.metastudio.desktop\thumbnails\`.
- **Non-Blocking Processing**: Folder scanning, media probing, metadata writes, FFmpeg transcoding, and thumbnail generation all execute asynchronously off the UI thread with bounded concurrency.
- **Safety Rules**:
  - Original files are never moved on import and never overwritten during conversion or thumbnail export.
  - All external process invocations pass arguments directly (`Command::arg`) without shell execution (`cmd.exe` / PowerShell) and suppress console window popups (`CREATE_NO_WINDOW`).
  - Temporary files created during metadata updates, conversions, and thumbnail generation are cleaned up automatically on failure or cancellation.
  - Destructive or mutating batch operations (unlinking indexed folders, executing bulk rename, undoing rename batches, clearing thumbnail cache) require user confirmation.

---

## Automated Testing

Run the frontend unit tests (Vitest) and build check:

```powershell
npm test
npm run build
```

Run the Rust backend automated tests (covers path validation, SQLite settings persistence, recursive Unicode scanning, metadata inspection/editing & unsupported/read-only rejection, bulk rename collision/case-rename/undo, FFmpeg conversion/cancellation, and thumbnail generation/caching):

```powershell
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## Troubleshooting

- **FFmpeg / FFprobe / ExifTool shows "Missing" on Dashboard**:
  Ensure the tools are installed on `PATH` (for example via Chocolatey) or browse directly to `ffmpeg.exe`, `ffprobe.exe`, and `exiftool.exe` in **Settings**, then click **Save Settings**.
- **Metadata Editor fields are disabled for a file**:
  Some formats (such as `.bmp`, `.ico`, or proprietary camera RAW formats like `.cr2`/`.nef`/`.arw`) are intentionally restricted to inspect-only mode so files are never corrupted.
- **Preview image does not render directly in WebView**:
  For formats WebView2 cannot natively decode (such as `.heic`, `.tiff`, or RAW images), MetaStudio automatically falls back to generating a cached preview thumbnail via FFmpeg/Rust.
- **NSIS installer build fails**:
  Verify `makensis.exe` (NSIS) and WebView2 Runtime are installed on Windows before running `npx tauri build`.

---

## License

MetaStudio's source code is licensed under the [MIT License](LICENSE).

External CLI tools invoked by MetaStudio (**FFmpeg**, **FFprobe**, and **ExifTool**) are not bundled in this repository and remain subject to their own respective licenses when installed separately by the user.
