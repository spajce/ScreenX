import type { Rect } from "../../lib/types";
import type {
  EditorDocument,
  EditorEffect,
  EditorNode,
  EditorStyle,
  EditorTool,
} from "./types";

export const MAX_STEPS = 200;

export function newId(prefix: string): string {
  const random =
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID().replaceAll("-", "").slice(0, 12)
      : Math.random().toString(36).slice(2, 14);
  return `${prefix}_${random}`;
}

export function emptyDocument(baseRevision: string, width: number, height: number): EditorDocument {
  return { version: 1, baseRevision, width, height, effects: [], nodes: [] };
}

export function defaultStyle(overrides: Partial<EditorStyle> = {}): EditorStyle {
  return { stroke: "#ff453a", fill: null, strokeWidth: 3, fontSize: 28, ...overrides };
}

/** Normalizes a drag rectangle: positive extents, clipped to the document. */
export function normalizeRect(rect: Rect, width: number, height: number): Rect {
  const x1 = Math.max(0, Math.min(rect.x, width));
  const y1 = Math.max(0, Math.min(rect.y, height));
  const x2 = Math.max(0, Math.min(rect.x + rect.width, width));
  const y2 = Math.max(0, Math.min(rect.y + rect.height, height));
  return {
    x: Math.round(Math.min(x1, x2)),
    y: Math.round(Math.min(y1, y2)),
    width: Math.max(1, Math.round(Math.abs(x2 - x1))),
    height: Math.max(1, Math.round(Math.abs(y2 - y1))),
  };
}

export function pointBox(x: number, y: number): Rect {
  return { x: Math.round(x), y: Math.round(y), width: 1, height: 1 };
}

export interface DragGeometry {
  start: { x: number; y: number };
  end: { x: number; y: number };
  square: boolean;
}

function normalizedDrag(geometry: DragGeometry): Rect {
  const { x: x1, y: y1 } = geometry.start;
  let { x: x2, y: y2 } = geometry.end;
  if (geometry.square) {
    const size = Math.max(Math.abs(x2 - x1), Math.abs(y2 - y1));
    x2 = x1 + Math.sign(x2 - x1 || 1) * size;
    y2 = y1 + Math.sign(y2 - y1 || 1) * size;
  }
  return {
    x: Math.min(x1, x2),
    y: Math.min(y1, y2),
    width: Math.abs(x2 - x1),
    height: Math.abs(y2 - y1),
  };
}

/** Builds a node for the active drawing tool, or null when the drag is too small. */
export function buildNode(
  tool: EditorTool,
  geometry: DragGeometry,
  doc: EditorDocument,
  style: EditorStyle,
): EditorNode | null {
  const box = normalizeRect(normalizedDrag(geometry), doc.width, doc.height);
  const tiny = box.width < 3 && box.height < 3;

  if (tool === "text") {
    return {
      id: newId("node"),
      kind: "text",
      box: { ...pointBox(geometry.end.x, geometry.end.y), width: Math.max(120, doc.width / 4), height: style.fontSize * 1.4 },
      rotation: 0,
      opacity: 1,
      layer: 1,
      style,
      text: "Text",
    };
  }
  if (tool === "step") {
    const size = style.fontSize * 1.6;
    return {
      id: newId("node"),
      kind: "step",
      box: { x: Math.round(geometry.end.x - size / 2), y: Math.round(geometry.end.y - size / 2), width: Math.round(size), height: Math.round(size) },
      rotation: 0,
      opacity: 1,
      layer: 2,
      style,
      number: nextStep(doc),
    };
  }
  if (tool === "pen" || tool === "highlighter") {
    return null; // Freehand is built from a point list, not a drag box.
  }
  if (tiny) return null;

  const localPoints = (): [number, number, number, number] => [
    geometry.start.x - box.x,
    geometry.start.y - box.y,
    geometry.end.x - box.x,
    geometry.end.y - box.y,
  ];

  switch (tool) {
    case "rect":
      return { id: newId("node"), kind: "rect", box, rotation: 0, opacity: 1, layer: 1, style };
    case "ellipse":
      return { id: newId("node"), kind: "ellipse", box, rotation: 0, opacity: 1, layer: 1, style };
    case "line":
      return { id: newId("node"), kind: "line", box, rotation: 0, opacity: 1, layer: 1, style, points: localPoints() };
    case "arrow":
      return { id: newId("node"), kind: "arrow", box, rotation: 0, opacity: 1, layer: 1, style, points: localPoints() };
    default:
      return null;
  }
}

export function buildPenNode(
  tool: "pen" | "highlighter",
  points: Array<{ x: number; y: number }>,
  doc: EditorDocument,
  style: EditorStyle,
): EditorNode | null {
  if (points.length < 2) return null;
  const xs = points.map((point) => point.x);
  const ys = points.map((point) => point.y);
  const box = normalizeRect(
    { x: Math.min(...xs), y: Math.min(...ys), width: Math.max(...xs) - Math.min(...xs), height: Math.max(...ys) - Math.min(...ys) },
    doc.width,
    doc.height,
  );
  const local = points.map((point) => [
    Math.round(point.x - box.x),
    Math.round(point.y - box.y),
  ] as [number, number]);
  return {
    id: newId("node"),
    kind: "pen",
    box,
    rotation: 0,
    opacity: tool === "highlighter" ? 0.35 : 1,
    layer: tool === "highlighter" ? 0 : 1,
    style: tool === "highlighter" ? { ...style, stroke: "#ffd60a", strokeWidth: 18 } : style,
    points: local,
  };
}

export function nextStep(doc: EditorDocument): number {
  const numbers = doc.nodes.filter((node) => node.kind === "step").map((node) => node.number);
  return numbers.length === 0 ? 1 : Math.max(...numbers) + 1;
}

export function addNode(doc: EditorDocument, node: EditorNode): EditorDocument {
  return { ...doc, nodes: [...doc.nodes, node] };
}

export function updateNode(doc: EditorDocument, id: string, patch: Partial<EditorNode>): EditorDocument {
  return {
    ...doc,
    nodes: doc.nodes.map((node) => (node.id === id ? ({ ...node, ...patch } as EditorNode) : node)),
  };
}

export function removeNode(doc: EditorDocument, id: string): EditorDocument {
  return { ...doc, nodes: doc.nodes.filter((node) => node.id !== id) };
}

export function addEffect(doc: EditorDocument, effect: EditorEffect): EditorDocument {
  return { ...doc, effects: [...doc.effects, effect] };
}

export function removeEffect(doc: EditorDocument, index: number): EditorDocument {
  return { ...doc, effects: doc.effects.filter((_, position) => position !== index) };
}

export function updateEffect(doc: EditorDocument, index: number, effect: EditorEffect): EditorDocument {
  return { ...doc, effects: doc.effects.map((item, position) => (position === index ? effect : item)) };
}

export function cropBox(doc: EditorDocument): Rect | null {
  const crop = doc.effects.find((effect) => effect.effect === "crop");
  return crop ? crop.box : null;
}

export function outputSize(doc: EditorDocument): { width: number; height: number } {
  const crop = cropBox(doc);
  return crop ? { width: crop.width, height: crop.height } : { width: doc.width, height: doc.height };
}

/** Replaces an existing crop effect and keeps the crop non-destructive. */
export function setCrop(doc: EditorDocument, box: Rect): EditorDocument {
  const effects = doc.effects.filter((effect) => effect.effect !== "crop");
  return { ...doc, effects: [...effects, { effect: "crop", box: normalizeRect(box, doc.width, doc.height) }] };
}

/** Rust deserializes boxes as integers; sources of rounding drift get fixed here. */
export function sanitizeDocument(doc: EditorDocument): EditorDocument {
  const roundBox = (box: Rect): Rect => ({
    x: Math.round(box.x),
    y: Math.round(box.y),
    width: Math.max(1, Math.round(box.width)),
    height: Math.max(1, Math.round(box.height)),
  });
  const nodes = doc.nodes.map((node) => {
    const next = { ...node, box: roundBox(node.box) } as EditorNode;
    if (next.kind === "line" || next.kind === "arrow") {
      next.points = next.points.map((value) => Math.round(value)) as [number, number, number, number];
    }
    if (next.kind === "pen") {
      next.points = next.points.map(([x, y]) => [Math.round(x), Math.round(y)] as [number, number]);
    }
    if (next.kind === "step") next.number = Math.max(1, Math.round(next.number));
    return next;
  });
  const effects = doc.effects.map((effect) => {
    if (effect.effect === "blur") return { ...effect, box: roundBox(effect.box), radius: Math.max(1, Math.round(effect.radius)) };
    if (effect.effect === "pixelate") return { ...effect, box: roundBox(effect.box), block: Math.max(2, Math.round(effect.block)) };
    if (effect.effect === "spotlight") return { ...effect, box: roundBox(effect.box) };
    if (effect.effect === "highlight") return { ...effect, box: roundBox(effect.box) };
    if (effect.effect === "crop") return { ...effect, box: roundBox(effect.box) };
    return effect;
  });
  return { ...doc, nodes, effects };
}

/** Move a node one step to the front within the document order. */
export function raiseNode(doc: EditorDocument, id: string): EditorDocument {
  const index = doc.nodes.findIndex((node) => node.id === id);
  if (index < 0 || index === doc.nodes.length - 1) return doc;
  const nodes = [...doc.nodes];
  [nodes[index], nodes[index + 1]] = [nodes[index + 1], nodes[index]];
  return { ...doc, nodes };
}

/** Move a node one step to the back within the document order. */
export function lowerNode(doc: EditorDocument, id: string): EditorDocument {
  const index = doc.nodes.findIndex((node) => node.id === id);
  if (index <= 0) return doc;
  const nodes = [...doc.nodes];
  [nodes[index], nodes[index - 1]] = [nodes[index - 1], nodes[index]];
  return { ...doc, nodes };
}

/** Center a pasted image in the document, never larger than 60% of its width. */
export function moveNodes(doc: EditorDocument, ids: string[], dx: number, dy: number): EditorDocument {
  const selected = new Set(ids);
  return {
    ...doc,
    nodes: doc.nodes.map((node) =>
      selected.has(node.id)
        ? {
            ...node,
            box: {
              ...node.box,
              x: Math.round(node.box.x + dx),
              y: Math.round(node.box.y + dy),
            },
          }
        : node,
    ),
  };
}

export type AlignEdge = "left" | "center" | "right" | "top" | "middle" | "bottom";

export function selectionBounds(nodes: EditorNode[]): Rect | null {
  if (nodes.length === 0) return null;
  let x1 = Infinity;
  let y1 = Infinity;
  let x2 = -Infinity;
  let y2 = -Infinity;
  for (const node of nodes) {
    x1 = Math.min(x1, node.box.x, node.box.x + node.box.width);
    y1 = Math.min(y1, node.box.y, node.box.y + node.box.height);
    x2 = Math.max(x2, node.box.x, node.box.x + node.box.width);
    y2 = Math.max(y2, node.box.y, node.box.y + node.box.height);
  }
  return { x: Math.round(x1), y: Math.round(y1), width: Math.round(x2 - x1), height: Math.round(y2 - y1) };
}

/** Aligns the selected nodes against the selection bounds. */
export function alignNodes(doc: EditorDocument, ids: string[], edge: AlignEdge): EditorDocument {
  const selected = doc.nodes.filter((node) => ids.includes(node.id));
  const bounds = selectionBounds(selected);
  if (!bounds || selected.length < 2) return doc;
  return {
    ...doc,
    nodes: doc.nodes.map((node) => {
      if (!ids.includes(node.id)) return node;
      let x = node.box.x;
      let y = node.box.y;
      if (edge === "left") x = bounds.x;
      if (edge === "center") x = Math.round(bounds.x + (bounds.width - node.box.width) / 2);
      if (edge === "right") x = bounds.x + bounds.width - node.box.width;
      if (edge === "top") y = bounds.y;
      if (edge === "middle") y = Math.round(bounds.y + (bounds.height - node.box.height) / 2);
      if (edge === "bottom") y = bounds.y + bounds.height - node.box.height;
      return { ...node, box: { ...node.box, x, y } };
    }),
  };
}

/** Rotates the selection around its own center, moving boxes and adding to each rotation. */
/** Scales the selected boxes about a fixed anchor point (group resize). */
export function scaleNodes(
  doc: EditorDocument,
  ids: string[],
  sx: number,
  sy: number,
  anchor: { x: number; y: number },
): EditorDocument {
  if (ids.length === 0 || (sx === 1 && sy === 1)) return doc;
  const selected = new Set(ids);
  return {
    ...doc,
    nodes: doc.nodes.map((node) => {
      if (!selected.has(node.id)) return node;
      return {
        ...node,
        box: {
          ...node.box,
          x: Math.round(anchor.x + (node.box.x - anchor.x) * sx),
          y: Math.round(anchor.y + (node.box.y - anchor.y) * sy),
          width: Math.max(16, Math.round(node.box.width * sx)),
          height: Math.max(16, Math.round(node.box.height * sy)),
        },
      };
    }),
  };
}

export function rotateNodes(doc: EditorDocument, ids: string[], deltaDegrees: number): EditorDocument {
  const selected = doc.nodes.filter((node) => ids.includes(node.id));
  const bounds = selectionBounds(selected);
  if (!bounds || selected.length < 2 || deltaDegrees === 0) return doc;
  const centerX = bounds.x + bounds.width / 2;
  const centerY = bounds.y + bounds.height / 2;
  const radians = (deltaDegrees * Math.PI) / 180;
  const cos = Math.cos(radians);
  const sin = Math.sin(radians);
  return {
    ...doc,
    nodes: doc.nodes.map((node) => {
      if (!ids.includes(node.id)) return node;
      const offsetX = node.box.x - centerX;
      const offsetY = node.box.y - centerY;
      const nextX = centerX + offsetX * cos - offsetY * sin;
      const nextY = centerY + offsetX * sin + offsetY * cos;
      return {
        ...node,
        box: {
          ...node.box,
          x: Math.round(nextX) + 0,
          y: Math.round(nextY) + 0,
        },
        rotation: ((node.rotation + deltaDegrees) % 360 + 360) % 360,
      };
    }),
  };
}

export function buildImageNode(
  doc: EditorDocument,
  path: string,
  width: number,
  height: number,
): EditorNode {
  const scale = Math.min(1, (doc.width * 0.6) / Math.max(1, width));
  const boxWidth = Math.max(8, Math.round(width * scale));
  const boxHeight = Math.max(8, Math.round(height * scale));
  return {
    id: newId("node"),
    kind: "image",
    box: {
      x: Math.round((doc.width - boxWidth) / 2),
      y: Math.round((doc.height - boxHeight) / 2),
      width: boxWidth,
      height: boxHeight,
    },
    rotation: 0,
    opacity: 1,
    layer: 2,
    style: defaultStyle(),
    path,
  };
}

/**
 * Scales a document authored at display size into source pixels. Used by the
 * capture overlay, where the user draws on the frozen frame at CSS scale.
 */
export function scaleDocument(
  doc: EditorDocument,
  scaleX: number,
  scaleY: number,
  width: number,
  height: number,
): EditorDocument {
  const average = (scaleX + scaleY) / 2;
  const scaleBox = (box: Rect): Rect => ({
    x: Math.round(box.x * scaleX),
    y: Math.round(box.y * scaleY),
    width: Math.max(1, Math.round(box.width * scaleX)),
    height: Math.max(1, Math.round(box.height * scaleY)),
  });
  return {
    ...doc,
    width: Math.round(width),
    height: Math.round(height),
    nodes: doc.nodes.map((node) => {
      const scaled: EditorNode = { ...node, box: scaleBox(node.box) };
      if (scaled.kind === "line" || scaled.kind === "arrow") {
        scaled.points = scaled.points.map((value, index) =>
          Math.round(value * (index % 2 === 0 ? scaleX : scaleY)),
        ) as [number, number, number, number];
      } else if (scaled.kind === "pen") {
        scaled.points = scaled.points.map(([x, y]) => [x * scaleX, y * scaleY]) as Array<
          [number, number]
        >;
      }
      scaled.style = {
        ...scaled.style,
        strokeWidth: Math.max(1, scaled.style.strokeWidth * average),
        fontSize: Math.max(8, scaled.style.fontSize * average),
      };
      return scaled;
    }),
    effects: doc.effects.map((effect) => {
      if (effect.effect === "background") return effect;
      const scaled: EditorEffect = { ...effect, box: scaleBox(effect.box) };
      if (scaled.effect === "blur") {
        scaled.radius = Math.max(1, scaled.radius * average);
      } else if (scaled.effect === "pixelate") {
        scaled.block = Math.max(2, scaled.block * average);
      }
      return scaled;
    }),
  };
}
