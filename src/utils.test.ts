import { describe, expect, it } from "vitest";
import { formatBytes, formatEta, formatSpeed, progressPercent } from "./utils";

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
