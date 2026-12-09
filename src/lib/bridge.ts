import { invoke } from "@tauri-apps/api/core";
import { mockInvoke } from "./mock";
import type {
  AppErrorPayload,
  AppInfo,
  CaptureSummary,
  HistoryQuery,
  MonitorInfo,
  Settings,
} from "./types";

export class AppError extends Error {
  readonly code: string;
  readonly hint?: string;

  constructor(payload: AppErrorPayload) {
    super(payload.message);
    this.name = "AppError";
    this.code = payload.code;
    this.hint = payload.hint;
  }
}

function isAppErrorPayload(value: unknown): value is AppErrorPayload {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as AppErrorPayload).code === "string" &&
    typeof (value as AppErrorPayload).message === "string"
  );
}

/** True when the page runs inside the Tauri webview, false in the browser preview. */
export function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri()) {
    try {
      return await mockInvoke<T>(command, args);
    } catch (error) {
      throw isAppErrorPayload(error) ? new AppError(error) : error;
    }
  }

  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (isAppErrorPayload(error)) throw new AppError(error);
    throw new AppError({
      code: "IPC_FAILED",
      message: error instanceof Error ? error.message : String(error),
    });
  }
}

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  monitors: () => call<MonitorInfo[]>("monitors_list"),
  history: (query: HistoryQuery = {}) => call<CaptureSummary[]>("history_list", { query }),
  deleteCapture: (id: string) => call<void>("history_delete", { id }),
  getSettings: () => call<Settings>("settings_get"),
  setSettings: (settings: Settings) => call<Settings>("settings_set", { settings }),
};
