import type { Page } from "@playwright/test";

export async function openTotals(page: Page) {
  if (!page.url().includes("/comercial/contratos")) return;
  const block = page.getByRole("region", { name: "Totais dos contratos" });
  const show = block.getByRole("button", { name: "Ver totais dos contratos" });
  const retry = block.getByRole("button", { name: "Tentar de novo" });
  await show.or(retry).first().waitFor();
  await block.locator('[data-slot="skeleton"]').first().waitFor({ state: "detached" });
  if (await retry.isVisible()) return;
  await show.click();
}
