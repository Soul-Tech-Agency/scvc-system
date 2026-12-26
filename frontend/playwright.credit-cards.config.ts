import { defineConfig } from "@playwright/test";

import base from "./playwright.qa.config";

process.env.E2E_CREDIT_CARDS = "on";

const PORT = Number(process.env.E2E_PORT ?? 3471);

// Builds the app with CREDIT_CARDS_OFFERED on, for the credit card specs only. Goes away when the constant is true.
export default defineConfig({
  ...base,
  testMatch: /(finance-credit-cards|real-backend-cards(-shared)?)\.spec\.ts$/,
  projects: base.projects?.filter((project) => project.name === "desktop" || project.name === "mobile"),
  webServer: {
    command: `pnpm build && pnpm start --port ${PORT}`,
    port: PORT,
    timeout: 600_000,
    reuseExistingServer: false,
    env: {
      NEXT_PUBLIC_API_URL: process.env.NEXT_PUBLIC_API_URL ?? "http://localhost:8080",
      E2E_CREDIT_CARDS: "on",
    },
  },
});
