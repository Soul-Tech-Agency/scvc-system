import { defineConfig, devices } from "@playwright/test";

import base from "./playwright.config";

const PORT = Number(process.env.E2E_PORT ?? 3471);

// QA config: always starts its own server on its own port (never reuses an old one).
export default defineConfig({
  ...base,
  workers: 2,
  retries: 1,
  reporter: [["line"], ["json", { outputFile: "pictures/results.json" }]],
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "webkit", use: { ...devices["Desktop Safari"], deviceScaleFactor: 1 } },
  ],
  use: { ...base.use, baseURL: `http://localhost:${PORT}` },
  webServer: {
    command: `pnpm start --port ${PORT}`,
    port: PORT,
    timeout: 120_000,
    reuseExistingServer: false,
    env: { NEXT_PUBLIC_API_URL: process.env.NEXT_PUBLIC_API_URL ?? "http://localhost:8080" },
  },
});
