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
    // Several windows share this project: settings (index.html), the Bulk
    // Rename window (rename.html, embedded by apps/rename-ui) and the
    // utility windows (diskmap/ports/timers/sysinfo/perfbar.html, apps/utilities-ui), plus Quick Folders
    // (folders.html, apps/rename-ui). Paths
    // are relative to this folder, where npm runs the build.
    rolldownOptions: {
      input: {
        main: "index.html",
        rename: "rename.html",
        folders: "folders.html",
        diskmap: "diskmap.html",
        ports: "ports.html",
        timers: "timers.html",
        sysinfo: "sysinfo.html",
        perfbar: "perfbar.html",
      },
    },
  },
});
