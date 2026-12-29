import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5173, strictPort: true, host: "127.0.0.1", fs: { allow: [".", "../../extension", "../../docs/WHATS_NEW.md"] } },
  build: { target: "es2022", sourcemap: false },
  test: { environment: "jsdom", globals: false, css: true, setupFiles: ["./src/__tests__/setup.ts"] },
} as never);
