import type { Locator, Page } from "@playwright/test";

import { waitForAnimations } from "./axe";

export const isPhone = (page: Page): boolean => (page.viewportSize()?.width ?? 1280) < 768;

/**
 * Where the filters of a list live: the page itself on tablet and desktop, the "Filtros" bottom sheet on a phone
 * (6.26). On a phone the sheet is opened here; apply the choices with `applyFilters`.
 */
export async function openFilters(page: Page): Promise<Page | Locator> {
  if (!isPhone(page)) return page;
  await page.getByRole("button", { name: /^Filtros/ }).click();
  const sheet = page.getByRole("dialog", { name: "Filtros" });
  await waitForAnimations(page);
  return sheet;
}

/** On a phone the sheet holds a draft until "Aplicar"; elsewhere the choice is already applied. */
export async function applyFilters(page: Page): Promise<void> {
  if (!isPhone(page)) return;
  const sheet = page.getByRole("dialog", { name: "Filtros" });
  await sheet.getByRole("button", { name: "Aplicar" }).click();
  await sheet.waitFor({ state: "detached" });
}
