export type Page = "history" | "settings" | "tools";

/** A main-window destination selected from the native tray menu. */
export type TrayTarget =
  | { page: "history"; previewId?: string }
  | { page: "tools"; tool: "ocr" | "qr" }
  | { page: "settings" };

export interface ToolRun {
  tool: "ocr" | "qr";
  nonce: number;
}

export interface MonitorInfo {
  id: number;
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scaleFactor: number;
  isPrimary: boolean;
}

export type CaptureKind = "image" | "video" | "gif" | "file";

export type CaptureMode =
  "region" | "window" | "monitor" | "screen" | "last" | "scrolling" | "recording";

export interface CaptureSummary {
  id: string;
  kind: CaptureKind;
  /** Unix milliseconds. */
  createdAt: number;
  path: string;
  thumbPath: string | null;
  width: number | null;
  height: number | null;
  mode: CaptureMode | null;
  appName: string | null;
  title: string | null;
  durationMs: number | null;
  pinned: boolean;
  bytes: number;
}

export interface HistoryQuery {
  query?: string;
  kind?: CaptureKind | "all";
  limit?: number;
  offset?: number;
}

export interface TrimResult {
  captureId: string;
  path: string;
  fileName: string;
  width: number;
  height: number;
  bytes: number;
  durationMs: number;
}

export interface PreviewAsset {
  path: string;
  width: number;
  height: number;
}

export interface AppInfo {
  version: string;
  os: string;
  arch: string;
  dataDir: string;
}

export type Theme = "dark" | "light" | "system";

export interface Settings {
  theme: Theme;
  onboarded: boolean;
  minimizeToTray: boolean;
  launchAtLogin: boolean;
  captureHotkey: string;
  recordHotkey: string;
  quickBarHotkey: string;
  quickBarHotkeyEnabled: boolean;
  clipboardAfterCapture: boolean;
  autoOpenEditor: boolean;
  playSound: boolean;
  saveDirectory: string;
  retentionDays: string;
  saveFormat: "png" | "jpg" | "webp";
  ocrProvider: "tesseract" | "ocrs";
  maxOcrPages: number;
  language: string;
}

export interface AppErrorPayload {
  code: string;
  message: string;
  hint?: string;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export type OverlayMode = "region" | "window" | "monitor" | "fullscreen" | "last" | "record";

export type RecordingFormat = "mp4" | "gif";

export interface FramePayload {
  captureId: string;
  monitor: MonitorInfo;
  path: string;
  width: number;
  height: number;
  scale: number;
  mode: OverlayMode;
  lastRect: Rect | null;
}

export interface RecordingStatus {
  active: boolean;
  paused: boolean;
  elapsedMs: number;
  frames: number;
  width: number;
  height: number;
  format: RecordingFormat | "";
  audio: boolean;
  camera: boolean;
  cursor: boolean;
}

export interface RecordingResult {
  path: string;
  fileName: string;
  width: number;
  height: number;
  bytes: number;
  frames: number;
}

export interface WindowSummary {
  id: number;
  appName: string;
  title: string;
  width: number;
  height: number;
}

export interface WindowPayload {
  id: number;
  appName: string;
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  z: number;
}

export interface CommitResult {
  id: string;
  filePath: string;
  width: number;
  height: number;
  bytes: number;
  copied: boolean;
}

export interface ToastPayload {
  title: string;
  body: string;
}

export interface CaptureStatus {
  hotkeyError: string | null;
  hotkeyConflicts: HotkeyConflict[];
}

export interface HotkeyConflict {
  action: "capture" | "record";
  accelerator: string;
}

export type ScreenRecordingPermission = "granted" | "off" | "notRequired";

export interface PermissionStatus {
  screenRecording: ScreenRecordingPermission;
  platform: string;
}

export const DEFAULT_SETTINGS: Settings = {
  theme: "dark",
  onboarded: false,
  minimizeToTray: true,
  launchAtLogin: false,
  captureHotkey: "Control+Alt+Command+3",
  recordHotkey: "Control+Alt+Command+4",
  quickBarHotkey: "Control+Alt+Command+5",
  quickBarHotkeyEnabled: true,
  clipboardAfterCapture: true,
  autoOpenEditor: false,
  playSound: false,
  saveDirectory: "",
  retentionDays: "forever",
  saveFormat: "png",
  ocrProvider: "tesseract",
  maxOcrPages: 50,
  language: "en",
};

export interface EditorLoad {
  id: string;
  width: number;
  height: number;
  imagePath: string;
  draftJson: string | null;
  fileName: string;
}

export interface PinPayload {
  id: string;
  imagePath: string;
  fileName: string;
  logicalWidth: number;
  logicalHeight: number;
}

export interface ImportedImage {
  path: string;
  width: number;
  height: number;
}

export interface ExportResult {
  path: string;
  fileName: string;
  width: number;
  height: number;
  bytes: number;
  copied: boolean;
  captureId: string;
}

export interface EditorExportArgs {
  captureId: string;
  document: string;
  overlayPng: string | null;
  format: "png" | "jpeg" | "webp";
  action: "copy" | "save";
}

/** A decoded QR symbol returned by the vision engine. */
export interface QrDetection {
  text: string;
  format: string;
}

/** A rendered QR code saved next to captures. */
export interface GeneratedQr {
  path: string;
  previewPath: string;
  fileName: string;
  width: number;
  height: number;
}

/** A subject cutout filed in history. */
export interface BackgroundCutout {
  captureId: string;
  path: string;
  fileName: string;
  width: number;
  height: number;
  bytes: number;
}

/** A resized or re-encoded copy of an image capture. */
export interface ExportedCopy {
  captureId: string;
  path: string;
  fileName: string;
  width: number;
  height: number;
  bytes: number;
  format: string;
}

export interface OcrLine {
  text: string;
}

export interface OcrResult {
  text: string;
  lines: OcrLine[];
  engine: string;
  durationMs: number;
}
