import { useState, type ChangeEvent } from "react";
import { FileUp, ListPlus, Loader2, X } from "lucide-react";
import { api } from "../services/api";
import { t } from "../i18n";

interface BatchAddModalProps {
  defaultSegments: number;
  onClose: () => void;
  onAdded: () => Promise<void>;
}

function extractUrls(text: string): string[] {
  const seen = new Set<string>();
  const urls: string[] = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (/^https?:\/\/\S+\.\S+/i.test(line) && !seen.has(line)) {
      seen.add(line);
      urls.push(line);
    }
  }
  return urls;
}

export function BatchAddModal({
  defaultSegments,
  onClose,
  onAdded,
}: BatchAddModalProps) {
  const [text, setText] = useState("");
  const [startImmediately, setStartImmediately] = useState(true);
  const [submitting, setSubmitting] = useState(false);
  const [status, setStatus] = useState<string | null>(null);

  const urls = extractUrls(text);

  const handleFileLoad = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const content = await file.text();
    setText((prev) => (prev.trim() ? `${prev.trim()}\n${content}` : content));
  };

  const handleSubmit = async () => {
    if (urls.length === 0) return;
    setSubmitting(true);
    let added = 0;
    let failed = 0;

    for (const url of urls) {
      try {
        await api.addDownload({
          url,
          segmentCount: defaultSegments,
          startImmediately,
        });
        added += 1;
        setStatus(`${t("batch.adding")}: ${added} / ${urls.length}`);
      } catch {
        failed += 1;
      }
    }

    await onAdded();
    setSubmitting(false);
    setStatus(
      failed > 0
        ? `${added} ${t("batch.added")}, ${failed} ${t("batch.failed")}.`
        : `${added} ${t("batch.queued")}.`,
    );
    if (failed === 0) {
      setTimeout(onClose, 600);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
      <div
        className="w-full max-w-lg rounded-2xl border p-5 shadow-2xl"
        style={{ background: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
      >
        <div className="mb-4 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <ListPlus className="h-4.5 w-4.5" style={{ color: "var(--accent-hover)" }} />
            <h2 className="text-[15px] font-semibold">{t("batch.title")}</h2>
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

        <div className="space-y-3">
          <div className="flex items-center justify-between text-[11px]">
            <span style={{ color: "var(--text-secondary)" }}>
              {t("batch.hint")} ({urls.length} {t("batch.validCount")})
            </span>
            <label
              className="inline-flex cursor-pointer items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium hover:bg-white/5"
              style={{ borderColor: "var(--border-subtle)", color: "var(--text-primary)" }}
            >
              <FileUp className="h-3 w-3" />
              {t("batch.loadTxt")}
              <input
                type="file"
                accept=".txt,text/plain"
                className="hidden"
                onChange={handleFileLoad}
              />
            </label>
          </div>

          <textarea
            rows={7}
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={"https://...\nhttps://...\nhttps://..."}
            className="w-full resize-none rounded-xl border p-3 font-mono text-[12px] outline-none focus:border-indigo-500"
            style={{
              background: "var(--bg-app)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          />

          <label className="flex cursor-pointer items-center justify-between text-[12px]">
            <span style={{ color: "var(--text-secondary)" }}>
              {t("batch.startNow")}
            </span>
            <input
              type="checkbox"
              checked={startImmediately}
              onChange={(e) => setStartImmediately(e.target.checked)}
              className="h-4 w-4 accent-indigo-500"
            />
          </label>

          {status && (
            <div
              className="rounded-lg border px-3 py-2 text-[12px]"
              style={{
                background: "var(--bg-app)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              {status}
            </div>
          )}
        </div>

        <div className="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border px-3.5 py-2 text-[12px] font-medium"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          >
            {t("batch.close")}
          </button>
          <button
            type="button"
            onClick={handleSubmit}
            disabled={submitting || urls.length === 0}
            className="inline-flex items-center gap-1.5 rounded-lg px-4 py-2 text-[12px] font-medium text-white disabled:opacity-50"
            style={{ background: "var(--accent)" }}
          >
            {submitting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
            {urls.length > 0 ? `${urls.length} ${t("batch.addLinks")}` : t("batch.add")}
          </button>
        </div>
      </div>
    </div>
  );
}
