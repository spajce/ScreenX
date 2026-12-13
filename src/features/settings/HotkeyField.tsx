import { useEffect, useState } from "react";
import { RotateCcw } from "lucide-react";

import { Button } from "../../components/ui/Button";
import { Kbd } from "../../components/ui/Kbd";
import { acceleratorFromShortcutEvent, shortcutParts } from "../../lib/keys";
import type { HotkeyConflict } from "../../lib/types";

interface HotkeyFieldProps {
  label: string;
  accelerator: string;
  defaultAccelerator: string;
  conflict?: HotkeyConflict;
  onChange: (accelerator: string) => void;
}

export function HotkeyField({
  label,
  accelerator,
  defaultAccelerator,
  conflict,
  onChange,
}: HotkeyFieldProps) {
  const [recording, setRecording] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    if (!recording) return;

    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        setRecording(false);
        setMessage(null);
        return;
      }
      if (event.key === "Tab") {
        setRecording(false);
        return;
      }

      event.preventDefault();
      event.stopPropagation();
      const next = acceleratorFromShortcutEvent(event);
      if (!next) {
        setMessage("Use ⌃, ⌥, or ⌘ with another key.");
        return;
      }
      onChange(next);
      setRecording(false);
      setMessage(null);
    }

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [recording, onChange]);

  return (
    <div className="flex flex-wrap items-center justify-end gap-2">
      {conflict ? (
        <span className="text-[11.5px] text-danger" id={`${label}-conflict`}>
          In use
        </span>
      ) : null}
      <span className="flex items-center gap-1" aria-label={`${label} shortcut`}>
        {shortcutParts(accelerator).map((part) => (
          <Kbd key={part}>{part}</Kbd>
        ))}
        {recording ? <span className="text-[11.5px] text-muted">Press keys…</span> : null}
      </span>
      {recording ? (
        <Button size="sm" variant="ghost" onClick={() => setRecording(false)}>
          Cancel
        </Button>
      ) : (
        <Button
          size="sm"
          onClick={() => setRecording(true)}
          aria-label={`Change ${label} shortcut`}
          aria-describedby={conflict ? `${label}-conflict` : undefined}
        >
          Change
        </Button>
      )}
      {accelerator !== defaultAccelerator ? (
        <Button
          size="sm"
          variant="ghost"
          aria-label={`Reset ${label} shortcut`}
          title="Reset to default"
          onClick={() => onChange(defaultAccelerator)}
        >
          <RotateCcw className="size-3.5" aria-hidden />
        </Button>
      ) : null}
      {message ? (
        <span role="status" className="w-full text-right text-[11.5px] text-danger">
          {message}
        </span>
      ) : null}
      {recording ? (
        <span role="status" className="sr-only">
          Recording {label} shortcut. Press Escape to cancel.
        </span>
      ) : null}
    </div>
  );
}
