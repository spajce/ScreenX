import type { Rect } from "../../lib/types";

/** Mirrors `screenx_annotate::style::Style`; colors are `#RRGGBB[AA]`. */
export interface EditorStyle {
  stroke: string | null;
  fill: string | null;
  strokeWidth: number;
  fontSize: number;
}

interface NodeBase {
  id: string;
  /** Source-pixel box, top-left origin. */
  box: Rect;
  rotation: number;
  opacity: number;
  /** 0 under annotations, 1 marks, 2 overlays. */
  layer: number;
}

export interface RectNode extends NodeBase {
  kind: "rect";
  style: EditorStyle;
}

export interface EllipseNode extends NodeBase {
  kind: "ellipse";
  style: EditorStyle;
}

export interface LineNode extends NodeBase {
  kind: "line";
  /** Local coordinates inside the box: x1, y1, x2, y2. */
  points: [number, number, number, number];
  style: EditorStyle;
}

export interface ArrowNode extends NodeBase {
  kind: "arrow";
  points: [number, number, number, number];
  style: EditorStyle;
}

export interface PenNode extends NodeBase {
  kind: "pen";
  /** Local coordinates relative to the box origin. */
  points: Array<[number, number]>;
  style: EditorStyle;
}

export interface TextNode extends NodeBase {
  kind: "text";
  text: string;
  style: EditorStyle;
}

export interface StepNode extends NodeBase {
  kind: "step";
  number: number;
  style: EditorStyle;
}

export interface ImageNode extends NodeBase {
  kind: "image";
  path: string;
  style: EditorStyle;
}

export type EditorNode =
  | ImageNode
  | RectNode
  | EllipseNode
  | LineNode
  | ArrowNode
  | PenNode
  | TextNode
  | StepNode;

export type BackgroundMode = "none" | "solid" | "gradient" | "blurred";

export type EditorEffect =
  | { effect: "blur"; box: Rect; radius: number }
  | { effect: "pixelate"; box: Rect; block: number }
  | { effect: "highlight"; box: Rect; color: string }
  | { effect: "spotlight"; box: Rect; dim: number }
  | { effect: "magnifier"; box: Rect; zoom: number }
  | { effect: "crop"; box: Rect }
  | { effect: "background"; mode: BackgroundMode; color: string };

export interface EditorDocument {
  version: 1;
  baseRevision: string;
  width: number;
  height: number;
  effects: EditorEffect[];
  nodes: EditorNode[];
}

export type EditorTool =
  | "select"
  | "rect"
  | "ellipse"
  | "line"
  | "arrow"
  | "pen"
  | "highlighter"
  | "text"
  | "step"
  | "blur"
  | "pixelate"
  | "magnifier"
  | "crop";

export const TOOL_KEYS: Record<string, EditorTool> = {
  v: "select",
  r: "rect",
  o: "ellipse",
  l: "line",
  a: "arrow",
  p: "pen",
  h: "highlighter",
  t: "text",
  n: "step",
  b: "blur",
  x: "pixelate",
  m: "magnifier",
  c: "crop",
};

export const STYLE_COLORS = ["#ff453a", "#ffd60a", "#30d158", "#64d2ff", "#0a84ff", "#ffffff"];

export type { EditorLoad, EditorExportArgs, ExportResult, ImportedImage } from "../../lib/types";
