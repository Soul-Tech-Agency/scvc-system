import { expect, test, type Page } from "@playwright/test";

import { HARVEST_ID, aContract, sacks } from "@/features/finance/test/factories";
import { aHarvest, aProduct, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const product = aProduct({ name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });

const contracts = [
  aContract({ id: "c-empty", number: "001/2026", kind: "sale", quantity: sacks(1000), covered: 0 }),
  aContract({ id: "c-partial", number: "002/2026", kind: "sale", quantity: sacks(1000), covered: sacks(250) }),
  aContract({ id: "c-almost", number: "003/2026", kind: "sale", quantity: sacks(1000), covered: sacks(996) }),
  aContract({ id: "c-tiny", number: "004/2026", kind: "sale", quantity: sacks(1000), covered: sacks(5) }),
  aContract({ id: "c-full", number: "005/2026", kind: "purchase", quantity: sacks(1000), covered: sacks(1000) }),
  aContract({ id: "c-none", number: "006/2026", kind: "purchase", quantity: sacks(1000), covered: 0 }),
];

async function open(page: Page) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /contracts": (request) => {
      const query = new URL(request.url()).searchParams;
      return { status: 200, body: pageOf(query.get("per_page") === "1" ? [] : contracts, contracts.length) };
    },
    "GET /finance/reports/contracts-totals": () => ({ status: 200, body: { company_kind: "grain_merchant", groups: [] } }),
  });
  await page.goto("/comercial/contratos");
  await waitForHydration(page);
}

test.describe("Contract coverage bar", () => {
  test("shows the bar, words and figures per state, without a sideways scroll, accessible", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    const bars = page.getByRole("img", { name: /^(Cobertura|Nenhuma cobertura|Coberto|Com destino|Sem destino)/ }).filter({ visible: true });
    await expect(bars).toHaveCount(contracts.length);
    await expect(page.getByRole("img", { name: "Cobertura: 250,00 de 1.000,00 sacas, 25%" }).filter({ visible: true })).toHaveCount(1);
    await expect(page.getByRole("img", { name: "Cobertura: 996,00 de 1.000,00 sacas, 99%" }).filter({ visible: true })).toHaveCount(1);
    await expect(page.getByRole("img", { name: "Com destino: 1.000,00 de 1.000,00 sacas, 100%" }).filter({ visible: true })).toHaveCount(1);
    await expect(page.getByText("250,00 de 1.000,00 sc · 25%").filter({ visible: true })).toHaveCount(1);
    await expect(page.getByText("5,00 de 1.000,00 sc · menos de 1%").filter({ visible: true })).toHaveCount(1);
    await expect(page.getByText("Nenhuma cobertura", { exact: true }).filter({ visible: true })).toHaveCount(1);
    await expect(page.getByText("Sem destino", { exact: true }).filter({ visible: true })).toHaveCount(1);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the 99% bar stays short of full and the bar is at most 12 rem", async ({ page }) => {
    await open(page);
    const bar = page.getByRole("img", { name: /99%/ }).filter({ visible: true });
    const fill = bar.getByTestId("coverage-fill");
    const [barBox, fillBox] = [await bar.boundingBox(), await fill.boundingBox()];
    expect(barBox?.width ?? 0).toBeLessThanOrEqual(192.5);
    expect(fillBox?.width ?? 0).toBeLessThan((barBox?.width ?? 0) - 0.5);
  });
});
