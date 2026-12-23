import { RefreshCw, CheckCircle2, AlertTriangle, FolderOpen, ArrowRight } from "lucide-react";
import type { DashboardStats, NavRoute, ToolInfo } from "../types";
import { formatBytes } from "../utils/format";

interface DashboardPageProps {
  stats: DashboardStats | null;
  loading: boolean;
  error: string | null;
  onRefresh: () => void;
  onNavigate: (route: NavRoute) => void;
}

function ToolRow({ tool }: { tool: ToolInfo }) {
  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        justifyContent: "space-between",
        gap: 12,
        padding: "10px 0",
        borderBottom: "1px solid var(--border-subtle)",
      }}
    >
      <div style={{ minWidth: 0 }}>
        <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
          <strong style={{ fontSize: 13 }}>{tool.name}</strong>
          {tool.available ? (
            <span className="pill pill-success">
              <CheckCircle2 size={12} /> Ready
            </span>
          ) : (
            <span className="pill pill-danger">
              <AlertTriangle size={12} /> Missing
            </span>
          )}
        </div>
        <div
          className="mono"
          style={{
            color: "var(--text-secondary)",
            marginTop: 4,
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
        >
          {tool.resolvedPath ?? tool.error ?? "Not detected"}
        </div>
      </div>
      <div
        className="mono"
        style={{
          color: "var(--text-muted)",
          maxWidth: 320,
          overflow: "hidden",
          textOverflow: "ellipsis",
          whiteSpace: "nowrap",
        }}
      >
        {tool.version ?? "—"}
      </div>
    </div>
  );
}

export function DashboardPage({
  stats,
  loading,
  error,
  onRefresh,
  onNavigate,
}: DashboardPageProps) {
  return (
    <div className="page">
      <header className="page-header">
        <div className="page-title-wrap">
          <h1 className="page-title">Dashboard</h1>
          <p className="page-subtitle">Library overview and local media engine status</p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button type="button" className="btn" onClick={onRefresh} disabled={loading}>
            <RefreshCw size={14} />
            {loading ? "Refreshing..." : "Refresh"}
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => onNavigate("library")}
          >
            <FolderOpen size={14} />
            Open Media Library
          </button>
        </div>
      </header>

      <div className="page-scroll" style={{ display: "flex", flexDirection: "column", gap: 16 }}>
        {error && <div className="alert alert-error">{error}</div>}

        <div className="grid-stats">
          <div className="stat-card">
            <span className="stat-label">Total Media Files</span>
            <span className="stat-value">{stats?.totalFiles ?? 0}</span>
          </div>
          <div className="stat-card">
            <span className="stat-label">Images</span>
            <span className="stat-value">{stats?.imageCount ?? 0}</span>
          </div>
          <div className="stat-card">
            <span className="stat-label">Videos</span>
            <span className="stat-value">{stats?.videoCount ?? 0}</span>
          </div>
          <div className="stat-card">
            <span className="stat-label">Audio</span>
            <span className="stat-value">{stats?.audioCount ?? 0}</span>
          </div>
          <div className="stat-card">
            <span className="stat-label">Indexed Volume</span>
            <span className="stat-value">{formatBytes(stats?.totalSizeBytes ?? 0)}</span>
          </div>
          <div className="stat-card">
            <span className="stat-label">Imported Folders</span>
            <span className="stat-value">{stats?.folderCount ?? 0}</span>
          </div>
        </div>

        <div className="card">
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "space-between",
              marginBottom: 4,
            }}
          >
            <h2 className="card-title" style={{ margin: 0 }}>
              External Media Tools
            </h2>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => onNavigate("settings")}
            >
              Configure Paths <ArrowRight size={13} />
            </button>
          </div>
          {stats ? (
            <div>
              <ToolRow tool={stats.tools.ffmpeg} />
              <ToolRow tool={stats.tools.ffprobe} />
              <ToolRow tool={stats.tools.exiftool} />
            </div>
          ) : (
            <div style={{ color: "var(--text-muted)" }}>Checking local tools...</div>
          )}
        </div>

        <div className="card">
          <h2 className="card-title">Quick Workflows</h2>
          <div style={{ display: "flex", flexWrap: "wrap", gap: 8 }}>
            <button type="button" className="btn" onClick={() => onNavigate("library")}>
              Import & Scan Folder
            </button>
            <button type="button" className="btn" onClick={() => onNavigate("metadata")}>
              Inspect & Edit Metadata
            </button>
            <button type="button" className="btn" onClick={() => onNavigate("rename")}>
              Bulk Rename Files
            </button>
            <button type="button" className="btn" onClick={() => onNavigate("converter")}>
              Convert Media
            </button>
            <button type="button" className="btn" onClick={() => onNavigate("thumbnails")}>
              Generate Thumbnails
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
