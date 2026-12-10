import {
  ArrowUpRight,
  Check,
  Droplets,
  Grid3x3,
  Highlighter,
  ListOrdered,
  PenLine,
  Square,
  Type,
  Undo2,
} from "lucide-react";
import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
} from "react";
import type { PointerEvent as ReactPointerEvent } from "react";
import type { Rect } from "../../lib/types";
import {
  addEffect,
  addNode,
  buildNode,
  buildPenNode,
  defaultStyle,
  emptyDocument,
} from "../editor/doc";
import { renderAnnotations } from "../editor/render";
import type {
  EditorDocument,
  EditorEffect,
  EditorStyle,
  EditorTool,
} from "../editor/types";

export interface CaptureAnnotatorHandle {
  /** The document in display coordinates; empty when nothing was drawn. */
  snapshot(): EditorDocument | null;
}

interface Props {
  selection: Rect;
  active: boolean;
  onCountChange(count: number): void;
  onExit(): void;
  demo?: boolean;
}

type Tool = Extract<
  EditorTool,
  "rect" | "arrow" | "pen" | "highlighter" | "text" | "step" | "blur" | "pixelate"
>;

type Drag =
  | { kind: "shape"; start: { x: number; y: number }; current: { x: number; y: number } }
  | { kind: "pen"; points: Array<{ x: number; y: number }> };

const COLORS = ["#ff453a", "#ffd60a", "#30d158", "#4c8dff", "#ffffff", "#111113"];

const TOOLS: Array<{ tool: Tool; label: string; hint: string; Icon: typeof Square }> = [
  { tool: "rect", label: "Rectangle", hint: "R", Icon: Square },
  { tool: "arrow", label: "Arrow", hint: "A", Icon: ArrowUpRight },
  { tool: "pen", label: "Pen", hint: "P", Icon: PenLine },
  { tool: "highlighter", label: "Highlighter", hint: "H", Icon: Highlighter },
  { tool: "text", label: "Text", hint: "T", Icon: Type },
  { tool: "step", label: "Step number", hint: "N", Icon: ListOrdered },
  { tool: "blur", label: "Blur", hint: "B", Icon: Droplets },
  { tool: "pixelate", label: "Pixelate", hint: "X", Icon: Grid3x3 },
];

const MIN_BOX = 4;

/**
 * Lightweight annotation surface drawn directly on the capture overlay's
 * selection. It shares the editor document model so blur and pixelate are
 * applied by the Rust effect pass on commit, never by the canvas.
 */
export const CaptureAnnotator = forwardRef<CaptureAnnotatorHandle, Props>(
  function CaptureAnnotator({ selection, active, onCountChange, onExit, demo = false }, ref) {
    const [doc, setDoc] = useState<EditorDocument>(() =>
      emptyDocument("overlay", Math.max(1, Math.round(selection.width)), Math.max(1, Math.round(selection.height))),
    );
    const [tool, setTool] = useState<Tool>("arrow");
    const [color, setColor] = useState(COLORS[0]);
    const [draft, setDraft] = useState<Drag | null>(null);
    const [textDraft, setTextDraft] = useState<{ x: number; y: number; value: string } | null>(
      null,
    );
    const canvasRef = useRef<HTMLCanvasElement | null>(null);
    const dragRef = useRef<Drag | null>(null);
    const docRef = useRef(doc);
    docRef.current = doc;

    const style = useMemo<EditorStyle>(
      () =>
        tool === "highlighter"
          ? defaultStyle({ stroke: color, strokeWidth: 16, fontSize: 24 })
          : defaultStyle({ stroke: color, strokeWidth: 3, fontSize: 26 }),
      [color, tool],
    );

    useImperativeHandle(
      ref,
      () => ({
        snapshot() {
          return docRef.current.nodes.length + docRef.current.effects.length > 0
            ? docRef.current
            : null;
        },
      }),
      [],
    );

    useEffect(() => {
      onCountChange(doc.nodes.length + doc.effects.length);
    }, [doc, onCountChange]);

    // Dev hook: seed a document so the commit path can be verified without
    // synthetic input events.
    useEffect(() => {
      if (!demo) return;
      const width = Math.max(1, Math.round(selection.width));
      const height = Math.max(1, Math.round(selection.height));
      const base = emptyDocument("overlay-demo", width, height);
      const red = defaultStyle({ stroke: "#ff453a", strokeWidth: 4 });
      const yellow = defaultStyle({ stroke: "#ffd60a", strokeWidth: 4 });
      const nodes = [
        buildNode("rect", { start: { x: 24, y: 28 }, end: { x: width * 0.55, y: height * 0.35 }, square: false }, base, red),
        buildNode("arrow", { start: { x: 30, y: height * 0.62 }, end: { x: width * 0.42, y: height * 0.45 }, square: false }, base, yellow),
        buildNode("step", { start: { x: width * 0.6, y: height * 0.2 }, end: { x: width * 0.6, y: height * 0.2 }, square: false }, base, red),
        buildNode("text", { start: { x: width * 0.08, y: height * 0.72 }, end: { x: width * 0.08, y: height * 0.72 }, square: false }, base, red),
      ].filter((node) => node !== null);
      if (nodes.length > 0 && nodes[nodes.length - 1]?.kind === "text") {
        const textNode = nodes[nodes.length - 1];
        if (textNode.kind === "text") nodes[nodes.length - 1] = { ...textNode, text: "Quick note" };
      }
      setDoc({
        ...base,
        nodes,
        effects: [
          { effect: "blur", box: { x: width * 0.5, y: height * 0.08, width: width * 0.3, height: height * 0.09 }, radius: 10 },
        ],
      });
    }, [demo, selection.height, selection.width]);

    // Redraw the annotation preview from the shared document model.
    useEffect(() => {
      const canvas = canvasRef.current;
      if (!canvas) return;
      const context = canvas.getContext("2d");
      if (!context) return;
      const rendered = renderAnnotations(doc);
      context.clearRect(0, 0, canvas.width, canvas.height);
      context.drawImage(rendered, 0, 0);

      const preview = draft;
      if (!preview) return;
      context.save();
      context.strokeStyle = color;
      context.lineWidth = 2;
      context.setLineDash([5, 4]);
      if (preview.kind === "shape") {
        const x = Math.min(preview.start.x, preview.current.x);
        const y = Math.min(preview.start.y, preview.current.y);
        const width = Math.abs(preview.current.x - preview.start.x);
        const height = Math.abs(preview.current.y - preview.start.y);
        if (tool === "rect") context.strokeRect(x, y, width, height);
        else if (tool === "blur" || tool === "pixelate") context.strokeRect(x, y, width, height);
        else {
          context.beginPath();
          context.moveTo(preview.start.x, preview.start.y);
          context.lineTo(preview.current.x, preview.current.y);
          context.stroke();
        }
      } else if (preview.points.length > 1) {
        context.beginPath();
        context.moveTo(preview.points[0].x, preview.points[0].y);
        for (const point of preview.points.slice(1)) context.lineTo(point.x, point.y);
        context.stroke();
      }
      context.restore();
    }, [color, doc, draft, tool]);

    const local = useCallback(
      (event: { clientX: number; clientY: number }) => {
        const canvas = canvasRef.current;
        if (!canvas) return { x: 0, y: 0 };
        const bounds = canvas.getBoundingClientRect();
        return {
          x: Math.max(0, Math.min(doc.width, event.clientX - bounds.left)),
          y: Math.max(0, Math.min(doc.height, event.clientY - bounds.top)),
        };
      },
      [doc.height, doc.width],
    );

    const addStep = useCallback(
      (at: { x: number; y: number }) => {
        const node = buildNode("step", { start: at, end: at, square: false }, docRef.current, style);
        if (node) setDoc((current) => addNode(current, node));
      },
      [style],
    );

    const begin = (event: ReactPointerEvent<HTMLCanvasElement>) => {
      if (!active) return;
      event.stopPropagation();
      const at = local(event);
      event.currentTarget.setPointerCapture(event.pointerId);

      if (tool === "text") {
        setTextDraft({ x: at.x, y: at.y, value: "" });
        return;
      }
      if (tool === "step") {
        addStep(at);
        return;
      }
      if (tool === "pen" || tool === "highlighter") {
        const drag: Drag = { kind: "pen", points: [at] };
        dragRef.current = drag;
        setDraft(drag);
        return;
      }
      const drag: Drag = { kind: "shape", start: at, current: at };
      dragRef.current = drag;
      setDraft(drag);
    };

    const move = (event: ReactPointerEvent<HTMLCanvasElement>) => {
      const drag = dragRef.current;
      if (!drag || !active) return;
      const at = local(event);
      if (drag.kind === "pen") {
        drag.points.push(at);
        setDraft({ kind: "pen", points: [...drag.points] });
      } else {
        setDraft({ kind: "shape", start: drag.start, current: at });
      }
    };

    const end = (event: ReactPointerEvent<HTMLCanvasElement>) => {
      const drag = dragRef.current;
      dragRef.current = null;
      setDraft(null);
      if (!drag) return;
      const at = local(event);

      if (drag.kind === "pen") {
        const node = buildPenNode(tool === "highlighter" ? "highlighter" : "pen", drag.points, docRef.current, style);
        if (node) setDoc((current) => addNode(current, node));
        return;
      }

      const geometry = { start: drag.start, end: at, square: event.shiftKey };
      if (tool === "blur" || tool === "pixelate") {
        const x = Math.min(drag.start.x, at.x);
        const y = Math.min(drag.start.y, at.y);
        const width = Math.abs(at.x - drag.start.x);
        const height = Math.abs(at.y - drag.start.y);
        if (width < MIN_BOX || height < MIN_BOX) return;
        const box = {
          x: Math.round(x),
          y: Math.round(y),
          width: Math.round(width),
          height: Math.round(height),
        };
        const effect: EditorEffect =
          tool === "blur"
            ? { effect: "blur", box, radius: 12 }
            : { effect: "pixelate", box, block: 10 };
        setDoc((current) => addEffect(current, effect));
        return;
      }
      const node = buildNode(tool, geometry, docRef.current, style);
      if (node) setDoc((current) => addNode(current, node));
    };

    const commitText = (value: string) => {
      const at = textDraft;
      setTextDraft(null);
      const text = value.trim();
      if (!at || !text) return;
      const node = buildNode("text", { start: at, end: at, square: false }, docRef.current, style);
      if (node && node.kind === "text") {
        setDoc((current) => addNode(current, { ...node, text }));
      }
    };

    const undo = () => {
      setDoc((current) => {
        if (current.nodes.length > 0) {
          return { ...current, nodes: current.nodes.slice(0, -1) };
        }
        if (current.effects.length > 0) {
          return { ...current, effects: current.effects.slice(0, -1) };
        }
        return current;
      });
    };

    return (
      <div
        className={`absolute z-20 ${active ? "" : "pointer-events-none opacity-0"}`}
        style={{ left: selection.x, top: selection.y, width: selection.width, height: selection.height }}
        onPointerDown={(event) => event.stopPropagation()}
        onDoubleClick={(event) => event.stopPropagation()}
        aria-hidden={!active}
      >
        <div
          role="toolbar"
          aria-label="Annotation tools"
          className={`pointer-events-auto absolute left-0 flex items-center gap-0.5 rounded-xl border border-line/80 bg-surface/95 p-1 shadow-[0_10px_35px_rgba(0,0,0,0.6)] backdrop-blur ${
            selection.y > 64 ? "bottom-full mb-2" : "top-1"
          }`}
          onPointerDown={(event) => event.stopPropagation()}
        >
          {TOOLS.map(({ tool: item, label, hint, Icon }) => (
            <button
              key={item}
              type="button"
              title={`${label} (${hint})`}
              onClick={() => setTool(item)}
              className={`grid size-7 place-items-center rounded-lg transition-colors ${
                tool === item ? "bg-accent text-accent-ink" : "text-muted hover:bg-raised hover:text-fg"
              }`}
            >
              <Icon size={14} strokeWidth={1.9} />
            </button>
          ))}
          <span className="mx-1 h-4 w-px bg-line" />
          {COLORS.map((swatch) => (
            <button
              key={swatch}
              type="button"
              aria-label={`Color ${swatch}`}
              aria-pressed={color === swatch}
              onClick={() => setColor(swatch)}
              className="grid size-6 place-items-center rounded-md"
            >
              <span
                className={`size-3.5 rounded-full border ${
                  color === swatch ? "ring-2 ring-fg ring-offset-1 ring-offset-surface" : "border-white/20"
                }`}
                style={{ backgroundColor: swatch }}
              />
            </button>
          ))}
          <span className="mx-1 h-4 w-px bg-line" />
          <button
            type="button"
            title="Undo last annotation"
            onClick={undo}
            className="grid size-7 place-items-center rounded-lg text-muted transition-colors hover:bg-raised hover:text-fg"
          >
            <Undo2 size={14} strokeWidth={1.9} />
          </button>
          <span className="ml-0.5 flex items-center gap-1 rounded-lg bg-ok/15 px-2 py-1 text-[10.5px] font-medium text-ok">
            <Check size={11} strokeWidth={2.2} />
            Enter to capture
          </span>
        </div>

        {textDraft ? (
          <input
            autoFocus
            value={textDraft.value}
            onChange={(event) => setTextDraft({ ...textDraft, value: event.target.value })}
            onKeyDown={(event) => {
              event.stopPropagation();
              if (event.key === "Enter") {
                event.preventDefault();
                commitText(textDraft.value);
              } else if (event.key === "Escape") {
                event.preventDefault();
                setTextDraft(null);
              }
            }}
            onBlur={() => commitText(textDraft.value)}
            placeholder="Type a note"
            className="absolute z-30 rounded-md border border-accent bg-surface px-2 py-1 text-[13px] text-fg shadow-xl outline-none"
            style={{ left: textDraft.x, top: textDraft.y, width: 180 }}
          />
        ) : null}

        <canvas
          ref={canvasRef}
          width={doc.width}
          height={doc.height}
          className="absolute inset-0 h-full w-full touch-none"
          style={{ cursor: active ? (tool === "text" ? "text" : "crosshair") : "default" }}
          onPointerDown={begin}
          onPointerMove={move}
          onPointerUp={end}
          onPointerCancel={end}
        />
        <span className="pointer-events-none absolute -inset-px rounded-sm ring-1 ring-accent/70" />
        <button
          type="button"
          title="Close annotations (Esc)"
          className="pointer-events-auto absolute -right-3 -top-3 grid size-6 place-items-center rounded-full border border-line bg-surface text-muted shadow-lg hover:text-fg"
          onClick={onExit}
        >
          <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
            <path d="M4 4l8 8M12 4l-8 8" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
          </svg>
        </button>
      </div>
    );
  },
);
