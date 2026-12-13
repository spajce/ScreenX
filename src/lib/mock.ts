import type {
  AppErrorPayload,
  AppInfo,
  CaptureSummary,
  HistoryQuery,
  MonitorInfo,
  PermissionStatus,
  Settings,
} from "./types";
import { DEFAULT_SETTINGS } from "./types";
import { CAPTURE_ACCELERATOR, formatShortcut, RECORD_ACCELERATOR } from "./keys";

const now = Date.now();
const minute = 60_000;

function sample(
  index: number,
  overrides: Partial<CaptureSummary> & Pick<CaptureSummary, "kind" | "path">,
): CaptureSummary {
  return {
    id: `mock-${index}`,
    createdAt: now - index * 37 * minute,
    thumbPath: null,
    width: 1440,
    height: 900,
    mode: "region",
    appName: null,
    title: null,
    durationMs: null,
    pinned: false,
    bytes: 512_000,
    ...overrides,
  };
}

const MOCK_HISTORY: CaptureSummary[] = [
  sample(0, {
    kind: "image",
    path: "/Users/me/Pictures/ScreenX/Browser_2026-12-10_11-54-03.png",
    appName: "Browser",
    title: "Dashboard — traffic",
    bytes: 1_468_006,
  }),
  sample(1, {
    kind: "image",
    path: "/Users/me/Pictures/ScreenX/Design_2026-12-10_11-31-47.png",
    appName: "Design",
    title: "Checkout flow",
    width: 2880,
    height: 1800,
    bytes: 3_902_115,
    pinned: true,
  }),
  sample(2, {
    kind: "video",
    path: "/Users/me/Pictures/ScreenX/Recording_2026-12-10_10-12-08.mp4",
    appName: "Terminal",
    title: "Recording — pnpm test",
    width: 1920,
    height: 1080,
    durationMs: 84_000,
    mode: "recording",
    bytes: 22_918_400,
  }),
  sample(3, {
    kind: "image",
    path: "/Users/me/Pictures/ScreenX/Notes_2026-12-09_18-04-22.png",
    appName: "Notes",
    title: "Onboarding copy",
    width: 960,
    height: 540,
    bytes: 284_672,
  }),
  sample(4, {
    kind: "gif",
    path: "/Users/me/Pictures/ScreenX/GIF_2026-12-09_16-44-10.gif",
    width: 800,
    height: 450,
    durationMs: 6_000,
    mode: "recording",
    bytes: 4_194_304,
    pinned: true,
  }),
  sample(5, {
    kind: "image",
    path: "/Users/me/Pictures/ScreenX/Editor_2026-12-08_09-27-55.png",
    appName: "Editor",
    title: "capture.rs",
    width: 1440,
    height: 900,
    bytes: 731_136,
  }),
];

const MOCK_MONITORS: MonitorInfo[] = [
  {
    id: 1,
    name: "Built-in Retina Display",
    x: 0,
    y: 0,
    width: 3024,
    height: 1964,
    scaleFactor: 2,
    isPrimary: true,
  },
  {
    id: 2,
    name: "Studio Display",
    x: 3024,
    y: 0,
    width: 5120,
    height: 2880,
    scaleFactor: 2,
    isPrimary: false,
  },
];

const MOCK_APP_INFO: AppInfo = {
  version: "0.1.0",
  os: "macos",
  arch: "aarch64",
  dataDir: "/Users/me/Library/Application Support/app.screenx.desktop",
};

function storageKey(): string {
  return "screenx.settings.preview";
}

function readSettings(): Settings {
  try {
    const raw = globalThis.localStorage?.getItem(storageKey());
    if (!raw) return { ...DEFAULT_SETTINGS };
    return { ...DEFAULT_SETTINGS, ...(JSON.parse(raw) as Partial<Settings>) };
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

function writeSettings(settings: Settings): Settings {
  try {
    globalThis.localStorage?.setItem(storageKey(), JSON.stringify(settings));
  } catch {
    // Preview mode only; ignore quota/private-mode failures.
  }
  return settings;
}

function fail(payload: AppErrorPayload): never {
  const error = new Error(payload.message);
  Object.assign(error, payload, { name: "AppError" });
  throw error;
}

/** Preview bridge used by `pnpm dev:web` (no Tauri runtime present). */
export async function mockInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  switch (command) {
    case "app_info":
      return MOCK_APP_INFO as T;
    case "monitors_list":
      return MOCK_MONITORS as T;
    case "history_list": {
      const query = (args?.query ?? {}) as HistoryQuery & { search?: string };
      const needle = (query.search ?? query.query ?? "").trim().toLowerCase();
      const kind = query.kind ?? "all";
      const limit = query.limit ?? 200;
      const matched = MOCK_HISTORY.filter((item) => {
        const kindOk = kind === "all" || item.kind === kind;
        const text = `${item.path} ${item.appName ?? ""} ${item.title ?? ""}`.toLowerCase();
        return kindOk && (needle === "" || text.includes(needle));
      });
      return matched.slice(0, limit) as T;
    }
    case "history_delete": {
      const id = String(args?.id ?? "");
      const index = MOCK_HISTORY.findIndex((item) => item.id === id);
      if (index === -1) fail({ code: "NOT_FOUND", message: "That capture is already gone." });
      MOCK_HISTORY.splice(index, 1);
      return undefined as T;
    }
    case "editor_open":
    case "editor_close":
      return undefined as T;
    case "editor_load":
    case "editor_save_draft":
    case "editor_discard_draft":
    case "editor_export":
      return fail({
        code: "EDITOR_UNAVAILABLE",
        message: "The editor runs in the desktop app.",
        hint: "Open a capture from history inside ScreenX.",
      });
    case "pin_payload":
    case "pin_capture":
    case "pin_close":
    case "pin_zoom":
    case "pin_copy":
      return fail({
        code: "PIN_UNAVAILABLE",
        message: "Pinned windows run in the desktop app.",
      });
    case "capture_status":
      return { hotkeyError: null, hotkeyConflicts: [] } as T;
    case "toast_payload":
      return null as T;
    case "recording_status": {
      // `#recorder=1` stands in for a live bar; `?audio=1` keeps the pill on.
      const hud = window.location.hash.includes("recorder");
      const audio = new URLSearchParams(window.location.search).get("audio") === "1";
      return {
        active: hud,
        paused: false,
        elapsedMs: hud ? 12_000 : 0,
        frames: hud ? 360 : 0,
        width: hud ? 1280 : 0,
        height: hud ? 720 : 0,
        format: hud ? "mp4" : "",
        audio: hud && audio,
        camera: false,
        cursor: hud,
      } as T;
    }
    case "recording_pause":
    case "recording_stop":
    case "recording_cancel":
      return fail({
        code: "RECORDING_UNAVAILABLE",
        message: "Recording runs in the desktop window, not the browser preview.",
        hint: `Start the app with pnpm tauri dev and press ${formatShortcut(RECORD_ACCELERATOR)}.`,
      });
    case "begin_capture":
    case "overlay_frame":
    case "overlay_windows":
    case "overlay_commit":
    case "overlay_cancel":
    case "overlay_color":
    case "overlay_copy_color":
      return fail({
        code: "CAPTURE_UNAVAILABLE",
        message: "Capture runs in the desktop window, not the browser preview.",
        hint: `Start the app with pnpm tauri dev and press ${formatShortcut(CAPTURE_ACCELERATOR)}.`,
      });
    case "settings_get":
      return readSettings() as T;
    case "settings_set": {
      const next = (args?.settings ?? {}) as Settings;
      return writeSettings({ ...DEFAULT_SETTINGS, ...next }) as T;
    }
    case "permission_status":
      return {
        screenRecording: "granted",
        platform: "macos",
      } satisfies PermissionStatus as T;
    case "request_screen_recording":
      return {
        screenRecording: "granted",
        platform: "macos",
      } satisfies PermissionStatus as T;
    case "open_screen_recording_settings":
      return undefined as T;
    case "launch_at_login_get":
      return readSettings().launchAtLogin as T;
    case "launch_at_login_set": {
      const current = readSettings();
      const enabled = Boolean(args?.enabled);
      writeSettings({ ...current, launchAtLogin: enabled });
      return enabled as T;
    }
    default:
      return fail({
        code: "UNKNOWN_COMMAND",
        message: `The preview bridge has no handler for "${command}".`,
        hint: "Run inside the desktop shell for this command.",
      });
  }
}
