import { invoke } from "@tauri-apps/api/core";
import { mockInvoke } from "./mock";
import type {
  AppErrorPayload,
  AppInfo,
  BackgroundCutout,
  CaptureStatus,
  CaptureSummary,
  CommitResult,
  EditorExportArgs,
  EditorLoad,
  ExportResult,
  ImportedImage,
  FramePayload,
  GeneratedQr,
  HistoryQuery,
  MonitorInfo,
  OverlayMode,
  PermissionStatus,
  PinPayload,
  PreviewAsset,
  ExportedCopy,
  OcrResult,
  QrDetection,
  TrimResult,
  RecordingResult,
  RecordingFormat,
  RecordingStatus,
  Rect,
  Settings,
  ToastPayload,
  WindowPayload,
  WindowSummary,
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

/** Wire shape returned by the Rust `CaptureSummary` (camelCase). */
interface BackendCaptureSummary {
  id: string;
  kind: CaptureSummary["kind"];
  mode: CaptureSummary["mode"];
  width: number;
  height: number;
  format: string;
  filePath: string;
  thumbPath: string | null;
  appName: string | null;
  monitor: string | null;
  bytes: number;
  createdAt: number;
}

function adaptSummary(row: BackendCaptureSummary | CaptureSummary): CaptureSummary {
  if (!("filePath" in row)) return row;
  return {
    id: row.id,
    kind: row.kind,
    createdAt: row.createdAt,
    path: row.filePath,
    thumbPath: row.thumbPath,
    width: row.width,
    height: row.height,
    mode: row.mode,
    appName: row.appName,
    title: null,
    durationMs: null,
    pinned: false,
    bytes: row.bytes,
  };
}

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  monitors: () => call<MonitorInfo[]>("monitors_list"),
  history: async (query: HistoryQuery = {}) => {
    const rows = await call<Array<BackendCaptureSummary | CaptureSummary>>("history_list", {
      query: { search: query.query, limit: query.limit },
    });
    const mapped = rows.map(adaptSummary);
    return query.kind && query.kind !== "all"
      ? mapped.filter((item) => item.kind === query.kind)
      : mapped;
  },
  deleteCapture: (id: string) => call<void>("history_delete", { id }),
  previewAsset: (id: string) => call<PreviewAsset>("preview_asset", { id }),
  trimOpen: (id: string) => call<void>("trim_open", { id }),
  trimClose: () => call<void>("trim_close"),
  recordingTrim: (request: { id: string; startMs: number; endMs: number }) =>
    call<TrimResult>("recording_trim", { request }),
  qrScan: (captureId: string) => call<QrDetection | null>("qr_scan", { captureId }),
  ocrScan: (captureId: string) => call<OcrResult>("ocr_scan", { captureId }),
  exportCopy: (captureId: string, format: "png" | "jpeg" | "webp", maxEdge?: number) =>
    call<ExportedCopy>("export_copy", { captureId, format, maxEdge: maxEdge ?? null }),
  removeBackground: (captureId: string) =>
    call<BackgroundCutout>("remove_background", { captureId }),
  qrGenerate: (text: string, size?: number) => call<GeneratedQr>("qr_generate", { text, size }),
  getSettings: () => call<Settings>("settings_get"),
  setSettings: (settings: Settings) => call<Settings>("settings_set", { settings }),
  permissionStatus: () => call<PermissionStatus>("permission_status"),
  requestScreenRecording: () => call<PermissionStatus>("request_screen_recording"),
  openScreenRecordingSettings: () => call<void>("open_screen_recording_settings"),
  launchAtLogin: () => call<boolean>("launch_at_login_get"),
  setLaunchAtLogin: (enabled: boolean) => call<boolean>("launch_at_login_set", { enabled }),

  beginCapture: (mode: OverlayMode) => call<void>("begin_capture", { mode }),
  overlayFrame: (monitorId: number) => call<FramePayload>("overlay_frame", { monitorId }),
  overlayWindows: (monitorId: number) => call<WindowPayload[]>("overlay_windows", { monitorId }),
  overlayCommit: (
    monitorId: number,
    rect: Rect,
    intent: "editor" | "pin" | null = null,
    document: string | null = null,
    overlayPng: string | null = null,
    format: RecordingFormat | null = null,
    audio: boolean | null = null,
    camera: boolean | null = null,
    cursor: boolean | null = null,
  ) =>
    call<CommitResult>("overlay_commit", {
      monitorId,
      rect,
      intent,
      document,
      overlayPng,
      format,
      audio,
      camera,
      cursor,
    }),
  overlayCancel: () => call<void>("overlay_cancel"),
  overlayColor: (monitorId: number, x: number, y: number) =>
    call<string>("overlay_color", { monitorId, x, y }),
  copyColor: (hex: string) => call<void>("overlay_copy_color", { hex }),
  toastPayload: () => call<ToastPayload | null>("toast_payload"),
  recorderStatus: () => call<RecordingStatus>("recording_status"),
  recordMonitor: (monitorId?: number) => call<RecordingStatus>("record_monitor", { monitorId }),
  windowsList: () => call<WindowSummary[]>("windows_list"),
  recordWindow: (windowId: number) => call<RecordingStatus>("record_window", { windowId }),
  openWindowPicker: () => call<void>("windows_picker_open"),
  closeWindowPicker: () => call<void>("windows_picker_close"),
  recorderPause: (paused: boolean) => call<RecordingStatus>("recording_pause", { paused }),
  recorderStop: () => call<RecordingResult>("recording_stop"),
  recorderCancel: () => call<void>("recording_cancel"),
  captureStatus: () => call<CaptureStatus>("capture_status"),

  editorOpen: (captureId: string) => call<void>("editor_open", { captureId }),
  editorClose: () => call<void>("editor_close"),
  editorLoad: (captureId: string) => call<EditorLoad>("editor_load", { captureId }),
  editorSaveDraft: (captureId: string, document: string) =>
    call<void>("editor_save_draft", { captureId, document }),
  editorDiscardDraft: (captureId: string) => call<void>("editor_discard_draft", { captureId }),
  editorExport: (args: EditorExportArgs) => call<ExportResult>("editor_export", { ...args }),
  editorImportImage: (path: string) => call<ImportedImage>("editor_import_image", { path }),
  pinPayload: (captureId: string) => call<PinPayload>("pin_payload", { captureId }),
  pinCapture: (captureId: string) => call<PinPayload>("pin_capture", { captureId }),
  pinClose: (captureId: string) => call<void>("pin_close", { captureId }),
  pinZoom: (captureId: string, factor: number) => call<void>("pin_zoom", { captureId, factor }),
  pinCopy: (captureId: string) => call<void>("pin_copy", { captureId }),
};
