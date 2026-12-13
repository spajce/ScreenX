import { AppWindow, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../../lib/bridge";
import type { WindowSummary } from "../../lib/types";

/**
 * Small picker that lists windows from the desktop and starts a recording of
 * the chosen one. Window ids are OS identifiers; the recorder follows the same
 * window until it closes.
 */
export function WindowPickerPage() {
  const [windows, setWindows] = useState<WindowSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<number | null>(null);

  const load = useCallback(() => {
    setWindows(null);
    api
      .windowsList()
      .then(setWindows)
      .catch((reason: unknown) =>
        setError(reason instanceof Error ? reason.message : String(reason)),
      );
  }, []);

  useEffect(() => {
    load();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") void api.closeWindowPicker();
      if (event.key === "r") load();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [load]);

  async function record(window: WindowSummary) {
    setBusyId(window.id);
    setError(null);
    try {
      await api.recordWindow(window.id);
      await api.closeWindowPicker();
    } catch (reason) {
      setBusyId(null);
      setError(reason instanceof Error ? reason.message : String(reason));
    }
  }

  return (
    <div className="flex h-screen flex-col bg-surface text-fg">
      <header
        className="flex items-center gap-3 border-b border-line px-5 py-4"
        data-tauri-drag-region="deep"
      >
        <span className="grid size-8 place-items-center rounded-lg bg-accent/15 text-accent">
          <AppWindow size={16} aria-hidden />
        </span>
        <div className="min-w-0">
          <h1 className="text-[13px] font-semibold">Record a window</h1>
          <p className="truncate text-[11px] text-muted">
            Records this window's own pixels, even where another window covers it.
          </p>
        </div>
        <button
          type="button"
          onClick={load}
          aria-label="Refresh windows"
          className="ml-auto grid size-8 place-items-center rounded-lg text-muted hover:bg-raised hover:text-fg"
        >
          <RefreshCw size={14} aria-hidden />
        </button>
      </header>

      {error ? (
        <p role="alert" className="mx-4 mt-3 rounded-lg bg-danger/10 px-3 py-2 text-[12px] text-danger">
          {error}
        </p>
      ) : null}

      <div className="min-h-0 flex-1 overflow-y-auto p-3">
        {windows === null ? (
          <p className="px-2 py-6 text-center text-[12px] text-muted">Looking for windows…</p>
        ) : windows.length === 0 ? (
          <p className="px-2 py-6 text-center text-[12px] text-muted">
            No capturable windows. Open a document or app, then refresh.
          </p>
        ) : (
          <ul className="space-y-1">
            {windows.map((window) => (
              <li key={window.id}>
                <button
                  type="button"
                  onClick={() => record(window)}
                  disabled={busyId !== null}
                  className="flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left transition-colors hover:bg-raised disabled:opacity-50"
                >
                  <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-raised text-subtle">
                    <AppWindow size={16} aria-hidden />
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[12px] font-medium">
                      {window.title || window.appName || "Window"}
                    </span>
                    <span className="block truncate text-[11px] text-subtle">
                      {window.appName}
                      {window.title ? ` · ${window.title}` : ""}
                    </span>
                  </span>
                  <span className="shrink-0 text-[10px] tabular-nums text-subtle">
                    {window.width} × {window.height}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <footer className="border-t border-line px-5 py-3 text-[10px] text-subtle">
        Esc closes · R refreshes · system audio is included
      </footer>
    </div>
  );
}
