import { useCallback, useEffect, useMemo, useState } from "react";
import {
  FilePlus,
  RefreshCw,
  Save,
  Search,
  CheckCircle2,
  AlertTriangle,
  Layers,
} from "lucide-react";
import { api } from "../api/tauri";
import type {
  BulkMetadataEditResult,
  EditableMetadata,
  MediaItem,
  MediaMetadata,
  MetadataPatch,
} from "../types";
import { formatBytes, formatDuration } from "../utils/format";

interface MetadataPageProps {
  selectedItems: MediaItem[];
  onMetadataUpdated: () => void;
}

const EDITABLE_FIELD_DEFS: {
  key: keyof EditableMetadata;
  label: string;
  placeholder: string;
}[] = [
  { key: "title", label: "Title", placeholder: "Media title" },
  { key: "artist", label: "Artist / Author", placeholder: "Creator or artist name" },
  { key: "album", label: "Album", placeholder: "Album or collection" },
  { key: "description", label: "Description / Comment", placeholder: "Caption, notes, or comment" },
  { key: "copyright", label: "Copyright / Rights", placeholder: "e.g. © 2026 Studio" },
  { key: "keywords", label: "Keywords / Genre", placeholder: "Comma-separated tags" },
  { key: "rating", label: "Rating", placeholder: "e.g. 5" },
  { key: "dateTaken", label: "Date Taken / Year", placeholder: "e.g. 2026:12:23 10:30:00 or 2026" },
  { key: "cameraMake", label: "Camera Make", placeholder: "e.g. Canon, Sony, Fujifilm" },
  { key: "cameraModel", label: "Camera Model", placeholder: "e.g. EOS R5" },
];

const EMPTY_FORM: EditableMetadata = {
  title: "",
  artist: "",
  album: "",
  description: "",
  copyright: "",
  keywords: "",
  rating: "",
  dateTaken: "",
  cameraMake: "",
  cameraModel: "",
};

export function MetadataPage({ selectedItems, onMetadataUpdated }: MetadataPageProps) {
  const [localPaths, setLocalPaths] = useState<string[]>([]);
  const targetPaths = useMemo(
    () => (localPaths.length > 0 ? localPaths : selectedItems.map((i) => i.path)),
    [localPaths, selectedItems]
  );

  const [activePath, setActivePath] = useState<string>("");
  const [mode, setMode] = useState<"single" | "bulk">("single");

  const [meta, setMeta] = useState<MediaMetadata | null>(null);
  const [form, setForm] = useState<EditableMetadata>(EMPTY_FORM);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [tagSearch, setTagSearch] = useState("");
  const [statusMsg, setStatusMsg] = useState<{ kind: "success" | "error" | "info"; text: string } | null>(
    null
  );

  // Bulk edit state
  const [bulkForm, setBulkForm] = useState<EditableMetadata>(EMPTY_FORM);
  const [bulkEnabled, setBulkEnabled] = useState<Record<keyof EditableMetadata, boolean>>({
    title: false,
    artist: false,
    album: false,
    description: false,
    copyright: false,
    keywords: false,
    rating: false,
    dateTaken: false,
    cameraMake: false,
    cameraModel: false,
  });
  const [bulkResult, setBulkResult] = useState<BulkMetadataEditResult | null>(null);

  useEffect(() => {
    if (targetPaths.length === 0) {
      setActivePath("");
      setMeta(null);
      return;
    }
    if (!targetPaths.includes(activePath)) {
      setActivePath(targetPaths[0]);
    }
    if (targetPaths.length <= 1 && mode === "bulk") {
      setMode("single");
    }
  }, [targetPaths, activePath, mode]);

  const loadMetadata = useCallback(async (path: string, forceRefresh = false) => {
    if (!path) return;
    setLoading(true);
    setStatusMsg(null);
    try {
      const result = await api.inspectMediaMetadata(path, forceRefresh);
      setMeta(result);
      setForm({ ...result.editableFields });
    } catch (err) {
      setMeta(null);
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (activePath && mode === "single") {
      void loadMetadata(activePath, false);
    }
  }, [activePath, mode, loadMetadata]);

  const handlePickFiles = async () => {
    const picked = await api.pickMediaFiles("Select Media Files to Inspect");
    if (picked.length > 0) {
      setLocalPaths(picked);
      setActivePath(picked[0]);
      setBulkResult(null);
    }
  };

  const dirtyFields = useMemo(() => {
    if (!meta) return [] as (keyof EditableMetadata)[];
    return EDITABLE_FIELD_DEFS.map((d) => d.key).filter(
      (k) => form[k] !== meta.editableFields[k]
    );
  }, [form, meta]);

  const handleSaveSingle = async () => {
    if (!meta || dirtyFields.length === 0) return;
    const patch: MetadataPatch = {};
    for (const k of dirtyFields) {
      patch[k] = form[k];
    }

    setSaving(true);
    setStatusMsg(null);
    try {
      const outcome = await api.updateMediaMetadata(meta.path, patch);
      if (outcome.success && outcome.modified && outcome.metadata) {
        setMeta(outcome.metadata);
        setForm({ ...outcome.metadata.editableFields });
        onMetadataUpdated();
        setStatusMsg({
          kind: "success",
          text: "Metadata saved to disk, verified, and refreshed.",
        });
      } else {
        setStatusMsg({
          kind: "error",
          text: outcome.error ?? "Original file was not modified.",
        });
      }
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setSaving(false);
    }
  };

  const handleSaveBulk = async () => {
    const patch: MetadataPatch = {};
    let selectedFields = 0;
    for (const def of EDITABLE_FIELD_DEFS) {
      if (bulkEnabled[def.key]) {
        patch[def.key] = bulkForm[def.key];
        selectedFields += 1;
      }
    }
    if (selectedFields === 0) {
      setStatusMsg({
        kind: "error",
        text: "Enable at least one field checkbox to apply in bulk edit.",
      });
      return;
    }

    setSaving(true);
    setStatusMsg(null);
    setBulkResult(null);
    try {
      const res = await api.bulkUpdateMetadata(targetPaths, patch);
      setBulkResult(res);
      onMetadataUpdated();
      if (res.failed === 0) {
        setStatusMsg({
          kind: "success",
          text: `Updated and verified ${res.succeeded} of ${res.total} file(s).`,
        });
      } else {
        setStatusMsg({
          kind: "error",
          text: `Updated ${res.succeeded} file(s); ${res.failed} failed or were unsupported.`,
        });
      }
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setSaving(false);
    }
  };

  const filteredRawTags = useMemo(() => {
    if (!meta) return [];
    const q = tagSearch.trim().toLowerCase();
    if (!q) return meta.rawTags;
    return meta.rawTags.filter(
      (t) =>
        t.group.toLowerCase().includes(q) ||
        t.key.toLowerCase().includes(q) ||
        t.value.toLowerCase().includes(q)
    );
  }, [meta, tagSearch]);

  return (
    <div className="page">
      <header className="page-header">
        <div className="page-title-wrap">
          <h1 className="page-title">Metadata Inspector & Editor</h1>
          <p className="page-subtitle">
            EXIF, FFprobe streams, audio tags, verified editing, and bulk tagging
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          {targetPaths.length > 1 && (
            <div className="segmented">
              <button
                type="button"
                className={`seg-btn ${mode === "single" ? "active" : ""}`}
                onClick={() => setMode("single")}
              >
                Inspector
              </button>
              <button
                type="button"
                className={`seg-btn ${mode === "bulk" ? "active" : ""}`}
                onClick={() => setMode("bulk")}
              >
                <Layers size={12} style={{ verticalAlign: "-1px", marginRight: 4 }} />
                Bulk Edit ({targetPaths.length})
              </button>
            </div>
          )}
          <button type="button" className="btn" onClick={() => void handlePickFiles()}>
            <FilePlus size={14} /> Pick Files
          </button>
          {localPaths.length > 0 && selectedItems.length > 0 && (
            <button
              type="button"
              className="btn"
              onClick={() => {
                setLocalPaths([]);
                setBulkResult(null);
              }}
            >
              Use Library Selection ({selectedItems.length})
            </button>
          )}
        </div>
      </header>

      {targetPaths.length === 0 ? (
        <div className="empty-state">
          <h3>No media selected</h3>
          <p>
            Select one or more files in Media Library or click Pick Files to inspect and edit
            EXIF, video, and audio metadata.
          </p>
          <button type="button" className="btn btn-primary" onClick={() => void handlePickFiles()}>
            <FilePlus size={14} /> Pick Media Files
          </button>
        </div>
      ) : (
        <div className="library-split">
          {targetPaths.length > 1 && (
            <aside
              style={{
                width: 240,
                flexShrink: 0,
                borderRight: "1px solid var(--border-subtle)",
                background: "var(--bg-sidebar)",
                overflowY: "auto",
                padding: 10,
                display: "flex",
                flexDirection: "column",
                gap: 4,
              }}
            >
              <div className="field-label" style={{ padding: "2px 6px 6px" }}>
                Queue ({targetPaths.length} files)
              </div>
              {targetPaths.map((p) => {
                const name = p.split(/[\\/]/).pop() ?? p;
                const active = p === activePath && mode === "single";
                return (
                  <button
                    key={p}
                    type="button"
                    className={`nav-item ${active ? "active" : ""}`}
                    style={{ fontSize: 12, padding: "6px 8px" }}
                    title={p}
                    onClick={() => {
                      setMode("single");
                      setActivePath(p);
                    }}
                  >
                    <span
                      style={{
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {name}
                    </span>
                  </button>
                );
              })}
            </aside>
          )}

          <div className="page-scroll" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
            {statusMsg && (
              <div
                className={`alert ${
                  statusMsg.kind === "success"
                    ? "alert-success"
                    : statusMsg.kind === "error"
                    ? "alert-error"
                    : "alert-info"
                }`}
              >
                {statusMsg.text}
              </div>
            )}

            {mode === "bulk" ? (
              <>
                <div className="card">
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      marginBottom: 10,
                    }}
                  >
                    <div>
                      <h2 className="card-title" style={{ margin: 0 }}>
                        Bulk Metadata Edit ({targetPaths.length} files)
                      </h2>
                      <p className="page-subtitle" style={{ marginTop: 3 }}>
                        Check only the fields you want to write. Unsupported fields are skipped per
                        format.
                      </p>
                    </div>
                    <button
                      type="button"
                      className="btn btn-primary"
                      onClick={() => void handleSaveBulk()}
                      disabled={saving}
                    >
                      <Save size={14} /> {saving ? "Applying..." : "Apply to All"}
                    </button>
                  </div>

                  <div className="form-grid" style={{ gridTemplateColumns: "1fr 1fr", gap: 12 }}>
                    {EDITABLE_FIELD_DEFS.map((def) => (
                      <div key={def.key} className="field">
                        <label
                          className="field-label"
                          style={{ display: "flex", alignItems: "center", gap: 6, cursor: "pointer" }}
                        >
                          <input
                            type="checkbox"
                            checked={bulkEnabled[def.key]}
                            onChange={(e) =>
                              setBulkEnabled((prev) => ({ ...prev, [def.key]: e.target.checked }))
                            }
                          />
                          {def.label}
                        </label>
                        <input
                          className="input"
                          disabled={!bulkEnabled[def.key]}
                          value={bulkForm[def.key]}
                          placeholder={def.placeholder}
                          onChange={(e) =>
                            setBulkForm((prev) => ({ ...prev, [def.key]: e.target.value }))
                          }
                        />
                      </div>
                    ))}
                  </div>
                </div>

                {bulkResult && (
                  <div className="card">
                    <h2 className="card-title">
                      Bulk Update Results ({bulkResult.succeeded} succeeded, {bulkResult.failed} failed)
                    </h2>
                    <div className="media-table-wrap">
                      <table className="media-table">
                        <thead>
                          <tr>
                            <th>File</th>
                            <th style={{ width: 120 }}>Status</th>
                            <th>Details</th>
                          </tr>
                        </thead>
                        <tbody>
                          {bulkResult.outcomes.map((o) => (
                            <tr key={o.path}>
                              <td className="mono" title={o.path}>
                                {o.path.split(/[\\/]/).pop()}
                              </td>
                              <td>
                                {o.success && o.modified ? (
                                  <span className="pill pill-success">
                                    <CheckCircle2 size={12} /> Verified
                                  </span>
                                ) : (
                                  <span className="pill pill-danger">
                                    <AlertTriangle size={12} /> Failed
                                  </span>
                                )}
                              </td>
                              <td style={{ color: "var(--text-secondary)" }}>
                                {o.error ?? "Updated and verified on disk"}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  </div>
                )}
              </>
            ) : loading && !meta ? (
              <div className="empty-state">
                <h3>Inspecting metadata...</h3>
              </div>
            ) : meta ? (
              <>
                <div className="card">
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: 10,
                      flexWrap: "wrap",
                    }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                        <strong style={{ fontSize: 14 }}>{meta.filename}</strong>
                        <span className="pill pill-muted">{meta.extension.toUpperCase()}</span>
                        <span className="pill pill-muted">
                          Backend: {meta.capabilities.editorBackend}
                        </span>
                        <span className="pill pill-muted">
                          {meta.fromCache ? "Cached" : "Fresh from disk"}
                        </span>
                      </div>
                      <div className="mono" style={{ color: "var(--text-muted)", marginTop: 4 }}>
                        {meta.path}
                      </div>
                    </div>
                    <button
                      type="button"
                      className="btn"
                      onClick={() => void loadMetadata(meta.path, true)}
                      disabled={loading}
                    >
                      <RefreshCw size={14} /> Refresh from Disk
                    </button>
                  </div>

                  {meta.warnings.length > 0 && (
                    <div className="alert alert-info" style={{ marginTop: 10 }}>
                      {meta.warnings.join(" · ")}
                    </div>
                  )}
                </div>

                <div
                  style={{
                    display: "grid",
                    gridTemplateColumns: "repeat(auto-fit, minmax(290px, 1fr))",
                    gap: 14,
                  }}
                >
                  <div className="card">
                    <h2 className="card-title">Technical & Stream Specs</h2>
                    <div className="info-table">
                      <div className="info-row">
                        <span>Format / MIME</span>
                        <span>{meta.mimeType ?? meta.formatName ?? "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>Size</span>
                        <span>{formatBytes(meta.sizeBytes)}</span>
                      </div>
                      <div className="info-row">
                        <span>Dimensions</span>
                        <span>
                          {meta.width && meta.height ? `${meta.width} × ${meta.height}` : "—"}
                        </span>
                      </div>
                      <div className="info-row">
                        <span>Duration</span>
                        <span>{formatDuration(meta.durationSecs)}</span>
                      </div>
                      <div className="info-row">
                        <span>Frame Rate (FPS)</span>
                        <span>{meta.fps ? `${meta.fps} fps` : "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>Bitrate</span>
                        <span>
                          {meta.bitrateBps ? `${Math.round(meta.bitrateBps / 1000)} kbps` : "—"}
                        </span>
                      </div>
                      <div className="info-row">
                        <span>Video Codec</span>
                        <span>
                          {meta.videoCodec
                            ? `${meta.videoCodec}${meta.pixelFormat ? ` (${meta.pixelFormat})` : ""}`
                            : "—"}
                        </span>
                      </div>
                      <div className="info-row">
                        <span>Audio Codec</span>
                        <span>
                          {meta.audioCodec
                            ? `${meta.audioCodec}${
                                meta.sampleRate ? ` · ${meta.sampleRate} Hz` : ""
                              }${meta.channels ? ` · ${meta.channels}ch` : ""}`
                            : "—"}
                        </span>
                      </div>
                    </div>
                  </div>

                  <div className="card">
                    <h2 className="card-title">Camera & Capture Info</h2>
                    <div className="info-table">
                      <div className="info-row">
                        <span>Camera Make</span>
                        <span>{meta.cameraMake ?? "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>Camera Model</span>
                        <span>{meta.cameraModel ?? "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>Lens</span>
                        <span>{meta.lensModel ?? "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>ISO</span>
                        <span>{meta.iso ?? "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>Aperture</span>
                        <span>{meta.aperture ? `f/${meta.aperture}` : "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>Shutter Speed</span>
                        <span>{meta.shutterSpeed ?? "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>Focal Length</span>
                        <span>{meta.focalLength ?? "—"}</span>
                      </div>
                      <div className="info-row">
                        <span>Date Taken</span>
                        <span>{meta.dateTaken ?? "—"}</span>
                      </div>
                    </div>
                  </div>
                </div>

                <div className="card">
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      gap: 10,
                      marginBottom: 10,
                    }}
                  >
                    <div>
                      <h2 className="card-title" style={{ margin: 0 }}>
                        Edit Metadata
                      </h2>
                      <p className="page-subtitle" style={{ marginTop: 2 }}>
                        {meta.capabilities.notes}
                      </p>
                    </div>
                    <div style={{ display: "flex", gap: 8 }}>
                      <button
                        type="button"
                        className="btn"
                        disabled={dirtyFields.length === 0 || saving}
                        onClick={() => setForm({ ...meta.editableFields })}
                      >
                        Reset
                      </button>
                      <button
                        type="button"
                        className="btn btn-primary"
                        disabled={!meta.capabilities.canEdit || dirtyFields.length === 0 || saving}
                        onClick={() => void handleSaveSingle()}
                      >
                        <Save size={14} />
                        {saving
                          ? "Writing..."
                          : dirtyFields.length > 0
                          ? `Save ${dirtyFields.length} Change(s)`
                          : "Saved"}
                      </button>
                    </div>
                  </div>

                  <div className="form-grid" style={{ gridTemplateColumns: "1fr 1fr", gap: 12 }}>
                    {EDITABLE_FIELD_DEFS.map((def) => {
                      const supported =
                        meta.capabilities.canEdit &&
                        meta.capabilities.supportedFields.includes(def.key);
                      return (
                        <div key={def.key} className="field">
                          <label className="field-label">
                            {def.label}
                            {!supported && (
                              <span style={{ color: "var(--text-muted)", fontWeight: 400 }}>
                                {" "}
                                (unsupported)
                              </span>
                            )}
                          </label>
                          <input
                            className="input"
                            disabled={!supported || saving}
                            value={form[def.key]}
                            placeholder={supported ? def.placeholder : "Not supported for this format"}
                            onChange={(e) =>
                              setForm((prev) => ({ ...prev, [def.key]: e.target.value }))
                            }
                          />
                        </div>
                      );
                    })}
                  </div>
                </div>

                <div className="card">
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      marginBottom: 10,
                      gap: 10,
                    }}
                  >
                    <h2 className="card-title" style={{ margin: 0 }}>
                      All Detected Tags ({filteredRawTags.length})
                    </h2>
                    <div className="search-wrap">
                      <Search size={14} className="search-icon" />
                      <input
                        className="input search-input"
                        placeholder="Filter tags..."
                        value={tagSearch}
                        onChange={(e) => setTagSearch(e.target.value)}
                      />
                    </div>
                  </div>

                  <div className="media-table-wrap" style={{ maxHeight: 320, overflowY: "auto" }}>
                    <table className="media-table">
                      <thead>
                        <tr>
                          <th style={{ width: 130 }}>Group</th>
                          <th style={{ width: 200 }}>Tag</th>
                          <th>Value</th>
                        </tr>
                      </thead>
                      <tbody>
                        {filteredRawTags.map((t, idx) => (
                          <tr key={`${t.group}:${t.key}:${idx}`}>
                            <td>
                              <span className="pill pill-muted">{t.group}</span>
                            </td>
                            <td className="mono">{t.key}</td>
                            <td className="mono" style={{ wordBreak: "break-word" }}>
                              {t.value}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                </div>
              </>
            ) : null}
          </div>
        </div>
      )}
    </div>
  );
}
