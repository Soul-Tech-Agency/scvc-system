import { expect, test, type Page } from "@playwright/test";

import { aHarvest, aUser, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn } from "./support/mock-api";

const soy = aHarvest({ id: "00000000-0000-4000-8000-0000000000f1", name: "Soja 2025/26" });
const corn = aHarvest({ id: "00000000-0000-4000-8000-0000000000f2", name: "Milho 2025", starts_on: "2025-02-01" });
const removedId = "00000000-0000-4000-8000-0000000000ee";

let contractHarvests: (string | null)[] = [];
let balanceHarvests: (string | null)[] = [];

async function start(page: Page, { stored, harvestsStatus = 200 }: { stored?: string; harvestsStatus?: number } = {}) {
  contractHarvests = [];
  balanceHarvests = [];
  await page.addInitScript(
    ([key, id]) => {
      window.localStorage.setItem("active_company_id", "c1");
      if (key && id && !window.localStorage.getItem("seeded")) {
        window.localStorage.setItem("seeded", "1");
        window.localStorage.setItem(key, id);
      }
    },
    [stored ? `safra_padrao:${aUser().id}:c1` : "", stored ?? ""],
  );
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /harvests": () =>
      harvestsStatus === 200
        ? { status: 200, body: pageOf([soy, corn]) }
        : { status: 500, body: { error: { code: "internal", message: "x" } } },
    "GET /harvests/*": (_request, [id]) => {
      const harvest = [soy, corn].find((each) => each.id === id);
      return harvest ? { status: 200, body: { data: harvest } } : { status: 404, body: undefined };
    },
    "GET /contracts": (request) => {
      contractHarvests.push(new URL(request.url()).searchParams.get("harvest_id"));
      return { status: 200, body: pageOf([]) };
    },
    "GET /stock-balances": (request) => {
      balanceHarvests.push(new URL(request.url()).searchParams.get("harvest_id"));
      return { status: 200, body: pageOf([]) };
    },
    "GET /finance/reports/contracts-totals": () => ({ status: 200, body: { company_kind: "grain_merchant", groups: [] } }),
  });
}

async function userKey(page: Page): Promise<string> {
  await page.goto("/comercial/contratos");
  await waitForHydration(page);
  await page.getByRole("button", { name: "Safra padrão" }).click();
  await page.getByRole("menuitemradio", { name: /Soja/ }).click();
  const key = await page.evaluate(() => Object.keys(window.localStorage).find((each) => each.startsWith("safra_padrao:")) ?? "");
  return key;
}

test.describe("Default harvest (QA)", () => {
  test("keyboard: open, move, choose, Escape returns focus to the trigger", async ({ page }) => {
    await start(page);
    await page.goto("/comercial/contratos");
    await waitForHydration(page);
    const trigger = page.getByRole("button", { name: "Safra padrão" });
    await trigger.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeHidden();
    await expect(page.getByRole("button", { name: /^Safra padrão: / })).toBeFocused();
    await page.keyboard.press("Enter");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toBeHidden();
    await expect(page.getByRole("button", { name: /^Safra padrão: / })).toBeFocused();
  });

  test("a stored safra that no longer exists falls back to all and sends no filter", async ({ page }) => {
    await start(page, { stored: removedId });
    await page.goto("/comercial/contratos");
    await waitForHydration(page);
    await expect(page.getByRole("button", { name: "Safra padrão" })).toBeVisible();
    await page.getByRole("button", { name: "Safra padrão" }).click();
    await expect(page.getByRole("menuitemradio", { name: "Todas as safras" })).toHaveAttribute("aria-checked", "true");
    await page.waitForLoadState("networkidle");
    expect(contractHarvests.at(-1)).toBeNull();
  });

  test("a reload with a stored default never lists contracts unfiltered first", async ({ page }) => {
    await start(page);
    const key = await userKey(page);
    expect(key).not.toBe("");
    contractHarvests = [];
    await page.reload();
    await waitForHydration(page);
    await page.waitForLoadState("networkidle");
    expect(contractHarvests.at(-1)).toBe(soy.id);
    expect(contractHarvests).not.toContain(null);
  });

  test("the harvests list failing keeps the screens usable and offers a retry", async ({ page }) => {
    await start(page, { harvestsStatus: 500 });
    await page.goto("/comercial/contratos");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Safra padrão" }).click();
    await expect(page.getByRole("menuitem", { name: /Não foi possível carregar/ })).toBeVisible();
    await waitForAnimations(page);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("Limpar filtros on an empty stock list goes to Todas and leaves the default; the dot shows on the trigger", async ({ page }) => {
    await start(page);
    await userKey(page);
    await page.goto("/estoque/saldos");
    await waitForHydration(page);
    await expect.poll(() => balanceHarvests.at(-1), { timeout: 15_000 }).toBe(soy.id);
    await page.getByRole("button", { name: "Limpar filtros" }).last().click();
    await expect(page).toHaveURL(/safra=todas/);
    await expect.poll(() => balanceHarvests.at(-1), { timeout: 15_000 }).toBeNull();
    await expect(page.getByRole("button", { name: "Safra padrão: Soja 2025/26" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Limpar filtros" })).toHaveCount(0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
