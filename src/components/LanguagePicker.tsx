import { Zap } from "lucide-react";
import { LANGUAGES } from "../i18n";

interface LanguagePickerProps {
  onSelect: (code: string) => void;
}

/// Shown on first launch (and by the installer flow) to pick the UI language.
export function LanguagePicker({ onSelect }: LanguagePickerProps) {
  return (
    <div
      className="flex h-full w-full items-center justify-center p-6"
      style={{ background: "var(--bg-app)" }}
    >
      <div
        className="w-full max-w-sm rounded-2xl border p-6 text-center shadow-2xl"
        style={{ background: "var(--bg-elevated)", borderColor: "var(--border-strong)" }}
      >
        <div
          className="mx-auto mb-3 flex h-11 w-11 items-center justify-center rounded-xl text-white"
          style={{ background: "var(--accent)" }}
        >
          <Zap className="h-5 w-5 fill-current" />
        </div>
        <h1 className="text-[16px] font-semibold">Velox</h1>
        <p className="mt-1 text-[12px]" style={{ color: "var(--text-muted)" }}>
          Dilini seç · Choose your language
        </p>
        <div className="mt-4 space-y-2">
          {LANGUAGES.map((lang) => (
            <button
              key={lang.code}
              type="button"
              onClick={() => onSelect(lang.code)}
              className="w-full rounded-lg border px-4 py-2.5 text-[13px] font-medium transition-colors hover:border-indigo-400"
              style={{
                background: "var(--bg-surface)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            >
              {lang.label}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
