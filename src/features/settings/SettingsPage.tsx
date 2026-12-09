import { useEffect, useRef, useState } from "react";
import {
  ExternalLink,
  Folder,
  Info,
  Laptop,
  Moon,
  Shield,
  Sun,
  Check,
} from "lucide-react";
import { api, AppError } from "../../lib/bridge";
import type { AppInfo, Settings, Theme } from "../../lib/types";
import { DEFAULT_SETTINGS } from "../../lib/types";
import { applyTheme } from "../../lib/theme";
import { Button } from "../../components/ui/Button";
import { Kbd } from "../../components/ui/Kbd";
import { Row, Section } from "../../components/ui/Section";
import { Segmented } from "../../components/ui/Segmented";
import { Switch } from "../../components/ui/Switch";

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

function retentionValue(settings: Settings): string {
  return settings.retentionDays == null ? "forever" : String(settings.retentionDays);
}

export function SettingsPage({ appInfo }: { appInfo: AppInfo | null }) {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [savedTick, setSavedTick] = useState(0);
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
      })
      .catch((cause: unknown) => {
        if (!cancelled) {
          setError(cause instanceof AppError ? cause : new AppError({ code: "UNKNOWN", message: String(cause) }));
        }
      });
    return () => {
      cancelled = true;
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
        .then(() => {
          setSavedTick((tick) => tick + 1);
          setError(null);
        })
        .catch((cause: unknown) => {
          setError(cause instanceof AppError ? cause : new AppError({ code: "UNKNOWN", message: String(cause) }));
        });
    }, 250);
    return () => window.clearTimeout(timer);
  }, [settings]);

  function update(patch: Partial<Settings>) {
    setSettings((current) => (current ? { ...current, ...patch } : current));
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
          <p className="mt-0.5 text-[12px] text-muted">Stored locally. Nothing leaves this machine.</p>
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
          <Row label="Save folder" hint={settings.saveDir ?? "Pictures/ScreenX (default)"}>
            <Button size="sm" disabled title="Folder picker arrives with the dialog plugin">
              <Folder className="size-3.5" aria-hidden />
              Choose…
            </Button>
          </Row>
          <Row label="Copy to clipboard" hint="The fast path — release, then paste.">
            <Switch
              label="Copy to clipboard on capture"
              checked={settings.copyOnCapture}
              onCheckedChange={(checked) => update({ copyOnCapture: checked })}
            />
          </Row>
          <Row label="Open the editor after capture" hint="Off by default; Enter always copies.">
            <Switch
              label="Open the editor after capture"
              checked={settings.openEditorOnCapture}
              onCheckedChange={(checked) => update({ openEditorOnCapture: checked })}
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

        <Section title="History" description="Older captures move to the trash, never disappear silently.">
          <Row label="Retention" hint="Applies to saved files, not pinned items.">
            <select
              aria-label="Retention period"
              value={retentionValue(settings)}
              onChange={(event) => {
                const value = event.target.value;
                update({ retentionDays: value === "forever" ? null : Number(value) });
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
          <Row label="Launch at login" hint="Arrives with the autostart plugin.">
            <Switch
              label="Launch at login"
              checked={settings.launchAtLogin}
              disabled
              onCheckedChange={(checked) => update({ launchAtLogin: checked })}
            />
          </Row>
        </Section>

        <Section title="Capture" description="Global shortcuts; conflicts are detected before they are saved.">
          <Row label="Region" hint="Drag, release, copied.">
            <span className="flex items-center gap-1">
              <Kbd>⌃</Kbd>
              <Kbd>⌥</Kbd>
              <Kbd>⌘</Kbd>
              <Kbd>3</Kbd>
            </span>
          </Row>
          <Row label="Window" hint="Click a window to grab it.">
            <span className="flex items-center gap-1">
              <Kbd>⌃</Kbd>
              <Kbd>⌥</Kbd>
              <Kbd>⌘</Kbd>
              <Kbd>4</Kbd>
            </span>
          </Row>
          <Row label="Record" hint="Opens the recorder HUD, not an overlay.">
            <span className="flex items-center gap-1">
              <Kbd>⌃</Kbd>
              <Kbd>⌥</Kbd>
              <Kbd>⌘</Kbd>
              <Kbd>5</Kbd>
            </span>
          </Row>
        </Section>

        <Section title="About">
          <Row label="ScreenX" hint={appInfo ? `v${appInfo.version} · ${appInfo.os} ${appInfo.arch}` : "Prototype"}>
            <span className="flex items-center gap-1.5 text-[11.5px] text-subtle">
              <Info className="size-3.5" aria-hidden />
              Prototype
            </span>
          </Row>
          <Row label="Data folder" hint="Captures, thumbnails, drafts, models, logs.">
            <code className="max-w-[280px] truncate font-mono text-[11.5px] text-muted" title={appInfo?.dataDir}>
              {appInfo?.dataDir ?? "—"}
            </code>
          </Row>
          <Row label="Privacy" hint="No cloud, no analytics, no telemetry — network is used only for model downloads.">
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
