import { defineConfig, devices } from "@playwright/test";

/**
 * End-to-end tests run against the browser build with the IPC mock active
 * (`pnpm dev:web` / `pnpm preview`). No Tauri runtime is required, so these
 * cover navigation, state, and rendering — not OS integration.
 */
export default defineConfig({
  testDir: "./e2e",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  reporter: process.env.CI ? [["github"], ["html", { open: "never" }]] : "list",
  use: {
    baseURL: "http://127.0.0.1:4173",
    trace: "on-first-retry",
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: {
    // `vite preview` binds `localhost`, which resolves to ::1 on CI runners;
    // pinning the host keeps the probe and the server on the same address.
    command: "pnpm build && pnpm preview --host 127.0.0.1 --port 4173 --strictPort",
    url: "http://127.0.0.1:4173",
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
  },
});
