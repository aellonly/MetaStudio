import { useCallback, useEffect, useState } from "react";
import { Sidebar } from "./components/Sidebar";
import { DashboardPage } from "./pages/DashboardPage";
import { LibraryPage } from "./pages/LibraryPage";
import { MetadataPage } from "./pages/MetadataPage";
import { BulkRenamePage } from "./pages/BulkRenamePage";
import { ConverterPage } from "./pages/ConverterPage";
import { ThumbnailPage } from "./pages/ThumbnailPage";
import { SettingsPage } from "./pages/SettingsPage";
import { api } from "./api/tauri";
import type { DashboardStats, MediaItem, NavRoute } from "./types";

export function App() {
  const [route, setRoute] = useState<NavRoute>("dashboard");
  const [stats, setStats] = useState<DashboardStats | null>(null);
  const [loadingStats, setLoadingStats] = useState(false);
  const [statsError, setStatsError] = useState<string | null>(null);
  const [selectedItems, setSelectedItems] = useState<MediaItem[]>([]);

  const refreshDashboard = useCallback(async () => {
    setLoadingStats(true);
    setStatsError(null);
    try {
      const result = await api.getDashboardStats();
      setStats(result);
    } catch (err) {
      setStatsError(String(err));
    } finally {
      setLoadingStats(false);
    }
  }, []);

  useEffect(() => {
    void refreshDashboard();
  }, [refreshDashboard]);

  const handlePathsRenamed = useCallback(
    (renames: { oldPath: string; newPath: string }[]) => {
      if (renames.length > 0) {
        const map = new Map(renames.map((r) => [r.oldPath, r.newPath]));
        setSelectedItems((prev) =>
          prev.map((item) => {
            const updated = map.get(item.path);
            if (!updated) return item;
            const filename = updated.split(/[\\/]/).pop() ?? item.filename;
            const dotIdx = filename.lastIndexOf(".");
            const stem = dotIdx > 0 ? filename.slice(0, dotIdx) : filename;
            const extension = dotIdx > 0 ? filename.slice(dotIdx + 1).toLowerCase() : "";
            return { ...item, path: updated, filename, stem, extension };
          })
        );
      } else {
        setSelectedItems([]);
      }
      void refreshDashboard();
    },
    [refreshDashboard]
  );

  return (
    <div className="app-shell">
      <Sidebar
        activeRoute={route}
        onNavigate={setRoute}
        selectedCount={selectedItems.length}
        totalFiles={stats?.totalFiles ?? 0}
      />
      <main className="main-area">
        {route === "dashboard" && (
          <DashboardPage
            stats={stats}
            loading={loadingStats}
            error={statsError}
            onRefresh={() => void refreshDashboard()}
            onNavigate={setRoute}
          />
        )}
        {route === "library" && (
          <LibraryPage
            selectedItems={selectedItems}
            onSelectionChange={setSelectedItems}
            onLibraryChanged={() => void refreshDashboard()}
            onNavigate={setRoute}
          />
        )}
        {route === "metadata" && (
          <MetadataPage
            selectedItems={selectedItems}
            onMetadataUpdated={() => void refreshDashboard()}
          />
        )}
        {route === "rename" && (
          <BulkRenamePage
            selectedItems={selectedItems}
            onPathsChanged={handlePathsRenamed}
          />
        )}
        {route === "converter" && <ConverterPage selectedItems={selectedItems} />}
        {route === "thumbnails" && <ThumbnailPage selectedItems={selectedItems} />}
        {route === "settings" && (
          <SettingsPage onToolsUpdated={() => void refreshDashboard()} />
        )}
      </main>
    </div>
  );
}

export default App;
