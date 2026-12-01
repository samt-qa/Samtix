import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// The Fluent files live in the repository's `locales/` folder, shared with
// the Rust runner, so the dev server must be allowed to read two levels up.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    fs: { allow: ["../.."] },
  },
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    chunkSizeWarningLimit: 600,
    // Three windows share this project: settings (index.html), the Bulk
    // Rename window (rename.html) and Quick Folders (folders.html), the last
    // two embedded by apps/rename-ui. Paths are relative to this folder,
    // where npm runs the build.
    rolldownOptions: {
      input: { main: "index.html", rename: "rename.html", folders: "folders.html" },
    },
  },
});
