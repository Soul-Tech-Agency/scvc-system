import type { Page } from "@playwright/test";

export async function openTotals(page: Page) {
  if (!page.url().includes("/comercial/contratos")) return;
  const show = page.getByRole("button", { name: "Ver totais dos contratos" });
  const retry = page.getByRole("button", { name: "Tentar de novo" });
  await show.or(retry).first().waitFor();
  if (await show.isVisible()) await show.click();
}
