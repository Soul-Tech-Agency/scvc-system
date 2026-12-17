import { writeFileSync } from "node:fs";

import { expect, test, type Page } from "@playwright/test";

import { anExpenseCategory, anExpenseReport, sumOf } from "@/features/finance/test/expense-report";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const PDF_DIR = process.env.E2E_PDF_DIR;

function pageCount(pdf: Buffer): number {
  return (pdf.toString("latin1").match(/\/Type\s*\/Page(?!s)/g) ?? []).length;
}

const manyCategories = Array.from({ length: 40 }, (_, index) =>
  anExpenseCategory({
    category_id: `01960000-0000-7000-8000-${String(index).padStart(12, "0")}`,
    category_name: `Categoria ${index + 1}`,
    paid: 100_000 * (index + 1),
    due: 100_000 * (index + 1),
    previous_paid: 90_000 * (index + 1),
    year_before_paid: 80_000 * (index + 1),
    offset_paid: 0,
  }),
);
const personnel = { paid: 6_240_000, due: 6_240_000, previous_paid: 6_030_000, year_before_paid: 5_840_000, offset_paid: 0 };

async function openPrint(page: Page, report: ReturnType<typeof anExpenseReport>) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /finance/reports/expenses": () => ({ status: 200, body: { data: report } }),
  });
  await page.goto("/financeiro/relatorio-de-gastos/imprimir?periodo=mes&mes=2026-10");
  await expect(page.getByRole("button", { name: "Imprimir" })).toBeEnabled({ timeout: 120_000 });
  await page.emulateMedia({ media: "print", colorScheme: "light" });
}

async function printA4(page: Page, name: string): Promise<Buffer> {
  const pdf = await page.pdf({ format: "A4", preferCSSPageSize: true, printBackground: false });
  if (PDF_DIR) writeFileSync(`${PDF_DIR}/${name}.pdf`, pdf);
  return pdf;
}

test.describe("expense report print (A4)", () => {
  test.skip(() => test.info().project.name !== "desktop", "PDF in Chromium desktop only");

  test("a typical month prints the summary on page 1 and the detail on page 2, no blank pages", async ({ page }) => {
    await openPrint(
      page,
      anExpenseReport({
        outside: {
          grain_purchase: { paid: 241_030_000, due: 241_030_000, previous_paid: 204_262_712, year_before_paid: 0 },
          withheld_taxes: { paid: 3_115_000, due: 3_115_000, previous_paid: 2_801_000, year_before_paid: 0 },
        },
      }),
    );
    expect(pageCount(await printA4(page, "expense-report-typical"))).toBe(2);
  });

  test("forty categories keep page 1 for the summary and add only detail pages", async ({ page }) => {
    await openPrint(
      page,
      anExpenseReport({
        categories: manyCategories,
        personnel,
        total: sumOf([...manyCategories, personnel]),
      }),
    );
    const pages = pageCount(await printA4(page, "expense-report-40-categories"));
    expect(pages).toBeGreaterThanOrEqual(3);
    expect(pages).toBeLessThanOrEqual(4);
  });
});

test.describe("expense report print page on a phone", () => {
  test.skip(() => test.info().project.name !== "desktop", "sets its own phone widths");

  for (const width of [360, 320]) {
    test(`at ${width} px the page does not scroll sideways; the tables scroll in their own region`, { tag: "@visual" }, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await storeActiveCompany(page, owner.id);
      await mockApi(page, {
        ...signedIn(),
        "GET /finance/reports/expenses": () => ({ status: 200, body: { data: anExpenseReport() } }),
      });
      await page.goto("/financeiro/relatorio-de-gastos/imprimir?periodo=mes&mes=2026-10");
      await expect(page.getByRole("button", { name: "Imprimir" })).toBeEnabled({ timeout: 120_000 });

      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      const categories = page.getByRole("region", { name: "Gastos por categoria" });
      await categories.focus();
      await expect(categories).toBeFocused();
      expect(await categories.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
      expect(await wcagViolations(page)).toEqual([]);
    });
  }
});
