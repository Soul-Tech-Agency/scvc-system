import { expect, test, type Page } from "@playwright/test";

import { TITLE_ID, aCategory, aSettlement, aTitle, anAccount, someSettings } from "@/features/finance/test/factories";
import { documentsOf } from "@/test/finance-documents/factories";
import { aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

type T = ReturnType<typeof aTitle>;
const base = aTitle({
  has_settlements: true,
  settlements: [{ ...aSettlement({ settled_on: "2026-11-13" }), documents_count: 0, receipt_missing: true }],
  indicators: { missing_receipt: true, missing_invoice: false, receipt_mismatch: true },
  documents_count: 0,
} as unknown as Parameters<typeof aTitle>[0]);

function api(title: T): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ name: "CPFL" }) } }),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings() } }),
    "GET /titles": () => ({ status: 200, body: { data: [title], meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 0, overdue_amount: 0 } } } }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
    "GET /titles/*/documents": () => ({ status: 200, body: { data: documentsOf({ own: [], settlements: [] }) } }),
    "GET /documents/duplicates": () => ({ status: 200, body: { duplicates: [], restricted_count: 0 } }),
    "GET /withdrawals": () => ({ status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }),
  };
}

const WIDTHS = [320, 360, 768, 1023, 1024, 1279, 1280, 1440, 1920];
const KINDS = [
  { name: "a pagar", path: "contas-a-pagar", title: base },
  { name: "a receber", path: "contas-a-receber", title: { ...base, kind: "receivable" } as T },
];

async function open(page: Page, path: string, title: T) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, api(title));
  await page.goto(path);
  await waitForHydration(page);
}

for (const kind of KINDS) {
  for (const width of WIDTHS) {
    test(`${kind.name}: the conta page at ${width} px`, { tag: "@visual" }, async ({ page }) => {
      test.setTimeout(120_000);
      await page.setViewportSize({ width, height: 900 });
      await open(page, `/financeiro/${kind.path}/${TITLE_ID}`, kind.title);
      await expect(page.getByRole("heading", { level: 2, name: "Baixas" })).toBeVisible();
      const baixas = page.locator("section").filter({ has: page.getByRole("heading", { level: 2, name: "Baixas" }) }).first();
      const tables = await baixas.getByRole("table").count();
      const estornar = page.getByRole("button", { name: /Estornar a baixa/ }).first();
      await expect(estornar).toBeVisible();
      const box = (await estornar.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(width);
      const sizes = await baixas.evaluate((el) => ({ scroll: el.scrollWidth, client: el.clientWidth, outer: el.getBoundingClientRect().width }));
      const region = page.getByRole("region", { name: "Baixas da conta" });
      let regionSizes: { scroll: number; client: number } | null = null;
      if (await region.count()) regionSizes = await region.evaluate((el) => ({ scroll: el.scrollWidth, client: el.clientWidth }));
      const widths = await page.evaluate(() =>
        [...document.querySelectorAll("main section, main h1")].slice(0, 12).map((el) => `${el.tagName}:${(el.querySelector("h2")?.textContent ?? el.textContent ?? "").trim().slice(0, 24)}:${Math.round(el.getBoundingClientRect().width)}`),
      );
      console.log(`W ${kind.name} ${width} | tables=${tables} baixas=${Math.round(sizes.outer)} region=${JSON.stringify(regionSizes)} | ${widths.join(" ; ")}`);
      if (width >= 1280) {
        expect(tables).toBe(1);
        expect(regionSizes).not.toBeNull();
        expect(regionSizes!.scroll).toBe(regionSizes!.client);
        const redo = page.getByRole("button", { name: /Corrigir a baixa/ }).first();
        if (await redo.count()) await expect(redo).toBeVisible();
      } else {
        expect(tables).toBe(0);
      }
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      await page.mouse.move(0, 0);
      expect(await wcagViolations(page)).toEqual([]);
    });
  }
}
