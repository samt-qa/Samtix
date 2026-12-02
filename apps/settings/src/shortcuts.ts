// What each shortcut does (Home page list and the conflicts window) and the
// shortcut conflicts: keys another program owns (reported by the runner) or
// keys two Samtix shortcuts share.

import type { AppState, ModuleId } from "./api";
import { sameHotkey, usedHotkeys, type UsedHotkey } from "./hotkeys";
import { isEnabled } from "./store";

/** Runner action (`Module::on_hotkey`) run by each simple shortcut field. */
const ACTIONS: Record<string, Record<string, string>> = {
  color_picker: { hotkey: "activate" },
  always_on_top: { hotkey: "toggle", ghost_hotkey: "ghost" },
  text_tools: { hotkey: "fix_layout", menu_hotkey: "menu" },
  snippets: { hotkey: "picker" },
  screenshot: { hotkey: "region", hotkey_fullscreen: "fullscreen", hotkey_window: "window" },
  clipboard: { hotkey: "popup", stack_hotkey: "stack" },
  undo_close: { hotkey: "reopen", list_hotkey: "list" },
  disk_map: { hotkey: "open" },
  port_inspector: { hotkey: "open" },
  timers: { hotkey: "open" },
  drop_shelf: { hotkey: "open" },
  system_info: { hotkey: "open", bar_hotkey: "bar" },
};

export interface Shortcut extends UsedHotkey {
  module: ModuleId;
  /** Fluent id of the action's name, or the user's own name (snippet,
   * recipe; may be empty). */
  labelId?: string;
  name?: string;
}

function named(list: unknown, id: string): string {
  if (!Array.isArray(list)) return "";
  const item = (list as Record<string, unknown>[]).find((x) => String(x.id) === id);
  const n = item && (item.name ?? item.title ?? item.trigger);
  return typeof n === "string" ? n.trim() : "";
}

/** Every shortcut of the tools that are on, in sidebar order. */
export function allShortcuts(state: AppState): Shortcut[] {
  return state.modules
    .filter((m) => m.supported && isEnabled(state.general, m.id))
    .flatMap((m) =>
      usedHotkeys(m.id, m.settings).map((u): Shortcut => {
        const [kind, id] = u.field.split(":");
        if (kind === "snippet" && id) return { ...u, module: m.id, name: named(m.settings.snippets, id) };
        if (kind === "recipe" && id) return { ...u, module: m.id, name: named(m.settings.recipes, id) };
        return { ...u, module: m.id, labelId: `shortcut-${m.id}-${u.field}` };
      }),
    );
}

/** The field can be edited with a recorder in the conflicts window. */
export function simpleField(s: Shortcut): boolean {
  return !s.field.includes(":");
}

export function actionOf(module: string, field: string): string | undefined {
  return ACTIONS[module]?.[field];
}

export function normHotkey(h: string): string {
  return h
    .split("+")
    .map((p) => p.trim().toLowerCase())
    .sort()
    .join("+");
}

export interface Conflict {
  /** Normalized hotkey (also the key saved in `ignored_conflicts`). */
  key: string;
  hotkey: string;
  /** Another program owns the keys. */
  external: boolean;
  shortcuts: Shortcut[];
  ignored: boolean;
}

export function conflicts(state: AppState): Conflict[] {
  const shortcuts = allShortcuts(state);
  const external = state.runtime.runner?.hotkey_conflicts ?? {};
  const ignored = new Set((state.general.ignored_conflicts ?? []).map(normHotkey));
  const groups = new Map<string, Conflict>();
  for (const s of shortcuts) {
    const key = normHotkey(s.hotkey);
    const g = groups.get(key) ?? { key, hotkey: s.hotkey, external: false, shortcuts: [], ignored: ignored.has(key) };
    g.shortcuts.push(s);
    if (external[s.module]?.some((h) => sameHotkey(h, s.hotkey))) g.external = true;
    groups.set(key, g);
  }
  return [...groups.values()].filter((g) => g.external || g.shortcuts.length > 1);
}
