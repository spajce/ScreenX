import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Loader2, Pause, Play, Scissors, X } from "lucide-react";
import { api } from "../../lib/bridge";
import { formatBytes, formatDuration } from "../../lib/format";
import { Button } from "../../components/ui/Button";

function clock(ms: number) {
  const total = Math.max(0, Math.round(ms / 100) / 10);
  const minutes = Math.floor(total / 60);
  const seconds = (total % 60).toFixed(1).padStart(4, "0");
  return `${minutes}:${seconds}`;
}

/** Trim a recording without re-encoding: the span is rewrapped into a new MP4. */
export function TrimPage({ captureId }: { captureId: string }) {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [source, setSource] = useState<string | null>(null);
  const [duration, setDuration] = useState(0);
  const [start, setStart] = useState(0);
  const [end, setEnd] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<{ fileName: string; bytes: number } | null>(null);

  useEffect(() => {
    let cancelled = false;
    api
      .previewAsset(captureId)
      .then((asset) => {
        if (!cancelled) setSource(convertFileSrc(asset.path));
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(reason instanceof Error ? reason.message : String(reason));
      });
    return () => {
      cancelled = true;
    };
  }, [captureId]);

  const close = useCallback(() => {
    void api.trimClose().catch(() => undefined);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        close();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [close]);

  const onLoaded = () => {
    const element = videoRef.current;
    if (!element) return;
    const total = Number.isFinite(element.duration) ? element.duration * 1000 : 0;
    setDuration(total);
    setStart(0);
    setEnd(total);
  };

  const endRef = useRef(0);
  endRef.current = end;

  const onTimeUpdate = () => {
    const element = videoRef.current;
    if (!element) return;
    if (element.currentTime * 1000 >= endRef.current) {
      element.pause();
      element.currentTime = endRef.current / 1000;
      setPlaying(false);
    }
  };

  const preview = () => {
    const element = videoRef.current;
    if (!element || duration <= 0) return;
    if (playing) {
      element.pause();
      setPlaying(false);
      return;
    }
    element.currentTime = start / 1000;
    void element.play();
    setPlaying(true);
  };

  const save = async () => {
    if (busy || duration <= 0) return;
    if (end <= start + 200) {
      setError("Choose a span longer than 0.2 seconds.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const result = await api.recordingTrim({
        id: captureId,
        startMs: Math.round(start),
        endMs: Math.round(end),
      });
      setSaved({ fileName: result.fileName, bytes: result.bytes });
      videoRef.current?.pause();
      setPlaying(false);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  };

  const span = Math.max(0, end - start);

  return (
    <div className="flex h-screen flex-col bg-canvas text-fg">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-line px-4">
        <span className="flex size-7 items-center justify-center rounded-lg bg-raised text-muted">
          <Scissors size={14} />
        </span>
        <div className="min-w-0 flex-1">
          <p className="truncate text-[12.5px] font-semibold">Trim recording</p>
          <p className="truncate text-[10.5px] text-muted">
            {duration > 0 ? `${clock(span)} selected of ${clock(duration)}` : "Loading…"}
          </p>
        </div>
        <Button size="sm" variant="ghost" onClick={close} aria-label="Close trim window">
          <X size={14} />
        </Button>
      </header>

      <main className="flex min-h-0 flex-1 flex-col gap-3 p-4">
        <div className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-xl border border-line bg-black">
          {source ? (
            <video
              ref={videoRef}
              src={source}
              className="max-h-full max-w-full"
              playsInline
              onLoadedMetadata={onLoaded}
              onTimeUpdate={onTimeUpdate}
              onPause={() => setPlaying(false)}
              onPlay={() => setPlaying(true)}
            />
          ) : (
            <Loader2 className="size-5 animate-spin text-muted" />
          )}
        </div>

        <div className="space-y-3 rounded-xl border border-line bg-surface p-3">
          <div className="flex items-center gap-2 text-[10px] text-muted">
            <span className="w-10 shrink-0 text-right font-mono">{clock(start)}</span>
            <input
              type="range"
              min={0}
              max={Math.max(duration, 1)}
              step={100}
              value={start}
              onChange={(event) => {
                const value = Number(event.target.value);
                setStart(Math.min(value, Math.max(0, end - 200)));
              }}
              aria-label="Trim start"
              className="h-1 flex-1 accent-[var(--color-accent)]"
            />
            <span className="w-10 shrink-0 font-mono">{clock(end)}</span>
          </div>
          <div className="flex items-center gap-2 text-[10px] text-muted">
            <span className="w-10 shrink-0 text-right font-mono">End</span>
            <input
              type="range"
              min={0}
              max={Math.max(duration, 1)}
              step={100}
              value={end}
              onChange={(event) => {
                const value = Number(event.target.value);
                setEnd(Math.max(value, Math.min(duration, start + 200)));
              }}
              aria-label="Trim end"
              className="h-1 flex-1 accent-[var(--color-accent)]"
            />
            <span className="w-10 shrink-0 font-mono">{clock(duration)}</span>
          </div>
          <div className="flex items-center justify-between gap-2">
            <p className="text-[10.5px] text-muted">
              Cuts land on the nearest keyframe; the picture is not re-encoded.
            </p>
            <div className="flex items-center gap-2">
              <Button size="sm" variant="ghost" onClick={preview} disabled={duration <= 0}>
                {playing ? <Pause size={13} /> : <Play size={13} />}
                {playing ? "Pause" : "Preview span"}
              </Button>
              <Button size="sm" onClick={() => void save()} disabled={busy || duration <= 0}>
                {busy ? <Loader2 size={13} className="animate-spin" /> : <Scissors size={13} />}
                {busy ? "Saving…" : "Save trim"}
              </Button>
            </div>
          </div>
        </div>

        {saved ? (
          <div
            role="status"
            className="flex items-center justify-between gap-3 rounded-xl border border-ok/30 bg-ok/10 px-3 py-2 text-[11.5px] text-ok"
          >
            <span className="min-w-0 truncate">
              Saved {saved.fileName} · {formatBytes(saved.bytes)}
            </span>
            <Button size="sm" variant="ghost" onClick={close}>
              Close
            </Button>
          </div>
        ) : null}
        {error ? (
          <p role="alert" className="rounded-xl border border-danger/30 bg-danger/10 px-3 py-2 text-[11.5px] text-danger">
            {error}
          </p>
        ) : null}
        <p className="text-[10px] text-subtle">
          {formatDuration(Math.round(span))} · history keeps both the original and the trim.
        </p>
      </main>
    </div>
  );
}
