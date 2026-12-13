---
name: screenx-tools
description: Use when implementing or debugging ScreenX's capture tools — OCR, QR scan/generate, background removal, color picker, resize/convert/thumbnail — including model downloads, native library dependencies, accuracy testing, and the tool UI contract.
---

# Vision and image tools

Tools are secondary to capture, so they must be **invisible until asked for, cancellable, and
incapable of delaying the capture path**. Every tool runs as a background job with progress and a
cancel token.

## Current state (2026-12-11)

QR, on-device OCR, image export copies, subject cutouts, and history thumbnails ship.

- QR lives in `screenx-vision::qr` (`scan`, `generate`), exposed as `qr_scan`/`qr_generate`.
  Generated PNGs are written next to captures and staged under `app_cache_dir/tools` because the
  asset protocol only serves the cache. The viewer scans an image; the Tools page scans the newest
  image and generates codes. Round-trip tests must keep passing.
- Export copies live in `screenx-capture::transform` (`fit_to_edge`, `encode` with PNG/JPEG/WebP)
  behind `export_copy`; outputs are filed in history. JPEG flattens alpha onto white.
- OCR lives in `screenx-vision::ocr`: `ensure_models` downloads `text-detection.onnx` and
  `text-recognition.onnx` into `<appdata>/models/ocrs`, verifies pinned SHA-256 digests, and writes
  atomically; `OcrRuntime` caches the RTen engine and returns trimmed lines. Debug builds are far
  too slow for RTen — time OCR in release. Never log recognized text.
- Background removal lives in `screenx-vision::background`: macOS wraps Vision's
  `VNGenerateForegroundInstanceMaskRequest` (no download, one shot, ~0.4 s for a 640x480 photo);
  everywhere else `screenx-vision::segment` runs U²-Net-p through the RTen engine and caches
  `u2netp.onnx` (4.6 MB, pinned digest) under `<appdata>/models/cutout`. The mask is applied to
  alpha and the cutout is filed as `<stem> (cutout).png` with a history row and thumbnail. Debug
  builds take ~40 s per image — time cutouts in release, and keep the command on a blocking worker.
- History thumbnails are generated at save time by `capture::save::save_thumb` (320 px long edge,
  `screenx_capture::thumbnail`) into `<data>/thumbs/<id>.png`; the history list renders them through
  the asset protocol and falls back to a kind icon when absent. Rows saved before this landed have
  no thumbnail and are not backfilled.
- The overlay's color picker (`C`) is the shipped color tool.

Still open: multi-language OCR, fixture CER gate, and the cross-platform background-removal path.

## OCR (tesseract primary, ocrs fallback)

Engine trait:

```rust
trait OcrEngine {
    fn recognize(&self, img: &RasterImage, langs: &[String], opts: Psm) -> Result<OcrText>;
}
```

Procedure (the preprocessing is where accuracy comes from):

1. Crop the requested region from the **source asset** (not the preview).
2. Upscale to ~2× when the cap height is < 24 px (Lanczos via `fast_image_resize`).
3. Grayscale, normalize contrast (histogram stretch / CLAHE-lite), optional unsharp.
4. Optional binarization (Sauvola) only for high-contrast text; UI text usually does better
   without it.
5. Recognize with `Psm::Auto` for regions, `Psm::SingleBlock`/`SingleLine` for narrow crops.
6. Return `{text, blocks[{text, bbox, confidence}]}`; sort reading order top-to-bottom, left-to-right.
7. Copy to clipboard or show the text panel; never auto-OCR on capture unless the user configured
   an after-capture action.

Resources: bundle `tessdata_best/eng` (~15 MB) in the installer; other languages download from a
pinned mirror with SHA-256 into `appdata/models/tessdata/`. `ocrs` is compiled in and used when
tesseract is unavailable or fails to initialize (keep the same trait; log which engine ran).

Rules: never log recognized text (privacy); cap input pixels (e.g. 40 MP) and downscale rather than
OOM; support cancel between blocks; cache language pack presence for the settings UI.

Accuracy gate: ≤ 2 % CER on `tests/fixtures/ocr/` (12/14/18 px Inter and Menlo on light/dark
backgrounds, anti-aliased). Run it in CI for the engine(s) available on that runner.

## QR / barcodes (rxing)

- Decode: try the full image, then per-region crops, then upscale+threshold retries. Return all
  codes found with bbox and format; show content with Copy and Open link (validate scheme, never
  auto-open).
- Decode from the source asset at native resolution; a QR in a 4K capture is unusable after preview
  downscale.
- Encode: `rxing` QR writer for "QR from clipboard/URL", error correction M by default, export PNG.
- `zxing-cpp` is an optional feature for hard scans (damaged/angled). Feature must be off by
  default; the trait seam hides it.
- Test: round-trip encode → decode for URL/Wi-Fi/vCard/text payloads; fixtures with mirrored,
  low-contrast, and partially occluded codes.

## Background removal (Vision on macOS, U²-Net-p everywhere else)

- `screenx-vision::models` owns downloads: manifest (name, url, sha256, bytes), atomic install,
  offline use after first fetch. OCR and the cutout model both go through it.
- Flow: decode → run segmentation → mask post-process (threshold 0.5, edge blur 1–2 px, optional
  matting) → composite over transparency → encode PNG → offer Copy/Save/Insert-into-editor.
- Never block the editor: run as a job, show a preview overlay on the current image with a
  before/after toggle and Cancel.
- Edge cases: images > 30 MP are downscaled for inference and the alpha is upsampled; images with
  existing alpha keep their alpha; very small images (< 64 px) skip the model and return as-is.
- License: record model license + source in `THIRD_PARTY.md` at adoption; do not bundle weights
  unless the license allows redistribution (u2netp is Apache-2.0, downloaded on first use).
- Quality check: hair edges, thin straps, semi-transparent glass, dark-on-dark. If u2netp fails
  the glass/edge cases, expose isnet as an optional larger model rather than switching defaults.

## Color picker

- Sample the source asset pixel (not a re-grab), 1×1 by default with an optional 3×3 average.
- Report `#RRGGBB`, `rgb()`, `hsl()`; copy on click; recent swatches (session + persisted 12).
- Color management: document sRGB assumption; do not convert display profiles silently. If the
  capture has an ICC profile, state "sampled in sRGB".
- Keyboard: arrows move the sample point by 1 px (10 with Shift) while the loupe is open.

## Image basics

- Resize: `fast_image_resize` (Lanczos3 default), never upscale unless asked; cap 16384 px.
- Convert: PNG / JPEG (quality 92 default, background white) / WebP (90) — matrix in the UI with
  size estimate before running.
- Thumbnailer: batch from a folder, output `name_thumb.webp` at 320 px longest edge, progress list.
- Metadata viewer (P1): EXIF/IPTC read-only; strip GPS on export by default.
- All operations go through the same job contract: preview params → run → result path → history
  row kind `file`/`image`.

## Job and UI contract (all tools)

- `tool_*` command returns `{jobId}`; events `job://<id>` with `{phase, current, total}`; `job_cancel`.
- Progress must be monotonic and coarse (decode → process → encode); no fake spinners.
- Results land in a panel with primary action (Copy / Save / Insert) and a secondary (Reveal).
- Errors use stable codes (`MODEL_MISSING`, `OCR_NO_TEXT`, `QR_NOT_FOUND`, `TOOL_OOM`) with
  actionable copy.
- Tools never mutate the source asset; outputs are new files with history rows.

## Checklist

- [ ] Job cancellable within 200 ms; temp files cleaned on cancel/error.
- [ ] Works offline after models are fetched; clear size shown before download.
- [ ] Accuracy fixture passes on this platform; result includes which engine/model ran.
- [ ] No OCR text or image bytes in logs.
- [ ] History row + thumbnail created for every saved output.
- [ ] License entry in `THIRD_PARTY.md` for every model/data pack used.
