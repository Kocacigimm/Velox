import { useEffect, useState } from "react";
import { FolderOpen, Magnet, X, Zap } from "lucide-react";
import { api } from "../services/api";
import { t } from "../i18n";
import { formatBytes, formatSpeed, debridProviderLabel } from "../utils";
import type { TorrentFile, TorrentProgressEvent } from "../types";

interface TorrentModalProps {
  defaultDir: string;
  initialSource?: string;
  debridProvider?: string;
  onClose: () => void;
}

export function TorrentModal({
  defaultDir,
  initialSource = "",
  debridProvider = "alldebrid",
  onClose,
}: TorrentModalProps) {
  const [source, setSource] = useState(initialSource);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [torrents, setTorrents] = useState<Record<string, TorrentProgressEvent>>({});
  const [filesById, setFilesById] = useState<Record<string, TorrentFile[]>>({});
  const [selectedFiles, setSelectedFiles] = useState<Record<string, Set<number>>>({});
  const [filesOpen, setFilesOpen] = useState<Record<string, boolean>>({});

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    api
      .onTorrentProgress((evt) => {
        setTorrents((prev) => ({ ...prev, [evt.id]: evt }));
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const handlePickFile = async () => {
    const picked = await api.pickTorrentFile();
    if (picked) {
      setSource(picked);
      setError(null);
    }
  };

  const handleStart = async () => {
    const trimmed = source.trim();
    if (!trimmed) return;
    setError(null);
    setSubmitting(true);
    try {
      await api.addTorrent(trimmed, defaultDir);
      setSource("");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleStartDebrid = async () => {
    const trimmed = source.trim();
    if (!trimmed) return;
    setError(null);
    setSubmitting(true);
    try {
      await api.addMagnetDebrid(trimmed, defaultDir);
      setSource("");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  const items = Object.values(torrents);

  const handleToggleTorrent = async (t: TorrentProgressEvent) => {
    setError(null);
    try {
      if (t.status === "paused") {
        await api.resumeDownload(t.id);
      } else {
        await api.pauseDownload(t.id);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const toggleFiles = async (id: string) => {
    const open = !filesOpen[id];
    setFilesOpen((prev) => ({ ...prev, [id]: open }));
    if (!open) return;
    try {
      const files = await api.getTorrentFiles(id);
      setFilesById((prev) => ({ ...prev, [id]: files }));
      setSelectedFiles((prev) => ({
        ...prev,
        [id]: new Set(files.filter((f) => f.included).map((f) => f.index)),
      }));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const toggleFile = (id: string, index: number) => {
    setSelectedFiles((prev) => {
      const next = new Set(prev[id] ?? []);
      if (next.has(index)) next.delete(index);
      else next.add(index);
      return { ...prev, [id]: next };
    });
  };

  const applyFiles = async (id: string) => {
    setError(null);
    try {
      await api.setTorrentFiles(id, Array.from(selectedFiles[id] ?? []));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
      <div
        className="w-full max-w-lg rounded-2xl border p-5 shadow-2xl"
        style={{ background: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
      >
        <div className="mb-4 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Magnet className="h-4.5 w-4.5 text-amber-400" />
            <h2 className="text-[15px] font-semibold">{t("torrent.title")}</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 hover:bg-white/10"
            style={{ color: "var(--text-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-3.5">
          <div className="flex gap-2">
            <input
              type="text"
              value={source}
              onChange={(e) => setSource(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleStart();
              }}
              placeholder={t("torrent.placeholder")}
              className="flex-1 rounded-lg border px-3 py-2 text-[13px] outline-none focus:border-amber-500"
              style={{
                background: "var(--bg-app)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            />
            <button
              type="button"
              onClick={handlePickFile}
              title={t("torrent.pickFile.title")}
              className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border px-3 py-2 text-[12px] font-medium"
              style={{
                background: "var(--bg-surface)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            >
              <FolderOpen className="h-3.5 w-3.5" />
              {t("torrent.pickFile")}
            </button>
          </div>

          <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
            {t("torrent.savedTo")}{" "}
            <code className="rounded bg-white/5 px-1">{defaultDir}\Torrents</code>
          </p>

          {error && (
            <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-[12px] text-red-400">
              {error}
            </div>
          )}

          {items.length > 0 && (
            <div className="max-h-56 space-y-2 overflow-y-auto">
              {items.map((torrent) => {
                const pct =
                  torrent.totalBytes > 0
                    ? Math.min(100, (torrent.downloadedBytes / torrent.totalBytes) * 100)
                    : 0;
                return (
                  <div
                    key={torrent.id}
                    className="rounded-xl border p-3 text-[12px]"
                    style={{
                      background: "var(--bg-app)",
                      borderColor: "var(--border-subtle)",
                    }}
                  >
                    <div className="mb-1 flex items-center justify-between gap-2">
                      <span className="truncate font-medium">{torrent.name}</span>
                      <span className="flex shrink-0 items-center gap-1.5 text-[11px]" style={{ color: "var(--text-muted)" }}>
                        {torrent.status === "completed"
                          ? t("status.completed")
                          : torrent.status === "error"
                            ? t("status.error")
                            : torrent.status === "paused"
                              ? t("status.paused")
                              : torrent.status === "initializing"
                                ? t("torrent.metadata")
                                : `%${pct.toFixed(1)}`}
                        {(torrent.status === "downloading" || torrent.status === "initializing") && (
                          <button
                            type="button"
                            onClick={() => handleToggleTorrent(torrent)}
                            className="rounded border border-red-500/40 px-1.5 py-0.5 text-[10px] font-medium text-red-400 hover:bg-red-500/15"
                          >
                            {t("torrent.cancel")}
                          </button>
                        )}
                        {torrent.status === "paused" && (
                          <button
                            type="button"
                            onClick={() => handleToggleTorrent(torrent)}
                            className="rounded border border-emerald-500/40 px-1.5 py-0.5 text-[10px] font-medium text-emerald-400 hover:bg-emerald-500/15"
                          >
                            {t("torrent.resume")}
                          </button>
                        )}
                      </span>
                    </div>
                    <div className="mb-1.5 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                      <div
                        className="h-full rounded-full transition-all duration-300"
                        style={{
                          width: `${pct}%`,
                          background:
                            torrent.status === "completed"
                              ? "#10b981"
                              : torrent.status === "error"
                                ? "#ef4444"
                                : "#f59e0b",
                        }}
                      />
                    </div>
                    <div
                      className="flex items-center justify-between text-[11px] tabular-nums"
                      style={{ color: "var(--text-muted)" }}
                    >
                      <span>
                        {formatBytes(torrent.downloadedBytes)}
                        {torrent.totalBytes > 0 ? ` / ${formatBytes(torrent.totalBytes)}` : ""}
                      </span>
                      <span>
                        {torrent.status === "downloading"
                          ? `↓ ${formatSpeed(torrent.downloadSpeedBps)} · ↑ ${formatSpeed(torrent.uploadSpeedBps)}`
                          : ""}
                      </span>
                    </div>
                    {torrent.errorMessage && (
                      <div className="mt-1 text-[11px] text-red-400">{torrent.errorMessage}</div>
                    )}

                    <div className="mt-2 border-t pt-2" style={{ borderColor: "var(--border-subtle)" }}>
                      <button
                        type="button"
                        onClick={() => toggleFiles(torrent.id)}
                        className="text-[11px] font-medium hover:underline"
                        style={{ color: "var(--accent-hover)" }}
                      >
                        {t("torrent.files")}
                        {filesOpen[torrent.id] ? " ▲" : " ▼"}
                      </button>

                      {filesOpen[torrent.id] && (
                        <div className="mt-1.5 space-y-1">
                          {(filesById[torrent.id] ?? []).length === 0 ? (
                            <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                              {t("torrent.noFiles")}
                            </div>
                          ) : (
                            <>
                              {(filesById[torrent.id] ?? []).map((file) => (
                                <label
                                  key={file.index}
                                  className="flex cursor-pointer items-center gap-2 text-[11px]"
                                >
                                  <input
                                    type="checkbox"
                                    checked={selectedFiles[torrent.id]?.has(file.index) ?? file.included}
                                    onChange={() => toggleFile(torrent.id, file.index)}
                                    className="h-3 w-3 shrink-0 accent-amber-500"
                                  />
                                  <span className="min-w-0 flex-1 truncate" title={file.name}>
                                    {file.name}
                                  </span>
                                  <span className="shrink-0 tabular-nums" style={{ color: "var(--text-muted)" }}>
                                    {formatBytes(file.length)}
                                  </span>
                                </label>
                              ))}
                              <button
                                type="button"
                                onClick={() => applyFiles(torrent.id)}
                                className="mt-1 rounded border px-2 py-0.5 text-[10px] font-medium"
                                style={{
                                  borderColor: "var(--border-subtle)",
                                  color: "var(--text-secondary)",
                                }}
                              >
                                {t("torrent.applySelection")}
                              </button>
                            </>
                          )}
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        <div className="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border px-3.5 py-2 text-[12px] font-medium"
            style={{
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            {t("torrent.close")}
          </button>
          <button
            type="button"
            onClick={handleStartDebrid}
            disabled={submitting || !source.trim() || !source.trim().toLowerCase().startsWith("magnet:")}
            title={t("torrent.debridStart.title")}
            className="inline-flex items-center gap-1.5 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3.5 py-2 text-[12px] font-medium text-amber-400 disabled:opacity-50"
          >
            <Zap className="h-3.5 w-3.5" />
            {t("torrent.debridStart").replace("AllDebrid", debridProviderLabel(debridProvider))}
          </button>
          <button
            type="button"
            onClick={handleStart}
            disabled={submitting || !source.trim()}
            className="rounded-lg px-4 py-2 text-[12px] font-medium text-white disabled:opacity-50"
            style={{ background: "var(--accent)" }}
          >
            {submitting ? t("torrent.starting") : t("torrent.start")}
          </button>
        </div>
      </div>
    </div>
  );
}
