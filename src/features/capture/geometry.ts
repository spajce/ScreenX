import type { FramePayload, Rect, WindowPayload } from "../../lib/types";

export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";

export interface SnapLines {
  xs: number[];
  ys: number[];
}

export const MIN_SIZE = 2;

/**
 * The first selection for an overlay. Only `last` pre-fills: region, window and
 * fullscreen always start empty, otherwise every capture would reopen with the
 * previous rectangle already drawn.
 */
export function initialSelection(
  frame: Pick<FramePayload, "mode" | "monitor" | "lastRect">,
  demo: boolean,
): Rect | null {
  if (demo) {
    return {
      x: Math.round(frame.monitor.width * 0.18),
      y: Math.round(frame.monitor.height * 0.22),
      width: Math.round(frame.monitor.width * 0.5),
      height: Math.round(frame.monitor.height * 0.42),
    };
  }
  if (frame.mode === "monitor") {
    return { x: 0, y: 0, width: frame.monitor.width, height: frame.monitor.height };
  }
  if (frame.mode === "last" && frame.lastRect) {
    return clampSelection(frame.lastRect, {
      width: frame.monitor.width,
      height: frame.monitor.height,
    });
  }
  return null;
}
export const SNAP_THRESHOLD = 6;

export function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/** Normalizes two drag points into a positive rectangle. */
export function normalizeSelection(a: { x: number; y: number }, b: { x: number; y: number }): Rect {
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  return {
    x,
    y,
    width: Math.abs(a.x - b.x),
    height: Math.abs(a.y - b.y),
  };
}

export function clampSelection(selection: Rect, bounds: { width: number; height: number }): Rect {
  const x = clamp(selection.x, 0, Math.max(0, bounds.width - 1));
  const y = clamp(selection.y, 0, Math.max(0, bounds.height - 1));
  const width = clamp(selection.width, 0, bounds.width - x);
  const height = clamp(selection.height, 0, bounds.height - y);
  return { x, y, width, height };
}

/** Snaps the four edges to nearby window/monitor lines, then clamps. */
export function snapSelection(
  selection: Rect,
  lines: SnapLines,
  bounds: { width: number; height: number },
  threshold = SNAP_THRESHOLD,
): Rect {
  const left = snapEdge(selection.x, lines.xs, threshold);
  let right = snapEdge(selection.x + selection.width, lines.xs, threshold);
  const top = snapEdge(selection.y, lines.ys, threshold);
  let bottom = snapEdge(selection.y + selection.height, lines.ys, threshold);

  if (right - left < 1) right = left + 1;
  if (bottom - top < 1) bottom = top + 1;

  return clampSelection(
    { x: left, y: top, width: right - left, height: bottom - top },
    bounds,
  );
}

function snapEdge(value: number, candidates: number[], threshold: number): number {
  let best = value;
  let bestDistance = threshold + 1;
  for (const candidate of candidates) {
    const distance = Math.abs(candidate - value);
    if (distance <= threshold && distance < bestDistance) {
      best = candidate;
      bestDistance = distance;
    }
  }
  return best;
}

/** Resizes one edge or corner by a logical delta, keeping the opposite side fixed. */
export function resizeSelection(
  selection: Rect,
  handle: Handle,
  dx: number,
  dy: number,
  min = MIN_SIZE,
): Rect {
  let left = selection.x;
  let top = selection.y;
  let right = selection.x + selection.width;
  let bottom = selection.y + selection.height;

  if (handle.includes("w")) left = Math.min(left + dx, right - min);
  if (handle.includes("e")) right = Math.max(right + dx, left + min);
  if (handle.includes("n")) top = Math.min(top + dy, bottom - min);
  if (handle.includes("s")) bottom = Math.max(bottom + dy, top + min);

  return {
    x: left,
    y: top,
    width: Math.max(1, right - left),
    height: Math.max(1, bottom - top),
  };
}

export function moveSelection(
  selection: Rect,
  dx: number,
  dy: number,
  bounds: { width: number; height: number },
): Rect {
  return {
    ...selection,
    x: clamp(selection.x + dx, 0, Math.max(0, bounds.width - selection.width)),
    y: clamp(selection.y + dy, 0, Math.max(0, bounds.height - selection.height)),
  };
}

/** Lines a selection edge can snap to: every window and monitor edge plus centers. */
export function buildSnapLines(
  windows: WindowPayload[],
  bounds: { width: number; height: number },
): SnapLines {
  const xs = [0, bounds.width / 2, bounds.width];
  const ys = [0, bounds.height / 2, bounds.height];

  for (const window of windows) {
    const rect = clipToBounds(window, bounds);
    if (!rect) continue;
    xs.push(rect.x, rect.x + rect.width / 2, rect.x + rect.width);
    ys.push(rect.y, rect.y + rect.height / 2, rect.y + rect.height);
  }

  return {
    xs: unique(xs),
    ys: unique(ys),
  };
}

function unique(values: number[]): number[] {
  return [...new Set(values.map((value) => Math.round(value * 1000) / 1000))].sort(
    (a, b) => a - b,
  );
}

function clipToBounds(
  rect: { x: number; y: number; width: number; height: number },
  bounds: { width: number; height: number },
): Rect | null {
  const x = Math.max(0, rect.x);
  const y = Math.max(0, rect.y);
  const right = Math.min(bounds.width, rect.x + rect.width);
  const bottom = Math.min(bounds.height, rect.y + rect.height);
  if (right - x < 1 || bottom - y < 1) return null;
  return { x, y, width: right - x, height: bottom - y };
}

/** Topmost window containing the point, in logical overlay coordinates. */
export function windowAt(
  point: { x: number; y: number },
  windows: WindowPayload[],
  bounds: { width: number; height: number },
): Rect | null {
  let match: WindowPayload | null = null;
  for (const window of windows) {
    if (
      point.x >= window.x &&
      point.y >= window.y &&
      point.x < window.x + window.width &&
      point.y < window.y + window.height &&
      (match === null || window.z > match.z)
    ) {
      match = window;
    }
  }
  return match ? clipToBounds(match, bounds) : null;
}

/** Converts logical overlay units to image pixels for the frozen frame. */
export function toPhysical(
  selection: Rect,
  scaleX: number,
  scaleY: number,
): Rect {
  return {
    x: Math.round(selection.x * scaleX),
    y: Math.round(selection.y * scaleY),
    width: Math.max(1, Math.round(selection.width * scaleX)),
    height: Math.max(1, Math.round(selection.height * scaleY)),
  };
}

export function selectionLabel(
  selection: Rect,
  scaleX: number,
  scaleY: number,
): string {
  const physical = toPhysical(selection, scaleX, scaleY);
  return `${physical.width} × ${physical.height}`;
}
