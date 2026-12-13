import { useEffect, useRef, useState } from "react";
import { Camera, Check, ChevronRight, Keyboard, Shield, X } from "lucide-react";

import { Button } from "../../components/ui/Button";
import { Kbd } from "../../components/ui/Kbd";
import { api, AppError } from "../../lib/bridge";
import { formatShortcut, shortcutParts } from "../../lib/keys";
import type { HotkeyConflict, PermissionStatus, Settings } from "../../lib/types";

interface OnboardingProps {
  settings: Settings;
  onFinish: () => void;
  onOpenSettings: () => void;
}

const STEPS = ["Access", "Shortcuts", "Ready"] as const;

export function Onboarding({ settings, onFinish, onOpenSettings }: OnboardingProps) {
  const [step, setStep] = useState(0);
  const [permission, setPermission] = useState<PermissionStatus | null>(null);
  const [permissionBusy, setPermissionBusy] = useState(false);
  const [permissionError, setPermissionError] = useState<string | null>(null);
  const [permissionFailed, setPermissionFailed] = useState(false);
  const [conflicts, setConflicts] = useState<HotkeyConflict[]>([]);
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    heading.current?.focus();
  }, [step]);

  useEffect(() => {
    let cancelled = false;
    void api
      .permissionStatus()
      .then((status) => {
        if (!cancelled) setPermission(status);
      })
      .catch(() => {
        if (cancelled) return;
        setPermissionFailed(true);
        setPermissionError("Could not check screen recording access.");
      });
    void api
      .captureStatus()
      .then((status) => {
        if (!cancelled) setConflicts(status.hotkeyConflicts);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  async function checkPermission() {
    setPermissionBusy(true);
    setPermissionError(null);
    try {
      setPermission(await api.permissionStatus());
      setPermissionFailed(false);
    } catch (cause) {
      setPermissionFailed(true);
      setPermissionError(messageOf(cause));
    } finally {
      setPermissionBusy(false);
    }
  }

  async function requestPermission() {
    setPermissionBusy(true);
    setPermissionError(null);
    try {
      setPermission(await api.requestScreenRecording());
    } catch (cause) {
      setPermissionError(messageOf(cause));
    } finally {
      setPermissionBusy(false);
    }
  }

  async function openPermissionSettings() {
    setPermissionError(null);
    try {
      await api.openScreenRecordingSettings();
    } catch (cause) {
      setPermissionError(messageOf(cause));
    }
  }

  const mac = permission?.platform === "macos";
  const granted =
    permission?.screenRecording === "granted" || permission?.screenRecording === "notRequired";
  const permissionKnown = permission !== null;

  return (
    <div className="flex h-full items-center justify-center p-6">
      <section
        aria-labelledby="onboarding-title"
        className="w-full max-w-xl rounded-panel border border-line bg-surface shadow-[0_18px_60px_rgba(0,0,0,0.28)]"
      >
        <header className="flex items-start justify-between gap-4 border-b border-line px-5 py-4">
          <div>
            <p className="text-[11px] font-medium uppercase tracking-[0.14em] text-subtle">
              First run
            </p>
            <h1
              id="onboarding-title"
              ref={heading}
              tabIndex={-1}
              className="mt-1 text-[17px] font-semibold tracking-[-0.02em] outline-none"
            >
              {STEPS[step]}
            </h1>
          </div>
          <button
            type="button"
            onClick={onFinish}
            className="rounded-md p-1 text-subtle transition-colors hover:bg-raised hover:text-fg focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
            aria-label="Skip setup"
            title="Skip setup"
          >
            <X className="size-4" aria-hidden />
          </button>
        </header>

        <div className="px-5 py-5">
          {step === 0 ? (
            <div className="space-y-4">
              <div className="flex items-start gap-3">
                <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-control border border-line bg-raised">
                  <Shield className="size-4 text-muted" aria-hidden />
                </span>
                <div className="min-w-0">
                  <h2 className="text-[13.5px] font-medium">Screen Recording</h2>
                  <p className="mt-1 text-[12px] leading-relaxed text-muted">
                    {mac
                      ? "macOS only lets apps read the screen after you allow it. ScreenX never records in the background."
                      : "This platform does not require a separate screen recording permission."}
                  </p>
                </div>
              </div>

              {mac ? (
                <div
                  className={
                    granted
                      ? "rounded-control border border-ok/25 bg-ok/5 px-3 py-2.5 text-[12px]"
                      : "rounded-control border border-warn/25 bg-warn/5 px-3 py-2.5 text-[12px]"
                  }
                  aria-live="polite"
                >
                  {granted ? (
                    <span className="flex items-center gap-2 text-ok">
                      <Check className="size-3.5" aria-hidden />
                      Screen Recording is on.
                    </span>
                  ) : (
                    <span>
                      Screen Recording is off. Turn it on, then quit and reopen ScreenX so macOS can
                      apply it.
                    </span>
                  )}
                </div>
              ) : null}

              {permissionError ? (
                <p role="status" className="text-[11.5px] text-danger">
                  {permissionError}
                </p>
              ) : null}

              <div className="flex flex-wrap items-center gap-2">
                {!permissionKnown ? (
                  permissionFailed ? (
                    <>
                      <Button size="sm" variant="primary" onClick={() => setStep(1)}>
                        Continue without checking
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={permissionBusy}
                        onClick={() => void checkPermission()}
                      >
                        Retry
                      </Button>
                    </>
                  ) : (
                    <Button size="sm" variant="primary" disabled>
                      Checking access…
                    </Button>
                  )
                ) : mac && !granted ? (
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={permissionBusy}
                    onClick={() => void requestPermission()}
                  >
                    {permissionBusy ? "Asking…" : "Request access"}
                  </Button>
                ) : (
                  <Button size="sm" variant="primary" onClick={() => setStep(1)}>
                    Continue
                    <ChevronRight className="size-3.5" aria-hidden />
                  </Button>
                )}
                {mac && !granted ? (
                  <>
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => void openPermissionSettings()}
                    >
                      Open System Settings
                    </Button>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={permissionBusy}
                      onClick={() => void checkPermission()}
                    >
                      Check again
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => setStep(1)}>
                      Not now
                    </Button>
                  </>
                ) : null}
              </div>
            </div>
          ) : null}

          {step === 1 ? (
            <div className="space-y-4">
              <div className="flex items-start gap-3">
                <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-control border border-line bg-raised">
                  <Keyboard className="size-4 text-muted" aria-hidden />
                </span>
                <div>
                  <h2 className="text-[13.5px] font-medium">Global shortcuts</h2>
                  <p className="mt-1 text-[12px] leading-relaxed text-muted">
                    These work from any app. You can change them in Settings.
                  </p>
                </div>
              </div>

              <div className="space-y-2">
                <ShortcutRow label="Region" accelerator={settings.captureHotkey} />
                <ShortcutRow label="Record" accelerator={settings.recordHotkey} />
              </div>

              {conflicts.length > 0 ? (
                <div
                  role="alert"
                  className="rounded-control border border-danger/25 bg-danger/10 px-3 py-2.5 text-[12px]"
                >
                  <p className="text-fg">
                    {conflicts
                      .map((conflict) => `${formatShortcut(conflict.accelerator)} is already used`)
                      .join(". ")}
                    . ScreenX left that shortcut unbound.
                  </p>
                  <Button className="mt-2" size="sm" onClick={onOpenSettings}>
                    Choose another shortcut
                  </Button>
                </div>
              ) : null}

              <div className="flex items-center justify-between gap-2">
                <Button size="sm" variant="ghost" onClick={() => setStep(0)}>
                  Back
                </Button>
                <Button size="sm" variant="primary" onClick={() => setStep(2)}>
                  Continue
                  <ChevronRight className="size-3.5" aria-hidden />
                </Button>
              </div>
            </div>
          ) : null}

          {step === 2 ? (
            <div className="space-y-4">
              <div className="flex items-start gap-3">
                <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-control border border-ok/25 bg-ok/10">
                  <Camera className="size-4 text-ok" aria-hidden />
                </span>
                <div>
                  <h2 className="text-[13.5px] font-medium">You are ready</h2>
                  <p className="mt-1 text-[12px] leading-relaxed text-muted">
                    Capture a region, mark it up, pin it above your work, or record a short clip.
                    Everything stays on this device.
                  </p>
                </div>
              </div>

              <ul className="space-y-1.5 text-[12px] text-muted">
                <li className="flex items-center gap-2">
                  <Check className="size-3.5 text-ok" aria-hidden />
                  {formatShortcut(settings.captureHotkey)} captures a region.
                </li>
                <li className="flex items-center gap-2">
                  <Check className="size-3.5 text-ok" aria-hidden />
                  {formatShortcut(settings.recordHotkey)} starts a recording.
                </li>
                <li className="flex items-center gap-2">
                  <Check className="size-3.5 text-ok" aria-hidden />
                  History, tools, and preferences live in the rail.
                </li>
              </ul>

              <div className="flex items-center justify-between gap-2">
                <Button size="sm" variant="ghost" onClick={() => setStep(1)}>
                  Back
                </Button>
                <Button size="sm" variant="primary" onClick={onFinish}>
                  Start using ScreenX
                </Button>
              </div>
            </div>
          ) : null}
        </div>

        <footer className="flex items-center justify-between border-t border-line px-5 py-3">
          <ol className="flex items-center gap-1.5" aria-label="Onboarding progress">
            {STEPS.map((label, index) => (
              <li
                key={label}
                aria-current={index === step ? "step" : undefined}
                className={
                  index === step
                    ? "h-1.5 w-6 rounded-full bg-accent"
                    : "h-1.5 w-1.5 rounded-full bg-line-strong"
                }
              >
                <span className="sr-only">{label}</span>
              </li>
            ))}
          </ol>
          <button
            type="button"
            onClick={onFinish}
            className="text-[11.5px] text-subtle underline-offset-2 hover:text-fg hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
          >
            Skip setup
          </button>
        </footer>
      </section>
    </div>
  );
}

function ShortcutRow({ label, accelerator }: { label: string; accelerator: string }) {
  return (
    <div className="flex items-center justify-between rounded-control border border-line px-3 py-2">
      <span className="text-[12.5px]">{label}</span>
      <span className="flex items-center gap-1">
        {shortcutParts(accelerator).map((part) => (
          <Kbd key={part}>{part}</Kbd>
        ))}
      </span>
    </div>
  );
}

function messageOf(cause: unknown): string {
  return cause instanceof AppError ? cause.message : String(cause);
}
