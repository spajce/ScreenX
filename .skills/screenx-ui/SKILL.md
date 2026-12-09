---
name: screenx-ui
description: Use when building or reviewing ScreenX interface work — components, design tokens, themes, motion, window chrome, keyboard navigation, focus handling, copy, empty/loading/error states, or accessibility. Provides the visual contract and review checklist.
---

# UI and interaction design

ScreenX should feel like a native utility: fast, quiet, keyboard-first, and legible on any
wallpaper. The overlay and editor are the only places with a distinctive look; everything else is
chrome that gets out of the way.

## Tokens

Use CSS variables from `src/styles/tokens.css` only. No raw hex, no arbitrary px for type/spacing
in components (canvas geometry is exempt).

```
bg / surface / surface-raised / border / text / text-muted
accent / accent-fg / danger / success / warning / focus
radius-sm 6 · radius-md 10 · radius-lg 14
space 4-base scale · dur-fast 120 · dur 180 · dur-slow 240
ease cubic-bezier(.2,0,0,1) · ease-exit cubic-bezier(.4,0,1,1)
shadow-1/2/3 for elevation (toast, popover, modal)
```

Rules: elevation increases with modality, never with hover alone. Borders do the work that shadows
would do in a heavier UI. Never place text below 11 px. Dark is the default; light must be designed,
not inverted (check `--surface-raised` on white).

## Type and spacing

11 kbd/HUD · 12 meta · 13 body · 15 section · 20 window title · 28 empty-state. Body line-height
1.45, headings 1.2. Mono (`JetBrains Mono`) only for numbers, dimensions, paths, and keycaps.
Spacing follows 4 px grid; 16 px window gutters; 12 px control gaps.

## Components (owned primitives)

`Button` (primary/secondary/ghost/danger, sizes sm/md, icon-only needs `aria-label`),
`IconButton`, `Tooltip` (delay 400 ms, keyboard-visible), `Dialog` (Radix, focus trap, `Esc`),
`Popover`, `Menu`, `Tabs`, `Switch`, `Slider`, `Select`, `Input`, `Kbd`, `Badge`, `Toast`,
`EmptyState`, `Progress`, `Checkbox`.

Composition rules:

- One primary button per surface. Destructive actions are never primary.
- Icon buttons are 28/32 px with 6 px radius; icon stroke 1.5; never scale icons below 16 px.
- Inputs: 32 px height, 1 px border, focus ring 2 px `--focus` offset 2 px; error text 12 px danger.
- Kbd chips: 11 px mono, 2 px radius, 1 px border, subtle background; macOS shows `⌘`, `⌥`, `⌃`, `⇧`.
- Toasts: bottom-right, 16 px inset, max 360 px wide, 3.5 s (hover/focus pauses), stack ≤ 3,
  include an action when one exists (`Show`, `Undo`, `Annotate`).

## Window chrome

- Custom titlebars: 38 px, drag region on the whole bar except controls; macOS traffic lights at
  the standard inset (inset 20/20) or hidden for overlay/pin/HUD windows.
- Capture overlay, pin, and recorder HUD: borderless, no traffic lights, `Esc` closes/cancels.
- Editor/history/settings: resizable, min sizes enforced in Rust (`min_inner_size`).
- Never let a webview window open at 0×0 or off-screen after a monitor change.

## Motion

Entrances: HUD/toolbar 120 ms fade+4 px rise; toast 180 ms slide 8 px + fade; editor 240 ms
scale 0.98→1 + fade. Exits are faster (60–70 %). No bouncing, no spring on text. All durations
collapse to 0 under `prefers-reduced-motion`. Hover transitions ≤ 120 ms and only on color/shadow.

## Focus and keyboard

- Global: `Esc` cancels/closes; `⌘W` closes window; `⌘,` settings; `⌘/` shortcut sheet.
- Overlay: arrows nudge, `Tab` to toolbar, `1–5` modes, `Enter` commit, `Esc` cancel.
- Editor: single-key tools (V R O L A P H T N B X M C I), `⌘Z/⌘⇧Z`, `⌘C/⌘S`, `+/−/0/1` zoom,
  `Space`-drag pan, `Delete` removes selection, `⌘A` select all.
- Focus is visible everywhere (2 px ring). Focus returns to the previous app after capture and to
  the editor after a dialog. Never trap focus outside modals.
- Overlay windows take focus for keyboard input, then hand it back — verify on all three OSes.

## States

Every data surface needs four states designed up front: **loading** (skeleton, no spinner if it
resolves < 300 ms), **empty** (one sentence + one action), **error** (cause + fix + retry),
**degraded** (e.g., Wayland tier 2 banner). Never show a spinner over a capture path — show the
previous frame or nothing.

## Copy

Declarative, short, no exclamation marks, no anthropomorphism, no "Oops". Name the object and the
outcome; errors state the cause and the fix.

| Do | Don't |
|---|---|
| `Copied · 1440 × 900 · PNG` | `Success! Your screenshot has been copied to clipboard.` |
| `Screen Recording is off. Turn it on in System Settings, then relaunch ScreenX.` | `Permission denied.` |
| `⌃⌥⌘4 is already used by another app. Choose a different key.` | `Hotkey registration failed (code 5).` |
| `Recording saved without audio.` | `Audio error.` |

Sentence case for labels, Title Case only for product names and menu items per platform convention
(macOS menus Title Case, Windows sentence case).

## Accessibility checklist (PR gate)

- [ ] Contrast ≥ 4.5:1 text, ≥ 3:1 borders/icons/focus.
- [ ] Every icon-only control has `aria-label`; every shortcut exposes `aria-keyshortcuts`.
- [ ] Tab order follows visual order; no keyboard traps outside dialogs; `Esc` always works.
- [ ] Focus ring never removed; focus visible on dark and light backgrounds.
- [ ] Canvas has an alternative object list for non-visual users (list nodes, select, delete).
- [ ] Reduced motion honored; no flashing > 3 Hz (recording indicator pulses ≤ 1 Hz).
- [ ] Text survives 130 % scaling without clipping in chrome.
- [ ] Screenshots at 1× and 2× checked for 1 px alignment and hairlines.

## Visual QA checklist

- [ ] Dark and light, overlay over dark and light wallpaper/screenshots.
- [ ] 1× and 2× displays; mixed-DPI multimonitor; 1366×768 and 4K.
- [ ] Long strings (filenames, window titles) truncate with ellipsis + tooltip.
- [ ] Empty and error states for history, editor (no image), recorder (no device), settings.
- [ ] No layout shift when toast appears or HUD state changes.
- [ ] Handles/HUD readable on checkerboard, black, white, and photo content.

## Anti-patterns

Blocking modal in the capture path · modal confirm for reversible actions · spinners for < 300 ms
operations · gray-on-gray borders · accent color on more than one action per surface ·
auto-playing sound · hidden escape hatch · custom scrollbars with invisible thumbs · tooltips that
repeat the label · disabled buttons without a reason.
