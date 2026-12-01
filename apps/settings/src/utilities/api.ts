// Bridge to the utility windows' Rust side (apps/utilities-ui/src/*.rs).
// Outside Tauri (`npm run dev`, then open /diskmap.html, /ports.html or
// /timers.html) a mock answers with sample data so layouts can be checked
// in a browser. `?lang=en&theme=dark` presets the mock.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { Theme } from "../api";

const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface Common {
  language: string;
  theme: Theme;
}

// ----- disk map -------------------------------------------------------------

export type NodeKind = "dir" | "file" | "others";

export interface NodeView {
  id: number;
  name: string;
  kind: NodeKind;
  size: number;
  files: number;
  dirs: number;
  has_children: boolean;
  error: boolean;
}

export interface TreeView extends NodeView {
  children: TreeView[];
  rest: number;
}

export interface Drive {
  path: string;
  label: string;
  total: number;
  free: number;
  removable: boolean;
}

export interface Progress {
  files: number;
  dirs: number;
  bytes: number;
  errors: number;
  elapsed_ms: number;
}

export interface Done extends Progress {
  root: string;
  cancelled: boolean;
}

export interface DmView {
  tree: TreeView;
  path: string;
  ancestors: NodeView[];
}

export interface FileRow {
  path: string;
  name: string;
  size: number;
  dir: number;
}

export interface DirRow extends NodeView {
  path: string;
}

export interface ExtRow {
  ext: string;
  size: number;
  files: number;
}

export interface Lists {
  files: FileRow[];
  dirs: DirRow[];
  extensions: ExtRow[];
}

export interface DmStartup extends Common {
  settings: Record<string, unknown>;
  initial_path: string | null;
  drives: Drive[];
}

/** A node of the tree, or a file of the "largest files" list. */
export type Target = { node: number } | { dir: number; name: string };

export type RecycleResult =
  | { status: "done"; root: NodeView }
  | { status: "cancelled" }
  | { status: "failed"; error: string };

// ----- ports ------------------------------------------------------------------

export type Protocol = "tcp" | "udp";
export type Risk = "normal" | "system" | "critical";
export type SortKey = "local_port" | "protocol" | "process" | "pid" | "remote" | "state";

export interface PortRow {
  protocol: Protocol;
  ipv6: boolean;
  local: string;
  local_port: number;
  remote: string;
  remote_port: number | null;
  state: string | null;
  listening: boolean;
  pid: number;
  process: string;
  exe: string;
  risk: Risk;
}

export interface PortFilter {
  query: string;
  tcp: boolean;
  udp: boolean;
  listening_only: boolean;
}

export interface Listing {
  rows: PortRow[];
  total: number;
}

export type KillResult =
  | { status: "ended" }
  | { status: "access_denied"; elevated: boolean }
  | { status: "not_found" }
  | { status: "refused" }
  | { status: "failed"; error: string };

export interface PiStartup extends Common {
  settings: Record<string, unknown>;
  elevated: boolean;
}

// ----- timers -----------------------------------------------------------------

export type Mode = "countdown" | "stopwatch" | "pomodoro";
export type Phase = "work" | "short_break" | "long_break";

export interface Snapshot {
  mode: Mode;
  phase: Phase;
  running: boolean;
  finished: boolean;
  display: string;
  progress: number;
  value_ms: number;
  completed_work: number;
  cycles: number;
}

export type TimerCommand =
  | { kind: "countdown"; ms: number }
  | { kind: "stopwatch" }
  | { kind: "pomodoro" }
  | { kind: "toggle" }
  | { kind: "reset" }
  | { kind: "skip" }
  | { kind: "add"; ms: number };

export interface WindowMode {
  compact: boolean;
  click_through: boolean;
}

export interface TmStartup extends Common, WindowMode {
  settings: Record<string, unknown>;
  snapshot: Snapshot;
}

export type TimerEvent =
  | { kind: "finished" }
  | { kind: "phase_changed"; from: Phase; to: Phase; auto_started: boolean };

// ----- bridge -----------------------------------------------------------------

interface Bridge {
  showWindow(): Promise<void>;
  setTitle(title: string): Promise<void>;
  setWindowTheme(theme: Theme): Promise<void>;
  close(): Promise<void>;
  startDragging(): Promise<void>;
  pickFolder(): Promise<string | null>;

  dmStartup(): Promise<DmStartup>;
  dmDrives(): Promise<Drive[]>;
  dmScan(path: string): Promise<void>;
  dmCancel(): Promise<void>;
  dmView(node: number, depth: number): Promise<DmView>;
  dmLists(): Promise<Lists>;
  dmReveal(target: Target): Promise<void>;
  dmRecycle(target: Target): Promise<RecycleResult>;
  onDmProgress(cb: (p: Progress) => void): Promise<() => void>;
  onDmDone(cb: (d: Done) => void): Promise<() => void>;
  onDmOpenPath(cb: (path: string) => void): Promise<() => void>;

  piStartup(): Promise<PiStartup>;
  piList(filter: PortFilter, sort: SortKey, descending: boolean): Promise<Listing>;
  piKill(pid: number, name: string): Promise<KillResult>;
  piRestartElevated(): Promise<boolean>;

  tmStartup(): Promise<TmStartup>;
  tmCommand(cmd: TimerCommand): Promise<Snapshot>;
  tmParse(input: string): Promise<number | null>;
  tmSetCompact(on: boolean): Promise<WindowMode>;
  tmSetClickThrough(on: boolean): Promise<WindowMode>;
  onTmState(cb: (s: Snapshot) => void): Promise<() => void>;
  onTmEvent(cb: (e: TimerEvent) => void): Promise<() => void>;
  onTmMode(cb: (m: WindowMode) => void): Promise<() => void>;
}

const on =
  <T>(event: string) =>
  (cb: (v: T) => void) =>
    listen<T>(event, (e) => cb(e.payload));

const tauriBridge: Bridge = {
  showWindow: () => invoke("show_window"),
  setTitle: (title) => getCurrentWindow().setTitle(title),
  setWindowTheme: (theme) => getCurrentWindow().setTheme(theme === "system" ? null : theme),
  close: () => getCurrentWindow().close(),
  startDragging: () => getCurrentWindow().startDragging(),
  pickFolder: async () => {
    const p = await openDialog({ directory: true, multiple: false });
    return typeof p === "string" ? p : null;
  },

  dmStartup: () => invoke("dm_startup"),
  dmDrives: () => invoke("dm_drives"),
  dmScan: (path) => invoke("dm_scan", { path }),
  dmCancel: () => invoke("dm_cancel"),
  dmView: (node, depth) => invoke("dm_view", { node, depth }),
  dmLists: () => invoke("dm_lists"),
  dmReveal: (target) => invoke("dm_reveal", { target }),
  dmRecycle: (target) => invoke("dm_recycle", { target }),
  onDmProgress: on<Progress>("dm-progress"),
  onDmDone: on<Done>("dm-done"),
  onDmOpenPath: on<string>("dm-open-path"),

  piStartup: () => invoke("pi_startup"),
  piList: (filter, sort, descending) => invoke("pi_list", { filter, sort, descending }),
  piKill: (pid, name) => invoke("pi_kill", { pid, name }),
  piRestartElevated: () => invoke("pi_restart_elevated"),

  tmStartup: () => invoke("tm_startup"),
  tmCommand: (cmd) => invoke("tm_command", { cmd }),
  tmParse: (input) => invoke("tm_parse", { input }),
  tmSetCompact: (on) => invoke("tm_set_compact", { on }),
  tmSetClickThrough: (on) => invoke("tm_set_click_through", { on }),
  onTmState: on<Snapshot>("tm-state"),
  onTmEvent: on<TimerEvent>("tm-event"),
  onTmMode: on<WindowMode>("tm-mode"),
};

// ---------------------------------------------------------------------------
// Browser mock (development only; tree-shaken from production builds).

function mockBridge(): Bridge {
  const query = new URLSearchParams(location.search);
  const common = (): Common => ({
    language: query.get("lang") ?? "ar",
    theme: (query.get("theme") as Theme | null) ?? "system",
  });
  const noop = async () => {};
  const unlisten = async () => () => {};
  const listeners = { progress: [] as ((p: Progress) => void)[], done: [] as ((d: Done) => void)[] };

  // A sample tree: id → node with children.
  let next = 0;
  const nodes = new Map<number, TreeView & { parent: number | null; path: string }>();
  const add = (parent: number | null, name: string, kind: NodeKind, size = 0) => {
    const id = next++;
    const p = parent === null ? undefined : nodes.get(parent);
    const n = {
      id,
      name,
      kind,
      size,
      files: kind === "dir" ? 0 : 1,
      dirs: 0,
      has_children: false,
      error: false,
      children: [],
      rest: 0,
      parent,
      path: p ? `${p.path}\\${name}` : name,
    };
    nodes.set(id, n);
    if (p) {
      p.children.push(n);
      p.has_children = true;
    }
    return id;
  };
  const GB = 1024 ** 3;
  const MB = 1024 ** 2;
  const root = add(null, "D:\\", "dir");
  const media = add(root, "Media", "dir");
  const movies = add(media, "أفلام", "dir");
  [4.2, 3.1, 2.4, 1.9, 1.1].forEach((g, i) => add(movies, `film-${i + 1}.mkv`, "file", g * GB));
  const photos = add(media, "Photos 2025", "dir");
  for (let i = 0; i < 14; i++) add(photos, `IMG_${4000 + i}.HEIC`, "file", (3 + (i % 5)) * MB * 40);
  const proj = add(root, "Projects", "dir");
  const nm = add(proj, "node_modules", "dir");
  for (let i = 0; i < 9; i++) add(nm, `pkg-${i}`, "dir");
  [...nodes.values()].filter((n) => n.parent === nm).forEach((n, i) => add(n.id, "index.js", "file", (9 - i) * 22 * MB));
  const target = add(proj, "target", "dir");
  add(target, "debug", "dir");
  add(nodes.get(target)!.children[0].id, "samtix.pdb", "file", 1.6 * GB);
  add(root, "backup.iso", "file", 6.4 * GB);
  add(root, "", "others", 420 * MB);
  const finish = (n: TreeView): void => {
    n.children.forEach(finish);
    if (n.kind === "dir") {
      n.size = n.children.reduce((s, c) => s + c.size, 0);
      n.files = n.children.reduce((s, c) => s + c.files, 0);
      n.dirs = n.children.reduce((s, c) => s + (c.kind === "dir" ? 1 + c.dirs : 0), 0);
    }
    n.children.sort((a, b) => b.size - a.size);
  };
  finish(nodes.get(root)!);
  const view = (id: number, depth: number): TreeView => {
    const n = nodes.get(id)!;
    return { ...n, children: depth > 0 ? n.children.map((c) => view(c.id, depth - 1)) : [], rest: 0 };
  };
  const ancestors = (id: number): NodeView[] => {
    const out: NodeView[] = [];
    for (let c: number | null = id; c !== null; c = nodes.get(c)!.parent) out.unshift(nodes.get(c)!);
    return out;
  };
  const all = [...nodes.values()];

  const ports: PortRow[] = [
    ["tcp", "127.0.0.1", 3000, "", null, "listen", 18244, "node.exe", "C:\\Program Files\\nodejs\\node.exe", "normal"],
    ["tcp", "*", 5432, "", null, "listen", 6120, "postgres.exe", "C:\\Program Files\\PostgreSQL\\16\\bin\\postgres.exe", "normal"],
    ["tcp", "*", 135, "", null, "listen", 1204, "svchost.exe", "C:\\Windows\\System32\\svchost.exe", "system"],
    ["tcp", "*", 445, "", null, "listen", 4, "System", "", "critical"],
    ["tcp", "192.168.1.20", 52114, "140.82.112.25", 443, "established", 9920, "Code.exe", "C:\\Users\\you\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe", "normal"],
    ["udp", "*", 5353, "", null, null, 2280, "svchost.exe", "C:\\Windows\\System32\\svchost.exe", "system"],
    ["tcp", "[::1]", 8080, "", null, "listen", 7400, "python.exe", "C:\\Python313\\python.exe", "normal"],
  ].map(([protocol, local, local_port, remote, remote_port, state, pid, process, exe, risk]) => ({
    protocol: protocol as Protocol,
    ipv6: String(local).startsWith("["),
    local: `${local}:${local_port}`,
    local_port: local_port as number,
    remote: remote ? `${remote}:${remote_port}` : "",
    remote_port: remote_port as number | null,
    state: state as string | null,
    listening: state === "listen" || protocol === "udp",
    pid: pid as number,
    process: process as string,
    exe: exe as string,
    risk: risk as Risk,
  }));

  let timer: Snapshot = {
    mode: "countdown",
    phase: "work",
    running: false,
    finished: false,
    display: "05:00",
    progress: 0,
    value_ms: 300000,
    completed_work: 0,
    cycles: 4,
  };
  const clock = (ms: number) => {
    const s = Math.ceil(ms / 1000);
    return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
  };
  let mode: WindowMode = { compact: false, click_through: false };

  return {
    showWindow: noop,
    setTitle: async (t) => {
      document.title = t;
    },
    setWindowTheme: noop,
    close: noop,
    startDragging: noop,
    pickFolder: async () => "D:\\",

    dmStartup: async () => ({
      ...common(),
      settings: { chart: query.get("chart") ?? "treemap" },
      initial_path: query.get("path"),
      drives: [
        { path: "C:\\", label: "Windows", total: 512 * GB, free: 88 * GB, removable: false },
        { path: "D:\\", label: "بيانات", total: 1863 * GB, free: 1210 * GB, removable: false },
        { path: "E:\\", label: "USB", total: 64 * GB, free: 40 * GB, removable: true },
      ],
    }),
    dmDrives: async () => [],
    dmScan: async () => {
      let t = 0;
      const total = nodes.get(root)!;
      const tick = setInterval(() => {
        t += 1;
        const f = Math.min(1, t / 10);
        listeners.progress.forEach((cb) =>
          cb({ files: Math.round(total.files * f * 90), dirs: Math.round(40 * f), bytes: total.size * f, errors: 0, elapsed_ms: t * 150 }),
        );
        if (f >= 1) {
          clearInterval(tick);
          listeners.done.forEach((cb) =>
            cb({ root: "D:\\", cancelled: false, files: total.files, dirs: total.dirs, bytes: total.size, errors: 1, elapsed_ms: 1500 }),
          );
        }
      }, 150);
    },
    dmCancel: noop,
    dmView: async (node, depth) => ({ tree: view(node, depth), path: nodes.get(node)!.path, ancestors: ancestors(node) }),
    dmLists: async () => ({
      files: all
        .filter((n) => n.kind === "file")
        .sort((a, b) => b.size - a.size)
        .slice(0, 50)
        .map((n) => ({ path: n.path, name: n.name, size: n.size, dir: n.parent ?? 0 })),
      dirs: all
        .filter((n) => n.kind === "dir" && n.id !== root)
        .sort((a, b) => b.size - a.size)
        .map((n) => ({ ...n, path: n.path })),
      extensions: [
        { ext: "mkv", size: 12.7 * GB, files: 5 },
        { ext: "iso", size: 6.4 * GB, files: 1 },
        { ext: "pdb", size: 1.6 * GB, files: 1 },
        { ext: "js", size: 990 * MB, files: 9 },
        { ext: "heic", size: 2.6 * GB, files: 14 },
        { ext: "", size: 12 * MB, files: 3 },
      ],
    }),
    dmReveal: noop,
    dmRecycle: async () => ({ status: "done", root: nodes.get(root)! }),
    onDmProgress: async (cb) => {
      listeners.progress.push(cb);
      return () => {};
    },
    onDmDone: async (cb) => {
      listeners.done.push(cb);
      return () => {};
    },
    onDmOpenPath: unlisten,

    piStartup: async () => ({
      ...common(),
      settings: { auto_refresh: true, refresh_seconds: 3, show_tcp: true, show_udp: true, listening_only: false },
      elevated: false,
    }),
    piList: async (filter) => {
      const q = filter.query.trim().replace(/^:/, "");
      const rows = ports.filter(
        (r) =>
          (r.protocol === "tcp" ? filter.tcp : filter.udp) &&
          (!filter.listening_only || r.listening) &&
          (!q ||
            String(r.local_port) === q ||
            r.remote_port === Number(q) ||
            r.process.toLowerCase().includes(q.toLowerCase()) ||
            String(r.pid) === q),
      );
      return { rows, total: ports.length };
    },
    piKill: async (pid) => (pid === 6120 ? { status: "access_denied", elevated: false } : { status: "ended" }),
    piRestartElevated: async () => false,

    tmStartup: async () => ({
      ...common(),
      ...mode,
      settings: { presets: [1, 5, 10, 15, 25, 45], digits: "auto", click_through: true },
      snapshot: timer,
    }),
    tmCommand: async (cmd) => {
      if (cmd.kind === "countdown") timer = { ...timer, mode: "countdown", running: true, value_ms: cmd.ms, display: clock(cmd.ms) };
      if (cmd.kind === "stopwatch") timer = { ...timer, mode: "stopwatch", running: true, value_ms: 0, display: "00:00" };
      if (cmd.kind === "pomodoro") timer = { ...timer, mode: "pomodoro", phase: "work", running: true, value_ms: 1500000, display: "25:00" };
      if (cmd.kind === "toggle") timer = { ...timer, running: !timer.running };
      if (cmd.kind === "reset") timer = { ...timer, running: false };
      return timer;
    },
    tmParse: async (input) => {
      const n = Number(input.replace(/[\u0660-\u0669]/g, (d) => String(d.charCodeAt(0) - 0x0660)));
      return Number.isFinite(n) && n > 0 ? n * 60000 : null;
    },
    tmSetCompact: async (c) => (mode = { compact: c, click_through: c && mode.click_through }),
    tmSetClickThrough: async (c) => (mode = { ...mode, click_through: c && mode.compact }),
    onTmState: unlisten,
    onTmEvent: unlisten,
    onTmMode: unlisten,
  };
}

export const utilApi: Bridge = import.meta.env.DEV && !isTauri ? mockBridge() : tauriBridge;
