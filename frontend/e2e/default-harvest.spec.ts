import { expect, test, type Page } from "@playwright/test";

import { aCompany, aHarvest, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn } from "./support/mock-api";

const second = aCompany({ id: "c3", name: "Cerealista Dois Irmãos", document: "11444777000161" });
const soy = aHarvest({ id: "00000000-0000-4000-8000-0000000000f1", name: "Soja 2025/26" });
const corn = aHarvest({ id: "00000000-0000-4000-8000-0000000000f2", name: "Milho 2025", starts_on: "2025-02-01" });
const wheat = aHarvest({ id: "00000000-0000-4000-8000-0000000000f3", name: "Trigo 2026" });
const harvestsOf: Record<string, ReturnType<typeof aHarvest>[]> = { c1: [soy, corn], c3: [wheat] };

type Seen = { path: string; company: string; query: URLSearchParams };
let seen: Seen[] = [];

function record(request: { url: () => string; headers: () => Record<string, string> }) {
  const url = new URL(request.url());
  seen.push({ path: url.pathname, company: request.headers()["x-company-id"] ?? "", query: url.searchParams });
}

function harvestParamsOf(path: string, company = "c1"): (string | null)[] {
  return seen.filter((each) => each.path === path && each.company === company).map((each) => each.query.get("harvest_id"));
}

async function lastHarvestOf(page: Page, path: string, company = "c1"): Promise<string | null | undefined> {
  await page.waitForLoadState("networkidle", { timeout: 15_000 }).catch(() => undefined);
  return harvestParamsOf(path, company).at(-1);
}

async function start(page: Page, path = "/comercial/contratos") {
  seen = [];
  await page.addInitScript(() => {
    if (!window.localStorage.getItem("active_company_id")) window.localStorage.setItem("active_company_id", "c1");
  });
  await mockApi(page, {
    ...signedIn({ companies: [owner, second] }),
    "GET /harvests": (request) => ({
      status: 200,
      body: pageOf(harvestsOf[request.headers()["x-company-id"] ?? ""] ?? []),
    }),
    "GET /harvests/*": (_request, [id]) => {
      const harvest = [soy, corn, wheat].find((each) => each.id === id);
      return harvest ? { status: 200, body: { data: harvest } } : { status: 404, body: undefined };
    },
    "GET /contracts": (request) => {
      record(request);
      return { status: 200, body: pageOf([]) };
    },
    "GET /stock-balances": (request) => {
      record(request);
      return { status: 200, body: pageOf([]) };
    },
    "GET /finance/reports/contracts-totals": () => ({
      status: 200,
      body: { company_kind: "grain_merchant", groups: [] },
    }),
  });
  await page.goto(path);
  await waitForHydration(page);
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

async function chooseDefault(page: Page, name: string) {
  await page.getByRole("button", { name: /^Safra padrão/ }).click();
  await page.getByRole("menuitemradio", { name: new RegExp(name) }).click();
  await expect(page.getByRole("menu")).toBeHidden();
}

async function switchTo(page: Page, from: string, to: string) {
  const header = page.locator("header");
  await header.getByRole("button", { name: new RegExp(from) }).click();
  await page.getByRole("dialog", { name: "Companhias" }).getByRole("button", { name: new RegExp(to) }).click();
  await expect(header.getByRole("button", { name: new RegExp(to) })).toBeVisible();
}

test.describe("Default harvest", () => {
  test("chosen next to the company, it preselects the safra filter on every list", { tag: "@visual" }, async ({ page }) => {
    await start(page);
    await expect.poll(() => lastHarvestOf(page, "/contracts"), { timeout: 15_000 }).toBeNull();

    await page.getByRole("button", { name: "Safra padrão" }).click();
    await expect(page.getByRole("menuitemradio", { name: "Todas as safras" })).toHaveAttribute("aria-checked", "true");
    await waitForAnimations(page);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole("menuitemradio", { name: /Milho 2025/ }).click();

    await expect(page.getByRole("button", { name: "Safra padrão: Milho 2025" })).toBeVisible();
    await expect.poll(() => lastHarvestOf(page, "/contracts"), { timeout: 15_000 }).toBe(corn.id);
    if (isPhone(page)) {
      await expect(page.getByRole("button", { name: "Safra: Milho 2025 (remover filtro)" })).toBeVisible();
    } else {
      await expect(page.getByRole("combobox", { name: "Safra: Milho 2025" })).toBeVisible();
    }

    await page.goto("/estoque/saldos");
    await waitForHydration(page);
    await expect.poll(() => lastHarvestOf(page, "/stock-balances"), { timeout: 15_000 }).toBe(corn.id);
    if (!isPhone(page)) await expect(page.getByRole("combobox", { name: "Safra: Milho 2025" })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("a safra changed on one screen leaves the default as it was", async ({ page }) => {
    await start(page);
    await chooseDefault(page, "Milho 2025");
    await expect.poll(() => lastHarvestOf(page, "/contracts"), { timeout: 15_000 }).toBe(corn.id);

    if (isPhone(page)) {
      await page.getByRole("button", { name: "Safra: Milho 2025 (remover filtro)" }).click();
    } else {
      await page.getByRole("combobox", { name: "Safra: Milho 2025" }).click();
      await page.getByRole("option", { name: "Todas as safras" }).click();
    }
    await expect(page).toHaveURL(/safra=todas/);
    if (isPhone(page)) {
      await expect(page.getByRole("button", { name: /^Safra: .* \(remover filtro\)$/ })).toHaveCount(0);
    } else {
      await expect(page.getByRole("combobox", { name: "Safra: Todas" })).toBeVisible();
    }
    await expect(page.getByRole("button", { name: "Safra padrão: Milho 2025" })).toBeVisible();

    await page.goto("/estoque/saldos");
    await waitForHydration(page);
    await expect.poll(() => lastHarvestOf(page, "/stock-balances"), { timeout: 15_000 }).toBe(corn.id);
  });

  test("a reload keeps the default", async ({ page }) => {
    await start(page);
    await chooseDefault(page, "Soja 2025/26");
    await page.reload();
    await waitForHydration(page);

    await expect(page.getByRole("button", { name: "Safra padrão: Soja 2025/26" })).toBeVisible();
    await expect.poll(() => lastHarvestOf(page, "/contracts"), { timeout: 15_000 }).toBe(soy.id);
  });

  test("each company keeps its own default", async ({ page }) => {
    await start(page);
    await chooseDefault(page, "Milho 2025");

    await switchTo(page, "Cerealista Boa Safra", "Cerealista Dois Irmãos");
    await page.goto("/comercial/contratos");
    await waitForHydration(page);
    await expect(page.getByRole("button", { name: "Safra padrão" })).toBeVisible();
    await expect.poll(() => lastHarvestOf(page, "/contracts", "c3"), { timeout: 15_000 }).toBeNull();
    await chooseDefault(page, "Trigo 2026");
    await expect.poll(() => lastHarvestOf(page, "/contracts", "c3"), { timeout: 15_000 }).toBe(wheat.id);

    await switchTo(page, "Cerealista Dois Irmãos", "Cerealista Boa Safra");
    await page.goto("/comercial/contratos");
    await waitForHydration(page);
    await expect(page.getByRole("button", { name: "Safra padrão: Milho 2025" })).toBeVisible();
    await expect.poll(() => lastHarvestOf(page, "/contracts", "c1"), { timeout: 15_000 }).toBe(corn.id);
  });
});
