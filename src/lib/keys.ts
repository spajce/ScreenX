/**
 * Shortcut labels follow the platform the app runs on.
 *
 * The accelerators stored in settings stay in Tauri's canonical form
 * (`Control+Alt+Command+3`); the UI spells them the way the platform's user
 * expects — symbols on macOS, words elsewhere.
 */

export type OsFamily = "mac" | "win" | "linux";

/**
 * Accelerators registered at startup, mirroring the defaults in
 * `src-tauri/src/settings.rs`. They are the only shortcuts the UI can show
 * today; the settings model has no editable shortcut field in the bridge type.
 */
export const CAPTURE_ACCELERATOR = "Control+Alt+Command+3";
export const RECORD_ACCELERATOR = "Control+Alt+Command+4";

const MAC_SYMBOLS: Record<string, string> = {
  control: "⌃",
  ctrl: "⌃",
  alt: "⌥",
  option: "⌥",
  shift: "⇧",
  command: "⌘",
  cmd: "⌘",
  super: "⌘",
  meta: "⌘",
  commandorcontrol: "⌘",
  cmdorctrl: "⌘",
};

function pcNames(os: OsFamily): Record<string, string> {
  const windows = os === "win";
  const superKey = windows ? "Win" : "Super";
  return {
    control: "Ctrl",
    ctrl: "Ctrl",
    alt: "Alt",
    option: "Alt",
    shift: "Shift",
    command: superKey,
    cmd: superKey,
    super: superKey,
    meta: superKey,
    commandorcontrol: "Ctrl",
    cmdorctrl: "Ctrl",
  };
}

export function osFamily(): OsFamily {
  if (typeof navigator === "undefined") return "linux";
  const agent = navigator.userAgent;
  if (/Mac OS X|Macintosh/i.test(agent)) return "mac";
  if (/Windows/i.test(agent)) return "win";
  return "linux";
}

/** One entry per key cap: `["⌃","⌥","⌘","3"]` or `["Ctrl","Alt","Win","3"]`. */
export function shortcutParts(accelerator: string, os: OsFamily = osFamily()): string[] {
  const mac = os === "mac";
  const names = pcNames(os);
  return accelerator
    .split("+")
    .map((part) => part.trim())
    .filter((part) => part.length > 0)
    .map((part) => {
      const lowered = part.toLowerCase();
      if (mac) return MAC_SYMBOLS[lowered] ?? part.toUpperCase();
      return names[lowered] ?? (part.length === 1 ? part.toUpperCase() : part);
    });
}

/** `⌃⌥⌘3` on macOS, `Ctrl+Alt+Win+3` on Windows, `Ctrl+Alt+Super+3` on Linux. */
export function formatShortcut(accelerator: string, os: OsFamily = osFamily()): string {
  const parts = shortcutParts(accelerator, os);
  return os === "mac" ? parts.join("") : parts.join("+");
}

export interface ShortcutEvent {
  key: string;
  code?: string;
  ctrlKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
  metaKey?: boolean;
}

const SYMBOL_KEYS: Record<string, string> = {
  "`": "Backquote",
  "\\": "Backslash",
  "[": "BracketLeft",
  "]": "BracketRight",
  ",": "Comma",
  "=": "Equal",
  "-": "Minus",
  ".": "Period",
  "'": "Quote",
  ";": "Semicolon",
  "/": "Slash",
  " ": "Space",
};

function keyName(event: ShortcutEvent): string | null {
  const code = event.code ?? "";
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-2])$/.test(code)) return code;

  if (/^[a-z]$/i.test(event.key)) return event.key.toUpperCase();
  if (/^[0-9]$/.test(event.key)) return event.key;
  if (/^F([1-9]|1[0-2])$/.test(event.key)) return event.key;
  if (
    [
      "Enter",
      "Tab",
      "Backspace",
      "Delete",
      "ArrowUp",
      "ArrowDown",
      "ArrowLeft",
      "ArrowRight",
      "Home",
      "End",
      "PageUp",
      "PageDown",
      "Insert",
    ].includes(event.key)
  ) {
    return event.key;
  }
  return SYMBOL_KEYS[event.key] ?? null;
}

/**
 * Converts a keydown into a global-shortcut accelerator. Returns null for
 * modifier-only presses, Escape, and combinations that would swallow ordinary
 * typing (Shift is not enough on its own).
 */
export function acceleratorFromShortcutEvent(event: ShortcutEvent): string | null {
  if (event.key === "Escape") return null;
  const key = keyName(event);
  if (!key) return null;

  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push("Control");
  if (event.altKey) modifiers.push("Alt");
  if (event.shiftKey) modifiers.push("Shift");
  if (event.metaKey) modifiers.push("Command");

  const hasCommandModifier = Boolean(event.ctrlKey || event.altKey || event.metaKey);
  if (!hasCommandModifier) return null;
  return [...modifiers, key].join("+");
}
