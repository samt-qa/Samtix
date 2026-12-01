import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { renameApi } from "./api";
import { RenameApp } from "./RenameApp";
import "../fonts.css";
import "../styles.css";
import "./rename.css";

async function start() {
  const root = document.getElementById("root");
  if (!root) return;
  const startup = await renameApi.startup();
  createRoot(root).render(
    <StrictMode>
      <RenameApp startup={startup} />
    </StrictMode>,
  );
  // The window is created hidden; show it once the themed page has painted.
  requestAnimationFrame(() => requestAnimationFrame(() => renameApi.showWindow().catch(() => {})));
}

start().catch((e) => {
  console.error(e);
  renameApi.showWindow().catch(() => {});
});
