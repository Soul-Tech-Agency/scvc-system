import type { Page } from "@playwright/test";

import { waitForHydration } from "./hydration";

// Waits, within the test's own budget, until the page's main content has settled: no rendered
// "Carregando…" status left (a hidden panel may keep one), or an error state with "Tentar de novo".
// The first data of a page comes after the session and company requests, which can take longer than
// an assertion's 5 s when the machine is busy.
export async function waitForContent(page: Page): Promise<void> {
  await waitForHydration(page);
  await page.waitForFunction(() => {
    const main = document.querySelector("main");
    if (!main) return false;
    const failed = [...main.querySelectorAll("button")].some((element) => element.textContent?.includes("Tentar de novo"));
    if (failed) return true;
    return ![...main.querySelectorAll("[role='status']")].some(
      (element) => element.getClientRects().length > 0 && element.textContent?.includes("Carregando…"),
    );
  }, undefined, { polling: 100 });
}
