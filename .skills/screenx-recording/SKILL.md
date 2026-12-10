---
name: screenx-recording
description: Use when working on screen recording or GIF capture in ScreenX — pinray sessions, frame pacing, audio sync, FFmpeg/H.264 encoding, pause/resume, cropping, the recorder HUD, preview and trim, or diagnosing dropped frames and A/V drift.
---

# Recording

Capture is pinray; encoding is ours. pinray emits frames when the OS produces them (variable
rate), so the central job is turning that into a clean constant-rate file with synced audio.

## Pipeline

```
pinray CaptureSession ──video──▶ bounded channel (cap 8) ──▶ encode thread ──▶ FFmpeg stdin
        │                          duplicate/drop policy          │
        └──audio──▶ ring buffer ──▶ resample/AAC ─────────────────┘
                                                                  ▼
                                                            MP4 (faststart)
```

Hard rules: no unbounded queues; drop policy is explicit (prefer duplicating the last frame over
dropping audio); every stage is timestamp-driven, never wall-clock-driven; nothing encodes on the
main or UI thread.

## Current state (M3 slice): GIF region recording

The shipped path is deliberately smaller than the pipeline above: `src-tauri/src/record.rs` runs a
pinray session on a `screenx-recorder` thread, crops each frame in Rust (**the macOS
ScreenCaptureKit backend ignores `crop_rect`** — verify with a probe before assuming otherwise),
scales to `GIF_MAX_EDGE` (800), and appends to a `GifWriter` (`crates/screenx-record/src/gif_writer.rs`)
at 15 fps. Per-frame `delay` is the measured interval between frame starts, so playback tracks wall
clock under encode load; pause freezes encoded time and resume resets the interval. Caps: 10 s and
`frames_for_seconds(10)` frames. The HUD (`src/features/recorder/RecorderHud.tsx`) polls
`recording_status`; stop/cancel are async commands that join the worker or delete the partial file.
Close overlay windows before starting — otherwise the recording captures them. MP4, audio, trim,
and non-region sources are not implemented yet; do not describe them as shipped.

## pinray specifics

- Build with `CaptureSession::builder()`: `capture_source(region|window|monitor)`,
  `capture_cursor(shown|hidden)`, `audio(AudioCapture::SystemMix)`, `.frame_rate(max)`.
  `.show_cursor(false)` changes the recorded output, not just metadata.
- Events: `Video(Frame)`, `Audio(Pcm)`, `Gap`, `End`. Handle all four; `End` must flush.
- `Frame` is BGRA with `stride` — convert with `to_tight_bytes()` before encoding (or handle stride
  explicitly; wrong stride = sheared image).
- `stream_time_ns` is the truth for pacing; `sequence` detects drops.
- `capture_rect` crop is ignored on Wayland — crop in our pipeline for all platforms, consistently.
- Pause via the session state (`state(Paused|Active)`); camera/session stays alive so resume is
  instant; record pause intervals so timestamps stay monotonic.
- Mic capture is **not supported** by pinray (returns `Unsupported`); P0 ships system audio only.
  P1: `cpal` input → same mixer with independent timestamp alignment.
- Enumerate sources for the picker with thumbnails; refresh the list when the picker opens.

## CFR pacing (implement exactly)

```
target = 1_000_000_000 / fps   (ns)
for each frame ts:
  slot = round(ts / target)
  while out_slot < slot: emit last_frame at out_slot++   // duplicate to fill
  emit frame at out_slot++                                // if behind > 1 slot, skip
```

- Never emit decreasing PTS. On `Gap`, estimate missed slots from timestamps and duplicate.
- Cap duplication: if the source stalls > 500 ms, emit the gap as repeated frames but log it.
- First frame defines t0; subtract t0 from both video and audio so output starts at 0.
- Enforce even width/height (crop by 1 px) and ≥ 2 px dimensions — H.264 requires even.
- If the app is backgrounded or the screen sleeps, stop cleanly rather than producing a stall.

## Audio

- Convert to f32 planar (or s16le) at 48 kHz; resample only once, at the end, to the encoder rate.
- Align start: drop audio before first video ts, pad with silence if audio starts late; track
  cumulative drift and correct > 40 ms by dropping/inserting a single silent sample block.
- Encode AAC-LC 128–192 kbps, 48 kHz stereo (or mono if source is mono).
- If the audio device disappears: keep video, mark `audioMissing`, tell the user, never crash.
- Silence padding is normal when the session records before audio starts (0.2–0.5 s typical).

## Encoding (ez-ffmpeg)

- Input: `rawvideo bgra,<w>x<h>,pix_fmt=bgra,<fps>`, written to stdin with backpressure. Use
  `-framerate` (input) not `-r` (output) for rawvideo.
- Video: prefer hardware — `h264_videotoolbox` (macOS), `h264_mf` (Windows), `h264_vaapi`/`h264_nvenc`
  (Linux, probe availability at startup), else `mpeg4` (LGPL-safe, MP4). Never libx264 (GPL).
- Quality: hw encoders use bitrate control (e.g. 6–12 Mbps for 1080p30, 12–20 for 1440p) or CRF
  where supported; log the actual encoder used.
- Audio: `aac -b:a 160k -ar 48000 -ac 2`.
- Mux: `-movflags +faststart -pix_fmt yuv420p -r <fps>`; tag color range/primaries to sRGB.
- Duration: let timestamps define it; do not force `-t`.
- Show encoder errors verbatim in the preview (with a retry-as-mpeg4 button).

## GIF mode

- Sample at 12–15 fps (configurable 10–20), cap 10 s and 800 px longest edge by default.
- Downscale in Rust (`fast_image_resize`) before quantization; build a per-frame palette
  (median cut) or a global palette for small loops; optional Floyd–Steinberg dithering.
- Delay per frame = 100/fps cs; ensure loop count 0; drop identical consecutive frames.
- Encode with `gif` crate to `Vec<u8>` → temp file → preview. Verify file size against a cap
  (warn at 25 MB) and offer "reduce fps/size".

## Failures and recovery

- Write to `recording-<ts>.part.mp4`, rename on successful mux; on crash at startup, offer
  "Recover last recording" from history if the part file is playable.
- Disk full: stop encoding, keep the session's frames off, tell the user, offer to save what exists.
- Encoder died: keep the part file, offer remux (`-c copy`) or re-encode at lower settings.
- Permission lost mid-recording (macOS screen lock, TCC revocation): stop with a clear message.

## Testing

- Synthetic source: `ffmpeg -f lavfi -i testsrc2=size=1280x720:rate=30` piped into the pacer for
  unit tests; assert output fps, duration, monotonic PTS.
- A/V sync: generate a source with a beep every second; after encode, run `ffprobe` and an
  audio-onset check; assert drift ≤ 40 ms over 5 minutes.
- Real-device matrix: macOS 2× display, Windows mixed DPI, X11, Wayland portal.
- Soak: 30-minute 1080p30 recording, RSS growth < 100 MB, no dropped second at the end.

## Performance budgets

1080p30 ≤ 12 % CPU (M1) / 18 % (i5-8250U); 4K30 must stay encode-bound, not copy-bound (convert
stride-aware, avoid extra full-frame copies); memory ceiling 480 MB for 4K30 with a 2 s queue.

## Pitfalls

- Using `-r` on the rawvideo input → duplicated/dropped frames and drift.
- Ignoring `stride` → diagonal smear.
- Trusting `frame_rate` as a guarantee → VFR output, players disagree on duration.
- Mixed BGRA/RGBA conversions per frame (two copies) → CPU spikes; convert once, in place.
- Pausing the OS session instead of our state machine → timestamps jump on resume.
- Cropping after encoding (filter on compressed stream with hw encoder) → some encoders silently
  ignore it; crop before upload.
