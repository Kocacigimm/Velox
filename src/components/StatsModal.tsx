import { useEffect, useState } from "react";
import { BarChart3, X } from "lucide-react";
import { api } from "../services/api";
import { t } from "../i18n";
import type { DownloadStats } from "../types";
import { formatBytes } from "../utils";

interface StatsModalProps {
  onClose: () => void;
}

export function StatsModal({ onClose }: StatsModalProps) {
  const [stats, setStats] = useState<DownloadStats | null>(null);

  useEffect(() => {
    api.getDownloadStats().then(setStats).catch(() => {});
  }, []);

  const cards = stats
    ? [
        { label: t("status.downloading"), value: stats.active, color: "var(--accent-hover)" },
        { label: t("status.queued"), value: stats.queued, color: "var(--text-secondary)" },
        { label: t("status.paused"), value: stats.paused, color: "#94a3b8" },
        { label: t("status.completed"), value: stats.completed, color: "#10b981" },
        { label: t("status.error"), value: stats.error, color: "#f87171" },
      ]
    : [];

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
      <div
        className="w-full max-w-md rounded-2xl border p-5 shadow-2xl"
        style={{ background: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
      >
        <div className="mb-4 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <BarChart3 className="h-4.5 w-4.5" style={{ color: "var(--accent-hover)" }} />
            <h2 className="text-[15px] font-semibold">{t("stats.title")}</h2>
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

        {stats && (
          <>
            <div
              className="mb-3 rounded-xl border px-4 py-3"
              style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
            >
              <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                {t("stats.downloadedBytes")}
              </div>
              <div className="text-[20px] font-semibold tabular-nums">
                {formatBytes(stats.downloadedBytes)}
              </div>
              <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                {t("stats.totalEntries")}: {stats.total}
              </div>
            </div>

            <div className="grid grid-cols-3 gap-2">
              {cards.map((card) => (
                <div
                  key={card.label}
                  className="rounded-lg border px-3 py-2"
                  style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
                >
                  <div className="text-[17px] font-semibold tabular-nums" style={{ color: card.color }}>
                    {card.value}
                  </div>
                  <div className="truncate text-[10px]" style={{ color: "var(--text-muted)" }}>
                    {card.label}
                  </div>
                </div>
              ))}
            </div>
          </>
        )}

        <div className="mt-5 flex justify-end">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border px-3.5 py-2 text-[12px] font-medium"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            {t("batch.close")}
          </button>
        </div>
      </div>
    </div>
  );
}
