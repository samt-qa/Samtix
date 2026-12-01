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
  },
});
