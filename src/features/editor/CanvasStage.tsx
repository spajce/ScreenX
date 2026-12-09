import Konva from "konva";
import { useCallback, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import { Ellipse, Group, Image as KonvaImage, Layer, Line, Rect, Stage, Text, Transformer } from "react-konva";
import type { Rect as RectShape } from "../../lib/types";
import { buildNode, buildPenNode, normalizeRect, updateNode } from "./doc";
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
  selectedId: string | null;
  image: HTMLImageElement | null;
  images?: Map<string, HTMLImageElement>;
  pendingCrop: RectShape | null;
  onPendingCrop: (rect: RectShape | null) => void;
  onSelect: (id: string | null) => void;
  onChange: (doc: EditorDocument) => void;
  onZoom?: (zoom: number) => void;
  ref?: React.Ref<CanvasStageHandle>;
}

interface DrawState {
  start: { x: number; y: number };
  current: { x: number; y: number };
  square: boolean;
}

const MIN_ZOOM = 0.25;
const MAX_ZOOM = 4;

export function CanvasStage({
  doc,
  tool,
  style,
  selectedId,
  image,
  images = new Map(),
  pendingCrop,
  onPendingCrop,
  onSelect,
  onChange,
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
  const previewCanvas = useMemo(
    () => (image ? composeBasePreview(image, doc.width, doc.height, doc.effects) : null),
    [image, doc.width, doc.height, doc.effects],
  );
  const [pen, setPen] = useState<Array<{ x: number; y: number }> | null>(null);
  const [spaceDown, setSpaceDown] = useState(false);
  const panning = useRef<{ x: number; y: number; panX: number; panY: number } | null>(null);
  const fitted = useRef(false);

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
    setPan({ x: Math.round((size.width - doc.width * nextZoom) / 2), y: Math.round((size.height - doc.height * nextZoom) / 2) });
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

  useEffect(() => {
    const transformer = transformerRef.current;
    if (!transformer) return;
    const group = selectedId ? nodeRefs.current.get(selectedId) : null;
    transformer.nodes(group ? [group] : []);
    transformer.getLayer()?.batchDraw();
  }, [selectedId, doc.nodes, tool]);

  const toSource = useCallback(
    (point: { x: number; y: number }) => ({
      x: Math.max(0, Math.min(doc.width, (point.x - pan.x) / zoom)),
      y: Math.max(0, Math.min(doc.height, (point.y - pan.y) / zoom)),
    }),
    [pan, zoom, doc.width, doc.height],
  );

  const pointer = () => {
    const stage = stageRef.current;
    const position = stage?.getPointerPosition();
    return position ? toSource(position) : null;
  };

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
        onChange({ ...doc, nodes: [...doc.nodes, node] });
        onSelect(node.id);
      }
      return;
    }
    setDraw({ start: point, current: point, square: event.evt.shiftKey });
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
    if (tool === "crop" && draw) {
      onPendingCrop(normalizeRect({ x: draw.start.x, y: draw.start.y, width: point.x - draw.start.x, height: point.y - draw.start.y }, doc.width, doc.height));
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
        onChange({ ...doc, nodes: [...doc.nodes, node] });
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
        onChange({ ...doc, effects: [...doc.effects, effect] });
      }
      setDraw(null);
      return;
    }

    const node = buildNode(tool, { start: draw.start, end: draw.current, square: draw.square }, doc, style);
    if (node) {
      onChange({ ...doc, nodes: [...doc.nodes, node] });
      onSelect(node.id);
    }
    setDraw(null);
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

  const previewBox = draw
    ? normalizeRect(
        {
          x: draw.start.x,
          y: draw.start.y,
          width: draw.current.x - draw.start.x + (draw.square ? 0 : 0),
          height: draw.current.y - draw.start.y,
        },
        doc.width,
        doc.height,
      )
    : null;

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

  const crop = doc.effects.find((effect) => effect.effect === "crop");

  return (
    <div ref={containerRef} className="relative flex-1 overflow-hidden bg-[#08080a]">
      <Stage
        ref={stageRef}
        width={size.width}
        height={size.height}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={finishDraw}
        onWheel={handleWheel}
        style={{ cursor: tool === "select" ? "default" : "crosshair" }}
      >
        <Layer>
          <Group ref={contentRef} x={pan.x} y={pan.y} scaleX={zoom} scaleY={zoom}>
            <Rect x={0} y={0} width={doc.width} height={doc.height} fill="#050507" shadowColor="#000000" shadowBlur={24} shadowOpacity={0.6} />
            {previewCanvas ? <KonvaImage image={previewCanvas} listening={false} /> : null}

            {doc.nodes.map((node) => (
              <NodeView
                key={node.id}
                node={node}
                selected={node.id === selectedId}
                interactive={tool === "select"}
                register={registerNode(node.id)}
                onSelect={() => onSelect(node.id)}
                onMove={(x, y) => onChange(updateNode(doc, node.id, { box: { ...node.box, x, y } }))}
                image={node.kind === "image" ? images.get(node.path) : undefined}
                onTransform={(width, height, rotation) =>
                  onChange(updateNode(doc, node.id, { box: { ...node.box, width, height }, rotation }))
                }
              />
            ))}

            {crop ? <CropShade doc={doc} box={crop.box} /> : null}
            {pendingCrop ? <CropShade doc={doc} box={pendingCrop} pending /> : null}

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

            <Transformer
              ref={transformerRef}
              rotateEnabled
              borderStroke="#4c8dff"
              anchorStroke="#4c8dff"
              anchorFill="#0b0b0e"
              anchorSize={8}
              enabledAnchors={["top-left", "top-right", "bottom-left", "bottom-right"]}
              onTransformEnd={() => {
                const group = transformerRef.current?.nodes()[0];
                const id = selectedId;
                const node = doc.nodes.find((item) => item.id === id);
                if (!group || !node) return;
                const width = Math.max(8, Math.round(node.box.width * group.scaleX()));
                const height = Math.max(8, Math.round(node.box.height * group.scaleY()));
                const rotation = Math.round(((group.rotation() % 360) + 360) % 360);
                group.scale({ x: 1, y: 1 });
                onChange(
                  updateNode(doc, node.id, {
                    box: { ...node.box, x: Math.round(group.x()), y: Math.round(group.y()), width, height },
                    rotation,
                  }),
                );
              }}
            />
          </Group>
        </Layer>
      </Stage>
      {previewBox ? null : null}
    </div>
  );
}

function NodeView({
  node,
  selected,
  interactive,
  register,
  onSelect,
  onMove,
  onTransform,
  image,
}: {
  node: EditorNode;
  selected: boolean;
  interactive: boolean;
  register: (group: Konva.Group | null) => void;
  onSelect: () => void;
  onMove: (x: number, y: number) => void;
  onTransform: (width: number, height: number, rotation: number) => void;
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
      onClick={onSelect}
      onTap={onSelect}
      onDragEnd={(event) => onMove(Math.round(event.target.x()), Math.round(event.target.y()))}
      onTransformEnd={(event) => {
        const group = event.target;
        onTransform(
          Math.max(8, Math.round(box.width * group.scaleX())),
          Math.max(8, Math.round(box.height * group.scaleY())),
          Math.round(((group.rotation() % 360) + 360) % 360),
        );
        group.scale({ x: 1, y: 1 });
      }}
    >
      {selected ? (
        <Rect x={-2} y={-2} width={box.width + 4} height={box.height + 4} stroke="#4c8dff" strokeWidth={1} dash={[4, 4]} listening={false} />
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

