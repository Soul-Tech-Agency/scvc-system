import type { Page } from "@playwright/test";

export async function followHeaderLink(page: Page, name: string): Promise<void> {
  if ((page.viewportSize()?.width ?? 1280) >= 640) {
    await page.getByRole("link", { name }).click();
    return;
  }
  await page.getByRole("button", { name: "Mais ações", exact: true }).click();
  await page.getByRole("menuitem", { name }).click();
}
