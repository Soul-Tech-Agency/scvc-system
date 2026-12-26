import type { Page } from "@playwright/test";

export async function pressBack(page: Page): Promise<void> {
  await page.goBack({ timeout: 2_000 }).catch(() => null);
}
