import { convertFileSrc } from "@tauri-apps/api/core";
import {
  ArrowDown,
  ArrowUp,
  ArrowUpRight,
  Circle,
  Copy,
  Crop,
  Download,
  Grid3x3,
  Highlighter,
  ImagePlus,
  MousePointer2,
  Pencil,
  Redo2,
  Search,
  ShieldCheck,
  Square,
  Trash2,
  Type,
  Undo2,
  Waves,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AppError, api, inTauri } from "../../lib/bridge";
import { formatShortcut } from "../../lib/keys";
import type { Rect } from "../../lib/types";
import { CanvasStage, type CanvasStageHandle } from "./CanvasStage";
import {
  addNode,
  alignNodes,
  type AlignEdge,
  buildImageNode,
  cropBox,
  defaultStyle,
  emptyDocument,
  lowerNode,
  MAX_STEPS,
  moveNodes,
  outputSize,
  raiseNode,
  removeEffect,
  removeNode,
  rotateNodes,
  sanitizeDocument,
  setCrop,
  updateEffect,
  updateNode,
} from "./doc";
import { loadNodeImages, renderAnnotations } from "./render";
import {
  STYLE_COLORS,
  TOOL_KEYS,
  type EditorDocument,
  type EditorNode,
  type EditorStyle,
  type EditorTool,
  type EditorLoad,
} from "./types";

type ExportAction = "copy" | "save";

const TOOLS: Array<{ tool: EditorTool; label: string; key: string; icon: React.ReactNode }> = [
  { tool: "select", label: "Select", key: "V", icon: <MousePointer2 size={17} /> },
  { tool: "rect", label: "Rectangle", key: "R", icon: <Square size={17} /> },
  { tool: "ellipse", label: "Ellipse", key: "O", icon: <Circle size={17} /> },
  { tool: "line", label: "Line", key: "L", icon: <Pencil size={16} /> },
  { tool: "arrow", label: "Arrow", key: "A", icon: <ArrowUpRight size={17} /> },
  { tool: "pen", label: "Pen", key: "P", icon: <Pencil size={17} /> },
  { tool: "highlighter", label: "Highlighter", key: "H", icon: <Highlighter size={17} /> },
  { tool: "text", label: "Text", key: "T", icon: <Type size={17} /> },
  { tool: "step", label: "Step number", key: "N", icon: <span className="text-[11px] font-semibold">1·2</span> },
  { tool: "blur", label: "Blur", key: "B", icon: <Waves size={17} /> },
  { tool: "pixelate", label: "Pixelate", key: "X", icon: <Grid3x3 size={17} /> },
  { tool: "magnifier", label: "Magnifier", key: "M", icon: <Search size={17} /> },
  { tool: "crop", label: "Crop", key: "C", icon: <Crop size={17} /> },
];

export function EditorPage({ captureId }: { captureId: string }) {
  const [load, setLoad] = useState<EditorLoad | null>(null);
  const [image, setImage] = useState<HTMLImageElement | null>(null);
  const [doc, setDoc] = useState<EditorDocument | null>(null);
  const [past, setPast] = useState<EditorDocument[]>([]);
  const [future, setFuture] = useState<EditorDocument[]>([]);
  const [tool, setTool] = useState<EditorTool>("select");
  const [style, setStyle] = useState<EditorStyle>(defaultStyle());
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const preselected = useRef(false);
  const [pendingCrop, setPendingCrop] = useState<Rect | null>(null);
  const [draftRestored, setDraftRestored] = useState(false);
  const [zoom, setZoom] = useState(1);
  const [busy, setBusy] = useState<ExportAction | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [format, setFormat] = useState<"png" | "jpeg" | "webp">(() => {
    const match = window.location.hash.match(/format=(png|jpeg|webp)/);
    return (match?.[1] as "png" | "jpeg" | "webp" | undefined) ?? "png";
  });
  const [images, setImages] = useState<Map<string, HTMLImageElement>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const stageRef = useRef<CanvasStageHandle>(null);
  const docRef = useRef<EditorDocument | null>(null);
  const gestureBase = useRef<EditorDocument | null>(null);
  const autoExported = useRef(false);

  useEffect(() => {
    docRef.current = doc;
  }, [doc]);

  useEffect(() => {
    let cancelled = false;
    if (!doc) return;
    void loadNodeImages(doc).then((loaded) => {
      if (!cancelled) setImages(loaded);
    });
    return () => {
      cancelled = true;
    };
  }, [doc?.nodes, doc]);

  useEffect(() => {
    document.documentElement.classList.add("dark");
    document.body.dataset.surface = "editor";
    if (!inTauri()) return;
    api
      .editorLoad(captureId)
      .then((loaded) => {
        setLoad(loaded);
        const empty = emptyDocument(captureId, loaded.width, loaded.height);
        let initial = empty;
        if (loaded.draftJson) {
          try {
            const parsed = JSON.parse(loaded.draftJson) as EditorDocument;
            if (parsed.version === 1 && Array.isArray(parsed.nodes) && Array.isArray(parsed.effects)) {
              initial = sanitizeDocument({ ...parsed, width: loaded.width, height: loaded.height, baseRevision: captureId });
              setDraftRestored(true);
            }
          } catch {
            setError("The saved draft could not be read, starting from the capture.");
          }
        }
        setDoc(initial);
        const img = new Image();
        img.onload = () => setImage(img);
        img.onerror = () => setError("The capture could not be opened. It may have been deleted.");
        img.src = convertFileSrc(loaded.imagePath);
      })
      .catch((err: AppError) => setError(err.message));
  }, [captureId]);

  const apply = useCallback((next: EditorDocument) => {
    setPast((history) => {
      const previous = docRef.current;
      if (!previous) return history;
      return [...history, previous].slice(-MAX_STEPS);
    });
    setFuture([]);
    setDoc(next);
  }, []);

  // Gestures (drag, resize, marquee move) commit one history entry.
  const beginGesture = useCallback(() => {
    if (!gestureBase.current) gestureBase.current = docRef.current;
  }, []);

  const commitGesture = useCallback((next: EditorDocument) => {
    const base = gestureBase.current;
    gestureBase.current = null;
    if (base && base !== next) {
      setPast((history) => [...history, base].slice(-MAX_STEPS));
      setFuture([]);
    }
    setDoc(next);
  }, []);

  const selectOne = useCallback((id: string | null, additive = false) => {
    setSelectedIds((current) => {
      if (!id) return additive ? current : [];
      if (!additive) return [id];
      return current.includes(id) ? current.filter((value) => value !== id) : [...current, id];
    });
  }, []);

  const selectMany = useCallback((ids: string[], additive = false) => {
    setSelectedIds((current) => {
      if (!additive) return ids;
      const merged = new Set(current);
      for (const id of ids) merged.add(id);
      return Array.from(merged);
    });
  }, []);

  const undo = useCallback(() => {
    setPast((history) => {
      if (history.length === 0) return history;
      const previous = history[history.length - 1];
      setDoc((current) => {
        if (current) setFuture((redo) => [current, ...redo]);
        return previous;
      });
      return history.slice(0, -1);
    });
  }, []);

  const redo = useCallback(() => {
    setFuture((stack) => {
      if (stack.length === 0) return stack;
      const next = stack[0];
      setDoc((current) => {
        if (current) setPast((history) => [...history, current].slice(-MAX_STEPS));
        return next;
      });
      return stack.slice(1);
    });
  }, []);

  // Draft autosave: 1.2 s after the last change.
  useEffect(() => {
    if (!doc || !load) return;
    const timer = window.setTimeout(() => {
      api.editorSaveDraft(captureId, JSON.stringify(doc)).catch(() => undefined);
    }, 1200);
    return () => window.clearTimeout(timer);
  }, [doc, load, captureId]);

  const selected = useMemo(
    () => (doc ? doc.nodes.filter((node) => selectedIds.includes(node.id)) : []),
    [doc, selectedIds],
  );
  const single = selected.length === 1 ? selected[0] : null;

  useEffect(() => {
    if (!doc || preselected.current) return;
    const params = new URLSearchParams(window.location.hash.slice(1));
    if (params.get("select") !== "all" || doc.nodes.length === 0) return;
    preselected.current = true;
    setSelectedIds(doc.nodes.map((node) => node.id));
  }, [doc]);

  const runExport = useCallback(
    async (action: ExportAction) => {
      const current = docRef.current;
      if (!current || !load) return;
      setBusy(action);
      setError(null);
      try {
        const clean = sanitizeDocument(current);
        const overlay = renderAnnotations(clean, await loadNodeImages(clean)).toDataURL("image/png");
        const result = await api.editorExport({
          captureId,
          document: JSON.stringify(clean),
          overlayPng: overlay,
          format,
          action,
        });
        setStatus(action === "copy" ? "Copied to clipboard" : `Saved ${result.fileName}`);
        setDraftRestored(false);
        await api.editorDiscardDraft(captureId).catch(() => undefined);
      } catch (err) {
        const failure = err as AppError;
        setError(failure.hint ? `${failure.message} ${failure.hint}` : failure.message);
      } finally {
        setBusy(null);
      }
    },
    [captureId, format, load],
  );

  const insertImage = useCallback(async () => {
    if (!doc || !inTauri()) return;
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const path = await open({
        multiple: false,
        directory: false,
        filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }],
      });
      if (typeof path !== "string") return;
      const imported = await api.editorImportImage(path);
      const node = buildImageNode(doc, imported.path, imported.width, imported.height);
      apply(addNode(doc, node));
      setSelectedIds([node.id]);
    } catch (err) {
      const failure = err as AppError;
      setError(failure.message ?? "Could not insert that image.");
    }
  }, [apply, doc]);

  // Dev demo: the window hash can request one automatic copy export.
  useEffect(() => {
    if (!load || !doc || autoExported.current) return;
    const requested = window.location.hash.match(/export=(copy|save)/)?.[1];
    if (!requested) return;
    const action: ExportAction = requested === "save" ? "save" : "copy";
    const timer = window.setTimeout(() => {
      autoExported.current = true;
      void runExport(action);
    }, 900);
    return () => window.clearTimeout(timer);
  }, [load, doc, runExport]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const typing = target?.tagName === "INPUT" || target?.tagName === "TEXTAREA" || target?.isContentEditable;
      const meta = event.metaKey || event.ctrlKey;

      if (event.key === "Escape") {
        if (pendingCrop) setPendingCrop(null);
        else setSelectedIds([]);
        return;
      }
      if (typing) return;

      if (meta && event.key.toLowerCase() === "z") {
        event.preventDefault();
        if (event.shiftKey) redo();
        else undo();
        return;
      }
      if (meta && event.key.toLowerCase() === "c") {
        event.preventDefault();
        void runExport("copy");
        return;
      }
      if (meta && event.key.toLowerCase() === "s") {
        event.preventDefault();
        void runExport("save");
        return;
      }
      if (meta && event.key.toLowerCase() === "a") {
        event.preventDefault();
        if (docRef.current) setSelectedIds(docRef.current.nodes.map((node) => node.id));
        return;
      }
      if (event.key === "Delete" || event.key === "Backspace") {
        const ids = selectedIds;
        if (ids.length > 0 && docRef.current) {
          event.preventDefault();
          let next = docRef.current;
          for (const id of ids) next = removeNode(next, id);
          apply(next);
          setSelectedIds([]);
        }
        return;
      }
      if (event.key === "Enter" && pendingCrop && docRef.current) {
        event.preventDefault();
        apply(setCrop(docRef.current, pendingCrop));
        setPendingCrop(null);
        return;
      }

      const arrow: Record<string, [number, number]> = {
        ArrowLeft: [-1, 0],
        ArrowRight: [1, 0],
        ArrowUp: [0, -1],
        ArrowDown: [0, 1],
      };
      if (arrow[event.key] && selectedIds.length > 0 && docRef.current) {
        event.preventDefault();
        const step = event.shiftKey ? 10 : 1;
        const [dx, dy] = arrow[event.key];
        apply(moveNodes(docRef.current, selectedIds, dx * step, dy * step));
        return;
      }

      if ((event.key === "]" || event.key === "[") && selectedIds.length > 0 && docRef.current) {
        event.preventDefault();
        let next = docRef.current;
        for (const id of selectedIds) {
          next = event.key === "]" ? raiseNode(next, id) : lowerNode(next, id);
        }
        apply(next);
        return;
      }

      if (event.key === "0") stageRef.current?.fit();
      if (event.key === "1") stageRef.current?.actualSize();
      if (event.key === "+" || event.key === "=") stageRef.current?.zoomBy(1.15);
      if (event.key === "-") stageRef.current?.zoomBy(1 / 1.15);

      if (event.key.toLowerCase() === "i") {
        event.preventDefault();
        void insertImage();
        return;
      }

      const nextTool = TOOL_KEYS[event.key.toLowerCase()];
      if (nextTool) {
        setTool(nextTool);
        setPendingCrop(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [apply, insertImage, pendingCrop, redo, runExport, selectedIds, undo]);

  const setNode = (patch: Partial<EditorNode>) => {
    if (!doc || !single) return;
    apply(updateNode(doc, single.id, patch));
  };

  const patchStyle = (patch: Partial<EditorStyle>) => {
    if (!doc) return;
    if (!single) return;
    const next = { ...single.style, ...patch };
    setStyle(next);
    apply(updateNode(doc, single.id, { style: next }));
  };

  if (!inTauri()) {
    return <EditorUnavailable />;
  }
  if (!doc || !load) {
    return (
      <div className="grid h-screen place-items-center text-sm text-muted">
        {error ?? "Opening the editor…"}
      </div>
    );
  }

  const size = outputSize(doc);
  const crop = cropBox(doc);
  const redactions = doc.effects.filter((effect) => effect.effect === "blur" || effect.effect === "pixelate").length;

  return (
    <div className="flex h-screen flex-col bg-canvas text-fg">
      <header className="flex h-12 shrink-0 items-center gap-2 border-b border-line px-3">
        <button
          type="button"
          onClick={() => void api.editorClose().catch(() => undefined)}
          className="grid size-8 place-items-center rounded-lg text-muted hover:bg-raised hover:text-fg"
          aria-label="Close editor"
          title="Close editor"
        >
          <X size={16} />
        </button>
        <div className="min-w-0">
          <p className="truncate text-[13px] font-medium">{load.fileName}</p>
          <p className="text-[11px] text-muted">
            {size.width} × {size.height}
            {crop ? ` · cropped from ${doc.width} × ${doc.height}` : ""}
          </p>
        </div>
        {redactions > 0 ? (
          <span
            title={`${redactions} blur or pixelate region${redactions === 1 ? "" : "s"} — applied in Rust on export`}
            className="ml-2 flex items-center gap-1 rounded-full bg-danger/10 px-2 py-0.5 text-[11px] font-medium text-danger ring-1 ring-danger/30"
          >
            <ShieldCheck size={12} />
            {redactions} redaction{redactions === 1 ? "" : "s"}
          </span>
        ) : null}

        <div className="ml-auto flex items-center gap-1">
          <IconButton
            label={`Undo (${formatShortcut("CommandOrControl+Z")})`}
            onClick={undo}
            disabled={past.length === 0}
          >
            <Undo2 size={15} />
          </IconButton>
          <IconButton
            label={`Redo (${formatShortcut("CommandOrControl+Shift+Z")})`}
            onClick={redo}
            disabled={future.length === 0}
          >
            <Redo2 size={15} />
          </IconButton>
          <div className="mx-1 h-5 w-px bg-line" />
          <IconButton label="Zoom out" onClick={() => stageRef.current?.zoomBy(1 / 1.15)}>
            <span className="text-[13px]">−</span>
          </IconButton>
          <button type="button" onClick={() => stageRef.current?.fit()} className="w-12 rounded-md py-1 text-[11px] text-muted hover:bg-raised hover:text-fg" title="Fit (0)">
            {Math.round(zoom * 100)}%
          </button>
          <IconButton label="Zoom in" onClick={() => stageRef.current?.zoomBy(1.15)}>
            <span className="text-[13px]">+</span>
          </IconButton>
          <div className="mx-1 h-5 w-px bg-line" />
          <select
            value={format}
            onChange={(event) => setFormat(event.target.value as "png" | "jpeg" | "webp")}
            aria-label="Export format"
            className="h-7 rounded-lg bg-raised px-2 text-[11.5px] text-fg ring-1 ring-line outline-none focus:ring-accent"
          >
            <option value="png">PNG</option>
            <option value="jpeg">JPEG</option>
            <option value="webp">WebP</option>
          </select>
          <button
            type="button"
            onClick={() => void runExport("copy")}
            disabled={busy !== null}
            className="flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12px] font-medium text-fg ring-1 ring-line hover:bg-raised disabled:opacity-50"
            title={`Copy (${formatShortcut("CommandOrControl+C")})`}
          >
            <Copy size={14} /> {busy === "copy" ? "Copying…" : "Copy"}
          </button>
          <button
            type="button"
            onClick={() => void runExport("save")}
            disabled={busy !== null}
            className="flex items-center gap-1.5 rounded-lg bg-accent px-3 py-1.5 text-[12px] font-semibold text-accent-ink hover:bg-accent-hover disabled:opacity-50"
            title={`Save (${formatShortcut("CommandOrControl+S")})`}
          >
            <Download size={14} /> {busy === "save" ? "Saving…" : "Save"}
          </button>
        </div>
      </header>

      <div className="flex min-h-0 flex-1">
        <nav aria-label="Tools" className="flex w-[52px] shrink-0 flex-col items-center gap-1 border-r border-line py-2">
          {TOOLS.map((item) => (
            <button
              key={item.tool}
              type="button"
              onClick={() => {
                setTool(item.tool);
                setPendingCrop(null);
              }}
              title={`${item.label} (${item.key})`}
              aria-label={`${item.label} (${item.key})`}
              aria-pressed={tool === item.tool}
              aria-keyshortcuts={item.key.toUpperCase()}
              className={`grid size-9 place-items-center rounded-lg transition-colors ${
                tool === item.tool ? "bg-accent/15 text-accent ring-1 ring-accent/40" : "text-muted hover:bg-raised hover:text-fg"
              }`}
            >
              {item.icon}
            </button>
          ))}
          <div className="my-1 h-px w-6 bg-line" />
          <button
            type="button"
            onClick={() => void insertImage()}
            title="Insert image (I)"
            aria-label="Insert image (I)"
            className="grid size-9 place-items-center rounded-lg text-muted transition-colors hover:bg-raised hover:text-fg"
          >
            <ImagePlus size={17} />
          </button>
        </nav>

        <CanvasStage
          ref={stageRef}
          doc={doc}
          tool={tool}
          style={style}
          selectedIds={selectedIds}
          image={image}
          images={images}
          pendingCrop={pendingCrop}
          onPendingCrop={setPendingCrop}
          onSelect={selectOne}
          onSelectMany={selectMany}
          onCommit={commitGesture}
          onGestureStart={beginGesture}
          onZoom={setZoom}
        />

        <aside className="flex w-[260px] shrink-0 flex-col border-l border-line">
          <div className="flex-1 overflow-y-auto p-3">
            {pendingCrop ? (
              <div className="mb-3 rounded-xl border border-accent/40 bg-accent/10 p-3">
                <p className="text-[12px] font-medium text-fg">
                  Crop to {pendingCrop.width} × {pendingCrop.height}
                </p>
                <div className="mt-2 flex gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      apply(setCrop(doc, pendingCrop));
                      setPendingCrop(null);
                    }}
                    className="flex-1 rounded-lg bg-accent px-2 py-1.5 text-[12px] font-semibold text-accent-ink"
                  >
                    Apply
                  </button>
                  <button type="button" onClick={() => setPendingCrop(null)} className="rounded-lg px-2 py-1.5 text-[12px] text-muted ring-1 ring-line hover:text-fg">
                    Cancel
                  </button>
                </div>
              </div>
            ) : null}

            {single ? (
              <NodeInspector
                node={single}
                onChangeStyle={patchStyle}
                onChangeText={(text) => setNode({ text } as Partial<EditorNode>)}
                onChangeNumber={(number) => setNode({ number } as Partial<EditorNode>)}
                onChangeRotation={(rotation) => setNode({ rotation })}
                onRaise={() => apply(raiseNode(doc, single.id))}
                onLower={() => apply(lowerNode(doc, single.id))}
                onDelete={() => {
                  apply(removeNode(doc, single.id));
                  setSelectedIds([]);
                }}
              />
            ) : selected.length > 1 ? (
              <MultiInspector
                count={selected.length}
                onAlign={(edge) => apply(alignNodes(doc, selectedIds, edge))}
                onRotate={(angle) => apply(rotateNodes(doc, selectedIds, angle))}
                onRaise={() => {
                  let next = doc;
                  for (const id of selectedIds) next = raiseNode(next, id);
                  apply(next);
                }}
                onLower={() => {
                  let next = doc;
                  for (const id of selectedIds) next = lowerNode(next, id);
                  apply(next);
                }}
                onDelete={() => {
                  let next = doc;
                  for (const id of selectedIds) next = removeNode(next, id);
                  apply(next);
                  setSelectedIds([]);
                }}
              />
            ) : (
              <>
                <p className="text-[11px] font-medium uppercase tracking-wide text-subtle">Effects</p>
                {doc.effects.length === 0 ? (
                  <p className="mt-2 text-[12px] leading-relaxed text-muted">
                    Pick <span className="text-fg">Blur</span> or <span className="text-fg">Pixelate</span> and drag over the area to hide, or <span className="text-fg">Magnifier</span> to zoom a detail. Preview is approximate; export is pixel-accurate.
                  </p>
                ) : (
                  <ul className="mt-2 space-y-2">
                    {doc.effects.map((effect, index) => (
                      <li key={`${effect.effect}-${index}`} className="rounded-lg bg-raised/60 p-2">
                        <div className="flex items-center justify-between">
                          <span className="text-[12px] capitalize text-fg">{effect.effect}</span>
                          <button
                            type="button"
                            onClick={() => apply(removeEffect(doc, index))}
                            className="text-subtle hover:text-danger"
                            aria-label={`Remove ${effect.effect}`}
                          >
                            <Trash2 size={13} />
                          </button>
                        </div>
                        {effect.effect === "blur" ? (
                          <RangeRow label="Radius" value={effect.radius} min={1} max={64} onChange={(radius) => apply(updateEffect(doc, index, { ...effect, radius }))} />
                        ) : null}
                        {effect.effect === "pixelate" ? (
                          <RangeRow label="Block" value={effect.block} min={2} max={48} onChange={(block) => apply(updateEffect(doc, index, { ...effect, block }))} />
                        ) : null}
                        {effect.effect === "magnifier" ? (
                          <RangeRow
                            label="Zoom"
                            value={Math.round(effect.zoom * 10) / 10}
                            min={1.2}
                            max={8}
                            onChange={(zoom) => apply(updateEffect(doc, index, { ...effect, zoom }))}
                          />
                        ) : null}
                        {effect.effect === "crop" ? (
                          <p className="mt-1 text-[11px] text-muted">
                            {effect.box.width} × {effect.box.height}
                          </p>
                        ) : null}
                      </li>
                    ))}
                  </ul>
                )}
              </>
            )}
          </div>
          <div className="border-t border-line p-3 text-[11px] leading-relaxed text-muted">
            {draftRestored ? (
              <button
                type="button"
                onClick={() => {
                  api.editorDiscardDraft(captureId).catch(() => undefined);
                  setDoc(emptyDocument(captureId, load.width, load.height));
                  setPast([]);
                  setFuture([]);
                  setDraftRestored(false);
                  setStatus("Draft discarded");
                }}
                className="mb-2 text-left text-warn underline-offset-2 hover:underline"
              >
                Draft restored · start fresh
              </button>
            ) : null}
            {error ? (
              <p role="alert" className="text-danger">
                {error}
              </p>
            ) : status ? (
              <p role="status" aria-live="polite" className="text-muted">
                {status}
              </p>
            ) : null}
            <p className="mt-1 text-subtle">Annotations render at source resolution. Blur and pixelate run in Rust on export.</p>
          </div>
        </aside>
      </div>
    </div>
  );
}

function IconButton({
  label,
  onClick,
  disabled,
  children,
}: {
  label: string;
  onClick: () => void;
  disabled?: boolean;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={label}
      aria-label={label}
      className="grid size-8 place-items-center rounded-lg text-muted hover:bg-raised hover:text-fg disabled:opacity-40"
    >
      {children}
    </button>
  );
}

function RangeRow({
  label,
  value,
  min,
  max,
  onChange,
  unit = "",
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  unit?: string;
  onChange: (value: number) => void;
}) {
  return (
    <label className="mt-2 flex items-center gap-2 text-[11px] text-muted">
      <span className="w-12">{label}</span>
      <input
        type="range"
        min={min}
        max={max}
        value={value}
        onChange={(event) => onChange(Number(event.target.value))}
        className="h-1 flex-1 accent-accent"
      />
      <span className="w-8 text-right tabular-nums text-fg">
        {value}
        {unit}
      </span>
    </label>
  );
}

function NodeInspector({
  node,
  onChangeStyle,
  onChangeText,
  onChangeNumber,
  onChangeRotation,
  onRaise,
  onLower,
  onDelete,
}: {
  node: EditorNode;
  onChangeStyle: (patch: Partial<EditorStyle>) => void;
  onChangeText: (text: string) => void;
  onChangeNumber: (number: number) => void;
  onChangeRotation: (rotation: number) => void;
  onRaise: () => void;
  onLower: () => void;
  onDelete: () => void;
}) {
  const color = node.style.stroke ?? "#ff453a";
  return (
    <div>
      <div className="flex items-center justify-between">
        <p className="text-[11px] font-medium uppercase tracking-wide text-subtle">{node.kind}</p>
        <div className="flex items-center gap-1">
          <button type="button" onClick={onRaise} className="text-subtle hover:text-fg" aria-label="Bring forward" title="Bring forward (])">
            <ArrowUp size={14} />
          </button>
          <button type="button" onClick={onLower} className="text-subtle hover:text-fg" aria-label="Send backward" title="Send backward ([)">
            <ArrowDown size={14} />
          </button>
          <button type="button" onClick={onDelete} className="text-subtle hover:text-danger" aria-label="Delete annotation">
            <Trash2 size={14} />
          </button>
        </div>
      </div>

      <RangeRow
        label="Rotate"
        value={node.rotation}
        min={0}
        max={359}
        unit="°"
        onChange={(rotation) => onChangeRotation(Math.round(rotation))}
      />

      <p className="mt-3 text-[11px] text-muted">Color</p>
      <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
        {STYLE_COLORS.map((swatch) => (
          <button
            key={swatch}
            type="button"
            aria-label={`Use ${swatch}`}
            onClick={() => onChangeStyle({ stroke: swatch })}
            className={`size-6 rounded-full ring-2 ring-offset-2 ring-offset-canvas ${color === swatch ? "ring-white/70" : "ring-transparent"}`}
            style={{ backgroundColor: swatch }}
          />
        ))}
        <label className="relative size-6 cursor-pointer overflow-hidden rounded-full ring-2 ring-transparent" title="Custom color">
          <span className="absolute inset-0 rounded-full" style={{ background: "conic-gradient(#ff453a,#ffd60a,#30d158,#64d2ff,#0a84ff,#ff453a)" }} />
          <input type="color" value={color} onChange={(event) => onChangeStyle({ stroke: event.target.value })} className="absolute inset-0 cursor-pointer opacity-0" />
        </label>
      </div>

      <RangeRow label="Width" value={node.style.strokeWidth} min={1} max={14} onChange={(strokeWidth) => onChangeStyle({ strokeWidth })} />

      <label className="mt-3 flex items-center justify-between text-[12px] text-muted">
        <span>Fill</span>
        <input
          type="checkbox"
          checked={node.style.fill !== null}
          onChange={(event) => onChangeStyle({ fill: event.target.checked ? node.style.stroke : null })}
          className="size-4 accent-accent"
        />
      </label>

      {node.kind === "text" ? (
        <textarea
          value={node.text}
          onChange={(event) => onChangeText(event.target.value)}
          rows={3}
          className="mt-3 w-full resize-none rounded-lg bg-raised px-2 py-1.5 text-[12px] text-fg outline-none ring-1 ring-line focus:ring-accent"
        />
      ) : null}

      {node.kind === "step" ? (
        <label className="mt-3 flex items-center justify-between text-[12px] text-muted">
          <span>Number</span>
          <input
            type="number"
            min={1}
            value={node.number}
            onChange={(event) => onChangeNumber(Math.max(1, Number(event.target.value) || 1))}
            className="w-16 rounded-md bg-raised px-2 py-1 text-right text-[12px] text-fg ring-1 ring-line focus:ring-accent"
          />
        </label>
      ) : null}
    </div>
  );
}

function MultiInspector({
  count,
  onAlign,
  onRotate,
  onRaise,
  onLower,
  onDelete,
}: {
  count: number;
  onAlign: (edge: AlignEdge) => void;
  onRotate: (angle: number) => void;
  onRaise: () => void;
  onLower: () => void;
  onDelete: () => void;
}) {
  const alignments: Array<{ edge: AlignEdge; label: string; title: string }> = [
    { edge: "left", label: "L", title: "Align left" },
    { edge: "center", label: "C", title: "Align horizontal centers" },
    { edge: "right", label: "R", title: "Align right" },
    { edge: "top", label: "T", title: "Align top" },
    { edge: "middle", label: "M", title: "Align vertical centers" },
    { edge: "bottom", label: "B", title: "Align bottom" },
  ];
  return (
    <div>
      <div className="flex items-center justify-between">
        <p className="text-[11px] font-medium uppercase tracking-wide text-subtle">{count} selected</p>
        <div className="flex items-center gap-1">
          <button type="button" onClick={onRaise} className="text-subtle hover:text-fg" aria-label="Bring forward" title="Bring forward (])">
            <ArrowUp size={14} />
          </button>
          <button type="button" onClick={onLower} className="text-subtle hover:text-fg" aria-label="Send backward" title="Send backward ([)">
            <ArrowDown size={14} />
          </button>
          <button type="button" onClick={onDelete} className="text-subtle hover:text-danger" aria-label="Delete selection">
            <Trash2 size={14} />
          </button>
        </div>
      </div>
      <p className="mt-3 text-[11px] text-muted">Rotate</p>
      <div className="mt-1.5 grid grid-cols-4 gap-1">
        {[-90, -15, 15, 90].map((angle) => (
          <button
            key={angle}
            type="button"
            onClick={() => onRotate(angle)}
            title={`Rotate ${Math.abs(angle)}° ${angle < 0 ? "counter-clockwise" : "clockwise"}`}
            aria-label={`Rotate ${Math.abs(angle)} degrees ${angle < 0 ? "counter-clockwise" : "clockwise"}`}
            className="rounded-md bg-raised py-1.5 text-[11px] font-medium tabular-nums text-muted hover:text-fg"
          >
            {angle > 0 ? `+${angle}` : angle}°
          </button>
        ))}
      </div>
      <p className="mt-3 text-[11px] text-muted">Align</p>
      <div className="mt-1.5 grid grid-cols-6 gap-1">
        {alignments.map((item) => (
          <button
            key={item.edge}
            type="button"
            onClick={() => onAlign(item.edge)}
            title={item.title}
            aria-label={item.title}
            className="rounded-md bg-raised py-1.5 text-[11px] font-medium text-muted hover:text-fg"
          >
            {item.label}
          </button>
        ))}
      </div>
      <p className="mt-3 text-[11px] leading-relaxed text-muted">
        Drag to move the selection together, or drag the round handle above it to rotate freely (hold Shift
        to snap to 15°). Arrow keys nudge by 1 px, Shift by 10 px. Alignment guides snap to other
        annotations and the canvas.
      </p>
    </div>
  );
}

function EditorUnavailable() {
  return (
    <div className="grid h-screen place-items-center bg-canvas p-6 text-center">
      <div className="max-w-sm">
        <p className="text-sm font-medium text-fg">The editor runs in the desktop app</p>
        <p className="mt-2 text-[12px] leading-relaxed text-muted">
          Browsers cannot read local captures. Open ScreenX and annotate a screenshot from history.
        </p>
      </div>
    </div>
  );
}
