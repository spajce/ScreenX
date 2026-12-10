import { describe, expect, it } from "vitest";
import {
  buildSnapLines,
  clampSelection,
  initialSelection,
  MIN_SIZE,
  moveSelection,
  normalizeSelection,
  resizeSelection,
  selectionLabel,
  snapSelection,
  toPhysical,
  windowAt,
} from "./geometry";
import type { MonitorInfo, WindowPayload } from "../../lib/types";

const bounds = { width: 1440, height: 900 };

function windowAtRect(
  x: number,
  y: number,
  width: number,
  height: number,
  z = 1,
): WindowPayload {
  return { id: z, appName: "App", title: "Window", x, y, width, height, z };
}

describe("selection geometry", () => {
  it("normalizes a drag in any direction", () => {
    expect(normalizeSelection({ x: 40, y: 60 }, { x: 10, y: 20 })).toEqual({
      x: 10,
      y: 20,
      width: 30,
      height: 40,
    });
  });

  it("clamps a selection to the monitor", () => {
    expect(clampSelection({ x: 1400, y: -10, width: 200, height: 40 }, bounds)).toEqual({
      x: 1400,
      y: 0,
      width: 40,
      height: 40,
    });
  });

  it("snaps the nearest edge and leaves distant edges alone", () => {
    const lines = { xs: [100, 300, 640], ys: [100] };
    expect(snapSelection({ x: 96, y: 400, width: 100, height: 50 }, lines, bounds)).toEqual({
      x: 100,
      y: 400,
      width: 96,
      height: 50,
    });
  });

  it("snaps both edges when both are close", () => {
    const lines = { xs: [100, 220], ys: [] };
    expect(snapSelection({ x: 97, y: 10, width: 120, height: 40 }, lines, bounds)).toEqual({
      x: 100,
      y: 10,
      width: 120,
      height: 40,
    });
  });

  it("never produces a selection thinner than one pixel", () => {
    const lines = { xs: [100, 101], ys: [] };
    const snapped = snapSelection({ x: 100, y: 0, width: 1, height: 10 }, lines, bounds);
    expect(snapped.width).toBeGreaterThanOrEqual(1);
  });

  it("resizes from a corner while the opposite edge stays fixed", () => {
    const resized = resizeSelection({ x: 100, y: 100, width: 200, height: 100 }, "nw", 20, 10);
    expect(resized).toEqual({ x: 120, y: 110, width: 180, height: 90 });
  });

  it("enforces the minimum size while resizing", () => {
    const resized = resizeSelection({ x: 100, y: 100, width: 4, height: 4 }, "se", -50, -50);
    expect(resized.width).toBe(MIN_SIZE);
    expect(resized.height).toBe(MIN_SIZE);
  });

  it("moves without leaving the monitor", () => {
    expect(moveSelection({ x: 10, y: 10, width: 100, height: 50 }, -50, -50, bounds)).toEqual({
      x: 0,
      y: 0,
      width: 100,
      height: 50,
    });
  });

  it("scales logical units to image pixels", () => {
    expect(toPhysical({ x: 10, y: 20, width: 30, height: 40 }, 2, 2)).toEqual({
      x: 20,
      y: 40,
      width: 60,
      height: 80,
    });
    expect(toPhysical({ x: 0.4, y: 0.4, width: 0.2, height: 0.2 }, 2, 2)).toEqual({
      x: 1,
      y: 1,
      width: 1,
      height: 1,
    });
  });

  it("labels physical dimensions", () => {
    expect(selectionLabel({ x: 0, y: 0, width: 100, height: 50 }, 2, 2)).toBe("200 × 100");
  });

  it("builds snap lines from monitor and window edges plus centers", () => {
    const lines = buildSnapLines([windowAtRect(100, 50, 200, 100)], bounds);
    expect(lines.xs).toEqual([0, 100, 200, 300, 720, 1440]);
    expect(lines.ys).toEqual([0, 50, 100, 150, 450, 900]);
  });

  it("picks the topmost window under the pointer and clips it", () => {
    const windows = [
      windowAtRect(0, 0, 1440, 900, 1),
      windowAtRect(100, 100, 300, 200, 5),
      windowAtRect(2000, 0, 100, 100, 9),
    ];
    expect(windowAt({ x: 150, y: 150 }, windows, bounds)).toEqual({
      x: 100,
      y: 100,
      width: 300,
      height: 200,
    });
    expect(windowAt({ x: 3000, y: 10 }, windows, bounds)).toBeNull();
  });
});

describe("initialSelection", () => {
  const monitor: MonitorInfo = {
    id: 1,
    name: "Display",
    x: 0,
    y: 0,
    width: 1440,
    height: 900,
    scaleFactor: 2,
    isPrimary: true,
  };
  const lastRect = { x: 100, y: 80, width: 400, height: 300 };

  it("starts region captures empty, even when a last rectangle exists", () => {
    expect(initialSelection({ mode: "region", monitor, lastRect }, false)).toBeNull();
  });

  it("clamps the previous rectangle for last-region captures", () => {
    expect(initialSelection({ mode: "last", monitor, lastRect }, false)).toMatchObject(lastRect);
    const huge = { x: -50, y: -20, width: 2000, height: 1200 };
    expect(initialSelection({ mode: "last", monitor, lastRect: huge }, false)).toEqual({
      x: 0,
      y: 0,
      width: 1440,
      height: 900,
    });
  });

  it("selects the whole monitor for monitor captures", () => {
    expect(initialSelection({ mode: "monitor", monitor, lastRect: null }, false)).toEqual({
      x: 0,
      y: 0,
      width: 1440,
      height: 900,
    });
  });

  it("keeps the demo rectangle before the user touches it", () => {
    expect(initialSelection({ mode: "region", monitor, lastRect: null }, true)).toEqual({
      x: 259,
      y: 198,
      width: 720,
      height: 378,
    });
  });
});
