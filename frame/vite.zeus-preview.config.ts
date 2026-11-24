import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// Standalone, non-privileged visual review. It has no native Tauri IPC,
// WebView2 navigation, Chrome extension or real blocker claims. The actual
// upstream browser sources and production entrypoint remain unchanged.
export default defineConfig({
  plugins: [svelte()],
  server: { host: "127.0.0.1", port: 1428, strictPort: true },
  preview: { host: "127.0.0.1", port: 1429, strictPort: true },
  build: {
    target: "es2022",
    // Keep generated preview bundles outside the frame source checks.
    outDir: fileURLToPath(new URL("../dist/zeus-preview/", import.meta.url)),
    emptyOutDir: true,
    rollupOptions: {
      input: fileURLToPath(new URL("./zeus-preview.html", import.meta.url)),
    },
  },
});
