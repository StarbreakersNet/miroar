import { fileURLToPath, URL } from "node:url";
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

export default defineConfig({
  // GitHub Pages serves a project's site under /<repository>/; the workflow gives the exact path
  base: process.env.SITE_BASE ?? "/",
  plugins: [vue()],
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  build: {
    target: ["es2021", "chrome105", "safari15"],
  },
});
