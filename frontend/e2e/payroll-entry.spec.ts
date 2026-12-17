import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { aDraftEmployee, aRubric, aRunData, aRunEmployee, fail, json, openPayroll, readJson, RUN_ID } from "./payroll-world";

const RUBRICS = [
  aRubric({ id: "01960000-0000-7000-8000-00000000r878", code: "8781", description: "Dias normais", management_category: "salary" }),
  aRubric({ id: "01960000-0000-7000-8000-00000000r998", code: "998", description: "INSS", nature: "deduction", management_category: "employee_inss" }),
];
const REMOVED = aRunEmployee({ id: "re2", employee_id: "e-removed", partner_id: "p-removed", employee_name: null, employee_purged: true, job_title: null });
const RUN = aRunData({ id: RUN_ID, number: 1, current_number: 1, employees: [aRunEmployee(), REMOVED] });
const base = {
  "GET /payroll/rubrics": () => json({ data: RUBRICS }),
  "GET /payroll/runs/draft-defaults": () => json({ data: [aDraftEmployee()] }),
  "GET /payroll/runs/*": () => json({ data: RUN, versions: [{ number: 1, void: false, source: "manual", reason: null, reported: RUN.reported, created_by: "x", created_at: RUN.created_at }], documents: [] }),
};
const wide = (width: number | undefined) => (width ?? 1280) >= 768;

test.describe("Nova folha / correção", () => {
  test("new run: prefilled employees, required totals message, axe + overflow", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha/nova?competencia=2026-10", { handlers: base });
    await expect(page.getByRole("heading", { name: "Registrar folha", level: 1 })).toBeVisible();
    await expect(page.getByText("Ana Souza").first()).toBeVisible();
    await expect(page.getByText("Totais do contador").first()).toBeVisible();
    await expect(page.getByText("Centro de custo")).toHaveCount(0);
    await expect(page.getByRole("group", { name: "Totais do contador" }).getByText(/opcional/i)).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("submitting empty shows 'Informe os três totais do contador.' and does not call the API", async ({ page }) => {
    let posted = 0;
    await openPayroll(page, "/folha/nova?competencia=2026-10", {
      handlers: { ...base, "POST /payroll/runs": () => { posted += 1; return json({ data: RUN }, 201); } },
    });
    await page.getByRole("button", { name: "Registrar folha" }).click();
    await expect(page.getByText("Informe os três totais do contador.").first()).toBeVisible();
    expect(posted).toBe(0);
  });

  test("totals error is ONE message under the group (design: paleta 'one message under the group')", async ({ page }) => {
    await openPayroll(page, "/folha/nova?competencia=2026-10", { handlers: base });
    await page.getByRole("button", { name: "Registrar folha" }).click();
    await expect(page.getByText("Informe os três totais do contador.").first()).toBeVisible();
    await expect(page.getByText("Informe os três totais do contador.")).toHaveCount(1);
  });

  test("409 run_exists offers Abrir a folha and keeps the form data", async ({ page }) => {
    test.skip(!wide(page.viewportSize()?.width), "flow on desktop");
    await openPayroll(page, "/folha/nova?competencia=2026-10", {
      handlers: { ...base, "POST /payroll/runs": () => ({ status: 409, body: { error: { code: "run_exists", message: "Já existe uma folha mensal de 10/2026.", field: null, run_id: RUN_ID } } }) },
    });
    await fillTotals(page, "3.268,75", "340,00", "2.928,75");
    await fillFirstLine(page);
    await fillBases(page);
    await page.getByRole("button", { name: "Registrar folha" }).click();
    await expect(page.getByText(/Já existe uma folha Mensal de 10\/2026/i)).toBeVisible();
    await expect(page.getByRole("link", { name: "Abrir a folha" })).toBeVisible();
    await expect(page.getByLabel("Proventos").first()).not.toHaveValue("");
  });

  test("correction: read-only competência/tipo, reason required, base_number sent, removed employee sent with job_title null", { tag: "@visual" }, async ({ page }) => {
    test.skip(!wide(page.viewportSize()?.width), "flow on desktop");
    const bodies: Record<string, unknown>[] = [];
    await openPayroll(page, `/folha/nova?corrigir=${RUN_ID}`, {
      handlers: { ...base, "POST /payroll/runs/*/versions": async (request) => { bodies.push(await readJson(request)); return json({ data: { ...RUN, number: 2, current_number: 2 } }, 201); } },
    });
    await expect(page.getByRole("heading", { name: "Corrigir folha de 10/2026", level: 1 })).toBeVisible();
    await expect(page.getByText("Você está corrigindo a versão 1. Salvar cria a versão 2.")).toBeVisible();
    await expect(page.getByText("Funcionário removido").first()).toBeVisible();
    await expect(page.getByText("Este funcionário foi removido do cadastro. As linhas dele continuam na folha e nos totais.")).toBeVisible();
    await page.getByRole("button", { name: "Registrar correção" }).click();
    await expect(page.getByText("Informe o motivo da correção.")).toBeVisible();
    expect(bodies).toHaveLength(0);
    await page.getByLabel("Motivo da correção").fill("Ajuste do contador");
    await page.getByRole("button", { name: "Registrar correção" }).click();
    await expect.poll(() => bodies.length).toBe(1);
    const sent = bodies[0] as { base_number: number; reason: string; employees: { employee_id: string; job_title: string | null }[] };
    expect(sent.base_number).toBe(1);
    expect(sent.reason).toBe("Ajuste do contador");
    expect(sent.employees.find((employee) => employee.employee_id === "e-removed")?.job_title).toBeNull();
    expect(sent).not.toHaveProperty("cost_center_id");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("correction 409 run_changed keeps typed values; Recarregar asks first", async ({ page }) => {
    test.skip(!wide(page.viewportSize()?.width), "flow on desktop");
    await openPayroll(page, `/folha/nova?corrigir=${RUN_ID}`, {
      handlers: { ...base, "POST /payroll/runs/*/versions": () => fail(409, "run_changed", "A folha mudou desde que você a abriu. Abra de novo e refaça a correção.") },
    });
    await page.getByLabel("Motivo da correção").fill("Ajuste do contador");
    await page.getByRole("button", { name: "Registrar correção" }).click();
    await expect(page.getByText("A folha mudou enquanto você corrigia")).toBeVisible();
    await expect(page.getByText("O que você digitou continua nesta tela até você recarregar.")).toBeVisible();
    await expect(page.getByLabel("Motivo da correção")).toHaveValue("Ajuste do contador");
    await page.getByRole("button", { name: "Recarregar a folha" }).click();
    await expect(page.getByText("Recarregar e perder o que você digitou?")).toBeVisible();
    await page.getByRole("button", { name: "Voltar" }).click();
    await expect(page.getByLabel("Motivo da correção")).toHaveValue("Ajuste do contador");
  });

  test("correction 422 on job_title shows the form-level message", async ({ page }) => {
    test.skip(!wide(page.viewportSize()?.width), "flow on desktop");
    await openPayroll(page, `/folha/nova?corrigir=${RUN_ID}`, {
      handlers: { ...base, "POST /payroll/runs/*/versions": () => fail(422, "invalid", "O cargo é obrigatório.", "job_title") },
    });
    await page.getByLabel("Motivo da correção").fill("Ajuste");
    await page.getByRole("button", { name: "Registrar correção" }).click();
    await expect(page.getByText("Informe o cargo dos funcionários incluídos nesta correção.")).toBeVisible();
  });

  test("reversed run cannot be corrected", async ({ page }) => {
    await openPayroll(page, `/folha/nova?corrigir=${RUN_ID}`, {
      handlers: { ...base, "GET /payroll/runs/*": () => json({ data: { ...RUN, void: true, kind: "reversal" }, versions: [], documents: [] }) },
    });
    await expect(page.getByText("Esta folha foi estornada e não pode ser corrigida. Para registrar a folha certa, crie uma nova folha.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Nova folha" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para a folha" })).toBeVisible();
  });

  test("read-only member cannot open the form", async ({ page }) => {
    await openPayroll(page, "/folha/nova", { role: "reader", handlers: base });
    await expect(page.getByRole("button", { name: "Registrar folha" })).toHaveCount(0);
  });
});

async function fillTotals(page: import("@playwright/test").Page, earnings: string, deductions: string, net: string) {
  const group = page.getByRole("group", { name: "Totais do contador" });
  const inputs = group.getByRole("textbox");
  await inputs.nth(0).fill(earnings);
  await inputs.nth(1).fill(deductions);
  await inputs.nth(2).fill(net);
}

async function fillFirstLine(page: import("@playwright/test").Page) {
  await page.getByRole("combobox", { name: "Rubrica 1" }).first().click();
  await page.getByRole("option", { name: /Dias normais/ }).click();
  await page.getByLabel("Valor 1").first().fill("3.100,00");
}

async function fillBases(page: import("@playwright/test").Page) {
  for (const label of ["Base INSS", "Base FGTS", "Valor FGTS", "Base IRRF"]) await page.getByRole("textbox", { name: label }).first().fill("3.100,00");
}
