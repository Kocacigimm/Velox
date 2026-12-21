import { useEffect, useMemo, useRef, useState, type DragEvent } from "react";
import { DownloadCloud, Maximize2, Plus, Zap } from "lucide-react";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AddDownloadModal } from "./components/AddDownloadModal";
import { BatchAddModal } from "./components/BatchAddModal";
import { ConfirmRemoveModal } from "./components/ConfirmRemoveModal";
import { DetailsPanel } from "./components/DetailsPanel";
import { DownloadRow } from "./components/DownloadRow";
import { LanguagePicker } from "./components/LanguagePicker";
import { MediaDownloadModal } from "./components/MediaDownloadModal";
import { SettingsModal } from "./components/SettingsModal";
import { Sidebar } from "./components/Sidebar";
import { StatsModal } from "./components/StatsModal";
import { Toolbar } from "./components/Toolbar";
import { TorrentModal } from "./components/TorrentModal";
import { api, isTauriRuntime } from "./services/api";
import type {
  AppSettings,
  DownloadItem,
  FilterKey,
  NewDownloadRequest,
} from "./types";
import { formatSpeed, localizeError } from "./utils";
import { setLocale, t } from "./i18n";

const SPEED_HISTORY_LEN = 36;

export default function App() {
  const [downloads, setDownloads] = useState<DownloadItem[]>([]);
  const [settings, setSettings] = useState<AppSettings>({
    defaultDownloadDir: "",
    organizeByCategory: true,
    maxConcurrentDownloads: 3,
    defaultSegments: 8,
    speedLimitBps: 0,
    clipboardWatch: false,
    theme: "dark",
    autoExtractArchives: false,
    language: "tr",
    schedule: {
      enabled: false,
      startTime: "02:00",
      stopTime: "08:00",
      scheduledSpeedLimitBps: null,
      shutdownOnComplete: false,
    },
  });
  const [activeFilter, setActiveFilter] = useState<FilterKey>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [showAddModal, setShowAddModal] = useState(false);
  const [showBatchModal, setShowBatchModal] = useState(false);
  const [showMediaModal, setShowMediaModal] = useState(false);
  const [showTorrentModal, setShowTorrentModal] = useState(false);
  const [torrentInitialSource, setTorrentInitialSource] = useState("");
  const [showStats, setShowStats] = useState(false);
  const [availableUpdate, setAvailableUpdate] = useState<string | null>(null);
  const [updateBusy, setUpdateBusy] = useState(false);
  const [updateMessage, setUpdateMessage] = useState<string | null>(null);
  const [miniMode, setMiniMode] = useState(false);
  const [addInitialUrl, setAddInitialUrl] = useState("");
  const [showSettings, setShowSettings] = useState(false);
  const [removeTarget, setRemoveTarget] = useState<DownloadItem | null>(null);
  const [isDraggingUrl, setIsDraggingUrl] = useState(false);
  const [firstRun, setFirstRun] = useState(false);
  const [speedHistories, setSpeedHistories] = useState<Record<string, number[]>>({});
  const lastClipboardRef = useRef<string>("");

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settings.theme);
    setLocale(settings.language);
  }, [settings.theme, settings.language]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let unlistenBridge: (() => void) | undefined;
    (async () => {
      const [loadedDownloads, loadedSettings] = await Promise.all([
        api.listDownloads(),
        api.getSettings(),
      ]);
      setDownloads(loadedDownloads);
      setSettings(loadedSettings);
      const first = await api.isFirstRun();
      setFirstRun(first);
      if (loadedDownloads.length > 0) {
        setSelectedId(loadedDownloads[0].id);
      }

      unlisten = await api.onProgress((evt) => {
        setDownloads((prev) =>
          prev.map((item) =>
            item.id === evt.id
              ? {
                  ...item,
                  downloadedSize: evt.downloadedSize,
                  totalSize: evt.totalSize ?? item.totalSize,
                  speedBps: evt.speedBps,
                  etaSeconds: evt.etaSeconds,
                  status: evt.status,
                  segments: evt.segments.length > 0 ? evt.segments : item.segments,
                  errorMessage: evt.errorMessage,
                }
              : item,
          ),
        );

        setSpeedHistories((prev) => {
          const current = prev[evt.id] ?? [];
          const next = [...current, evt.speedBps].slice(-SPEED_HISTORY_LEN);
          return { ...prev, [evt.id]: next };
        });

        // On terminal states reload from the backend so fields that only
        // change there (final file name, category, size) reach the UI.
        if (evt.status === "completed" || evt.status === "error") {
          void api.listDownloads().then(setDownloads).catch(() => {});
        }
      });

      unlistenBridge = await api.onBridgeAdded((item) => {
        setDownloads((prev) => [item, ...prev.filter((d) => d.id !== item.id)]);
        setSelectedId(item.id);
      });
    })();

    return () => {
      if (unlisten) unlisten();
      if (unlistenBridge) unlistenBridge();
    };
  }, []);

  // Optional clipboard watcher when enabled in settings (Tauri desktop only)
  useEffect(() => {
    if (!settings.clipboardWatch || !isTauriRuntime()) return;
    const timer = window.setInterval(async () => {
      try {
        const text = (await readText())?.trim() ?? "";
        if (
          text &&
          text !== lastClipboardRef.current &&
          /^https?:\/\/\S+\.\S+/i.test(text)
        ) {
          lastClipboardRef.current = text;
          setAddInitialUrl(text);
          setShowAddModal(true);
        }
      } catch {
        // Ignore clipboard read denials
      }
    }, 1800);
    return () => window.clearInterval(timer);
  }, [settings.clipboardWatch]);

  // Accept .torrent files dropped onto the window (Tauri file drop).
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type !== "drop") return;
        const torrentPath = event.payload.paths.find((p) =>
          p.toLowerCase().endsWith(".torrent"),
        );
        if (torrentPath) {
          setTorrentInitialSource(torrentPath);
          setShowTorrentModal(true);
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Global keyboard shortcuts: Ctrl+N (new), Ctrl+V (paste URL), Escape (close modals)
  useEffect(() => {
    const onKeyDown = async (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setShowAddModal(false);
        setShowBatchModal(false);
        setShowMediaModal(false);
        setShowSettings(false);
        setShowStats(false);
        setRemoveTarget(null);
        return;
      }

      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;

      const tag = (document.activeElement?.tagName ?? "").toLowerCase();
      const inInput = tag === "input" || tag === "textarea" || tag === "select";

      if (e.key.toLowerCase() === "n") {
        e.preventDefault();
        setAddInitialUrl("");
        setShowAddModal(true);
      } else if (e.key.toLowerCase() === "v" && !inInput) {
        try {
          const text = isTauriRuntime()
            ? (await readText())?.trim() ?? ""
            : (await navigator.clipboard.readText())?.trim() ?? "";
          if (/^https?:\/\/\S+\.\S+/i.test(text)) {
            e.preventDefault();
            setAddInitialUrl(text);
            setShowAddModal(true);
          }
        } catch {
          // Ignore clipboard read denial
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const filteredDownloads = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return downloads.filter((item) => {
      if (activeFilter === "downloading") {
        if (item.status !== "downloading" && item.status !== "queued") return false;
      } else if (activeFilter.startsWith("cat:")) {
        if (item.category !== activeFilter.slice(4)) return false;
      } else if (activeFilter !== "all" && item.status !== activeFilter) {
        return false;
      }

      if (q) {
        return (
          item.fileName.toLowerCase().includes(q) ||
          item.url.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [downloads, activeFilter, searchQuery]);

  const selectedItem = useMemo(
    () => downloads.find((d) => d.id === selectedId) ?? null,
    [downloads, selectedId],
  );

  const activeCount = useMemo(
    () => downloads.filter((d) => d.status === "downloading").length,
    [downloads],
  );

  const totalSpeedBps = useMemo(
    () =>
      downloads
        .filter((d) => d.status === "downloading")
        .reduce((acc, d) => acc + d.speedBps, 0),
    [downloads],
  );

  const hasActiveDownloads = downloads.some(
    (d) => d.status === "downloading" || d.status === "queued",
  );
  const hasPausedDownloads = downloads.some(
    (d) => d.status === "paused" || d.status === "error",
  );

  const refreshDownloads = async () => {
    setDownloads(await api.listDownloads());
  };

  const handleAddDownload = async (req: NewDownloadRequest) => {
    const created = await api.addDownload(req);
    setDownloads((prev) => [created, ...prev.filter((d) => d.id !== created.id)]);
    setSelectedId(created.id);
  };

  const handleSaveSettings = async (next: AppSettings) => {
    const saved = await api.updateSettings(next);
    setSettings(saved);
  };

  const handleToggleTheme = async () => {
    const nextTheme = settings.theme === "dark" ? "light" : "dark";
    const updated = { ...settings, theme: nextTheme as "dark" | "light" };
    setSettings(updated);
    await api.updateSettings(updated);
  };

  const handleToggleMini = async () => {
    const next = !miniMode;
    setMiniMode(next);
    await api.setMiniMode(next);
  };

  const handleConfirmRemove = async (deleteFile: boolean) => {
    if (!removeTarget) return;
    const id = removeTarget.id;
    setRemoveTarget(null);
    await api.removeDownload(id, deleteFile);
    setDownloads((prev) => prev.filter((d) => d.id !== id));
    setSpeedHistories((prev) => {
      const next = { ...prev };
      delete next[id];
      return next;
    });
    if (selectedId === id) setSelectedId(null);
  };

  const handlePickLanguage = async (code: string) => {
    const next: AppSettings = { ...settings, language: code };
    setSettings(next);
    setLocale(code);
    setFirstRun(false);
    try {
      const saved = await api.updateSettings(next);
      setSettings(saved);
    } catch {
      // Could not persist; the picker will show again next launch.
    }
  };

  // Silent update check a few seconds after launch (never blocks startup).
  useEffect(() => {
    if (!isTauriRuntime()) return;
    const timer = window.setTimeout(() => {
      api
        .checkForUpdates()
        .then((version) => {
          if (version) setAvailableUpdate(version);
        })
        .catch(() => {});
    }, 3000);
    return () => window.clearTimeout(timer);
  }, []);

  const handleInstallUpdate = async () => {
    setUpdateBusy(true);
    setUpdateMessage(t("settings.updateDownloading"));
    try {
      await api.installUpdate();
      setUpdateMessage(t("settings.updateInstalled"));
      setAvailableUpdate(null);
    } catch (err) {
      setUpdateMessage(localizeError(err));
    } finally {
      setUpdateBusy(false);
    }
  };

  const handleDragOver = (e: DragEvent<HTMLDivElement>) => {    e.preventDefault();
    if (!isDraggingUrl) setIsDraggingUrl(true);
  };

  const handleDragLeave = (e: DragEvent<HTMLDivElement>) => {
    if (e.currentTarget === e.target) {
      setIsDraggingUrl(false);
    }
  };

  const handleDrop = (e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    setIsDraggingUrl(false);
    const uri = e.dataTransfer.getData("text/uri-list")?.trim();
    const text = e.dataTransfer.getData("text/plain")?.trim();
    const candidate = (uri || text || "").split(/\r?\n/)[0]?.trim() ?? "";
    if (/^https?:\/\/\S+\.\S+/i.test(candidate)) {
      if (miniMode) {
        void api.addDownload({ url: candidate, startImmediately: true }).then(refreshDownloads);
      } else {
        setAddInitialUrl(candidate);
        setShowAddModal(true);
      }
    }
  };

  if (firstRun) {
    return <LanguagePicker onSelect={handlePickLanguage} />;
  }

  if (miniMode) {
    return (
      <div
        className="flex h-full w-full items-center justify-between gap-3 px-4"
        style={{ background: "var(--bg-sidebar)" }}
        onDragOver={handleDragOver}
        onDragLeave={handleDragLeave}
        onDrop={handleDrop}
      >
        <div className="flex items-center gap-2.5 min-w-0">
          <div
            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl text-white"
            style={{ background: "var(--accent)" }}
          >
            <Zap className="h-4.5 w-4.5 fill-current" />
          </div>
          <div className="min-w-0">
            <div className="text-[15px] font-semibold tabular-nums">
              {totalSpeedBps > 0 ? formatSpeed(totalSpeedBps) : "0 B/s"}
            </div>
            <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
              {isDraggingUrl
                ? t("app.mini.dropHint")
                : activeCount > 0
                  ? `${activeCount} ${t("app.mini.active")}`
                  : t("app.mini.idle")}
            </div>
          </div>
        </div>
        <button
          type="button"
          onClick={handleToggleMini}
          title={t("app.mini.backToFull")}
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border"
          style={{
            background: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          <Maximize2 className="h-4 w-4" />
        </button>
      </div>
    );
  }

  return (
    <div
      className="relative flex h-full w-full overflow-hidden"
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDrop}
    >
      {isDraggingUrl && (
        <div className="pointer-events-none absolute inset-0 z-40 flex items-center justify-center bg-indigo-500/15 backdrop-blur-[2px]">
          <div
            className="rounded-2xl border-2 border-dashed px-8 py-6 text-center shadow-xl"
            style={{ background: "var(--bg-elevated)", borderColor: "var(--accent)" }}
          >
            <DownloadCloud
              className="mx-auto mb-2 h-8 w-8"
              style={{ color: "var(--accent-hover)" }}
            />
            <div className="text-[14px] font-semibold">{t("app.drop.title")}</div>
            <div className="mt-1 text-[12px]" style={{ color: "var(--text-muted)" }}>
              {t("app.drop.subtitle")}
            </div>
          </div>
        </div>
      )}

      <Sidebar
        downloads={downloads}
        activeFilter={activeFilter}
        onSelectFilter={setActiveFilter}
        totalSpeedBps={totalSpeedBps}
        speedLimitBps={settings.speedLimitBps}
      />

      <main className="flex min-w-0 flex-1 flex-col">
        <Toolbar
          searchQuery={searchQuery}
          onSearchChange={setSearchQuery}
          onAddClick={() => {
            setAddInitialUrl("");
            setShowAddModal(true);
          }}
          onBatchClick={() => setShowBatchModal(true)}
          onMediaClick={() => setShowMediaModal(true)}
          onTorrentClick={() => {
            setTorrentInitialSource("");
            setShowTorrentModal(true);
          }}
          onStatsClick={() => setShowStats(true)}
          onToggleMini={handleToggleMini}
          onPauseAll={async () => {
            await api.pauseAll();
            await refreshDownloads();
          }}
          onResumeAll={async () => {
            await api.resumeAll();
            await refreshDownloads();
          }}
          onSettingsClick={() => setShowSettings(true)}
          theme={settings.theme}
          onToggleTheme={handleToggleTheme}
          hasActiveDownloads={hasActiveDownloads}
          hasPausedDownloads={hasPausedDownloads}
        />

        {availableUpdate && (
          <div
            className="mx-4 mt-2 flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-2 text-[12px]"
            style={{
              borderColor: "var(--accent)",
              background: "var(--accent-soft)",
              color: "var(--text-primary)",
            }}
          >
            <span>
              {t("settings.updateAvailable")}: <strong>v{availableUpdate}</strong>
            </span>
            <div className="flex items-center gap-2">
              {updateMessage && (
                <span className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                  {updateMessage}
                </span>
              )}
              <button
                type="button"
                onClick={handleInstallUpdate}
                disabled={updateBusy}
                className="rounded-md px-2.5 py-1 text-[11px] font-medium text-white disabled:opacity-50"
                style={{ background: "var(--accent)" }}
              >
                {t("settings.installUpdate")}
              </button>
              <button
                type="button"
                onClick={() => setAvailableUpdate(null)}
                className="text-[11px]"
                style={{ color: "var(--text-muted)" }}
              >
                {t("settings.updateLater")}
              </button>
            </div>
          </div>
        )}

        <div className="flex-1 overflow-y-auto px-4 py-3">
          {filteredDownloads.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center gap-3 text-center">
              <div
                className="flex h-14 w-14 items-center justify-center rounded-2xl border"
                style={{
                  background: "var(--bg-surface)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-muted)",
                }}
              >
                <DownloadCloud className="h-7 w-7" />
              </div>
              <div>
                <div className="text-[14px] font-medium">
                  {downloads.length === 0
                    ? t("list.empty.title")
                    : t("list.empty.filtered")}
                </div>
                <p className="mt-1 text-[12px]" style={{ color: "var(--text-muted)" }}>
                  {t("list.empty.hint")}
                </p>
              </div>
              {downloads.length === 0 && (
                <button
                  type="button"
                  onClick={() => {
                    setAddInitialUrl("");
                    setShowAddModal(true);
                  }}
                  className="mt-1 inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-[12px] font-medium text-white"
                  style={{ background: "var(--accent)" }}
                >
                  <Plus className="h-4 w-4" />
                  {t("list.empty.firstDownload")}
                </button>
              )}
            </div>
          ) : (
            <div className="space-y-2">
              {filteredDownloads.map((item) => (
                <DownloadRow
                  key={item.id}
                  item={item}
                  selected={item.id === selectedId}
                  onSelect={() => setSelectedId(item.id)}
                  onPause={async () => {
                    await api.pauseDownload(item.id);
                    await refreshDownloads();
                  }}
                  onResume={async () => {
                    await api.resumeDownload(item.id);
                    await refreshDownloads();
                  }}
                  onOpenFile={() => api.openFile(item.fullPath)}
                  onRevealFolder={() => api.revealInFolder(item.fullPath)}
                  onRemove={() => setRemoveTarget(item)}
                  onMoveUp={async () => {
                    await api.moveQueueItem(item.id, -1);
                    await refreshDownloads();
                  }}
                  onMoveDown={async () => {
                    await api.moveQueueItem(item.id, 1);
                    await refreshDownloads();
                  }}
                  onReorder={async (draggedId) => {
                    await api.reorderQueueItem(draggedId, item.id);
                    await refreshDownloads();
                  }}
                />
              ))}
            </div>
          )}
        </div>

        <DetailsPanel
          item={selectedItem}
          speedHistory={selectedItem ? speedHistories[selectedItem.id] ?? [] : []}
          onSha256Computed={(id, hash) => {
            setDownloads((prev) =>
              prev.map((d) => (d.id === id ? { ...d, sha256: hash } : d)),
            );
          }}
          onSpeedLimitChanged={(id, limitBps) => {
            setDownloads((prev) =>
              prev.map((d) => (d.id === id ? { ...d, speedLimitBps: limitBps } : d)),
            );
          }}
        />
      </main>

      {showAddModal && (
        <AddDownloadModal
          defaultDir={settings.defaultDownloadDir}
          defaultSegments={settings.defaultSegments}
          initialUrl={addInitialUrl}
          debridProvider={settings.debridProvider}
          onClose={() => setShowAddModal(false)}
          onSubmit={handleAddDownload}
        />
      )}

      {showBatchModal && (
        <BatchAddModal
          defaultSegments={settings.defaultSegments}
          onClose={() => setShowBatchModal(false)}
          onAdded={refreshDownloads}
        />
      )}

      {showMediaModal && (
        <MediaDownloadModal
          defaultDir={settings.defaultDownloadDir}
          onClose={() => setShowMediaModal(false)}
        />
      )}

      {showTorrentModal && (
        <TorrentModal
          defaultDir={settings.defaultDownloadDir}
          initialSource={torrentInitialSource}
          debridProvider={settings.debridProvider}
          onClose={() => setShowTorrentModal(false)}
        />
      )}

      {showStats && <StatsModal onClose={() => setShowStats(false)} />}

      {showSettings && (
        <SettingsModal
          settings={settings}
          onClose={() => setShowSettings(false)}
          onSave={handleSaveSettings}
        />
      )}

      {removeTarget && (
        <ConfirmRemoveModal
          fileName={removeTarget.fileName}
          onCancel={() => setRemoveTarget(null)}
          onConfirm={handleConfirmRemove}
        />
      )}
    </div>
  );
}
