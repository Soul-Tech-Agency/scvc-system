import { expect, type Locator, type Page } from "@playwright/test";

export async function openNotices(page: Page, count: number): Promise<Locator> {
  const bell = page.getByRole("banner").getByRole("button", { name: count === 0 ? "Avisos" : `Avisos: ${count}`, exact: true });
  await expect(bell).toBeVisible();
  await bell.click();
  const notices = page.getByRole("dialog", { name: "Avisos" });
  await expect(notices).toBeVisible();
  return notices;
}
