import fs from "node:fs";
import path from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const host = process.env.TAURI_DEV_HOST;
const premiumThemesEntry = path.resolve(import.meta.dirname, "src/themes/premium/index.ts");
const requirePremiumThemes = process.env.VESSEL_REQUIRE_PREMIUM_THEMES === "1";
const hasPremiumThemes = fs.existsSync(premiumThemesEntry);
if (requirePremiumThemes && !hasPremiumThemes) {
  throw new Error(
    "FATAL: VESSEL_REQUIRE_PREMIUM_THEMES=1 is set, but src/themes/premium/index.ts is missing. Refusing to fall back to OSS stub."
  );
}
const premiumThemesAlias = hasPremiumThemes
  ? premiumThemesEntry
  : path.resolve(import.meta.dirname, "src/themes/premium.oss.ts");

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      "@vessel-premium-themes": premiumThemesAlias,
    },
  },
  clearScreen: false,
  build: {
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.includes("node_modules/react/") || id.includes("node_modules/react-dom/") || id.includes("node_modules/scheduler/")) {
            return "vendor-react";
          }
          if (id.includes("node_modules/@tauri-apps/")) {
            return "vendor-tauri";
          }
          if (id.includes("node_modules/@braccato/")) {
            return "vendor-lyrics";
          }
          return undefined;
        },
      },
    },
  },
  server: {
    port: 1420,
    strictPort: true,
    host: host || "127.0.0.1",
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
});
