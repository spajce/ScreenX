import { X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, inTauri } from "./lib/bridge";
import { applyTheme } from "./lib/theme";
import type {
  AppErrorPayload,
  AppInfo,
  CaptureStatus,
  MonitorInfo,
  Page,
  Settings,
  ToolRun,
  TrayTarget,
} from "./lib/types";
import { Rail } from "./features/shell/Rail";
import { TitleBar } from "./features/shell/TitleBar";
import { StatusBar } from "./features/shell/StatusBar";
import { HistoryPage } from "./features/history/HistoryPage";
import { Onboarding } from "./features/onboarding/Onboarding";
import { SettingsPage } from "./features/settings/SettingsPage";
import { ToolsPage } from "./features/tools/ToolsPage";

const SUBTITLE = "Screenshots and screen recording, without the friction.";

function pageFromHash(): Page {
  const hash = window.location.hash.replace(/^#\/?/, "").split("?")[0];
  return hash === "tools" || hash === "settings" ? hash : "history";
}

function toPayload(reason: unknown): AppErrorPayload {
  if (reason && typeof reason === "object" && "message" in reason) {
    const error = reason as { code?: string; message: string; hint?: string };
    return {
      code: error.code ?? "UNKNOWN",
      message: error.message,
      hint: error.hint,
    };
  }
  return { code: "UNKNOWN", message: String(reason) };
}

export default function App() {
  const [page, setPage] = useState<Page>(pageFromHash);
  const [monitors, setMonitors] = useState<MonitorInfo[] | null>(null);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [banner, setBanner] = useState<AppErrorPayload | null>(null);
  const [hotkeyBanner, setHotkeyBanner] = useState<AppErrorPayload | null>(null);
  const [historyVersion, setHistoryVersion] = useState(0);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [onboardingDismissed, setOnboardingDismissed] = useState(false);
  const [toolRun, setToolRun] = useState<ToolRun | null>(null);
  const toolRunSequence = useRef(0);

  useEffect(() => {
    const sync = () => setPage(pageFromHash());
    window.addEventListener("hashchange", sync);
    return () => window.removeEventListener("hashchange", sync);
  }, []);

  useEffect(() => {
    let cancelled = false;

    api
      .monitors()
      .then((list) => {
        if (!cancelled) setMonitors(list);
      })
      .catch(() => {
        if (!cancelled) setMonitors([]);
      });

    api
      .appInfo()
      .then((info) => {
        if (!cancelled) setAppInfo(info);
      })
      .catch(() => undefined);

    api
      .getSettings()
      .then((loaded) => {
        if (cancelled) return;
        setSettings(loaded);
        applyTheme(loaded.theme);
      })
      .catch(() => applyTheme("dark"));

    api
      .captureStatus()
      .then((status) => {
        if (!cancelled && status.hotkeyError) {
          setHotkeyBanner({
            code: "HOTKEY_CONFLICT",
            message: "A global shortcut is unavailable.",
            hint: status.hotkeyError,
          });
        }
      })
      .catch(() => undefined);

    return () => {
      cancelled = true;
    };
  }, []);

  const finishOnboarding = useCallback(() => {
    setOnboardingDismissed(true);
    if (!settings) return;
    const next = { ...settings, onboarded: true };
    setSettings(next);
    api.setSettings(next).catch((reason: unknown) => setBanner(toPayload(reason)));
  }, [settings]);

  const openSettingsFromOnboarding = useCallback(() => {
    setOnboardingDismissed(true);
    setPage("settings");
  }, []);

  const updateHotkeyStatus = useCallback((status: CaptureStatus) => {
    setHotkeyBanner(
      status.hotkeyError
        ? {
            code: "HOTKEY_CONFLICT",
            message: "A global shortcut is unavailable.",
            hint: status.hotkeyError,
          }
        : null,
    );
  }, []);

  const handleTrayTarget = useCallback((target: TrayTarget) => {
    setOnboardingDismissed(true);
    if (target.page === "history") {
      window.location.hash = target.previewId
        ? `preview=${encodeURIComponent(target.previewId)}`
        : "";
      setPage("history");
    } else if (target.page === "tools") {
      toolRunSequence.current += 1;
      setToolRun({ tool: target.tool, nonce: toolRunSequence.current });
      window.location.hash = "tools";
      setPage("tools");
    } else {
      window.location.hash = "settings";
      setPage("settings");
    }
  }, []);

  const clearToolRun = useCallback((nonce: number) => {
    setToolRun((current) => (current?.nonce === nonce ? null : current));
  }, []);

  useEffect(() => {
    if (!inTauri()) return;
    let unlisten: (() => void) | undefined;
    let alive = true;

    const stops: Array<() => void> = [];
    void import("@tauri-apps/api/event").then(async ({ listen }) => {
      const stopError = await listen<AppErrorPayload>("capture://error", (event) => {
        if (alive) setBanner(event.payload);
      });
      const stopCommitted = await listen("capture://committed", () => {
        if (!alive) return;
        setHistoryVersion((version) => version + 1);
        setPage("history");
      });
      const stopTray = await listen<TrayTarget>("tray://navigate", (event) => {
        if (alive) handleTrayTarget(event.payload);
      });
      if (alive) {
        stops.push(stopError, stopCommitted, stopTray);
        unlisten = () => {
          for (const stop of stops) stop();
        };
      } else {
        stopError();
        stopCommitted();
        stopTray();
      }
    });

    return () => {
      alive = false;
      unlisten?.();
    };
  }, [handleTrayTarget]);

  const startCapture = useCallback(() => {
    api.beginCapture("region").catch((reason: unknown) => setBanner(toPayload(reason)));
  }, []);

  const startRecord = useCallback(() => {
    api.beginCapture("record").catch((reason: unknown) => setBanner(toPayload(reason)));
  }, []);

  const showOnboarding = settings !== null && !settings.onboarded && !onboardingDismissed;
  const activeBanner = banner ?? hotkeyBanner;
  const navigate = useCallback(
    (next: Page) => {
      if (showOnboarding) setOnboardingDismissed(true);
      setPage(next);
    },
    [showOnboarding],
  );

  return (
    <div className="flex h-full min-h-0 bg-canvas text-fg">
      <Rail page={page} onNavigate={navigate} />
      <div className="flex min-w-0 flex-1 flex-col">
        <TitleBar
          query={SUBTITLE}
          onCapture={startCapture}
          onRecord={startRecord}
          captureDisabled={!inTauri()}
        />
        {activeBanner ? (
          <Banner
            banner={activeBanner}
            onDismiss={() => {
              setBanner(null);
              setHotkeyBanner(null);
            }}
          />
        ) : null}
        <main className="min-h-0 flex-1 overflow-hidden">
          {showOnboarding ? (
            <Onboarding
              settings={settings}
              onFinish={finishOnboarding}
              onOpenSettings={openSettingsFromOnboarding}
            />
          ) : page === "history" ? (
            <HistoryPage refreshKey={historyVersion} />
          ) : page === "tools" ? (
            <ToolsPage run={toolRun} onRunHandled={clearToolRun} />
          ) : (
            <SettingsPage appInfo={appInfo} onHotkeyStatus={updateHotkeyStatus} />
          )}
        </main>
        <StatusBar monitors={monitors} appInfo={appInfo} storageLabel="local-only history" />
      </div>
    </div>
  );
}

function Banner({ banner, onDismiss }: { banner: AppErrorPayload; onDismiss: () => void }) {
  return (
    <div
      role="alert"
      className="flex shrink-0 items-start gap-3 border-b border-danger/25 bg-danger/10 px-4 py-2.5 text-[11.5px]"
    >
      <div className="min-w-0 flex-1">
        <p className="font-medium text-fg">{banner.message}</p>
        {banner.hint ? <p className="mt-0.5 text-muted">{banner.hint}</p> : null}
      </div>
      <button
        type="button"
        onClick={onDismiss}
        aria-label="Dismiss error"
        className="rounded-md p-1 text-muted transition-colors hover:bg-raised hover:text-fg"
      >
        <X className="size-3.5" aria-hidden />
      </button>
    </div>
  );
}
