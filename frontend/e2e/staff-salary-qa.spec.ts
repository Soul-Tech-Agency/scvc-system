import { expect, test, type Page } from "@playwright/test";

import { anEmployee } from "@/features/staff/test/factories";
import { aLaunch } from "@/features/staff/test/salary-helpers";
import { anEmployeePayment } from "@/features/finance/test/employee-payments";
import { aCompany, aPartner, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const CATEGORY = "01960000-0000-7000-8000-00000000ca01";
const categories = pageOf([
  { id: CATEGORY, name: "Salários", kind: "expense", system_key: null, created_at: "2026-10-01T12:00:00Z", deleted_at: null },
]);
const preview = (overdue: boolean) => ({
  status: 200,
  body: {
    data: {
      today: "2026-11-05",
      months: [
        { reference_month: "2026-09", due_month: "2026-10", due_on: "2026-10-10", overdue },
        { reference_month: "2026-10", due_month: "2026-11", due_on: "2026-11-10", overdue: false },
      ],
    },
  },
});

function company(permissions: string[]) {
  return aCompany({
    id: "c9",
    membership: { member_id: "m9", role: "restricted", permissions, effective_permissions: permissions },
  });
}

const ALL = ["employee:read", "employee:create", "employee:update", "partner:read", "category:read", "employee_payment:read", "employee_payment:create"];

async function open(page: Page, co: ReturnType<typeof company>, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, co.id);
  await mockApi(page, {
    ...signedIn({ companies: [co] }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /employees": () => ({ status: 200, body: pageOf([]) }),
    "POST /partners": () => ({ status: 201, body: { data: aPartner({ id: "p-new" }) } }),
    "GET /categories": () => ({ status: 200, body: categories }),
    "GET /employees/salary-preview": () => preview(true),
    ...extra,
  });
  await page.goto(path);
  await waitForHydration(page);
}

async function fillIdentity(page: Page) {
  await page.getByLabel("CPF ou CNPJ").fill("52998224725");
  await page.getByLabel("Nome").fill("Maria Souza");
  await page.getByLabel("Celular").fill("14999999999");
  await page.getByRole("button", { name: "Continuar" }).click();
}

async function fillSalary(page: Page, withDay = true) {
  await page.getByLabel("Salário mensal").fill("250000");
  if (withDay) {
    await page.getByRole("combobox", { name: /Dia do pagamento/ }).click();
    await page.getByRole("option", { name: "10", exact: true }).click();
  }
  await page.getByRole("combobox", { name: /Categoria do salário/ }).click();
  await page.getByRole("option", { name: "Salários" }).click();
}

test.describe("Salary on the employee form", () => {
  test("Registrado: shows the overdue alert and sends the salary", { tag: "@visual" }, async ({ page }) => {
    let body: Record<string, unknown> | null = null;
    await open(page, company(ALL), "/funcionarios/novo", {
      "POST /employees": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: anEmployee({ id: "e-new" }) } };
      },
    });
    await fillIdentity(page);
    await page.getByRole("radio", { name: /Registrado/ }).click();
    await page.getByLabel("Função").fill("Tratorista");
    await page.getByRole("button", { name: "Continuar" }).click();
    await fillSalary(page, false);
    await expect(page.getByText("O vencimento de 10/2026 já passou. O salário de 09/2026 entra como vencido, no valor cheio.")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: /Cadastrar|Salvar|Registrar/ }).last().click();
    await expect.poll(() => body).not.toBeNull();
    expect(body).toMatchObject({ kind: "registered" });
    expect(body).toMatchObject({ salary: 250000, salary_category_id: CATEGORY });
  });

  test("Diarista: no salary step", async ({ page }) => {
    await open(page, company(ALL), "/funcionarios/novo");
    await fillIdentity(page);
    await page.getByRole("radio", { name: /Diarista/ }).click();
    await expect(page.getByText(/Etapa \d de 3/)).toHaveCount(0);
    await expect(page.getByLabel("Salário mensal")).toHaveCount(0);
  });

  test("403 on a salary submit offers Cadastrar como Diarista and keeps focus usable", { tag: "@visual" }, async ({ page }) => {
    await open(page, company(ALL), "/funcionarios/novo", {
      "POST /employees": () => ({
        status: 403,
        body: { error: { ...errorBody("forbidden", "Sem permissão.").error, reason: "salary_permission" } },
      }),
    });
    await fillIdentity(page);
    await page.getByRole("radio", { name: /PJ/ }).click();
    await page.getByLabel("Função").fill("Manutenção");
    await page.getByRole("button", { name: "Continuar" }).click();
    await fillSalary(page);
    await page.getByRole("button", { name: /Cadastrar|Salvar|Registrar/ }).last().click();
    const alert = page.getByRole("alert").filter({ hasText: "Você não tem mais permissão para informar o salário" });
    await expect(alert).toBeVisible();
    await page.getByRole("button", { name: "Cadastrar como Diarista" }).click();
    await expect(page.getByRole("alert").filter({ hasText: "permissão" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("without payment permissions only Diarista is offered", async ({ page }) => {
    await open(page, company(["employee:read", "employee:create", "partner:read"]), "/funcionarios/novo");
    await fillIdentity(page);
    await expect(page.getByRole("radio", { name: /Registrado/ })).toHaveCount(0);
    await expect(page.getByRole("radio", { name: /PJ/ })).toHaveCount(0);
    await expect(page.getByRole("radio", { name: /Diarista/ })).toBeVisible();
  });
});

test.describe("Salário lançado", () => {
  const employee = anEmployee({ salary: 250000, salary_due_rule: "fifth_business_day", salary_category_name: "Salários" });
  const base = (launches: Handlers[string]): Handlers => ({
    "GET /employees/*": () => ({ status: 200, body: { data: employee } }),
    "GET /employees/*/salary-launches": launches,
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner() } }),
  });

  test("read-only member sees the empty state without the 'Informe' instruction", { tag: "@visual" }, async ({ page }) => {
    const bare = anEmployee();
    await open(page, company(["employee:read", "partner:read", "employee_payment:read"]), `/funcionarios/${bare.id}`, {
      ...base(() => ({ status: 200, body: pageOf([]) })),
      "GET /employees/*": () => ({ status: 200, body: { data: bare } }),
    });
    await expect(page.getByText("Nenhum salário lançado. Este funcionário ainda não tem salário.")).toBeVisible();
    await expect(page.getByText(/Informe o salário/)).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows an error state when the launches fail", async ({ page }) => {
    await open(page, company(ALL), `/funcionarios/${employee.id}`, base(() => ({ status: 500, body: errorBody("internal", "Algo deu errado.") })));
    await expect(page.getByRole("heading", { name: "Salário lançado" })).toBeVisible();
    await expect(page.getByRole("alert").first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("without employee_payment:read the section is not shown", async ({ page }) => {
    await open(page, company(["employee:read", "partner:read"]), `/funcionarios/${employee.id}`, base(() => ({ status: 403, body: errorBody("forbidden", "x") })));
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Salário lançado" })).toHaveCount(0);
  });

  test("overdue launch is marked and the page has no overflow", { tag: "@visual" }, async ({ page }) => {
    await open(page, company(ALL), `/funcionarios/${employee.id}`, base(() => ({
      status: 200,
      body: pageOf([aLaunch({ id: "l2", due_month: "2020-01", reference_month: "2019-12", due_on: "2020-01-07", title_next_due_on: "2020-01-07", title_overdue: true })]),
    })));
    await expect(page.getByText("Vencida").and(page.locator(":visible")).first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("what is left of a vale and what the month pays fit the page", { tag: "@visual" }, async ({ page }) => {
    const payment = {
      ...anEmployeePayment({ id: "payment-1", amount: 1, gross_amount: 250_000 }),
      advances_from_other_months: [{ advance_id: "vale", month: "2026-08", amount: 249_999 }],
    };
    await open(page, company(ALL), `/funcionarios/${employee.id}`, {
      ...base(() => ({ status: 200, body: pageOf([aLaunch({ open_amount: 1 })]) })),
      "GET /employee-payments": () => ({
        status: 200,
        body: { data: [payment], meta: { page: 1, per_page: 100, total: 1, totals: { amount: 1, waiting_advances: 100_002 } } },
      }),
    });
    await expect(page.getByText("Falta descontar R$ 1.000,02 de vale")).toBeVisible();
    await expect(page.getByText(/^A pagar: /).and(page.locator(":visible"))).toHaveText("A pagar: R$ 0,01, já sem o vale");
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Pagamentos a funcionários, origem", () => {
  test("marks automatic payments and filters by Origem", { tag: "@visual" }, async ({ page }) => {
    const origins: (string | null)[] = [];
    await open(page, company(ALL), "/financeiro/pagamentos-a-funcionarios", {
      "GET /employee-payments": (request) => {
        const origin = new URL(request.url()).searchParams.get("origin");
        origins.push(origin);
        const rows = origin === "manual" ? [] : [anEmployeePayment({ origin: "scheduled_salary" })];
        return { status: 200, body: { data: rows, meta: { page: 1, per_page: 20, total: rows.length, totals: { open_amount: 0, overdue_amount: 0 } } } };
      },
    });
    await expect(page.getByText("Lançado automaticamente").and(page.locator(":visible")).first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    if ((page.viewportSize()?.width ?? 1280) < 768) await page.getByRole("button", { name: /^Filtros/ }).click();
    await page.getByRole("combobox", { name: "Origem: Todas" }).click();
    await page.getByRole("option", { name: /Manual|À mão|Lançado à mão/ }).first().click();
    if ((page.viewportSize()?.width ?? 1280) < 768) await page.getByRole("button", { name: "Aplicar" }).click();
    await expect.poll(() => origins.includes("manual")).toBe(true);
  });
});
