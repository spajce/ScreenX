import { useEffect, useState } from "react";
import { api } from "./lib/bridge";
import { applyTheme } from "./lib/theme";
import type { AppInfo, MonitorInfo, Page } from "./lib/types";
import { Rail } from "./features/shell/Rail";
import { TitleBar } from "./features/shell/TitleBar";
import { StatusBar } from "./features/shell/StatusBar";
import { HistoryPage } from "./features/history/HistoryPage";
import { SettingsPage } from "./features/settings/SettingsPage";

const SUBTITLE = "Screenshots and screen recording, without the friction.";

export default function App() {
  const [page, setPage] = useState<Page>("history");
  const [monitors, setMonitors] = useState<MonitorInfo[] | null>(null);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);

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
      .then((settings) => applyTheme(settings.theme))
      .catch(() => applyTheme("dark"));

    return () => {
      cancelled = true;
    };
  }, []);

  return (
    <div className="flex h-full min-h-0 bg-canvas text-fg">
      <Rail page={page} onNavigate={setPage} />
      <div className="flex min-w-0 flex-1 flex-col">
        <TitleBar query={SUBTITLE} />
        <main className="min-h-0 flex-1 overflow-hidden">
          {page === "history" ? (
            <HistoryPage />
          ) : (
            <SettingsPage appInfo={appInfo} />
          )}
        </main>
        <StatusBar monitors={monitors} appInfo={appInfo} storageLabel="local-only history" />
      </div>
    </div>
  );
}
