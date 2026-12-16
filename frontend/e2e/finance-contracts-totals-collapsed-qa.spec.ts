import { expect, test, type Page } from "@playwright/test";

import { aFigure, aSide, aTotalsGroup, aTotalsProduct } from "@/features/finance/test/contracts-totals";
import { HARVEST_ID, aContract } from "@/features/finance/test/factories";
import { aHarvest, aProduct, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { farm, horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const product = aProduct({ name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });
const farmOwner = { ...farm, membership: owner.membership };

type Answer = { kind?: string; groups?: ReturnType<typeof aTotalsGroup>[] };

async function load(page: Page, path: string, answer: Answer, company = owner, seen?: (query: URLSearchParams) => void) {
  await storeActiveCompany(page, company.id);
  await mockApi(page, {
    ...signedIn({ companies: [owner, farmOwner] }),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /contracts": () => ({ status: 200, body: pageOf([aContract({ number: "004/2026" })], 20) }),
    "GET /finance/reports/contracts-totals": (request) => {
      seen?.(new URL(request.url()).searchParams);
      return {
      status: 200,
      body: { company_kind: answer.kind ?? "grain_merchant", groups: answer.groups ?? [aTotalsGroup()] },
      };
    },
  });
  await page.goto(path);
  await waitForHydration(page);
  const region = page.getByRole("region", { name: "Totais dos contratos" });
  await region.getByRole("button", { name: /totais dos contratos/ }).waitFor();
  await region.locator('[data-slot="skeleton"]').first().waitFor({ state: "detached" });
  return region;
}

const zeroSide = aSide(aFigure(0, 0), aFigure(0, 0));

test.describe("Contracts totals, collapsed line (QA 626a r2)", () => {
  test("the collapsed bar: one line, summary as description, keyboard and focus, no axe violations", { tag: "@visual" }, async ({ page }) => {
    const region = await load(page, "/comercial/contratos", {});
    const trigger = region.getByRole("button", { name: "Ver totais dos contratos" });
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
    const summaryId = await trigger.getAttribute("aria-describedby");
    expect(summaryId).toBeTruthy();
    const summary = page.locator(`[id="${summaryId}"]`);
    await expect(summary).toContainText("Venda");
    await expect(region.getByRole("table")).toHaveCount(0);
    await expect(region.getByText("Totais dos contratos", { exact: true })).toBeVisible();
    const box = (await region.boundingBox())!;
    console.log(`COLLAPSED w=${page.viewportSize()?.width} height=${Math.round(box.height)} summary="${await summary.innerText()}"`);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await trigger.focus();
    await page.keyboard.press("Enter");
    const hide = region.getByRole("button", { name: /Ocultar totais/ });
    await expect(hide).toHaveAttribute("aria-expanded", "true");
    await expect(hide).toBeFocused();
    await expect(summary).toHaveCount(0);
    await page.keyboard.press("Space");
    await expect(region.getByRole("button", { name: "Ver totais dos contratos" })).toBeFocused();
    await expect(region.getByRole("button", { name: "Ver totais dos contratos" })).toHaveAttribute("aria-expanded", "false");
  });

  test("Abertos with only closed contracts reads 'Nenhum contrato aberto' with no zeros", async ({ page }) => {
    const only = aTotalsProduct({
      open: { sale: zeroSide, purchase: zeroSide },
      closed: { sale: aFigure(500, 50_000_00), purchase: aFigure(200, 20_000_00) },
      situation: null,
    });
    const region = await load(page, "/comercial/contratos", { groups: [aTotalsGroup({ products: [only] })] });
    const text = (await region.locator("p").first().innerText()).trim();
    console.log(`ONLY-CLOSED summary="${text}"`);
    expect(text).toBe("Nenhum contrato aberto");
    await region.getByRole("button", { name: "Ver totais dos contratos" }).click();
    await expect(region.getByText("Nenhum contrato aberto.").first()).toBeVisible();
    await expect(region.getByText(/Compra e venda equilibradas/)).toHaveCount(0);
  });

  test("the closed filter keeps its figures on the collapsed line", async ({ page }) => {
    const closed = aTotalsProduct({ open: { sale: null, purchase: null }, situation: null, situation_unavailable: "closed_only" });
    const region = await load(page, "/comercial/contratos?situacao=closed", { groups: [aTotalsGroup({ products: [closed] })] });
    const text = (await region.locator("p").first().innerText()).trim();
    console.log(`CLOSED summary="${text}"`);
    expect(text).not.toContain("Nenhum contrato aberto");
    expect(text).toMatch(/Compra/);
  });

  test("a farm ignores tipo=purchase (always sale) and its empty line is 'Nenhum contrato · Venda 0,00 sc'", async ({ page }) => {
    let kind: string | null = null;
    const region = await load(page, "/comercial/contratos?tipo=purchase", { kind: "farm", groups: [] }, farmOwner, (query) => {
      kind = query.get("kind");
    });
    const text = (await region.locator("p").first().innerText()).trim();
    console.log(`FARM-EMPTY summary="${text}" kind=${kind}`);
    expect(kind).toBe("sale");
    expect(text.replace(/\s/g, " ")).toBe("Nenhum contrato · Venda 0,00 sc");
  });
});
