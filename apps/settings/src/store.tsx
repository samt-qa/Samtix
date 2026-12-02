// App state: the settings snapshot from Rust plus auto-save. Every change is
// applied to the UI immediately and written in the background (debounced per
// file), then the runner is told through IPC by the Rust side. There is no
// Save button, matching PowerToys Settings.

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { api, type AppState, type GeneralSettings, type ModuleId, type Settings } from "./api";

const SAVE_DELAY_MS = 250;
const RUNTIME_REFRESH_MS = 600;

export interface Toast {
  id: number;
  kind: "info" | "error";
  text: string;
}

interface Store {
  state: AppState;
  updateGeneral(patch: Partial<GeneralSettings>): void;
  updateModule(id: ModuleId, patch: Settings): void;
  setModuleEnabled(id: ModuleId, enabled: boolean): void;
  replaceState(next: AppState): void;
  refreshRuntime(): void;
  toast(kind: Toast["kind"], text: string): void;
  toasts: Toast[];
}

const Ctx = createContext<Store | null>(null);

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("useStore outside StoreProvider");
  return s;
}

export function StoreProvider(props: {
  initial: AppState;
  onSaveError: (e: unknown) => string;
  children: ReactNode;
}) {
  const [state, setState] = useState(props.initial);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const stateRef = useRef(state);
  stateRef.current = state;
  const timers = useRef(new Map<string, number>());
  // Keys changed per module and not written yet: only these are sent, so
  // keys another window saved meanwhile are not overwritten.
  const pending = useRef(new Map<ModuleId, Settings>());
  const runtimeTimer = useRef<number | undefined>(undefined);
  const { onSaveError } = props;

  const toast = useCallback((kind: Toast["kind"], text: string) => {
    const id = Date.now() + Math.random();
    setToasts((t) => [...t.slice(-2), { id, kind, text }]);
    window.setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), kind === "error" ? 7000 : 3500);
  }, []);

  const refreshRuntime = useCallback(() => {
    window.clearTimeout(runtimeTimer.current);
    runtimeTimer.current = window.setTimeout(() => {
      api
        .loadRuntime()
        .then((runtime) => setState((s) => ({ ...s, runtime })))
        .catch(() => {});
    }, RUNTIME_REFRESH_MS);
  }, []);

  const schedule = useCallback(
    (key: string, write: () => Promise<void>) => {
      const old = timers.current.get(key);
      if (old !== undefined) window.clearTimeout(old);
      timers.current.set(
        key,
        window.setTimeout(() => {
          timers.current.delete(key);
          write()
            .then(refreshRuntime)
            .catch((e) => toast("error", onSaveError(e)));
        }, SAVE_DELAY_MS),
      );
    },
    [refreshRuntime, toast, onSaveError],
  );

  const updateGeneral = useCallback(
    (patch: Partial<GeneralSettings>) => {
      const general = { ...stateRef.current.general, ...patch };
      setState((s) => ({ ...s, general }));
      schedule("general", () => api.saveGeneral(general));
    },
    [schedule],
  );

  const updateModule = useCallback(
    (id: ModuleId, patch: Settings) => {
      const current = stateRef.current.modules.find((m) => m.id === id);
      if (!current) return;
      const settings = { ...current.settings, ...patch };
      setState((s) => ({
        ...s,
        modules: s.modules.map((m) => (m.id === id ? { ...m, settings } : m)),
      }));
      pending.current.set(id, { ...pending.current.get(id), ...patch });
      schedule(`module:${id}`, () => {
        const changed = pending.current.get(id) ?? {};
        pending.current.delete(id);
        return api.saveModule(id, changed);
      });
    },
    [schedule],
  );

  const setModuleEnabled = useCallback(
    (id: ModuleId, enabled: boolean) =>
      updateGeneral({ modules: { ...stateRef.current.general.modules, [id]: enabled } }),
    [updateGeneral],
  );

  const replaceState = useCallback((next: AppState) => setState(next), []);

  // Pick up changes made elsewhere (tray menu, another import) when the
  // window gets focus again, unless an edit is still waiting to be written.
  useEffect(() => {
    const onFocus = () => {
      if (timers.current.size > 0) return;
      api
        .loadState()
        .then((next) => {
          if (timers.current.size === 0) setState({ ...next, initial_page: null });
        })
        .catch(() => {});
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  const store = useMemo<Store>(
    () => ({
      state,
      updateGeneral,
      updateModule,
      setModuleEnabled,
      replaceState,
      refreshRuntime,
      toast,
      toasts,
    }),
    [state, updateGeneral, updateModule, setModuleEnabled, replaceState, refreshRuntime, toast, toasts],
  );

  return <Ctx.Provider value={store}>{props.children}</Ctx.Provider>;
}

/** Whether `id` is on: missing means enabled, like `GeneralSettings::is_enabled`. */
export function isEnabled(general: GeneralSettings, id: string): boolean {
  return general.modules[id] ?? true;
}
