import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { api } from "./api";
import { App } from "./App";
import { StoreProvider } from "./store";
import { localization, normalizeLang } from "./i18n";
import "./fonts.css";
import "./styles.css";

async function start() {
  const root = document.getElementById("root");
  if (!root) return;
  const state = await api.loadState();
  const lang = normalizeLang(state.general.language);
  createRoot(root).render(
    <StrictMode>
      <StoreProvider
        initial={state}
        onSaveError={(e) => localization(lang).getString("save-failed", { error: String(e) })}
      >
        <App />
      </StoreProvider>
    </StrictMode>,
  );
  // The window is created hidden; show it once the themed page has painted.
  requestAnimationFrame(() => requestAnimationFrame(() => api.showWindow().catch(() => {})));
}

start().catch((e) => {
  console.error(e);
  api.showWindow().catch(() => {});
});
