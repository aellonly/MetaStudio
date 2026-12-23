import { useEffect, useMemo, useState } from "react";
import {
  FilePlus,
  FolderSearch,
  Image as ImageIcon,
  CheckCircle2,
  AlertTriangle,
} from "lucide-react";
import { api } from "../api/tauri";
import type {
  MediaItem,
  ThumbnailBatchResult,
  ThumbnailGenerateOptions,
} from "../types";

interface ThumbnailPageProps {
  selectedItems: MediaItem[];
}

export function ThumbnailPage({ selectedItems }: ThumbnailPageProps) {
  const [localPaths, setLocalPaths] = useState<string[]>([]);
  const targetPaths = useMemo(
    () => (localPaths.length > 0 ? localPaths : selectedItems.map((i) => i.path)),
    [localPaths, selectedItems]
  );

  const [options, setOptions] = useState<ThumbnailGenerateOptions>({
    width: 320,
    height: 240,
    keepAspectRatio: true,
    videoTimestamp: "25%",
    outputFormat: "jpg",
    outputDir: "",
  });

  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<ThumbnailBatchResult | null>(null);
  const [statusMsg, setStatusMsg] = useState<{ kind: "success" | "error"; text: string } | null>(
    null
  );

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
          outputDir: `${first.slice(0, idx)}${sep}MetaStudio_Thumbnails`,
        }));
      }
    }
  }, [targetPaths, options.outputDir]);

  const handlePickFiles = async () => {
    const picked = await api.pickMediaFiles("Select Images or Videos");
    if (picked.length > 0) {
      setLocalPaths(picked);
      setResult(null);
    }
  };

  const handlePickOutputDir = async () => {
    const folder = await api.pickFolder("Select Thumbnail Output Folder");
    if (folder) {
      setOptions((o) => ({ ...o, outputDir: folder }));
    }
  };

  const handleGenerate = async () => {
    if (targetPaths.length === 0) return;
    if (!options.outputDir.trim()) {
      setStatusMsg({ kind: "error", text: "Please select an output folder." });
      return;
    }

    setRunning(true);
    setStatusMsg(null);
    setResult(null);
    try {
      const res = await api.generateThumbnailsBatch(targetPaths, options);
      setResult(res);
      if (res.failed === 0) {
        setStatusMsg({
          kind: "success",
          text: `Generated ${res.completed} thumbnail(s) into ${options.outputDir}.`,
        });
      } else {
        setStatusMsg({
          kind: "error",
          text: `Generated ${res.completed} thumbnail(s); ${res.failed} failed.`,
        });
      }
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setRunning(false);
    }
  };

  return (
    <div className="page">
      <header className="page-header">
        <div className="page-title-wrap">
          <h1 className="page-title">Thumbnail Generator</h1>
          <p className="page-subtitle">
            Batch image resizing and timestamped video frame extraction with disk cache reuse
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn" onClick={() => void handlePickFiles()} disabled={running}>
            <FilePlus size={14} /> Pick Files
          </button>
          {localPaths.length > 0 && selectedItems.length > 0 && (
            <button
              type="button"
              className="btn"
              onClick={() => setLocalPaths([])}
              disabled={running}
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
            <ImageIcon size={34} style={{ color: "var(--text-muted)" }} />
            <h3>No images or videos selected</h3>
            <p>
              Select files in Media Library or click Pick Files to generate custom thumbnails and
              extract video frames.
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
                  Thumbnail Settings ({targetPaths.length} file(s))
                </h2>
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={running}
                  onClick={() => void handleGenerate()}
                >
                  <ImageIcon size={14} />
                  {running ? "Generating..." : `Generate ${targetPaths.length} Thumbnail(s)`}
                </button>
              </div>

              <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginBottom: 12 }}>
                {[
                  { label: "160 × 160", w: 160, h: 160 },
                  { label: "320 × 240", w: 320, h: 240 },
                  { label: "640 × 360", w: 640, h: 360 },
                  { label: "1280 × 720", w: 1280, h: 720 },
                ].map((preset) => (
                  <button
                    key={preset.label}
                    type="button"
                    className="btn"
                    disabled={running}
                    onClick={() =>
                      setOptions((o) => ({ ...o, width: preset.w, height: preset.h }))
                    }
                  >
                    {preset.label}
                  </button>
                ))}
              </div>

              <div
                className="form-grid"
                style={{ gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))", gap: 12 }}
              >
                <div className="field">
                  <label className="field-label">Width (px)</label>
                  <input
                    type="number"
                    min={16}
                    max={4096}
                    className="input"
                    disabled={running}
                    value={options.width}
                    onChange={(e) =>
                      setOptions((o) => ({
                        ...o,
                        width: Math.min(4096, Math.max(16, Number(e.target.value) || 320)),
                      }))
                    }
                  />
                </div>
                <div className="field">
                  <label className="field-label">Height (px)</label>
                  <input
                    type="number"
                    min={16}
                    max={4096}
                    className="input"
                    disabled={running}
                    value={options.height}
                    onChange={(e) =>
                      setOptions((o) => ({
                        ...o,
                        height: Math.min(4096, Math.max(16, Number(e.target.value) || 240)),
                      }))
                    }
                  />
                </div>
                <div className="field">
                  <label className="field-label">Output Format</label>
                  <select
                    className="select"
                    disabled={running}
                    value={options.outputFormat}
                    onChange={(e) =>
                      setOptions((o) => ({
                        ...o,
                        outputFormat: e.target.value as ThumbnailGenerateOptions["outputFormat"],
                      }))
                    }
                  >
                    <option value="jpg">JPEG (.jpg)</option>
                    <option value="png">PNG (.png)</option>
                    <option value="webp">WebP (.webp)</option>
                  </select>
                </div>
                <div className="field" style={{ justifyContent: "flex-end" }}>
                  <label style={{ display: "inline-flex", alignItems: "center", gap: 6, minHeight: 30 }}>
                    <input
                      type="checkbox"
                      disabled={running}
                      checked={options.keepAspectRatio}
                      onChange={(e) =>
                        setOptions((o) => ({ ...o, keepAspectRatio: e.target.checked }))
                      }
                    />
                    Keep aspect ratio
                  </label>
                </div>
              </div>

              <div
                className="form-grid"
                style={{ gridTemplateColumns: "1fr 1.6fr", gap: 12, marginTop: 12 }}
              >
                <div className="field">
                  <label className="field-label">
                    Video Frame Timestamp (e.g. 00:00:02, 1.5, or 25%)
                  </label>
                  <div className="field-row">
                    <input
                      className="input mono"
                      disabled={running}
                      value={options.videoTimestamp}
                      onChange={(e) =>
                        setOptions((o) => ({ ...o, videoTimestamp: e.target.value }))
                      }
                    />
                    {["0", "25%", "50%", "75%"].map((ts) => (
                      <button
                        key={ts}
                        type="button"
                        className="btn"
                        disabled={running}
                        onClick={() => setOptions((o) => ({ ...o, videoTimestamp: ts }))}
                      >
                        {ts === "0" ? "Start" : ts}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="field">
                  <label className="field-label">Output Folder</label>
                  <div className="field-row">
                    <input
                      className="input mono"
                      disabled={running}
                      value={options.outputDir}
                      onChange={(e) => setOptions((o) => ({ ...o, outputDir: e.target.value }))}
                    />
                    <button
                      type="button"
                      className="btn"
                      disabled={running}
                      onClick={() => void handlePickOutputDir()}
                    >
                      <FolderSearch size={14} /> Browse
                    </button>
                  </div>
                </div>
              </div>
            </div>

            {result ? (
              <div className="card">
                <h2 className="card-title">
                  Generated Thumbnails ({result.completed} completed, {result.failed} failed)
                </h2>
                <div className="media-grid">
                  {result.items.map((item) => (
                    <div key={item.inputPath} className="media-card">
                      <div className="card-thumb">
                        {item.outputPath ? (
                          <img src={api.assetUrl(item.outputPath)} alt={item.inputPath} />
                        ) : (
                          <AlertTriangle size={24} style={{ color: "var(--danger)" }} />
                        )}
                      </div>
                      <div className="card-meta">
                        <div className="card-name" title={item.outputPath ?? item.inputPath}>
                          {(item.outputPath ?? item.inputPath).split(/[\\/]/).pop()}
                        </div>
                        <div className="card-sub">
                          <span>
                            {item.width && item.height
                              ? `${item.width}×${item.height}`
                              : item.error ?? "Failed"}
                          </span>
                          <span>
                            {item.status === "completed" ? (
                              item.fromCache ? (
                                "Cached"
                              ) : (
                                <CheckCircle2 size={12} style={{ color: "var(--success)" }} />
                              )
                            ) : (
                              "Error"
                            )}
                          </span>
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <div className="card">
                <h2 className="card-title">Queued Files ({targetPaths.length})</h2>
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  {targetPaths.slice(0, 20).map((p) => (
                    <div key={p} className="mono" style={{ color: "var(--text-secondary)" }}>
                      {p}
                    </div>
                  ))}
                  {targetPaths.length > 20 && (
                    <div style={{ color: "var(--text-muted)" }}>
                      ...and {targetPaths.length - 20} more
                    </div>
                  )}
                </div>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
