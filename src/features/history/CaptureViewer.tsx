import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import clsx from "clsx";
import { Check, Copy, Film, Image as ImageIcon, Pencil, Pin, RotateCcw, Scissors, Trash2, X, ZoomIn, ZoomOut } from "lucide-react";
import { api, inTauri } from "../../lib/bridge";
import { fileName, formatBytes, formatDimensions, formatDuration } from "../../lib/format";
import type { CaptureSummary } from "../../lib/types";
import { Button } from "../../components/ui/Button";
import { Kbd } from "../../components/ui/Kbd";

/** In-app viewer for an image or a recording. Never shells out to the OS. */
export function CaptureViewer({
  item,
  onClose,
  onOpenEditor,
}: {
  item: CaptureSummary;
  onClose: () => void;
  onOpenEditor?: (id: string) => void;
}) {
  const dialogRef = useRef<HTMLDivElement>(null);
  const mediaRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{ x: number; y: number; left: number; top: number } | null>(null);
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [copied, setCopied] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [failed, setFailed] = useState(false);
  const [assetPath, setAssetPath] = useState<string | null>(null);
  const [durationMs, setDurationMs] = useState<number | null>(null);
  const [videoSize, setVideoSize] = useState<{ width: number; height: number } | null>(null);

  const isRecording = item.kind === "gif" || item.kind === "video";
  const desktop = inTauri();
  const src = assetPath ? convertFileSrc(assetPath) : desktop ? "" : item.path;

  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;
    api
      .previewAsset(item.id)
      .then((asset) => {
        if (!cancelled) setAssetPath(asset.path);
      })
      .catch(() => {
        if (!cancelled) setFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [desktop, item.id]);

  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    const key = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
        return;
      }
      if (isRecording) return;
      if (event.key === "+" || event.key === "=") {
        event.preventDefault();
        setZoom((value) => Math.min(4, value + 0.25));
      } else if (event.key === "-" || event.key === "_") {
        event.preventDefault();
        setZoom((value) => Math.max(1, value - 0.25));
      } else if (event.key === "0") {
        event.preventDefault();
        setZoom(1);
        setPan({ x: 0, y: 0 });
      }
    };
    window.addEventListener("keydown", key);
    return () => {
      window.removeEventListener("keydown", key);
      previous?.focus();
    };
  }, [onClose, isRecording]);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1400);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const clampZoom = useCallback((value: number) => Math.min(4, Math.max(1, Number(value.toFixed(2)))), []);

  function resetView() {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  }

  function trapFocus(event: React.KeyboardEvent<HTMLDivElement>) {
    if (event.key !== "Tab") return;
    const nodes = dialogRef.current?.querySelectorAll<HTMLElement>(
      'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
    );
    if (!nodes || nodes.length === 0) return;
    const first = nodes[0];
    const last = nodes[nodes.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  async function copyPath() {
    try {
      await navigator.clipboard.writeText(item.path);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  }

  async function remove() {
    if (!confirmDelete) {
      setConfirmDelete(true);
      window.setTimeout(() => setConfirmDelete(false), 3000);
      return;
    }
    await api.deleteCapture(item.id);
    onClose();
  }

  const shownWidth = videoSize?.width ?? item.width;
  const shownHeight = videoSize?.height ?? item.height;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`Preview ${fileName(item.path)}`}
      ref={dialogRef}
      onKeyDown={trapFocus}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
      className="fixed inset-0 z-50 flex items-center justify-center bg-canvas/85 p-6 backdrop-blur-sm motion-safe:animate-[fadeIn_120ms_ease-out]"
    >
      <div className="flex max-h-full w-full max-w-5xl flex-col overflow-hidden rounded-panel border border-line bg-surface shadow-2xl">
        <header className="flex items-center gap-2 border-b border-line px-4 py-2.5">
          <span className="flex size-7 shrink-0 items-center justify-center rounded-control bg-raised text-muted">
            {isRecording ? <Film className="size-3.5" /> : <ImageIcon className="size-3.5" />}
          </span>
          <div className="min-w-0">
            <p className="truncate text-[13px] font-medium text-fg">{item.title ?? fileName(item.path)}</p>
            <p className="truncate font-mono text-[11px] text-subtle">
              {formatDimensions(shownWidth, shownHeight)} · {formatBytes(item.bytes)}
              {durationMs != null ? ` · ${formatDuration(durationMs)}` : ""}
            </p>
          </div>
          <div className="ml-auto flex items-center gap-1">
            {!isRecording ? (
              <>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => setZoom((value) => clampZoom(value - 0.25))}
                  disabled={zoom <= 1}
                  aria-label="Zoom out"
                  title="Zoom out (−)"
                >
                  <ZoomOut className="size-3.5" />
                </Button>
                <span className="w-11 text-center font-mono text-[11px] text-muted">
                  {Math.round(zoom * 100)}%
                </span>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => setZoom((value) => clampZoom(value + 0.25))}
                  disabled={zoom >= 4}
                  aria-label="Zoom in"
                  title="Zoom in (+)"
                >
                  <ZoomIn className="size-3.5" />
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={resetView}
                  disabled={zoom === 1 && pan.x === 0 && pan.y === 0}
                  aria-label="Fit to window"
                  title="Fit to window (0)"
                >
                  <RotateCcw className="size-3.5" />
                </Button>
              </>
            ) : null}
            {item.kind === "image" && onOpenEditor ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  onClose();
                  onOpenEditor(item.id);
                }}
                aria-label="Annotate capture"
                title="Annotate"
              >
                <Pencil className="size-3.5" />
              </Button>
            ) : null}
            {item.kind === "video" ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  onClose();
                  void api.trimOpen(item.id).catch(() => undefined);
                }}
                aria-label="Trim recording"
                title="Trim recording"
              >
                <Scissors className="size-3.5" />
              </Button>
            ) : null}
            {item.kind === "image" ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => void api.pinCapture(item.id).catch(() => undefined)}
                aria-label="Pin capture"
                title="Pin"
              >
                <Pin className="size-3.5" />
              </Button>
            ) : null}
            <Button
              variant="ghost"
              size="sm"
              onClick={() => void copyPath()}
              aria-label={copied ? "Path copied" : "Copy path"}
              title="Copy path"
            >
              {copied ? <Check className="size-3.5 text-ok" /> : <Copy className="size-3.5" />}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => void remove()}
              aria-label={confirmDelete ? "Confirm delete" : "Delete capture"}
              title={confirmDelete ? "Click again to delete" : "Delete"}
              className={confirmDelete ? "text-danger" : undefined}
            >
              <Trash2 className="size-3.5" />
            </Button>
            <Button autoFocus variant="ghost" size="sm" onClick={onClose} aria-label="Close preview" title="Close (Esc)">
              <X className="size-4" />
            </Button>
          </div>
        </header>

        <div
          ref={mediaRef}
          tabIndex={-1}
          className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden bg-canvas/60 p-4"
          onWheel={(event) => {
            if (isRecording) return;
            event.preventDefault();
            setZoom((value) => clampZoom(value + (event.deltaY < 0 ? 0.25 : -0.25)));
          }}
          onMouseDown={(event) => {
            if (zoom <= 1) return;
            dragRef.current = { x: event.clientX, y: event.clientY, left: pan.x, top: pan.y };
          }}
          onMouseMove={(event) => {
            const drag = dragRef.current;
            if (!drag) return;
            setPan({ x: drag.left + event.clientX - drag.x, y: drag.top + event.clientY - drag.y });
          }}
          onMouseUp={() => {
            dragRef.current = null;
          }}
          onDoubleClick={resetView}
        >
          {desktop && !src ? (
            <div className="flex h-64 w-full max-w-2xl items-center justify-center text-[13px] text-subtle">
              Loading preview…
            </div>
          ) : !desktop && !isRecording ? (
            <div className="flex max-h-[70vh] w-full max-w-2xl flex-col items-center justify-center gap-3 rounded-[6px] border border-line bg-[linear-gradient(135deg,var(--color-raised),var(--color-surface))] p-16 text-center">
              <ImageIcon className="size-8 text-subtle" strokeWidth={1.5} aria-hidden />
              <p className="text-[13px] text-muted">Image previews open in the desktop app.</p>
              <p className="max-w-md truncate font-mono text-[11px] text-subtle">{fileName(item.path)}</p>
            </div>
          ) : failed ? (
            <div className="flex flex-col items-center gap-2 text-center">
              <p className="text-[13px] text-muted">This file could not be previewed.</p>
              <p className="max-w-md truncate font-mono text-[11px] text-subtle">{item.path}</p>
            </div>
          ) : isRecording ? (
            <video
              key={item.path}
              src={src}
              controls
              autoPlay
              loop
              muted
              playsInline
              aria-label={`Recording of ${shownWidth} by ${shownHeight} pixels`}
              className="max-h-[70vh] max-w-full rounded-[6px] bg-black"
              onLoadedMetadata={(event) => {
                const video = event.currentTarget;
                setDurationMs(Number.isFinite(video.duration) ? Math.round(video.duration * 1000) : null);
                if (video.videoWidth > 0) {
                  setVideoSize({ width: video.videoWidth, height: video.videoHeight });
                }
              }}
              onError={() => setFailed(true)}
            />
          ) : (
            <img
              src={src}
              alt={`Capture ${fileName(item.path)}`}
              draggable={false}
              onError={() => setFailed(true)}
              className={clsx(
                "max-h-[70vh] max-w-full rounded-[6px] shadow-lg select-none",
                zoom > 1 ? "cursor-grab active:cursor-grabbing" : "cursor-default",
              )}
              style={{ transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`, transition: zoom === 1 ? "transform 120ms ease-out" : "none" }}
            />
          )}
        </div>

        <footer className="flex items-center gap-3 border-t border-line px-4 py-2 text-[11.5px] text-subtle">
          <span className="truncate font-mono">{fileName(item.path)}</span>
          <span aria-hidden>·</span>
          <span>{item.appName ?? "local capture"}</span>
          {isRecording ? (
            <span className="ml-auto font-mono">Capture metadata loaded from the file</span>
          ) : (
            <span className="ml-auto flex items-center gap-1">
              <span>Zoom</span>
              <Kbd>+</Kbd>
              <Kbd>−</Kbd>
              <span className="ml-2">Fit</span>
              <Kbd>0</Kbd>
              <span className="ml-2">Close</span>
              <Kbd>esc</Kbd>
            </span>
          )}
        </footer>
      </div>
    </div>
  );
}
