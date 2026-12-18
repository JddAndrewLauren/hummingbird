// The page's tests: pure functions and server-rendered markup, so no DOM.
// Kept apart from vite.config.ts because vitest 2 types its config against
// its own vite, not the page's.
import { defineConfig } from "vitest/config";

export default defineConfig({ test: { environment: "node" } });
