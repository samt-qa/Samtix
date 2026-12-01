// Bridge to the Quick Folders commands (apps/rename-ui/src/commands.rs,
// `qf_*`). Outside Tauri (`npm run dev`, then open /folders.html) a small
// mock answers so the page can be checked in a browser. The mock's parsing
// is a rough imitation; the real parser is samtix-rename-core `folders`.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { Theme } from "../api";

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface QfPrefs {
  enabled: boolean;
  series: boolean;
  templates: boolean;
  paste: boolean;
  copy_structure: boolean;
  open_after: boolean;
}

export interface Template {
  name: string;
  text: string;
}

export interface BuiltinTemplate {
  id: string;
  en: string;
  ar: string;
}

export type Problem =
  | "empty"
  | "invalid_char"
  | "reserved_name"
  | "dot_name"
  | "path_too_long"
  | "trailing_dot_space"
  | "parent_invalid"
  | "file_exists";

export interface FolderRow {
  name: string;
  depth: number;
  path: string;
  status: "create" | "exists" | "invalid";
  problem: Problem | null;
}

export interface FolderPreview {
  rows: FolderRow[];
  create: number;
  exists: number;
  invalid: number;
  error: { kind: "too_many"; limit: number } | null;
  target_ok: boolean;
}

export interface CreateResult {
  created: number;
  failed: { path: string; error: string }[];
  can_undo: boolean;
}

export interface UndoResult {
  removed: number;
  kept: number;
  can_undo: boolean;
}

export interface Structure {
  text: string;
  count: number;
  truncated: boolean;
}

export type Snippet =
  | "numbers"
  | "month_numbers"
  | "month_names"
  | "day_numbers"
  | "weekdays"
  | "years"
  | "today";

export interface QfStartup {
  language: string;
  theme: Theme;
  target: string | null;
  prefs: QfPrefs;
  templates: Template[];
  builtins: BuiltinTemplate[];
  can_undo: boolean;
}

interface Bridge {
  startup(): Promise<QfStartup>;
  prefs(): Promise<QfPrefs>;
  preview(target: string, text: string, series: boolean): Promise<FolderPreview>;
  create(target: string, text: string, series: boolean, openAfter: boolean): Promise<CreateResult>;
  undo(): Promise<UndoResult>;
  structure(source: string): Promise<Structure>;
  clipboardText(): Promise<string | null>;
  saveTemplates(templates: Template[]): Promise<Template[]>;
  snippet(kind: Snippet, arabic: boolean): Promise<string>;
  pickFolder(): Promise<string | null>;
  showWindow(): Promise<void>;
  setTitle(title: string): Promise<void>;
  setWindowTheme(theme: Theme): Promise<void>;
  onTarget(cb: (target: string) => void): Promise<() => void>;
}

const tauriBridge: Bridge = {
  startup: () => invoke("qf_startup"),
  prefs: () => invoke("qf_prefs"),
  preview: (target, text, series) => invoke("qf_preview", { target, text, series }),
  create: (target, text, series, openAfter) => invoke("qf_create", { target, text, series, openAfter }),
  undo: () => invoke("qf_undo"),
  structure: (source) => invoke("qf_structure", { source }),
  clipboardText: () => invoke("qf_clipboard_text"),
  saveTemplates: (templates) => invoke("qf_save_templates", { templates }),
  snippet: (kind, arabic) => invoke("qf_snippet", { kind, arabic }),
  pickFolder: async () => {
    const p = await openDialog({ multiple: false, directory: true });
    return typeof p === "string" ? p : null;
  },
  showWindow: async () => {
    const w = getCurrentWindow();
    await w.show();
    await w.setFocus();
  },
  setTitle: (title) => getCurrentWindow().setTitle(title),
  setWindowTheme: (theme) => getCurrentWindow().setTheme(theme === "system" ? null : theme),
  onTarget: (cb) => listen<string>("folders-target", (e) => cb(e.payload)),
};

// ---------------------------------------------------------------------------
// Browser mock (development only; tree-shaken from production builds).

/** Rough brace expansion: ranges and lists, cartesian. */
function mockExpand(s: string): string[] {
  const m = /\{([^{}]*)\}/.exec(s);
  if (!m) return [s];
  const body = m[1];
  let alts: string[] | null = null;
  const r = /^(-?\w+)\.\.(-?\w+)(?:\.\.(\d+))?$/.exec(body);
  if (r) {
    const [a, b, st] = [r[1], r[2], Number(r[3] ?? 1) || 1];
    if (/^-?\d+$/.test(a) && /^-?\d+$/.test(b)) {
      const w = /^0\d/.test(a) || /^0\d/.test(b) ? Math.max(a.length, b.length) : 0;
      const [x, y] = [Number(a), Number(b)];
      alts = [];
      for (let v = x; x <= y ? v <= y : v >= y; v += x <= y ? st : -st) alts.push(String(v).padStart(w, "0"));
    } else if (a.length === 1 && b.length === 1) {
      alts = [];
      const [x, y] = [a.charCodeAt(0), b.charCodeAt(0)];
      for (let v = x; x <= y ? v <= y : v >= y; v += x <= y ? st : -st) alts.push(String.fromCharCode(v));
    }
  } else if (body.includes(",")) {
    alts = body.split(",");
  }
  const pre = s.slice(0, m.index);
  const post = s.slice(m.index + m[0].length);
  if (!alts) return mockExpand(post).map((p) => pre + m[0] + p);
  const rests = mockExpand(post);
  return alts.flatMap((a) => rests.map((p) => pre + a + p));
}

interface MockNode {
  name: string;
  kids: MockNode[];
}

function mockParse(text: string, series: boolean): string[][] {
  const root: MockNode = { name: "", kids: [] };
  const insert = (path: string[]) => {
    let node = root;
    for (const seg of path) {
      let next = node.kids.find((k) => k.name.toLowerCase() === seg.toLowerCase());
      if (!next) {
        next = { name: seg, kids: [] };
        node.kids.push(next);
      }
      node = next;
    }
  };
  const stack: { w: number; paths: string[][] }[] = [];
  for (const line of text.split(/\r?\n/)) {
    const m = /^[ \t]*/.exec(line);
    const lead = m ? m[0] : "";
    const w = [...lead].reduce((n, c) => n + (c === "\t" ? 4 : 1), 0);
    const rest = line.slice(lead.length);
    if (!rest.trim()) continue;
    while (stack.length && stack[stack.length - 1].w >= w) stack.pop();
    const parents = stack.length ? stack[stack.length - 1].paths : [[]];
    const own = (series ? mockExpand(rest) : [rest])
      .map((e) => e.split(/[\\/\t]/).map((p) => p.trim()).filter(Boolean))
      .filter((s) => s.length);
    const produced: string[][] = [];
    for (const p of parents)
      for (const o of own) {
        const full = [...p, ...o];
        insert(full);
        produced.push(full);
      }
    stack.push({ w, paths: produced });
  }
  // Parents before children, siblings in first-seen order.
  const out: string[][] = [];
  const walk = (node: MockNode, prefix: string[]) => {
    for (const k of node.kids) {
      out.push([...prefix, k.name]);
      walk(k, [...prefix, k.name]);
    }
  };
  walk(root, []);
  return out;
}

function mockBridge(): Bridge {
  const query = new URLSearchParams(location.search);
  const existing = new Set(["مشروع", "مشروع\\صور"]);
  let templates: Template[] = [{ name: "مشروعي", text: "مشروع\n  صور\n  فيديو\n" }];
  let canUndo = true;
  const prefs: QfPrefs = {
    enabled: true,
    series: query.get("series") !== "0",
    templates: query.get("templates") !== "0",
    paste: query.get("paste") !== "0",
    copy_structure: query.get("copy") !== "0",
    open_after: true,
  };
  const preview = async (target: string, text: string, series: boolean): Promise<FolderPreview> => {
    const paths = mockParse(text, series && prefs.series);
    if (paths.length > 10000) {
      return { rows: [], create: 0, exists: 0, invalid: 0, error: { kind: "too_many", limit: 10000 }, target_ok: true };
    }
    const bad = new Set<string>();
    const rows: FolderRow[] = paths.map((p) => {
      const path = p.join("\\");
      const name = p[p.length - 1];
      const parent = p.slice(0, -1).join("\\");
      let problem: Problem | null = null;
      if (parent && bad.has(parent)) problem = "parent_invalid";
      else if (/[<>:"|?*]/.test(name)) problem = "invalid_char";
      else if (/^(con|prn|aux|nul|com\d|lpt\d)$/i.test(name)) problem = "reserved_name";
      else if (/[. ]$/.test(name)) problem = "trailing_dot_space";
      if (problem) bad.add(path);
      const status = problem ? "invalid" : existing.has(path) ? "exists" : "create";
      return { name, depth: p.length - 1, path, status, problem };
    });
    return {
      rows,
      create: rows.filter((r) => r.status === "create").length,
      exists: rows.filter((r) => r.status === "exists").length,
      invalid: rows.filter((r) => r.status === "invalid").length,
      error: null,
      target_ok: target !== "" && !target.includes("missing"),
    };
  };
  const ok = async () => {};
  return {
    startup: async () => ({
      language: query.get("lang") ?? "ar",
      theme: (query.get("theme") as Theme | null) ?? "system",
      target: query.get("target") ?? "C:\\Users\\you\\Documents\\مشاريع",
      prefs,
      templates,
      builtins: [
        { id: "design", en: "Design project\n  Brief\n  Assets\n    Fonts\n  Exports\n", ar: "مشروع تصميم\n  المتطلبات\n  الموارد\n    الخطوط\n  التصدير\n" },
        { id: "course", en: "Course\n  Unit {1..6}\n    Lessons\n", ar: "المقرر\n  الوحدة {1..6}\n    الدروس\n" },
        { id: "year", en: "Archive\n  {01..12}\n", ar: "الأرشيف\n  {01..12}\n" },
        { id: "clients", en: "Clients\n  {Client A,Client B}\n", ar: "العملاء\n  {عميل أ,عميل ب}\n" },
      ],
      can_undo: canUndo,
    }),
    prefs: async () => prefs,
    preview,
    create: async (target, text, series) => {
      const p = await preview(target, text, series);
      for (const r of p.rows) if (r.status === "create") existing.add(r.path);
      canUndo = p.create > 0;
      return { created: p.create, failed: [], can_undo: canUndo };
    },
    undo: async () => {
      canUndo = false;
      return { removed: 3, kept: 1, can_undo: false };
    },
    structure: async () => ({ text: "أرشيف\n  2025\n    صور\n  2026\nعقود\n", count: 5, truncated: false }),
    clipboardText: async () => "سنة\tشهر\tأسبوع 1\n\t\tأسبوع 2\nأخرى",
    saveTemplates: async (list) => {
      templates = list;
      return list;
    },
    snippet: async (kind, arabic) =>
      ({
        numbers: "{1..10}",
        month_numbers: "{01..12}",
        month_names: arabic ? "{01 يناير,02 فبراير,03 مارس}" : "{01 January,02 February,03 March}",
        day_numbers: "{01..31}",
        weekdays: arabic ? "{01 السبت,02 الأحد}" : "{01 Saturday,02 Sunday}",
        years: "{2026..2028}",
        today: "2026-12-01",
      })[kind],
    pickFolder: async () => "C:\\Users\\you\\Desktop",
    showWindow: ok,
    setTitle: async (t) => {
      document.title = t;
    },
    setWindowTheme: ok,
    onTarget: async () => () => {},
  };
}

export const foldersApi: Bridge = import.meta.env.DEV && !isTauri ? mockBridge() : tauriBridge;
