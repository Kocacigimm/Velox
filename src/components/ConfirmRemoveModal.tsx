import { Trash2, X } from "lucide-react";
import { t } from "../i18n";

interface ConfirmRemoveModalProps {
  fileName: string;
  onCancel: () => void;
  onConfirm: (deleteFile: boolean) => void;
}

export function ConfirmRemoveModal({
  fileName,
  onCancel,
  onConfirm,
}: ConfirmRemoveModalProps) {
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs">
      <div
        className="w-full max-w-md rounded-2xl border p-5 shadow-2xl"
        style={{ background: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
      >
        <div className="mb-3 flex items-start justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-red-500/15 text-red-400">
              <Trash2 className="h-4.5 w-4.5" />
            </div>
            <h2 className="text-[15px] font-semibold">{t("confirmRemove.title")}</h2>
          </div>
          <button
            type="button"
            onClick={onCancel}
            className="rounded-lg p-1 hover:bg-white/10"
            style={{ color: "var(--text-muted)" }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <p className="text-[13px] leading-relaxed" style={{ color: "var(--text-secondary)" }}>
          <strong style={{ color: "var(--text-primary)" }}>{fileName}</strong>{" "}
          {t("confirmRemove.message")}
        </p>

        <div className="mt-5 flex flex-wrap items-center justify-end gap-2">
          <button
            type="button"
            onClick={onCancel}
            className="rounded-lg border px-3.5 py-2 text-[12px] font-medium"
            style={{
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            {t("confirmRemove.cancel")}
          </button>
          <button
            type="button"
            onClick={() => onConfirm(false)}
            className="rounded-lg border px-3.5 py-2 text-[12px] font-medium"
            style={{
              background: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          >
            {t("confirmRemove.keepFile")}
          </button>
          <button
            type="button"
            onClick={() => onConfirm(true)}
            className="rounded-lg bg-red-500 px-3.5 py-2 text-[12px] font-medium text-white hover:bg-red-600"
          >
            {t("confirmRemove.deleteFile")}
          </button>
        </div>
      </div>
    </div>
  );
}
