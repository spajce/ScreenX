import { describe, expect, it } from "vitest";
import {
  addEffect,
  alignNodes,
  buildImageNode,
  buildNode,
  buildPenNode,
  cropBox,
  defaultStyle,
  emptyDocument,
  nextStep,
  lowerNode,
  moveNodes,
  selectionBounds,
  normalizeRect,
  outputSize,
  raiseNode,
  rotateNodes,
  scaleDocument,
  scaleNodes,
  setCrop,
} from "./doc";

const doc = emptyDocument("cap_demo", 800, 600);
const style = defaultStyle();

describe("editor document helpers", () => {
  it("normalizes a reversed, out-of-bounds drag", () => {
    expect(normalizeRect({ x: 900, y: 700, width: -700, height: -400 }, 800, 600)).toEqual({
      x: 200,
      y: 300,
      width: 600,
      height: 300,
    });
  });

  it("builds a rect node clipped to the document", () => {
    const node = buildNode("rect", { start: { x: 700, y: 500 }, end: { x: 900, y: 700 }, square: false }, doc, style);
    expect(node?.kind).toBe("rect");
    expect(node?.box).toEqual({ x: 700, y: 500, width: 100, height: 100 });
  });

  it("constrains squares in a rect drag", () => {
    const node = buildNode("rect", { start: { x: 10, y: 10 }, end: { x: 110, y: 60 }, square: true }, doc, style);
    expect(node?.box.width).toBe(100);
    expect(node?.box.height).toBe(100);
  });

  it("drops accidental click-sized shapes", () => {
    expect(buildNode("rect", { start: { x: 10, y: 10 }, end: { x: 11, y: 11 }, square: false }, doc, style)).toBeNull();
  });

  it("creates numbered steps and increments", () => {
    const first = buildNode("step", { start: { x: 100, y: 100 }, end: { x: 100, y: 100 }, square: false }, doc, style);
    expect(first?.kind === "step" && first.number).toBe(1);
    if (!first) throw new Error("expected a step node");
    const next = buildNode("step", { start: { x: 200, y: 200 }, end: { x: 200, y: 200 }, square: false }, addNodeForTest(first), style);
    expect(next?.kind === "step" && next.number).toBe(2);
  });

  it("stores pen points relative to the bounding box", () => {
    const node = buildPenNode("pen", [{ x: 100, y: 100 }, { x: 150, y: 130 }, { x: 180, y: 180 }], doc, style);
    expect(node?.kind).toBe("pen");
    expect(node?.box).toEqual({ x: 100, y: 100, width: 80, height: 80 });
    expect(node?.kind === "pen" && node.points[0]).toEqual([0, 0]);
  });

  it("makes highlighter strokes translucent and yellow", () => {
    const node = buildPenNode("highlighter", [{ x: 0, y: 0 }, { x: 100, y: 100 }], doc, style);
    expect(node?.opacity).toBe(0.35);
    expect(node?.style.stroke).toBe("#ffd60a");
  });

  it("computes crop output size and replaces previous crops", () => {
    const cropped = setCrop(addEffect(doc, { effect: "blur", box: { x: 0, y: 0, width: 10, height: 10 }, radius: 8 }), { x: 10, y: 20, width: 400, height: 200 });
    expect(cropBox(cropped)).toEqual({ x: 10, y: 20, width: 400, height: 200 });
    expect(outputSize(cropped)).toEqual({ width: 400, height: 200 });
    expect(cropped.effects.filter((effect) => effect.effect === "crop")).toHaveLength(1);
  });

  it("counts the next step number", () => {
    expect(nextStep(doc)).toBe(1);
  });

  it("centers a pasted image within 60% of the document width", () => {
    const image = buildImageNode(doc, "/cache/import.png", 2400, 600);
    expect(image.kind).toBe("image");
    expect(image.box.width).toBe(Math.round(doc.width * 0.6));
    expect(image.box.x).toBe(Math.round((doc.width - image.box.width) / 2));
  });

  it("raises and lowers nodes without reordering the rest", () => {
    const first = buildNode("rect", { start: { x: 0, y: 0 }, end: { x: 10, y: 10 }, square: false }, doc, defaultStyle())!;
    const second = { ...buildNode("ellipse", { start: { x: 20, y: 20 }, end: { x: 40, y: 40 }, square: false }, doc, defaultStyle())! };
    const withTwo = { ...doc, nodes: [first, second] };
    const raised = raiseNode(withTwo, first.id);
    expect(raised.nodes.map((node) => node.id)).toEqual([second.id, first.id]);
    const lowered = lowerNode(raised, first.id);
    expect(lowered.nodes.map((node) => node.id)).toEqual([first.id, second.id]);
    expect(lowerNode(withTwo, first.id).nodes.map((node) => node.id)).toEqual([first.id, second.id]);
  });

  it("moves only the selected nodes by a delta", () => {
    const first = buildNode("rect", { start: { x: 0, y: 0 }, end: { x: 20, y: 20 }, square: false }, doc, defaultStyle())!;
    const second = buildNode("ellipse", { start: { x: 40, y: 40 }, end: { x: 80, y: 80 }, square: false }, doc, defaultStyle())!;
    const withTwo = { ...doc, nodes: [first, second] };
    const moved = moveNodes(withTwo, [first.id], 5.4, -7.6);
    expect(moved.nodes[0].box.x).toBe(5);
    expect(moved.nodes[0].box.y).toBe(-8);
    expect(moved.nodes[1].box).toEqual(second.box);
  });

  it("aligns selected nodes against the selection bounds", () => {
    const first = buildNode("rect", { start: { x: 10, y: 10 }, end: { x: 50, y: 30 }, square: false }, doc, defaultStyle())!;
    const second = buildNode("ellipse", { start: { x: 100, y: 60 }, end: { x: 160, y: 120 }, square: false }, doc, defaultStyle())!;
    const withTwo = { ...doc, nodes: [first, second] };
    expect(selectionBounds(withTwo.nodes)).toEqual({ x: 10, y: 10, width: 150, height: 110 });
    const left = alignNodes(withTwo, [first.id, second.id], "left");
    expect(left.nodes[0].box.x).toBe(10);
    expect(left.nodes[1].box.x).toBe(10);
    const bottom = alignNodes(withTwo, [first.id, second.id], "bottom");
    expect(bottom.nodes[0].box.y).toBe(100);
    expect(bottom.nodes[1].box.y).toBe(60);
    expect(alignNodes(withTwo, [first.id], "left")).toBe(withTwo);
  });

  it("rotates a pair around the group center", () => {
    const first = buildNode("rect", { start: { x: 10, y: 10 }, end: { x: 30, y: 30 }, square: false }, doc, defaultStyle())!;
    const second = buildNode("rect", { start: { x: 90, y: 70 }, end: { x: 110, y: 90 }, square: false }, doc, defaultStyle())!;
    const current = rotateNodes({ ...doc, nodes: [first, second] }, [first.id, second.id], 90);
    expect(current.nodes[0].box).toMatchObject({ x: 100, y: 0 });
    expect(current.nodes[1].box).toMatchObject({ x: 40, y: 80 });
    expect(current.nodes[0].rotation).toBe(90);
    expect(current.nodes[1].rotation).toBe(90);
  });

  it("scales a selection about the opposite corner", () => {
    const first = buildNode("rect", { start: { x: 10, y: 10 }, end: { x: 30, y: 30 }, square: false }, doc, defaultStyle())!;
    const second = buildNode("rect", { start: { x: 90, y: 70 }, end: { x: 110, y: 90 }, square: false }, doc, defaultStyle())!;
    const current = scaleNodes({ ...doc, nodes: [first, second] }, [first.id, second.id], 2, 2, { x: 10, y: 10 });
    expect(current.nodes[0].box).toMatchObject({ x: 10, y: 10, width: 40, height: 40 });
    expect(current.nodes[1].box).toMatchObject({ x: 170, y: 130, width: 40, height: 40 });
    expect(scaleNodes({ ...doc, nodes: [first, second] }, [first.id], 1, 1, { x: 0, y: 0 }).nodes[0]).toBe(first);
  });

  it("clamps scaled boxes to the minimum node size", () => {
    const first = buildNode("rect", { start: { x: 10, y: 10 }, end: { x: 30, y: 30 }, square: false }, doc, defaultStyle())!;
    const current = scaleNodes({ ...doc, nodes: [first] }, [first.id], 0.1, 0.1, { x: 10, y: 10 });
    expect(current.nodes[0].box.width).toBe(16);
    expect(current.nodes[0].box.height).toBe(16);
  });

    it("leaves a single-node rotation to the transformer", () => {
    const first = buildNode("rect", { start: { x: 10, y: 10 }, end: { x: 30, y: 30 }, square: false }, doc, defaultStyle())!;
    const current = { ...doc, nodes: [first] };
    expect(rotateNodes(current, [first.id], 45)).toBe(current);
  });
});

it("scales overlay annotations into source pixels", () => {
  const overlay = emptyDocument("overlay", 100, 50);
  const rect = buildNode(
    "rect",
    { start: { x: 10, y: 10 }, end: { x: 50, y: 30 }, square: false },
    overlay,
    defaultStyle({ strokeWidth: 2 }),
  )!;
  const arrow = buildNode(
    "arrow",
    { start: { x: 20, y: 20 }, end: { x: 60, y: 40 }, square: false },
    overlay,
    defaultStyle(),
  )!;
  const withEffects = {
    ...overlay,
    nodes: [rect, arrow],
    effects: [{ effect: "blur" as const, box: { x: 5, y: 5, width: 20, height: 10 }, radius: 8 }],
  };
  const scaled = scaleDocument(withEffects, 2, 2, 200, 100);
  expect(scaled.width).toBe(200);
  expect(scaled.height).toBe(100);
  expect(scaled.nodes[0].box).toEqual({ x: 20, y: 20, width: 80, height: 40 });
  expect(scaled.nodes[1].box).toEqual({ x: 40, y: 40, width: 80, height: 40 });
  if (scaled.nodes[1].kind === "line" || scaled.nodes[1].kind === "arrow") {
    // Points stay local to the node box; only the box scales.
    expect(scaled.nodes[1].points).toEqual([0, 0, 80, 40]);
  }
  expect(scaled.effects[0].effect).toBe("blur");
  if (scaled.effects[0].effect === "blur") expect(scaled.effects[0].radius).toBe(16);
});

function addNodeForTest(node: import("./types").EditorNode) {
  return { ...doc, nodes: [node] };
}
