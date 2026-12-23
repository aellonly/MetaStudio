import { useCallback, useEffect, useMemo, useState } from "react";
import {
  FilePlus,
  Play,
  RotateCcw,
  History,
  CheckCircle2,
  AlertTriangle,
  ArrowRight,
} from "lucide-react";
import { api } from "../api/tauri";
import type {
  MediaItem,
  RenameBatchSummary,
  RenamePreviewResult,
  RenameRule,
} from "../types";
import { formatTimestamp } from "../utils/format";
import { ConfirmDialog } from "../components/ConfirmDialog";

interface BulkRenamePageProps {
  selectedItems: MediaItem[];
  onPathsChanged: (renames: { oldPath: string; newPath: string }[]) => void;
}

const DEFAULT_RULE: RenameRule = {
  prefix: "",
  suffix: "",
  numberingEnabled: false,
  numberingPosition: "suffix",
  numberingStart: 1,
  numberingStep: 1,
  numberingPadding: 3,
  numberingSeparator: "_",
  replaceFind: "",
  replaceWith: "",
  replaceRegex: false,
  replaceCaseSensitive: false,
  removeText: "",
  caseMode: "none",
  dateMode: "none",
  dateSource: "modified",
  dateFormat: "%Y-%m-%d",
  preserveExtension: true,
};

export function BulkRenamePage({ selectedItems, onPathsChanged }: BulkRenamePageProps) {
  const [localPaths, setLocalPaths] = useState<string[]>([]);
  const targetPaths = useMemo(
    () => (localPaths.length > 0 ? localPaths : selectedItems.map((i) => i.path)),
    [localPaths, selectedItems]
  );

  const [tab, setTab] = useState<"builder" | "history">("builder");
  const [rule, setRule] = useState<RenameRule>(DEFAULT_RULE);
  const [preview, setPreview] = useState<RenamePreviewResult | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<{ kind: "success" | "error"; text: string } | null>(
    null
  );
  const [executing, setExecuting] = useState(false);
  const [confirmExecute, setConfirmExecute] = useState(false);
  const [history, setHistory] = useState<RenameBatchSummary[]>([]);
  const [undoTarget, setUndoTarget] = useState<RenameBatchSummary | null>(null);

  const loadHistory = useCallback(async () => {
    try {
      const list = await api.listRenameHistory();
      setHistory(list);
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    }
  }, []);

  useEffect(() => {
    void loadHistory();
  }, [loadHistory]);

  useEffect(() => {
    if (targetPaths.length === 0) {
      setPreview(null);
      setPreviewError(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      api
        .previewBulkRename(targetPaths, rule)
        .then((res) => {
          if (!cancelled) {
            setPreview(res);
            setPreviewError(null);
          }
        })
        .catch((err) => {
          if (!cancelled) {
            setPreview(null);
            setPreviewError(String(err));
          }
        });
    }, 90);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [targetPaths, rule]);

  const handlePickFiles = async () => {
    const picked = await api.pickMediaFiles("Select Files for Bulk Rename");
    if (picked.length > 0) {
      setLocalPaths(picked);
      setTab("builder");
    }
  };

  const handleExecuteConfirmed = async () => {
    setConfirmExecute(false);
    setExecuting(true);
    setStatusMsg(null);
    try {
      const res = await api.executeBulkRename(targetPaths, rule);
      const changed = res.items
        .filter((i) => i.status === "ready")
        .map((i) => ({ oldPath: i.oldPath, newPath: i.newPath }));

      if (localPaths.length > 0) {
        const map = new Map(changed.map((c) => [c.oldPath, c.newPath]));
        setLocalPaths((prev) => prev.map((p) => map.get(p) ?? p));
      }
      onPathsChanged(changed);
      await loadHistory();
      setStatusMsg({
        kind: "success",
        text: `Renamed ${res.renamedCount} file(s). Saved undo batch.`,
      });
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setExecuting(false);
    }
  };

  const handleUndoConfirmed = async () => {
    if (!undoTarget) return;
    const batch = undoTarget;
    setUndoTarget(null);
    setExecuting(true);
    setStatusMsg(null);
    try {
      const count = await api.undoRenameBatch(batch.id);
      setLocalPaths([]);
      await loadHistory();
      onPathsChanged([]);
      setStatusMsg({
        kind: "success",
        text: `Restored ${count} file(s) from batch '${batch.description}'.`,
      });
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setExecuting(false);
    }
  };

  return (
    <div className="page">
      <header className="page-header">
        <div className="page-title-wrap">
          <h1 className="page-title">Bulk Rename</h1>
          <p className="page-subtitle">
            Live preview, collision detection, extension preservation, and safe undo history
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <div className="segmented">
            <button
              type="button"
              className={`seg-btn ${tab === "builder" ? "active" : ""}`}
              onClick={() => setTab("builder")}
            >
              Rename Rules ({targetPaths.length})
            </button>
            <button
              type="button"
              className={`seg-btn ${tab === "history" ? "active" : ""}`}
              onClick={() => {
                setTab("history");
                void loadHistory();
              }}
            >
              <History size={12} style={{ verticalAlign: "-1px", marginRight: 4 }} />
              Undo History ({history.filter((b) => !b.undone).length})
            </button>
          </div>
          <button type="button" className="btn" onClick={() => void handlePickFiles()}>
            <FilePlus size={14} /> Pick Files
          </button>
          {localPaths.length > 0 && selectedItems.length > 0 && (
            <button type="button" className="btn" onClick={() => setLocalPaths([])}>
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

        {tab === "history" ? (
          <div className="card">
            <h2 className="card-title">Rename History</h2>
            {history.length === 0 ? (
              <div style={{ color: "var(--text-secondary)" }}>
                No bulk rename operations recorded yet.
              </div>
            ) : (
              <div className="media-table-wrap">
                <table className="media-table">
                  <thead>
                    <tr>
                      <th>Description</th>
                      <th>Sample Changes</th>
                      <th style={{ width: 155 }}>Date</th>
                      <th style={{ width: 110 }}>Status</th>
                      <th style={{ width: 110 }}>Action</th>
                    </tr>
                  </thead>
                  <tbody>
                    {history.map((b) => (
                      <tr key={b.id}>
                        <td>{b.description}</td>
                        <td className="mono" style={{ fontSize: 11.5, color: "var(--text-secondary)" }}>
                          {b.sampleItems.join(" · ")}
                        </td>
                        <td style={{ color: "var(--text-secondary)" }}>
                          {formatTimestamp(b.createdAt)}
                        </td>
                        <td>
                          {b.undone ? (
                            <span className="pill pill-muted">Undone</span>
                          ) : (
                            <span className="pill pill-success">Active</span>
                          )}
                        </td>
                        <td>
                          <button
                            type="button"
                            className="btn"
                            disabled={b.undone || executing}
                            onClick={() => setUndoTarget(b)}
                          >
                            <RotateCcw size={13} /> Undo
                          </button>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        ) : targetPaths.length === 0 ? (
          <div className="empty-state">
            <h3>No files queued for renaming</h3>
            <p>
              Select files in Media Library or click Pick Files to configure rename rules with live
              collision checking.
            </p>
            <button type="button" className="btn btn-primary" onClick={() => void handlePickFiles()}>
              <FilePlus size={14} /> Pick Files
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
                  flexWrap: "wrap",
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: 14 }}>
                  <h2 className="card-title" style={{ margin: 0 }}>
                    Naming Rules
                  </h2>
                  <label
                    style={{ display: "inline-flex", alignItems: "center", gap: 6, cursor: "pointer" }}
                  >
                    <input
                      type="checkbox"
                      checked={rule.preserveExtension}
                      onChange={(e) =>
                        setRule((r) => ({ ...r, preserveExtension: e.target.checked }))
                      }
                    />
                    Preserve file extension
                  </label>
                </div>
                <div style={{ display: "flex", gap: 8 }}>
                  <button
                    type="button"
                    className="btn"
                    onClick={() => setRule(DEFAULT_RULE)}
                    disabled={executing}
                  >
                    Reset Rules
                  </button>
                  <button
                    type="button"
                    className="btn btn-primary"
                    disabled={!preview?.canExecute || executing}
                    onClick={() => setConfirmExecute(true)}
                  >
                    <Play size={14} /> Apply Rename ({preview?.readyCount ?? 0})
                  </button>
                </div>
              </div>

              <div
                className="form-grid"
                style={{ gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: 12 }}
              >
                <div className="field">
                  <label className="field-label">Prefix</label>
                  <input
                    className="input"
                    value={rule.prefix}
                    placeholder="e.g. vacation_"
                    onChange={(e) => setRule((r) => ({ ...r, prefix: e.target.value }))}
                  />
                </div>
                <div className="field">
                  <label className="field-label">Suffix</label>
                  <input
                    className="input"
                    value={rule.suffix}
                    placeholder="e.g. _edited"
                    onChange={(e) => setRule((r) => ({ ...r, suffix: e.target.value }))}
                  />
                </div>
                <div className="field">
                  <label className="field-label">Remove Text</label>
                  <input
                    className="input"
                    value={rule.removeText}
                    placeholder="Substring to strip"
                    onChange={(e) => setRule((r) => ({ ...r, removeText: e.target.value }))}
                  />
                </div>
                <div className="field">
                  <label className="field-label">Change Case</label>
                  <select
                    className="select"
                    value={rule.caseMode}
                    onChange={(e) =>
                      setRule((r) => ({
                        ...r,
                        caseMode: e.target.value as RenameRule["caseMode"],
                      }))
                    }
                  >
                    <option value="none">Keep Original Case</option>
                    <option value="lower">lowercase</option>
                    <option value="upper">UPPERCASE</option>
                    <option value="title">Title Case</option>
                    <option value="snake">snake_case</option>
                    <option value="kebab">kebab-case</option>
                  </select>
                </div>
              </div>

              <div
                className="form-grid"
                style={{
                  gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))",
                  gap: 12,
                  marginTop: 12,
                }}
              >
                <div className="field">
                  <label className="field-label">Replace Find</label>
                  <input
                    className="input"
                    value={rule.replaceFind}
                    placeholder="Text or regex pattern"
                    onChange={(e) => setRule((r) => ({ ...r, replaceFind: e.target.value }))}
                  />
                </div>
                <div className="field">
                  <label className="field-label">Replace With</label>
                  <input
                    className="input"
                    value={rule.replaceWith}
                    placeholder="Replacement text"
                    onChange={(e) => setRule((r) => ({ ...r, replaceWith: e.target.value }))}
                  />
                </div>
                <div className="field" style={{ justifyContent: "flex-end" }}>
                  <div style={{ display: "flex", gap: 14, minHeight: 30, alignItems: "center" }}>
                    <label style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                      <input
                        type="checkbox"
                        checked={rule.replaceRegex}
                        onChange={(e) =>
                          setRule((r) => ({ ...r, replaceRegex: e.target.checked }))
                        }
                      />
                      Regex
                    </label>
                    <label style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
                      <input
                        type="checkbox"
                        checked={rule.replaceCaseSensitive}
                        onChange={(e) =>
                          setRule((r) => ({ ...r, replaceCaseSensitive: e.target.checked }))
                        }
                      />
                      Case sensitive
                    </label>
                  </div>
                </div>
              </div>

              <div
                className="form-grid"
                style={{
                  gridTemplateColumns: "repeat(auto-fit, minmax(170px, 1fr))",
                  gap: 12,
                  marginTop: 12,
                }}
              >
                <div className="field">
                  <label className="field-label">Date Naming</label>
                  <select
                    className="select"
                    value={rule.dateMode}
                    onChange={(e) =>
                      setRule((r) => ({
                        ...r,
                        dateMode: e.target.value as RenameRule["dateMode"],
                      }))
                    }
                  >
                    <option value="none">No Date</option>
                    <option value="prefix">Prepend Date</option>
                    <option value="suffix">Append Date</option>
                    <option value="replace">Replace Name with Date</option>
                  </select>
                </div>
                <div className="field">
                  <label className="field-label">Date Source</label>
                  <select
                    className="select"
                    disabled={rule.dateMode === "none"}
                    value={rule.dateSource}
                    onChange={(e) =>
                      setRule((r) => ({
                        ...r,
                        dateSource: e.target.value as RenameRule["dateSource"],
                      }))
                    }
                  >
                    <option value="modified">File Modified Date</option>
                    <option value="exif_or_modified">EXIF Date (or Modified)</option>
                  </select>
                </div>
                <div className="field">
                  <label className="field-label">Date Format</label>
                  <select
                    className="select"
                    disabled={rule.dateMode === "none"}
                    value={rule.dateFormat}
                    onChange={(e) =>
                      setRule((r) => ({
                        ...r,
                        dateFormat: e.target.value as RenameRule["dateFormat"],
                      }))
                    }
                  >
                    <option value="%Y-%m-%d">YYYY-MM-DD</option>
                    <option value="%Y%m%d">YYYYMMDD</option>
                    <option value="%Y-%m-%d_%H-%M-%S">YYYY-MM-DD_HH-MM-SS</option>
                  </select>
                </div>
              </div>

              <div
                style={{
                  marginTop: 12,
                  paddingTop: 12,
                  borderTop: "1px solid var(--border-subtle)",
                  display: "flex",
                  flexWrap: "wrap",
                  gap: 12,
                  alignItems: "flex-end",
                }}
              >
                <label style={{ display: "inline-flex", alignItems: "center", gap: 6, minHeight: 30 }}>
                  <input
                    type="checkbox"
                    checked={rule.numberingEnabled}
                    onChange={(e) =>
                      setRule((r) => ({ ...r, numberingEnabled: e.target.checked }))
                    }
                  />
                  Sequential Numbering
                </label>

                <div className="field" style={{ width: 110 }}>
                  <label className="field-label">Position</label>
                  <select
                    className="select"
                    disabled={!rule.numberingEnabled}
                    value={rule.numberingPosition}
                    onChange={(e) =>
                      setRule((r) => ({
                        ...r,
                        numberingPosition: e.target.value as "prefix" | "suffix",
                      }))
                    }
                  >
                    <option value="suffix">Suffix</option>
                    <option value="prefix">Prefix</option>
                  </select>
                </div>
                <div className="field" style={{ width: 85 }}>
                  <label className="field-label">Start</label>
                  <input
                    type="number"
                    min={0}
                    className="input"
                    disabled={!rule.numberingEnabled}
                    value={rule.numberingStart}
                    onChange={(e) =>
                      setRule((r) => ({
                        ...r,
                        numberingStart: Math.max(0, Number(e.target.value) || 0),
                      }))
                    }
                  />
                </div>
                <div className="field" style={{ width: 75 }}>
                  <label className="field-label">Step</label>
                  <input
                    type="number"
                    min={1}
                    className="input"
                    disabled={!rule.numberingEnabled}
                    value={rule.numberingStep}
                    onChange={(e) =>
                      setRule((r) => ({
                        ...r,
                        numberingStep: Math.max(1, Number(e.target.value) || 1),
                      }))
                    }
                  />
                </div>
                <div className="field" style={{ width: 85 }}>
                  <label className="field-label">Digits</label>
                  <input
                    type="number"
                    min={1}
                    max={8}
                    className="input"
                    disabled={!rule.numberingEnabled}
                    value={rule.numberingPadding}
                    onChange={(e) =>
                      setRule((r) => ({
                        ...r,
                        numberingPadding: Math.min(8, Math.max(1, Number(e.target.value) || 1)),
                      }))
                    }
                  />
                </div>
                <div className="field" style={{ width: 90 }}>
                  <label className="field-label">Separator</label>
                  <input
                    className="input"
                    disabled={!rule.numberingEnabled}
                    value={rule.numberingSeparator}
                    onChange={(e) =>
                      setRule((r) => ({ ...r, numberingSeparator: e.target.value }))
                    }
                  />
                </div>
              </div>
            </div>

            {previewError && <div className="alert alert-error">{previewError}</div>}

            {preview && (
              <div className="card">
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    marginBottom: 10,
                    flexWrap: "wrap",
                    gap: 8,
                  }}
                >
                  <h2 className="card-title" style={{ margin: 0 }}>
                    Live Preview
                  </h2>
                  <div style={{ display: "flex", gap: 6 }}>
                    <span className="pill pill-success">{preview.readyCount} ready</span>
                    <span className="pill pill-muted">{preview.unchangedCount} unchanged</span>
                    {preview.collisionCount > 0 && (
                      <span className="pill pill-danger">
                        {preview.collisionCount} collision(s)
                      </span>
                    )}
                    {preview.invalidCount > 0 && (
                      <span className="pill pill-danger">{preview.invalidCount} invalid</span>
                    )}
                  </div>
                </div>

                <div className="media-table-wrap" style={{ maxHeight: 360, overflowY: "auto" }}>
                  <table className="media-table">
                    <thead>
                      <tr>
                        <th>Original Name</th>
                        <th style={{ width: 24 }} />
                        <th>New Name</th>
                        <th style={{ width: 120 }}>Status</th>
                        <th>Note</th>
                      </tr>
                    </thead>
                    <tbody>
                      {preview.items.map((item) => (
                        <tr key={item.oldPath}>
                          <td className="mono">{item.oldName}</td>
                          <td style={{ color: "var(--text-muted)" }}>
                            <ArrowRight size={13} />
                          </td>
                          <td className="mono" style={{ fontWeight: 500 }}>
                            {item.newName || "—"}
                          </td>
                          <td>
                            {item.status === "ready" && (
                              <span className="pill pill-success">
                                <CheckCircle2 size={12} /> Ready
                              </span>
                            )}
                            {item.status === "unchanged" && (
                              <span className="pill pill-muted">Unchanged</span>
                            )}
                            {(item.status === "collision" || item.status === "invalid") && (
                              <span className="pill pill-danger">
                                <AlertTriangle size={12} />{" "}
                                {item.status === "collision" ? "Collision" : "Invalid"}
                              </span>
                            )}
                          </td>
                          <td style={{ color: "var(--text-secondary)", fontSize: 12 }}>
                            {item.message ?? "—"}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            )}
          </>
        )}
      </div>

      <ConfirmDialog
        open={confirmExecute}
        title="Apply Bulk Rename?"
        message={`Rename ${preview?.readyCount ?? 0} file(s) on disk? You can revert this batch anytime from Undo History.`}
        confirmLabel="Rename Files"
        busy={executing}
        onConfirm={() => void handleExecuteConfirmed()}
        onCancel={() => setConfirmExecute(false)}
      />

      <ConfirmDialog
        open={Boolean(undoTarget)}
        title="Undo Rename Batch?"
        message={`Restore ${undoTarget?.itemCount ?? 0} file(s) back to their previous filenames?`}
        confirmLabel="Restore Filenames"
        busy={executing}
        onConfirm={() => void handleUndoConfirmed()}
        onCancel={() => setUndoTarget(null)}
      />
    </div>
  );
}
