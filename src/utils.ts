import type { DownloadStatus, FileCategory, IpcError } from "./types";
import { t } from "./i18n";

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return "Bilinmiyor";
  if (bytes === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const idx = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const value = bytes / Math.pow(1024, idx);
  return `${value >= 100 || idx === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[idx]}`;
}

export function formatSpeed(bps: number): string {
  if (!bps || bps <= 0) return "—";
  return `${formatBytes(bps)}/s`;
}

export function formatEta(seconds: number | null | undefined): string {
  if (seconds == null || !Number.isFinite(seconds) || seconds < 0) return "—";
  if (seconds === 0) return "0 sn";
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  if (h > 0) return `${h} sa ${m} dk`;
  if (m > 0) return `${m} dk ${s} sn`;
  return `${s} sn`;
}

export function statusLabel(status: DownloadStatus): string {
  switch (status) {
    case "queued":
      return t("status.queued");
    case "downloading":
      return t("status.downloading");
    case "paused":
      return t("status.paused");
    case "completed":
      return t("status.completed");
    case "error":
      return t("status.error");
  }
}

export function categoryLabel(category: FileCategory): string {
  switch (category) {
    case "video":
      return t("category.video");
    case "audio":
      return t("category.audio");
    case "document":
      return t("category.document");
    case "archive":
      return t("category.archive");
    case "program":
      return t("category.program");
    case "image":
      return t("category.image");
    case "other":
      return t("category.other");
  }
}

export function progressPercent(downloaded: number, total: number | null): number {
  if (!total || total <= 0) return 0;
  return Math.min(100, Math.max(0, (downloaded / total) * 100));
}

export function debridProviderLabel(provider: string | undefined): string {
  switch (provider) {
    case "realdebrid":
      return "Real-Debrid";
    case "premiumize":
      return "Premiumize";
    default:
      return "AllDebrid";
  }
}

function toIpcError(err: unknown): IpcError {
  if (err && typeof err === "object" && "code" in err && "message" in err) {
    const candidate = err as { code?: unknown; message?: unknown };
    if (typeof candidate.code === "string" && typeof candidate.message === "string") {
      return { code: candidate.code, message: candidate.message };
    }
  }
  if (err instanceof Error) return { code: "app", message: err.message };
  return { code: "app", message: String(err) };
}

function translateCode(code: string): string | null {
  const [base, detail] = code.split(":");
  const key = `error.${base}`;
  const translated = t(key);
  if (translated !== key) {
    return detail ? `${translated} (HTTP ${detail})` : translated;
  }
  // Provider-specific codes fall back to their category translation.
  const group =
    base.startsWith("torrent") || base === "no_files_selected"
      ? "torrent"
      : base.startsWith("media")
        ? "media"
        : base.startsWith("debrid")
          ? "debrid"
          : null;
  return group ? t(`error.${group}`) : null;
}

/// Localizes an error coming from the backend, falling back to its raw message.
export function localizeError(err: unknown): string {
  const { code, message } = toIpcError(err);
  return translateCode(code) ?? message;
}

/// Localizes a persisted error message of the form "[code] message".
export function localizeStoredError(message: string | null): string {
  if (!message) return "";
  const match = /^\[([a-z0-9_]+(?::\d+)?)\]\s*([\s\S]*)$/.exec(message);
  if (!match) return message;
  return translateCode(match[1]) ?? match[2];
}
