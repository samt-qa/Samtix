// Shell: sidebar navigation (General, each tool with its on/off switch,
// About) and the current page, like PowerToys' `ShellPage.xaml`. Language
// and theme come straight from the settings state, so changing them re-renders
// everything at once: no reload, no restart.

import { LocalizationProvider, useLocalization } from "@fluent/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { api, type ModuleId, type Theme } from "./api";
import { Button, Switch } from "./components/Controls";
import { BrandMark, GearIcon, InfoIcon, ModuleIcon, WarningIcon } from "./components/Icons";
import { direction, localization, normalizeLang } from "./i18n";
import { AboutPage } from "./pages/AboutPage";
import { ClipboardPage } from "./pages/ClipboardPage";
import { ColorEditorPage } from "./pages/ColorEditorPage";
import { DropShelfPage } from "./pages/DropShelfPage";
import { GeneralPage } from "./pages/GeneralPage";
import { RecipesPage } from "./pages/RecipesPage";
import { ScreenshotPage } from "./pages/ScreenshotPage";
import { SnippetsPage, TextToolsPage } from "./pages/TextPages";
import { AlwaysOnTopPage, ColorPickerPage, RenamePage } from "./pages/ToolPages";
import { DiskMapPage, PortInspectorPage, TimersPage, UndoClosePage } from "./pages/UtilityPages";
import { isEnabled, useStore } from "./store";

const PAGES = [
  "general",
  "color_picker",
  "color_picker_editor",
  "always_on_top",
  "rename",
  "text_tools",
  "snippets",
  "screenshot",
  "clipboard",
  "undo_close",
  "disk_map",
  "port_inspector",
  "timers",
  "recipes",
  "drop_shelf",
  "about",
] as const;
type Page = (typeof PAGES)[number];

function asPage(p: string | null | undefined): Page {
  return (PAGES as readonly string[]).includes(p ?? "") ? (p as Page) : "general";
}

function useSystemDark(): boolean {
  const query = "(prefers-color-scheme: dark)";
  const [dark, setDark] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const mq = window.matchMedia(query);
    const on = () => setDark(mq.matches);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, []);
  return dark;
}

export function App() {
  const { state } = useStore();
  const lang = normalizeLang(state.general.language);
  const l10n = localization(lang);
  const systemDark = useSystemDark();
  const theme: Theme = state.general.theme;
  const resolved = theme === "system" ? (systemDark ? "dark" : "light") : theme;

  // Apply language, direction and theme to the document before paint.
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.lang = lang;
    root.dir = direction(lang);
    root.dataset.theme = resolved;
  }, [lang, resolved]);

  useEffect(() => {
    api.setWindowTheme(theme).catch(() => {});
  }, [theme]);

  useEffect(() => {
    api.setTitle(l10n.getString("settings-window-title")).catch(() => {});
  }, [l10n]);

  return (
    <LocalizationProvider l10n={l10n}>
      <Shell />
    </LocalizationProvider>
  );
}

function Shell() {
  const { state, toasts } = useStore();
  const mainRef = useRef<HTMLElement>(null);
  const firstPage = useRef(true);
  const [page, setPage] = useState<Page>(() => asPage(state.initial_page));

  useEffect(() => {
    let off: (() => void) | undefined;
    api
      .onNavigate((p) => setPage(asPage(p)))
      .then((f) => {
        off = f;
      })
      .catch(() => {});
    return () => off?.();
  }, []);

  // After navigating, start at the top and move focus into the new page
  // (keyboard and screen reader users land on its content).
  useEffect(() => {
    if (firstPage.current) {
      firstPage.current = false;
      return;
    }
    mainRef.current?.scrollTo({ top: 0 });
    mainRef.current?.focus({ preventScroll: true });
  }, [page]);

  return (
    <div className="app">
      <Sidebar page={page} onNavigate={setPage} />
      <main className="content" tabIndex={-1} ref={mainRef}>
        {!state.runtime.runner_running && <RunnerBanner />}
        {page === "general" && <GeneralPage />}
        {page === "color_picker" && <ColorPickerPage onOpenEditor={() => setPage("color_picker_editor")} />}
        {page === "color_picker_editor" && <ColorEditorPage onBack={() => setPage("color_picker")} />}
        {page === "always_on_top" && <AlwaysOnTopPage />}
        {page === "rename" && <RenamePage />}
        {page === "text_tools" && <TextToolsPage />}
        {page === "snippets" && <SnippetsPage />}
        {page === "screenshot" && <ScreenshotPage />}
        {page === "clipboard" && <ClipboardPage />}
        {page === "undo_close" && <UndoClosePage />}
        {page === "disk_map" && <DiskMapPage />}
        {page === "port_inspector" && <PortInspectorPage />}
        {page === "timers" && <TimersPage />}
        {page === "recipes" && <RecipesPage />}
        {page === "drop_shelf" && <DropShelfPage />}
        {page === "about" && <AboutPage />}
      </main>
      <div className="toasts" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className="toast" data-kind={t.kind} role={t.kind === "error" ? "alert" : "status"}>
            {t.text}
          </div>
        ))}
      </div>
    </div>
  );
}

function Sidebar(props: { page: Page; onNavigate: (p: Page) => void }) {
  const { l10n } = useLocalization();
  const { state, setModuleEnabled } = useStore();
  // The editor belongs to the Color Picker entry.
  const current: Page = props.page === "color_picker_editor" ? "color_picker" : props.page;
  const item = (p: Page, icon: ReactNode, label: string) => (
    <button
      type="button"
      className="nav-item"
      aria-current={current === p ? "page" : undefined}
      onClick={() => props.onNavigate(p)}
    >
      {icon}
      <span>{label}</span>
    </button>
  );

  return (
    <nav className="sidebar" aria-label={l10n.getString("nav-label")}>
      <div className="brand">
        <BrandMark size={30} />
        <span className="brand-name">{l10n.getString("app-name")}</span>
      </div>
      <div className="nav-list">
        {item("general", <GearIcon />, l10n.getString("nav-general"))}
        <div className="nav-section">{l10n.getString("nav-modules")}</div>
        {state.modules.map((m) => {
          const id = m.id as ModuleId;
          const name = l10n.getString(`module-${id}`);
          const on = m.supported && isEnabled(state.general, id);
          return (
            <div key={id} className="nav-module" aria-current={current === id ? "page" : undefined}>
              <button
                type="button"
                className="nav-item"
                aria-current={current === id ? "page" : undefined}
                onClick={() => props.onNavigate(id)}
              >
                <span className="nav-module-icon" data-on={on}>
                  <ModuleIcon id={id} />
                </span>
                <span>{name}</span>
              </button>
              <Switch
                label={l10n.getString("nav-toggle-module", { name })}
                checked={on}
                disabled={!m.supported}
                onChange={(v) => setModuleEnabled(id, v)}
              />
            </div>
          );
        })}
      </div>
      <div className="nav-footer">{item("about", <InfoIcon />, l10n.getString("nav-about"))}</div>
    </nav>
  );
}

function RunnerBanner() {
  const { l10n } = useLocalization();
  const { refreshRuntime, toast } = useStore();
  return (
    <div className="banner" role="status">
      <WarningIcon />
      <div className="banner-text">
        <strong>{l10n.getString("runner-down-title")}</strong>
        <span>{l10n.getString("runner-down-body")}</span>
      </div>
      <Button
        variant="primary"
        onClick={() =>
          api
            .startRunner()
            .then(refreshRuntime)
            .catch((e) => toast("error", l10n.getString("runner-start-failed", { error: String(e) })))
        }
      >
        {l10n.getString("runner-down-start")}
      </Button>
    </div>
  );
}
