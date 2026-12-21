export type DownloadStatus =
  | "queued"
  | "downloading"
  | "paused"
  | "completed"
  | "error";

export type FileCategory =
  | "video"
  | "audio"
  | "document"
  | "archive"
  | "program"
  | "image"
  | "other";

export interface DownloadSegment {
  index: number;
  startByte: number;
  endByte: number;
  downloadedBytes: number;
  done: boolean;
}

export interface DownloadItem {
  id: string;
  url: string;
  fileName: string;
  saveDir: string;
  fullPath: string;
  category: FileCategory;
  status: DownloadStatus;
  totalSize: number | null;
  downloadedSize: number;
  speedBps: number;
  etaSeconds: number | null;
  resumable: boolean;
  segmentCount: number;
  segments: DownloadSegment[];
  mimeType: string | null;
  errorMessage: string | null;
  createdAt: string;
  completedAt: string | null;
  customHeaders?: Record<string, string>;
  sha256?: string | null;
  speedLimitBps?: number;
}

export interface ProbeResult {
  url: string;
  finalUrl: string;
  fileName: string;
  totalSize: number | null;
  resumable: boolean;
  mimeType: string | null;
  category: FileCategory;
}

export interface NewDownloadRequest {
  url: string;
  fileName?: string;
  saveDir?: string;
  category?: FileCategory;
  segmentCount?: number;
  startImmediately?: boolean;
  customHeaders?: Record<string, string>;
  speedLimitBps?: number;
}

export interface ScheduleSettings {
  enabled: boolean;
  startTime: string;
  stopTime: string | null;
  scheduledSpeedLimitBps: number | null;
  shutdownOnComplete: boolean;
}

export interface AppSettings {
  defaultDownloadDir: string;
  organizeByCategory: boolean;
  maxConcurrentDownloads: number;
  defaultSegments: number;
  speedLimitBps: number;
  clipboardWatch: boolean;
  theme: "dark" | "light";
  autoExtractArchives?: boolean;
  schedule: ScheduleSettings;
  alldebridApiKey?: string | null;
  resumeQueuedOnStartup?: boolean;
  torrentSeedAfterComplete?: boolean;
  proxyUrl?: string | null;
  language?: string;
  notificationsEnabled?: boolean;
  torrentSeedRatioLimit?: number | null;
  debridProvider?: "alldebrid" | "realdebrid" | "premiumize";
  realdebridApiKey?: string | null;
  premiumizeApiKey?: string | null;
}

export interface ProgressEvent {
  id: string;
  downloadedSize: number;
  totalSize: number | null;
  speedBps: number;
  etaSeconds: number | null;
  status: DownloadStatus;
  segments: DownloadSegment[];
  errorMessage: string | null;
}

export interface MediaToolsStatus {
  ytdlpAvailable: boolean;
  ffmpegAvailable: boolean;
  ytdlpVersion: string | null;
}

export interface MediaFormat {
  formatId: string;
  label: string;
  ext: string;
  audioOnly: boolean;
  filesize: number | null;
}

export interface MediaInfo {
  url: string;
  title: string;
  durationSeconds: number | null;
  extractor: string | null;
  formats: MediaFormat[];
}

export interface PlaylistEntry {
  id: string;
  title: string;
  url: string;
  durationSeconds: number | null;
}

export interface PlaylistInfo {
  title: string;
  entries: PlaylistEntry[];
}

export interface TorrentProgressEvent {
  id: string;
  name: string;
  totalBytes: number;
  downloadedBytes: number;
  downloadSpeedBps: number;
  uploadSpeedBps: number;
  status: string;
  saveDir: string;
  errorMessage: string | null;
}

export interface TorrentFile {
  index: number;
  name: string;
  length: number;
  included: boolean;
}

export interface UnlockedLink {
  link: string;
  filename: string | null;
}

export interface DebridUserInfo {
  username: string;
  isPremium: boolean;
  premiumUntil: number | null;
}

export interface DownloadStats {
  total: number;
  completed: number;
  active: number;
  queued: number;
  paused: number;
  error: number;
  downloadedBytes: number;
}

/// Structured error returned by the backend commands.
export interface IpcError {
  code: string;
  message: string;
}

export interface MediaProgressEvent {
  id: string;
  title: string;
  percent: number;
  speedText: string | null;
  etaText: string | null;
  status: string;
  outputPath: string | null;
  errorMessage: string | null;
  downloadedBytes?: number;
  totalBytes?: number | null;
  speedBps?: number | null;
}

export type FilterKey =
  | "all"
  | "downloading"
  | "completed"
  | "paused"
  | "error"
  | `cat:${FileCategory}`;
