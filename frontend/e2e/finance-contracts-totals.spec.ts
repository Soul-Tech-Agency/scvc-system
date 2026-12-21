import { expect, test, type Page } from "@playwright/test";

import { aTotalsGroup, aTotalsProduct } from "@/features/finance/test/contracts-totals";
import { HARVEST_ID, aContract } from "@/features/finance/test/factories";
import { aHarvest, aProduct, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { openTotals } from "./support/totals";

const product = aProduct({ name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });
const milho = aTotalsGroup({
  harvest_id: "00000000-0000-4000-8000-0000000000b2",
  harvest_name: "Milho 2024/25",
  products: [aTotalsProduct({ product_name: "Milho" })],
});
let queries: URLSearchParams[] = [];

async function open(page: Page, path: string, groups = [aTotalsGroup(), milho]) {
  queries = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /contracts": (request) => {
      const query = new URL(request.url()).searchParams;
      return { status: 200, body: pageOf(query.get("per_page") === "1" ? [] : [aContract({ number: "004/2026" })], 20) };
    },
    "GET /finance/reports/contracts-totals": (request) => {
      queries.push(new URL(request.url()).searchParams);
      return { status: 200, body: { company_kind: "grain_merchant", groups } };
    },
  });
  await page.goto(path);
  await openTotals(page);
  await waitForHydration(page);
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

test.describe("Contracts totals", () => {
  test("the panel answers in sacks and R$, without a sideways scroll, accessible", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/comercial/contratos");
    await expect(page.getByRole("heading", { level: 2, name: "Totais dos contratos" })).toBeVisible();
    const block = page.getByRole("region", { name: "Soja, Soja 2025/26" });
    await expect(block.getByText("Mais venda do que compra").filter({ visible: true }).first()).toBeVisible();
    await expect(block.getByText("faltam 500,00 sc").filter({ visible: true }).first()).toBeVisible();
    await expect(block.getByText("R$ 490.800,00").filter({ visible: true }).first()).toBeVisible();
    if (isPhone(page)) {
      await expect(page.getByRole("table", { name: /Totais de Soja/ })).toBeHidden();
      await expect(page.getByRole("heading", { level: 5, name: "Em R$" })).toBeVisible();
      await expect(page.getByText("A situação é só em sacas.")).toBeVisible();
    } else {
      await expect(page.getByRole("table", { name: /Totais de Soja/ })).toBeVisible();
      await expect(page.getByText("Só em sacas", { exact: true })).toBeVisible();
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the older safra is closed with its summary line and opens by its button", async ({ page }) => {
    await open(page, "/comercial/contratos");
    const trigger = page.getByRole("button", { name: /Milho 2024\/25/ });
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
    await expect(trigger).toContainText("Venda 4.500,00 sc");
    if (isPhone(page)) {
      const box = await trigger.boundingBox();
      expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.99);
    }
    await trigger.click();
    await expect(trigger).toHaveAttribute("aria-expanded", "true");
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("a filter reloads the totals with the same filter", async ({ page }) => {
    await open(page, "/comercial/contratos?assinado=nao&situacao=todos");
    await expect.poll(() => queries.some((query) => query.get("signed") === "false" && query.get("status") === null)).toBe(true);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("the home card shows the open situation and links to the filtered list", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/");
    const card = page.getByRole("region", { name: "Contratos: compra e venda" });
    await expect(card).toBeVisible();
    await expect(card.getByText("faltam 500,00 sc").first()).toBeVisible();
    await expect(card.getByRole("link", { name: "Ver contratos de Soja 2025/26" })).toHaveAttribute(
      "href",
      /\/comercial\/contratos\?safra=.*&produto=/,
    );
    expect(queries.at(-1)?.get("status")).toBe("open");
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("at 768 px the two Situação badges and the R$ note do not overlap", async ({ page }) => {
    test.skip(isPhone(page), "table widths");
    await page.setViewportSize({ width: 768, height: 1024 });
    await open(page, "/comercial/contratos");
    const row = page.getByRole("row", { name: /^Situação/ });
    await expect(row).toBeVisible();
    const boxes = [];
    for (const locator of [row.locator('[data-slot="badge"]').nth(0), row.locator('[data-slot="badge"]').nth(1), row.getByText("Só em sacas", { exact: true })]) {
      boxes.push((await locator.boundingBox())!);
    }
    for (let i = 0; i < boxes.length; i += 1) {
      for (let j = i + 1; j < boxes.length; j += 1) {
        const a = boxes[i]!;
        const b = boxes[j]!;
        const overlap = a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
        expect(overlap).toBe(false);
      }
    }
    for (const badge of await row.locator('[data-slot="badge"]').all()) {
      expect(await badge.evaluate((node) => node.scrollWidth <= node.clientWidth + 1)).toBe(true);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("a collapsed safra with two products grows and does not print over the next block", async ({ page }) => {
    const two = aTotalsGroup({
      harvest_id: "00000000-0000-4000-8000-0000000000b3",
      harvest_name: "Safra 2023/24",
      products: [
        aTotalsProduct({ product_name: "Milho" }),
        aTotalsProduct({ product_id: "00000000-0000-4000-8000-0000000000a2", product_name: "Trigo" }),
      ],
    });
    await open(page, "/comercial/contratos", [aTotalsGroup(), two]);
    const trigger = page.getByRole("button", { name: /Safra 2023\/24/ });
    await expect(trigger).toContainText("Trigo:");
    const button = (await trigger.boundingBox())!;
    const lines = (await trigger.locator("span[class*='text-muted-foreground'] > span").last().boundingBox())!;
    expect(lines.y + lines.height).toBeLessThanOrEqual(button.y + button.height + 1);
    const note = (await page.getByText(/Os valores são brutos/).boundingBox())!;
    expect(button.y + button.height).toBeLessThanOrEqual(note.y + 1);
  });
});
