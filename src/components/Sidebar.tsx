import {
  LayoutDashboard,
  FolderOpen,
  FileSearch,
  TextCursorInput,
  ArrowRightLeft,
  Image,
  Settings,
} from "lucide-react";
import type { NavRoute } from "../types";

interface SidebarProps {
  activeRoute: NavRoute;
  onNavigate: (route: NavRoute) => void;
  selectedCount: number;
  totalFiles: number;
}

const NAV_ITEMS: { id: NavRoute; label: string; icon: typeof LayoutDashboard }[] = [
  { id: "dashboard", label: "Dashboard", icon: LayoutDashboard },
  { id: "library", label: "Media Library", icon: FolderOpen },
  { id: "metadata", label: "Metadata Editor", icon: FileSearch },
  { id: "rename", label: "Bulk Rename", icon: TextCursorInput },
  { id: "converter", label: "Media Converter", icon: ArrowRightLeft },
  { id: "thumbnails", label: "Thumbnail Generator", icon: Image },
  { id: "settings", label: "Settings", icon: Settings },
];

export function Sidebar({
  activeRoute,
  onNavigate,
  selectedCount,
  totalFiles,
}: SidebarProps) {
  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark">MS</div>
        <div className="brand-text">
          <span className="brand-title">MetaStudio</span>
          <span className="brand-sub">Local Media Workbench</span>
        </div>
      </div>

      <nav className="nav-list" aria-label="Primary Navigation">
        {NAV_ITEMS.map((item) => {
          const Icon = item.icon;
          const isActive = activeRoute === item.id;
          const showSelectionBadge =
            selectedCount > 0 &&
            (item.id === "metadata" ||
              item.id === "rename" ||
              item.id === "converter" ||
              item.id === "thumbnails");

          return (
            <button
              key={item.id}
              type="button"
              className={`nav-item ${isActive ? "active" : ""}`}
              onClick={() => onNavigate(item.id)}
            >
              <Icon size={16} strokeWidth={1.8} />
              <span>{item.label}</span>
              {item.id === "library" && totalFiles > 0 && (
                <span className="nav-badge">{totalFiles}</span>
              )}
              {showSelectionBadge && (
                <span className="nav-badge">{selectedCount}</span>
              )}
            </button>
          );
        })}
      </nav>

      <div className="sidebar-footer">
        <div>Indexed: {totalFiles} files</div>
        <div>Selected: {selectedCount} files</div>
      </div>
    </aside>
  );
}
