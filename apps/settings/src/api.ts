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
export type ModuleId = "color_picker" | "always_on_top" | "rename";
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
};

// ---------------------------------------------------------------------------
// Browser mock (development only; tree-shaken from production builds).

function mockBridge(): Bridge {
  const defaults: Record<ModuleId, Settings> = {
    color_picker: {
      hotkey: "Win+Shift+C",
      click_action: "copy",
      default_format: "HEX",
      formats: [
        { name: "HEX", enabled: true },
        { name: "RGB", enabled: true },
        { name: "HSL", enabled: true },
      ],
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
  };
}

export const api: Bridge = import.meta.env.DEV && !isTauri ? mockBridge() : tauriBridge;
