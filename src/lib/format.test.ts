import { describe, expect, it } from "vitest";
import {
  fileName,
  formatBytes,
  formatClock,
  formatDimensions,
  formatDuration,
  relativeTime,
} from "./format";

describe("formatBytes", () => {
  it("uses binary units", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(999)).toBe("999 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1_468_006)).toBe("1.4 MB");
    expect(formatBytes(1024 ** 3)).toBe("1.0 GB");
  });

  it("drops the decimal for three-digit values", () => {
    expect(formatBytes(150 * 1024)).toBe("150 KB");
  });
});

describe("relativeTime", () => {
  const now = Date.UTC(2026, 11, 10, 12, 0, 0);

  it("collapses the recent past", () => {
    expect(relativeTime(now - 5_000, now)).toBe("just now");
    expect(relativeTime(now - 3 * 60_000, now)).toBe("3 min ago");
    expect(relativeTime(now - 2 * 3_600_000, now)).toBe("2 h ago");
  });

  it("switches to dates past a day", () => {
    expect(relativeTime(now - 30 * 3_600_000, now)).toBe("yesterday");
    expect(relativeTime(Date.UTC(2026, 11, 2, 12, 0, 0), now)).toBe("Dec 2");
    expect(relativeTime(Date.UTC(2025, 4, 5, 12, 0, 0), now)).toBe("May 5, 2025");
  });
});

describe("dimensions and duration", () => {
  it("renders a multiplication sign", () => {
    expect(formatDimensions(1440, 900)).toBe("1440 × 900");
    expect(formatDimensions(null, 900)).toBe("—");
  });

  it("formats durations", () => {
    expect(formatDuration(7_000)).toBe("0:07");
    expect(formatDuration(83_000)).toBe("1:23");
    expect(formatDuration(3_723_000)).toBe("1:02:03");
    expect(formatDuration(null)).toBe("—");
  });
});

describe("fileName", () => {
  it("handles both separators", () => {
    expect(fileName("/Users/me/Pictures/ScreenX/a.png")).toBe("a.png");
    expect(fileName("C:\\Users\\me\\a.png")).toBe("a.png");
  });
});

describe("formatClock", () => {
  const now = new Date(2026, 11, 12, 18, 30).getTime();

  it("is just the time for today", () => {
    expect(formatClock(new Date(2026, 11, 12, 0, 13).getTime(), now)).toBe("00:13");
  });

  it("carries the date for another day", () => {
    expect(formatClock(new Date(2026, 11, 10, 9, 5).getTime(), now)).toBe("10 Dec, 09:05");
  });
});
