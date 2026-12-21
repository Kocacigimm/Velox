import {
  Archive,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  File,
  FileText,
  Film,
  FolderOpen,
  Image as ImageIcon,
  Music,
  Package,
  Pause,
  Play,
  RotateCcw,
  Trash2,
} from "lucide-react";
import { t } from "../i18n";
import type { DownloadItem, FileCategory } from "../types";
import {
  formatBytes,
  formatEta,
  formatSpeed,
  localizeStoredError,
  progressPercent,
  statusLabel,
} from "../utils";

interface DownloadRowProps {
  item: DownloadItem;
  selected: boolean;
  onSelect: () => void;
  onPause: () => void;
  onResume: () => void;
  onOpenFile: () => void;
  onRevealFolder: () => void;
  onRemove: () => void;
  onMoveUp: () => void;
  onMoveDown: () => void;
  /// Called with the dragged id when another queued row is dropped on this one.
  onReorder: (draggedId: string) => void;
}

function CategoryIcon({ category }: { category: FileCategory }) {
  switch (category) {
    case "video":
      return <Film className="h-4.5 w-4.5 text-violet-400" />;
    case "audio":
      return <Music className="h-4.5 w-4.5 text-pink-400" />;
    case "document":
      return <FileText className="h-4.5 w-4.5 text-sky-400" />;
    case "archive":
      return <Archive className="h-4.5 w-4.5 text-amber-400" />;
    case "program":
      return <Package className="h-4.5 w-4.5 text-emerald-400" />;
    case "image":
      return <ImageIcon className="h-4.5 w-4.5 text-cyan-400" />;
    default:
      return <File className="h-4.5 w-4.5 text-slate-400" />;
  }
}

export function DownloadRow({
  item,
  selected,
  onSelect,
  onPause,
  onResume,
  onOpenFile,
  onRevealFolder,
  onRemove,
  onMoveUp,
  onMoveDown,
  onReorder,
}: DownloadRowProps) {
  const isQueued = item.status === "queued";
  const pct =
    item.status === "completed"
      ? 100
      : progressPercent(item.downloadedSize, item.totalSize);

  const barColor =
    item.status === "completed"
      ? "#10b981"
      : item.status === "error"
        ? "#ef4444"
        : item.status === "paused"
          ? "#64748b"
          : "var(--accent)";

  return (
    <div
      onClick={onSelect}
      draggable={isQueued}
      onDragStart={(e) => {
        if (!isQueued) return;
        e.dataTransfer.setData("application/x-velox-id", item.id);
        e.dataTransfer.effectAllowed = "move";
      }}
      onDragOver={(e) => {
        if (isQueued) {
          e.preventDefault();
          e.dataTransfer.dropEffect = "move";
        }
      }}
      onDrop={(e) => {
        if (!isQueued) return;
        const dragged = e.dataTransfer.getData("application/x-velox-id");
        if (dragged && dragged !== item.id) {
          e.preventDefault();
          onReorder(dragged);
        }
      }}
      className="group flex cursor-pointer items-center gap-3.5 rounded-xl border px-3.5 py-2.5 transition-colors"
      style={{
        background: selected ? "var(--accent-soft)" : "var(--bg-surface)",
        borderColor: selected ? "var(--accent)" : "var(--border-subtle)",
      }}
    >
      <div
        className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg"
        style={{ background: "var(--bg-app)" }}
      >
        <CategoryIcon category={item.category} />
      </div>

      <div className="min-w-0 flex-1">
        <div className="flex items-center justify-between gap-2">
          <div className="truncate text-[13px] font-medium" style={{ color: "var(--text-primary)" }}>
            {item.fileName}
          </div>
          <div className="flex shrink-0 items-center gap-2 text-[11px] tabular-nums">
            <span
              className="rounded px-1.5 py-0.5 text-[10px] font-medium"
              style={{
                background:
                  item.status === "completed"
                    ? "rgba(16,185,129,0.14)"
                    : item.status === "error"
                      ? "rgba(239,68,68,0.14)"
                      : "var(--bg-app)",
                color:
                  item.status === "completed"
                    ? "#10b981"
                    : item.status === "error"
                      ? "#f87171"
                      : "var(--text-secondary)",
              }}
            >
              {statusLabel(item.status)}
            </span>
          </div>
        </div>

        <div className="mt-1.5 h-1.5 w-full overflow-hidden rounded-full" style={{ background: "var(--bg-app)" }}>
          <div
            className="h-full rounded-full transition-all duration-200"
            style={{ width: `${pct}%`, background: barColor }}
          />
        </div>

        <div
          className="mt-1.5 flex items-center justify-between text-[11px] tabular-nums"
          style={{ color: "var(--text-muted)" }}
        >
          <span>
            {formatBytes(item.downloadedSize)}
            {item.totalSize != null ? ` / ${formatBytes(item.totalSize)}` : ""}
            {item.totalSize != null ? ` · %${pct.toFixed(1)}` : ""}
          </span>
          <div className="flex items-center gap-3">
            {item.status === "downloading" && (
              <>
                <span style={{ color: "var(--text-secondary)" }}>
                  {formatSpeed(item.speedBps)}
                </span>
                <span>{t("row.remaining")}: {formatEta(item.etaSeconds)}</span>
              </>
            )}
            {item.status === "error" && item.errorMessage && (
              <span className="max-w-60 truncate text-red-400">
                {localizeStoredError(item.errorMessage)}
              </span>
            )}
          </div>
        </div>
      </div>

      <div
        className="flex shrink-0 items-center gap-1"
        onClick={(e) => e.stopPropagation()}
      >
        {item.status === "queued" && (
          <>
            <button
              type="button"
              onClick={onMoveUp}
              title={t("row.moveUp")}
              className="flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-white/10"
              style={{ color: "var(--text-secondary)" }}
            >
              <ChevronUp className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={onMoveDown}
              title={t("row.moveDown")}
              className="flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-white/10"
              style={{ color: "var(--text-secondary)" }}
            >
              <ChevronDown className="h-3.5 w-3.5" />
            </button>
          </>
        )}
        {item.status === "downloading" || item.status === "queued" ? (
          <button
            type="button"
            onClick={onPause}
            title={t("row.pause")}
            className="flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-white/10"
            style={{ color: "var(--text-secondary)" }}
          >
            <Pause className="h-3.5 w-3.5" />
          </button>
        ) : item.status === "paused" || item.status === "error" ? (
          <button
            type="button"
            onClick={onResume}
            title={item.status === "error" ? t("row.retry") : t("row.resume")}
            className="flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-white/10"
            style={{ color: "var(--accent-hover)" }}
          >
            {item.status === "error" ? (
              <RotateCcw className="h-3.5 w-3.5" />
            ) : (
              <Play className="h-3.5 w-3.5" />
            )}
          </button>
        ) : (
          <button
            type="button"
            onClick={onOpenFile}
            title={t("row.openFile")}
            className="flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-white/10"
            style={{ color: "#10b981" }}
          >
            <ExternalLink className="h-3.5 w-3.5" />
          </button>
        )}

        <button
          type="button"
          onClick={onRevealFolder}
          title={t("row.revealFolder")}
          className="flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-white/10"
          style={{ color: "var(--text-secondary)" }}
        >
          <FolderOpen className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          onClick={onRemove}
          title={t("row.remove")}
          className="flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-red-500/15 hover:text-red-400"
          style={{ color: "var(--text-muted)" }}
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
