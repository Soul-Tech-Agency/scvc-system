import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { aRunData, aRunEmployee, aRunMeta, json, openPayroll, RUN_ID } from "./payroll-world";

// CR N1 (regua-cr-payroll-fe-fixes.md): scrollable tables must be keyboard reachable; axe at every width.
const EMPLOYEE = aRunEmployee();
const RUN = aRunData({ id: RUN_ID, employees: [EMPLOYEE] });
const COLUMNS = ["competencia", "tipo_folha", "cpf", "nome", "cargo", "salario_base", "horas_mes", "codigo_rubrica", "referencia", "valor", "base_inss", "base_fgts", "valor_fgts", "base_irrf"];
const CSV = `${COLUMNS.join(";")}\n2026-10;mensal;12345678909;Ana Souza;Tratorista;3100,00;220,00;8781;;3100,00;3100,00;3100,00;248,00;3100,00\n`;

test.describe("N1 tables: axe + keyboard", () => {
  test("run employee sheet: per-employee lines table is clean and has no horizontal page scroll", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, `/folha/${RUN_ID}?funcionario=${EMPLOYEE.id}`, {
      handlers: { "GET /payroll/runs/*": () => json({ data: RUN, versions: [], documents: [] }) },
    });
    const sheet = page.getByRole("dialog");
    await expect(sheet).toBeVisible();
    await expect(sheet.getByRole("table").first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("import problems table (errors) is clean at every width", { tag: "@visual" }, async ({ page }) => {
    const problems = [
      { row: 2, column: "valor", code: "invalid_amount", severity: "error", message: "Valor inválido na linha 2." },
      { row: 3, column: "nome", code: "name_mismatch", severity: "warning", message: "O nome não confere." },
    ];
    await openPayroll(page, "/folha/importar", {
      handlers: {
        "GET /payroll/runs": () => json({ data: [], meta: aRunMeta() }),
        "POST /payroll/imports": () =>
          json(
            {
              data: { id: "i1", format: "csv", competence: "2026-10-01", run_type: "monthly", status: "failed", mapping: {}, problems, validated_at: "2026-11-14T12:00:00Z", expires_at: "2026-11-15T12:00:00Z" },
              detected: { encoding: "utf-8", separator: ";", header: COLUMNS },
              employees: 5,
              totals: { earnings: 1_358_970, deductions: 172_449, net: 1_186_521 },
            },
            201,
          ),
      },
    });
    await page.locator('input[type="file"]').setInputFiles({ name: "folha.csv", mimeType: "text/csv", buffer: Buffer.from(CSV) });
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByText("Etapa 2 de 3")).toBeVisible();
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByText("Valor inválido na linha 2.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
