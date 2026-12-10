import { Check } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../../lib/bridge";
import type { ToastPayload } from "../../lib/types";

export function Toast() {
  const [payload, setPayload] = useState<ToastPayload | null>(null);

  useEffect(() => {
    let alive = true;
    api
      .toastPayload()
      .then((next) => {
        if (alive) setPayload(next);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  if (!payload) return <div className="h-full w-full bg-transparent" />;

  return (
    <div role="status" aria-live="polite" className="flex h-full w-full animate-toast-in items-end justify-end bg-transparent p-2">
      <div className="flex w-[340px] items-center gap-3 rounded-xl border border-line/80 bg-surface/95 px-3.5 py-3 shadow-[0_16px_40px_rgba(0,0,0,0.45)] backdrop-blur">
        <span className="flex size-7 shrink-0 items-center justify-center rounded-full bg-ok/15 text-ok">
          <Check className="size-4" aria-hidden />
        </span>
        <div className="min-w-0">
          <p className="truncate text-[12px] font-semibold text-fg">{payload.title}</p>
          <p className="truncate text-[11px] text-muted">{payload.body}</p>
        </div>
      </div>
    </div>
  );
}
