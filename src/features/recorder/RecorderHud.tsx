import { Circle, GripVertical, Pause, Play, Square, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, inTauri } from "../../lib/bridge";
import type { RecordingStatus } from "../../lib/types";

function elapsed(ms: number) {
  const total = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  return `${minutes}:${seconds.toString().padStart(2, "0")}`;
}

export function RecorderHud() {
  const [status, setStatus] = useState<RecordingStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const busyRef = useRef(false);

  useEffect(() => {
    let alive = true;
    const tick = () => {
      api
        .recorderStatus()
        .then((next) => {
          if (alive) setStatus(next);
        })
        .catch(() => undefined);
    };
    tick();
    const timer = window.setInterval(tick, 450);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  const startDrag = useCallback((event: React.PointerEvent) => {
    if (event.button !== 0 || !inTauri()) return;
    event.preventDefault();
    void getCurrentWindow().startDragging();
  }, []);

  const stop = useCallback(() => {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setError(null);
    api.recorderStop().catch((reason: unknown) => {
      busyRef.current = false;
      setBusy(false);
      setError(reason instanceof Error ? reason.message : String(reason));
    });
  }, []);

  const cancel = useCallback(() => {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    api.recorderCancel().catch((reason: unknown) => {
      busyRef.current = false;
      setBusy(false);
      setError(reason instanceof Error ? reason.message : String(reason));
    });
  }, []);

  const togglePause = useCallback(() => {
    if (!status || busyRef.current) return;
    const next = !status.paused;
    setStatus({ ...status, paused: next });
    api.recorderPause(next).catch(() => undefined);
  }, [status]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        cancel();
      } else if (event.key === "Enter") {
        event.preventDefault();
        stop();
      } else if (event.key === " ") {
        event.preventDefault();
        togglePause();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [cancel, stop, togglePause]);

  return (
    <div className="h-screen w-screen p-1">
      <div className="flex h-full items-center gap-3 rounded-2xl border border-line/80 bg-surface px-3 shadow-[0_12px_40px_rgba(0,0,0,0.6)]">
        <span
          className={`flex size-8 shrink-0 items-center justify-center rounded-full ${
            status?.paused ? "bg-warn/15 text-warn" : "bg-danger/15 text-danger"
          }`}
          aria-hidden
        >
          <Circle size={11} fill="currentColor" strokeWidth={0} className={status?.paused ? "" : "animate-pulse"} />
        </span>

        <div className="min-w-0 flex-1">
          <p className="flex items-center gap-1.5 text-[11.5px] font-semibold text-fg">
            {status?.paused ? "Paused" : "Recording"}
            {status?.format ? (
              <span className="rounded bg-fg/10 px-1 py-px text-[9px] font-bold uppercase tracking-wide text-muted">
                {status.format}
              </span>
            ) : null}
            {status?.camera ? (
              <span
                className="rounded-full bg-ok/10 px-1.5 py-0.5 text-[9px] font-medium text-ok"
                title="Camera bubble is being recorded"
              >
                Cam
              </span>
            ) : null}
            {status ? (
              status.audio ? (
                <span
                  className="rounded bg-ok/15 px-1 py-px text-[9px] font-bold uppercase tracking-wide text-ok"
                  title="System audio is being recorded"
                >
                  Audio
                </span>
              ) : (
                <span
                  className="rounded bg-fg/10 px-1 py-px text-[9px] font-bold uppercase tracking-wide text-muted"
                  title="This recording has no sound — the system audio output could not be opened"
                >
                  Silent
                </span>
              )
            ) : null}
          </p>
          <p className="truncate font-mono text-[10.5px] text-muted" role="status" aria-live="polite">
            {error ??
              `${elapsed(status?.elapsedMs ?? 0)} · ${status?.frames ?? 0}f${
                status && status.width > 0 ? ` · ${status.width}×${status.height}` : ""
              }`}
          </p>
        </div>

        <button
          type="button"
          onClick={togglePause}
          disabled={busy}
          aria-label={status?.paused ? "Resume recording" : "Pause recording"}
          className="flex size-8 items-center justify-center rounded-full text-muted transition-colors hover:bg-raised hover:text-fg disabled:opacity-40"
        >
          {status?.paused ? <Play size={14} /> : <Pause size={14} />}
        </button>
        <button
          type="button"
          onClick={stop}
          disabled={busy}
          aria-label="Stop recording and save"
          aria-keyshortcuts="Enter"
          className="flex h-8 items-center gap-1.5 rounded-full bg-danger px-3 text-[11.5px] font-semibold text-white transition-colors hover:bg-danger/85 disabled:opacity-50"
        >
          <Square size={10} fill="currentColor" />
          {busy ? "Saving…" : "Stop"}
        </button>
        <button
          type="button"
          onClick={cancel}
          disabled={busy}
          aria-label="Discard recording"
          aria-keyshortcuts="Escape"
          className="flex size-8 items-center justify-center rounded-full text-muted transition-colors hover:bg-raised hover:text-fg disabled:opacity-40"
        >
          <X size={14} />
        </button>
        <span
          onPointerDown={startDrag}
          aria-hidden
          className="-mr-1 ml-0.5 flex h-8 w-5 cursor-grab items-center justify-center rounded-full text-muted/70 active:cursor-grabbing"
          title="Drag to move the recording bar"
        >
          <GripVertical size={14} />
        </span>
      </div>
    </div>
  );
}
