import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Tauri injects these to let the dev server bind correctly for mobile/remote dev.
const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  // Keep Tauri's own output readable (Rust compiler errors must not be cleared).
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host ?? false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  // Env vars with these prefixes are exposed to the client; Tauri sets TAURI_ENV_*.
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    // WebView2 on Windows 11 tracks Chromium ~125+; Safari target only matters for Tauri mobile.
    target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
    // Vite 8 minifies with Oxc by default; `esbuild` is no longer bundled.
    minify: process.env.TAURI_ENV_DEBUG ? false : true,
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
    cssMinify: !process.env.TAURI_ENV_DEBUG,
  },
});
