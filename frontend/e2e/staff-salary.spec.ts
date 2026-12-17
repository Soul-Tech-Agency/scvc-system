import { expect, test } from "@playwright/test";

import { anEmployee } from "@/features/staff/test/factories";
import { aLaunch } from "@/features/staff/test/salary-helpers";
import { aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const CATEGORY = "01960000-0000-7000-8000-00000000ca01";
const categories = pageOf([
  { id: CATEGORY, name: "Salários", kind: "expense", system_key: null, created_at: "2026-10-01T12:00:00Z", deleted_at: null },
]);

test("the employee page lists the launched months and has no horizontal scroll", { tag: "@visual" }, async ({ page }) => {
  const employee = anEmployee({ salary: 250000, salary_due_rule: "fifth_business_day", salary_category_name: "Salários" });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/*": () => ({ status: 200, body: { data: employee } }),
    "GET /employees/*/salary-launches": () => ({
      status: 200,
      body: pageOf([
        aLaunch({ id: "l1", due_month: "2026-12", reference_month: "2026-11", due_on: "2026-12-05", title_next_due_on: "2026-12-05" }),
        aLaunch({ id: "l2", due_month: "2020-01", reference_month: "2019-12", due_on: "2020-01-07", title_next_due_on: "2020-01-07", title_overdue: true }),
      ]),
    }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner() } }),
  });
  await page.goto(`/funcionarios/${employee.id}`);
  await waitForHydration(page);

  await expect(page.getByRole("heading", { name: "Salário lançado" })).toBeVisible();
  await expect(page.getByText("Vencida").and(page.locator(":visible")).first()).toBeVisible();
  await expect(page.getByText("Em aberto").and(page.locator(":visible")).first()).toBeVisible();
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
});

test("the form takes a PJ through the salary step", { tag: "@visual" }, async ({ page }) => {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /employees": () => ({ status: 200, body: pageOf([]) }),
    "GET /categories": () => ({ status: 200, body: categories }),
    "GET /employees/salary-preview": () => ({
      status: 200,
      body: { data: { today: "2026-11-05", paid_reference_month: null, months: [{ reference_month: "2026-10", due_month: "2026-11", due_on: "2026-11-10", overdue: false }, { reference_month: "2026-11", due_month: "2026-12", due_on: "2026-12-10", overdue: false }] } },
    }),
  });
  await page.goto("/funcionarios/novo");
  await waitForHydration(page);
  await page.getByLabel("CPF ou CNPJ").fill("11222333000181");
  await page.getByLabel("Nome").fill("Marcos Consultoria");
  await page.getByLabel("Celular").fill("14999999999");
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByRole("radio", { name: /PJ/ }).click();
  await page.getByLabel("Função").fill("Manutenção");
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByLabel("Salário mensal").fill("4000");
  await page.getByRole("combobox", { name: /Dia do pagamento/ }).click();
  await page.getByRole("option", { name: "10", exact: true }).click();
  await page.getByRole("combobox", { name: /Categoria do salário/ }).click();
  await page.getByRole("option", { name: "Salários" }).click();
  await expect(page.getByText("Vencimentos: 10/11/2026 e 10/12/2026.")).toBeVisible();
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
});
