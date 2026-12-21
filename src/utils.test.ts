import { describe, expect, it } from "vitest";
import { setLocale } from "./i18n";
import {
  formatBytes,
  formatEta,
  formatSpeed,
  localizeError,
  localizeStoredError,
  progressPercent,
} from "./utils";

describe("formatBytes", () => {
  it("formats common sizes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1024 * 1024)).toBe("1.0 MB");
    expect(formatBytes(10 * 1024 * 1024)).toBe("10.0 MB");
    expect(formatBytes(150 * 1024 * 1024)).toBe("150 MB");
  });

  it("handles missing or invalid input", () => {
    expect(formatBytes(null)).toBe("Bilinmiyor");
    expect(formatBytes(undefined)).toBe("Bilinmiyor");
    expect(formatBytes(-1)).toBe("Bilinmiyor");
    expect(formatBytes(Number.NaN)).toBe("Bilinmiyor");
  });
});

describe("formatSpeed", () => {
  it("adds a per-second suffix", () => {
    expect(formatSpeed(1024)).toBe("1.0 KB/s");
    expect(formatSpeed(0)).toBe("—");
  });
});

describe("formatEta", () => {
  it("formats seconds, minutes and hours", () => {
    expect(formatEta(0)).toBe("0 sn");
    expect(formatEta(45)).toBe("45 sn");
    expect(formatEta(65)).toBe("1 dk 5 sn");
    expect(formatEta(3700)).toBe("1 sa 1 dk");
    expect(formatEta(null)).toBe("—");
  });
});

describe("progressPercent", () => {
  it("clamps between 0 and 100", () => {
    expect(progressPercent(50, 100)).toBe(50);
    expect(progressPercent(200, 100)).toBe(100);
    expect(progressPercent(10, null)).toBe(0);
    expect(progressPercent(10, 0)).toBe(0);
  });
});

describe("localizeError", () => {
  it("translates known backend codes", () => {
    setLocale("en");
    expect(localizeError({ code: "http_status:404", message: "raw" })).toContain("HTTP 404");
    expect(localizeError({ code: "cancelled", message: "raw" })).toBe("Cancelled");
    setLocale("tr");
    expect(localizeError({ code: "cancelled", message: "raw" })).toBe("İptal edildi");
  });

  it("falls back to the raw message for unknown codes", () => {
    setLocale("tr");
    expect(
      localizeError({ code: "app", message: "Hız limiti bu indirme türü için desteklenmiyor." }),
    ).toBe("Hız limiti bu indirme türü için desteklenmiyor.");
  });

  it("handles plain errors and strings", () => {
    expect(localizeError(new Error("boom"))).toBe("boom");
    expect(localizeError("plain")).toBe("plain");
  });
});

describe("localizeStoredError", () => {
  it("localizes persisted messages with a code prefix", () => {
    setLocale("en");
    expect(localizeStoredError("[http_status:500] Unexpected HTTP status 500")).toContain(
      "HTTP 500",
    );
    expect(localizeStoredError("[cancelled] Download cancelled")).toBe("Cancelled");
  });

  it("keeps legacy messages without a prefix", () => {
    setLocale("tr");
    expect(localizeStoredError("eski türkçe mesaj")).toBe("eski türkçe mesaj");
    expect(localizeStoredError(null)).toBe("");
  });
});
