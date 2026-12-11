import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  // The API's security header allows files from our own address only, not fonts embedded in the CSS.
  build: { assetsInlineLimit: 0 },
  // The contrast test reads the real stylesheet.
  test: { css: { include: [/styles\.css/] } },
  server: { port: 5173, strictPort: true, proxy: { "/api": { target: "http://127.0.0.1:8100", ws: true }, "/photos": "http://127.0.0.1:8100" } },
});
