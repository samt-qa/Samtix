// Keyboard event → hotkey text understood by `samtix_core::hotkey::Hotkey`
// ("Win+Shift+C"). Keys come from `KeyboardEvent.code` (physical position), so
// an Arabic keyboard layout records the same shortcut as an English one, like
// the virtual-key codes PowerToys' HotkeySettingsControl records.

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

/** Every shortcut a tool registers with these settings: `hotkey`, plus
 * `ghost_hotkey` while Always on Top's ghost mode is on (see `hotkeys()` in
 * `crates/modules/always-on-top/src/lib.rs`). */
export function activeHotkeys(settings: Record<string, unknown>): { field: string; hotkey: unknown }[] {
  const out = [{ field: "hotkey", hotkey: settings.hotkey }];
  if (settings.ghost_enabled === true) out.push({ field: "ghost_hotkey", hotkey: settings.ghost_hotkey });
  return out;
}

export function parts(hotkey: string): string[] {
  return hotkey.split("+").filter(Boolean);
}
