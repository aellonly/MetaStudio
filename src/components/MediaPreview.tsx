import { useEffect, useState } from "react";
import {
  FileSearch,
  TextCursorInput,
  ArrowRightLeft,
  Image as ImageIcon,
  Music,
} from "lucide-react";
import { api } from "../api/tauri";
import type { MediaItem, NavRoute } from "../types";
import { formatBytes, formatTimestamp } from "../utils/format";

interface MediaPreviewProps {
  item: MediaItem | null;
  selectedCount: number;
  onNavigateWithSelection: (route: NavRoute) => void;
}

export function MediaPreview({
  item,
  selectedCount,
  onNavigateWithSelection,
}: MediaPreviewProps) {
  const [fallbackThumb, setFallbackThumb] = useState<string | null>(null);
  const [imgError, setImgError] = useState(false);

  useEffect(() => {
    setFallbackThumb(null);
    setImgError(false);
  }, [item?.path, item?.modifiedAt]);

  if (!item) {
    return (
      <aside className="inspector-pane">
        <div className="empty-state" style={{ padding: 20 }}>
          <ImageIcon size={28} style={{ color: "var(--text-muted)" }} />
          <h3>No file selected</h3>
          <p>Select any media file to preview it and inspect basic file details.</p>
        </div>
      </aside>
    );
  }

  const directSrc = api.assetUrl(item.path);

  const handleImageError = () => {
    if (!imgError) {
      setImgError(true);
      api
        .getLibraryThumbnail(item.path)
        .then((p) => setFallbackThumb(api.assetUrl(p)))
        .catch(() => {});
    }
  };

  return (
    <aside className="inspector-pane">
      <div className="preview-stage">
        {item.mediaKind === "image" && (
          <img
            key={item.path}
            src={imgError && fallbackThumb ? fallbackThumb : directSrc}
            alt={item.filename}
            onError={handleImageError}
          />
        )}
        {item.mediaKind === "video" && (
          <video key={item.path} src={directSrc} controls preload="metadata" />
        )}
        {item.mediaKind === "audio" && (
          <div className="audio-preview-box">
            <Music size={34} style={{ color: "#38bdf8" }} />
            <audio key={item.path} src={directSrc} controls preload="metadata" style={{ width: "100%" }} />
          </div>
        )}
      </div>

      <div className="inspector-body">
        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8 }}>
          <strong style={{ wordBreak: "break-word", fontSize: 13.5 }}>{item.filename}</strong>
          <span className="pill pill-muted">{item.extension.toUpperCase()}</span>
        </div>

        <div className="info-table">
          <div className="info-row">
            <span>Kind</span>
            <span style={{ textTransform: "capitalize" }}>{item.mediaKind}</span>
          </div>
          <div className="info-row">
            <span>Size</span>
            <span>{formatBytes(item.sizeBytes)}</span>
          </div>
          <div className="info-row">
            <span>Modified</span>
            <span>{formatTimestamp(item.modifiedAt)}</span>
          </div>
          <div className="info-row">
            <span>Created</span>
            <span>{formatTimestamp(item.createdAt)}</span>
          </div>
          <div className="info-row" style={{ flexDirection: "column", alignItems: "flex-start", gap: 3 }}>
            <span>Path</span>
            <span className="mono" style={{ wordBreak: "break-all", fontSize: 11.5, color: "var(--text-secondary)" }}>
              {item.path}
            </span>
          </div>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 6 }}>
          <div className="field-label">
            Open {selectedCount > 1 ? `${selectedCount} selected files` : "file"} in:
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
            <button
              type="button"
              className="btn"
              onClick={() => onNavigateWithSelection("metadata")}
            >
              <FileSearch size={13} /> Metadata
            </button>
            <button
              type="button"
              className="btn"
              onClick={() => onNavigateWithSelection("rename")}
            >
              <TextCursorInput size={13} /> Rename
            </button>
            <button
              type="button"
              className="btn"
              onClick={() => onNavigateWithSelection("converter")}
            >
              <ArrowRightLeft size={13} /> Convert
            </button>
            <button
              type="button"
              className="btn"
              onClick={() => onNavigateWithSelection("thumbnails")}
            >
              <ImageIcon size={13} /> Thumbnails
            </button>
          </div>
        </div>
      </div>
    </aside>
  );
}
