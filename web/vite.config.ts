import { defineConfig } from "vite";

export default defineConfig({
  base: "./",
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    assetsInlineLimit: 0,
  },
  server: {
    allowedHosts: true,
    fs: {
      strict: true,
    },
  },
  preview: {
    allowedHosts: true,
  },
});
