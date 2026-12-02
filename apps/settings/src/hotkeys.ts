// Keyboard event → hotkey text understood by `samtix_core::hotkey::Hotkey`
// ("Win+Shift+C"). Keys come from `KeyboardEvent.code` (physical position), so
// an Arabic keyboard layout records the same shortcut as an English one, like
// the virtual-key codes PowerToys' HotkeySettingsControl records.

import { recipeUsable } from "./recipes";

const NAMED: Record<string, string> = {
  Space: "Space",
  Enter: "Enter",
  Tab: "Tab",
  Escape: "Esc",
  Backspace: "Backspace",
  Delete: "Delete",
  Insert: "Insert",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  PrintScreen: "PrintScreen",
  Pause: "Pause",
  Minus: "-",
  Equal: "=",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  BracketLeft: "[",
  BracketRight: "]",
  Backquote: "`",
};

const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "Meta", "OS", "AltGraph"]);

export function isModifierOnly(e: KeyboardEvent): boolean {
  return MODIFIER_KEYS.has(e.key) || /^(Shift|Control|Alt|Meta|OS)(Left|Right)$/.test(e.code);
}

/** Key part of a hotkey, or `null` when the key cannot be used. */
export function keyName(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  return NAMED[code] ?? null;
}

export interface Recorded {
  modifiers: string[];
  /** `undefined` while only modifiers are held, `null` for an unusable key. */
  key: string | null | undefined;
}

export function recordEvent(e: KeyboardEvent): Recorded {
  const modifiers: string[] = [];
  if (e.metaKey) modifiers.push("Win");
  if (e.ctrlKey) modifiers.push("Ctrl");
  if (e.altKey) modifiers.push("Alt");
  if (e.shiftKey) modifiers.push("Shift");
  return { modifiers, key: isModifierOnly(e) ? undefined : keyName(e.code) };
}

export function toText(r: Recorded): string {
  return [...r.modifiers, ...(r.key ? [r.key] : [])].join("+");
}

/** Compare two hotkey strings ignoring case and modifier order. */
export function sameHotkey(a: unknown, b: unknown): boolean {
  if (typeof a !== "string" || typeof b !== "string") return false;
  const norm = (s: string) =>
    s
      .split("+")
      .map((p) => p.trim().toLowerCase())
      .sort()
      .join("+");
  return norm(a) === norm(b);
}

/** A shortcut a tool registers while it is on: `field` names where it is saved. */
export interface UsedHotkey {
  module: string;
  field: string;
  hotkey: string;
}

/**
 * Every shortcut the tools' settings register (only the parts that are
 * switched on). Mirrors `hotkeys()` of each module in `crates/modules/*`.
 */
export function usedHotkeys(module: string, s: Record<string, unknown>): UsedHotkey[] {
  const out: UsedHotkey[] = [];
  const add = (field: string, v: unknown, on = true) => {
    if (on && typeof v === "string" && v.trim()) out.push({ module, field, hotkey: v });
  };
  if (module === "text_tools") {
    add("hotkey", s.hotkey, s.layout_fix !== false);
    add("menu_hotkey", s.menu_hotkey, s.menu !== false);
  } else if (module === "snippets") {
    add("hotkey", s.hotkey, s.picker !== false);
    if (Array.isArray(s.snippets)) {
      for (const sn of s.snippets as Record<string, unknown>[]) {
        add(`snippet:${String(sn.id)}`, sn.hotkey, sn.enabled !== false);
      }
    }
  } else if (module === "recipes") {
    if (Array.isArray(s.recipes)) {
      for (const r of s.recipes as Record<string, unknown>[]) {
        add(`recipe:${String(r.id)}`, r.hotkey, recipeUsable(r));
      }
    }
  } else if (module === "clipboard") {
    add("hotkey", s.hotkey, s.history_enabled !== false);
    add("stack_hotkey", s.stack_hotkey, s.stack_enabled !== false);
  } else if (module === "undo_close") {
    add("hotkey", s.hotkey);
    add("list_hotkey", s.list_hotkey, s.list_enabled !== false);
  } else if (module === "drop_shelf") {
    add("hotkey", s.hotkey, s.hotkey_enabled !== false);
  } else if (module === "screenshot") {
    add("hotkey", s.hotkey, s.region_enabled !== false);
    add("hotkey_fullscreen", s.hotkey_fullscreen, s.fullscreen_enabled !== false);
    add("hotkey_window", s.hotkey_window, s.window_enabled !== false);
  } else if (module === "system_info") {
    add("hotkey", s.hotkey, s.info_enabled !== false);
    add("bar_hotkey", s.bar_hotkey, s.bar_enabled !== false);
  } else if (module === "always_on_top") {
    add("hotkey", s.hotkey);
    add("ghost_hotkey", s.ghost_hotkey, s.ghost_enabled === true);
  } else {
    add("hotkey", s.hotkey);
  }
  return out;
}

export function parts(hotkey: string): string[] {
  return hotkey.split("+").filter(Boolean);
}
