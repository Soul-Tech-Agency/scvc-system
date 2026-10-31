import { expect, test, type Page } from "@playwright/test";

import { aHarvest } from "@/test/factories";

import { HARVEST_ID, farming, farmOwner, soy } from "./farming-mock";
import { waitForHydration } from "./support/hydration";
import { mockApi, storeActiveCompany } from "./support/mock-api";
import { pageOf } from "@/test/factories";

const OLD_ID = "01960000-0000-7000-8000-0000000000f2";
const old = aHarvest({ id: OLD_ID, name: "Milho 2024/25", starts_on: "2024-09-01", ends_on: "2025-03-01" });

async function open(page: Page, query: string) {
  await storeActiveCompany(page, farmOwner.id);
  await mockApi(page, farming({ "GET /harvests": () => ({ status: 200, body: pageOf([soy, old], 20) }) }));
  await page.goto(`/lavoura/colheitas/nova${query}`);
  await waitForHydration(page);
  await expect(page.getByRole("heading", { level: 1, name: "Registrar colheita" })).toBeVisible();
}

const safraControl = (page: Page) => page.getByRole("combobox", { name: /Safra/ });

test.describe("Harvest form ?safra=", () => {
  test("a known safra is the initial one and the form opens on step 1", async ({ page }) => {
    await open(page, `?safra=${OLD_ID}`);
    await expect(page.getByText("Etapa 1 de 2", { exact: true })).toBeVisible();
    await expect(safraControl(page)).toContainText("Milho 2024/25");
  });

  for (const [name, value] of [["unknown", "nao-existe"], ["todas", "todas"], ["empty", ""]] as const) {
    test(`${name} falls back to the default safra without error`, async ({ page }) => {
      const errors: string[] = [];
      page.on("pageerror", (e) => errors.push(e.message));
      await open(page, `?safra=${value}`);
      await expect(page.getByText("Etapa 1 de 2", { exact: true })).toBeVisible();
      await expect(safraControl(page)).toContainText("Soja 2025/26");
      await expect(page.getByRole("alert").filter({ hasText: /\S/ })).toHaveCount(0);
      expect(errors).toEqual([]);
    });
  }

  test("?plantio wins over ?safra", async ({ page }) => {
    await open(page, `?safra=${OLD_ID}&plantio=01960000-0000-7000-8000-000000000b01`);
    await expect(page.getByText("Etapa 2 de 2", { exact: true })).toBeVisible();
    await expect(page.getByText(/Soja 2025\/26/).first()).toBeVisible();
  });
});
void HARVEST_ID;
