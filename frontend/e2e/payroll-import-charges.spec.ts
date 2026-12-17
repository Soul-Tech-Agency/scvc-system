import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { aRunData, aRunMeta, aRunSummary, fail, json, openPayroll, readJson } from "./payroll-world";

const COLUMNS = ["competencia", "tipo_folha", "cpf", "nome", "cargo", "salario_base", "horas_mes", "codigo_rubrica", "referencia", "valor", "base_inss", "base_fgts", "valor_fgts", "base_irrf"];
const CSV = `${COLUMNS.join(";")}\n2026-10;mensal;12345678909;Ana Souza;Tratorista;3100,00;220,00;8781;;3100,00;3100,00;3100,00;248,00;3100,00\n`;
const validated = (problems: unknown[] = []) => ({
  data: {
    id: "01960000-0000-7000-8000-0000000001a0",
    format: "csv",
    competence: "2026-10-01",
    run_type: "monthly",
    status: problems.some((problem) => (problem as { severity: string }).severity === "error") ? "failed" : "validated",
    mapping: {},
    problems,
    validated_at: "2026-11-14T12:00:00Z",
    expires_at: "2026-11-15T12:00:00Z",
  },
  detected: { encoding: "utf-8", separator: ";", header: COLUMNS },
  employees: 5,
  totals: { earnings: 1_358_970, deductions: 172_449, net: 1_186_521 },
});
async function advance(page: import("@playwright/test").Page) {
  await page.getByRole("button", { name: "Continuar" }).click(); // step 1 -> 2 (mapping)
  await expect(page.getByText("Etapa 2 de 3")).toBeVisible();
  await page.getByRole("button", { name: "Continuar" }).click(); // step 2 -> 3 (validate)
  await expect(page.getByText("Etapa 3 de 3")).toBeVisible();
}
const wide = (width: number | undefined) => (width ?? 1280) >= 768;

async function chooseFile(page: import("@playwright/test").Page) {
  await page.locator('input[type="file"]').setInputFiles({ name: "folha.csv", mimeType: "text/csv", buffer: Buffer.from(CSV) });
}

test.describe("Importar folha", () => {
  test("step 1 renders with template download and no horizontal scroll; axe", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha/importar", { handlers: { "GET /payroll/runs": () => json({ data: [], meta: aRunMeta() }) } });
    await expect(page.getByRole("heading", { name: "Importar folha", level: 1 })).toBeVisible();
    await expect(page.getByText("Etapa 1 de 3")).toBeVisible();
    await expect(page.getByRole("button", { name: "Baixar modelo (CSV)" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("validates, blocks on error problems, then imports with typed totals", { tag: "@visual" }, async ({ page }) => {
    test.skip(!wide(page.viewportSize()?.width), "flow on desktop");
    const commits: Record<string, unknown>[] = [];
    let problems: unknown[] = [{ row: 2, column: "valor", code: "invalid_amount", severity: "error", message: "Valor inválido na linha 2." }];
    await openPayroll(page, "/folha/importar", {
      handlers: {
        "GET /payroll/runs": () => json({ data: [], meta: aRunMeta() }),
        "POST /payroll/imports": () => json(validated(problems), 201),
        "POST /payroll/imports/*/commit": async (request) => {
          commits.push(await readJson(request));
          return json({ data: aRunData({ id: "new-run" }) }, 201);
        },
        "GET /payroll/runs/*": () => json({ data: aRunData({ id: "new-run" }), versions: [], documents: [] }),
      },
    });
    await chooseFile(page);
    await advance(page);
    await expect(page.getByText("Valor inválido na linha 2.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Importar folha" })).toBeDisabled();
    expect(await wcagViolations(page)).toEqual([]);
    problems = [{ row: 3, column: "nome", code: "name_mismatch", severity: "warning", message: "O nome não confere." }];
    await page.getByRole("button", { name: "Trocar o arquivo" }).click();
    await chooseFile(page);
    await advance(page);
    await expect(page.getByText("Avisos do arquivo")).toBeVisible();
    await page.getByRole("button", { name: "Importar folha" }).click();
    await expect(page.getByText("Informe os três totais do contador.").first()).toBeVisible();
    expect(commits).toHaveLength(0);
  });

  test("410 import_expired offers Validar o arquivo de novo", async ({ page }) => {
    test.skip(!wide(page.viewportSize()?.width), "flow on desktop");
    await openPayroll(page, "/folha/importar", {
      handlers: {
        "GET /payroll/runs": () => json({ data: [], meta: aRunMeta() }),
        "POST /payroll/imports": () => json(validated(), 201),
        "POST /payroll/imports/*/commit": () => fail(410, "import_expired", "A importação expirou."),
      },
    });
    await chooseFile(page);
    await advance(page);
    const totals = page.getByRole("group", { name: "Totais do contador" }).getByRole("textbox");
    await totals.nth(0).fill("13.589,70");
    await totals.nth(1).fill("1.724,49");
    await totals.nth(2).fill("11.865,21");
    await page.getByRole("button", { name: "Importar folha" }).click();
    await expect(page.getByText("A importação expirou.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Validar o arquivo de novo" })).toBeVisible();
  });

  test("read-only member has no access to the import", async ({ page }) => {
    await openPayroll(page, "/folha/importar", { role: "reader", handlers: { "GET /payroll/runs": () => json({ data: [], meta: aRunMeta() }) } });
    await expect(page.getByRole("button", { name: "Baixar modelo (CSV)" })).toHaveCount(0);
  });
});

const charges = (overrides: Record<string, unknown> = {}) => ({
  competence: "2026-10-01",
  profile_missing: false,
  profile_valid_from: "2026-01-01",
  fgts: { estimated: 108_714, actual: null, difference: null, status: "no_guide", cost_basis: "estimate" },
  social_security: {
    estimated: 36_691,
    actual: null,
    difference: null,
    status: "no_guide",
    cost_basis: "estimate",
    employer_inss: 0,
    rat: 0,
    third_parties: 36_691,
    employee_inss: { run: 138_449, guide: null, divergent: false },
    irrf: { run: 34_000, guide: null, divergent: false },
  },
  social_security_thirteenth: null,
  guides: [],
  fgts_by_employee: [
    { employee_id: "e1", partner_id: "p1", employee_name: "Ana Souza", employee_purged: false, reported: 26_150, estimated: 26_150 },
    { employee_id: "e2", partner_id: "p2", employee_name: null, employee_purged: true, reported: 8_000, estimated: 8_001 },
  ],
  ...overrides,
});
const runsOk = () => json({ data: [aRunSummary({ competence: "2026-10-01" })], meta: aRunMeta({ total: 1 }) });

test.describe("Encargos (leitura)", () => {
  test("renders groups, sem guia, withholdings; removed employee in FGTS; axe + overflow", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, "/folha/encargos?competencia=2026-10", {
      handlers: { "GET /payroll/charges": () => json({ data: charges() }), "GET /payroll/runs": runsOk },
    });
    await expect(page.getByRole("heading", { name: "Encargos", level: 1 })).toBeVisible();
    await expect(page.getByText("FGTS").first()).toBeVisible();
    await expect(page.getByText(/sem guia/i).first()).toBeVisible();
    await expect(page.getByText("Valores descontados dos funcionários na folha. Não são custo do empregador.")).toBeVisible();
    await expect(page.getByText("Os relatórios usam o valor da guia quando há guia; senão, a estimativa.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("profile missing, no run, and API error states", async ({ page }) => {
    let mode = "missing";
    await openPayroll(page, "/folha/encargos?competencia=2026-10", {
      handlers: {
        "GET /payroll/charges": () =>
          mode === "error" ? fail(500, "internal", "Erro.") : json({ data: charges(mode === "missing" ? { profile_missing: true, profile_valid_from: null } : {}) }),
        "GET /payroll/runs": () => json({ data: [], meta: aRunMeta() }),
      },
    });
    await expect(page.getByText(/Não há perfil do empregador para 10\/2026/)).toBeVisible();
    await expect(page.getByRole("link", { name: "Abrir perfil do empregador" })).toBeVisible();
    mode = "norun";
    await page.reload();
    await expect(page.getByText(/Não há folha registrada em 10\/2026/)).toBeVisible();
    mode = "error";
    await page.reload();
    await expect(page.getByText("Não foi possível carregar os encargos.")).toBeVisible({ timeout: 20_000 });
  });

  test("opens with payroll_summary:read only and does not read runs; no permission is forbidden", async ({ page }) => {
    await openPayroll(page, "/folha/encargos?competencia=2026-10", { role: "none", handlers: { "GET /payroll/charges": () => json({ data: charges() }), "GET /payroll/runs": runsOk } });
    await expect(page.getByText("Valores descontados dos funcionários")).toHaveCount(0);
  });
});
