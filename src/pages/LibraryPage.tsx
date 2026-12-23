import { useCallback, useEffect, useMemo, useState, type MouseEvent } from "react";
import {
  FolderPlus,
  RefreshCw,
  Trash2,
  LayoutGrid,
  List as ListIcon,
  Search,
  ArrowUpDown,
  CheckSquare,
  Square,
  FolderOpen,
} from "lucide-react";
import { api } from "../api/tauri";
import type {
  ImportedFolder,
  MediaItem,
  MediaKind,
  NavRoute,
  ScanProgressEvent,
  SortDir,
  SortField,
} from "../types";
import { formatBytes, formatTimestamp } from "../utils/format";
import { LazyThumbnail } from "../components/LazyThumbnail";
import { MediaPreview } from "../components/MediaPreview";
import { ConfirmDialog } from "../components/ConfirmDialog";

interface LibraryPageProps {
  selectedItems: MediaItem[];
  onSelectionChange: (items: MediaItem[]) => void;
  onLibraryChanged: () => void;
  onNavigate: (route: NavRoute) => void;
}

export function LibraryPage({
  selectedItems,
  onSelectionChange,
  onLibraryChanged,
  onNavigate,
}: LibraryPageProps) {
  const [items, setItems] = useState<MediaItem[]>([]);
  const [folders, setFolders] = useState<ImportedFolder[]>([]);
  const [search, setSearch] = useState("");
  const [kindFilter, setKindFilter] = useState<MediaKind | "all">("all");
  const [folderFilter, setFolderFilter] = useState<string>("");
  const [sortBy, setSortBy] = useState<SortField>("name");
  const [sortDir, setSortDir] = useState<SortDir>("asc");
  const [viewMode, setViewMode] = useState<"grid" | "list">("grid");

  const [scanning, setScanning] = useState(false);
  const [scanProgress, setScanProgress] = useState<ScanProgressEvent | null>(null);
  const [loading, setLoading] = useState(false);
  const [statusMsg, setStatusMsg] = useState<{ kind: "info" | "error"; text: string } | null>(
    null
  );
  const [lastAnchorPath, setLastAnchorPath] = useState<string | null>(null);
  const [folderToRemove, setFolderToRemove] = useState<string | null>(null);

  const selectedPathSet = useMemo(
    () => new Set(selectedItems.map((i) => i.path)),
    [selectedItems]
  );

  const loadFolders = useCallback(async () => {
    try {
      const f = await api.listImportedFolders();
      setFolders(f);
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    }
  }, []);

  const loadMedia = useCallback(async () => {
    setLoading(true);
    try {
      const result = await api.queryMediaFiles({
        search,
        mediaKind: kindFilter === "all" ? null : kindFilter,
        folderPath: folderFilter || null,
        sortBy,
        sortDir,
      });
      setItems(result);
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setLoading(false);
    }
  }, [search, kindFilter, folderFilter, sortBy, sortDir]);

  useEffect(() => {
    void loadFolders();
  }, [loadFolders]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void loadMedia();
    }, 120);
    return () => window.clearTimeout(timer);
  }, [loadMedia]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    api.onScanProgress((evt) => {
      setScanProgress(evt);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const runScan = async (path: string) => {
    setScanning(true);
    setScanProgress(null);
    setStatusMsg(null);
    try {
      const res = await api.scanFolder(path);
      await Promise.all([loadFolders(), loadMedia()]);
      onLibraryChanged();
      setStatusMsg({
        kind: "info",
        text: `Indexed ${res.indexedMedia} media file(s) from ${res.folderPath}${
          res.removedStale > 0 ? ` (${res.removedStale} missing removed from index)` : ""
        }.`,
      });
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    } finally {
      setScanning(false);
      setScanProgress(null);
    }
  };

  const handleImportFolder = async () => {
    const folder = await api.pickFolder("Import Media Folder");
    if (folder) {
      await runScan(folder);
    }
  };

  const handleRescan = async () => {
    if (folderFilter) {
      await runScan(folderFilter);
      return;
    }
    for (const f of folders) {
      await runScan(f.path);
    }
  };

  const handleRemoveFolderConfirmed = async () => {
    if (!folderToRemove) return;
    const target = folderToRemove;
    setFolderToRemove(null);
    try {
      await api.removeImportedFolder(target);
      if (folderFilter === target) {
        setFolderFilter("");
      }
      onSelectionChange(selectedItems.filter((item) => item.folderPath !== target));
      await Promise.all([loadFolders(), loadMedia()]);
      onLibraryChanged();
      setStatusMsg({
        kind: "info",
        text: `Removed '${target}' from index (original files untouched).`,
      });
    } catch (err) {
      setStatusMsg({ kind: "error", text: String(err) });
    }
  };

  const handleItemClick = (item: MediaItem, e: MouseEvent) => {
    const isCtrl = e.ctrlKey || e.metaKey;
    const isShift = e.shiftKey;

    if (isShift && lastAnchorPath) {
      const anchorIdx = items.findIndex((x) => x.path === lastAnchorPath);
      const targetIdx = items.findIndex((x) => x.path === item.path);
      if (anchorIdx !== -1 && targetIdx !== -1) {
        const [start, end] = anchorIdx < targetIdx ? [anchorIdx, targetIdx] : [targetIdx, anchorIdx];
        const range = items.slice(start, end + 1);
        if (isCtrl) {
          const map = new Map(selectedItems.map((x) => [x.path, x]));
          for (const r of range) map.set(r.path, r);
          onSelectionChange(Array.from(map.values()));
        } else {
          onSelectionChange(range);
        }
        return;
      }
    }

    if (isCtrl) {
      if (selectedPathSet.has(item.path)) {
        onSelectionChange(selectedItems.filter((x) => x.path !== item.path));
      } else {
        onSelectionChange([...selectedItems, item]);
      }
      setLastAnchorPath(item.path);
      return;
    }

    onSelectionChange([item]);
    setLastAnchorPath(item.path);
  };

  const toggleCheckbox = (item: MediaItem, e: MouseEvent) => {
    e.stopPropagation();
    if (selectedPathSet.has(item.path)) {
      onSelectionChange(selectedItems.filter((x) => x.path !== item.path));
    } else {
      onSelectionChange([...selectedItems, item]);
    }
    setLastAnchorPath(item.path);
  };

  const activePreviewItem =
    selectedItems.length > 0 ? selectedItems[selectedItems.length - 1] : null;

  return (
    <div className="page">
      <header className="page-header">
        <div className="page-title-wrap">
          <h1 className="page-title">Media Library</h1>
          <p className="page-subtitle">
            {items.length} file(s) shown · {selectedItems.length} selected · Original files remain in place
          </p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button
            type="button"
            className="btn"
            onClick={() => void handleRescan()}
            disabled={scanning || folders.length === 0}
            title="Rescan imported folder(s)"
          >
            <RefreshCw size={14} /> Rescan
          </button>
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void handleImportFolder()}
            disabled={scanning}
          >
            <FolderPlus size={14} /> {scanning ? "Scanning..." : "Import Folder"}
          </button>
        </div>
      </header>

      <div className="toolbar">
        <div className="search-wrap">
          <Search size={14} className="search-icon" />
          <input
            className="input search-input"
            placeholder="Search name or path..."
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>

        <div className="segmented">
          {(["all", "image", "video", "audio"] as const).map((k) => (
            <button
              key={k}
              type="button"
              className={`seg-btn ${kindFilter === k ? "active" : ""}`}
              onClick={() => setKindFilter(k)}
            >
              {k === "all" ? "All" : k === "image" ? "Images" : k === "video" ? "Videos" : "Audio"}
            </button>
          ))}
        </div>

        <select
          className="select"
          value={folderFilter}
          onChange={(e) => setFolderFilter(e.target.value)}
          style={{ maxWidth: 210 }}
        >
          <option value="">All Folders ({folders.length})</option>
          {folders.map((f) => (
            <option key={f.id} value={f.path}>
              {f.path}
            </option>
          ))}
        </select>

        {folderFilter && (
          <button
            type="button"
            className="btn btn-danger"
            onClick={() => setFolderToRemove(folderFilter)}
            title="Remove folder from SQLite index (does not delete files)"
          >
            <Trash2 size={14} /> Unlink
          </button>
        )}

        <select
          className="select"
          value={sortBy}
          onChange={(e) => setSortBy(e.target.value as SortField)}
          aria-label="Sort by"
        >
          <option value="name">Sort: Name</option>
          <option value="size">Sort: Size</option>
          <option value="type">Sort: Type</option>
          <option value="modified">Sort: Modified</option>
        </select>

        <button
          type="button"
          className="btn"
          onClick={() => setSortDir((d) => (d === "asc" ? "desc" : "asc"))}
          title={`Direction: ${sortDir.toUpperCase()}`}
        >
          <ArrowUpDown size={14} /> {sortDir.toUpperCase()}
        </button>

        <div style={{ marginLeft: "auto", display: "flex", gap: 6 }}>
          <button
            type="button"
            className="btn"
            onClick={() =>
              selectedItems.length === items.length && items.length > 0
                ? onSelectionChange([])
                : onSelectionChange(items)
            }
            disabled={items.length === 0}
          >
            {selectedItems.length === items.length && items.length > 0 ? "Clear" : "Select All"}
          </button>
          <button
            type="button"
            className={`btn ${viewMode === "grid" ? "btn-primary" : ""}`}
            onClick={() => setViewMode("grid")}
            aria-label="Grid view"
          >
            <LayoutGrid size={14} />
          </button>
          <button
            type="button"
            className={`btn ${viewMode === "list" ? "btn-primary" : ""}`}
            onClick={() => setViewMode("list")}
            aria-label="List view"
          >
            <ListIcon size={14} />
          </button>
        </div>
      </div>

      {scanProgress && !scanProgress.finished && (
        <div className="alert alert-info" style={{ margin: "8px 20px 0", flexShrink: 0 }}>
          Scanning {scanProgress.folderPath} — visited {scanProgress.visitedEntries} entries, found{" "}
          {scanProgress.foundMedia} media file(s)...
        </div>
      )}

      {statusMsg && (
        <div
          className={`alert ${statusMsg.kind === "error" ? "alert-error" : "alert-info"}`}
          style={{ margin: "8px 20px 0", flexShrink: 0 }}
        >
          {statusMsg.text}
        </div>
      )}

      <div className="library-split">
        <div className="library-content">
          {folders.length === 0 && items.length === 0 && !loading ? (
            <div className="empty-state">
              <FolderOpen size={34} style={{ color: "var(--text-muted)" }} />
              <h3>No media folders imported yet</h3>
              <p>
                Import a local folder to index images, videos, and audio recursively into SQLite.
                Your original files are never moved or modified during import.
              </p>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void handleImportFolder()}
              >
                <FolderPlus size={14} /> Import Media Folder
              </button>
            </div>
          ) : items.length === 0 && !loading ? (
            <div className="empty-state">
              <h3>No matching files</h3>
              <p>Try clearing your search query or switching the media filter.</p>
            </div>
          ) : viewMode === "grid" ? (
            <div className="media-grid">
              {items.map((item) => {
                const selected = selectedPathSet.has(item.path);
                return (
                  <div
                    key={item.path}
                    className={`media-card ${selected ? "selected" : ""}`}
                    onClick={(e) => handleItemClick(item, e)}
                  >
                    <button
                      type="button"
                      className="card-check"
                      onClick={(e) => toggleCheckbox(item, e)}
                      aria-label={`Select ${item.filename}`}
                    >
                      {selected ? <CheckSquare size={15} /> : <Square size={15} />}
                    </button>
                    <span className="card-ext">{item.extension.toUpperCase()}</span>
                    <LazyThumbnail
                      path={item.path}
                      modifiedAt={item.modifiedAt}
                      mediaKind={item.mediaKind}
                      alt={item.filename}
                      className="card-thumb"
                    />
                    <div className="card-meta">
                      <div className="card-name" title={item.filename}>
                        {item.filename}
                      </div>
                      <div className="card-sub">
                        <span>{formatBytes(item.sizeBytes)}</span>
                        <span>{item.mediaKind}</span>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="media-table-wrap">
              <table className="media-table">
                <thead>
                  <tr>
                    <th style={{ width: 34 }} />
                    <th>Name</th>
                    <th style={{ width: 90 }}>Type</th>
                    <th style={{ width: 95 }}>Size</th>
                    <th style={{ width: 165 }}>Modified</th>
                  </tr>
                </thead>
                <tbody>
                  {items.map((item) => {
                    const selected = selectedPathSet.has(item.path);
                    return (
                      <tr
                        key={item.path}
                        className={selected ? "selected" : ""}
                        onClick={(e) => handleItemClick(item, e)}
                      >
                        <td>
                          <button
                            type="button"
                            className="row-check"
                            onClick={(e) => toggleCheckbox(item, e)}
                            aria-label={`Select ${item.filename}`}
                          >
                            {selected ? <CheckSquare size={15} /> : <Square size={15} />}
                          </button>
                        </td>
                        <td className="cell-name" title={item.path}>
                          {item.filename}
                        </td>
                        <td>
                          <span className="pill pill-muted">{item.extension.toUpperCase()}</span>
                        </td>
                        <td>{formatBytes(item.sizeBytes)}</td>
                        <td style={{ color: "var(--text-secondary)" }}>
                          {formatTimestamp(item.modifiedAt)}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </div>

        <MediaPreview
          item={activePreviewItem}
          selectedCount={selectedItems.length}
          onNavigateWithSelection={onNavigate}
        />
      </div>

      <ConfirmDialog
        open={Boolean(folderToRemove)}
        title="Remove Folder from Library Index?"
        message={`This unlinks '${folderToRemove ?? ""}' from MetaStudio's index. No files on disk will be moved or deleted.`}
        confirmLabel="Remove from Index"
        danger
        onConfirm={() => void handleRemoveFolderConfirmed()}
        onCancel={() => setFolderToRemove(null)}
      />
    </div>
  );
}
