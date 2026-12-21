import {
  BarChart3,
  Film,
  ListPlus,
  Magnet,
  Minimize2,
  Moon,
  Pause,
  Play,
  Plus,
  Search,
  Settings,
  Sun,
} from "lucide-react";
import { t } from "../i18n";

interface ToolbarProps {
  searchQuery: string;
  onSearchChange: (q: string) => void;
  onAddClick: () => void;
  onBatchClick: () => void;
  onMediaClick: () => void;
  onTorrentClick: () => void;
  onStatsClick: () => void;
  onToggleMini: () => void;
  onPauseAll: () => void;
  onResumeAll: () => void;
  onSettingsClick: () => void;
  theme: "dark" | "light";
  onToggleTheme: () => void;
  hasActiveDownloads: boolean;
  hasPausedDownloads: boolean;
}

export function Toolbar({
  searchQuery,
  onSearchChange,
  onAddClick,
  onBatchClick,
  onMediaClick,
  onTorrentClick,
  onStatsClick,
  onToggleMini,
  onPauseAll,
  onResumeAll,
  onSettingsClick,
  theme,
  onToggleTheme,
  hasActiveDownloads,
  hasPausedDownloads,
}: ToolbarProps) {
  return (
    <header
      className="flex h-14 min-w-0 shrink-0 items-center justify-between gap-2 overflow-hidden border-b px-3 sm:px-4"
      style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
    >
      <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
        <button
          type="button"
          onClick={onAddClick}
          className="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg px-3 text-[13px] font-medium text-white shadow-sm transition-opacity hover:opacity-90"
          style={{ background: "var(--accent)" }}
        >
          <Plus className="h-4 w-4 shrink-0" />
          <span className="hidden sm:inline">{t("toolbar.newDownload")}</span>
          <span className="sm:hidden">{t("toolbar.new")}</span>
        </button>

        <button
          type="button"
          onClick={onBatchClick}
          title={t("toolbar.batch.title")}
          className="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg border px-2.5 text-[12px] font-medium transition-colors hover:bg-white/5"
          style={{
            borderColor: "var(--border-subtle)",
            background: "var(--bg-surface)",
            color: "var(--text-primary)",
          }}
        >
          <ListPlus className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
          <span className="hidden lg:inline">{t("toolbar.batch")}</span>
        </button>

        <button
          type="button"
          onClick={onMediaClick}
          title={t("toolbar.media.title")}
          className="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg border px-2.5 text-[12px] font-medium transition-colors hover:bg-white/5"
          style={{
            borderColor: "var(--border-subtle)",
            background: "var(--bg-surface)",
            color: "var(--text-primary)",
          }}
        >
          <Film className="h-3.5 w-3.5 shrink-0 text-violet-400" />
          <span className="hidden md:inline">{t("toolbar.media")}</span>
        </button>

        <button
          type="button"
          onClick={onTorrentClick}
          title={t("toolbar.torrent.title")}
          className="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg border px-2.5 text-[12px] font-medium transition-colors hover:bg-white/5"
          style={{
            borderColor: "var(--border-subtle)",
            background: "var(--bg-surface)",
            color: "var(--text-primary)",
          }}
        >
          <Magnet className="h-3.5 w-3.5 shrink-0 text-amber-400" />
          <span className="hidden xl:inline">{t("toolbar.torrent")}</span>
        </button>

        <div
          className="mx-0.5 hidden h-5 w-px shrink-0 sm:block"
          style={{ background: "var(--border-subtle)" }}
        />

        <button
          type="button"
          onClick={onResumeAll}
          disabled={!hasPausedDownloads}
          title={t("toolbar.resumeAll")}
          className="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg border px-2.5 text-[12px] font-medium transition-colors disabled:opacity-40"
          style={{
            borderColor: "var(--border-subtle)",
            background: "var(--bg-surface)",
            color: "var(--text-secondary)",
          }}
        >
          <Play className="h-3.5 w-3.5 shrink-0" />
          <span className="hidden xl:inline">{t("toolbar.resume")}</span>
        </button>

        <button
          type="button"
          onClick={onPauseAll}
          disabled={!hasActiveDownloads}
          title={t("toolbar.pauseAll")}
          className="inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg border px-2.5 text-[12px] font-medium transition-colors disabled:opacity-40"
          style={{
            borderColor: "var(--border-subtle)",
            background: "var(--bg-surface)",
            color: "var(--text-secondary)",
          }}
        >
          <Pause className="h-3.5 w-3.5 shrink-0" />
          <span className="hidden xl:inline">{t("toolbar.pause")}</span>
        </button>
      </div>

      <div className="flex min-w-0 flex-1 items-center justify-end gap-1.5 sm:gap-2">
        <div
          className="hidden h-8 min-w-[100px] max-w-52 flex-1 items-center gap-2 rounded-lg border px-2.5 sm:flex"
          style={{
            background: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <Search className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--text-muted)" }} />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => onSearchChange(e.target.value)}
            placeholder={t("toolbar.search")}
            className="min-w-0 w-full bg-transparent text-[12px] outline-none placeholder:opacity-60"
            style={{ color: "var(--text-primary)" }}
          />
        </div>

        <button
          type="button"
          onClick={onStatsClick}
          title={t("stats.title")}
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border transition-colors"
          style={{
            background: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          <BarChart3 className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          onClick={onToggleMini}
          title={t("toolbar.miniMode")}
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border transition-colors"
          style={{
            background: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          <Minimize2 className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          onClick={onToggleTheme}
          title={theme === "dark" ? t("toolbar.lightTheme") : t("toolbar.darkTheme")}
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border transition-colors"
          style={{
            background: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          {theme === "dark" ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
        </button>

        <button
          type="button"
          onClick={onSettingsClick}
          title={t("toolbar.settings")}
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border transition-colors"
          style={{
            background: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          <Settings className="h-4 w-4" />
        </button>
      </div>
    </header>
  );
}
