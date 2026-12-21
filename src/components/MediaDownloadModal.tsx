import { useEffect, useState } from "react";
import { AlertTriangle, CheckCircle2, Film, ListVideo, Loader2, Search, X } from "lucide-react";
import { api } from "../services/api";
import { t } from "../i18n";
import type {
  MediaInfo,
  MediaProgressEvent,
  MediaToolsStatus,
  PlaylistInfo,
} from "../types";

interface MediaDownloadModalProps {
  defaultDir: string;
  onClose: () => void;
}

function isLikelyPlaylistUrl(raw: string): boolean {
  try {
    const u = new URL(raw);
    return u.searchParams.has("list") || u.pathname.includes("/playlist");
  } catch {
    return raw.includes("list=");
  }
}

export function MediaDownloadModal({ defaultDir, onClose }: MediaDownloadModalProps) {
  const [tools, setTools] = useState<MediaToolsStatus | null>(null);
  const [url, setUrl] = useState("");
  const [probing, setProbing] = useState(false);
  const [info, setInfo] = useState<MediaInfo | null>(null);
  const [playlist, setPlaylist] = useState<PlaylistInfo | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [playlistAudioOnly, setPlaylistAudioOnly] = useState(false);
  const [queueing, setQueueing] = useState(false);
  const [queuedCount, setQueuedCount] = useState(0);
  const [selectedFormatId, setSelectedFormatId] = useState("bestvideo+bestaudio/best");
  const [progressMap, setProgressMap] = useState<Record<string, MediaProgressEvent>>({});
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api.checkMediaTools().then(setTools).catch(() => {});
    let unlisten: (() => void) | undefined;
    api.onMediaProgress((evt) => {
      setProgressMap((prev) => ({ ...prev, [evt.id]: evt }));
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const handleProbe = async () => {
    const trimmed = url.trim();
    if (!trimmed) return;
    setError(null);
    setProgressMap({});
    setInfo(null);
    setPlaylist(null);
    setQueuedCount(0);
    setProbing(true);
    try {
      if (isLikelyPlaylistUrl(trimmed)) {
        const pl = await api.probePlaylist(trimmed);
        if (pl.entries.length > 0) {
          setPlaylist(pl);
          setSelectedIds(new Set(pl.entries.map((e) => e.id)));
          return;
        }
      }
      const res = await api.probeMedia(trimmed);
      setInfo(res);
      if (res.formats.length > 0) {
        setSelectedFormatId(res.formats[0].formatId);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setProbing(false);
    }
  };

  const toggleEntry = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const progressItems = Object.values(progressMap);
  const hasActiveMedia = progressItems.some((p) => p.status === "downloading");

  const handleCancelMedia = async (id: string) => {
    try {
      await api.pauseDownload(id);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleDownload = async () => {
    setError(null);
    if (playlist) {
      const targets = playlist.entries.filter((e) => selectedIds.has(e.id));
      if (targets.length === 0) return;
      setQueueing(true);
      setQueuedCount(0);
      try {
        const fmt = playlistAudioOnly ? "bestaudio/best" : "bestvideo+bestaudio/best";
        for (const entry of targets) {
          await api.downloadMedia(
            entry.url,
            entry.title,
            defaultDir,
            fmt,
            playlistAudioOnly,
          );
          setQueuedCount((c) => c + 1);
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
      } finally {
        setQueueing(false);
      }
      return;
    }

    if (!info) return;
    const chosen = info.formats.find((f) => f.formatId === selectedFormatId);
    try {
      await api.downloadMedia(
        info.url,
        info.title,
        defaultDir,
        selectedFormatId,
        Boolean(chosen?.audioOnly),
      );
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
            <Film className="h-4.5 w-4.5" style={{ color: "var(--accent-hover)" }} />
            <h2 className="text-[15px] font-semibold">{t("media.title")}</h2>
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

        {tools && (
          <div
            className="mb-4 flex flex-wrap items-center gap-3 rounded-lg border px-3 py-2 text-[11px]"
            style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
          >
            <span className="inline-flex items-center gap-1.5">
              {tools.ytdlpAvailable ? (
                <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400" />
              ) : (
                <AlertTriangle className="h-3.5 w-3.5 text-amber-400" />
              )}
              yt-dlp{" "}
              {tools.ytdlpAvailable ? `(${tools.ytdlpVersion})` : t("media.notFound")}
            </span>
            <span className="inline-flex items-center gap-1.5">
              {tools.ffmpegAvailable ? (
                <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400" />
              ) : (
                <AlertTriangle className="h-3.5 w-3.5 text-amber-400" />
              )}
              ffmpeg {tools.ffmpegAvailable ? t("media.ffmpegReady") : t("media.ffmpegMissing")}
            </span>
          </div>
        )}

        <div className="space-y-3.5">
          <div className="flex gap-2">
            <input
              type="url"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleProbe();
              }}
              placeholder={t("media.urlPlaceholder")}
              className="flex-1 rounded-lg border px-3 py-2 text-[13px] outline-none focus:border-indigo-500"
              style={{
                background: "var(--bg-app)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            />
            <button
              type="button"
              onClick={handleProbe}
              disabled={probing || !url.trim() || tools?.ytdlpAvailable === false}
              className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border px-3 py-2 text-[12px] font-medium disabled:opacity-50"
              style={{
                background: "var(--bg-surface)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            >
              {probing ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <Search className="h-3.5 w-3.5" />
              )}
              {t("media.analyze")}
            </button>
          </div>

          {playlist && (
            <div
              className="space-y-2.5 rounded-xl border p-3"
              style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2">
                  <ListVideo className="h-4 w-4 shrink-0 text-violet-400" />
                  <span className="truncate text-[13px] font-medium">{playlist.title}</span>
                </div>
                <span className="shrink-0 text-[11px]" style={{ color: "var(--text-muted)" }}>
                  {selectedIds.size}/{playlist.entries.length} {t("media.selected")}
                </span>
              </div>

              <div className="flex items-center justify-between gap-2 text-[11px]">
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => setSelectedIds(new Set(playlist.entries.map((e) => e.id)))}
                    className="rounded px-2 py-0.5 hover:bg-white/10"
                    style={{ color: "var(--accent-hover)" }}
                  >
                    {t("media.selectAll")}
                  </button>
                  <button
                    type="button"
                    onClick={() => setSelectedIds(new Set())}
                    className="rounded px-2 py-0.5 hover:bg-white/10"
                    style={{ color: "var(--text-muted)" }}
                  >
                    {t("media.clear")}
                  </button>
                </div>
                <label className="flex cursor-pointer items-center gap-1.5">
                  <input
                    type="checkbox"
                    checked={playlistAudioOnly}
                    onChange={(e) => setPlaylistAudioOnly(e.target.checked)}
                    className="h-3.5 w-3.5 accent-indigo-500"
                  />
                  <span style={{ color: "var(--text-secondary)" }}>{t("media.audioOnlyMp3")}</span>
                </label>
              </div>

              <div
                className="max-h-48 space-y-1 overflow-y-auto rounded-lg border p-1.5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                {playlist.entries.map((entry) => (
                  <label
                    key={entry.id}
                    className="flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-[12px] hover:bg-white/5"
                  >
                    <input
                      type="checkbox"
                      checked={selectedIds.has(entry.id)}
                      onChange={() => toggleEntry(entry.id)}
                      className="h-3.5 w-3.5 shrink-0 accent-indigo-500"
                    />
                    <span className="min-w-0 flex-1 truncate">{entry.title}</span>
                    {entry.durationSeconds != null && (
                      <span
                        className="shrink-0 text-[11px] tabular-nums"
                        style={{ color: "var(--text-muted)" }}
                      >
                        {Math.floor(entry.durationSeconds / 60)}:
                        {String(Math.round(entry.durationSeconds % 60)).padStart(2, "0")}
                      </span>
                    )}
                  </label>
                ))}
              </div>

              {queuedCount > 0 && (
                <div className="text-[11px] text-emerald-400">
                  {queuedCount} {t("media.queuedCount")}
                </div>
              )}
            </div>
          )}

          {info && (
            <div
              className="space-y-2.5 rounded-xl border p-3"
              style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
            >
              <div>
                <div className="line-clamp-2 text-[13px] font-medium">{info.title}</div>
                <div className="mt-0.5 text-[11px]" style={{ color: "var(--text-muted)" }}>
                  {info.extractor ?? "Medya"}
                  {info.durationSeconds
                    ? ` · ${Math.floor(info.durationSeconds / 60)} dk ${Math.round(info.durationSeconds % 60)} sn`
                    : ""}
                </div>
              </div>

              <div>
                <label className="mb-1 block text-[11px]" style={{ color: "var(--text-secondary)" }}>
                  {t("media.quality")}
                </label>
                <select
                  value={selectedFormatId}
                  onChange={(e) => setSelectedFormatId(e.target.value)}
                  className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-elevated)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                >
                  {info.formats.map((f) => (
                    <option key={f.formatId} value={f.formatId}>
                      {f.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>
          )}

          {progressItems.length > 0 && (
            <div className="max-h-44 space-y-2 overflow-y-auto">
              {progressItems.map((progress) => (
                <div
                  key={progress.id}
                  className="rounded-lg border px-3 py-2.5 text-[12px]"
                  style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="mb-1.5 flex items-center justify-between gap-2">
                    <span className="truncate">
                      {progress.status === "completed"
                        ? t("media.completed")
                        : progress.status === "error"
                          ? t("media.error")
                          : progress.status === "cancelled"
                            ? t("media.cancelled")
                            : `${t("media.downloading")} · %${progress.percent.toFixed(1)}`}
                      {progress.title ? ` · ${progress.title}` : ""}
                    </span>
                    <span className="flex shrink-0 items-center gap-2 tabular-nums" style={{ color: "var(--text-muted)" }}>
                      {progress.speedText ?? ""}
                      {progress.etaText ? ` · ETA ${progress.etaText}` : ""}
                      {progress.status === "downloading" && (
                        <button
                          type="button"
                          onClick={() => handleCancelMedia(progress.id)}
                          className="rounded border border-red-500/40 px-1.5 py-0.5 text-[10px] font-medium text-red-400 hover:bg-red-500/15"
                        >
                          {t("media.cancel")}
                        </button>
                      )}
                    </span>
                  </div>
                  <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                    <div
                      className="h-full rounded-full transition-all duration-200"
                      style={{
                        width: `${progress.percent}%`,
                        background:
                          progress.status === "completed"
                            ? "#10b981"
                            : progress.status === "error"
                              ? "#ef4444"
                              : "var(--accent)",
                      }}
                    />
                  </div>
                  {progress.errorMessage && (
                    <div className="mt-1.5 text-[11px] text-red-400">{progress.errorMessage}</div>
                  )}
                </div>
              ))}
            </div>
          )}

          {error && (
            <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-[12px] text-red-400">
              {error}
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
            {t("media.close")}
          </button>
          <button
            type="button"
            onClick={handleDownload}
            disabled={
              queueing ||
              (playlist ? selectedIds.size === 0 : !info || hasActiveMedia)
            }
            className="rounded-lg px-4 py-2 text-[12px] font-medium text-white disabled:opacity-50"
            style={{ background: "var(--accent)" }}
          >
            {playlist
              ? queueing
                ? t("media.adding")
                : `${t("media.downloadSelected")} (${selectedIds.size})`
              : t("media.downloadVideo")}
          </button>
        </div>
      </div>
    </div>
  );
}
