import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;
const webRoot = fileURLToPath(new URL(".", import.meta.url));

// https://vite.dev/config/
export default defineConfig(async () => ({
  plugins: [react(), tailwindcss()],
  build: {
    rollupOptions: {
      input: {
        index: resolve(webRoot, "index.html"),
        "sandbox/host": resolve(webRoot, "sandbox/host.html"),
      },
      output: {
        entryFileNames: (chunkInfo) =>
          chunkInfo.name === "sandbox/host"
            ? "sandbox/bridge.js"
            : "assets/[name]-[hash].js",
      },
    },
  },
  resolve: {
    alias: {
      react: resolve(webRoot, "node_modules/react"),
      "react-dom": resolve(webRoot, "node_modules/react-dom"),
      "@tauri-apps/api": resolve(webRoot, "node_modules/@tauri-apps/api"),
    },
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    fs: {
      allow: [".."],
    },
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
