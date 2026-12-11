import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import clsx from "clsx";
import {
  Check,
  Copy,
  Download,
  Film,
  Image as ImageIcon,
  Loader2,
  Pencil,
  Pin,
  QrCode,
  ScanText,
  RotateCcw,
  Scissors,
  Trash2,
  Wand2,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { api, inTauri } from "../../lib/bridge";
import { fileName, formatBytes, formatDimensions, formatDuration } from "../../lib/format";
import type { CaptureSummary, OcrResult, QrDetection } from "../../lib/types";
import { Button } from "../../components/ui/Button";
import { Kbd } from "../../components/ui/Kbd";

/** In-app viewer for an image or a recording. Never shells out to the OS. */
export function CaptureViewer({
  item,
  onClose,
  onOpenEditor,
  onChanged,
}: {
  item: CaptureSummary;
  onClose: () => void;
  onOpenEditor?: (id: string) => void;
  onChanged?: () => void;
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
  const [qr, setQr] = useState<QrDetection | null>(null);
  const [qrState, setQrState] = useState<"idle" | "busy" | "none">("idle");
  const [ocr, setOcr] = useState<OcrResult | null>(null);
  const [ocrState, setOcrState] = useState<"idle" | "busy" | "failed">("idle");
  const [ocrError, setOcrError] = useState<string | null>(null);
  const [ocrCopied, setOcrCopied] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);
  const [exportFormat, setExportFormat] = useState<"png" | "jpeg" | "webp">("png");
  const [exportEdge, setExportEdge] = useState(0);
  const [exporting, setExporting] = useState(false);
  const [cutting, setCutting] = useState(false);
  const [exported, setExported] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);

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

  const clampZoom = useCallback(
    (value: number) => Math.min(4, Math.max(1, Number(value.toFixed(2)))),
    [],
  );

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

  async function copyQrText(value: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      setCopied(false);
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
            <p className="truncate text-[13px] font-medium text-fg">
              {item.title ?? fileName(item.path)}
            </p>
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
            {item.kind === "image" && desktop ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  setExportOpen((open) => !open);
                  setExportError(null);
                }}
                aria-label="Export a copy"
                title="Export a copy (resize or convert)"
                aria-pressed={exportOpen}
              >
                <Download className="size-3.5" />
              </Button>
            ) : null}
            {item.kind === "image" && desktop ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={async () => {
                  setQrState("busy");
                  try {
                    const detection = await api.qrScan(item.id);
                    if (detection) {
                      setQr(detection);
                      setQrState("idle");
                    } else {
                      setQrState("none");
                    }
                  } catch {
                    setQrState("none");
                  }
                }}
                disabled={qrState === "busy"}
                aria-label="Scan QR code"
                title="Scan QR code"
              >
                <QrCode className="size-3.5" />
              </Button>
            ) : null}
            {item.kind === "image" && desktop ? (
              <Button
                variant="ghost"
                size="sm"
                onClick={async () => {
                  setOcrState("busy");
                  setOcrError(null);
                  try {
                    const result = await api.ocrScan(item.id);
                    setOcr(result);
                    setOcrState("idle");
                  } catch (reason) {
                    setOcrError(
                      reason instanceof Error ? reason.message : "The text could not be read.",
                    );
                    setOcrState("failed");
                  }
                }}
                disabled={ocrState === "busy"}
                aria-label="Read text"
                title="Read text (OCR)"
              >
                {ocrState === "busy" ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <ScanText className="size-3.5" />
                )}
              </Button>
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
            {item.kind === "image" ? (
              <Button
                variant="ghost"
                size="sm"
                disabled={cutting}
                onClick={async () => {
                  setCutting(true);
                  setExportError(null);
                  try {
                    const cutout = await api.removeBackground(item.id);
                    setExported(cutout.fileName);
                    onChanged?.();
                  } catch (reason) {
                    setExportError(
                      reason instanceof Error ? reason.message : "The cutout could not be made.",
                    );
                  } finally {
                    setCutting(false);
                  }
                }}
                aria-label="Remove background"
                title="Remove background"
              >
                {cutting ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <Wand2 className="size-3.5" />
                )}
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
            <Button
              autoFocus
              variant="ghost"
              size="sm"
              onClick={onClose}
              aria-label="Close preview"
              title="Close (Esc)"
            >
              <X className="size-4" />
            </Button>
          </div>
        </header>
        {exportOpen ? (
          <div className="flex flex-wrap items-center gap-2 border-b border-line bg-canvas px-4 py-2 text-[12px]">
            <span className="text-muted">Export a copy</span>
            <select
              aria-label="Output format"
              value={exportFormat}
              onChange={(event) => setExportFormat(event.target.value as "png" | "jpeg" | "webp")}
              className="rounded-control border border-line bg-surface px-2 py-1 text-[12px] text-fg"
            >
              <option value="png">PNG</option>
              <option value="jpeg">JPEG</option>
              <option value="webp">WebP</option>
            </select>
            <select
              aria-label="Maximum edge"
              value={exportEdge}
              onChange={(event) => setExportEdge(Number(event.target.value))}
              className="rounded-control border border-line bg-surface px-2 py-1 text-[12px] text-fg"
            >
              <option value={0}>Original size</option>
              <option value={256}>256 px</option>
              <option value={1024}>1024 px</option>
              <option value={2048}>2048 px</option>
              <option value={4096}>4096 px</option>
            </select>
            <Button
              size="sm"
              onClick={async () => {
                setExporting(true);
                setExportError(null);
                try {
                  const copy = await api.exportCopy(
                    item.id,
                    exportFormat,
                    exportEdge > 0 ? exportEdge : undefined,
                  );
                  setExported(copy.fileName);
                  onChanged?.();
                } catch (reason) {
                  setExportError(
                    reason instanceof Error ? reason.message : "The copy could not be written.",
                  );
                } finally {
                  setExporting(false);
                }
              }}
              disabled={exporting}
            >
              {exporting ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <Download className="size-3.5" />
              )}
              Save copy
            </Button>
            {exported ? (
              <span className="truncate font-mono text-[11px] text-ok">Saved {exported}</span>
            ) : null}
            {exportError ? <span className="text-danger">{exportError}</span> : null}
            <button
              type="button"
              className="ml-auto text-muted hover:text-fg"
              onClick={() => setExportOpen(false)}
              aria-label="Close export options"
            >
              <X className="size-3.5" />
            </button>
          </div>
        ) : null}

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
              <p className="max-w-md truncate font-mono text-[11px] text-subtle">
                {fileName(item.path)}
              </p>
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
                setDurationMs(
                  Number.isFinite(video.duration) ? Math.round(video.duration * 1000) : null,
                );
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
              style={{
                transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
                transition: zoom === 1 ? "transform 120ms ease-out" : "none",
              }}
            />
          )}
        </div>

        {ocr ? (
          <div className="flex items-start gap-3 border-t border-line bg-canvas px-4 py-3">
            <div className="min-w-0 flex-1">
              <p className="text-[11px] font-medium uppercase tracking-[0.08em] text-subtle">
                Text · {ocr.lines.length} lines · {ocr.engine} · {ocr.durationMs} ms
              </p>
              <pre className="mt-1 max-h-48 overflow-auto whitespace-pre-wrap font-mono text-[12.5px] leading-relaxed text-fg">
                {ocr.text}
              </pre>
            </div>
            <Button
              variant="secondary"
              size="sm"
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(ocr.text);
                  setOcrCopied(true);
                  window.setTimeout(() => setOcrCopied(false), 1400);
                } catch {
                  setOcrError("The clipboard refused the text.");
                }
              }}
            >
              {ocrCopied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
              {ocrCopied ? "Copied" : "Copy"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setOcr(null)}
              aria-label="Hide OCR result"
            >
              <X className="size-3.5" />
            </Button>
          </div>
        ) : ocrState === "failed" ? (
          <div role="alert" className="flex items-center gap-3 border-t border-line px-4 py-2.5 text-[12px] text-danger">
            {ocrError ?? "The text could not be read."}
            <button
              type="button"
              className="ml-auto text-muted hover:text-fg"
              onClick={() => setOcrState("idle")}
            >
              Dismiss
            </button>
          </div>
        ) : null}
        {qr ? (
          <div className="flex items-start gap-3 border-t border-line bg-canvas px-4 py-3">
            <div className="min-w-0 flex-1">
              <p className="text-[11px] font-medium uppercase tracking-[0.08em] text-subtle">
                QR code · {qr.format.replace("_", " ")}
              </p>
              <p className="mt-1 break-all font-mono text-[12.5px] leading-relaxed text-fg">
                {qr.text}
              </p>
            </div>
            <Button variant="secondary" size="sm" onClick={() => copyQrText(qr.text)}>
              {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
              {copied ? "Copied" : "Copy"}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => setQr(null)}
              aria-label="Hide QR result"
            >
              <X className="size-3.5" />
            </Button>
          </div>
        ) : qrState === "none" ? (
          <div className="flex items-center gap-3 border-t border-line px-4 py-2.5 text-[12px] text-subtle">
            No QR code found in this capture.
            <button
              type="button"
              className="ml-auto text-muted hover:text-fg"
              onClick={() => setQrState("idle")}
            >
              Dismiss
            </button>
          </div>
        ) : null}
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
