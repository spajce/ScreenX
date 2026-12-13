import { lazy, StrictMode, Suspense } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { Overlay } from "./features/capture/Overlay";
import { WindowPickerPage } from "./features/recorder/WindowPickerPage";
import { RecorderHud } from "./features/recorder/RecorderHud";
import { RecordingFrame } from "./features/recorder/RecordingFrame";
import { Toast } from "./features/capture/Toast";
import type { OverlayMode } from "./lib/types";
import "./styles.css";

const params = new URLSearchParams(window.location.hash.replace(/^#/, ""));
// `overlay=1` marks this window as an overlay; the display it covers travels as
// `monitor=<id>` (see capture::overlay::open). Older routes carried only the id.
const monitorParam = params.get("monitor") ?? params.get("overlay");
const toast = params.has("toast");
const editorId = params.get("editor");
const pinId = params.get("pin");
const recorder = params.has("recorder");
const frame = params.has("frame");
const trimId = params.get("trim");
const windowsPicker = params.has("windows");
const EditorPage = lazy(() =>
  import("./features/editor/EditorPage").then((module) => ({ default: module.EditorPage })),
);
const TrimPage = lazy(() =>
  import("./features/trim/TrimPage").then((module) => ({ default: module.TrimPage })),
);
const PinPage = lazy(() =>
  import("./features/pin/PinPage").then((module) => ({ default: module.PinPage })),
);
const mode = (params.get("mode") ?? "region") as OverlayMode;
const monitorId =
  monitorParam !== null && monitorParam !== "" && Number.isFinite(Number(monitorParam))
    ? Number(monitorParam)
    : null;

const container = document.getElementById("root");
if (!container) throw new Error("Missing #root");

if (
  monitorId !== null ||
  toast ||
  editorId ||
  pinId ||
  recorder ||
  frame ||
  trimId ||
  windowsPicker
) {
  document.documentElement.classList.add("dark");
  document.body.dataset.surface = frame
    ? "frame"
    : recorder
    ? "recorder"
    : toast
      ? "toast"
      : editorId
        ? "editor"
        : trimId
          ? "editor"
          : windowsPicker
            ? "editor"
            : pinId
              ? "pin"
              : "overlay";
}

createRoot(container).render(
  <StrictMode>
    {frame ? (
      <RecordingFrame />
    ) : recorder ? (
      <RecorderHud />
    ) : windowsPicker ? (
      <WindowPickerPage />
    ) : editorId ? (
      <Suspense fallback={null}>
        <EditorPage captureId={editorId} />
      </Suspense>
    ) : trimId ? (
      <Suspense fallback={null}>
        <TrimPage captureId={trimId} />
      </Suspense>
    ) : pinId ? (
      <Suspense fallback={null}>
        <PinPage captureId={pinId} />
      </Suspense>
    ) : monitorId !== null ? (
      <Overlay monitorId={monitorId} initialMode={mode} />
    ) : toast ? (
      <Toast />
    ) : (
      <App />
    )}
  </StrictMode>,
);
