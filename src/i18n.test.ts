import { describe, expect, it } from "vitest";
import { dictionaries, LANGUAGES, setLocale, t } from "./i18n";

describe("i18n dictionaries", () => {
  it("every language has exactly the same keys as Turkish", () => {
    const base = Object.keys(dictionaries.tr).sort();
    for (const [code, dict] of Object.entries(dictionaries)) {
      expect(Object.keys(dict).sort(), `language ${code}`).toEqual(base);
    }
  });

  it("exposes a label for every dictionary in LANGUAGES", () => {
    expect(LANGUAGES.map((l) => l.code).sort()).toEqual(
      Object.keys(dictionaries).sort(),
    );
    for (const lang of LANGUAGES) {
      expect(lang.label.length).toBeGreaterThan(0);
    }
  });

  it("switches locale and falls back to Turkish for unknown ones", () => {
    setLocale("en");
    expect(t("settings.save")).toBe("Save");
    setLocale("xx");
    expect(t("settings.save")).toBe("Kaydet");
    setLocale("tr");
  });

  it("returns the key itself when it is missing everywhere", () => {
    setLocale("tr");
    expect(t("does.not.exist")).toBe("does.not.exist");
  });
});
