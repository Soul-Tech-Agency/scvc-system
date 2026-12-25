import { defineConfig, devices } from "@playwright/test";

import qa from "./playwright.qa.config";

export default defineConfig({
  ...qa,
  grep: /long-lists\.spec\.ts|The forms while the page loads/,
  projects: [{ name: "mobile-webkit", use: { ...devices["iPhone 15"] } }],
});
