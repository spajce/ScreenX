import Konva from "konva";
import { useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import { Circle, Ellipse, Group, Image as KonvaImage, Layer, Line, Rect, Stage, Text, Transformer } from "react-konva";
import type { Rect as RectShape } from "../../lib/types";
import { buildNode, buildPenNode, normalizeRect, rotateNodes, scaleNodes, selectionBounds } from "./doc";
import { arrowHead, composeBasePreview } from "./render";
import type { EditorDocument, EditorEffect, EditorNode, EditorStyle, EditorTool } from "./types";

export interface CanvasStageHandle {
  fit: () => void;
  zoomBy: (factor: number) => void;
  actualSize: () => void;
}

interface CanvasStageProps {
  doc: EditorDocument;
  tool: EditorTool;
  style: EditorStyle;
  selectedIds: string[];
  image: HTMLImageElement | null;
  images?: Map<string, HTMLImageElement>;
  pendingCrop: RectShape | null;
  onPendingCrop: (rect: RectShape | null) => void;
  onSelect: (id: string | null, additive?: boolean) => void;
  onSelectMany: (ids: string[], additive?: boolean) => void;
  onCommit: (doc: EditorDocument) => void;
  onGestureStart: () => void;
  onZoom?: (zoom: number) => void;
  ref?: React.Ref<CanvasStageHandle>;
}

interface DrawState {
  start: { x: number; y: number };
  current: { x: number; y: number };
  square: boolean;
}

interface MarqueeState {
  start: { x: number; y: number };
  current: { x: number; y: number };
  additive: boolean;
}

interface Guide {
  orientation: "v" | "h";
  position: number;
}

interface DragContext {
  ids: string[];
  boxes: Map<string, RectShape>;
  dx: number;
  dy: number;
}

const MIN_ZOOM = 0.25;
const MAX_ZOOM = 4;
const MIN_NODE = 16;
const SNAP_SCREEN_PX = 6;

export function CanvasStage({
  doc,
  tool,
  style,
  selectedIds,
  image,
  images = new Map(),
  pendingCrop,
  onPendingCrop,
  onSelect,
  onSelectMany,
  onCommit,
  onGestureStart,
  onZoom,
  ref,
}: CanvasStageProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<Konva.Stage>(null);
  const contentRef = useRef<Konva.Group>(null);
  const transformerRef = useRef<Konva.Transformer>(null);
  const nodeRefs = useRef(new Map<string, Konva.Group>());
  const [size, setSize] = useState({ width: 900, height: 600 });
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [draw, setDraw] = useState<DrawState | null>(null);
  const [marquee, setMarquee] = useState<MarqueeState | null>(null);
  const [guides, setGuides] = useState<Guide[]>([]);
  const [pen, setPen] = useState<Array<{ x: number; y: number }> | null>(null);
  const [spaceDown, setSpaceDown] = useState(false);
  const panning = useRef<{ x: number; y: number; panX: number; panY: number } | null>(null);
  const drag = useRef<DragContext | null>(null);
  const fitted = useRef(false);

  const previewCanvas = useMemo(
    () => (image ? composeBasePreview(image, doc.width, doc.height, doc.effects) : null),
    [image, doc.width, doc.height, doc.effects],
  );

  useEffect(() => {
    const element = containerRef.current;
    if (!element) return;
    const observer = new ResizeObserver((entries) => {
      const rect = entries[0]?.contentRect;
      if (rect) setSize({ width: Math.max(200, rect.width), height: Math.max(200, rect.height) });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const fit = useCallback(() => {
    const padding = 48;
    const nextZoom = Math.min(
      MAX_ZOOM,
      Math.max(MIN_ZOOM, Math.min((size.width - padding * 2) / doc.width, (size.height - padding * 2) / doc.height)),
    );
    setZoom(nextZoom);
    setPan({
      x: Math.round((size.width - doc.width * nextZoom) / 2),
      y: Math.round((size.height - doc.height * nextZoom) / 2),
    });
  }, [doc.width, doc.height, size.width, size.height]);

  useEffect(() => {
    if (!fitted.current && size.width > 0) {
      fitted.current = true;
      fit();
    }
  }, [fit, size.width]);

  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => setSpaceDown(event.code === "Space");
    window.addEventListener("keydown", handleKey);
    window.addEventListener("keyup", handleKey);
    return () => {
      window.removeEventListener("keydown", handleKey);
      window.removeEventListener("keyup", handleKey);
    };
  }, []);

  useImperativeHandle(
    ref,
    () => ({
      fit,
      zoomBy: (factor: number) => {
        const next = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom * factor));
        const center = { x: size.width / 2, y: size.height / 2 };
        setPan({
          x: center.x - ((center.x - pan.x) / zoom) * next,
          y: center.y - ((center.y - pan.y) / zoom) * next,
        });
        setZoom(next);
      },
      actualSize: () => {
        setZoom(1);
        setPan({ x: Math.round((size.width - doc.width) / 2), y: Math.round((size.height - doc.height) / 2) });
      },
    }),
    [fit, zoom, pan, size, doc.width, doc.height],
  );

  useEffect(() => onZoom?.(zoom), [zoom, onZoom]);

  // Keep the transformer bound to every selected node.
  useEffect(() => {
    const transformer = transformerRef.current;
    if (!transformer) return;
    const groups = selectedIds
      .map((id) => nodeRefs.current.get(id))
      .filter((group): group is Konva.Group => Boolean(group));
    transformer.nodes(selectedIds.length === 1 ? groups : []);
    transformer.getLayer()?.batchDraw();
  }, [selectedIds, doc.nodes, tool]);

  const toSource = useCallback(
    (point: { x: number; y: number }) => ({
      x: Math.max(0, Math.min(doc.width, (point.x - pan.x) / zoom)),
      y: Math.max(0, Math.min(doc.height, (point.y - pan.y) / zoom)),
    }),
    [pan, zoom, doc.width, doc.height],
  );

  const multiBounds = useMemo(() => {
    if (selectedIds.length < 2) return null;
    return selectionBounds(doc.nodes.filter((node) => selectedIds.includes(node.id)));
  }, [doc.nodes, selectedIds]);

  interface RotationSession {
    base: EditorDocument;
    ids: string[];
    center: { x: number; y: number };
    boxes: Map<string, RectShape>;
    rotations: Map<string, number>;
    startAngle: number;
    delta: number;
    started: boolean;
  }
  const rotationRef = useRef<RotationSession | null>(null);
  const rotateLabelRef = useRef<HTMLDivElement>(null);

  const setRotateLabel = (text: string, visible: boolean) => {
    const label = rotateLabelRef.current;
    if (!label) return;
    label.textContent = text;
    label.style.opacity = visible ? "1" : "0";
  };

  const beginRotation = () => {
    if (!multiBounds) return;
    const point = pointer();
    if (!point) return;
    const center = { x: multiBounds.x + multiBounds.width / 2, y: multiBounds.y + multiBounds.height / 2 };
    const boxes = new Map<string, RectShape>();
    const rotations = new Map<string, number>();
    for (const node of doc.nodes) {
      if (!selectedIds.includes(node.id)) continue;
      boxes.set(node.id, { ...node.box });
      rotations.set(node.id, node.rotation);
    }
    rotationRef.current = {
      base: doc,
      ids: [...selectedIds],
      center,
      boxes,
      rotations,
      startAngle: Math.atan2(point.y - center.y, point.x - center.x),
      delta: 0,
      started: false,
    };
  };

  const moveRotation = (snap: boolean) => {
    const session = rotationRef.current;
    if (!session) return;
    const point = pointer();
    if (!point) return;
    const angle = Math.atan2(point.y - session.center.y, point.x - session.center.x);
    let delta = ((angle - session.startAngle) * 180) / Math.PI;
    if (snap) delta = Math.round(delta / 15) * 15;
    session.delta = delta;
    if (!session.started) {
      session.started = true;
      onGestureStart();
    }
    const radians = (delta * Math.PI) / 180;
    const cos = Math.cos(radians);
    const sin = Math.sin(radians);
    for (const id of session.ids) {
      const box = session.boxes.get(id);
      const group = nodeRefs.current.get(id);
      if (!box || !group) continue;
      const dx = box.x - session.center.x;
      const dy = box.y - session.center.y;
      group.position({
        x: session.center.x + dx * cos - dy * sin,
        y: session.center.y + dx * sin + dy * cos,
      });
      group.rotation((session.rotations.get(id) ?? 0) + delta);
    }
    setRotateLabel(`${Math.round(((delta % 360) + 360) % 360)}°`, true);
  };

  const endRotation = () => {
    const session = rotationRef.current;
    rotationRef.current = null;
    setRotateLabel("", false);
    if (!session || !session.started) return;
    onCommit(rotateNodes(session.base, session.ids, session.delta));
  };

  type Corner = "nw" | "ne" | "sw" | "se";
  interface ScaleSession {
    base: EditorDocument;
    ids: string[];
    anchor: { x: number; y: number };
    start: { x: number; y: number };
    boxes: Map<string, RectShape>;
    sx: number;
    sy: number;
    started: boolean;
  }
  const scaleRef = useRef<ScaleSession | null>(null);

  const beginScale = (corner: Corner) => {
    if (!multiBounds) return;
    const point = pointer();
    if (!point) return;
    const { x, y, width, height } = multiBounds;
    const anchor =
      corner === "nw"
        ? { x: x + width, y: y + height }
        : corner === "ne"
          ? { x, y: y + height }
          : corner === "sw"
            ? { x: x + width, y }
            : { x, y };
    const boxes = new Map<string, RectShape>();
    for (const node of doc.nodes) {
      if (selectedIds.includes(node.id)) boxes.set(node.id, { ...node.box });
    }
    scaleRef.current = { base: doc, ids: [...selectedIds], anchor, start: point, boxes, sx: 1, sy: 1, started: false };
  };

  const moveScale = (shift: boolean) => {
    const session = scaleRef.current;
    if (!session) return;
    const point = pointer();
    if (!point) return;
    const baseX = session.start.x - session.anchor.x;
    const baseY = session.start.y - session.anchor.y;
    let sx = Math.abs(baseX) < 1e-6 ? 1 : (point.x - session.anchor.x) / baseX;
    let sy = Math.abs(baseY) < 1e-6 ? 1 : (point.y - session.anchor.y) / baseY;
    if (shift) {
      const uniform = Math.max(Math.abs(sx), Math.abs(sy));
      sx = Math.sign(sx || 1) * uniform;
      sy = Math.sign(sy || 1) * uniform;
    }
    sx = Math.max(0.05, sx);
    sy = Math.max(0.05, sy);
    session.sx = sx;
    session.sy = sy;
    if (!session.started) {
      session.started = true;
      onGestureStart();
    }
    for (const id of session.ids) {
      const box = session.boxes.get(id);
      const group = nodeRefs.current.get(id);
      if (!box || !group) continue;
      group.position({
        x: session.anchor.x + (box.x - session.anchor.x) * sx,
        y: session.anchor.y + (box.y - session.anchor.y) * sy,
      });
      group.scale({ x: sx, y: sy });
    }
  };

  const endScale = () => {
    const session = scaleRef.current;
    scaleRef.current = null;
    if (!session || !session.started) return;
    for (const id of session.ids) {
      nodeRefs.current.get(id)?.scale({ x: 1, y: 1 });
    }
    onCommit(scaleNodes(session.base, session.ids, session.sx, session.sy, session.anchor));
  };

  const pointer = () => {
    const stage = stageRef.current;
    const position = stage?.getPointerPosition();
    return position ? toSource(position) : null;
  };

  const snapDrag = useCallback(
    (context: DragContext, dx: number, dy: number): { dx: number; dy: number; guides: Guide[] } => {
      const threshold = Math.max(3, SNAP_SCREEN_PX / zoom);
      const selected = new Set(context.ids);
      const boxes = Array.from(context.boxes.values());
      const union = selectionBounds(
        boxes.map((box) => ({ id: "", kind: "rect", box, rotation: 0, opacity: 1, style, layer: 0 }) as EditorNode),
      );
      if (!union) return { dx, dy, guides: [] };

      const xLines = [0, doc.width / 2, doc.width];
      const yLines = [0, doc.height / 2, doc.height];
      for (const node of doc.nodes) {
        if (selected.has(node.id)) continue;
        xLines.push(node.box.x, node.box.x + node.box.width / 2, node.box.x + node.box.width);
        yLines.push(node.box.y, node.box.y + node.box.height / 2, node.box.y + node.box.height);
      }

      const movingX = [union.x, union.x + union.width / 2, union.x + union.width];
      const movingY = [union.y, union.y + union.height / 2, union.y + union.height];

      let bestX: { delta: number; guide: number } | null = null;
      for (const line of movingX) {
        for (const target of xLines) {
          const delta = target - (line + dx);
          if (Math.abs(delta) <= threshold && (!bestX || Math.abs(delta) < Math.abs(bestX.delta))) {
            bestX = { delta, guide: target };
          }
        }
      }
      let bestY: { delta: number; guide: number } | null = null;
      for (const line of movingY) {
        for (const target of yLines) {
          const delta = target - (line + dy);
          if (Math.abs(delta) <= threshold && (!bestY || Math.abs(delta) < Math.abs(bestY.delta))) {
            bestY = { delta, guide: target };
          }
        }
      }

      const nextGuides: Guide[] = [];
      if (bestX) nextGuides.push({ orientation: "v", position: bestX.guide });
      if (bestY) nextGuides.push({ orientation: "h", position: bestY.guide });
      return {
        dx: dx + (bestX?.delta ?? 0),
        dy: dy + (bestY?.delta ?? 0),
        guides: nextGuides,
      };
    },
    [doc.nodes, doc.width, doc.height, style, zoom],
  );

  const handlePointerDown = (event: Konva.KonvaEventObject<PointerEvent>) => {
    if (event.evt.button === 1 || spaceDown) {
      const stage = stageRef.current;
      const position = stage?.getPointerPosition();
      if (position && stage) {
        panning.current = { x: position.x, y: position.y, panX: pan.x, panY: pan.y };
      }
      return;
    }
    if (event.evt.button !== 0 || tool === "select") return;
    const point = pointer();
    if (!point) return;

    if (tool === "pen" || tool === "highlighter") {
      setPen([point]);
      return;
    }
    if (tool === "text" || tool === "step") {
      const node = buildNode(tool, { start: point, end: point, square: false }, doc, style);
      if (node) {
        onCommit({ ...doc, nodes: [...doc.nodes, node] });
        onSelect(node.id);
      }
      return;
    }
    setDraw({ start: point, current: point, square: event.evt.shiftKey });
  };

  const handleStagePointerDown = (event: Konva.KonvaEventObject<PointerEvent>) => {
    handlePointerDown(event);
  };

  const handlePointerMove = () => {
    const stage = stageRef.current;
    if (panning.current && stage) {
      const position = stage.getPointerPosition();
      if (position) {
        setPan({
          x: panning.current.panX + position.x - panning.current.x,
          y: panning.current.panY + position.y - panning.current.y,
        });
      }
      return;
    }
    const point = pointer();
    if (!point) return;
    if (pen) setPen([...pen, point]);
    if (draw) setDraw({ ...draw, current: point, square: draw.square || false });
    if (marquee) setMarquee({ ...marquee, current: point });
    if (tool === "crop" && draw) {
      onPendingCrop(
        normalizeRect(
          { x: draw.start.x, y: draw.start.y, width: point.x - draw.start.x, height: point.y - draw.start.y },
          doc.width,
          doc.height,
        ),
      );
    }
  };

  const finishDraw = () => {
    if (panning.current) {
      panning.current = null;
      return;
    }
    if (pen && pen.length > 1) {
      const node = buildPenNode(tool === "highlighter" ? "highlighter" : "pen", pen, doc, style);
      if (node) {
        onCommit({ ...doc, nodes: [...doc.nodes, node] });
        onSelect(node.id);
      }
    }
    setPen(null);
    if (!draw) return;

    if (tool === "crop") {
      const rect = normalizeRect(
        { x: draw.start.x, y: draw.start.y, width: draw.current.x - draw.start.x, height: draw.current.y - draw.start.y },
        doc.width,
        doc.height,
      );
      if (rect.width >= 8 && rect.height >= 8) onPendingCrop(rect);
      setDraw(null);
      return;
    }

    if (tool === "blur" || tool === "pixelate" || tool === "magnifier") {
      const box = normalizeRect(
        { x: draw.start.x, y: draw.start.y, width: draw.current.x - draw.start.x, height: draw.current.y - draw.start.y },
        doc.width,
        doc.height,
      );
      if (box.width >= 4 && box.height >= 4) {
        const effect: EditorEffect =
          tool === "blur"
            ? { effect: "blur", box, radius: 16 }
            : tool === "pixelate"
              ? { effect: "pixelate", box, block: 12 }
              : { effect: "magnifier", box, zoom: 2 };
        onCommit({ ...doc, effects: [...doc.effects, effect] });
      }
      setDraw(null);
      return;
    }

    const node = buildNode(tool, { start: draw.start, end: draw.current, square: draw.square }, doc, style);
    if (node) {
      onCommit({ ...doc, nodes: [...doc.nodes, node] });
      onSelect(node.id);
    }
    setDraw(null);
  };

  const finishMarquee = () => {
    if (!marquee) return;
    const box = normalizeRect(
      {
        x: marquee.start.x,
        y: marquee.start.y,
        width: marquee.current.x - marquee.start.x,
        height: marquee.current.y - marquee.start.y,
      },
      doc.width,
      doc.height,
    );
    setMarquee(null);
    if (box.width < 3 && box.height < 3) {
      if (!marquee.additive) onSelect(null);
      return;
    }
    const hits = doc.nodes
      .filter(
        (node) =>
          node.box.x < box.x + box.width &&
          node.box.x + node.box.width > box.x &&
          node.box.y < box.y + box.height &&
          node.box.y + node.box.height > box.y,
      )
      .map((node) => node.id);
    onSelectMany(hits, marquee.additive);
  };

  const handleWheel = (event: Konva.KonvaEventObject<WheelEvent>) => {
    event.evt.preventDefault();
    const stage = stageRef.current;
    if (!stage) return;
    if (event.evt.ctrlKey || event.evt.metaKey) {
      const position = stage.getPointerPosition() ?? { x: size.width / 2, y: size.height / 2 };
      const factor = event.evt.deltaY < 0 ? 1.1 : 1 / 1.1;
      const next = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom * factor));
      setPan({
        x: position.x - ((position.x - pan.x) / zoom) * next,
        y: position.y - ((position.y - pan.y) / zoom) * next,
      });
      setZoom(next);
    } else {
      setPan({ x: pan.x - event.evt.deltaX, y: pan.y - event.evt.deltaY });
    }
  };

  const dragRect = draw
    ? normalizeRect(
        {
          x: draw.start.x,
          y: draw.start.y,
          width: draw.square
            ? Math.max(Math.abs(draw.current.x - draw.start.x), Math.abs(draw.current.y - draw.start.y)) *
              Math.sign(draw.current.x - draw.start.x || 1)
            : draw.current.x - draw.start.x,
          height: draw.square
            ? Math.max(Math.abs(draw.current.x - draw.start.x), Math.abs(draw.current.y - draw.start.y)) *
              Math.sign(draw.current.y - draw.start.y || 1)
            : draw.current.y - draw.start.y,
        },
        doc.width,
        doc.height,
      )
    : null;

  const registerNode = (id: string) => (group: Konva.Group | null) => {
    if (group) nodeRefs.current.set(id, group);
    else nodeRefs.current.delete(id);
  };

  const selectedSet = new Set(selectedIds);
  const single = selectedIds.length === 1 ? doc.nodes.find((node) => node.id === selectedIds[0]) ?? null : null;
  const crop = doc.effects.find((effect) => effect.effect === "crop");

  const beginNodeDrag = (id: string) => {
    const ids = selectedSet.has(id) ? selectedIds : [id];
    if (!selectedSet.has(id)) onSelect(id);
    onGestureStart();
    const boxes = new Map<string, RectShape>();
    for (const node of doc.nodes) {
      if (ids.includes(node.id)) boxes.set(node.id, { ...node.box });
    }
    drag.current = { ids, boxes, dx: 0, dy: 0 };
    setGuides([]);
  };

  const moveNodeDrag = (id: string, x: number, y: number) => {
    const context = drag.current;
    const base = context?.boxes.get(id);
    const group = nodeRefs.current.get(id);
    if (!context || !base || !group) return;
    const snapped = snapDrag(context, x - base.x, y - base.y);
    context.dx = snapped.dx;
    context.dy = snapped.dy;
    setGuides(snapped.guides);
    if (snapped.dx !== x - base.x || snapped.dy !== y - base.y) {
      group.position({ x: base.x + snapped.dx, y: base.y + snapped.dy });
    }
    for (const other of context.ids) {
      if (other === id) continue;
      const box = context.boxes.get(other);
      const otherGroup = nodeRefs.current.get(other);
      if (box && otherGroup) otherGroup.position({ x: box.x + snapped.dx, y: box.y + snapped.dy });
    }
  };

  const endNodeDrag = () => {
    const context = drag.current;
    drag.current = null;
    setGuides([]);
    if (!context) return;
    let next = doc;
    if (context.dx !== 0 || context.dy !== 0) {
      const ids = new Set(context.ids);
      next = {
        ...doc,
        nodes: doc.nodes.map((node) => {
          const box = context.boxes.get(node.id);
          if (!ids.has(node.id) || !box) return node;
          return { ...node, box: { ...box, x: Math.round(box.x + context.dx), y: Math.round(box.y + context.dy) } };
        }),
      };
    }
    onCommit(next);
  };

  return (
    <div ref={containerRef} className="relative flex-1 overflow-hidden bg-[#08080a]">
      <Stage
        ref={stageRef}
        width={size.width}
        height={size.height}
        onPointerDown={(event) => {
          if (tool === "select" && event.target === stageRef.current && event.evt.button === 0 && !spaceDown) {
            const point = pointer();
            if (point) setMarquee({ start: point, current: point, additive: event.evt.shiftKey });
            return;
          }
          handleStagePointerDown(event);
        }}
        onPointerMove={handlePointerMove}
        onPointerUp={() => {
          if (marquee) {
            finishMarquee();
            return;
          }
          finishDraw();
        }}
        onWheel={handleWheel}
        style={{ cursor: tool === "select" ? "default" : "crosshair" }}
      >
        <Layer>
          <Group ref={contentRef} x={pan.x} y={pan.y} scaleX={zoom} scaleY={zoom}>
            <Rect x={0} y={0} width={doc.width} height={doc.height} fill="#050507" shadowColor="#000000" shadowBlur={24} shadowOpacity={0.6} listening={false} />
            {previewCanvas ? <KonvaImage image={previewCanvas} listening={false} /> : null}

            {doc.nodes.map((node) => (
              <NodeView
                key={node.id}
                node={node}
                selected={selectedSet.has(node.id) && selectedIds.length === 1}
                interactive={tool === "select"}
                register={registerNode(node.id)}
                onSelect={(additive) => onSelect(node.id, additive)}
                onDragStart={() => beginNodeDrag(node.id)}
                onDragMove={(x, y) => moveNodeDrag(node.id, x, y)}
                onDragEnd={endNodeDrag}
                image={node.kind === "image" ? images.get(node.path) : undefined}
              />
            ))}

            {crop ? <CropShade doc={doc} box={crop.box} /> : null}
            {pendingCrop ? <CropShade doc={doc} box={pendingCrop} pending /> : null}

            {marquee ? (
              <Rect
                x={Math.min(marquee.start.x, marquee.current.x)}
                y={Math.min(marquee.start.y, marquee.current.y)}
                width={Math.abs(marquee.current.x - marquee.start.x)}
                height={Math.abs(marquee.current.y - marquee.start.y)}
                fill="rgba(76,141,255,0.10)"
                stroke="#4c8dff"
                strokeWidth={1 / zoom}
                dash={[4 / zoom, 4 / zoom]}
                listening={false}
              />
            ) : null}

            {guides.map((guide, index) => (
              <Line
                key={`${guide.orientation}-${guide.position}-${index}`}
                points={
                  guide.orientation === "v"
                    ? [guide.position, 0, guide.position, doc.height]
                    : [0, guide.position, doc.width, guide.position]
                }
                stroke="#4c8dff"
                strokeWidth={1 / zoom}
                dash={[6 / zoom, 4 / zoom]}
                opacity={0.9}
                listening={false}
              />
            ))}

            {pen && pen.length > 1 ? (
              <Line
                points={pen.flatMap((point) => [point.x, point.y])}
                stroke={tool === "highlighter" ? "#ffd60a" : style.stroke ?? "#ff453a"}
                strokeWidth={tool === "highlighter" ? 18 : style.strokeWidth}
                opacity={tool === "highlighter" ? 0.35 : 1}
                tension={0.4}
                lineCap="round"
                listening={false}
              />
            ) : null}

            {draw && dragRect ? <DrawPreview tool={tool} box={dragRect} style={style} /> : null}

            {multiBounds && tool === "select" ? (
              <>
                <Rect
                  x={multiBounds.x}
                  y={multiBounds.y}
                  width={multiBounds.width}
                  height={multiBounds.height}
                  stroke="#4c8dff"
                  strokeWidth={1 / zoom}
                  dash={[6 / zoom, 4 / zoom]}
                  listening={false}
                />
                <Line
                  points={[
                    multiBounds.x + multiBounds.width / 2,
                    multiBounds.y,
                    multiBounds.x + multiBounds.width / 2,
                    multiBounds.y - 24 / zoom,
                  ]}
                  stroke="#4c8dff"
                  strokeWidth={1 / zoom}
                  listening={false}
                />
                <Circle
                  x={multiBounds.x + multiBounds.width / 2}
                  y={multiBounds.y - 26 / zoom}
                  radius={6 / zoom}
                  fill="#0b0b0e"
                  stroke="#4c8dff"
                  strokeWidth={1.5 / zoom}
                  hitStrokeWidth={14 / zoom}
                  draggable
                  onDragStart={beginRotation}
                  onDragMove={(event) => moveRotation(event.evt.shiftKey)}
                  onDragEnd={endRotation}
                  onMouseEnter={(event) => {
                    const stage = event.target.getStage();
                    if (stage) stage.container().style.cursor = "grab";
                  }}
                  onMouseLeave={(event) => {
                    const stage = event.target.getStage();
                    if (stage) stage.container().style.cursor = "default";
                  }}
                />
                {([
                  ["nw", multiBounds.x, multiBounds.y],
                  ["ne", multiBounds.x + multiBounds.width, multiBounds.y],
                  ["sw", multiBounds.x, multiBounds.y + multiBounds.height],
                  ["se", multiBounds.x + multiBounds.width, multiBounds.y + multiBounds.height],
                ] as const).map(([corner, hx, hy]) => (
                  <Rect
                    key={corner}
                    x={hx - 4.5 / zoom}
                    y={hy - 4.5 / zoom}
                    width={9 / zoom}
                    height={9 / zoom}
                    fill="#0b0b0e"
                    stroke="#4c8dff"
                    strokeWidth={1.5 / zoom}
                    hitStrokeWidth={10 / zoom}
                    draggable
                    onDragStart={() => beginScale(corner)}
                    onDragMove={(event) => moveScale(event.evt.shiftKey)}
                    onDragEnd={endScale}
                    onMouseEnter={(event) => {
                      const stage = event.target.getStage();
                      if (stage) stage.container().style.cursor = corner === "nw" || corner === "se" ? "nwse-resize" : "nesw-resize";
                    }}
                    onMouseLeave={(event) => {
                      const stage = event.target.getStage();
                      if (stage) stage.container().style.cursor = "default";
                    }}
                  />
                ))}
              </>
            ) : null}

            <Transformer
              ref={transformerRef}
              rotateEnabled={selectedIds.length === 1}
              keepRatio={single?.kind === "image"}
              borderStroke="#4c8dff"
              anchorStroke="#4c8dff"
              anchorFill="#0b0b0e"
              anchorSize={8}
              enabledAnchors={["top-left", "top-right", "bottom-left", "bottom-right"]}
              boundBoxFunc={(_oldBox, newBox) => ({
                ...newBox,
                width: Math.max(MIN_NODE, newBox.width),
                height: Math.max(MIN_NODE, newBox.height),
              })}
              onTransformStart={() => onGestureStart()}
              onTransformEnd={() => {
                const transformer = transformerRef.current;
                const groups = transformer?.nodes() ?? [];
                if (groups.length === 0) return;
                let next = doc;
                for (const group of groups) {
                  const id = selectedIds.find((candidate) => nodeRefs.current.get(candidate) === group);
                  const node = id ? doc.nodes.find((item) => item.id === id) : null;
                  if (!id || !node) continue;
                  const width = Math.max(MIN_NODE, Math.round(node.box.width * group.scaleX()));
                  const height = Math.max(MIN_NODE, Math.round(node.box.height * group.scaleY()));
                  const rotation = Math.round(((group.rotation() % 360) + 360) % 360);
                  group.scale({ x: 1, y: 1 });
                  next = {
                    ...next,
                    nodes: next.nodes.map((item) =>
                      item.id === id
                        ? {
                            ...item,
                            box: { ...item.box, x: Math.round(group.x()), y: Math.round(group.y()), width, height },
                            rotation,
                          }
                        : item,
                    ),
                  };
                }
                onCommit(next);
              }}
            />
          </Group>
        </Layer>
      </Stage>
      <div
        ref={rotateLabelRef}
        aria-hidden
        className="pointer-events-none absolute left-1/2 top-3 -translate-x-1/2 rounded-md border border-line bg-surface/95 px-2 py-1 font-mono text-[11px] text-fg opacity-0 transition-opacity"
      >
        0°
      </div>
    </div>
  );
}

function NodeView({
  node,
  selected,
  interactive,
  register,
  onSelect,
  onDragStart,
  onDragMove,
  onDragEnd,
  image,
}: {
  node: EditorNode;
  selected: boolean;
  interactive: boolean;
  register: (group: Konva.Group | null) => void;
  onSelect: (additive: boolean) => void;
  onDragStart: () => void;
  onDragMove: (x: number, y: number) => void;
  onDragEnd: () => void;
  image?: HTMLImageElement;
}) {
  const { box, style } = node;
  return (
    <Group
      ref={register}
      x={box.x}
      y={box.y}
      rotation={node.rotation}
      opacity={node.opacity}
      draggable={interactive}
      onClick={(event) => onSelect(event.evt.shiftKey)}
      onTap={(event) => onSelect(event.evt.shiftKey)}
      onDragStart={onDragStart}
      onDragMove={(event) => onDragMove(event.target.x(), event.target.y())}
      onDragEnd={onDragEnd}
    >
      {selected ? (
        <Rect
          x={-2}
          y={-2}
          width={box.width + 4}
          height={box.height + 4}
          stroke="#4c8dff"
          strokeWidth={1}
          dash={[4, 4]}
          listening={false}
        />
      ) : null}
      {node.kind === "image" ? (
        image ? (
          <KonvaImage image={image} width={box.width} height={box.height} />
        ) : (
          <Rect width={box.width} height={box.height} fill="#2a2a33" cornerRadius={4} />
        )
      ) : null}
      {node.kind === "rect" ? (
        <Rect width={box.width} height={box.height} stroke={style.stroke ?? "#ff453a"} fill={style.fill ?? undefined} strokeWidth={style.strokeWidth} />
      ) : null}
      {node.kind === "ellipse" ? (
        <Ellipse x={box.width / 2} y={box.height / 2} radiusX={box.width / 2} radiusY={box.height / 2} stroke={style.stroke ?? "#ff453a"} fill={style.fill ?? undefined} strokeWidth={style.strokeWidth} />
      ) : null}
      {node.kind === "line" ? (
        <Line points={node.points} stroke={style.stroke ?? "#ff453a"} strokeWidth={style.strokeWidth} lineCap="round" />
      ) : null}
      {node.kind === "arrow" ? <ArrowShape node={node} /> : null}
      {node.kind === "pen" ? (
        <Line
          points={node.points.flatMap((point) => [point[0], point[1]])}
          stroke={style.stroke ?? "#ff453a"}
          strokeWidth={style.strokeWidth}
          tension={0.4}
          lineCap="round"
          lineJoin="round"
        />
      ) : null}
      {node.kind === "text" ? (
        <Text
          text={node.text}
          width={Math.max(60, box.width)}
          fontSize={style.fontSize}
          fontFamily="Inter, system-ui, sans-serif"
          fontStyle="600"
          fill={style.stroke ?? "#ff453a"}
          lineHeight={1.3}
        />
      ) : null}
      {node.kind === "step" ? (
        <Group>
          <Ellipse x={box.width / 2} y={box.height / 2} radiusX={box.width / 2} radiusY={box.height / 2} fill={style.stroke ?? "#ff453a"} />
          <Text
            text={String(node.number)}
            width={box.width}
            height={box.height}
            align="center"
            verticalAlign="middle"
            fontSize={Math.round(box.height * 0.52)}
            fontStyle="700"
            fontFamily="Inter, system-ui, sans-serif"
            fill="#ffffff"
            listening={false}
          />
        </Group>
      ) : null}
    </Group>
  );
}

function ArrowShape({ node }: { node: Extract<EditorNode, { kind: "arrow" }> }) {
  const [x1, y1, x2, y2] = node.points;
  const head = arrowHead(x1, y1, x2, y2, node.style.strokeWidth);
  return (
    <Group>
      <Line points={[x1, y1, head.base.x, head.base.y]} stroke={node.style.stroke ?? "#ff453a"} strokeWidth={node.style.strokeWidth} lineCap="round" />
      <Line
        points={[head.tip.x, head.tip.y, head.left.x, head.left.y, head.right.x, head.right.y]}
        closed
        fill={node.style.stroke ?? "#ff453a"}
        listening={false}
      />
    </Group>
  );
}

function DrawPreview({ tool, box, style }: { tool: EditorTool; box: RectShape; style: EditorStyle }) {
  const dashed = ["blur", "pixelate", "crop"].includes(tool);
  return (
    <>
      <Rect
        x={box.x}
        y={box.y}
        width={box.width}
        height={box.height}
        stroke={dashed ? "#4c8dff" : style.stroke ?? "#ff453a"}
        strokeWidth={dashed ? 1.5 : style.strokeWidth}
        dash={dashed ? [6, 4] : undefined}
        fill={dashed ? "rgba(76,141,255,0.12)" : "transparent"}
        listening={false}
      />
    </>
  );
}

function CropShade({ doc, box, pending = false }: { doc: EditorDocument; box: RectShape; pending?: boolean }) {
  const shade = "rgba(0,0,0,0.55)";
  return (
    <Group listening={false}>
      <Rect x={0} y={0} width={doc.width} height={Math.max(0, box.y)} fill={shade} />
      <Rect x={0} y={box.y + box.height} width={doc.width} height={Math.max(0, doc.height - box.y - box.height)} fill={shade} />
      <Rect x={0} y={box.y} width={Math.max(0, box.x)} height={box.height} fill={shade} />
      <Rect x={box.x + box.width} y={box.y} width={Math.max(0, doc.width - box.x - box.width)} height={box.height} fill={shade} />
      <Rect x={box.x} y={box.y} width={box.width} height={box.height} stroke="#4c8dff" strokeWidth={1.5} dash={[6, 4]} />
      {pending ? null : null}
    </Group>
  );
}
