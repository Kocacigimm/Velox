import { useEffect, useState } from "react";
import { Clock, FolderOpen, Settings, X } from "lucide-react";
import { api } from "../services/api";
import { LANGUAGES, t } from "../i18n";
import { localizeError } from "../utils";
import type { AppSettings } from "../types";

interface SettingsModalProps {
  settings: AppSettings;
  onClose: () => void;
  onSave: (settings: AppSettings) => Promise<void>;
}

type TabKey = "general" | "scheduler";

export function SettingsModal({ settings, onClose, onSave }: SettingsModalProps) {
  const [tab, setTab] = useState<TabKey>("general");
  const [draft, setDraft] = useState<AppSettings>({
    ...settings,
    schedule: settings.schedule ?? {
      enabled: false,
      startTime: "02:00",
      stopTime: "08:00",
      scheduledSpeedLimitBps: null,
      shutdownOnComplete: false,
    },
  });
  const [speedLimitKbps, setSpeedLimitKbps] = useState(
    Math.round(settings.speedLimitBps / 1024),
  );
  const [schedLimitKbps, setSchedLimitKbps] = useState<string>(
    draft.schedule.scheduledSpeedLimitBps != null
      ? String(Math.round(draft.schedule.scheduledSpeedLimitBps / 1024))
      : "",
  );
  const [saving, setSaving] = useState(false);
  const [autostart, setAutostart] = useState(false);
  const [updateStatus, setUpdateStatus] = useState<string | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [availableUpdate, setAvailableUpdate] = useState<string | null>(null);
  const [extensionDir, setExtensionDir] = useState<string | null>(null);

  useEffect(() => {
    api.getAutostartEnabled().then(setAutostart).catch(() => {});
  }, []);

  const handleCheckUpdates = async () => {
    setCheckingUpdate(true);
    setUpdateStatus(null);
    setAvailableUpdate(null);
    try {
      const version = await api.checkForUpdates();
      if (version) {
        setAvailableUpdate(version);
        setUpdateStatus(`${t("settings.updateAvailable")}: v${version}`);
      } else {
        setUpdateStatus(t("settings.upToDate"));
      }
    } catch (err) {
      setUpdateStatus(
        `${t("settings.updateCheckFailed")}: ${localizeError(err)}`,
      );
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    setUpdateStatus(t("settings.updateDownloading"));
    try {
      await api.installUpdate();
      setUpdateStatus(t("settings.updateInstalled"));
    } catch (err) {
      setUpdateStatus(
        `${t("settings.updateInstallFailed")}: ${localizeError(err)}`,
      );
    }
  };

  const handleOpenExtensionFolder = async () => {
    try {
      const dir = await api.openExtensionFolder();
      if (dir) setExtensionDir(dir);
    } catch (err) {
      setExtensionDir(localizeError(err));
    }
  };

  const [logDir, setLogDir] = useState<string | null>(null);
  const handleOpenLogFolder = async () => {
    try {
      const dir = await api.openLogFolder();
      if (dir) setLogDir(dir);
    } catch (err) {
      setLogDir(localizeError(err));
    }
  };

  const handlePickFolder = async () => {
    const picked = await api.pickFolder(draft.defaultDownloadDir);
    if (picked) setDraft((prev) => ({ ...prev, defaultDownloadDir: picked }));
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      const parsedSchedLimit =
        schedLimitKbps.trim() === ""
          ? null
          : Math.max(0, Number(schedLimitKbps) || 0) * 1024;
      await onSave({
        ...draft,
        speedLimitBps: Math.max(0, speedLimitKbps) * 1024,
        schedule: {
          ...draft.schedule,
          scheduledSpeedLimitBps: parsedSchedLimit,
        },
      });
      await api.setAutostartEnabled(autostart).catch(() => {});
      onClose();
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
      <div
        className="flex max-h-[85vh] w-full max-w-md flex-col rounded-2xl border p-5 shadow-2xl"
        style={{ background: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
      >
        <div className="mb-4 flex items-center justify-between">
          <h2 className="text-[15px] font-semibold">{t("settings.title")}</h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 hover:bg-white/10"
            style={{ color: "var(--text-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div
          className="mb-4 grid grid-cols-2 gap-1 rounded-xl border p-1"
          style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
        >
          <button
            type="button"
            onClick={() => setTab("general")}
            className="inline-flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-[12px] font-medium transition-colors"
            style={{
              background: tab === "general" ? "var(--bg-elevated)" : "transparent",
              color: tab === "general" ? "var(--text-primary)" : "var(--text-muted)",
            }}
          >
            <Settings className="h-3.5 w-3.5" />
            {t("settings.tab.general")}
          </button>
          <button
            type="button"
            onClick={() => setTab("scheduler")}
            className="inline-flex items-center justify-center gap-1.5 rounded-lg py-1.5 text-[12px] font-medium transition-colors"
            style={{
              background: tab === "scheduler" ? "var(--bg-elevated)" : "transparent",
              color: tab === "scheduler" ? "var(--text-primary)" : "var(--text-muted)",
            }}
          >
            <Clock className="h-3.5 w-3.5" />
            {t("settings.tab.scheduler")}
          </button>
        </div>

        {tab === "general" ? (
          <div className="min-h-0 space-y-4 overflow-y-auto pr-1 text-[13px]">
            <div>
              <label
                className="mb-1 block text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {t("settings.defaultDir")}
              </label>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={draft.defaultDownloadDir}
                  onChange={(e) =>
                    setDraft((prev) => ({ ...prev, defaultDownloadDir: e.target.value }))
                  }
                  className="flex-1 rounded-lg border px-3 py-2 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-app)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
                <button
                  type="button"
                  onClick={handlePickFolder}
                  className="rounded-lg border px-2.5 py-2"
                  style={{
                    background: "var(--bg-surface)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  <FolderOpen className="h-4 w-4" />
                </button>
              </div>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label
                  className="mb-1 block text-[11px] font-medium"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t("settings.maxConcurrent")}
                </label>
                <input
                  type="number"
                  min={1}
                  max={10}
                  value={draft.maxConcurrentDownloads}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      maxConcurrentDownloads: Number(e.target.value) || 1,
                    }))
                  }
                  className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-app)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
              </div>

              <div>
                <label
                  className="mb-1 block text-[11px] font-medium"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t("settings.defaultSegments")}
                </label>
                <input
                  type="number"
                  min={1}
                  max={32}
                  value={draft.defaultSegments}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      defaultSegments: Number(e.target.value) || 1,
                    }))
                  }
                  className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-app)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
              </div>
            </div>

            <div>
              <label
                className="mb-1 block text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {t("settings.speedLimit")}
              </label>
              <input
                type="number"
                min={0}
                step={128}
                value={speedLimitKbps}
                onChange={(e) => setSpeedLimitKbps(Number(e.target.value) || 0)}
                className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
            </div>

            <div>
              <label
                className="mb-1 block text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {t("settings.proxy")}
              </label>
              <input
                type="text"
                value={draft.proxyUrl ?? ""}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    proxyUrl: e.target.value.trim() || null,
                  }))
                }
                placeholder="örn: socks5://127.0.0.1:1080 veya http://proxy:8080"
                className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
              <p className="mt-1 text-[10px]" style={{ color: "var(--text-muted)" }}>
                {t("settings.proxy.hint")}
              </p>
            </div>

            <div>
              <label
                className="mb-1 block text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {t("settings.debridProvider")}
              </label>
              <select
                value={draft.debridProvider ?? "alldebrid"}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    debridProvider: e.target
                      .value as AppSettings["debridProvider"],
                  }))
                }
                className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              >
                <option value="alldebrid">AllDebrid</option>
                <option value="realdebrid">Real-Debrid</option>
                <option value="premiumize">Premiumize</option>
              </select>
            </div>

            {(
              [
                { label: t("settings.alldebridKey"), field: "alldebridApiKey" },
                { label: t("settings.realdebridKey"), field: "realdebridApiKey" },
                { label: t("settings.premiumizeKey"), field: "premiumizeApiKey" },
              ] as const
            ).map(({ label, field }) => (
              <div key={field}>
                <label
                  className="mb-1 block text-[11px] font-medium"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {label}
                </label>
                <input
                  type="password"
                  value={draft[field] ?? ""}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      [field]: e.target.value.trim() || null,
                    }))
                  }
                  placeholder={t("settings.alldebridKey.placeholder")}
                  className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-app)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
              </div>
            ))}
            <p className="-mt-2 text-[10px]" style={{ color: "var(--text-muted)" }}>
              {t("settings.alldebridKey.hint")}
            </p>

            <div>
              <label
                className="mb-1 block text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {t("settings.language")}
              </label>
              <select
                value={draft.language ?? "tr"}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    language: e.target.value as "tr" | "en",
                  }))
                }
                className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              >
                {LANGUAGES.map((lang) => (
                  <option key={lang.code} value={lang.code}>
                    {lang.label}
                  </option>
                ))}
              </select>
            </div>

            <label className="flex cursor-pointer items-center justify-between">
              <span className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                {t("settings.organize")}
              </span>
              <input
                type="checkbox"
                checked={draft.organizeByCategory}
                onChange={(e) =>
                  setDraft((prev) => ({ ...prev, organizeByCategory: e.target.checked }))
                }
                className="h-4 w-4 accent-indigo-500"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between">
              <span className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                {t("settings.clipboardWatch")}
              </span>
              <input
                type="checkbox"
                checked={draft.clipboardWatch}
                onChange={(e) =>
                  setDraft((prev) => ({ ...prev, clipboardWatch: e.target.checked }))
                }
                className="h-4 w-4 accent-indigo-500"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between">
              <span className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                {t("settings.notifications")}
              </span>
              <input
                type="checkbox"
                checked={draft.notificationsEnabled !== false}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    notificationsEnabled: e.target.checked,
                  }))
                }
                className="h-4 w-4 accent-indigo-500"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between">
              <span className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                {t("settings.autostart")}
              </span>
              <input
                type="checkbox"
                checked={autostart}
                onChange={(e) => setAutostart(e.target.checked)}
                className="h-4 w-4 accent-indigo-500"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between">
              <span className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                {t("settings.autoExtract")}
              </span>
              <input
                type="checkbox"
                checked={Boolean(draft.autoExtractArchives)}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    autoExtractArchives: e.target.checked,
                  }))
                }
                className="h-4 w-4 accent-indigo-500"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between">
              <span className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                {t("settings.resumeQueued")}
              </span>
              <input
                type="checkbox"
                checked={draft.resumeQueuedOnStartup !== false}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    resumeQueuedOnStartup: e.target.checked,
                  }))
                }
                className="h-4 w-4 accent-indigo-500"
              />
            </label>

            <label className="flex cursor-pointer items-center justify-between">
              <span className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                {t("settings.torrentSeed")}
              </span>
              <input
                type="checkbox"
                checked={Boolean(draft.torrentSeedAfterComplete)}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    torrentSeedAfterComplete: e.target.checked,
                  }))
                }
                className="h-4 w-4 accent-indigo-500"
              />
            </label>

            <div>
              <label
                className="mb-1 block text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {t("settings.torrentSeedRatio")}
              </label>
              <input
                type="number"
                min={0}
                step={0.1}
                value={draft.torrentSeedRatioLimit ?? ""}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    torrentSeedRatioLimit:
                      e.target.value.trim() === "" ? null : Number(e.target.value),
                  }))
                }
                className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
            </div>

            <div
              className="rounded-xl border p-3"
              style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[12px] font-medium" style={{ color: "var(--text-secondary)" }}>
                  {t("settings.updates")}
                </span>
                <button
                  type="button"
                  onClick={handleCheckUpdates}
                  disabled={checkingUpdate}
                  className="rounded-lg border px-2.5 py-1 text-[11px] font-medium disabled:opacity-50"
                  style={{
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-secondary)",
                  }}
                >
                  {checkingUpdate ? t("settings.checkingUpdates") : t("settings.checkUpdates")}
                </button>
              </div>
              {updateStatus && (
                <p className="mt-1.5 text-[11px]" style={{ color: "var(--text-muted)" }}>
                  {updateStatus}
                </p>
              )}
              {availableUpdate && (
                <button
                  type="button"
                  onClick={handleInstallUpdate}
                  className="mt-2 rounded-lg px-3 py-1.5 text-[11px] font-medium text-white"
                  style={{ background: "var(--accent)" }}
                >
                  v{availableUpdate} {t("settings.installUpdate")}
                </button>
              )}
            </div>

            <div
              className="rounded-xl border p-3"
              style={{ background: "var(--bg-app)", borderColor: "var(--border-subtle)" }}
            >
              <div
                className="mb-1 text-[12px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {t("settings.extension.title")}
              </div>
              <p className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                {t("settings.extension.hint")}
              </p>
              <ul
                className="mt-1 list-disc space-y-0.5 pl-4 text-[10px]"
                style={{ color: "var(--text-muted)" }}
              >
                <li>{t("settings.extension.chrome")}</li>
                <li>{t("settings.extension.firefox")}</li>
              </ul>
              <button
                type="button"
                onClick={handleOpenExtensionFolder}
                className="mt-2 rounded-lg border px-2.5 py-1 text-[11px] font-medium"
                style={{
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                {t("settings.extension.openFolder")}
              </button>
              {extensionDir && (
                <p className="mt-1 break-all text-[10px]" style={{ color: "var(--text-muted)" }}>
                  {extensionDir}
                </p>
              )}
            </div>

            <div>
              <button
                type="button"
                onClick={handleOpenLogFolder}
                className="rounded-lg border px-2.5 py-1 text-[11px] font-medium"
                style={{
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                {t("settings.openLogs")}
              </button>
              {logDir && (
                <p className="mt-1 break-all text-[10px]" style={{ color: "var(--text-muted)" }}>
                  {logDir}
                </p>
              )}
            </div>
          </div>
        ) : (
          <div className="min-h-0 space-y-4 overflow-y-auto pr-1 text-[13px]">
            <label className="flex cursor-pointer items-center justify-between">
              <span className="text-[12px] font-medium" style={{ color: "var(--text-primary)" }}>
                {t("settings.schedule.enable")}
              </span>
              <input
                type="checkbox"
                checked={draft.schedule.enabled}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    schedule: { ...prev.schedule, enabled: e.target.checked },
                  }))
                }
                className="h-4 w-4 accent-indigo-500"
              />
            </label>

            <div className="grid grid-cols-2 gap-3">
              <div>
                <label
                  className="mb-1 block text-[11px] font-medium"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t("settings.schedule.start")}
                </label>
                <input
                  type="time"
                  value={draft.schedule.startTime}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      schedule: { ...prev.schedule, startTime: e.target.value },
                    }))
                  }
                  className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-app)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
              </div>

              <div>
                <label
                  className="mb-1 block text-[11px] font-medium"
                  style={{ color: "var(--text-secondary)" }}
                >
                  {t("settings.schedule.stop")}
                </label>
                <input
                  type="time"
                  value={draft.schedule.stopTime ?? ""}
                  onChange={(e) =>
                    setDraft((prev) => ({
                      ...prev,
                      schedule: {
                        ...prev.schedule,
                        stopTime: e.target.value || null,
                      },
                    }))
                  }
                  className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                  style={{
                    background: "var(--bg-app)",
                    borderColor: "var(--border-subtle)",
                    color: "var(--text-primary)",
                  }}
                />
              </div>
            </div>

            <div>
              <label
                className="mb-1 block text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                {t("settings.schedule.limit")}
              </label>
              <input
                type="number"
                min={0}
                step={128}
                placeholder="Örn: 2048 (0 = limitsiz)"
                value={schedLimitKbps}
                onChange={(e) => setSchedLimitKbps(e.target.value)}
                className="w-full rounded-lg border px-3 py-2 text-[12px] outline-none"
                style={{
                  background: "var(--bg-app)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
            </div>

            <label className="flex cursor-pointer items-center justify-between gap-3">
              <div>
                <div className="text-[12px]" style={{ color: "var(--text-secondary)" }}>
                  {t("settings.schedule.shutdown")}
                </div>
                <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                  {t("settings.schedule.shutdownHint")}
                </div>
              </div>
              <input
                type="checkbox"
                checked={draft.schedule.shutdownOnComplete}
                onChange={(e) =>
                  setDraft((prev) => ({
                    ...prev,
                    schedule: {
                      ...prev.schedule,
                      shutdownOnComplete: e.target.checked,
                    },
                  }))
                }
                className="h-4 w-4 shrink-0 accent-indigo-500"
              />
            </label>
          </div>
        )}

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
            {t("settings.cancel")}
          </button>
          <button
            type="button"
            onClick={handleSave}
            disabled={saving}
            className="rounded-lg px-4 py-2 text-[12px] font-medium text-white disabled:opacity-50"
            style={{ background: "var(--accent)" }}
          >
            {t("settings.save")}
          </button>
        </div>
      </div>
    </div>
  );
}
