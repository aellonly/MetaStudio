import { useEffect, useMemo, useState } from "react";
import {
  FilePlus,
  FolderSearch,
  Play,
  Square,
  CheckCircle2,
  AlertTriangle,
} from "lucide-react";
import { api } from "../api/tauri";
import type {
  ConvertBatchResult,
  ConvertOptions,
  ConvertProgressEvent,
  MediaItem,
} from "../types";

interface ConverterPageProps {
  selectedItems: MediaItem[];
}

interface PresetDef {
  id: string;
  label: string;
  patch: Partial<ConvertOptions>;
}

const PRESETS: PresetDef[] = [
  {
    id: "webp_opt",
    label: "WebP Image (Balanced)",
    patch: { outputFormat: "webp", quality: "medium" },
  },
  {
    id: "jpg_hq",
    label: "JPEG (High Quality)",
    patch: { outputFormat: "jpg", quality: "high" },
  },
  {
    id: "png_lossless",
    label: "PNG (Lossless)",
    patch: { outputFormat: "png", quality: "high" },
  },
  {
    id: "mp4_1080",
    label: "MP4 H.264 (1080p)",
    patch: { outputFormat: "mp4", quality: "medium", videoResolution: "1080p", audioBitrate: "192k" },
  },
  {
    id: "mp4_720",
    label: "MP4 H.264 (720p Compact)",
    patch: { outputFormat: "mp4", quality: "medium", videoResolution: "720p", audioBitrate: "128k" },
  },
  {
    id: "webm_vp9",
    label: "WebM VP9 (Web)",
    patch: { outputFormat: "webm", quality: "medium", videoResolution: "1080p", audioBitrate: "128k" },
  },
  {
    id: "mp3_320",
    label: "MP3 Audio (320k)",
    patch: { outputFormat: "mp3", quality: "high", audioBitrate: "320k" },
  },
  {
    id: "m4a_192",
    label: "AAC / M4A (192k)",
    patch: { outputFormat: "m4a", quality: "medium", audioBitrate: "192k" },
  },
  {
    id: "flac_lossless",
    label: "FLAC (Lossless Audio)",
    patch: { outputFormat: "flac", quality: "high" },
  },
];

const IMAGE_FORMATS = ["webp", "jpg", "png", "avif", "tiff", "bmp"];
const VIDEO_FORMATS = ["mp4", "mkv", "webm", "mov"];
const AUDIO_FORMATS = ["mp3", "m4a", "flac", "wav", "ogg", "opus"];

export function ConverterPage({ selectedItems }: ConverterPageProps) {
  const [localPaths, setLocalPaths] = useState<string[]>([]);
  const targetPaths = useMemo(
    () => (localPaths.length > 0 ? localPaths : selectedItems.map((i) => i.path)),
    [localPaths, selectedItems]
  );

  const [options, setOptions] = useState<ConvertOptions>({
    outputFormat: "webp",
    quality: "medium",
    videoResolution: "original",
    audioBitrate: "192k",
    outputDir: "",
  });

  const [runningJobId, setRunningJobId] = useState<string | null>(null);
  const [progressMap, setProgressMap] = useState<Record<string, ConvertProgressEvent>>({});
  const [batchResult, setBatchResult] = useState<ConvertBatchResult | null>(null);
  const [statusMsg, setStatusMsg] = useState<{ kind: "success" | "error"; text: string } | null>(
    null
  );

  // Suggest sensible default format & output directory
  useEffect(() => {
    api
      .getSettings()
      .then((s) => {
        if (s.defaultOutputDir) {
          setOptions((prev) => (prev.outputDir ? prev : { ...prev, outputDir: s.defaultOutputDir }));
        }
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!options.outputDir && targetPaths.length > 0) {
      const first = targetPaths[0];
      const sep = first.includes("\\") ? "\\" : "/";
      const idx = Math.max(first.lastIndexOf("\\"), first.lastIndexOf("/"));
      if (idx > 0) {
        setOptions((prev) => ({
          ...prev,
          outputDir: `${first.slice(0, idx)}${sep}MetaStudio_Converted`,
        }));
      }
    }
  }, [targetPaths, options.outputDir]);

  useEffect(() => {
    if (localPaths.length === 0 && selectedItems.length > 0) {
      const kind = selectedItems[0].mediaKind;
      setOptions((prev) => {
        if (kind === "video" && IMAGE_FORMATS.includes(prev.outputFormat)) {
          return { ...prev, outputFormat: "mp4", videoResolution: "1080p" };
        }
        if (kind === "audio" && !AUDIO_FORMATS.includes(prev.outputFormat)) {
          return { ...prev, outputFormat: "mp3" };
        }
        if (kind === "image" && !IMAGE_FORMATS.includes(prev.outputFormat)) {
          return { ...prev, outputFormat: "webp" };
        }
        return prev;
      });
    }
  }, [selectedItems, localPaths.length]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    api
      .onConvertProgress((evt) => {
        setProgressMap((prev) => ({ ...prev, [evt.inputPath]: evt }));
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const handlePickFiles = async () => {
    const picked = await api.pickMediaFiles("Select Media Files to Convert");
    if (picked.length > 0) {
      setLocalPaths(picked);
      setBatchResult(null);
      setProgressMap({});
    }
  };

  const handlePickOutputDir = async () => {
    const folder = await api.pickFolder("Select Output Folder");
    if (folder) {
      setOptions((prev) => ({ ...prev, outputDir: folder }));
    }
  };

  const handleStart = async () => {
    if (targetPaths.length === 0) return;
    if (!options.outputDir.trim()) {
      setStatusMsg({ kind: "error", text: "Please choose an output folder." });
      return;
    }

    const jobId = `conv_${Date.now()}`;
    setRunningJobId(jobId);
    setBatchResult(null);
    setStatusMsg(null);
    setProgressMap({});

    try {
      const result = await api.startConversion(jobId, targetPaths, options);
      setBatchResult(result);
      if (result.cancelled > 0) {
        setStatusMsg({
          kind: "error",
          text: `Cancelled (${result.completed} completed, ${result.cancelled} cancelled, ${result.failed} failed).`,
        });
      } else if (result.failed > 0) {
        setStatusMsg({
          kind: "error",
          text: `Finished with errors: ${result.completed} converted, ${result.failed} failed.`,
        });
      } else {
        setStatusMsg({
          kind: "success",
          text: `Converted ${result.completed} file(s) safely into ${options.outputDir}. Originals preserved.`,
        });
      }
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setRunningJobId(null);
    }
  };

  const handleCancel = async () => {
    if (!runningJobId) return;
    try {
      await api.cancelConversion(runningJobId);
    } catch {
      // Ignore cancel race
    }
  };

  const isVideoFmt = VIDEO_FORMATS.includes(options.outputFormat);
  const isAudioOrVideoFmt = isVideoFmt || AUDIO_FORMATS.includes(options.outputFormat);

  return (
    <div className="page">
      <header className="page-header">
        <div className="page-title-wrap">
          <h1 className="page-title">Media Converter</h1>
          <p className="page-subtitle">
            Batch FFmpeg conversion with presets, collision safety, and original file preservation
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button
            type="button"
            className="btn"
            onClick={() => void handlePickFiles()}
            disabled={Boolean(runningJobId)}
          >
            <FilePlus size={14} /> Pick Files
          </button>
          {localPaths.length > 0 && selectedItems.length > 0 && (
            <button
              type="button"
              className="btn"
              onClick={() => setLocalPaths([])}
              disabled={Boolean(runningJobId)}
            >
              Use Library Selection ({selectedItems.length})
            </button>
          )}
        </div>
      </header>

      <div className="page-scroll" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        {statusMsg && (
          <div className={`alert ${statusMsg.kind === "success" ? "alert-success" : "alert-error"}`}>
            {statusMsg.text}
          </div>
        )}

        {targetPaths.length === 0 ? (
          <div className="empty-state">
            <h3>No media queued for conversion</h3>
            <p>
              Select images, videos, or audio files in Media Library or click Pick Files to convert
              them with FFmpeg.
            </p>
            <button type="button" className="btn btn-primary" onClick={() => void handlePickFiles()}>
              <FilePlus size={14} /> Pick Media Files
            </button>
          </div>
        ) : (
          <>
            <div className="card">
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                  marginBottom: 12,
                  gap: 10,
                }}
              >
                <h2 className="card-title" style={{ margin: 0 }}>
                  Quick Presets
                </h2>
                <div style={{ display: "flex", gap: 8 }}>
                  {runningJobId ? (
                    <button
                      type="button"
                      className="btn btn-danger"
                      onClick={() => void handleCancel()}
                    >
                      <Square size={13} /> Cancel Batch
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="btn btn-primary"
                      onClick={() => void handleStart()}
                    >
                      <Play size={14} /> Convert {targetPaths.length} File(s)
                    </button>
                  )}
                </div>
              </div>

              <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginBottom: 14 }}>
                {PRESETS.map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    className="btn"
                    disabled={Boolean(runningJobId)}
                    onClick={() => setOptions((prev) => ({ ...prev, ...p.patch }))}
                  >
                    {p.label}
                  </button>
                ))}
              </div>

              <div
                className="form-grid"
                style={{ gridTemplateColumns: "repeat(auto-fit, minmax(175px, 1fr))", gap: 12 }}
              >
                <div className="field">
                  <label className="field-label">Output Format</label>
                  <select
                    className="select"
                    disabled={Boolean(runningJobId)}
                    value={options.outputFormat}
                    onChange={(e) =>
                      setOptions((o) => ({ ...o, outputFormat: e.target.value }))
                    }
                  >
                    <optgroup label="Images">
                      {IMAGE_FORMATS.map((f) => (
                        <option key={f} value={f}>
                          {f.toUpperCase()}
                        </option>
                      ))}
                    </optgroup>
                    <optgroup label="Video">
                      {VIDEO_FORMATS.map((f) => (
                        <option key={f} value={f}>
                          {f.toUpperCase()}
                        </option>
                      ))}
                    </optgroup>
                    <optgroup label="Audio (or Extract from Video)">
                      {AUDIO_FORMATS.map((f) => (
                        <option key={f} value={f}>
                          {f.toUpperCase()}
                        </option>
                      ))}
                    </optgroup>
                  </select>
                </div>

                <div className="field">
                  <label className="field-label">Quality</label>
                  <select
                    className="select"
                    disabled={Boolean(runningJobId)}
                    value={options.quality}
                    onChange={(e) =>
                      setOptions((o) => ({
                        ...o,
                        quality: e.target.value as ConvertOptions["quality"],
                      }))
                    }
                  >
                    <option value="high">High Quality</option>
                    <option value="medium">Balanced</option>
                    <option value="low">Compact File Size</option>
                  </select>
                </div>

                <div className="field">
                  <label className="field-label">Video Resolution</label>
                  <select
                    className="select"
                    disabled={!isVideoFmt || Boolean(runningJobId)}
                    value={options.videoResolution}
                    onChange={(e) =>
                      setOptions((o) => ({
                        ...o,
                        videoResolution: e.target.value as ConvertOptions["videoResolution"],
                      }))
                    }
                  >
                    <option value="original">Original Resolution</option>
                    <option value="2160p">4K (2160p max)</option>
                    <option value="1080p">1080p max</option>
                    <option value="720p">720p max</option>
                    <option value="480p">480p max</option>
                  </select>
                </div>

                <div className="field">
                  <label className="field-label">Audio Bitrate</label>
                  <select
                    className="select"
                    disabled={!isAudioOrVideoFmt || Boolean(runningJobId)}
                    value={options.audioBitrate}
                    onChange={(e) =>
                      setOptions((o) => ({
                        ...o,
                        audioBitrate: e.target.value as ConvertOptions["audioBitrate"],
                      }))
                    }
                  >
                    <option value="320k">320 kbps</option>
                    <option value="256k">256 kbps</option>
                    <option value="192k">192 kbps</option>
                    <option value="128k">128 kbps</option>
                    <option value="96k">96 kbps</option>
                  </select>
                </div>
              </div>

              <div className="field" style={{ marginTop: 12 }}>
                <label className="field-label">Output Folder (originals are never overwritten)</label>
                <div className="field-row">
                  <input
                    className="input mono"
                    disabled={Boolean(runningJobId)}
                    value={options.outputDir}
                    placeholder="Select destination folder..."
                    onChange={(e) => setOptions((o) => ({ ...o, outputDir: e.target.value }))}
                  />
                  <button
                    type="button"
                    className="btn"
                    disabled={Boolean(runningJobId)}
                    onClick={() => void handlePickOutputDir()}
                  >
                    <FolderSearch size={14} /> Browse
                  </button>
                </div>
              </div>
            </div>

            <div className="card">
              <h2 className="card-title">Conversion Queue ({targetPaths.length})</h2>
              <div className="media-table-wrap">
                <table className="media-table">
                  <thead>
                    <tr>
                      <th>Source File</th>
                      <th style={{ width: 170 }}>Progress</th>
                      <th style={{ width: 120 }}>Status</th>
                      <th>Output / Details</th>
                    </tr>
                  </thead>
                  <tbody>
                    {targetPaths.map((p) => {
                      const prog = progressMap[p];
                      const resItem = batchResult?.items.find((i) => i.inputPath === p);
                      const status = resItem?.status ?? prog?.status ?? "queued";
                      const pct = status === "completed" ? 100 : prog?.percent ?? 0;
                      const outName =
                        resItem?.outputPath?.split(/[\\/]/).pop() ??
                        prog?.outputPath?.split(/[\\/]/).pop() ??
                        "—";
                      const errText = resItem?.error ?? prog?.error;

                      return (
                        <tr key={p}>
                          <td className="mono" title={p}>
                            {p.split(/[\\/]/).pop()}
                          </td>
                          <td>
                            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                              <div className="progress-track">
                                <div
                                  className={`progress-fill ${status}`}
                                  style={{ width: `${pct}%` }}
                                />
                              </div>
                              <span className="mono" style={{ width: 40, fontSize: 11 }}>
                                {Math.round(pct)}%
                              </span>
                            </div>
                          </td>
                          <td>
                            {status === "completed" && (
                              <span className="pill pill-success">
                                <CheckCircle2 size={12} /> Done
                              </span>
                            )}
                            {status === "running" && (
                              <span className="pill pill-warning">Converting</span>
                            )}
                            {status === "queued" && (
                              <span className="pill pill-muted">Ready</span>
                            )}
                            {(status === "failed" || status === "cancelled") && (
                              <span className="pill pill-danger">
                                <AlertTriangle size={12} />{" "}
                                {status === "cancelled" ? "Cancelled" : "Failed"}
                              </span>
                            )}
                          </td>
                          <td
                            className="mono"
                            style={{ fontSize: 11.5, color: "var(--text-secondary)" }}
                            title={errText ?? resItem?.outputPath ?? ""}
                          >
                            {errText ?? outName}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
