import { convertFileSrc } from "@tauri-apps/api/core";
import {
  AppWindow,
  Camera,
  CameraOff,
  Circle,
  MousePointer2,
  Monitor,
  Pencil,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { PointerEvent as ReactPointerEvent } from "react";
import { api } from "../../lib/bridge";
import { scaleDocument } from "../editor/doc";
import { renderAnnotations } from "../editor/render";
import type {
  FramePayload,
  OverlayMode,
  RecordingFormat,
  Rect,
  WindowPayload,
} from "../../lib/types";
import {
  buildSnapLines,
  initialSelection,
  MIN_SIZE,
  moveSelection,
  normalizeSelection,
  resizeSelection,
  selectionLabel,
  snapSelection,
  toPhysical,
  windowAt,
  type Handle,
  type SnapLines,
} from "./geometry";
import { CaptureAnnotator, type CaptureAnnotatorHandle } from "./CaptureAnnotator";
import { Loupe } from "./Loupe";

interface Point {
  x: number;
  y: number;
}

type Drag =
  | { kind: "new"; start: Point; moved: boolean }
  | { kind: "move"; start: Point; origin: Rect }
  | { kind: "resize"; start: Point; origin: Rect; handle: Handle };

const HANDLES: { handle: Handle; className: string; cursor: string }[] = [
  { handle: "nw", className: "-left-1 -top-1", cursor: "nwse-resize" },
  { handle: "n", className: "left-1/2 -top-1 -translate-x-1/2", cursor: "ns-resize" },
  { handle: "ne", className: "-right-1 -top-1", cursor: "nesw-resize" },
  { handle: "e", className: "-right-1 top-1/2 -translate-y-1/2", cursor: "ew-resize" },
  { handle: "se", className: "-bottom-1 -right-1", cursor: "nwse-resize" },
  { handle: "s", className: "bottom-[-4px] left-1/2 -translate-x-1/2", cursor: "ns-resize" },
  { handle: "sw", className: "-bottom-1 -left-1", cursor: "nesw-resize" },
  { handle: "w", className: "-left-1 top-1/2 -translate-y-1/2", cursor: "ew-resize" },
];

const MODES: { mode: OverlayMode; label: string; key: string }[] = [
  { mode: "region", label: "Region", key: "1" },
  { mode: "window", label: "Window", key: "2" },
  { mode: "monitor", label: "Monitor", key: "3" },
];

export function Overlay({ monitorId, initialMode }: { monitorId: number; initialMode: OverlayMode }) {
  const [frame, setFrame] = useState<FramePayload | null>(null);
  const [windows, setWindows] = useState<WindowPayload[]>([]);
  const [mode, setMode] = useState<OverlayMode>(initialMode);
  const recordMode = mode === "record";
  const [recordFormat, setRecordFormat] = useState<RecordingFormat>("mp4");
  const [recordAudio, setRecordAudio] = useState(true);
  const [recordCamera, setRecordCamera] = useState(false);
  const [recordCursor, setRecordCursor] = useState(true);
  const [selection, setSelection] = useState<Rect | null>(null);
  const [cursor, setCursor] = useState<Point | null>(null);
  const [hover, setHover] = useState<Rect | null>(null);
  const [color, setColor] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const routeParams = useMemo(() => new URLSearchParams(location.hash.slice(1)), []);
  const demoAnnotate = routeParams.get("annodemo") === "1";
  const [annotating, setAnnotating] = useState(
    routeParams.get("annotate") === "1" || demoAnnotate,
  );
  const [annotationCount, setAnnotationCount] = useState(0);

  const dragRef = useRef<Drag | null>(null);
  const annotatorRef = useRef<CaptureAnnotatorHandle | null>(null);
  const autoCommittedRef = useRef(false);
  const sampleRef = useRef(0);

  const bounds = useMemo(
    () => ({ width: frame?.monitor.width ?? 0, height: frame?.monitor.height ?? 0 }),
    [frame],
  );

  const lines: SnapLines = useMemo(
    () => (frame ? buildSnapLines(windows, bounds) : { xs: [], ys: [] }),
    [frame, windows, bounds],
  );

  useEffect(() => {
    let alive = true;
    Promise.all([api.overlayFrame(monitorId), api.overlayWindows(monitorId)])
      .then(([loaded, list]) => {
        if (!alive) return;
        setFrame(loaded);
        setWindows(list);
        const nextMode: OverlayMode = loaded.mode === "last" ? "region" : loaded.mode;
        setMode(nextMode);
        setSelection(initialSelection(loaded, demoAnnotate));
      })
      .catch((reason: unknown) => {
        if (!alive) return;
        setError(reason instanceof Error ? reason.message : String(reason));
      });
    return () => {
      alive = false;
    };
  }, [demoAnnotate, monitorId]);

  const cancel = useCallback(() => {
    void api.overlayCancel().catch(() => undefined);
  }, []);

  const commit = useCallback(
    (intent: "editor" | "pin" | null = null) => {
      if (!frame || !selection || busy) return;
      if (selection.width < MIN_SIZE || selection.height < MIN_SIZE) return;
      setBusy(true);
      const scaleX = frame.width / Math.max(1, frame.monitor.width);
      const scaleY = frame.height / Math.max(1, frame.monitor.height);
      const rect = toPhysical(selection, scaleX, scaleY);

      let document: string | null = null;
      let overlayPng: string | null = null;
      if (rect.width > 0 && rect.height > 0) {
        const snapshot = annotatorRef.current?.snapshot() ?? null;
        if (snapshot && snapshot.width > 0 && snapshot.height > 0) {
          const scaled = scaleDocument(
            snapshot,
            rect.width / snapshot.width,
            rect.height / snapshot.height,
            rect.width,
            rect.height,
          );
          document = JSON.stringify(scaled);
          overlayPng = renderAnnotations(scaled).toDataURL("image/png");
        }
      }

      api
        .overlayCommit(
          monitorId,
          rect,
          intent,
          document,
          overlayPng,
          recordMode ? recordFormat : null,
          recordMode && recordFormat === "mp4" ? recordAudio : false,
          recordMode && recordFormat === "mp4" ? recordCamera : false,
          recordMode && recordFormat === "mp4" ? recordCursor : true,
        )
        .catch((reason: unknown) => {
          setBusy(false);
          setError(reason instanceof Error ? reason.message : String(reason));
        });
    },
    [busy, frame, monitorId, recordAudio, recordCamera, recordCursor, recordFormat, recordMode, selection],
  );

  const sampleColor = useCallback(
    (point: Point) => {
      if (!frame) return;
      const now = performance.now();
      if (now - sampleRef.current < 33) return;
      sampleRef.current = now;
      const scaleX = frame.width / Math.max(1, frame.monitor.width);
      const scaleY = frame.height / Math.max(1, frame.monitor.height);
      const x = Math.floor(point.x * scaleX);
      const y = Math.floor(point.y * scaleY);
      if (x < 0 || y < 0 || x >= frame.width || y >= frame.height) return;
      api
        .overlayColor(monitorId, x, y)
        .then(setColor)
        .catch(() => setColor(null));
    },
    [frame, monitorId],
  );

  const copyColor = useCallback(() => {
    if (!color) return;
    void api.copyColor(color).catch(() => undefined);
  }, [color]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        if (annotating) setAnnotating(false);
        else cancel();
        return;
      }
      if (event.key === "Enter") {
        event.preventDefault();
        commit();
        return;
      }
      if (event.key.toLowerCase() === "c") {
        copyColor();
        return;
      }
      if (recordMode) return;
      if (event.key.toLowerCase() === "a") {
        event.preventDefault();
        if (selection) setAnnotating((current) => !current);
        return;
      }
      if (event.key.toLowerCase() === "e") {
        event.preventDefault();
        commit("editor");
        return;
      }
      if (event.key.toLowerCase() === "p") {
        event.preventDefault();
        commit("pin");
        return;
      }
      const digit = MODES.find((entry) => entry.key === event.key);
      if (digit) {
        event.preventDefault();
        setAnnotating(false);
        setMode(digit.mode);
        if (digit.mode === "monitor" && frame) {
          setSelection({
            x: 0,
            y: 0,
            width: frame.monitor.width,
            height: frame.monitor.height,
          });
        }
        return;
      }

      if (!selection || !frame) return;
      const step = event.shiftKey ? 10 : 1;
      const dx = event.key === "ArrowLeft" ? -step : event.key === "ArrowRight" ? step : 0;
      const dy = event.key === "ArrowUp" ? -step : event.key === "ArrowDown" ? step : 0;
      if (dx === 0 && dy === 0) return;
      event.preventDefault();
      if (event.metaKey || event.ctrlKey) {
        setSelection(
          resizeSelection(
            selection,
            dx < 0 ? "w" : dx > 0 ? "e" : dy < 0 ? "n" : "s",
            dx,
            dy,
          ),
        );
      } else {
        setSelection(moveSelection(selection, dx, dy, bounds));
      }
    };

    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [annotating, bounds, cancel, commit, copyColor, frame, recordMode, selection]);

  const point = (event: { clientX: number; clientY: number }): Point => ({
    x: Math.max(0, Math.min(bounds.width, event.clientX)),
    y: Math.max(0, Math.min(bounds.height, event.clientY)),
  });

  const beginDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (!frame || busy || annotating) return;
    const at = point(event);
    const drag = dragRef.current;
    if (drag) return;

    if (mode === "window") {
      const target = windowAt(at, windows, bounds);
      if (target) setSelection(target);
      else setSelection(null);
      return;
    }

    if (selection && inside(at, selection)) {
      dragRef.current = { kind: "move", start: at, origin: selection };
      return;
    }

    dragRef.current = { kind: "new", start: at, moved: false };
    setSelection({ x: at.x, y: at.y, width: 0, height: 0 });
  };

  const moveDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    const at = point(event);
    setCursor(at);
    sampleColor(at);

    const drag = dragRef.current;
    if (!drag) {
      if (mode === "window") setHover(windowAt(at, windows, bounds));
      return;
    }

    if (drag.kind === "new") {
      drag.moved = true;
      const raw = normalizeSelection(drag.start, at);
      setSelection(snapSelection(raw, lines, bounds));
      return;
    }

    const raw =
      drag.kind === "move"
        ? moveSelection(drag.origin, at.x - drag.start.x, at.y - drag.start.y, bounds)
        : resizeSelection(drag.origin, drag.handle, at.x - drag.start.x, at.y - drag.start.y);
    setSelection(snapSelection(raw, lines, bounds));
  };

  const endDrag = () => {
    const drag = dragRef.current;
    dragRef.current = null;
    if (drag?.kind === "new") {
      setSelection((current) =>
        current && current.width >= 1 && current.height >= 1 ? current : null,
      );
    }
  };

  const startHandle = (event: ReactPointerEvent<HTMLSpanElement>, handle: Handle) => {
    if (!selection || busy) return;
    event.stopPropagation();
    dragRef.current = {
      kind: "resize",
      start: point(event),
      origin: selection,
      handle,
    };
  };

  const selectMode = (next: OverlayMode) => {
    setAnnotating(false);
    setMode(next);
    if (next === "monitor" && frame) {
      setSelection({ x: 0, y: 0, width: frame.monitor.width, height: frame.monitor.height });
    }
  };

  useEffect(() => {
    if (!demoAnnotate || !frame || !selection || autoCommittedRef.current) return;
    const timer = window.setTimeout(() => {
      autoCommittedRef.current = true;
      commit();
    }, 6000);
    return () => window.clearTimeout(timer);
  }, [commit, demoAnnotate, frame, selection]);

  const physical = frame && selection ? toPhysical(
    selection,
    frame.width / Math.max(1, frame.monitor.width),
    frame.height / Math.max(1, frame.monitor.height),
  ) : null;

  return (
    <div
      className="fixed inset-0 select-none overflow-hidden bg-black text-fg"
      style={{ cursor: busy ? "progress" : mode === "window" ? "default" : "crosshair" }}
      onPointerDown={beginDrag}
      onPointerMove={moveDrag}
      onPointerUp={endDrag}
      onPointerLeave={() => {
        endDrag();
        setCursor(null);
      }}
      onDoubleClick={() => commit()}
      onContextMenu={(event) => {
        event.preventDefault();
        cancel();
      }}
    >
      {frame ? (
        <img
          src={convertFileSrc(frame.path)}
          alt=""
          draggable={false}
          className="pointer-events-none absolute inset-0 h-full w-full"
          style={{ imageRendering: "pixelated" }}
        />
      ) : null}

      {selection ? (
        <div
          className="absolute z-10"
          style={{
            left: selection.x,
            top: selection.y,
            width: selection.width,
            height: selection.height,
            boxShadow: "0 0 0 9999px rgba(0, 0, 0, 0.45)",
            border: "1px solid rgba(76, 141, 255, 0.9)",
            cursor: annotating ? "default" : "move",
          }}
        >
          <span className="pointer-events-none absolute inset-0 ring-1 ring-inset ring-white/10" />
          {annotating ? null : HANDLES.map((handle) => (
            <span
              key={handle.handle}
              role="presentation"
              onPointerDown={(event) => startHandle(event, handle.handle)}
              className={`absolute size-2 rounded-sm border border-accent bg-fg shadow-[0_1px_4px_rgba(0,0,0,0.6)] ${handle.className}`}
              style={{ cursor: handle.cursor }}
            />
          ))}
          {physical ? (
            <div
              className="pointer-events-none absolute left-0 flex -translate-y-full items-center gap-2 pb-1.5"
              style={{ top: Math.max(0, selection.y) - 2 }}
            >
              <span className="rounded-md bg-accent px-1.5 py-0.5 text-[10.5px] font-semibold tabular-nums text-accent-ink shadow-lg">
                {selectionLabel(selection, frame?.width ? frame.width / Math.max(1, frame.monitor.width) : 1, frame?.height ? frame.height / Math.max(1, frame.monitor.height) : 1)}
              </span>
              <span className="rounded-md border border-line bg-surface/90 px-1.5 py-0.5 text-[10.5px] tabular-nums text-muted">
                @{frame?.scale.toFixed(frame.scale % 1 === 0 ? 0 : 1)}×
              </span>
            </div>
          ) : null}
        </div>
      ) : (
        <div className="absolute inset-0 bg-black/45" />
      )}

      {selection && !busy ? (
        <CaptureAnnotator
          key={`${selection.x}:${selection.y}:${selection.width}:${selection.height}`}
          ref={annotatorRef}
          selection={selection}
          active={annotating}
          demo={demoAnnotate}
          onCountChange={setAnnotationCount}
          onExit={() => setAnnotating(false)}
        />
      ) : null}

      {mode === "window" && hover ? (
        <div
          className="pointer-events-none absolute z-20 border-2 border-accent/80 bg-accent/10"
          style={{ left: hover.x, top: hover.y, width: hover.width, height: hover.height }}
        >
          <span className="absolute left-0 top-0 -translate-y-full rounded-t-md bg-accent px-1.5 py-0.5 text-[10.5px] font-medium text-accent-ink">
            {windows.find(
              (window) => window.x === hover.x && window.y === hover.y && window.width === hover.width,
            )?.appName ?? "Window"}
          </span>
        </div>
      ) : null}

      {cursor ? (
        <>
          <span
            className="pointer-events-none absolute inset-y-0 z-20 w-px bg-accent/40"
            style={{ left: cursor.x }}
          />
          <span
            className="pointer-events-none absolute inset-x-0 z-20 h-px bg-accent/40"
            style={{ top: cursor.y }}
          />
          {frame ? <Loupe frame={frame} cursor={cursor} color={color} bounds={bounds} /> : null}
        </>
      ) : null}

      <div className="pointer-events-none absolute inset-x-0 top-10 z-30 flex justify-center">
        <div
          role="toolbar"
          aria-label="Capture actions"
          className="pointer-events-auto flex items-center gap-1 rounded-full border border-line/80 bg-surface/95 p-1 shadow-[0_8px_30px_rgba(0,0,0,0.55)] backdrop-blur"
          onPointerDown={(event) => event.stopPropagation()}
          onDoubleClick={(event) => event.stopPropagation()}
        >
          {recordMode ? (
            <>
              <span className="flex items-center gap-1.5 rounded-full bg-danger/15 px-2.5 py-1 text-[11px] font-semibold text-danger">
                <Circle size={8} fill="currentColor" strokeWidth={0} aria-hidden />
                Record
              </span>
              <button
                type="button"
                onClick={() => {
                  setBusy(true);
                  api.recordMonitor(monitorId).catch((reason: unknown) => {
                    setBusy(false);
                    setError(reason instanceof Error ? reason.message : String(reason));
                  });
                }}
                disabled={busy}
                aria-label="Record the whole display"
                title="Record the whole display"
                className="flex items-center gap-1 rounded-full px-2 py-1 text-[11px] font-medium text-muted transition-colors hover:bg-raised hover:text-fg disabled:opacity-40"
              >
                <Monitor size={12} />
                Display
              </button>
              <button
                type="button"
                onClick={() => {
                  setBusy(true);
                  // The command closes the overlay before it opens the picker: a
                  // webview created under the overlay stays blank on Windows.
                  api.openWindowPicker().catch((reason: unknown) => {
                    setBusy(false);
                    setError(reason instanceof Error ? reason.message : String(reason));
                  });
                }}
                disabled={busy}
                aria-label="Record one window"
                title="Record one window"
                className="flex items-center gap-1 rounded-full px-2 py-1 text-[11px] font-medium text-muted transition-colors hover:bg-raised hover:text-fg disabled:opacity-40"
              >
                <AppWindow size={12} />
                Window
              </button>
              {(["mp4", "gif"] as const).map((entry) => (
                <button
                  key={entry}
                  type="button"
                  onClick={() => setRecordFormat(entry)}
                  disabled={busy}
                  aria-pressed={recordFormat === entry}
                  className={`rounded-full px-2 py-1 text-[11px] font-semibold uppercase transition-colors disabled:opacity-40 ${
                    recordFormat === entry
                      ? "bg-fg/15 text-fg"
                      : "text-muted hover:bg-raised hover:text-fg"
                  }`}
                >
                  {entry}
                </button>
              ))}
              {recordFormat === "mp4" ? (
                <button
                  type="button"
                  onClick={() => setRecordAudio((value) => !value)}
                  disabled={busy}
                  aria-pressed={recordAudio}
                  aria-label={recordAudio ? "Mute system audio" : "Record system audio"}
                  title={recordAudio ? "System audio on" : "System audio off"}
                  className={`flex items-center gap-1 rounded-full px-2 py-1 text-[11px] font-medium transition-colors disabled:opacity-40 ${
                    recordAudio
                      ? "bg-ok/15 text-ok"
                      : "text-muted hover:bg-raised hover:text-fg"
                  }`}
                >
                  {recordAudio ? <Volume2 size={12} /> : <VolumeX size={12} />}
                  Audio
                </button>
              ) : null}
              {recordFormat === "mp4" ? (
                <button
                  type="button"
                  onClick={() => setRecordCamera((value) => !value)}
                  disabled={busy}
                  aria-pressed={recordCamera}
                  aria-label={recordCamera ? "Turn the camera bubble off" : "Show a camera bubble"}
                  title={recordCamera ? "Camera bubble on" : "Camera bubble off"}
                  className={`flex items-center gap-1 rounded-full px-2 py-1 text-[11px] font-medium transition-colors disabled:opacity-40 ${
                    recordCamera
                      ? "bg-ok/15 text-ok"
                      : "text-muted hover:bg-raised hover:text-fg"
                  }`}
                >
                  {recordCamera ? <Camera size={12} /> : <CameraOff size={12} />}
                  Camera
                </button>
              ) : null}
              {recordMode ? (
                <button
                  type="button"
                  onClick={() => setRecordCursor((value) => !value)}
                  disabled={busy}
                  aria-pressed={recordCursor}
                  aria-label={recordCursor ? "Hide the cursor in the recording" : "Draw the cursor in the recording"}
                  title={recordCursor ? "Cursor on" : "Cursor off"}
                  className={`flex items-center gap-1 rounded-full px-2 py-1 text-[11px] font-medium transition-colors disabled:opacity-40 ${
                    recordCursor
                      ? "bg-ok/15 text-ok"
                      : "text-muted hover:bg-raised hover:text-fg"
                  }`}
                >
                  <MousePointer2 size={12} />
                  Cursor
                </button>
              ) : null}
            </>
          ) : (
            MODES.map((entry) => (
              <button
                key={entry.mode}
                type="button"
                onClick={() => selectMode(entry.mode)}
                aria-pressed={mode === entry.mode}
                aria-keyshortcuts={entry.key}
                className={`rounded-full px-2.5 py-1 text-[11px] font-medium transition-colors ${
                  mode === entry.mode
                    ? "bg-accent text-accent-ink"
                    : "text-muted hover:bg-raised hover:text-fg"
                }`}
              >
                {entry.label}
                <span className="ml-1.5 opacity-60">{entry.key}</span>
              </button>
            ))
          )}
          <span className="mx-1 h-4 w-px bg-line" />
          <button
            type="button"
            onClick={() => setAnnotating((current) => !current)}
            disabled={busy || !selection || recordMode}
            hidden={recordMode}
            aria-pressed={annotating}
            aria-keyshortcuts="A"
            title="Annotate the selection before capturing (A)"
            className={`flex items-center gap-1 rounded-full px-2.5 py-1 text-[11px] font-medium transition-colors disabled:opacity-40 ${
              annotating
                ? "bg-accent text-accent-ink"
                : "text-muted hover:bg-raised hover:text-fg"
            }`}
          >
            <Pencil size={11} strokeWidth={2} />
            {annotating
              ? `Annotating${annotationCount ? ` ${annotationCount}` : ""}`
              : `Annotate${annotationCount ? ` ${annotationCount}` : ""} A`}
          </button>
          <span className="mx-1 h-4 w-px bg-line" />
          <button
            type="button"
            onClick={() => commit()}
            disabled={busy || !selection}
            aria-keyshortcuts="Enter"
            className="rounded-full bg-fg/10 px-2.5 py-1 text-[11px] font-medium text-fg transition-colors hover:bg-fg/15 disabled:opacity-40"
          >
            {busy ? (recordMode ? "Starting…" : "Copying…") : recordMode ? "Record ↵" : "Capture ↵"}
          </button>
        </div>
      </div>

      <div className="pointer-events-none absolute inset-x-0 bottom-4 z-30 flex flex-col items-center gap-2">
        <span role="status" aria-live="polite" className="rounded-full border border-line/70 bg-surface/90 px-3 py-1 text-[11px] text-muted shadow-lg backdrop-blur">
          {recordMode
            ? selection
              ? "Enter starts recording · Esc cancels"
              : "Drag the area to record · Esc cancels"
            : annotating
              ? "Draw inside the selection · Enter captures · Esc hides (keeps) annotations"
              : selection
                ? "Enter capture · A annotate · C copy color · Esc cancel"
                : mode === "window"
                  ? "Click a window · Esc cancel"
                  : "Drag to select · 1 region · 2 window · 3 monitor · Esc cancel"}
        </span>
        <span className="text-[10.5px] text-muted/60">
          {recordMode
            ? recordFormat === "mp4"
              ? "MP4 · hardware encoder · up to 5 minutes"
              : "GIF · up to 10 seconds"
            : mode === "region"
              ? "Snaps to window edges and centers"
              : mode === "window"
                ? "Whole window at its real size"
                : "Entire display"}
        </span>
      </div>

      {error ? (
        <div
          className="absolute inset-0 z-50 flex items-center justify-center bg-black/60"
          onPointerDown={(event) => event.stopPropagation()}
        >
          <div className="w-[360px] rounded-2xl border border-line bg-surface p-5 shadow-2xl">
            <p className="text-[13px] font-semibold text-fg">Capture failed</p>
            <p className="mt-1.5 text-[12px] leading-5 text-muted">{error}</p>
            <button
              type="button"
              onClick={cancel}
              className="mt-4 w-full rounded-lg bg-fg px-3 py-2 text-[12px] font-semibold text-canvas"
            >
              Close
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}

function inside(point: Point, rect: Rect): boolean {
  return (
    point.x >= rect.x &&
    point.y >= rect.y &&
    point.x < rect.x + rect.width &&
    point.y < rect.y + rect.height
  );
}
