import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1420,
    strictPort: true,
    // Edits made from inside the Claude app's sandbox don't always trigger file
    // events, so check for changes on a timer instead.
    watch: { usePolling: true, interval: 500 },
  },
  build: { target: "es2022" },
});
