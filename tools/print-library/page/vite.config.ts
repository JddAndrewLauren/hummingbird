// The print library's page (#926). `pnpm build` writes `dist/`, which the
// service serves (`../service/src/server.rs`). `pnpm dev` serves the page on
// its own and forwards `/api` to a service already running on
// $PRINT_LIBRARY_API_PORT (default 4926, the demo's port).
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

const api = Number(process.env.PRINT_LIBRARY_API_PORT ?? 4926);

export default defineConfig({
  plugins: [react()],
  // three.js (#927's thumbnails and viewer) is most of the bundle. The page
  // is served from loopback and loaded once, so one chunk is fine.
  build: { chunkSizeWarningLimit: 1200 },
  server: {
    host: "127.0.0.1",
    proxy: { "/api": { target: `http://127.0.0.1:${api}`, headers: { host: `127.0.0.1:${api}` } } },
  },
});
