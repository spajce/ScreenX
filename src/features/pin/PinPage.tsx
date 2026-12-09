import { useCallback, useEffect, useRef, useState } from "react";
import { Check, Copy, X } from "lucide-react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api, AppError } from "../../lib/bridge";
import type { PinPayload } from "../../lib/types";

/**
 * A pinned capture: borderless, always on top, and sized to the image's logical
 * dimensions so it covers the same screen area it was captured from at 1×.
 */
export function PinPage({ captureId }: { captureId: string }) {
  const [pin, setPin] = useState<PinPayload | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const lastZoom = useRef(0);

  useEffect(() => {
    api
      .pinPayload(captureId)
      .then(setPin)
      .catch((err: AppError) => setError(err.message));
  }, [captureId]);

  const close = useCallback(() => {
    void api.pinClose(captureId).catch(() => undefined);
  }, [captureId]);

  const copy = useCallback(async () => {
    try {
      await api.pinCopy(captureId);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1200);
    } catch {
      // A failed copy leaves the pin usable; the toast-less window shows the icon reset.
    }
  }, [captureId]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
      if (event.metaKey && event.key.toLowerCase() === "c") {
        event.preventDefault();
        void copy();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [close, copy]);

  const onWheel = useCallback(
    (event: WheelEvent) => {
      event.preventDefault();
      const now = Date.now();
      if (now - lastZoom.current < 160) return;
      lastZoom.current = now;
      const factor = event.deltaY < 0 ? 1.12 : 0.9;
      void api.pinZoom(captureId, factor).catch(() => undefined);
    },
    [captureId],
  );

  useEffect(() => {
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => window.removeEventListener("wheel", onWheel);
  }, [onWheel]);

  if (error) {
    return (
      <div className="grid h-screen place-items-center bg-canvas px-6 text-center">
        <p className="max-w-80 text-[12.5px] leading-relaxed text-muted">{error}</p>
      </div>
    );
  }

  if (!pin) {
    return <div className="h-screen bg-canvas" />;
  }

  return (
    <div
      className="group relative h-screen w-screen overflow-hidden bg-canvas"
      data-tauri-drag-region
    >
      <img
        src={convertFileSrc(pin.imagePath)}
        alt={pin.fileName}
        className="h-full w-full select-none object-contain"
        draggable={false}
        data-tauri-drag-region
      />

      <div className="pointer-events-none absolute inset-0 rounded-[3px] ring-1 ring-white/10 ring-inset" />

      <div className="absolute top-1.5 right-1.5 flex items-center gap-0.5 rounded-md bg-black/55 p-0.5 opacity-0 backdrop-blur transition-opacity group-hover:opacity-100 group-focus-within:opacity-100">
        <button
          type="button"
          onClick={() => void copy()}
          aria-label={copied ? "Copied" : "Copy image"}
          title={copied ? "Copied" : "Copy image"}
          className="grid size-6 place-items-center rounded text-white/80 outline-none hover:bg-white/15 hover:text-white focus-visible:ring-1 focus-visible:ring-accent"
        >
          {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
        </button>
        <button
          type="button"
          onClick={close}
          aria-label="Close pin"
          title="Close"
          className="grid size-6 place-items-center rounded text-white/80 outline-none hover:bg-white/15 hover:text-white focus-visible:ring-1 focus-visible:ring-accent"
        >
          <X className="size-3.5" />
        </button>
      </div>
    </div>
  );
}
