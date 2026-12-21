import {
  AlertCircle,
  Archive,
  CheckCircle2,
  Download,
  File,
  FileText,
  Film,
  Image as ImageIcon,
  Layers,
  Music,
  Package,
  PauseCircle,
  Zap,
} from "lucide-react";
import type { DownloadItem, FileCategory, FilterKey } from "../types";
import { categoryLabel, formatSpeed } from "../utils";
import { t } from "../i18n";

interface SidebarProps {
  downloads: DownloadItem[];
  activeFilter: FilterKey;
  onSelectFilter: (filter: FilterKey) => void;
  totalSpeedBps: number;
  speedLimitBps: number;
}

const statusItems: { key: FilterKey; icon: typeof Layers }[] = [
  { key: "all", icon: Layers },
  { key: "downloading", icon: Download },
  { key: "completed", icon: CheckCircle2 },
  { key: "paused", icon: PauseCircle },
  { key: "error", icon: AlertCircle },
];

const categoryItems: { key: FileCategory; icon: typeof Film }[] = [
  { key: "video", icon: Film },
  { key: "audio", icon: Music },
  { key: "document", icon: FileText },
  { key: "archive", icon: Archive },
  { key: "program", icon: Package },
  { key: "image", icon: ImageIcon },
  { key: "other", icon: File },
];

export function Sidebar({
  downloads,
  activeFilter,
  onSelectFilter,
  totalSpeedBps,
  speedLimitBps,
}: SidebarProps) {
  const countFor = (filter: FilterKey) => {
    if (filter === "all") return downloads.length;
    if (filter.startsWith("cat:")) {
      const cat = filter.slice(4);
      return downloads.filter((d) => d.category === cat).length;
    }
    if (filter === "downloading") {
      return downloads.filter((d) => d.status === "downloading" || d.status === "queued").length;
    }
    return downloads.filter((d) => d.status === filter).length;
  };

  return (
    <aside
      className="flex h-full w-60 shrink-0 flex-col border-r"
      style={{ background: "var(--bg-sidebar)", borderColor: "var(--border-subtle)" }}
    >
      <div className="flex items-center gap-2.5 px-5 py-4">
        <div
          className="flex h-8 w-8 items-center justify-center rounded-lg text-white shadow-sm"
          style={{ background: "var(--accent)" }}
        >
          <Zap className="h-4.5 w-4.5 fill-current" />
        </div>
        <div>
          <div className="text-sm font-semibold tracking-tight">Velox</div>
          <div className="text-[11px]" style={{ color: "var(--text-muted)" }}>
            Download Manager
          </div>
        </div>
      </div>

      <nav className="flex-1 overflow-y-auto px-3 py-2">
        <div
          className="mb-1.5 px-2 text-[10px] font-semibold uppercase tracking-wider"
          style={{ color: "var(--text-muted)" }}
        >
          {t("sidebar.status")}
        </div>
        <div className="space-y-0.5">
          {statusItems.map(({ key, icon: Icon }) => {
            const active = activeFilter === key;
            const count = countFor(key);
            return (
              <button
                key={key}
                type="button"
                onClick={() => onSelectFilter(key)}
                className="flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-left text-[13px] transition-colors"
                style={{
                  background: active ? "var(--accent-soft)" : "transparent",
                  color: active ? "var(--accent-hover)" : "var(--text-secondary)",
                  fontWeight: active ? 600 : 500,
                }}
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="h-4 w-4" />
                  {t(`sidebar.${key}`)}
                </span>
                {count > 0 && (
                  <span
                    className="rounded-full px-1.5 py-0.5 text-[10px] tabular-nums"
                    style={{
                      background: active ? "rgba(99,102,241,0.22)" : "var(--bg-surface-hover)",
                      color: active ? "var(--accent-hover)" : "var(--text-muted)",
                    }}
                  >
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        <div
          className="mb-1.5 mt-6 px-2 text-[10px] font-semibold uppercase tracking-wider"
          style={{ color: "var(--text-muted)" }}
        >
          {t("sidebar.categories")}
        </div>
        <div className="space-y-0.5">
          {categoryItems.map(({ key, icon: Icon }) => {
            const filterKey: FilterKey = `cat:${key}`;
            const active = activeFilter === filterKey;
            const count = countFor(filterKey);
            return (
              <button
                key={key}
                type="button"
                onClick={() => onSelectFilter(filterKey)}
                className="flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[13px] transition-colors"
                style={{
                  background: active ? "var(--accent-soft)" : "transparent",
                  color: active ? "var(--accent-hover)" : "var(--text-secondary)",
                  fontWeight: active ? 600 : 500,
                }}
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="h-4 w-4" />
                  {categoryLabel(key)}
                </span>
                {count > 0 && (
                  <span
                    className="text-[11px] tabular-nums"
                    style={{ color: "var(--text-muted)" }}
                  >
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </nav>

      <div
        className="border-t px-4 py-3.5"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center justify-between text-[11px]">
          <span style={{ color: "var(--text-muted)" }}>{t("sidebar.totalSpeed")}</span>
          <span className="font-semibold tabular-nums" style={{ color: "var(--text-primary)" }}>
            {totalSpeedBps > 0 ? formatSpeed(totalSpeedBps) : "0 B/s"}
          </span>
        </div>
        <div className="mt-1 flex items-center justify-between text-[11px]">
          <span style={{ color: "var(--text-muted)" }}>{t("sidebar.speedLimit")}</span>
          <span className="tabular-nums" style={{ color: "var(--text-secondary)" }}>
            {speedLimitBps > 0 ? formatSpeed(speedLimitBps) : t("sidebar.unlimited")}
          </span>
        </div>
      </div>
    </aside>
  );
}
