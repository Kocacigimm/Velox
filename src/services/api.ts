import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type {
  AppSettings,
  DebridUserInfo,
  DownloadItem,
  DownloadStats,
  MediaInfo,
  MediaProgressEvent,
  MediaToolsStatus,
  NewDownloadRequest,
  PlaylistInfo,
  ProbeResult,
  ProgressEvent,
  TorrentProgressEvent,
  TorrentFile,
  UnlockedLink,
} from "../types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const defaultMockSettings: AppSettings = {
  defaultDownloadDir: "Downloads/Velox",
  organizeByCategory: true,
  maxConcurrentDownloads: 3,
  defaultSegments: 8,
  speedLimitBps: 0,
  clipboardWatch: false,
  theme: "dark",
  alldebridApiKey: null,
  proxyUrl: null,
  schedule: {
    enabled: false,
    startTime: "02:00",
    stopTime: "08:00",
    scheduledSpeedLimitBps: null,
    shutdownOnComplete: false,
  },
};

export const api = {
  async probeUrl(url: string): Promise<ProbeResult> {
    if (!isTauriRuntime()) {
      const name = url.split("/").pop()?.split("?")[0] || "preview-file.zip";
      return {
        url,
        finalUrl: url,
        fileName: name,
        totalSize: 128 * 1024 * 1024,
        resumable: true,
        mimeType: "application/octet-stream",
        category: "archive",
      };
    }
    return invoke<ProbeResult>("probe_url", { url });
  },

  async addDownload(request: NewDownloadRequest): Promise<DownloadItem> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda gerçek indirme başlatılamaz. Tauri masaüstü uygulamasını çalıştırın.");
    }
    return invoke<DownloadItem>("add_download", { request });
  },

  async listDownloads(): Promise<DownloadItem[]> {
    if (!isTauriRuntime()) return [];
    return invoke<DownloadItem[]>("list_downloads");
  },

  async pauseDownload(id: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("pause_download", { id });
  },

  async resumeDownload(id: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("resume_download", { id });
  },

  async pauseAll(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("pause_all");
  },

  async resumeAll(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("resume_all");
  },

  async removeDownload(id: string, deleteFile: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("remove_download", { id, deleteFile });
  },

  async setDownloadSpeedLimit(id: string, limitBps: number): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("set_download_speed_limit", { id, limitBps });
  },

  async moveQueueItem(id: string, direction: -1 | 1): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>("move_queue_item", { id, direction });
  },

  async reorderQueueItem(id: string, targetId: string): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>("reorder_queue_item", { id, targetId });
  },

  async getDownloadStats(): Promise<DownloadStats> {
    if (!isTauriRuntime()) {
      return {
        total: 0,
        completed: 0,
        active: 0,
        queued: 0,
        paused: 0,
        error: 0,
        downloadedBytes: 0,
      };
    }
    return invoke<DownloadStats>("get_download_stats");
  },

  async getSettings(): Promise<AppSettings> {
    if (!isTauriRuntime()) return defaultMockSettings;
    return invoke<AppSettings>("get_settings");
  },

  async isFirstRun(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>("is_first_run");
  },

  async updateSettings(settings: AppSettings): Promise<AppSettings> {
    if (!isTauriRuntime()) return settings;
    return invoke<AppSettings>("update_settings", { settings });
  },

  async openFile(path: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("open_file", { path });
  },

  async revealInFolder(path: string): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("reveal_in_folder", { path });
  },

  async pickFolder(defaultPath?: string): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const selected = await openDialog({
      directory: true,
      multiple: false,
      defaultPath,
    });
    return typeof selected === "string" ? selected : null;
  },

  async onProgress(handler: (event: ProgressEvent) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<ProgressEvent>("velox://progress", (ev) => handler(ev.payload));
  },

  async checkMediaTools(): Promise<MediaToolsStatus> {
    if (!isTauriRuntime()) {
      return { ytdlpAvailable: false, ffmpegAvailable: false, ytdlpVersion: null };
    }
    return invoke<MediaToolsStatus>("check_media_tools");
  },

  async probeMedia(url: string): Promise<MediaInfo> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda yt-dlp çalıştırılamaz.");
    }
    return invoke<MediaInfo>("probe_media", { url });
  },

  async probePlaylist(url: string): Promise<PlaylistInfo> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda oynatma listesi alınamaz.");
    }
    return invoke<PlaylistInfo>("probe_playlist", { url });
  },

  async getAutostartEnabled(): Promise<boolean> {
    if (!isTauriRuntime()) return false;
    return invoke<boolean>("get_autostart_enabled");
  },

  async setAutostartEnabled(enabled: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("set_autostart_enabled", { enabled });
  },

  async downloadMedia(
    url: string,
    title: string,
    saveDir: string,
    formatId: string,
    audioOnly: boolean,
  ): Promise<string> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda medya indirilemez.");
    }
    return invoke<string>("download_media", { url, title, saveDir, formatId, audioOnly });
  },

  async onMediaProgress(
    handler: (event: MediaProgressEvent) => void,
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<MediaProgressEvent>("velox://media-progress", (ev) =>
      handler(ev.payload),
    );
  },

  async pickTorrentFile(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const selected = await openDialog({
      directory: false,
      multiple: false,
      filters: [{ name: "Torrent", extensions: ["torrent"] }],
    });
    return typeof selected === "string" ? selected : null;
  },

  async addTorrent(source: string, saveDir: string): Promise<string> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda torrent başlatılamaz.");
    }
    return invoke<string>("add_torrent", { source, saveDir });
  },

  async addMagnetDebrid(magnet: string, saveDir: string): Promise<string> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda AllDebrid kullanılamaz.");
    }
    return invoke<string>("add_magnet_debrid", { magnet, saveDir });
  },

  async onTorrentProgress(
    handler: (event: TorrentProgressEvent) => void,
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<TorrentProgressEvent>("velox://torrent-progress", (ev) =>
      handler(ev.payload),
    );
  },

  async getTorrentFiles(id: string): Promise<TorrentFile[]> {
    if (!isTauriRuntime()) return [];
    return invoke<TorrentFile[]>("get_torrent_files", { id });
  },

  async setTorrentFiles(id: string, files: number[]): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("set_torrent_files", { id, files });
  },

  async onBridgeAdded(
    handler: (item: DownloadItem) => void,
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<DownloadItem>("velox://bridge-added", (ev) =>
      handler(ev.payload),
    );
  },

  async verifySha256(id: string): Promise<string> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda SHA-256 hesaplanamaz.");
    }
    return invoke<string>("verify_sha256", { id });
  },

  async setMiniMode(mini: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("set_mini_mode", { mini });
  },

  async unlockDebridLink(url: string): Promise<UnlockedLink> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda AllDebrid kullanılamaz.");
    }
    return invoke<UnlockedLink>("unlock_debrid_link", { url });
  },

  async validateDebridKey(
    provider: "alldebrid" | "realdebrid" | "premiumize",
    key: string,
  ): Promise<DebridUserInfo> {
    if (!isTauriRuntime()) {
      throw new Error("Önizleme modunda debrid kullanılamaz.");
    }
    return invoke<DebridUserInfo>("validate_debrid_key", { provider, key });
  },

  async checkForUpdates(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>("check_for_updates");
  },

  async openExtensionFolder(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string>("open_extension_folder");
  },

  async openLogFolder(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string>("open_log_folder");
  },

  async installUpdate(): Promise<void> {
    if (!isTauriRuntime()) return;
    return invoke("install_update");
  },
};
