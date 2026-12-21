import { expect, test, type Page } from "@playwright/test";

import { anEmployee } from "@/features/staff/test/factories";
import { aCompany, aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

// QA (build/fe-employee-salary @ 7bb79e93, merge with int-1106): the celular is optional on the
// employee form for every kind, PJ included (user decision 2026-11-04); salary rules unchanged.

const CATEGORY = "01960000-0000-7000-8000-00000000ca01";
const CPF = "52998224725";
const CNPJ = "11222333000181";
const ALL = ["employee:read", "employee:create", "employee:update", "partner:read", "category:read", "employee_payment:read", "employee_payment:create"];
const co = aCompany({ id: "c9", membership: { member_id: "m9", role: "restricted", permissions: ALL, effective_permissions: ALL } });

type Sent = { partners: Record<string, unknown>[]; employees: Record<string, unknown>[] };

async function open(page: Page, extra: Handlers = {}): Promise<Sent> {
  const sent: Sent = { partners: [], employees: [] };
  await storeActiveCompany(page, co.id);
  await mockApi(page, {
    ...signedIn({ companies: [co] }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /employees": () => ({ status: 200, body: pageOf([]) }),
    "POST /partners": (request) => {
      sent.partners.push(request.postDataJSON());
      return { status: 201, body: { data: aPartner({ id: "p-new", phone: null, phones: [] }) } };
    },
    "POST /employees": (request) => {
      sent.employees.push(request.postDataJSON());
      return { status: 201, body: { data: anEmployee({ id: "e-new" }) } };
    },
    "GET /categories": () => ({
      status: 200,
      body: pageOf([{ id: CATEGORY, name: "Salários", kind: "expense", system_key: null, created_at: "2026-10-01T12:00:00Z", deleted_at: null }]),
    }),
    "GET /employees/salary-preview": () => ({
      status: 200,
      body: { data: { today: "2026-11-05", months: [{ reference_month: "2026-10", due_month: "2026-11", due_on: "2026-11-10", overdue: false }] } },
    }),
    ...extra,
  });
  await page.goto("/funcionarios/novo");
  await waitForHydration(page);
  return sent;
}

async function identityWithoutPhone(page: Page, document: string) {
  await page.getByLabel("CPF ou CNPJ").fill(document);
  await page.getByLabel("Nome").fill("Maria Souza");
  await expect(page.getByLabel("Celular (opcional)")).toHaveValue("");
  await page.getByRole("button", { name: "Continuar" }).click();
}

async function salary(page: Page, withDay: boolean) {
  await page.getByLabel("Salário mensal").fill("250000");
  if (withDay) {
    await page.getByRole("combobox", { name: /Dia do pagamento/ }).click();
    await page.getByRole("option", { name: "10", exact: true }).click();
  }
  await page.getByRole("combobox", { name: /Categoria do salário/ }).click();
  await page.getByRole("option", { name: "Salários" }).click();
}

const submit = (page: Page) => page.getByRole("button", { name: "Cadastrar funcionário" }).click();

test.describe("Employee without a celular (QA)", () => {
  test.setTimeout(120_000);

  test("Registrado registers without a celular and sends no phone", async ({ page }) => {
    const sent = await open(page);
    await identityWithoutPhone(page, CPF);
    await page.getByRole("radio", { name: /Registrado/ }).click();
    await page.getByLabel("Função").fill("Tratorista");
    await page.getByRole("button", { name: "Continuar" }).click();
    await salary(page, false);
    await submit(page);
    await expect.poll(() => sent.employees.length).toBe(1);
    expect(sent.partners).toEqual([{ document: CPF, name: "Maria Souza", types: ["employee"] }]);
    expect(sent.employees[0]).toMatchObject({ kind: "registered", salary: 250000, salary_category_id: CATEGORY });
  });

  test("PJ with a CNPJ registers without a celular and keeps the salary rules", { tag: "@visual" }, async ({ page }) => {
    const sent = await open(page);
    await identityWithoutPhone(page, CNPJ);
    await page.getByRole("radio", { name: /PJ/ }).click();
    await page.getByLabel("Função").fill("Manutenção");
    await page.getByRole("button", { name: "Continuar" }).click();
    await submit(page);
    await expect(page.getByText("Escolha o dia do pagamento.")).toBeVisible();
    await expect(page.getByText("Escolha a categoria.")).toBeVisible();
    expect(sent.employees).toEqual([]);
    await salary(page, true);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.mouse.move(0, 0);
    expect(await wcagViolations(page)).toEqual([]);
    await submit(page);
    await expect.poll(() => sent.employees.length).toBe(1);
    expect(sent.partners).toEqual([{ document: CNPJ, name: "Maria Souza", types: ["employee"] }]);
    expect(sent.employees[0]).toMatchObject({ kind: "contractor", salary: 250000, pay_day: 10, salary_category_id: CATEGORY });
  });

  test("Diarista registers without a celular", async ({ page }) => {
    const sent = await open(page);
    await identityWithoutPhone(page, CPF);
    await page.getByRole("radio", { name: /Diarista/ }).click();
    await page.getByLabel("Função").fill("Safrista");
    await submit(page);
    await expect.poll(() => sent.employees.length).toBe(1);
    expect(sent.partners).toEqual([{ document: CPF, name: "Maria Souza", types: ["employee"] }]);
    expect(sent.employees[0]).toMatchObject({ kind: "day_laborer" });
    expect(sent.employees[0]).not.toHaveProperty("salary", 250000);
  });

  test("a partial celular is still refused, and clearing it lets the person continue", async ({ page }) => {
    await open(page);
    await page.getByLabel("CPF ou CNPJ").fill(CPF);
    await page.getByLabel("Nome").fill("Maria Souza");
    const phone = page.getByLabel("Celular (opcional)");
    await phone.fill("1499");
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByText("Confira o telefone. Exemplo: (14) 99999-9999.")).toBeVisible();
    await expect(phone).toBeFocused();
    await phone.fill("");
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByLabel("Função")).toBeVisible();
  });

  test("a partner found without a celular shows the celular as empty and is linked", async ({ page }) => {
    const found = aPartner({ id: "p-found", name: "Oficina Souza Ltda", document: CNPJ, types: ["supplier"], phone: null, phones: [] });
    const sent = await open(page, {
      "GET /partners": () => ({ status: 200, body: pageOf([found]) }),
      "PATCH /partners/*": () => ({ status: 200, body: { data: { ...found, types: ["supplier", "employee"] } } }),
    });
    await page.getByLabel("CPF ou CNPJ").fill(CNPJ);
    const notice = page.getByText(/^Já existe um cadastro com este .*Oficina Souza Ltda/);
    await expect(notice).toBeVisible();
    test.info().annotations.push({ type: "found-notice", description: (await notice.textContent()) ?? "" });
    await expect(page.getByLabel("Celular (opcional)")).toHaveCount(0);
    await page.getByRole("button", { name: "Continuar" }).click();
    await page.getByRole("radio", { name: /PJ/ }).click();
    await page.getByLabel("Função").fill("Manutenção");
    await page.getByRole("button", { name: "Continuar" }).click();
    await salary(page, true);
    await submit(page);
    await expect.poll(() => sent.employees.length).toBe(1);
    expect(sent.partners).toEqual([]);
  });
});
