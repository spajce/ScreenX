---
name: screenx-app
description: Use when starting work in the ScreenX repository, deciding which crate or feature owns a change, checking prototype scope or milestone status, or onboarding to the codebase. Orients an agent to the plan, layout, and non-negotiable rules before it edits anything.
---

# ScreenX — orientation

ScreenX is a cross-platform screenshot, annotation, pinning, and recording app:
Tauri v2 shell + React/TypeScript UI + Rust crates that own capture, imaging, encoding, and storage.
The product bet is the **capture fast path** (hotkey → overlay → clipboard in ~1.5 s). Everything
else is a tool around it.

Source of truth: [PLAN.md](../../PLAN.md). Working agreement: [AGENTS.md](../../AGENTS.md).
This skill is the map, not the manual.

## Read in this order

1. `PLAN.md` §1–2 — what is in scope for the prototype and what is deliberately not.
2. `PLAN.md` §4 — architecture, IPC rules, storage, state machine.
3. `PLAN.md` §5 — the UX contract you must not improvise against.
4. The domain skill for the area (below).
5. `git log --oneline -10` and the milestone table in `PLAN.md` §9 for current work.

## Where things live

| Need | Location | Skill |
|---|---|---|
| Monitor model, stills, overlay orchestration, selection math | `crates/screenx-capture` | `screenx-capture` |
| Annotation doc, effect pass, compositing, export | `crates/screenx-annotate` | `screenx-editor` |
| pinray session, CFR pacing, FFmpeg encode, GIF | `crates/screenx-record` | `screenx-recording` |
| OCR, QR, background removal, model cache | `crates/screenx-vision` | `screenx-tools` |
| SQLite history, assets, drafts, retention | `crates/screenx-store` | `screenx-app` |
| Tauri commands, windows, tray, hotkeys, capabilities | `src-tauri` | `screenx-tauri` |
| Overlay UI | `src/features/capture` | `screenx-capture` + `screenx-ui` |
| Editor UI | `src/features/editor` | `screenx-editor` + `screenx-ui` |
| History / recorder / settings / pins UI | `src/features/*` | `screenx-ui` |
| Primitives, tokens, motion, copy | `src/components/ui`, `src/styles` | `screenx-ui` |
| CI, signing, packaging | `.github`, `src-tauri/tauri.conf.json` | `screenx-release` |

Boundary rule: **algorithms live in crates, not in `src-tauri`**. A Tauri command validates
arguments, calls a crate, maps errors to `AppError`, and returns. If you are writing a resize loop
inside a command, you are in the wrong layer.

## Non-negotiables (violating these is a review failure)

1. **No provenance, no copied code.** Nothing in the app, UI copy, README, or comments names,
   links, or attributes any external product. Assets/strings/icons must be original or
   permissively licensed with a `THIRD_PARTY.md` entry.
2. **The overlay shows a frozen frame.** Commit crops the snapshot taken at hotkey time; never
   re-capture on Enter.
3. **Effects export in Rust.** Blur/pixelate are applied to source pixels during export, never via
   canvas/CSS filters, and are irreversible.
4. **Physical pixels everywhere in the core.** Logical CSS pixels exist only in the UI layer;
   conversion happens once, at the boundary, with the monitor's scale factor.
5. **No binary > 8 MB over IPC.** Use the asset protocol or a temp file path.
6. **No hot-path work on the UI thread or Tauri main thread.** Decode/encode/OCR live on workers.
7. **Every failure has a cause and a fix** in copy, and an escape hatch in UI.

## Milestones

| Milestone | State | Exit gate |
|---|---|---|
| M0 Bootstrap | next | `pnpm tauri dev` shows a tray app; CI green on 3 OSes |
| M1 Capture fast path | pending | region → paste ≤ 250 ms p95; multi-monitor 2× correct |
| M2 Editor / history / pins | pending | redaction irreversibility test; annotated export pixel-verified |
| M3 Recorder | pending | 5 min 1080p30, drift ≤ 40 ms, plays in 3 players |
| M4 Tools | pending | OCR ≤ 2 % CER; transparent PNG cutouts; QR round-trip |
| M5 Hardening / package | pending | PLAN.md §1.5 complete on macOS, Windows, Linux |

When asked to "build feature X", first map X to a milestone and a layer. If X is P1/P2
(`PLAN.md` §2.1), say so and propose the P0 slice unless told otherwise.

## Adding a vertical slice (the standard recipe)

If your change spans UI and core, build it in this order and keep the app runnable at every step:

1. **Model** — types + validation in the owning crate; unit tests for invariants.
2. **Service** — the pure function/struct method that does the work; tests against fixtures.
3. **Command** — thin `#[tauri::command]`, `Result<T, AppError>`, registered in `src-tauri/src/lib.rs`.
4. **Binding** — regenerate `src/lib/bindings.ts`; no hand edits.
5. **UI** — feature folder, tokens only, keyboard path, loading/empty/error states.
6. **Test** — e2e with the IPC mock for the flow; golden test if pixels/media change.
7. **Docs** — update `PLAN.md` if behavior or scope moved; add `docs/adr/NNNN-*.md` for a real
   decision change.

## Scope discipline

- P0 list is frozen until M5. Ideas go to `PLAN.md` §2.1 under P1/P2, not into the branch.
- Prefer deleting a feature to smuggling a half-built one behind a flag.
- If a shortcut would compromise capture correctness or redaction, do not take it — flag it.

## When plan and code disagree

The plan is the intended contract; the code may lag. Ask which is wrong:

- **Plan wrong** → change `PLAN.md` in the same PR, plus an ADR if it was a decision.
- **Code wrong** → fix the code; if the fix is large, split the PR and mark the plan section
  "in progress" rather than silently diverging.

## Output expectations for agents

Report: what changed, why (linked to a plan section), what you verified (commands/tests), what you
did not verify, and any follow-up you deliberately left out. Do not claim platform behavior you
could not test on this host — label it "unverified on <OS>".
