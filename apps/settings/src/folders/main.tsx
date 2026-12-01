import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { foldersApi } from "./api";
import { FoldersApp } from "./FoldersApp";
import "../fonts.css";
import "../styles.css";
import "../rename/rename.css";
import "./folders.css";

async function start() {
  const root = document.getElementById("root");
  if (!root) return;
  const startup = await foldersApi.startup();
  createRoot(root).render(
    <StrictMode>
      <FoldersApp startup={startup} />
    </StrictMode>,
  );
  // The window is created hidden; show it once the themed page has painted.
  requestAnimationFrame(() => requestAnimationFrame(() => foldersApi.showWindow().catch(() => {})));
}

start().catch((e) => {
  console.error(e);
  foldersApi.showWindow().catch(() => {});
});
