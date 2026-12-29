import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Относительные пути: сайт работает и на своём домене, и в подпапке GitHub Pages
export default defineConfig({ base: "./", plugins: [react()], build: { target: "es2020" } });
