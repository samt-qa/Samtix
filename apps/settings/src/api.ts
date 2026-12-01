// Bridge to the Rust side (src-tauri/src/commands.rs). Outside Tauri (plain
// `npm run dev` in a browser) a small in-memory mock answers instead, so the
// UI can be developed and checked without building the app.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";

export type Theme = "system" | "light" | "dark";
export type Lang = "ar" | "en";
export type ModuleId = "color_picker" | "always_on_top" | "rename" | "clipboard";
export type Settings = Record<string, unknown>;

export interface GeneralSettings {
  version: number;
  language: string;
  theme: Theme;
  run_at_startup: boolean;
  run_elevated: boolean;
  modules: Record<string, boolean>;
}

export interface ModuleState {
  id: ModuleId;
  supported: boolean;
  settings: Settings;
  defaults: Settings;
}

export interface RunnerInfo {
  pid: number;
  elevated: boolean;
  language: string;
  active_modules: string[];
  hotkey_conflicts: Record<string, string[]>;
}

export interface RuntimeState {
  runner_running: boolean;
  runner: RunnerInfo | null;
}

export interface AppState {
  general: GeneralSettings;
  modules: ModuleState[];
  runtime: RuntimeState;
  os: "windows" | "linux" | "macos";
  version: string;
  config_dir: string;
  repository_url: string;
  releases_api_url: string;
  initial_page: string | null;
}

/** One remembered color (`crates/modules/color-picker/src/history.rs`). */
export interface HistoryEntry {
  color: string;
  pinned: boolean;
}

export type HistoryAction = "add" | "pin" | "unpin" | "delete" | "clear";

/** `samtix_module_color_picker::ColorInfo`. */
export interface ColorInfo {
  hex: string;
  rgb: [number, number, number];
  hsl: [number, number, number];
  name_id: string;
  formats: { name: string; value: string }[];
  lighter: string[];
  darker: string[];
  dark_text: boolean;
}

/** `samtix_module_clipboard::sync::pair::PairState`. */
export type PairState =
  | { state: "waiting"; code: string; attempts_left: number }
  | { state: "paired"; name: string }
  | { state: "failed"; reason: string }
  | { state: "expired" }
  | { state: "cancelled" };

/** A PC paired for clipboard sync. */
export interface SyncDevice {
  id: string;
  name: string;
  paired_at: number;
}

export interface SyncDevices {
  this_device: string;
  devices: SyncDevice[];
}

export type HotkeyCheck =
  | { status: "invalid" }
  | { status: "free" | "taken" | "unknown"; hotkey: string };

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

interface Bridge {
  loadState(): Promise<AppState>;
  loadRuntime(): Promise<RuntimeState>;
  saveGeneral(general: GeneralSettings): Promise<void>;
  saveModule(id: ModuleId, settings: Settings): Promise<void>;
  checkHotkey(hotkey: string): Promise<HotkeyCheck>;
  openConfigDir(): Promise<void>;
  exportSettings(path: string): Promise<void>;
  importSettings(path: string): Promise<AppState>;
  startRunner(): Promise<void>;
  pickSavePath(filterName: string): Promise<string | null>;
  pickOpenPath(filterName: string): Promise<string | null>;
  openUrl(url: string): Promise<void>;
  showWindow(): Promise<void>;
  setTitle(title: string): Promise<void>;
  setWindowTheme(theme: Theme): Promise<void>;
  onNavigate(cb: (page: string) => void): Promise<() => void>;
  colorHistory(): Promise<HistoryEntry[]>;
  colorHistoryEdit(action: HistoryAction, color?: string): Promise<HistoryEntry[]>;
  colorInfo(color: string, lang: Lang): Promise<ColorInfo>;
  colorFromHsl(h: number, s: number, l: number): Promise<string>;
  colorPreview(template: string, color: string): Promise<string>;
  copyText(text: string): Promise<void>;
  clipboardDevices(): Promise<SyncDevices>;
  clipboardUnpair(id: string): Promise<boolean>;
  clipboardPairHost(): Promise<PairState>;
  clipboardPairStatus(): Promise<PairState>;
  clipboardPairCancel(): Promise<void>;
  clipboardPairJoin(code: string): Promise<string>;
}

const jsonFilter = (name: string) => [{ name, extensions: ["json"] }];

const tauriBridge: Bridge = {
  loadState: () => invoke("load_state"),
  loadRuntime: () => invoke("load_runtime"),
  saveGeneral: (general) => invoke("save_general", { general }),
  saveModule: (id, settings) => invoke("save_module", { id, settings }),
  checkHotkey: (hotkey) => invoke("check_hotkey", { hotkey }),
  openConfigDir: () => invoke("open_config_dir"),
  exportSettings: (path) => invoke("export_settings", { path }),
  importSettings: (path) => invoke("import_settings", { path }),
  startRunner: () => invoke("start_runner"),
  pickSavePath: (name) =>
    saveDialog({ defaultPath: "samtix-settings.json", filters: jsonFilter(name) }),
  pickOpenPath: async (name) => {
    const p = await openDialog({ multiple: false, directory: false, filters: jsonFilter(name) });
    return typeof p === "string" ? p : null;
  },
  openUrl: (url) => openUrl(url),
  showWindow: async () => {
    const w = getCurrentWindow();
    await w.show();
    await w.setFocus();
  },
  setTitle: (title) => getCurrentWindow().setTitle(title),
  setWindowTheme: (theme) => getCurrentWindow().setTheme(theme === "system" ? null : theme),
  onNavigate: (cb) => listen<string>("navigate", (e) => cb(e.payload)),
  colorHistory: () => invoke("color_history"),
  colorHistoryEdit: (action, color) => invoke("color_history_edit", { action, color: color ?? null }),
  colorInfo: (color, lang) => invoke("color_info", { color, lang }),
  colorFromHsl: (h, s, l) => invoke("color_from_hsl", { h, s, l }),
  colorPreview: (template, color) => invoke("color_preview", { template, color }),
  copyText: (text) => invoke("copy_text", { text }),
  clipboardDevices: () => invoke("clipboard_devices"),
  clipboardUnpair: (id) => invoke("clipboard_unpair", { id }),
  clipboardPairHost: () => invoke("clipboard_pair_host"),
  clipboardPairStatus: () => invoke("clipboard_pair_status"),
  clipboardPairCancel: () => invoke("clipboard_pair_cancel"),
  clipboardPairJoin: (code) => invoke("clipboard_pair_join", { code }),
};

// ---------------------------------------------------------------------------
// Browser mock (development only; tree-shaken from production builds).

function mockBridge(): Bridge {
  const defaults: Record<ModuleId, Settings> = {
    color_picker: {
      hotkey: "Win+Shift+C",
      click_action: "copy",
      default_format: "HEX",
      formats: ["HEX", "RGB", "HSL", "HSV", "HSB", "HSI", "HWB", "CMYK", "CIELAB", "CIEXYZ", "Oklab", "Oklch", "NCol", "Decimal", "VEC4", "BGR", "HEX Int"].map(
        (name, i) => ({ name, enabled: i < 3 }),
      ),
      custom_formats: [],
      history_length: 20,
      show_color_name: true,
    },
    always_on_top: {
      hotkey: "Win+Ctrl+T",
      frame_enabled: true,
      frame_color_mode: "theme",
      frame_color: "#8A1538",
      frame_thickness: 4,
      frame_opacity: 100,
      rounded_corners: true,
      sound: false,
      excluded_apps: [],
      disable_in_game_mode: true,
    },
    rename: { context_menu: true, remember_last: true, max_history: 20 },
    // Mirrors `samtix_clipboard_core::config::default_settings()`.
    clipboard: {
      hotkey: "Win+Alt+V",
      history_enabled: true,
      max_items: 50,
      keep_days: 30,
      persist: false,
      store_rich_text: true,
      store_images: true,
      store_files: true,
      max_image_mb: 8,
      excluded_apps: ["KeePass.exe", "KeePassXC.exe", "1Password.exe", "Bitwarden.exe", "Dashlane.exe", "NordPass.exe", "LastPass.exe", "Enpass.exe"],
      stack_enabled: true,
      stack_hotkey: "Win+Alt+C",
      stack_order: "fifo",
      sync_enabled: false,
      sync_images: false,
      sync_files: false,
      device_name: "",
    },
  };
  const key = "samtix-settings-mock";
  const stored = localStorage.getItem(key);
  const data: { general: GeneralSettings; modules: Record<string, Settings> } = stored
    ? JSON.parse(stored)
    : {
        general: {
          version: 1,
          language: "ar",
          theme: "system",
          run_at_startup: false,
          run_elevated: false,
          modules: {},
        },
        modules: {},
      };
  const persist = () => localStorage.setItem(key, JSON.stringify(data));
  // `?lang=en&theme=dark` presets the mock (used for README screenshots).
  const query = new URLSearchParams(location.search);
  const qLang = query.get("lang");
  const qTheme = query.get("theme");
  if (qLang) data.general.language = qLang;
  if (qTheme === "light" || qTheme === "dark" || qTheme === "system") data.general.theme = qTheme;
  const runtime = (): RuntimeState => ({
    runner_running: true,
    runner: {
      pid: 1,
      elevated: false,
      language: data.general.language,
      active_modules: [],
      // Mirrors a real case: PowerToys already owns Win+Shift+C.
      hotkey_conflicts:
        (data.modules.color_picker?.hotkey ?? "Win+Shift+C") === "Win+Shift+C"
          ? { color_picker: ["Win+Shift+C"] }
          : {},
    },
  });
  const state = (): AppState => ({
    general: structuredClone(data.general),
    modules: (Object.keys(defaults) as ModuleId[]).map((id) => ({
      id,
      supported: true,
      settings: { ...defaults[id], ...(data.modules[id] ?? {}) },
      defaults: defaults[id],
    })),
    runtime: runtime(),
    os: "windows",
    version: "0.1.0",
    config_dir: "C:\\Users\\you\\AppData\\Roaming\\Samt\\Samtix",
    repository_url: "https://github.com/samt-qa/Samtix",
    releases_api_url: "https://api.github.com/repos/samt-qa/Samtix/releases/latest",
    initial_page: new URLSearchParams(location.search).get("page"),
  });
  const ok = async () => {};
  return {
    loadState: async () => state(),
    loadRuntime: async () => runtime(),
    saveGeneral: async (g) => {
      data.general = structuredClone(g);
      persist();
    },
    saveModule: async (id, s) => {
      data.modules[id] = structuredClone(s);
      persist();
    },
    checkHotkey: async (hotkey) => {
      const parts = hotkey.split("+");
      if (parts.length < 2) return { status: "invalid" };
      // Pretend Ctrl+Alt+Delete style system combos are taken.
      return { status: hotkey === "Ctrl+Alt+Delete" ? "taken" : "free", hotkey };
    },
    openConfigDir: ok,
    exportSettings: ok,
    importSettings: async () => state(),
    startRunner: ok,
    pickSavePath: async () => null,
    pickOpenPath: async () => null,
    openUrl: async (url) => {
      window.open(url, "_blank", "noopener");
    },
    showWindow: ok,
    setTitle: async (t) => {
      document.title = t;
    },
    setWindowTheme: ok,
    onNavigate: async () => () => {},
    // Rough stand-ins for the Rust conversions, enough to lay the editor out.
    colorHistory: async () => history,
    colorHistoryEdit: async (action, color) => {
      const c = color?.toUpperCase();
      if (action === "add" && c) history = [{ color: c, pinned: false }, ...history.filter((e) => e.color !== c)];
      if (action === "pin" || action === "unpin")
        history = history.map((e) => (e.color === c ? { ...e, pinned: action === "pin" } : e));
      if (action === "delete") history = history.filter((e) => e.color !== c);
      if (action === "clear") history = history.filter((e) => e.pinned);
      return history;
    },
    colorInfo: async (color) => mockColorInfo(color),
    colorFromHsl: async (h, s, l) => mockHsl(h, s / 100, l / 100),
    colorPreview: async (template, color) => {
      const [r, g, b] = mockRgb(color);
      return template.replace("%Re", String(r)).replace("%Gr", String(g)).replace("%Bl", String(b));
    },
    copyText: async (text) => navigator.clipboard?.writeText(text),
    clipboardDevices: async () => ({ this_device: "DESKTOP-SAMT", devices: mockDevices }),
    clipboardUnpair: async (id) => {
      const before = mockDevices.length;
      mockDevices = mockDevices.filter((d) => d.id !== id);
      return mockDevices.length !== before;
    },
    clipboardPairHost: async () => (mockPair = { state: "waiting", code: "482913", attempts_left: 3 }),
    clipboardPairStatus: async () => mockPair,
    clipboardPairCancel: async () => {
      mockPair = { state: "cancelled" };
    },
    clipboardPairJoin: async (code) => {
      if (code.replace(/\D/g, "").length !== 6) throw "wrong pairing code";
      mockDevices = [...mockDevices, { id: "a1b2c3d4e5f60718", name: "LAPTOP", paired_at: Date.now() }];
      return "LAPTOP";
    },
  };
}

let mockDevices: SyncDevice[] = [{ id: "0f1e2d3c4b5a6978", name: "Office PC", paired_at: Date.now() - 86_400_000 }];
let mockPair: PairState = { state: "cancelled" };

let history: HistoryEntry[] = [
  { color: "#8A1538", pinned: true },
  { color: "#D4B465", pinned: false },
  { color: "#1E90FF", pinned: false },
];

function mockRgb(hex: string): [number, number, number] {
  const n = parseInt(hex.replace("#", ""), 16) || 0;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function mockHex(r: number, g: number, b: number): string {
  return "#" + [r, g, b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("").toUpperCase();
}

function mockHsl(h: number, s: number, l: number): string {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1));
  return mockHex(f(0) * 255, f(8) * 255, f(4) * 255);
}

function mockColorInfo(color: string): ColorInfo {
  const [r, g, b] = mockRgb(color);
  const max = Math.max(r, g, b) / 255;
  const min = Math.min(r, g, b) / 255;
  const l = (max + min) / 2;
  const d = max - min;
  const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
  let h = 0;
  if (d !== 0) {
    if (max === r / 255) h = 60 * (((g - b) / 255 / d) % 6);
    else if (max === g / 255) h = 60 * ((b - r) / 255 / d + 2);
    else h = 60 * ((r - g) / 255 / d + 4);
  }
  h = (h + 360) % 360;
  const hex = mockHex(r, g, b);
  const step = (t: number) => mockHsl(h, s, l + (t > 0 ? (1 - l) * t : l * t));
  return {
    hex,
    rgb: [r, g, b],
    hsl: [Math.round(h), Math.round(s * 100), Math.round(l * 100)],
    name_id: "color-burgundy",
    formats: [
      { name: "HEX", value: hex },
      { name: "RGB", value: `rgb(${r}, ${g}, ${b})` },
      { name: "HSL", value: `hsl(${Math.round(h)}, ${Math.round(s * 100)}%, ${Math.round(l * 100)}%)` },
    ],
    lighter: [0.25, 0.5, 0.75].map(step),
    darker: [-0.25, -0.5, -0.75].map(step),
    dark_text: l > 0.6,
  };
}

export const api: Bridge = import.meta.env.DEV && !isTauri ? mockBridge() : tauriBridge;
