import { expect, type Page } from "@playwright/test";

export async function continueTo(page: Page, step: string): Promise<void> {
  await page.getByRole("button", { name: "Continuar" }).click();
  await expect(page.getByRole("heading", { level: 2, name: step })).toBeVisible();
}

export async function seedDraft(page: Page, key: string, draft: Record<string, unknown>): Promise<void> {
  const stored = JSON.stringify({ version: 1, savedAt: new Date().toISOString(), omitted: [], ...draft });
  await page.addInitScript(
    ([storageKey, value]: [string, string]) => window.sessionStorage.setItem(storageKey, value),
    [key, stored] as [string, string],
  );
}

export const VALID_ACCESS_KEY = "35261011222333000181550010000000121000000120";
