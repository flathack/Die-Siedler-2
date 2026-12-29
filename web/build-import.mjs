import { build } from "vite";

await build({
  configFile: false,
  base: "./",
  build: { rollupOptions: { input: "import.html" } },
});
