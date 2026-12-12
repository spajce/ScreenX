# AGENTS.md

Working agreement for anyone (human or agent) changing this repository.
**Scope, architecture, and UX live in [PLAN.md](PLAN.md).** This file covers how to work here.

## Start here

1. Read the section of `PLAN.md` that owns the area you are touching (§4 architecture, §5 UX, §6 platform, §8 tests).
2. Load the matching skill from `.skills/` (table below). Skills carry the invariants and checklists; they override habits.
3. Check `git log --oneline -10` for in-flight work and the current milestone in `PLAN.md §9`.

## Toolchain

| Tool | Version | Notes |
|---|---|---|
| Rust | 1.100.1 | pinned in `rust-toolchain.toml`; floor 1.94 (current Tauri plugins) |
| Node | 22 LTS | pinned in `.nvmrc` |
| pnpm | 10 | via corepack; `packageManager` field is authoritative |
| FFmpeg | 7.1.x | dev: platform build pinned to 7.x; release: LGPL sidecar built by `scripts/build-ffmpeg.sh` (macOS/Linux) or `scripts/build-ffmpeg.ps1` (Windows) |
| OS build deps | macOS: Xcode CLT · Windows: MSVC 2022 + WebView2, MSYS2 (mingw-w64 UCRT64 for the sidecar build) · Linux: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libpipewire-0.3-dev`, `libxkbcommon-dev`, `libgbm-dev`, `clang`, `cmake` | |

Bootstrap (fresh machine): `rustup` → `corepack enable && corepack prepare pnpm@10` → package manager for FFmpeg/Tesseract → platform Tauri prerequisites.

## Commands

```bash
pnpm install                      # JS deps
pnpm tauri dev                    # run the app (hot-reloads UI, rebuilds Rust)
pnpm tauri build                  # release bundle for the host OS
pnpm dev:web                      # UI in a browser with the IPC mock (fast iteration)

pnpm lint && pnpm typecheck       # ESLint + tsc --noEmit
pnpm test                         # vitest
pnpm test:e2e                     # playwright against the mocked shell
pnpm fmt                          # prettier

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace     # tests (install: cargo install cargo-nextest; `cargo test` works too)
cargo deny check                  # licenses, advisories, sources
cargo bench                       # pipeline microbenchmarks
```

## Layout cheat sheet

| Path | Owns |
|---|---|
| `crates/screenx-capture` | monitor model, xcap stills, overlay orchestration, selection math |
| `crates/screenx-annotate` | annotation doc, effect pass, export compositor, redaction |
| `crates/screenx-record` | pinray session, CFR adapter, FFmpeg encode, GIF |
| `crates/screenx-vision` | OCR, QR, background removal, model cache |
| `crates/screenx-store` | SQLite history, assets, drafts, retention |
| `docs/` | QA matrix, release operator notes, ADRs |
| `deny.toml` | license/advisory allowlist enforced in CI |
| `src-tauri/src/commands` | thin Tauri commands; no algorithms |
| `src/features/capture` | overlay UI: selection, loupe, HUD, quick bar |
| `src/features/editor` | Konva canvas, tools, inspector, export handoff |
| `src/components/ui` | owned primitives; tokens only |
| `src/lib/bindings.ts` | generated IPC types — never hand-edit |

## Non-negotiables

- **No provenance.** Do not reference, link, name, or attribute any external product in the app, UI strings, README, or comments. Features are specified from behavior only.
- **No copied code or assets.** Any code, icon, sound, preset, or string must be original or permissively licensed with a notice in `THIRD_PARTY.md`. GPL/AGPL dependencies are blocked unless the license allowlist explicitly permits them (LGPL is allowed for FFmpeg as a separate sidecar executable only, never linked into the app).
- **Capture must never re-capture.** The overlay displays a frozen frame; commit crops that snapshot. Re-grabbing the screen on Enter is a bug (flicker, permissions, races).
- **Effects are exported in Rust.** Blur/pixelate never rely on canvas or CSS filters for the final file. Preview may approximate; export must be deterministic and irreversible.
- **No binary over IPC above 8 MB.** Use the asset protocol or write a temp file and return its path.
- **Hot paths stay on the Rust side.** No image decode, resize, encode, or OCR on the UI thread or the Tauri main thread.
- **Every user-visible state has copy and an escape hatch.** Errors name the cause and the fix; destructive actions are undoable or confirmed inline, never with a blocking modal in the capture path.
- **Respect reduced motion, contrast, and keyboard access.** A PR that adds a control without a focus state, label, and keyboard path is incomplete.

## Skills

| Skill | Load when |
|---|---|
| `screenx-app` | orienting in the repo, choosing where work belongs, milestone questions |
| `screenx-capture` | overlay, selections, DPI/multi-monitor, hotkeys, capture permissions |
| `screenx-editor` | annotation tools, document model, undo, export, redaction |
| `screenx-ui` | tokens, components, motion, copy, accessibility, window chrome |
| `screenx-tauri` | commands, windows, capabilities, IPC, tray, updater |
| `screenx-recording` | pinray, frame pacing, audio, encoders, GIF, preview/trim |
| `screenx-tools` | OCR, QR, background removal, color picker, model downloads |
| `screenx-release` | CI, signing, notarization, packaging, versioning |

Discoverability: `.agents/skills` is a symlink to `.skills/` (run `node scripts/link-skills.mjs` after cloning on a platform without symlink support).

## Definition of done (per change)

- [ ] Behavior matches `PLAN.md`; if not, the plan is updated in the same PR.
- [ ] Unit test for logic, integration/golden test for pixels or media, e2e for a user flow.
- [ ] `cargo clippy -D warnings`, `pnpm lint`, `pnpm typecheck`, relevant tests pass locally.
- [ ] Perf-sensitive paths have a before/after note (span names in §7).
- [ ] Visible UI changes include a screenshot; new strings follow §5.15.
- [ ] No new dependency without version, license, and `THIRD_PARTY.md` entry.

## Commit and PR style

Conventional commits (`feat(capture): …`, `fix(editor): …`, `chore(release): …`), imperative subject
≤ 72 chars, body explains *why*. Squash merge. PR description: what changed, why, how verified,
screenshots, risk/rollback. Keep PRs under ~400 changed lines where practical.
