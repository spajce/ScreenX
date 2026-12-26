import { useEffect, useRef, useState } from "react";
import {
  RefreshCw,
  ExternalLink,
  Folder,
  Info,
  Laptop,
  Moon,
  Shield,
  Sun,
  Check,
} from "lucide-react";
import { api, AppError, inTauri } from "../../lib/bridge";
import { CAPTURE_ACCELERATOR, RECORD_ACCELERATOR } from "../../lib/keys";
import type {
  AppInfo,
  CaptureStatus,
  HotkeyConflict,
  PermissionStatus,
  Settings,
  Theme,
} from "../../lib/types";
import { DEFAULT_SETTINGS } from "../../lib/types";
import { applyTheme } from "../../lib/theme";
import { Button } from "../../components/ui/Button";
import { Row, Section } from "../../components/ui/Section";
import { Segmented } from "../../components/ui/Segmented";
import { Switch } from "../../components/ui/Switch";
import { HotkeyField } from "./HotkeyField";

const THEME_OPTIONS: ReadonlyArray<{ value: Theme; label: string }> = [
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
  { value: "system", label: "System" },
];

const RETENTION_OPTIONS: ReadonlyArray<{ value: string; label: string }> = [
  { value: "forever", label: "Keep forever" },
  { value: "7", label: "7 days" },
  { value: "30", label: "30 days" },
  { value: "90", label: "90 days" },
];

export function SettingsPage({
  appInfo,
  onHotkeyStatus,
}: {
  appInfo: AppInfo | null;
  onHotkeyStatus?: (status: CaptureStatus) => void;
}) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [savedTick, setSavedTick] = useState(0);
  const [conflicts, setConflicts] = useState<HotkeyConflict[]>([]);
  const [permission, setPermission] = useState<PermissionStatus | null>(null);
  const [permissionBusy, setPermissionBusy] = useState(false);
  const [permissionError, setPermissionError] = useState<string | null>(null);
  const [launchAtLogin, setLaunchAtLogin] = useState<boolean | null>(null);
  const [launchBusy, setLaunchBusy] = useState(false);
  const [launchError, setLaunchError] = useState<string | null>(null);
  const skipSave = useRef(true);

  useEffect(() => {
    let cancelled = false;
    api
      .getSettings()
      .then((loaded) => {
        if (cancelled) return;
        setSettings({ ...DEFAULT_SETTINGS, ...loaded });
        applyTheme(loaded.theme);
        skipSave.current = true;
        void api
          .captureStatus()
          .then((status) => {
            setConflicts(status.hotkeyConflicts);
            onHotkeyStatus?.(status);
          })
          .catch(() => undefined);
        void api
          .launchAtLogin()
          .then(setLaunchAtLogin)
          .catch(() => undefined);
        void api
          .permissionStatus()
          .then(setPermission)
          .catch(() => undefined);
      })
      .catch((cause: unknown) => {
        if (!cancelled) {
          setError(
            cause instanceof AppError
              ? cause
              : new AppError({ code: "UNKNOWN", message: String(cause) }),
          );
        }
      });
    return () => {
      cancelled = true;
    };
  }, [onHotkeyStatus]);

  useEffect(() => {
    if (!inTauri()) return;
    let alive = true;
    let unlisten: (() => void) | undefined;
    void import("@tauri-apps/api/event").then(async ({ listen }) => {
      const stop = await listen<boolean>("settings://launch-at-login", (event) => {
        if (!alive) return;
        setLaunchAtLogin(event.payload);
        setLaunchError(null);
        setSettings((current) =>
          current && current.launchAtLogin !== event.payload
            ? { ...current, launchAtLogin: event.payload }
            : current,
        );
      });
      if (alive) {
        unlisten = stop;
      } else {
        stop();
      }
    });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    if (!settings) return;
    applyTheme(settings.theme);
    if (skipSave.current) {
      skipSave.current = false;
      return;
    }
    const timer = window.setTimeout(() => {
      api
        .setSettings(settings)
        .then(async () => {
          setSavedTick((tick) => tick + 1);
          setError(null);
          const status = await api.captureStatus().catch(() => null);
          if (status) {
            setConflicts(status.hotkeyConflicts);
            onHotkeyStatus?.(status);
          }
        })
        .catch((cause: unknown) => {
          setError(
            cause instanceof AppError
              ? cause
              : new AppError({ code: "UNKNOWN", message: String(cause) }),
          );
        });
    }, 250);
    return () => window.clearTimeout(timer);
  }, [settings, onHotkeyStatus]);

  function update(patch: Partial<Settings>) {
    setSavedTick(0);
    setSettings((current) => (current ? { ...current, ...patch } : current));
  }

  async function toggleLaunchAtLogin(enabled: boolean) {
    setLaunchBusy(true);
    setLaunchError(null);
    try {
      const actual = await api.setLaunchAtLogin(enabled);
      setLaunchAtLogin(actual);
      update({ launchAtLogin: actual });
      if (actual !== enabled) {
        setLaunchError("The system did not confirm the change.");
      }
    } catch (cause) {
      setLaunchError(cause instanceof AppError ? cause.message : String(cause));
    } finally {
      setLaunchBusy(false);
    }
  }

  async function refreshPermission() {
    setPermissionBusy(true);
    setPermissionError(null);
    try {
      setPermission(await api.permissionStatus());
    } catch (cause) {
      setPermissionError(cause instanceof AppError ? cause.message : String(cause));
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
      setPermissionError(cause instanceof AppError ? cause.message : String(cause));
    } finally {
      setPermissionBusy(false);
    }
  }

  async function openPermissionSettings() {
    setPermissionError(null);
    try {
      await api.openScreenRecordingSettings();
    } catch (cause) {
      setPermissionError(cause instanceof AppError ? cause.message : String(cause));
    }
  }

  if (error) {
    return (
      <div className="m-6 rounded-panel border border-danger/30 bg-danger/10 px-4 py-3">
        <p className="text-[13px] font-medium text-danger">Settings did not load.</p>
        <p className="mt-1 text-[12px] text-muted">{error.message}</p>
        <Button className="mt-3" size="sm" onClick={() => window.location.reload()}>
          Reload window
        </Button>
      </div>
    );
  }

  if (!settings) {
    return <div className="p-6 text-[13px] text-subtle">Loading settings…</div>;
  }

  return (
    <div className="mx-auto flex h-full w-full max-w-3xl flex-col overflow-y-auto px-5 pb-10 pt-4">
      <header className="mb-4 flex items-end justify-between">
        <div>
          <h1 className="text-[17px] font-semibold tracking-[-0.02em]">Settings</h1>
          <p className="mt-0.5 text-[12px] text-muted">
            Stored locally. Nothing leaves this machine.
          </p>
        </div>
        <span className="flex items-center gap-1.5 text-[11.5px] text-subtle" aria-live="polite">
          {savedTick > 0 ? (
            <>
              <Check className="size-3.5 text-ok" aria-hidden />
              Saved
            </>
          ) : (
            "Changes save automatically"
          )}
        </span>
      </header>

      <div className="space-y-4">
        <Section title="General" description="What happens right after a capture.">
          <Row label="Save folder" hint={settings.saveDirectory || "Pictures/ScreenX (default)"}>
            <Button size="sm" disabled title="Folder picker arrives with the dialog plugin">
              <Folder className="size-3.5" aria-hidden />
              Choose…
            </Button>
          </Row>
          <Row label="Copy to clipboard" hint="The fast path — release, then paste.">
            <Switch
              label="Copy to clipboard on capture"
              checked={settings.clipboardAfterCapture}
              onCheckedChange={(checked) => update({ clipboardAfterCapture: checked })}
            />
          </Row>
          <Row label="Open the editor after capture" hint="Off by default; Enter always copies.">
            <Switch
              label="Open the editor after capture"
              checked={settings.autoOpenEditor}
              onCheckedChange={(checked) => update({ autoOpenEditor: checked })}
            />
          </Row>
          <Row label="Play a shutter sound" hint="Quiet by default.">
            <Switch
              label="Play a shutter sound"
              checked={settings.playSound}
              onCheckedChange={(checked) => update({ playSound: checked })}
            />
          </Row>
        </Section>

        <Section title="Startup" description="How ScreenX starts with your computer.">
          <Row label="Launch at login" hint="Starts ScreenX when you sign in.">
            <Switch
              label="Launch at login"
              checked={launchAtLogin ?? settings.launchAtLogin}
              disabled={launchBusy}
              onCheckedChange={(checked) => void toggleLaunchAtLogin(checked)}
            />
          </Row>
          {launchError ? (
            <p role="status" className="px-4 py-2 text-[11.5px] text-danger">
              {launchError}
            </p>
          ) : null}
        </Section>

        <Section title="Appearance">
          <Row label="Theme" hint="Dark is the shipping default.">
            <Segmented
              label="Theme"
              value={settings.theme}
              options={THEME_OPTIONS}
              onChange={(theme) => update({ theme })}
            />
          </Row>
        </Section>

        <Section
          title="History"
          description="Older captures move to the trash, never disappear silently."
        >
          <Row label="Retention" hint="Applies to saved files, not pinned items.">
            <select
              aria-label="Retention period"
              value={settings.retentionDays}
              onChange={(event) => {
                const value = event.target.value;
                update({ retentionDays: value });
              }}
              className="h-8 rounded-control border border-line bg-surface px-2 text-[12.5px] text-fg focus:border-line-strong focus:outline-none"
            >
              {RETENTION_OPTIONS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </Row>
        </Section>

        {permission?.platform === "macos" ? (
          <Section
            title="Permissions"
            description="macOS asks for screen recording access once; ScreenX cannot capture without it."
          >
            <Row
              label="Screen Recording"
              hint={
                permission.screenRecording === "granted"
                  ? "On. Captures can read the screen."
                  : "Off. Turn it on, then quit and reopen ScreenX."
              }
            >
              <span
                className={
                  permission.screenRecording === "granted"
                    ? "text-[12px] text-ok"
                    : "text-[12px] text-warn"
                }
              >
                {permission.screenRecording === "granted" ? "On" : "Off"}
              </span>
              <Button
                size="sm"
                disabled={permissionBusy || permission.screenRecording === "granted"}
                onClick={() => void requestPermission()}
              >
                {permissionBusy ? "Checking…" : "Request access"}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => void openPermissionSettings()}>
                Open Settings
              </Button>
              <Button
                size="sm"
                variant="ghost"
                aria-label="Recheck screen recording permission"
                title="Recheck"
                onClick={() => void refreshPermission()}
              >
                <RefreshCw className="size-3.5" aria-hidden />
              </Button>
            </Row>
            {permissionError ? (
              <p role="status" className="px-4 py-2 text-[11.5px] text-danger">
                {permissionError}
              </p>
            ) : null}
          </Section>
        ) : null}

        <Section
          title="Capture"
          description="Global shortcuts. If another app already owns one, ScreenX leaves it unbound."
        >
          {conflicts.length > 0 ? (
            <div
              role="alert"
              className="border-b border-danger/25 bg-danger/10 px-4 py-2.5 text-[11.5px]"
            >
              {conflicts.map((conflict) => (
                <p key={conflict.action}>
                  {conflict.accelerator} is already used by another app. Choose a different shortcut
                  below; ScreenX will not take it from the other app.
                </p>
              ))}
            </div>
          ) : null}
          <Row label="Region" hint="Drag, release, copied.">
            <HotkeyField
              label="Region"
              accelerator={settings.captureHotkey}
              defaultAccelerator={CAPTURE_ACCELERATOR}
              conflict={conflicts.find((conflict) => conflict.action === "capture")}
              onChange={(captureHotkey) => update({ captureHotkey })}
            />
          </Row>
          <Row label="Record a region" hint="Saves a GIF, up to 10 seconds.">
            <HotkeyField
              label="Record"
              accelerator={settings.recordHotkey}
              defaultAccelerator={RECORD_ACCELERATOR}
              conflict={conflicts.find((conflict) => conflict.action === "record")}
              onChange={(recordHotkey) => update({ recordHotkey })}
            />
          </Row>
        </Section>

        <Section title="About">
          <Row
            label="ScreenX"
            hint={appInfo ? `v${appInfo.version} · ${appInfo.os} ${appInfo.arch}` : "Desktop"}
          >
            <span className="flex items-center gap-1.5 text-[11.5px] text-subtle">
              <Info className="size-3.5" aria-hidden />
              Desktop
            </span>
          </Row>
          <Row label="Data folder" hint="Captures, thumbnails, drafts, models, logs.">
            <code
              className="max-w-[280px] truncate font-mono text-[11.5px] text-muted"
              title={appInfo?.dataDir}
            >
              {appInfo?.dataDir ?? "—"}
            </code>
          </Row>
          <Row
            label="Privacy"
            hint="No cloud, no analytics, no telemetry — network is used only for model downloads."
          >
            <Shield className="size-4 text-subtle" aria-hidden />
          </Row>
          <Row label="Licenses" hint="MIT OR Apache-2.0; third-party notices ship with the app.">
            <Button size="sm" disabled title="Licenses screen arrives in M6">
              <ExternalLink className="size-3.5" aria-hidden />
              Open
            </Button>
          </Row>
        </Section>
      </div>

      <p className="mt-4 flex items-center gap-1.5 text-[11px] text-subtle">
        <Laptop className="size-3.5" aria-hidden />
        Settings live in <code className="font-mono">settings.json</code> in the data folder.
        <Moon className="ml-2 size-3.5" aria-hidden />
        <Sun className="size-3.5" aria-hidden />
      </p>
    </div>
  );
}
