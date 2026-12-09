import { Monitor } from "lucide-react";
import type { AppInfo, MonitorInfo } from "../../lib/types";

export function StatusBar({
  monitors,
  appInfo,
  storageLabel,
}: {
  monitors: MonitorInfo[] | null;
  appInfo: AppInfo | null;
  storageLabel: string;
}) {
  const primary = monitors?.find((monitor) => monitor.isPrimary) ?? monitors?.[0];
  return (
    <footer className="flex h-7 shrink-0 items-center gap-3 border-t border-line px-4 text-[11px] text-subtle">
      <span className="flex items-center gap-1.5">
        <Monitor className="size-3" aria-hidden />
        {monitors === null
          ? "Detecting displays…"
          : `${monitors.length} ${monitors.length === 1 ? "display" : "displays"}`}
        {primary ? (
          <span className="font-mono">
            {primary.width} × {primary.height} @{primary.scaleFactor}×
          </span>
        ) : null}
      </span>
      <span className="ml-auto font-mono">{storageLabel}</span>
      <span>
        {appInfo ? `v${appInfo.version} · ${appInfo.os}/${appInfo.arch}` : "connecting…"}
      </span>
    </footer>
  );
}
