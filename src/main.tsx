import { lazy, StrictMode, Suspense } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import { Overlay } from "./features/capture/Overlay";
import { Toast } from "./features/capture/Toast";
import type { OverlayMode } from "./lib/types";
import "./styles.css";

const params = new URLSearchParams(window.location.hash.replace(/^#/, ""));
const monitorParam = params.get("overlay");
const toast = params.has("toast");
const editorId = params.get("editor");
const EditorPage = lazy(() =>
  import("./features/editor/EditorPage").then((module) => ({ default: module.EditorPage })),
);
const mode = (params.get("mode") ?? "region") as OverlayMode;
const monitorId = monitorParam ? Number(monitorParam) : null;

const container = document.getElementById("root");
if (!container) throw new Error("Missing #root");

if (monitorId !== null || toast || editorId) {
  document.documentElement.classList.add("dark");
  document.body.dataset.surface = toast ? "toast" : editorId ? "editor" : "overlay";
}

createRoot(container).render(
  <StrictMode>
    {editorId ? (
      <Suspense fallback={null}>
        <EditorPage captureId={editorId} />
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
