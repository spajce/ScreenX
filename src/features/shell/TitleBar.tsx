import clsx from "clsx";
import { Camera, Video } from "lucide-react";
import { inTauri } from "../../lib/bridge";
import { CAPTURE_ACCELERATOR, formatShortcut, shortcutParts } from "../../lib/keys";
import { Button } from "../../components/ui/Button";
import { Kbd } from "../../components/ui/Kbd";

interface TitleBarProps {
  query: string;
  onCapture: () => void;
  onRecord: () => void;
  captureDisabled: boolean;
}

export function TitleBar({ query, onCapture, onRecord, captureDisabled }: TitleBarProps) {
  const mac = typeof navigator !== "undefined" && /Macintosh/.test(navigator.userAgent);
  return (
    <header
      data-tauri-drag-region="deep"
      className={clsx(
        "flex h-11 shrink-0 items-center gap-3 border-b border-line bg-canvas/80 pr-4 backdrop-blur",
        mac ? "pl-[82px]" : "pl-4",
      )}
    >
      <div data-tauri-drag-region className="flex items-center gap-2">
        <span className="text-[12.5px] font-semibold tracking-[-0.01em]">ScreenX</span>
      </div>

      <span data-tauri-drag-region className="min-w-0 flex-1 truncate text-[11.5px] text-subtle">
        {query}
      </span>

      <div className="flex items-center gap-2">
        {inTauri() ? null : (
          <span
            className="rounded-full border border-warn/30 bg-warn/10 px-2 py-0.5 text-[10.5px] font-medium text-warn"
            title="Running in a browser: data comes from the mock bridge"
          >
            Preview mode
          </span>
        )}
        <span className="hidden items-center gap-1 md:flex">
          {shortcutParts(CAPTURE_ACCELERATOR).map((part) => (
            <Kbd key={part}>{part}</Kbd>
          ))}
          <span className="ml-1 text-[11px] text-subtle">region</span>
        </span>
        <Button
          variant="primary"
          size="sm"
          disabled={captureDisabled}
          onClick={onCapture}
          title={
            captureDisabled
              ? "Capture runs in the desktop window (pnpm tauri dev)"
              : `Capture a region (${formatShortcut(CAPTURE_ACCELERATOR)})`
          }
          leading={<Camera className="size-3.5" aria-hidden />}
          className={clsx("gap-1.5")}
        >
          Capture
        </Button>
        <Button
          variant="secondary"
          size="sm"
          disabled={captureDisabled}
          onClick={onRecord}
          title={
            captureDisabled
              ? "Recording runs in the desktop window (pnpm tauri dev)"
              : "Record a region"
          }
          leading={<Video className="size-3.5" aria-hidden />}
          className={clsx("gap-1.5")}
        >
          Record
        </Button>
      </div>
    </header>
  );
}
