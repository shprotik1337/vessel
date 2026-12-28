import fs from "node:fs";
import path from "node:path";
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

const premiumThemesEntry = path.resolve(import.meta.dirname, "src/themes/premium/index.ts");
const premiumThemesAlias = fs.existsSync(premiumThemesEntry)
  ? premiumThemesEntry
  : path.resolve(import.meta.dirname, "src/themes/premium.oss.ts");

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      "@vessel-premium-themes": premiumThemesAlias,
    },
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./tests/integration/setup.ts"],
    include: ["tests/integration/**/*.test.{ts,tsx}"],
    clearMocks: true,
  },
});
