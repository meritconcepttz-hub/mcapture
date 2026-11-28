import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// In development the engine runs separately (cargo run -p engine --bin
// mcapture-engine -- --sim z7ii) and Vite forwards to it.
const engine = "http://127.0.0.1:8737";

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    proxy: {
      "/ws": { target: engine, ws: true },
      "/media": engine,
      "/api": engine,
    },
  },
  build: { outDir: "dist", emptyOutDir: true, target: "safari15" },
});
