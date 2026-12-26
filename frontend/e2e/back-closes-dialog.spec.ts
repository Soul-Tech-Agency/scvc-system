import { expect, test, type Page } from "@playwright/test";

import { aCompany, aStockBalance, pageOf } from "@/test/factories";

import { pressBack } from "./support/back";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { isPhone, openFilters } from "./support/phone-filters";

const second = aCompany({ id: "c3", name: "Cerealista Dois Irmãos", document: "11444777000161" });
const BALANCES = /\/estoque\/saldos$/;
const MOVEMENTS = /\/estoque\/movimentos$/;

async function openBalancesByMenu(page: Page) {
  await mockApi(page, {
    ...signedIn({ companies: [owner, second] }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([aStockBalance()]) }),
    "GET /stock-movements": () => ({ status: 200, body: pageOf([]) }),
  });
  await storeActiveCompany(page, owner.id);
  await page.goto("/estoque/movimentos");
  await waitForHydration(page);
  if ((page.viewportSize()?.width ?? 1280) < 1024) await page.getByRole("button", { name: /menu/i }).first().click();
  await page.getByRole("link", { name: "Saldos", exact: true }).first().click();
  await expect(page).toHaveURL(BALANCES);
  await expect(page.getByRole("dialog")).toHaveCount(0);
}

test.describe("The browser's Back with a dialog open", () => {
  test("closes the dialog and stays; without one it leaves", async ({ page }) => {
    await openBalancesByMenu(page);
    await page.locator("header").getByRole("button", { name: new RegExp(owner.name) }).click();
    const dialog = page.getByRole("dialog", { name: "Companhias" });
    await expect(dialog).toBeVisible();

    await pressBack(page);
    await expect(dialog).toBeHidden();
    await expect(page).toHaveURL(BALANCES);

    await pressBack(page);
    await expect(page).toHaveURL(MOVEMENTS);
  });

  test("closes the filters of the phone and stays", async ({ page }) => {
    test.skip(!isPhone(page), "phone sheet");
    await openBalancesByMenu(page);
    await openFilters(page);
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();

    await pressBack(page);
    await expect(sheet).toBeHidden();
    await expect(page).toHaveURL(BALANCES);
  });
});
