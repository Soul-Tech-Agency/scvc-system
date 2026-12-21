import { expect, test, type Locator, type Page } from "@playwright/test";

import { aHarvest, aUser, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { API_URL, horizontalOverflow, mockApi, owner, signedIn } from "./support/mock-api";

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

// Holds GET /harvests until the returned function is called; later requests pass at once.
async function holdHarvests(page: Page): Promise<() => void> {
  let release: () => void = () => undefined;
  const released = new Promise<void>((resolve) => {
    release = resolve;
  });
  await page.route(
    (url) => url.href.startsWith(API_URL) && url.pathname === "/harvests",
    async (route) => {
      await released;
      await route.fallback();
    },
  );
  return release;
}

function storedDefault(page: Page): Promise<string | null> {
  return page.evaluate((key) => window.localStorage.getItem(key), `safra_padrao:${aUser().id}:c1`);
}

// A real pointer click at the item's centre, as a person would do; a disabled item takes no pointer events.
async function clickAt(page: Page, locator: Locator): Promise<void> {
  const box = await locator.boundingBox();
  if (box === null) throw new Error("the item is not on the screen");
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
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
    const harvestsAnswered = page.waitForResponse((response) => new URL(response.url()).pathname === "/harvests");
    await page.goto("/comercial/contratos");
    await waitForHydration(page);
    const trigger = page.getByRole("button", { name: "Safra padrão" });
    await trigger.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    // Radix moves focus from an item on a timer, so each key waits for the focus of the one before (no sleep).
    const soyItem = page.getByRole("menuitemradio", { name: /Soja/ });
    const cornItem = page.getByRole("menuitemradio", { name: /Milho/ });
    await harvestsAnswered;
    await expect(cornItem).toBeVisible();
    await page.keyboard.press("End");
    await expect(cornItem).toBeFocused();
    await page.keyboard.press("ArrowUp");
    await expect(soyItem).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(cornItem).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeHidden();
    const chosen = page.getByRole("button", { name: "Safra padrão: Milho 2025" });
    await expect(chosen).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toBeHidden();
    await expect(chosen).toBeFocused();
  });

  test("a slow list: an early Enter, Space or click on Todas keeps the stored safra, also after a reload", { tag: "@visual" }, async ({ page }) => {
    await start(page, { stored: soy.id });
    const release = await holdHarvests(page);
    await page.goto("/comercial/contratos");
    await waitForHydration(page);
    const trigger = page.getByRole("button", { name: "Safra padrão" });
    await trigger.focus();
    await page.keyboard.press("Enter");
    const menu = page.getByRole("menu");
    await expect(menu).toBeVisible();
    const all = page.getByRole("menuitemradio", { name: "Todas as safras" });
    await expect(all).toHaveAttribute("aria-disabled", "true");
    await expect(menu).toBeFocused();
    await expect(page.getByRole("status").filter({ hasText: "Carregando…" })).toHaveCount(1);

    await page.keyboard.press("Enter");
    await page.keyboard.press(" ");
    await clickAt(page, all);
    await expect(menu).toBeVisible();
    expect(await storedDefault(page)).toBe(soy.id);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(menu).toBeHidden();
    await expect(trigger).toBeFocused();

    release();
    await expect(page.getByRole("button", { name: "Safra padrão: Soja 2025/26" })).toBeVisible();
    await page.reload();
    await waitForHydration(page);
    await expect(page.getByRole("button", { name: "Safra padrão: Soja 2025/26" })).toBeVisible();
    expect(await storedDefault(page)).toBe(soy.id);
    await page.waitForLoadState("networkidle");
    expect(contractHarvests.at(-1)).toBe(soy.id);
  });

  test("a failing list: Todas cannot be chosen, the retry has the focus, and the stored safra survives a reload", { tag: "@visual" }, async ({ page }) => {
    await start(page, { stored: soy.id, harvestsStatus: 500 });
    await page.goto("/comercial/contratos");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Safra padrão" }).click();
    const retry = page.getByRole("menuitem", { name: /Tentar de novo/ });
    // The client asks again twice after a 5xx (about 3 s) before the error shows: designed latency, not a slowdown.
    await expect(retry).toBeFocused({ timeout: 10_000 });
    const all = page.getByRole("menuitemradio", { name: "Todas as safras" });
    await expect(all).toHaveAttribute("aria-disabled", "true");
    await page.keyboard.press("ArrowUp");
    await expect(retry).toBeFocused();
    await clickAt(page, all);
    await expect(page.getByRole("menu")).toBeVisible();
    expect(await storedDefault(page)).toBe(soy.id);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);

    await page.keyboard.press("Enter");
    await expect(page.getByRole("status").filter({ hasText: "Carregando…" })).toHaveCount(1);
    await expect(page.getByRole("menu")).toBeVisible();
    await expect(retry).toBeFocused({ timeout: 10_000 });
    await page.keyboard.press("Escape");

    await page.reload();
    await waitForHydration(page);
    expect(await storedDefault(page)).toBe(soy.id);
    await expect.poll(() => contractHarvests.at(-1), { timeout: 15_000 }).toBe(soy.id);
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
    await expect.poll(() => contractHarvests.at(-1)).toBe(soy.id);
    expect(contractHarvests).not.toContain(null);
  });

  test("the harvests list failing keeps the screens usable and offers a retry", { tag: "@visual" }, async ({ page }) => {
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
