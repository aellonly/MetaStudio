import { useEffect, useRef, useState } from "react";
import { Film, Image as ImageIcon, Music } from "lucide-react";
import { api } from "../api/tauri";
import type { MediaKind } from "../types";

const thumbMemoryCache = new Map<string, string>();

export function invalidateThumbnailCacheEntry(mediaPath: string) {
  for (const key of thumbMemoryCache.keys()) {
    if (key.startsWith(`${mediaPath}|`)) {
      thumbMemoryCache.delete(key);
    }
  }
}

interface LazyThumbnailProps {
  path: string;
  modifiedAt: number;
  mediaKind: MediaKind;
  alt: string;
  className?: string;
}

export function LazyThumbnail({
  path,
  modifiedAt,
  mediaKind,
  alt,
  className,
}: LazyThumbnailProps) {
  const cacheKey = `${path}|${modifiedAt}`;
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [src, setSrc] = useState<string | null>(() => thumbMemoryCache.get(cacheKey) ?? null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
    const cached = thumbMemoryCache.get(cacheKey);
    if (cached) {
      setSrc(cached);
      return;
    }
    setSrc(null);
    if (mediaKind === "audio") return;

    const el = containerRef.current;
    if (!el) return;

    let cancelled = false;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        observer.disconnect();
        api
          .getLibraryThumbnail(path)
          .then((thumbPath) => {
            if (cancelled) return;
            const url = api.assetUrl(thumbPath);
            thumbMemoryCache.set(cacheKey, url);
            setSrc(url);
          })
          .catch(() => {
            if (!cancelled) setFailed(true);
          });
      },
      { rootMargin: "160px" }
    );

    observer.observe(el);
    return () => {
      cancelled = true;
      observer.disconnect();
    };
  }, [cacheKey, mediaKind, path]);

  if (mediaKind === "audio") {
    return (
      <div ref={containerRef} className={className ?? "thumb-placeholder"}>
        <Music size={24} className="thumb-icon audio" />
      </div>
    );
  }

  return (
    <div ref={containerRef} className={className ?? "thumb-placeholder"}>
      {src && !failed ? (
        <img
          src={src}
          alt={alt}
          loading="lazy"
          decoding="async"
          onError={() => setFailed(true)}
        />
      ) : mediaKind === "video" ? (
        <Film size={24} className="thumb-icon video" />
      ) : (
        <ImageIcon size={24} className="thumb-icon image" />
      )}
    </div>
  );
}
