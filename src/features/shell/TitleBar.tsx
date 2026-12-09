import clsx from "clsx";
import { Camera } from "lucide-react";
import { inTauri } from "../../lib/bridge";
import { Button } from "../../components/ui/Button";
import { Kbd } from "../../components/ui/Kbd";

interface TitleBarProps {
  query: string;
  onCapture: () => void;
  captureDisabled: boolean;
}

export function TitleBar({ query, onCapture, captureDisabled }: TitleBarProps) {
  return (
    <header
      data-tauri-drag-region
      className="flex h-11 shrink-0 items-center gap-3 border-b border-line bg-canvas/80 px-4 backdrop-blur"
    >
      <div data-tauri-drag-region className="flex items-center gap-2">
        <span className="text-[12.5px] font-semibold tracking-[-0.01em]">ScreenX</span>
        <span className="rounded-full border border-line px-1.5 py-px text-[10px] font-medium uppercase tracking-[0.06em] text-subtle">
          Prototype
        </span>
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
          <Kbd>⌃</Kbd>
          <Kbd>⌥</Kbd>
          <Kbd>⌘</Kbd>
          <Kbd>3</Kbd>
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
              : "Capture a region (⌃⌥⌘3)"
          }
          leading={<Camera className="size-3.5" aria-hidden />}
          className={clsx("gap-1.5")}
        >
          Capture
        </Button>
      </div>
    </header>
  );
}
