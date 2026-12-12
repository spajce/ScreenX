import { afterEach, describe, expect, it, vi } from "vitest";

import {
  CAPTURE_ACCELERATOR,
  formatShortcut,
  osFamily,
  shortcutParts,
} from "./keys";

describe("shortcut labels", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });
  it("renders the capture shortcut as symbols on macOS", () => {
    expect(formatShortcut(CAPTURE_ACCELERATOR, "mac")).toBe("⌃⌥⌘3");
    expect(shortcutParts(CAPTURE_ACCELERATOR, "mac")).toEqual(["⌃", "⌥", "⌘", "3"]);
  });

  it("names the windows key on Windows", () => {
    expect(formatShortcut(CAPTURE_ACCELERATOR, "win")).toBe("Ctrl+Alt+Win+3");
    expect(shortcutParts(CAPTURE_ACCELERATOR, "win")).toEqual(["Ctrl", "Alt", "Win", "3"]);
  });

  it("names super on Linux", () => {
    expect(formatShortcut(CAPTURE_ACCELERATOR, "linux")).toBe("Ctrl+Alt+Super+3");
  });

  it("formats single modifiers used by the editor", () => {
    expect(formatShortcut("CommandOrControl+Z", "mac")).toBe("⌘Z");
    expect(formatShortcut("CommandOrControl+Shift+Z", "mac")).toBe("⌘⇧Z");
    expect(formatShortcut("CommandOrControl+Z", "win")).toBe("Ctrl+Z");
    expect(formatShortcut("CommandOrControl+S", "win")).toBe("Ctrl+S");
    expect(formatShortcut("Command+Z", "win")).toBe("Win+Z");
  });

  it("keeps unknown keys readable", () => {
    expect(formatShortcut("Control+Alt+F12", "win")).toBe("Ctrl+Alt+F12");
    expect(shortcutParts("Escape", "mac")).toEqual(["ESCAPE"]);
  });

  it("detects the family from the user agent", () => {
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5)" });
    expect(osFamily()).toBe("mac");
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" });
    expect(osFamily()).toBe("win");
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (X11; Linux x86_64)" });
    expect(osFamily()).toBe("linux");
  });
});
