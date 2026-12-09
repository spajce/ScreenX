import { convertFileSrc } from "@tauri-apps/api/core";
import type { Rect } from "../../lib/types";
import type { EditorDocument, EditorEffect, EditorNode } from "./types";

/** Mirrors the Rust effect pass: annotations render at source resolution. */
export function renderAnnotations(
  doc: EditorDocument,
  images: Map<string, HTMLImageElement> = new Map(),
): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, doc.width);
  canvas.height = Math.max(1, doc.height);
  const context = canvas.getContext("2d");
  if (!context) throw new Error("2D canvas is unavailable");

  const ordered = [...doc.nodes].sort((a, b) => a.layer - b.layer);
  for (const node of ordered) drawNode(context, node, images);
  return canvas;
}

export function arrowHead(x1: number, y1: number, x2: number, y2: number, width: number) {
  const angle = Math.atan2(y2 - y1, x2 - x1);
  const size = Math.max(12, width * 4);
  const spread = Math.PI / 7;
  return {
    tip: { x: x2, y: y2 },
    left: { x: x2 - size * Math.cos(angle - spread), y: y2 - size * Math.sin(angle - spread) },
    right: { x: x2 - size * Math.cos(angle + spread), y: y2 - size * Math.sin(angle + spread) },
    base: { x: x2 - size * 0.35 * Math.cos(angle), y: y2 - size * 0.35 * Math.sin(angle) },
  };
}

export function drawNode(
  context: CanvasRenderingContext2D,
  node: EditorNode,
  images: Map<string, HTMLImageElement> = new Map(),
): void {
  const { box, style } = node;
  context.save();
  context.globalAlpha = node.opacity;
  context.translate(box.x, box.y);
  if (node.rotation) context.rotate((node.rotation * Math.PI) / 180);
  context.lineCap = "round";
  context.lineJoin = "round";
  context.strokeStyle = style.stroke ?? "#ff453a";
  context.fillStyle = style.fill ?? style.stroke ?? "#ff453a";
  context.lineWidth = style.strokeWidth;

  switch (node.kind) {
    case "image": {
      const image = images.get(node.path);
      if (image) {
        context.drawImage(image, 0, 0, box.width, box.height);
      } else {
        context.fillStyle = "#2a2a33";
        context.fillRect(0, 0, box.width, box.height);
      }
      break;
    }
    case "rect":
      if (style.fill) context.fillRect(0, 0, box.width, box.height);
      context.strokeRect(0, 0, box.width, box.height);
      break;
    case "ellipse": {
      context.beginPath();
      context.ellipse(box.width / 2, box.height / 2, box.width / 2, box.height / 2, 0, 0, Math.PI * 2);
      if (style.fill) context.fill();
      context.stroke();
      break;
    }
    case "line": {
      const [x1, y1, x2, y2] = node.points;
      context.beginPath();
      context.moveTo(x1, y1);
      context.lineTo(x2, y2);
      context.stroke();
      break;
    }
    case "arrow": {
      const [x1, y1, x2, y2] = node.points;
      const head = arrowHead(x1, y1, x2, y2, style.strokeWidth);
      context.beginPath();
      context.moveTo(x1, y1);
      context.lineTo(head.base.x, head.base.y);
      context.stroke();
      context.beginPath();
      context.moveTo(head.tip.x, head.tip.y);
      context.lineTo(head.left.x, head.left.y);
      context.lineTo(head.right.x, head.right.y);
      context.closePath();
      context.fill();
      break;
    }
    case "pen": {
      const points = node.points;
      if (points.length < 2) break;
      context.beginPath();
      context.moveTo(points[0][0], points[0][1]);
      for (let index = 1; index < points.length - 1; index += 1) {
        const [x, y] = points[index];
        const [nextX, nextY] = points[index + 1];
        context.quadraticCurveTo(x, y, (x + nextX) / 2, (y + nextY) / 2);
      }
      const last = points[points.length - 1];
      context.lineTo(last[0], last[1]);
      context.stroke();
      break;
    }
    case "text": {
      context.font = `600 ${style.fontSize}px "Inter", "Inter Variable", system-ui, sans-serif`;
      context.textBaseline = "top";
      const lines = wrapText(context, node.text, Math.max(40, box.width - 4));
      lines.forEach((line, index) => {
        context.fillText(line, 2, 2 + index * style.fontSize * 1.3);
      });
      break;
    }
    case "step": {
      const radius = Math.min(box.width, box.height) / 2;
      context.beginPath();
      context.arc(radius, radius, radius - style.strokeWidth / 2, 0, Math.PI * 2);
      context.fillStyle = style.fill ?? style.stroke ?? "#ff453a";
      context.fill();
      context.fillStyle = "#ffffff";
      context.font = `700 ${Math.round(radius * 1.05)}px "Inter", "Inter Variable", system-ui, sans-serif`;
      context.textAlign = "center";
      context.textBaseline = "middle";
      context.fillText(String(node.number), radius, radius + 1);
      break;
    }
  }
  context.restore();
}

/** Preload every image node so the overlay canvas can draw them synchronously. */
export async function loadNodeImages(doc: EditorDocument): Promise<Map<string, HTMLImageElement>> {
  const images = new Map<string, HTMLImageElement>();
  const sources = new Set(
    doc.nodes.flatMap((node) => (node.kind === "image" ? [node.path] : [])),
  );
  await Promise.all(
    [...sources].map(
      (path) =>
        new Promise<void>((resolve) => {
          const image = new Image();
          // Asset-protocol images are cross-origin; without CORS mode the
          // canvas is tainted and toDataURL() throws "The operation is insecure".
          image.crossOrigin = "anonymous";
          image.onload = () => {
            images.set(path, image);
            resolve();
          };
          image.onerror = () => resolve();
          image.src = convertFileSrc(path);
        }),
    ),
  );
  return images;
}

function wrapText(context: CanvasRenderingContext2D, text: string, maxWidth: number): string[] {
  const lines: string[] = [];
  for (const paragraph of text.split("\n")) {
    let line = "";
    for (const word of paragraph.split(/\s+/)) {
      const candidate = line ? `${line} ${word}` : word;
      if (context.measureText(candidate).width > maxWidth && line) {
        lines.push(line);
        line = word;
      } else {
        line = candidate;
      }
    }
    lines.push(line);
  }
  return lines;
}

/** Pixelates a source region for the approximate preview (export uses Rust). */
export function pixelateRegion(
  source: CanvasImageSource,
  box: Rect,
  block: number,
): HTMLCanvasElement {
  const region = document.createElement("canvas");
  region.width = Math.max(1, box.width);
  region.height = Math.max(1, box.height);
  const small = document.createElement("canvas");
  small.width = Math.max(1, Math.ceil(box.width / block));
  small.height = Math.max(1, Math.ceil(box.height / block));
  const smallContext = small.getContext("2d");
  const context = region.getContext("2d");
  if (!smallContext || !context) return region;
  smallContext.imageSmoothingEnabled = false;
  smallContext.drawImage(source, box.x, box.y, box.width, box.height, 0, 0, small.width, small.height);
  context.imageSmoothingEnabled = false;
  context.drawImage(small, 0, 0, small.width * block, small.height * block);
  return region;
}

/** Gaussian preview with padding so edges do not smear in from transparency. */
export function blurRegion(
  source: CanvasImageSource,
  width: number,
  height: number,
  box: Rect,
  radius: number,
): HTMLCanvasElement {
  const pad = Math.ceil(radius * 2);
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, box.width) + pad * 2;
  canvas.height = Math.max(1, box.height) + pad * 2;
  const context = canvas.getContext("2d");
  if (!context) return canvas;
  const sx = Math.max(0, box.x - pad);
  const sy = Math.max(0, box.y - pad);
  const sw = Math.min(width - sx, box.width + pad * 2);
  const sh = Math.min(height - sy, box.height + pad * 2);
  context.filter = `blur(${radius / 2}px)`;
  context.drawImage(source, sx, sy, sw, sh, sx - (box.x - pad), sy - (box.y - pad), sw, sh);
  return canvas;
}

/** Composites the base image and every effect into one canvas for the canvas preview. */
export function composeBasePreview(
  source: CanvasImageSource,
  width: number,
  height: number,
  effects: EditorEffect[],
): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, width);
  canvas.height = Math.max(1, height);
  const context = canvas.getContext("2d");
  if (!context) return canvas;
  context.drawImage(source, 0, 0, canvas.width, canvas.height);

  for (const effect of effects) {
    if (effect.effect === "blur") {
      const box = clipBox(effect.box, canvas.width, canvas.height);
      if (!box) continue;
      const temp = document.createElement("canvas");
      temp.width = box.width;
      temp.height = box.height;
      const tempContext = temp.getContext("2d");
      if (!tempContext) continue;
      tempContext.drawImage(canvas, box.x, box.y, box.width, box.height, 0, 0, box.width, box.height);
      context.clearRect(box.x, box.y, box.width, box.height);
      context.save();
      context.filter = `blur(${Math.max(1, effect.radius / 2)}px)`;
      context.drawImage(temp, box.x, box.y, box.width, box.height);
      context.restore();
    } else if (effect.effect === "pixelate") {
      const box = clipBox(effect.box, canvas.width, canvas.height);
      if (!box) continue;
      const block = Math.max(2, Math.round(effect.block));
      pixelateInto(context, canvas, box, block);
    } else if (effect.effect === "magnifier") {
      const box = clipBox(effect.box, canvas.width, canvas.height);
      if (!box) continue;
      const zoom = Math.min(8, Math.max(1.2, effect.zoom));
      const sourceWidth = box.width / zoom;
      const sourceHeight = box.height / zoom;
      context.save();
      context.imageSmoothingEnabled = true;
      context.drawImage(
        canvas,
        box.x + (box.width - sourceWidth) / 2,
        box.y + (box.height - sourceHeight) / 2,
        sourceWidth,
        sourceHeight,
        box.x,
        box.y,
        box.width,
        box.height,
      );
      context.restore();
    } else if (effect.effect === "highlight") {
      context.save();
      context.globalAlpha = 0.45;
      context.fillStyle = effect.color;
      context.fillRect(effect.box.x, effect.box.y, effect.box.width, effect.box.height);
      context.restore();
    } else if (effect.effect === "spotlight") {
      const shade = `rgba(0, 0, 0, ${effect.dim})`;
      context.save();
      context.fillStyle = shade;
      context.fillRect(0, 0, canvas.width, Math.max(0, effect.box.y));
      context.fillRect(0, effect.box.y + effect.box.height, canvas.width, Math.max(0, canvas.height - effect.box.y - effect.box.height));
      context.fillRect(0, effect.box.y, Math.max(0, effect.box.x), effect.box.height);
      context.fillRect(effect.box.x + effect.box.width, effect.box.y, Math.max(0, canvas.width - effect.box.x - effect.box.width), effect.box.height);
      context.restore();
    }
  }
  return canvas;
}

function clipBox(box: Rect, width: number, height: number): Rect | null {
  const x = Math.max(0, Math.round(box.x));
  const y = Math.max(0, Math.round(box.y));
  const right = Math.min(width, Math.round(box.x + box.width));
  const bottom = Math.min(height, Math.round(box.y + box.height));
  if (right - x < 1 || bottom - y < 1) return null;
  return { x, y, width: right - x, height: bottom - y };
}

function pixelateInto(context: CanvasRenderingContext2D, source: HTMLCanvasElement, box: Rect, block: number) {
  const small = document.createElement("canvas");
  small.width = Math.max(1, Math.ceil(box.width / block));
  small.height = Math.max(1, Math.ceil(box.height / block));
  const smallContext = small.getContext("2d");
  if (!smallContext) return;
  smallContext.imageSmoothingEnabled = false;
  smallContext.drawImage(source, box.x, box.y, box.width, box.height, 0, 0, small.width, small.height);
  context.save();
  context.imageSmoothingEnabled = false;
  context.drawImage(small, 0, 0, small.width, small.height, box.x, box.y, box.width, box.height);
  context.restore();
}
