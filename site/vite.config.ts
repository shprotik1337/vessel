import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

const PROD_CSP = [
  "default-src 'self'",
  "script-src 'self'",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: https:",
  "font-src 'self' data:",
  "connect-src 'self' https://api.vesselmusic.fun:7700 https://api.vesselmusic.fun https://api2.vesselmusic.fun https://api.github.com",
  "object-src 'none'",
  "base-uri 'self'",
  "form-action 'self'",
  "upgrade-insecure-requests",
].join("; ");

function prodCspPlugin(): Plugin {
  return {
    name: "vessel-prod-csp",
    apply: "build",
    transformIndexHtml(html) {
      return html.replace(
        "<meta name=\"referrer\" content=\"no-referrer\" />",
        `<meta name="referrer" content="no-referrer" />\n    <meta http-equiv="Content-Security-Policy" content="${PROD_CSP}" />`,
      );
    },
  };
}

// Относительные пути: сайт работает и на своём домене, и в подпапке GitHub Pages
export default defineConfig({
  base: "./",
  plugins: [react(), prodCspPlugin()],
  build: { target: "es2020" },
  server: {
    host: "127.0.0.1",
    port: 5173,
    proxy: {
      "/api": {
        target: process.env.VITE_API_PROXY_TARGET || "https://api2.vesselmusic.fun",
        changeOrigin: true,
      },
    },
  },
});
