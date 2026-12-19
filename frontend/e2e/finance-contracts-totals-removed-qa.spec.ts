import { expect, test, type Page } from "@playwright/test";

import {
  aTotalsGroup,
  aTotalsProduct,
} from "@/features/finance/test/contracts-totals";
import { HARVEST_ID, aContract } from "@/features/finance/test/factories";
import { aHarvest, aProduct, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { farm, horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { openTotals } from "./support/totals";

const product = aProduct({ name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });
const farmOwner = { ...farm, membership: owner.membership };

type Answer = { status?: number; kind?: string; groups?: ReturnType<typeof aTotalsGroup>[] };
let queries: URLSearchParams[] = [];

async function open(page: Page, path: string, answer: (query: URLSearchParams) => Answer, company = owner) {
  queries = [];
  await storeActiveCompany(page, company.id);
  await mockApi(page, {
    ...signedIn({ companies: [owner, farmOwner] }),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /contracts": (request) => {
      const query = new URL(request.url()).searchParams;
      return { status: 200, body: pageOf(query.get("per_page") === "1" ? [] : [aContract({ number: "004/2026" })], 20) };
    },
    "GET /finance/reports/contracts-totals": (request) => {
      const query = new URL(request.url()).searchParams;
      queries.push(query);
      const result = answer(query);
      if (result.status && result.status !== 200) {
        return {
          status: result.status,
          body: { error: { code: "internal", message: "Falhou no servidor.", field: null } },
        };
      }
      return {
        status: 200,
        body: { company_kind: result.kind ?? "grain_merchant", groups: result.groups ?? [aTotalsGroup()] },
      };
    },
  });
  await page.goto(path);
  await openTotals(page);
  await waitForHydration(page);
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

async function clean(page: Page) {
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  await waitForAnimations(page);
  expect(await wcagViolations(page)).toEqual([]);
}


const base = aTotalsProduct();
const groups = () => [
  aTotalsGroup({
    harvest_id: "00000000-0000-4000-8000-0000000000c1",
    harvest_name: "",
    products: [
      { ...base, product_id: "00000000-0000-4000-8000-0000000000d1", product_name: "" },
      { ...base, product_id: "00000000-0000-4000-8000-0000000000d2", product_name: "" },
      { ...base, product_id: "00000000-0000-4000-8000-0000000000d3", product_name: "Soja" },
    ],
  }),
  aTotalsGroup({
    products: [{ ...base, product_id: "00000000-0000-4000-8000-0000000000d4", product_name: "" }],
  }),
];

test.describe("Contracts totals removed names (QA)", () => {
  test("removed safra and products read as labels, no empty heading, no position link, axe clean", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/comercial/contratos", () => ({ groups: groups() }));
    await expect(page.getByRole("heading", { level: 3, name: "Safra removida" })).toBeVisible();
    for (const trigger of await page.getByRole("heading", { level: 3 }).all()) {
      await expect(trigger).not.toHaveText("");
      const button = trigger.getByRole("button");
      if ((await button.getAttribute("aria-expanded")) === "false") await button.click();
    }
    await expect(page.getByRole("heading", { level: 4, name: "Produto removido" })).toHaveCount(3);
    await expect(page.getByRole("region", { name: "Produto removido, Safra removida" })).toHaveCount(2);
    await expect(page.getByRole("region", { name: "Produto removido, Soja 2025/26" })).toHaveCount(1);
    await expect(page.getByRole("link", { name: "Ver posição da safra" })).toHaveCount(0);
    if (!isPhone(page)) {
      await expect(page.getByRole("table", { name: /Totais de Produto removido em uma safra removida/ })).toHaveCount(2);
      await expect(page.getByRole("table", { name: /Totais de Produto removido na safra Soja 2025\/26/ })).toHaveCount(1);
    }
    await clean(page);
  });
});
