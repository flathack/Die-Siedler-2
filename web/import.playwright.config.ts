import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "./tests",
  testMatch: "local-import.spec.ts",
  use: { baseURL: "http://127.0.0.1:5189" },
  projects: [
    { name: "chromium", use: { browserName: "chromium" } },
    { name: "firefox", use: { browserName: "firefox" } },
  ],
  webServer: {
    command: "sh build-inspector.sh && node build-import.mjs && (cd .. && python3 scripts/check-import.py) && vite preview --host 127.0.0.1 --port 5189 --strictPort",
    url: "http://127.0.0.1:5189/import.html",
  },
});
