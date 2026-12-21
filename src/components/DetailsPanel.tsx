import { useEffect, useState } from "react";
import { Check, Copy, Loader2, ShieldCheck } from "lucide-react";
import { api } from "../services/api";
import { t } from "../i18n";
import type { DownloadItem } from "../types";
import { formatBytes, formatSpeed } from "../utils";

interface DetailsPanelProps {
  item: DownloadItem | null;
  speedHistory: number[];
  onSha256Computed: (id: string, hash: string) => void;
  onSpeedLimitChanged: (id: string, limitBps: number) => void;
}

const canLimitSpeed = (id: string) => !/^(torrent|debrid)-/.test(id);

export function DetailsPanel({
  item,
  speedHistory,
  onSha256Computed,
  onSpeedLimitChanged,
}: DetailsPanelProps) {
  const [verifying, setVerifying] = useState(false);
  const [copied, setCopied] = useState(false);
  const [verifyError, setVerifyError] = useState<string | null>(null);
  const [limitKbps, setLimitKbps] = useState("");
  const [applyingLimit, setApplyingLimit] = useState(false);
  const [limitError, setLimitError] = useState<string | null>(null);

  useEffect(() => {
    setLimitKbps(
      item?.speedLimitBps ? String(Math.round(item.speedLimitBps / 1024)) : "",
    );
    setLimitError(null);
  }, [item?.id, item?.speedLimitBps]);

  if (!item) return null;

  const maxSpeed = Math.max(...speedHistory, 1024);
  const w = 260;
  const h = 58;
  const points =
    speedHistory.length > 1
      ? speedHistory
          .map((v, i) => {
            const x = (i / (speedHistory.length - 1)) * w;
            const y = h - (v / maxSpeed) * (h - 6) - 2;
            return `${x.toFixed(1)},${y.toFixed(1)}`;
          })
          .join(" ")
      : `0,${h - 2} ${w},${h - 2}`;

  const areaPath = `M 0,${h} L ${points.replace(/ /g, " L ")} L ${w},${h} Z`;

  const handleVerify = async () => {
    setVerifyError(null);
    setVerifying(true);
    try {
      const hash = await api.verifySha256(item.id);
      onSha256Computed(item.id, hash);
    } catch (err) {
      setVerifyError(err instanceof Error ? err.message : String(err));
    } finally {
      setVerifying(false);
    }
  };

  const handleCopyHash = async () => {
    if (!item.sha256) return;
    try {
      await navigator.clipboard.writeText(item.sha256);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      // Ignore clipboard write denial
    }
  };

  const handleApplyLimit = async () => {
    setLimitError(null);
    setApplyingLimit(true);
    try {
      const bps = Math.max(0, Number(limitKbps) || 0) * 1024;
      await api.setDownloadSpeedLimit(item.id, bps);
      onSpeedLimitChanged(item.id, bps);
    } catch (err) {
      setLimitError(err instanceof Error ? err.message : String(err));
    } finally {
      setApplyingLimit(false);
    }
  };

  return (
    <section
      className="shrink-0 border-t px-4 py-3"
      style={{ background: "var(--bg-sidebar)", borderColor: "var(--border-subtle)" }}
    >
      <div className="flex flex-col gap-3 md:flex-row md:items-center md:justify-between">
        <div className="min-w-0 flex-1 space-y-2">
          <div className="flex items-center justify-between gap-3 text-[11px]">
            <span className="font-semibold" style={{ color: "var(--text-primary)" }}>
              {t("details.segments")} ({item.segments.length || 1} {t("details.connections")}
              {item.resumable ? ` · ${t("details.resumable")}` : ` · ${t("details.singleStream")}`})
            </span>
            <span className="tabular-nums" style={{ color: "var(--text-muted)" }}>
              {formatBytes(item.downloadedSize)} / {formatBytes(item.totalSize)}
            </span>
          </div>

          <div
            className="flex h-4 w-full overflow-hidden rounded-md border p-0.5"
            style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
          >
            {item.segments.length > 0 ? (
              item.segments.map((seg) => {
                const segTotal = Math.max(1, seg.endByte - seg.startByte + 1);
                const segPct = seg.done
                  ? 100
                  : Math.min(100, (seg.downloadedBytes / segTotal) * 100);
                return (
                  <div
                    key={seg.index}
                    className="relative h-full flex-1 overflow-hidden border-r last:border-r-0"
                    style={{ borderColor: "var(--bg-app)" }}
                    title={`Parça #${seg.index + 1}: %${segPct.toFixed(1)}`}
                  >
                    <div
                      className="h-full transition-all duration-200"
                      style={{
                        width: `${segPct}%`,
                        background: seg.done ? "#10b981" : "var(--accent)",
                      }}
                    />
                  </div>
                );
              })
            ) : (
              <div
                className="h-full transition-all duration-200"
                style={{
                  width: item.status === "completed" ? "100%" : "0%",
                  background: "var(--accent)",
                }}
              />
            )}
          </div>

          <div
            className="flex flex-wrap items-center gap-x-5 gap-y-1 text-[11px]"
            style={{ color: "var(--text-muted)" }}
          >
            <span className="max-w-md truncate" title={item.fullPath}>
              {t("details.location")}:{" "}
              <span style={{ color: "var(--text-secondary)" }}>{item.fullPath}</span>
            </span>
            <span className="max-w-sm truncate" title={item.url}>
              {t("details.url")}:{" "}
              <span style={{ color: "var(--text-secondary)" }}>{item.url}</span>
            </span>
          </div>

          {canLimitSpeed(item.id) && (
            <div className="flex flex-wrap items-center gap-2 text-[11px]">
              <span style={{ color: "var(--text-muted)" }}>{t("details.speedLimit")}:</span>
              <input
                type="number"
                min={0}
                placeholder={t("details.unlimited")}
                value={limitKbps}
                onChange={(e) => setLimitKbps(e.target.value)}
                className="w-20 rounded-md border px-1.5 py-0.5 text-[11px] outline-none"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
              <span style={{ color: "var(--text-muted)" }}>KB/s</span>
              <button
                type="button"
                onClick={handleApplyLimit}
                disabled={applyingLimit}
                className="rounded-md border px-2 py-0.5 font-medium transition-colors hover:bg-white/5 disabled:opacity-50"
                style={{
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                {applyingLimit ? t("details.applying") : t("details.apply")}
              </button>
              {item.speedLimitBps ? (
                <span className="text-emerald-400">
                  {t("details.active")}: {formatSpeed(item.speedLimitBps)}
                </span>
              ) : null}
              {limitError && <span className="text-red-400">{limitError}</span>}
            </div>
          )}

          {item.status === "completed" && (
            <div className="flex flex-wrap items-center gap-2 pt-0.5 text-[11px]">
              {item.sha256 ? (
                <div
                  className="inline-flex max-w-full items-center gap-2 rounded-md border px-2 py-1"
                  style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
                >
                  <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
                  <span className="font-mono text-[10px] text-emerald-300 truncate max-w-[340px]">
                    SHA-256: {item.sha256}
                  </span>
                  <button
                    type="button"
                    onClick={handleCopyHash}
                    title={t("details.copyHash")}
                    className="shrink-0 hover:text-white"
                    style={{ color: "var(--text-muted)" }}
                  >
                    {copied ? (
                      <Check className="h-3 w-3 text-emerald-400" />
                    ) : (
                      <Copy className="h-3 w-3" />
                    )}
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={handleVerify}
                  disabled={verifying}
                  className="inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-[11px] font-medium transition-colors hover:bg-white/5 disabled:opacity-50"
                  style={{
                    background: "var(--bg-app)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  {verifying ? (
                    <Loader2 className="h-3 w-3 animate-spin" />
                  ) : (
                    <ShieldCheck className="h-3 w-3 text-emerald-400" />
                  )}
                  {t("details.verifySha")}
                </button>
              )}
              {verifyError && (
                <span className="text-[11px] text-red-400">{verifyError}</span>
              )}
            </div>
          )}
        </div>

        <div
          className="shrink-0 rounded-lg border px-3 py-2"
          style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
        >
          <div className="mb-1 flex items-center justify-between gap-4 text-[10px]">
            <span style={{ color: "var(--text-muted)" }}>{t("details.instantSpeed")}</span>
            <span className="font-semibold tabular-nums" style={{ color: "var(--accent-hover)" }}>
              {formatSpeed(item.speedBps)}
            </span>
          </div>
          <svg width={w} height={h} className="block overflow-visible">
            <path d={areaPath} fill="rgba(99, 102, 241, 0.18)" />
            <polyline
              fill="none"
              stroke="var(--accent)"
              strokeWidth="2"
              strokeLinejoin="round"
              strokeLinecap="round"
              points={points}
            />
          </svg>
        </div>
      </div>
    </section>
  );
}
