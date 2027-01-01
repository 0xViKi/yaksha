/// <reference types="vitest/config" />
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  // The content policy allows no inline files.
  build: { target: "es2022", assetsInlineLimit: 0 },
  server: { port: 1420, strictPort: true },
  // The contrast test reads the real style sheet.
  test: { css: { include: /theme\.css/ } },
});
