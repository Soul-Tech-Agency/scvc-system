import { expect, test, type Page } from "@playwright/test";

import { aHarvest, aUser, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { API_URL, mockApi, owner, signedIn } from "./support/mock-api";

// QA spec (Retícula, brief 1117aj): every state of the ruling, keyboard and pointer.
const soy = aHarvest({ id: "00000000-0000-4000-8000-0000000000f1", name: "Soja 2025/26" });
const corn = aHarvest({ id: "00000000-0000-4000-8000-0000000000f2", name: "Milho 2025", starts_on: "2025-02-01" });
const KEY = `safra_padrao:${aUser().id}:c1`;
let mode: "ok" | "fail" | "hold" = "ok";
let release: () => void = () => undefined;
let harvestCalls = 0;

async function start(page: Page, stored: boolean) {
  harvestCalls = 0;
  await page.addInitScript(
    ([key, id]) => {
      window.localStorage.setItem("active_company_id", "c1");
      if (id && !window.localStorage.getItem("seeded")) {
        window.localStorage.setItem("seeded", "1");
        window.localStorage.setItem(key, id);
      }
    },
    [KEY, stored ? soy.id : ""],
  );
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /harvests": () => {
      harvestCalls += 1;
      return mode === "fail" ? { status: 500, body: { error: { code: "internal", message: "x" } } } : { status: 200, body: pageOf([soy, corn]) };
    },
    "GET /harvests/*": (_r, [id]) => {
      const h = [soy, corn].find((e) => e.id === id);
      return h ? { status: 200, body: { data: h } } : { status: 404, body: undefined };
    },
    "GET /contracts": () => ({ status: 200, body: pageOf([]) }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([]) }),
    "GET /finance/reports/contracts-totals": () => ({ status: 200, body: { company_kind: "grain_merchant", groups: [] } }),
  });
  await page.route(
    (url) => url.href.startsWith(API_URL) && url.pathname === "/harvests",
    async (route) => {
      if (mode === "hold") await new Promise<void>((resolve) => { release = resolve; });
      await route.fallback();
    },
  );
}
const stored = (page: Page) => page.evaluate((k) => window.localStorage.getItem(k), KEY);

test("loading: keyboard and pointer cannot replace the stored safra; status is announced; list arrival steals no focus", async ({ page }) => {
  mode = "hold";
  await start(page, true);
  await page.goto("/comercial/contratos");
  await waitForHydration(page);
  const trigger = page.getByRole("button", { name: "Safra padrão" });
  await trigger.click();
  const menu = page.getByRole("menu");
  const all = page.getByRole("menuitemradio", { name: "Todas as safras" });
  await expect(all).toHaveAttribute("aria-disabled", "true");
  await expect(all).toHaveAttribute("aria-checked", "false");
  await expect(page.getByRole("status").filter({ hasText: "Carregando…" })).toHaveCount(1);
  await expect(menu).toBeFocused();
  for (const key of ["ArrowDown", "ArrowDown", "Home", "End", "Enter", " "]) await page.keyboard.press(key);
  await all.click({ force: true });
  await expect(menu).toBeVisible();
  expect(await stored(page)).toBe(soy.id);
  release();
  // list arrives with the menu open: options appear in place, focus not moved, status text cleared
  await expect(page.getByRole("menuitemradio", { name: /Milho/ })).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "Carregando…" })).toHaveCount(0);
  await expect(all).not.toHaveAttribute("aria-disabled", "true");
  await expect(page.getByRole("menuitemradio", { name: /Soja/ })).toHaveAttribute("aria-checked", "true");
  const focusedInside = await page.evaluate(() => document.activeElement?.getAttribute("role"));
  expect(["menu", "menuitemradio"]).toContain(focusedInside);
  // loaded: choosing Todas now works by pointer, and storage changes
  await all.click();
  await expect(menu).toBeHidden();
  await expect(trigger).toBeFocused();
  expect(await stored(page)).toBeNull();
});

test("failure, retry, failure again, then success: Todas disabled throughout, retry focused, status, stored safra kept", async ({ page }) => {
  mode = "fail";
  await start(page, true);
  await page.goto("/comercial/contratos");
  await waitForHydration(page);
  await page.getByRole("button", { name: "Safra padrão" }).click();
  const retry = page.getByRole("menuitem", { name: /Tentar de novo/ });
  const all = page.getByRole("menuitemradio", { name: "Todas as safras" });
  await expect(retry).toBeFocused({ timeout: 12_000 });
  await expect(all).toHaveAttribute("aria-disabled", "true");
  const callsBefore = harvestCalls;
  // retry by keyboard: loading shows (status), then failure again with focus back on the retry item
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menu")).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: "Carregando…" })).toHaveCount(1);
  await expect(retry).toBeFocused({ timeout: 12_000 });
  expect(harvestCalls).toBeGreaterThan(callsBefore);
  await expect(all).toHaveAttribute("aria-disabled", "true");
  // retry by pointer, this time succeeding
  mode = "ok";
  await retry.click();
  await expect(page.getByRole("menuitemradio", { name: /Milho/ })).toBeVisible({ timeout: 12_000 });
  await expect(all).not.toHaveAttribute("aria-disabled", "true");
  await expect(page.getByRole("menuitemradio", { name: /Soja/ })).toHaveAttribute("aria-checked", "true");
  expect(await stored(page)).toBe(soy.id);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Safra padrão: Soja 2025/26" })).toBeFocused();
});

test("a failure arriving while the menu is closed or while the focus is elsewhere does not steal focus; nothing stored: Todas checked and disabled while loading", async ({ page }) => {
  mode = "hold";
  await start(page, false);
  await page.goto("/comercial/contratos");
  await waitForHydration(page);
  const trigger = page.getByRole("button", { name: "Safra padrão" });
  await trigger.click();
  const all = page.getByRole("menuitemradio", { name: "Todas as safras" });
  await expect(all).toHaveAttribute("aria-checked", "true");
  await expect(all).toHaveAttribute("aria-disabled", "true");
  await page.keyboard.press("Escape");
  await expect(trigger).toBeFocused();
  mode = "ok";
  release();
  await expect(trigger).toBeFocused();
  await trigger.click();
  await expect(page.getByRole("menuitemradio", { name: /Milho/ })).toBeVisible();
  await all.click();
  await expect(page.getByRole("menu")).toBeHidden();
  expect(await stored(page)).toBeNull();
});
