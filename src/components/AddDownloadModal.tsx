import { useState } from "react";
import { ChevronDown, ChevronRight, FolderOpen, Loader2, Search, X, Zap } from "lucide-react";
import { api } from "../services/api";
import { t } from "../i18n";
import type { FileCategory, NewDownloadRequest, ProbeResult } from "../types";
import { categoryLabel, debridProviderLabel, formatBytes } from "../utils";

interface AddDownloadModalProps {
  defaultDir: string;
  defaultSegments: number;
  initialUrl?: string;
  debridProvider?: string;
  onClose: () => void;
  onSubmit: (request: NewDownloadRequest) => Promise<void>;
}

const categories: FileCategory[] = [
  "video",
  "audio",
  "document",
  "archive",
  "program",
  "image",
  "other",
];

export function AddDownloadModal({
  defaultDir,
  defaultSegments,
  initialUrl = "",
  debridProvider = "alldebrid",
  onClose,
  onSubmit,
}: AddDownloadModalProps) {
  const [url, setUrl] = useState(initialUrl);
  const [fileName, setFileName] = useState("");
  const [saveDir, setSaveDir] = useState(defaultDir);
  const [category, setCategory] = useState<FileCategory>("other");
  const [segmentCount, setSegmentCount] = useState(defaultSegments);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [referer, setReferer] = useState("");
  const [cookie, setCookie] = useState("");
  const [authorization, setAuthorization] = useState("");
  const [speedLimitKbps, setSpeedLimitKbps] = useState("");
  const [probe, setProbe] = useState<ProbeResult | null>(null);
  const [probing, setProbing] = useState(false);
  const [unlocking, setUnlocking] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleProbe = async () => {
    if (!url.trim()) return;
    setError(null);
    setProbing(true);
    try {
      const result = await api.probeUrl(url.trim());
      setProbe(result);
      setFileName(result.fileName);
      setCategory(result.category);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setProbing(false);
    }
  };

  const handleDebridUnlock = async () => {
    if (!url.trim()) return;
    setError(null);
    setUnlocking(true);
    try {
      const unlocked = await api.unlockDebridLink(url.trim());
      setUrl(unlocked.link);
      setProbe(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setUnlocking(false);
    }
  };

  const handlePickFolder = async () => {
    const picked = await api.pickFolder(saveDir);
    if (picked) setSaveDir(picked);
  };

  const handleStart = async (startImmediately: boolean) => {
    if (!url.trim()) {
      setError(t("add.invalidUrl"));
      return;
    }
    setError(null);
    setSubmitting(true);
    try {
      const customHeaders: Record<string, string> = {};
      if (referer.trim()) customHeaders.Referer = referer.trim();
      if (cookie.trim()) customHeaders.Cookie = cookie.trim();
      if (authorization.trim()) customHeaders.Authorization = authorization.trim();

      await onSubmit({
        url: url.trim(),
        fileName: fileName.trim() || undefined,
        saveDir: saveDir.trim() || undefined,
        category,
        segmentCount,
        startImmediately,
        customHeaders: Object.keys(customHeaders).length > 0 ? customHeaders : undefined,
        speedLimitBps:
          speedLimitKbps.trim() === ""
            ? undefined
            : Math.max(0, Number(speedLimitKbps) || 0) * 1024,
      });
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
      <div
        className="flex max-h-[85vh] w-full max-w-lg flex-col rounded-2xl border p-5 shadow-2xl"
        style={{ background: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 className="text-[15px] font-semibold">{t("add.title")}</h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 hover:bg-white/10"
            style={{ color: "var(--text-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="min-h-0 space-y-3.5 overflow-y-auto pr-1">
          <div>
            <label className="mb-1 block text-[11px] font-medium" style={{ color: "var(--text-secondary)" }}>
              {t("add.urlLabel")}
            </label>
            <div className="flex gap-2">
              <input
                type="url"
                autoFocus
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") handleProbe();
                }}
                placeholder="https://..."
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
                disabled={probing || !url.trim()}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border px-3 py-2 text-[12px] font-medium transition-colors disabled:opacity-50"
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
                {t("add.probe")}
              </button>
            </div>
            <button
              type="button"
              onClick={handleDebridUnlock}
              disabled={unlocking || !url.trim()}
              title={t("add.debridUnlock.title")}
              className="mt-1.5 inline-flex items-center gap-1.5 rounded-lg border border-amber-500/40 bg-amber-500/10 px-2.5 py-1 text-[11px] font-medium text-amber-400 transition-colors hover:bg-amber-500/20 disabled:opacity-50"
            >
              {unlocking ? (
                <Loader2 className="h-3 w-3 animate-spin" />
              ) : (
                <Zap className="h-3 w-3" />
              )}
              {t("add.debridUnlock").replace("AllDebrid", debridProviderLabel(debridProvider))}
            </button>
          </div>

          {probe && (
            <div
              className="flex items-center justify-between rounded-lg border px-3 py-2 text-[11px]"
              style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
            >
              <span style={{ color: "var(--text-secondary)" }}>
                {t("add.size")}: <strong>{formatBytes(probe.totalSize)}</strong>
              </span>
              <span style={{ color: probe.resumable ? "#10b981" : "#f59e0b" }}>
                {probe.resumable ? t("add.multiSeg") : t("add.singleStream")}
              </span>
            </div>
          )}

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="mb-1 block text-[11px] font-medium" style={{ color: "var(--text-secondary)" }}>
                {t("add.fileName")}
              </label>
              <input
                type="text"
                value={fileName}
                onChange={(e) => setFileName(e.target.value)}
                placeholder={t("add.fileName.placeholder")}
                className="w-full rounded-lg border px-3 py-2 text-[13px] outline-none focus:border-indigo-500"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
            </div>

            <div>
              <label className="mb-1 block text-[11px] font-medium" style={{ color: "var(--text-secondary)" }}>
                {t("add.category")}
              </label>
              <select
                value={category}
                onChange={(e) => setCategory(e.target.value as FileCategory)}
                className="w-full rounded-lg border px-3 py-2 text-[13px] outline-none focus:border-indigo-500"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              >
                {categories.map((cat) => (
                  <option key={cat} value={cat}>
                    {categoryLabel(cat)}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div>
            <label className="mb-1 block text-[11px] font-medium" style={{ color: "var(--text-secondary)" }}>
              {t("add.saveDir")}
            </label>
            <div className="flex gap-2">
              <input
                type="text"
                value={saveDir}
                onChange={(e) => setSaveDir(e.target.value)}
                className="flex-1 rounded-lg border px-3 py-2 text-[13px] outline-none focus:border-indigo-500"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
              <button
                type="button"
                onClick={handlePickFolder}
                className="inline-flex items-center gap-1.5 rounded-lg border px-3 py-2 text-[12px]"
                style={{
                  background: "var(--bg-surface)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                <FolderOpen className="h-3.5 w-3.5" />
                {t("add.pickFolder")}
              </button>
            </div>
          </div>

          <div>
            <div className="mb-1 flex items-center justify-between text-[11px]">
              <span style={{ color: "var(--text-secondary)" }}>{t("add.parallel")}</span>
              <span className="font-semibold tabular-nums">{segmentCount}</span>
            </div>
            <input
              type="range"
              min={1}
              max={32}
              value={segmentCount}
              onChange={(e) => setSegmentCount(Number(e.target.value))}
              className="w-full accent-indigo-500"
            />
          </div>

          <div
            className="rounded-xl border px-3 py-2"
            style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
          >
            <button
              type="button"
              onClick={() => setShowAdvanced((v) => !v)}
              className="flex w-full items-center gap-1.5 text-[11px] font-medium"
              style={{ color: "var(--text-secondary)" }}
            >
              {showAdvanced ? (
                <ChevronDown className="h-3.5 w-3.5" />
              ) : (
                <ChevronRight className="h-3.5 w-3.5" />
              )}
              {t("add.advanced")}
            </button>

            {showAdvanced && (
              <div className="mt-2.5 space-y-2">
                <input
                  type="text"
                  value={referer}
                  onChange={(e) => setReferer(e.target.value)}
                  placeholder={t("add.referer.placeholder")}
                  className="w-full rounded-lg border px-2.5 py-1.5 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-elevated)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
                <input
                  type="text"
                  value={cookie}
                  onChange={(e) => setCookie(e.target.value)}
                  placeholder={t("add.cookie.placeholder")}
                  className="w-full rounded-lg border px-2.5 py-1.5 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-elevated)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
                <input
                  type="text"
                  value={authorization}
                  onChange={(e) => setAuthorization(e.target.value)}
                  placeholder={t("add.auth.placeholder")}
                  className="w-full rounded-lg border px-2.5 py-1.5 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-elevated)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
                <input
                  type="number"
                  min={0}
                  value={speedLimitKbps}
                  onChange={(e) => setSpeedLimitKbps(e.target.value)}
                  placeholder={t("add.speedLimit.placeholder")}
                  className="w-full rounded-lg border px-2.5 py-1.5 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-elevated)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
              </div>
            )}
          </div>

          {error && (
            <div className="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-[12px] text-red-400">
              {error}
            </div>
          )}
        </div>

        <div className="mt-5 flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border px-3.5 py-2 text-[12px] font-medium"
            style={{
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            {t("add.cancel")}
          </button>
          <button
            type="button"
            onClick={() => handleStart(false)}
            disabled={submitting}
            className="rounded-lg border px-3.5 py-2 text-[12px] font-medium disabled:opacity-50"
            style={{
              background: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          >
            {t("add.queue")}
          </button>
          <button
            type="button"
            onClick={() => handleStart(true)}
            disabled={submitting}
            className="inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-[12px] font-medium text-white disabled:opacity-50"
            style={{ background: "var(--accent)" }}
          >
            {submitting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
            {t("add.start")}
          </button>
        </div>
      </div>
    </div>
  );
}
