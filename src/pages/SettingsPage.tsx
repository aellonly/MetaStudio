import { useEffect, useState } from "react";
import { FolderSearch, RefreshCw, Save, Trash2, CheckCircle2, AlertTriangle } from "lucide-react";
import { api } from "../api/tauri";
import type { AppEnvironmentInfo, AppSettings, ToolsStatus } from "../types";
import { formatBytes } from "../utils/format";
import { ConfirmDialog } from "../components/ConfirmDialog";

interface SettingsPageProps {
  onToolsUpdated: () => void;
}

export function SettingsPage({ onToolsUpdated }: SettingsPageProps) {
  const [settings, setSettings] = useState<AppSettings>({
    ffmpegPath: "",
    ffprobePath: "",
    exiftoolPath: "",
    maxConcurrency: 3,
    thumbnailSize: 320,
    defaultOutputDir: "",
  });
  const [envInfo, setEnvInfo] = useState<AppEnvironmentInfo | null>(null);
  const [tools, setTools] = useState<ToolsStatus | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [statusMsg, setStatusMsg] = useState<{ kind: "success" | "error"; text: string } | null>(
    null
  );
  const [confirmClearCache, setConfirmClearCache] = useState(false);

  const loadAll = async () => {
    setLoading(true);
    try {
      const [s, env, t] = await Promise.all([
        api.getSettings(),
        api.getAppEnvironment(),
        api.checkTools(),
      ]);
      setSettings(s);
      setEnvInfo(env);
      setTools(t);
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadAll();
  }, []);

  const handleSave = async () => {
    setSaving(true);
    setStatusMsg(null);
    try {
      const saved = await api.saveSettings(settings);
      setSettings(saved);
      const t = await api.checkTools();
      setTools(t);
      onToolsUpdated();
      setStatusMsg({ kind: "success", text: "Settings saved and tool availability verified." });
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setSaving(false);
    }
  };

  const handleBrowseExe = async (field: "ffmpegPath" | "ffprobePath" | "exiftoolPath") => {
    const selected = await api.pickExecutable("Select executable");
    if (selected) {
      setSettings((prev) => ({ ...prev, [field]: selected }));
    }
  };

  const handleBrowseOutputDir = async () => {
    const selected = await api.pickFolder("Select Default Output Folder");
    if (selected) {
      setSettings((prev) => ({ ...prev, defaultOutputDir: selected }));
    }
  };

  const handleClearCache = async () => {
    setConfirmClearCache(false);
    try {
      const count = await api.clearThumbnailCache();
      const env = await api.getAppEnvironment();
      setEnvInfo(env);
      setStatusMsg({
        kind: "success",
        text: `Cleared ${count} cached thumbnail file(s).`,
      });
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    }
  };

  const renderToolBadge = (name: "ffmpeg" | "ffprobe" | "exiftool") => {
    const info = tools?.[name];
    if (!info) return null;
    return info.available ? (
      <span className="pill pill-success">
        <CheckCircle2 size={12} /> {info.version ?? "Detected"}
      </span>
    ) : (
      <span className="pill pill-danger">
        <AlertTriangle size={12} /> Not found
      </span>
    );
  };

  return (
    <div className="page">
      <header className="page-header">
        <div className="page-title-wrap">
          <h1 className="page-title">Settings</h1>
          <p className="page-subtitle">
            External tool paths, processing concurrency, and local cache storage
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn" onClick={() => void loadAll()} disabled={loading}>
            <RefreshCw size={14} /> Re-check Tools
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void handleSave()}
            disabled={saving || loading}
          >
            <Save size={14} /> {saving ? "Saving..." : "Save Settings"}
          </button>
        </div>
      </header>

      <div className="page-scroll" style={{ display: "flex", flexDirection: "column", gap: 16 }}>
        {statusMsg && (
          <div className={`alert ${statusMsg.kind === "success" ? "alert-success" : "alert-error"}`}>
            {statusMsg.text}
          </div>
        )}

        <div className="card">
          <h2 className="card-title">External Binaries</h2>
          <div className="form-grid">
            <div className="field">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <label className="field-label">FFmpeg Executable (leave blank for auto-detect)</label>
                {renderToolBadge("ffmpeg")}
              </div>
              <div className="field-row">
                <input
                  className="input mono"
                  value={settings.ffmpegPath}
                  placeholder={tools?.ffmpeg.resolvedPath ?? "Auto-detect from PATH"}
                  onChange={(e) => setSettings({ ...settings, ffmpegPath: e.target.value })}
                />
                <button
                  type="button"
                  className="btn"
                  onClick={() => void handleBrowseExe("ffmpegPath")}
                >
                  <FolderSearch size={14} /> Browse
                </button>
              </div>
            </div>

            <div className="field">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <label className="field-label">FFprobe Executable (leave blank for auto-detect)</label>
                {renderToolBadge("ffprobe")}
              </div>
              <div className="field-row">
                <input
                  className="input mono"
                  value={settings.ffprobePath}
                  placeholder={tools?.ffprobe.resolvedPath ?? "Auto-detect from PATH"}
                  onChange={(e) => setSettings({ ...settings, ffprobePath: e.target.value })}
                />
                <button
                  type="button"
                  className="btn"
                  onClick={() => void handleBrowseExe("ffprobePath")}
                >
                  <FolderSearch size={14} /> Browse
                </button>
              </div>
            </div>

            <div className="field">
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                <label className="field-label">ExifTool Executable (leave blank for auto-detect)</label>
                {renderToolBadge("exiftool")}
              </div>
              <div className="field-row">
                <input
                  className="input mono"
                  value={settings.exiftoolPath}
                  placeholder={tools?.exiftool.resolvedPath ?? "Auto-detect from PATH"}
                  onChange={(e) => setSettings({ ...settings, exiftoolPath: e.target.value })}
                />
                <button
                  type="button"
                  className="btn"
                  onClick={() => void handleBrowseExe("exiftoolPath")}
                >
                  <FolderSearch size={14} /> Browse
                </button>
              </div>
            </div>
          </div>
        </div>

        <div className="card">
          <h2 className="card-title">Processing & Defaults</h2>
          <div className="form-grid" style={{ gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))" }}>
            <div className="field">
              <label className="field-label">Max Concurrent Workers (1 - 8)</label>
              <input
                type="number"
                min={1}
                max={8}
                className="input"
                value={settings.maxConcurrency}
                onChange={(e) =>
                  setSettings({
                    ...settings,
                    maxConcurrency: Math.min(8, Math.max(1, Number(e.target.value) || 1)),
                  })
                }
              />
            </div>

            <div className="field">
              <label className="field-label">Library Thumbnail Cache Size (px)</label>
              <select
                className="select"
                value={settings.thumbnailSize}
                onChange={(e) =>
                  setSettings({ ...settings, thumbnailSize: Number(e.target.value) || 320 })
                }
              >
                <option value={200}>200 px (Compact)</option>
                <option value={320}>320 px (Balanced)</option>
                <option value={480}>480 px (Crisp)</option>
              </select>
            </div>
          </div>

          <div className="field" style={{ marginTop: 14 }}>
            <label className="field-label">Default Export / Output Folder (optional)</label>
            <div className="field-row">
              <input
                className="input mono"
                value={settings.defaultOutputDir}
                placeholder="Prompt or use subfolder near source"
                onChange={(e) => setSettings({ ...settings, defaultOutputDir: e.target.value })}
              />
              <button type="button" className="btn" onClick={() => void handleBrowseOutputDir()}>
                <FolderSearch size={14} /> Browse
              </button>
            </div>
          </div>
        </div>

        <div className="card">
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 10 }}>
            <h2 className="card-title" style={{ margin: 0 }}>
              Windows AppData & Cache
            </h2>
            <button
              type="button"
              className="btn btn-danger"
              onClick={() => setConfirmClearCache(true)}
            >
              <Trash2 size={14} /> Clear Thumbnail Cache
            </button>
          </div>
          {envInfo ? (
            <div className="form-grid" style={{ gap: 8 }}>
              <div>
                <div className="field-label">Database Path</div>
                <div className="mono" style={{ color: "var(--text-secondary)" }}>
                  {envInfo.dbPath}
                </div>
              </div>
              <div>
                <div className="field-label">Thumbnail Cache Directory</div>
                <div className="mono" style={{ color: "var(--text-secondary)" }}>
                  {envInfo.thumbnailCacheDir} ({envInfo.cacheFileCount} files,{" "}
                  {formatBytes(envInfo.cacheSizeBytes)})
                </div>
              </div>
            </div>
          ) : (
            <div style={{ color: "var(--text-muted)" }}>Loading environment info...</div>
          )}
        </div>
      </div>

      <ConfirmDialog
        open={confirmClearCache}
        title="Clear Thumbnail Cache?"
        message="This removes cached preview thumbnails from AppData. Original media files are never touched."
        confirmLabel="Clear Cache"
        danger
        onConfirm={() => void handleClearCache()}
        onCancel={() => setConfirmClearCache(false)}
      />
    </div>
  );
}
