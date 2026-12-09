---
name: screenx-editor
description: Use when adding or changing annotation tools, the annotation document model, undo/redo, text rendering, cropping, redaction (blur/pixelate), or the export/composite pipeline in ScreenX. Encodes the bands model, the Rust effect pass, and the irreversibility requirements for redaction.
---

# Annotation editor

Two renderers, one document:

- **Canvas (Konva)** = interactive preview, vectors and text.
- **Rust** = final composite: applies effects to source pixels, composites the annotation PNG, crops,
  encodes.

The document (§`PLAN.md` 4.5) is the only state that matters; the canvas is a view of it.

## Document invariants

1. Coordinates and sizes are **source pixels** of the untouched screenshot, origin top-left.
   Zoom and pan never enter the doc.
2. Two bands only: `effects` (blur, pixelate) below `annotations` (everything vector). This is what
   makes deterministic export possible — do not add a third band without redesigning the pipeline.
3. Every node has a stable `id`, a `type`, and `z` (ordering within band; ties by array order).
4. Colors are `#RRGGBB`/`#RRGGBBAA`; stroke widths and radii are source px.
5. `crop` is a rect inside the source; nodes outside the crop are clipped at export.
6. The doc is JSON-serializable and versioned (`version: 1`, refuse unknown majors).
7. Undo stores document snapshots (not pixels), coalesced per gesture, cap 200.

## Node types (P0)

| Type | Fields | Export path |
|---|---|---|
| `rect` | rect, radius, fill?, stroke, width | canvas |
| `ellipse` | rect, fill?, stroke, width | canvas |
| `line` | from, to, stroke, width, dash? | canvas |
| `arrow` | from, to, stroke, width, headScale | canvas |
| `pen` | points[], stroke, width, smoothing | canvas |
| `highlighter` | points[], color, width, blend=multiply | canvas |
| `text` | at, text, font{family,size,weight}, color, align, background? | canvas (font loaded first) |
| `step` | at, index, radius, fill, textColor | canvas |
| `blur` | rect, radius | **Rust** |
| `pixelate` | rect, block | **Rust** |
| `magnify` | rect, scale, shape(circle/square), border | canvas (samples source image) |
| `image` | assetId/bytes, rect, rotation | canvas |

## Add a tool (the recipe)

1. **Doc** — add the node type + validation (`screenx-annotate::doc`) and a `proptest` round-trip.
2. **Render (Rust)** — decide the band. Effects: implement in `effect_pass.rs` with tests on a
   known fixture; annotations: nothing to do in Rust (canvas exports them).
3. **Render (canvas)** — component in `src/features/editor/nodes/<Type>.tsx`, driven by doc node,
   emitting doc mutations only on gesture end (not per pointermove).
4. **Interaction** — tool state machine in `src/features/editor/tools/<type>.ts`: pointer down →
   preview → commit; `Esc` cancels the in-progress node; `Shift`/`Alt` modifiers per the tool table.
5. **Inspector** — schema-driven fields; multi-select shows shared values; edits are one undo step.
6. **Shortcut** — allocate in `PLAN.md` Appendix B, register in the keymap, surface in tooltips.
7. **Tests** — gesture unit test, canvas snapshot, golden export (if pixels change), e2e flow.

## Undo / redo

- Snapshot `{doc, selection}` on commit points only; drags coalesce into one entry.
- Cap 200 entries; drop oldest. Do not snapshot the base image.
- `⌘Z` during an in-progress gesture cancels the gesture instead of popping history.
- Redo stack clears on a new mutation.
- Tool switch and selection change are **not** undoable.
- Undo must not reload the image from disk (keep the decoded bitmap in memory per open document).

## Export pipeline (do not reorder)

```
1. decode source (original, untransformed)
2. apply effects in doc order → base          (Rust, source px, deterministic)
3. await document.fonts.ready
4. draw annotations on a transparent canvas at source resolution ×1 (not CSS px)
5. toBlob PNG → send bytes or temp file path
6. composite in Rust (annotations over base)
7. crop, encode (format/quality), attach DPI + ICC, strip EXIF/GPS
8. write asset + thumb + hash; history row; actions (copy/save)
```

Rules:

- Canvas width/height = crop size × 1 (export resolution), not the on-screen size. Scale the
  drawing by `exportScale / viewScale`; never rely on CSS `transform`.
- Set `ctx.imageSmoothingQuality = "high"`; for downscales > 50 % use Rust
  `fast_image_resize` instead of canvas.
- Await fonts before drawing text; a missing font silently changes metrics and breaks goldens.
- Compose in **linear or sRGB consistently**; pick sRGB 8-bit for P0 and document it.
- Copy with effects always runs the full pipeline — never copy the unredacted preview.
- Output PNG keeps transparency; JPEG flattens onto white (or the doc background color) and
  defaults to quality 92.

## Redaction requirements (security-relevant)

- Blur radius and pixel block size are defined in **source pixels**, so the same doc redacts
  equally at every export size.
- Blur must be a real Gaussian applied to source pixels (separable, sigma ≥ radius/2), with edge
  clamping — not a CSS filter, not a downscale trick.
- Pixelate: integer block size, block origin anchored to the rect, average in linear light.
- Redacted output must not retain the original in metadata, thumbnails, drafts, history assets, or
  clipboard formats. The thumb is generated **after** effects.
- Never allow an effect rect to be moved off its content during export scaling: validate the rect
  against source bounds.
- Test: place 8 pt text under the effect, export, run OCR — must find nothing. Also assert pixel
  variance inside the region < threshold.
- Warn in UI when an effect region is smaller than the content it is meant to hide (like a too-small
  blur on a full line of text) — a "Maybe not enough" hint, not a block.

## Text and fonts

- Bundle Inter (UI + canvas) and JetBrains Mono (HUD); subset at build, ship `OFL.txt`.
- Measure with the same font the canvas uses; wrap at node width; line height 1.3.
- Inline editing uses a textarea overlay positioned in view space; on commit, write doc text once.
- CJK/emoji: verify fallback fonts per OS; never assume glyph coverage. Add a font-stack fallback
  and a golden test with CJK + emoji.

## Crop

- Crop is part of the doc, applied at export (never destructive on the source asset).
- UI: dim outside, rule-of-thirds toggle, `Enter` apply, `Esc` revert, handles with min 1×1.
- Effects/annotations fully outside the crop are preserved in the doc (so re-crop can bring them
  back) but clipped in output.
- Re-crop after annotating must not shift existing nodes (they are in source coordinates).

## Performance

- One Konva layer per band + one for interactive preview; cache the base image node
  (`node.cache()`), redraw on transform only.
- Avoid React re-render on pointermove: mutate Konva nodes imperatively, commit to zustand on
  pointerup.
- Re-decode thumbnails for the filmstrip, not the full image.
- Guard against > 2 000 nodes: warn, then disable expensive effects in preview.

## Pitfalls seen in editors like this

- Drawing at CSS resolution and letting the webview upscale → blurry exports. Always export at
  source px.
- Forgetting `devicePixelRatio` in the canvas backing store → soft preview, wrong hit areas.
- Effects rendered on canvas "because it's faster" → exports differ per OS and redaction weakens.
- Undo snapshots during pointermove → 200 entries per drag; coalesce.
- Rotated text/arrow exports offset by half a pixel at odd angles → round only the final
  composite, not the geometry.
- Cropping the preview by CSS clip instead of doc crop → copy/save mismatch.
