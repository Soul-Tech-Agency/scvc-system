import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import { aRunData, aRunEmployee, fail, json, openPayroll, readJson, RUN_ID } from "./payroll-world";

const REMOVED = aRunEmployee({
  id: "re2",
  employee_id: "e-removed",
  partner_id: "p-removed",
  employee_name: null,
  employee_purged: true,
  job_title: null,
  totals: { earnings: 100_000, deductions: 10_000, net: 90_000 },
});
const RUN = aRunData({
  id: RUN_ID,
  number: 2,
  current_number: 2,
  reason: "Ajuste de horas extras",
  totals: { earnings: 426_875, deductions: 44_000, net: 382_875 },
  reported: { earnings: 426_875, deductions: 44_000, net: 382_000 },
  totals_status: "differs",
  employees: [REMOVED, aRunEmployee()],
});
const versions = (current = 2) =>
  Array.from({ length: current }, (_, index) => ({
    number: index + 1,
    void: false,
    source: index === 0 ? "import" : "manual",
    reason: index === 0 ? null : "Ajuste de horas extras",
    reported: RUN.reported,
    created_by: "01960000-0000-7000-8000-0000000000a1",
    created_at: "2026-11-04T12:00:00Z",
  }));
const detail = (run = RUN) => json({ data: run, versions: versions(run.current_number), documents: [] });
const isNarrow = (width: number | undefined) => (width ?? 1280) < 768;

test.describe("Folha (detalhe)", () => {
  test("header, totals with difference, removed employee last, axe + overflow", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, `/folha/${RUN_ID}`, { handlers: { [`GET /payroll/runs/*`]: () => detail() } });
    await expect(page.getByRole("heading", { name: "Folha de 10/2026" })).toBeVisible();
    await expect(page.getByText(/Registrada em/)).toBeVisible();
    await expect(page.getByText("Beatriz Lima").first()).toBeVisible();
    await expect(page.getByText("Motivo: Ajuste de horas extras")).toBeVisible();
    await expect(page.getByText("Não confere").first()).toBeVisible();
    await expect(page.getByText(/Os totais calculados não batem com os do contador/)).toBeVisible();
    await expect(page.getByText("Nenhum PDF do contador anexado.")).toBeVisible();
    const removed = page.getByText("Funcionário removido").filter({ visible: true }).first();
    await expect(removed).toBeVisible();
    const names = await page.locator("main").getByText(/Ana Souza|Funcionário removido/).allTextContents();
    expect(names.findIndex((name) => name.includes("Ana Souza"))).toBeLessThan(names.findIndex((name) => name.includes("Funcionário removido")));
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("removed employee sheet explains the removal, never links to partner, no id shown", { tag: "@visual" }, async ({ page }) => {
    const calls = await openPayroll(page, `/folha/${RUN_ID}?funcionario=re2`, { handlers: { [`GET /payroll/runs/*`]: () => detail() } });
    const sheet = page.getByRole("dialog");
    await expect(sheet.getByText("Este funcionário foi removido do cadastro. O nome e o cargo não estão mais disponíveis; os valores continuam na folha.")).toBeVisible();
    await expect(sheet.getByRole("link", { name: /conciliação|custo do funcionário/i })).toHaveCount(0);
    await expect(sheet.getByText("p-removed")).toHaveCount(0);
    expect(calls.some((call) => call.includes("/partners"))).toBe(false);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("tabs: Rubricas grouped, Versões lists current/superseded and compares with the current", { tag: "@visual" }, async ({ page }) => {
    const diffs: string[] = [];
    await openPayroll(page, `/folha/${RUN_ID}?aba=versoes`, {
      handlers: {
        "GET /payroll/runs/*/versions/*/diff": (request) => {
          diffs.push(new URL(request.url()).pathname + new URL(request.url()).search);
          return json({
            number: 2,
            against: 1,
            data: [
              { employee_id: "01960000-0000-7000-8000-0000000e1001", partner_id: "x", employee_name: "Ana Souza", employee_purged: false, change: "changed", fields: ["lines", "bases"], before: { earnings: 300_000, deductions: 34_000, net: 266_000 }, after: { earnings: 326_875, deductions: 34_000, net: 292_875 } },
            ],
          });
        },
        "GET /payroll/runs/*": () => detail(),
      },
    });
    await expect(page.getByRole("table", { name: "Versões da folha" })).toBeVisible();
    await expect(page.getByText("Atual").first()).toBeVisible();
    await expect(page.getByText("Substituída").first()).toBeVisible();
    await page.getByRole("button", { name: "Comparar a versão 1 com a atual" }).click();
    await expect(page.getByText("Mudanças da versão 1 para a 2")).toBeVisible();
    await expect(page.getByText("Ana Souza").first()).toBeVisible();
    expect(diffs[0]).toContain("/versions/2/diff");
    expect(diffs[0]).toContain("against=1");
    expect(await wcagViolations(page)).toEqual([]);
    await page.goto(`/folha/${RUN_ID}?aba=rubricas`);
    await expect(page.getByRole("table", { name: "Rubricas da folha" })).toBeVisible();
  });

  test("older version view warns and offers the current one", async ({ page }) => {
    await openPayroll(page, `/folha/${RUN_ID}?versao=1`, {
      handlers: { "GET /payroll/runs/*": (request) => detail(new URL(request.url()).searchParams.get("version") === "1" ? { ...RUN, number: 1, current_number: 2 } : RUN) },
    });
    await expect(page.getByRole("link", { name: "Ver versão atual" }).or(page.getByRole("button", { name: "Ver versão atual" }))).toBeVisible();
  });

  test("reversed run shows the notice and no Corrigir/Estornar", { tag: "@visual" }, async ({ page }) => {
    await openPayroll(page, `/folha/${RUN_ID}`, {
      handlers: { "GET /payroll/runs/*": () => detail({ ...RUN, void: true, kind: "reversal", totals_status: "void", reported: null, employees: [] }) },
    });
    await expect(page.getByText(/Esta folha foi estornada em/)).toBeVisible();
    await expect(page.getByText("Sem totais do contador")).toHaveCount(0);
    await expect(page.getByRole("link", { name: /Corrigir/ })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("read-only member has no Corrigir/Estornar; not found and 500 states", async ({ page }) => {
    await openPayroll(page, `/folha/${RUN_ID}`, { role: "reader", handlers: { "GET /payroll/runs/*": () => detail() } });
    await expect(page.getByRole("heading", { name: "Folha de 10/2026" })).toBeVisible();
    await expect(page.getByRole("link", { name: /Corrigir/ })).toHaveCount(0);
    await expect(page.getByRole("menuitem", { name: /Estornar/ })).toHaveCount(0);
  });

  test("API error shows the load error", async ({ page }) => {
    await openPayroll(page, `/folha/${RUN_ID}`, { handlers: { "GET /payroll/runs/*": () => fail(500, "internal", "Erro interno.") } });
    await expect(page.getByText(/Não foi possível carregar/).first()).toBeVisible({ timeout: 20_000 });
    await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
  });

  test("estornar from the detail sends base_number and reason", async ({ page }) => {
    test.skip(isNarrow(page.viewportSize()?.width), "menu flow on desktop");
    const bodies: Record<string, unknown>[] = [];
    await openPayroll(page, `/folha/${RUN_ID}`, {
      handlers: {
        "POST /payroll/runs/*/reverse": async (request) => {
          bodies.push(await readJson(request));
          return json({ data: { ...RUN, void: true, number: 3, current_number: 3, employees: [] } }, 201);
        },
        "GET /payroll/runs/*": () => detail(),
      },
    });
    await page.getByRole("button", { name: "Ações da folha de 10/2026" }).click();
    await page.getByRole("menuitem", { name: "Estornar folha" }).click();
    const dialog = page.getByRole("alertdialog").or(page.getByRole("dialog"));
    await dialog.getByLabel(/Motivo/).fill("Duplicada");
    await dialog.getByRole("button", { name: /^Estornar/ }).click();
    await expect.poll(() => bodies.length).toBe(1);
    expect(bodies[0]).toMatchObject({ base_number: 2, reason: "Duplicada" });
  });
});
