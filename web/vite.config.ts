import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  // The API's security header allows files from our own address only, not fonts embedded in the CSS.
  build: { assetsInlineLimit: 0 },
  server: { port: 5173, strictPort: true, proxy: { "/api": { target: "http://127.0.0.1:8100", ws: true }, "/photos": "http://127.0.0.1:8100" } },
});
