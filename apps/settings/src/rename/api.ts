// Bridge to the rename window's Rust side (apps/rename-ui/src/commands.rs).
// Outside Tauri (`npm run dev`, then open /rename.html) a small mock answers
// so the layout can be checked in a browser. The mock's renaming is a rough
// imitation; the real engine is samtix-rename-core.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { Theme } from "../api";

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type ApplyTo = "name_only" | "extension_only" | "both";
export type TextCase = "none" | "upper" | "lower" | "title" | "capitalize" | "sentence";
export type Digits = "keep" | "western" | "arabic_indic";

export interface ArabicOptions {
  strip_tashkeel: boolean;
  strip_tatweel: boolean;
  normalize_hamza: boolean;
  taa_marbuta: boolean;
  alef_maqsura: boolean;
  digits: Digits;
}

export interface Options {
  search: string;
  replace: string;
  use_regex: boolean;
  case_sensitive: boolean;
  match_all: boolean;
  apply_to: ApplyTo;
  include_files: boolean;
  include_folders: boolean;
  include_subfolders: boolean;
  text_case: TextCase;
  time_source: "created" | "modified";
  date_names: "en" | "ar";
  arabic: ArabicOptions;
}

export const DEFAULT_OPTIONS: Options = {
  search: "",
  replace: "",
  use_regex: false,
  case_sensitive: false,
  match_all: false,
  apply_to: "both",
  include_files: true,
  include_folders: true,
  include_subfolders: true,
  text_case: "none",
  time_source: "modified",
  date_names: "en",
  arabic: {
    strip_tashkeel: false,
    strip_tatweel: false,
    normalize_hamza: false,
    taa_marbuta: false,
    alef_maqsura: false,
    digits: "keep",
  },
};

export interface ItemRow {
  name: string;
  parent: string;
  is_dir: boolean;
  depth: number;
}

export type Status = "unchanged" | "excluded" | "unchecked" | "rename" | "conflict";
export type Conflict =
  | "empty"
  | "invalid_char"
  | "reserved_name"
  | "dot_name"
  | "path_too_long"
  | "duplicate"
  | "exists";

export interface PreviewRow {
  new_name: string | null;
  status: Status;
  conflict: Conflict | null;
}

export interface PreviewResult {
  rows: PreviewRow[];
  error: string | null;
  renamable: number;
  conflicts: number;
}

export interface RunResult {
  renamed: number;
  failed: { name: string; error: string }[];
  can_undo: boolean;
}

export interface Startup {
  language: string;
  theme: Theme;
  prefs: { remember_last: boolean; max_history: number };
  ui: { options: Options; search_history: string[]; replace_history: string[] };
  can_undo: boolean;
  items: ItemRow[];
}

interface Bridge {
  startup(): Promise<Startup>;
  items(): Promise<ItemRow[]>;
  addPaths(paths: string[]): Promise<ItemRow[]>;
  preview(options: Options, unchecked: number[]): Promise<PreviewResult>;
  apply(options: Options, unchecked: number[]): Promise<RunResult>;
  undo(): Promise<RunResult>;
  remember(options: Options): Promise<void>;
  pickFiles(): Promise<string[]>;
  pickFolder(): Promise<string[]>;
  showWindow(): Promise<void>;
  setTitle(title: string): Promise<void>;
  setWindowTheme(theme: Theme): Promise<void>;
  onItemsChanged(cb: () => void): Promise<() => void>;
}

const asList = (p: string | string[] | null): string[] =>
  p === null ? [] : Array.isArray(p) ? p : [p];

const tauriBridge: Bridge = {
  startup: () => invoke("startup"),
  items: () => invoke("items"),
  addPaths: (paths) => invoke("add_paths", { paths }),
  preview: (options, unchecked) => invoke("preview", { options, unchecked }),
  apply: (options, unchecked) => invoke("apply", { options, unchecked }),
  undo: () => invoke("undo"),
  remember: (options) => invoke("remember", { options }),
  pickFiles: async () => asList(await openDialog({ multiple: true, directory: false })),
  pickFolder: async () => asList(await openDialog({ multiple: true, directory: true })),
  showWindow: async () => {
    const w = getCurrentWindow();
    await w.show();
    await w.setFocus();
  },
  setTitle: (title) => getCurrentWindow().setTitle(title),
  setWindowTheme: (theme) => getCurrentWindow().setTheme(theme === "system" ? null : theme),
  onItemsChanged: (cb) => listen("items-changed", () => cb()),
};

// ---------------------------------------------------------------------------
// Browser mock (development only; tree-shaken from production builds).

function mockBridge(): Bridge {
  const query = new URLSearchParams(location.search);
  let items: ItemRow[] = [
    { name: "رحلة الصيف", parent: "C:\\Users\\you\\Pictures", is_dir: true, depth: 0 },
    { name: "IMG_0001.JPG", parent: "C:\\Users\\you\\Pictures\\رحلة الصيف", is_dir: false, depth: 1 },
    { name: "IMG_0002.JPG", parent: "C:\\Users\\you\\Pictures\\رحلة الصيف", is_dir: false, depth: 1 },
    { name: "مُحَمَّد ٢٠٢٤.png", parent: "C:\\Users\\you\\Pictures\\رحلة الصيف", is_dir: false, depth: 1 },
    { name: "notes.txt", parent: "C:\\Users\\you\\Pictures\\رحلة الصيف", is_dir: false, depth: 1 },
    ...Array.from({ length: 300 }, (_, i) => ({
      name: `DSC_${String(i + 10).padStart(4, "0")}.jpg`,
      parent: "C:\\Users\\you\\Pictures\\رحلة الصيف",
      is_dir: false,
      depth: 1,
    })),
  ];
  const renameOne = (name: string, o: Options, index: number): string | null => {
    if (!o.search) return null;
    let re: RegExp;
    const flags = (o.case_sensitive ? "" : "i") + (o.match_all ? "g" : "") + "u";
    try {
      re = o.use_regex
        ? new RegExp(o.search, flags)
        : new RegExp(o.search.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), flags);
    } catch (e) {
      throw new Error(String(e));
    }
    if (!re.test(name)) return null;
    re.lastIndex = 0;
    const rep = o.replace.replace(/\$\{[^}]*\}/g, () => String(index + 1).padStart(3, "0"));
    let out = o.use_regex ? name.replace(re, rep) : name.replace(re, () => rep);
    if (o.text_case === "upper") out = out.toUpperCase();
    if (o.text_case === "lower") out = out.toLowerCase();
    return out === name ? null : out;
  };
  const ok = async () => {};
  return {
    startup: async () => ({
      language: query.get("lang") ?? "ar",
      theme: (query.get("theme") as Theme | null) ?? "system",
      prefs: { remember_last: true, max_history: 20 },
      ui: {
        options: { ...DEFAULT_OPTIONS, search: "IMG_", replace: "photo_${start=1,padding=3}" },
        search_history: ["IMG_", "DSC_"],
        replace_history: ["photo_${start=1,padding=3}"],
      },
      can_undo: true,
      items,
    }),
    items: async () => items,
    addPaths: async () => items,
    preview: async (o, unchecked) => {
      const off = new Set(unchecked);
      let index = 0;
      try {
        const rows: PreviewRow[] = items.map((it, i) => {
          const n = renameOne(it.name, o, index);
          if (n !== null && !off.has(i)) index++;
          if (n === null) return { new_name: null, status: "unchanged", conflict: null };
          if (off.has(i)) return { new_name: n, status: "unchecked", conflict: null };
          if (/[<>:"/\\|?*]/.test(n)) return { new_name: n, status: "conflict", conflict: "invalid_char" };
          return { new_name: n, status: "rename", conflict: null };
        });
        return {
          rows,
          error: null,
          renamable: rows.filter((r) => r.status === "rename").length,
          conflicts: rows.filter((r) => r.status === "conflict").length,
        };
      } catch (e) {
        return { rows: [], error: String(e), renamable: 0, conflicts: 0 };
      }
    },
    apply: async (o, unchecked) => {
      const off = new Set(unchecked);
      let n = 0;
      items = items.map((it, i) => {
        const nn = off.has(i) ? null : renameOne(it.name, o, n);
        if (nn === null) return it;
        n++;
        return { ...it, name: nn };
      });
      return { renamed: n, failed: [], can_undo: true };
    },
    undo: async () => ({ renamed: 0, failed: [], can_undo: false }),
    remember: ok,
    pickFiles: async () => [],
    pickFolder: async () => [],
    showWindow: ok,
    setTitle: async (t) => {
      document.title = t;
    },
    setWindowTheme: ok,
    onItemsChanged: async () => () => {},
  };
}

export const renameApi: Bridge = import.meta.env.DEV && !isTauri ? mockBridge() : tauriBridge;
