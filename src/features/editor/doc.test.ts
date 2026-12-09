import { describe, expect, it } from "vitest";
import {
  addEffect,
  buildNode,
  buildPenNode,
  cropBox,
  defaultStyle,
  emptyDocument,
  nextStep,
  normalizeRect,
  outputSize,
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
});

function addNodeForTest(node: import("./types").EditorNode) {
  return { ...doc, nodes: [node] };
}
