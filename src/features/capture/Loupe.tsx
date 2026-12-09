import { convertFileSrc } from "@tauri-apps/api/core";
import type { FramePayload } from "../../lib/types";

interface LoupeProps {
  frame: FramePayload;
  cursor: { x: number; y: number };
  color: string | null;
  bounds: { width: number; height: number };
}

const WIDTH = 148;
const HEIGHT = 100;
const OFFSET = 24;

const HEX = /^#[0-9a-f]{6}$/i;

/**
 * Pixel magnifier: a CSS preview of the frozen frame plus the sampled color.
 * The zoom is relative to logical overlay pixels so it reads 1:1 on HiDPI.
 */
export function Loupe({ frame, cursor, color, bounds }: LoupeProps) {
  const monitor = frame.monitor;
  const scale = frame.width / Math.max(1, monitor.width);
  const zoom = scale >= 2 ? 6 : 8;
  const left =
    cursor.x + OFFSET + WIDTH > bounds.width - 8
      ? Math.max(8, cursor.x - OFFSET - WIDTH)
      : cursor.x + OFFSET;
  const top =
    cursor.y + OFFSET + HEIGHT + 22 > bounds.height - 8
      ? Math.max(8, cursor.y - OFFSET - HEIGHT - 22)
      : cursor.y + OFFSET;

  const physical = {
    x: Math.floor(cursor.x * scale),
    y: Math.floor(cursor.y * scale),
  };

  return (
    <div
      className="pointer-events-none absolute z-40 select-none"
      style={{ left, top, width: WIDTH }}
      aria-hidden
    >
      <div
        className="relative overflow-hidden rounded-lg border border-fg/25 bg-raised shadow-[0_10px_30px_rgba(0,0,0,0.45)]"
        style={{
          width: WIDTH,
          height: HEIGHT,
          backgroundImage: `url(${convertFileSrc(frame.path)})`,
          backgroundSize: `${(frame.width * zoom) / scale}px ${(frame.height * zoom) / scale}px`,
          backgroundPosition: `${WIDTH / 2 - cursor.x * zoom}px ${HEIGHT / 2 - cursor.y * zoom}px`,
          backgroundRepeat: "no-repeat",
          imageRendering: "pixelated",
        }}
      >
        <span className="absolute left-1/2 top-0 h-full w-px -translate-x-1/2 bg-accent/70" />
        <span className="absolute left-0 top-1/2 h-px w-full -translate-y-1/2 bg-accent/70" />
        <span className="absolute inset-0 ring-1 ring-inset ring-black/20" />
      </div>
      <div className="mt-1.5 flex items-center justify-between gap-2 rounded-md border border-line bg-surface/95 px-2 py-1 text-[10.5px] tabular-nums text-muted shadow-lg">
        <span>
          {physical.x}, {physical.y}
        </span>
        <span className="flex items-center gap-1.5 text-fg">
          <span
            className="inline-block size-2.5 rounded-[3px] border border-fg/30"
            style={{ backgroundColor: HEX.test(color ?? "") ? color ?? undefined : "transparent" }}
          />
          {color ?? "—"}
        </span>
      </div>
    </div>
  );
}
